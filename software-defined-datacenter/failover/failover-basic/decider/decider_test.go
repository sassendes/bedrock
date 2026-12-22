package decider

import (
	"context"
	"errors"
	"io"
	"log/slog"
	"runtime/debug"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/act"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/decide"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/metrics"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/observe"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/store"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/testenv"

	corev1 "k8s.io/api/core/v1"
	metav1 "k8s.io/apimachinery/pkg/apis/meta/v1"
	"k8s.io/apimachinery/pkg/apis/meta/v1/unstructured"
	"k8s.io/apimachinery/pkg/runtime"
	"k8s.io/apimachinery/pkg/runtime/schema"
	k8stesting "k8s.io/client-go/testing"
)

const target = "cluster-1/cluster-1"

var podsGVR = schema.GroupVersionResource{Version: "v1", Resource: "pods"}

type journal struct {
	mu     sync.Mutex
	events []string
}

func (j *journal) add(e string) {
	j.mu.Lock()
	defer j.mu.Unlock()
	j.events = append(j.events, e)
}

func (j *journal) indexContains(prefix, part string) int {
	j.mu.Lock()
	defer j.mu.Unlock()
	for i, e := range j.events {
		if strings.HasPrefix(e, prefix) && strings.Contains(e, part) {
			return i
		}
	}
	return -1
}

func (j *journal) index(prefix string) int {
	j.mu.Lock()
	defer j.mu.Unlock()
	for i, e := range j.events {
		if strings.HasPrefix(e, prefix) {
			return i
		}
	}
	return -1
}

type lab struct {
	t       *testing.T
	w       *testenv.World
	st      *store.Store
	clock   time.Time
	seq     uint64
	journal *journal
	leader  bool
	m       *metrics.Registry
	verify  bool
	approve bool
	ups     map[string]bool
	liars   map[string]bool
	split   map[string]observe.Ballot
	round   int64
	signed  bool
}

func newLab(t *testing.T) *lab {
	w := testenv.New()
	testenv.Optimistic(w.Kube, "configmaps")
	l := &lab{t: t, w: w, st: store.New(w.Kube, store.DefaultConfig()), clock: time.Date(2026, 10, 31, 12, 0, 0, 0, time.UTC), journal: &journal{}, leader: true, m: metrics.New(), verify: true, approve: true}
	w.Kube.PrependReactor("delete", "pods", func(a k8stesting.Action) (bool, runtime.Object, error) {
		l.journal.add("delete pod " + a.GetNamespace() + "/" + a.(k8stesting.DeleteAction).GetName())
		return false, nil, nil
	})
	w.Kube.PrependReactor("patch", "services", func(a k8stesting.Action) (bool, runtime.Object, error) {
		l.journal.add("flip " + a.(k8stesting.PatchAction).GetName())
		return false, nil, nil
	})
	w.Dyn.PrependReactor("patch", "clusters", func(a k8stesting.Action) (bool, runtime.Object, error) {
		p := a.(k8stesting.PatchAction)
		l.journal.add("patch " + p.GetNamespace() + " " + string(p.GetPatch()))
		return false, nil, nil
	})
	return l
}

func (l *lab) decider(identity string) *Decider {
	cfg := DefaultConfig()
	cfg.Identity = identity
	ac := act.DefaultConfig()
	ac.FlipNamespaces = []string{testenv.FlipNamespace}
	a := act.New(l.w.Dyn, l.w.Kube, ac)
	d, err := New(l.w.Dyn, l.w.Kube, a.Config().Discovery, l.st, a, cfg, func() bool { return l.leader }, l.m, slog.New(slog.NewTextHandler(io.Discard, nil)))
	if err != nil {
		l.t.Fatal(err)
	}
	d.now = func() time.Time { return l.clock }
	return d
}

// vote publishes both observers of every node with the node's ballot; split overrides observer b.
func (l *lab) vote(ballots map[string]observe.Ballot) {
	ctx := context.Background()
	l.ups = map[string]bool{}
	for node, b := range ballots {
		for _, slot := range []string{"a", "b"} {
			cast := b
			if s, ok := l.split[node]; ok && slot == "b" {
				cast = s
			}
			if cast == "" {
				continue
			}
			if cast == observe.BallotUp {
				l.ups[observe.ObserverID(node, slot)] = true
			}
			l.seq++
			v := observe.Vote{Target: target, Ballot: cast, Seq: l.seq}
			if err := l.st.PublishVotes(ctx, node, slot, "", map[string]observe.Vote{target: v}); err != nil {
				l.t.Fatal(err)
			}
		}
	}
}

// verifier stands in for the real one: every up in the lab is treated as signed, and an open claim is
// approved while approve is set.
func (l *lab) verifier() {
	ctx := context.Background()
	var ups []string
	for id := range l.ups {
		if !l.liars[strings.Split(id, "/")[0]] {
			ups = append(ups, id)
		}
	}
	l.round++
	if err := l.st.PutRound(ctx, store.Round{Number: l.round, Challenge: "c", IssuedAt: l.clock, ValidUps: l.validUps(ups)}); err != nil {
		l.t.Fatal(err)
	}
	c := l.claim()
	if c != nil && c.State == store.ClaimOpen && c.Step == store.StepClaimed && l.approve {
		if err := l.st.SetApproval(ctx, target, store.Approval{State: store.ApprovalValid, Epoch: c.Epoch, Round: 1}); err != nil {
			l.t.Fatal(err)
		}
	}
}

func (l *lab) validUps(ups []string) map[string][]string {
	m := map[string][]string{target: ups}
	if l.signed {
		m["cluster-2/cluster-2"] = []string{"n1/a"}
	}
	return m
}

// standbysRebuilding is cluster-2 right after its promotion: the primary is up, the cluster is not healthy yet.
func (l *lab) standbysRebuilding() {
	ctx := context.Background()
	l.w.SetStatus("cluster-2", "Waiting for the instances to become active", 1)
	obj := l.w.Cluster("cluster-2")
	_ = unstructured.SetNestedField(obj.Object, "cluster-2-1", "status", "targetPrimary")
	if _, err := l.w.Dyn.Resource(testenv.Clusters).Namespace("cluster-2").Update(ctx, obj, metav1.UpdateOptions{}); err != nil {
		l.t.Fatal(err)
	}
	p, err := l.w.Kube.CoreV1().Pods("cluster-2").Get(ctx, "cluster-2-1", metav1.GetOptions{})
	if err != nil {
		l.t.Fatal(err)
	}
	p.Status.Conditions = []corev1.PodCondition{{Type: corev1.PodReady, Status: corev1.ConditionTrue}}
	if _, err := l.w.Kube.CoreV1().Pods("cluster-2").Update(ctx, p, metav1.UpdateOptions{}); err != nil {
		l.t.Fatal(err)
	}
}

func (l *lab) clientsOn() string {
	svc, err := l.w.Kube.CoreV1().Services(testenv.FlipNamespace).Get(context.Background(), "postgres-rw", metav1.GetOptions{})
	if err != nil {
		l.t.Fatal(err)
	}
	return svc.Labels["bedrockctl.com/points-at"]
}

func TestClientsMoveBeforeTheStandbysAreRebuilt(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.standbysRebuilding()
	l.run(d, 60, allDown)
	if c := l.claim(); c.Step != store.StepPromoting || l.clientsOn() != "cluster-1" {
		t.Fatalf("clients moved to a primary that never signed a write: %s %+v", l.clientsOn(), c)
	}
	l.signed = true
	l.run(d, 4, allDown)
	if c := l.claim(); c.State != store.ClaimClosed || l.clientsOn() != "cluster-2" || c.Unhealthy != "" {
		t.Fatalf("the new primary signed a write and clients still wait: %s %+v", l.clientsOn(), c)
	}
}

func TestABrokenFollowerNeverHoldsTheClients(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	broken := true
	l.w.Dyn.PrependReactor("patch", "clusters", func(a k8stesting.Action) (bool, runtime.Object, error) {
		if broken && a.GetNamespace() == "cluster-3" {
			return true, nil, errors.New("webhook refused")
		}
		return false, nil, nil
	})
	l.run(d, 60, allDown)
	if c := l.claim(); c.State != store.ClaimOpen || c.Step != store.StepFlipped || l.clientsOn() != "cluster-2" {
		t.Fatalf("cluster-3 is broken: clients on %s, claim %+v", l.clientsOn(), c)
	}
	if l.m.Count("bedrock_failover_page") == 0 {
		t.Fatal("no page while the follower waits")
	}
	broken = false
	l.run(d, 3, allDown)
	if c := l.claim(); c.State != store.ClaimClosed || c.Step != store.StepRepointed {
		t.Fatalf("the follower works again and the run did not finish: %+v", c)
	}
}

func TestARunLeftAtRepointedByAnOlderDeciderStillMovesTheClients(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.run(d, 32, allDown)
	c := l.claim()
	c.Step = store.StepRepointed
	if err := l.st.Save(context.Background(), c); err != nil {
		t.Fatal(err)
	}
	l.run(d, 2, allDown)
	if c := l.claim(); c.State != store.ClaimClosed || l.clientsOn() != "cluster-2" {
		t.Fatalf("clients on %s, claim %+v", l.clientsOn(), c)
	}
}

func TestAnUnhealthyPromotionPagesUntilItIsHealthy(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.w.SetStatus("cluster-2", "Promoting to primary cluster", 1)
	l.run(d, 400, allDown)
	if c := l.claim(); c.State != store.ClaimClosed || c.Unhealthy == "" {
		t.Fatalf("claim %+v", c)
	}
	if l.m.Count("bedrock_failover_page") == 0 {
		t.Fatal("the page did not outlive its tick")
	}
	l.w.SetStatus("cluster-2", "Cluster in healthy state", 2)
	l.run(d, 2, allDown)
	if c := l.claim(); c.Unhealthy != "" {
		t.Fatalf("still marked unhealthy: %+v", c)
	}
}

func allDown() map[string]observe.Ballot {
	return map[string]observe.Ballot{"n2": observe.BallotDown, "n3": observe.BallotDown, "n4": observe.BallotDown, "n5": observe.BallotDown}
}

func (l *lab) run(d *Decider, seconds int, ballots func() map[string]observe.Ballot) {
	for i := 0; i < seconds; i++ {
		if ballots != nil {
			l.vote(ballots())
		}
		if l.verify {
			l.verifier()
		}
		if err := d.Tick(context.Background()); err != nil {
			l.t.Fatalf("tick: %v", err)
		}
		l.clock = l.clock.Add(time.Second)
	}
}

func (l *lab) claim() *store.Claim {
	c, err := l.st.GetClaim(context.Background(), target)
	if err != nil {
		l.t.Fatal(err)
	}
	return c
}

func (l *lab) promoted() bool {
	enabled, _, _ := unstructured.NestedBool(l.w.Cluster("cluster-2").Object, "spec", "replica", "enabled")
	return !enabled
}

func TestFullFailoverInOrder(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.run(d, 45, allDown)

	c := l.claim()
	if c == nil || c.State != store.ClaimClosed || c.Step != store.StepRepointed || c.Epoch != 1 {
		t.Fatalf("claim %+v", c)
	}
	if c.Candidate != "cluster-2/cluster-2" {
		t.Fatalf("promoted %s, the delayed replica must never be picked", c.Candidate)
	}
	an := l.w.Cluster("cluster-1").GetAnnotations()
	if an["cnpg.io/reconciliationLoop"] != "disabled" || an["cnpg.io/hibernation"] != "on" {
		t.Fatalf("old primary annotations %v", an)
	}
	if role := l.w.Cluster("cluster-1").GetLabels()["bedrockctl.com/db-role"]; role != "fenced" {
		t.Fatalf("old primary labelled %q", role)
	}
	if n := len(l.w.Pods("cluster-1", "cluster-1")); n != 0 {
		t.Fatalf("%d old primary pods left", n)
	}
	if !l.promoted() {
		t.Fatal("cluster-2 not promoted")
	}
	src, _, _ := unstructured.NestedString(l.w.Cluster("cluster-3").Object, "spec", "replica", "source")
	if src != "cluster-2" {
		t.Fatalf("cluster-3 follows %q", src)
	}
	svc, err := l.w.Kube.CoreV1().Services(testenv.FlipNamespace).Get(context.Background(), "postgres-rw", metav1.GetOptions{})
	if err != nil {
		t.Fatal(err)
	}
	if svc.Spec.ExternalName != "cluster-2-pooler-rw.cluster-2.svc.cluster.local" || svc.Labels["bedrockctl.com/points-at"] != "cluster-2" {
		t.Fatalf("postgres-rw %s %v", svc.Spec.ExternalName, svc.Labels)
	}

	fence := l.journal.index("patch cluster-1 ")
	lastDelete := -1
	for _, p := range []string{"delete pod cluster-1/cluster-1-1", "delete pod cluster-1/cluster-1-2"} {
		i := l.journal.index(p)
		if i < 0 {
			t.Fatalf("missing %q in %v", p, l.journal.events)
		}
		if i > lastDelete {
			lastDelete = i
		}
	}
	promote := l.journal.indexContains("patch cluster-2 ", `"replica":{"enabled":false}`)
	flip := l.journal.index("flip postgres-rw")
	if !(fence >= 0 && fence < lastDelete && lastDelete < promote && promote < flip) {
		t.Fatalf("wrong order: fence %d, delete %d, promote %d, flip %d: %v", fence, lastDelete, promote, flip, l.journal.events)
	}

	l.run(d, 120, allDown)
	if c := l.claim(); c.Epoch != 1 {
		t.Fatalf("a fenced primary failed over again: epoch %d", c.Epoch)
	}
}

func TestNotBeforeDeadAfter(t *testing.T) {
	l := newLab(t)
	l.run(l.decider("decider-0"), 29, allDown)
	if l.claim() != nil {
		t.Fatal("claimed before dead after")
	}
}

func TestFreshUpVetoes(t *testing.T) {
	l := newLab(t)
	l.run(l.decider("decider-0"), 120, func() map[string]observe.Ballot {
		b := allDown()
		b["n5"] = observe.BallotUp
		return b
	})
	if l.claim() != nil || l.promoted() {
		t.Fatal("failed over with a fresh up")
	}
}

func TestPrimaryNodeVoteDoesNotCount(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	d.cfg.Params.MaxAbstain = 2
	d.tracker = decide.NewTracker(d.cfg.Params)
	l.run(d, 120, func() map[string]observe.Ballot {
		return map[string]observe.Ballot{"n1": observe.BallotDown, "n2": observe.BallotDown, "n3": observe.BallotDown, "n4": observe.BallotAbstain, "n5": observe.BallotAbstain}
	})
	if l.claim() != nil {
		t.Fatal("the primary's own node helped reach quorum")
	}
}

func TestQuorumUnreachableDoesNothing(t *testing.T) {
	l := newLab(t)
	l.run(l.decider("decider-0"), 120, func() map[string]observe.Ballot {
		return map[string]observe.Ballot{"n2": observe.BallotDown, "n3": observe.BallotDown}
	})
	if l.claim() != nil {
		t.Fatal("2 of 4 eligible observers were enough")
	}
	if l.m.Count("bedrock_failover_page") == 0 {
		t.Fatal("no page for an unreachable quorum")
	}
}

func TestStaleVotesDoNotCount(t *testing.T) {
	l := newLab(t)
	l.vote(allDown())
	l.run(l.decider("decider-0"), 120, nil)
	if l.claim() != nil {
		t.Fatal("votes that never changed were treated as fresh")
	}
}

func TestNotLeaderDoesNothing(t *testing.T) {
	l := newLab(t)
	l.leader = false
	l.run(l.decider("decider-0"), 120, allDown)
	if l.claim() != nil {
		t.Fatal("a decider without the lease claimed")
	}
}

// keepTerminating makes the API do what it does for a dark node: a deleted pod stays, marked for deletion.
func (l *lab) keepTerminating(nodes ...string) {
	l.w.Kube.PrependReactor("delete", "pods", func(a k8stesting.Action) (bool, runtime.Object, error) {
		obj, err := l.w.Kube.Tracker().Get(podsGVR, a.GetNamespace(), a.(k8stesting.DeleteAction).GetName())
		if err != nil {
			return true, nil, err
		}
		p := obj.(*corev1.Pod).DeepCopy()
		for _, n := range nodes {
			if p.Spec.NodeName == n {
				now := metav1.NewTime(l.clock)
				p.DeletionTimestamp = &now
				return true, nil, l.w.Kube.Tracker().Update(podsGVR, p, a.GetNamespace())
			}
		}
		return false, nil, nil
	})
}

func zoneLost() map[string]observe.Ballot {
	return map[string]observe.Ballot{"n3": observe.BallotDown, "n4": observe.BallotDown, "n5": observe.BallotDown}
}

func TestALostZoneFailsOver(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	d.cfg.Params.MaxAbstain = 0
	d.tracker = decide.NewTracker(d.cfg.Params)
	l.keepTerminating("n1", "n2")
	l.w.SetNodeReady("n1", false, l.clock)
	l.w.SetNodeReady("n2", false, l.clock)
	l.run(d, 59, zoneLost)
	if l.claim() != nil {
		t.Fatal("claimed before the nodes were dark for long enough")
	}
	l.run(d, 60, zoneLost)
	c := l.claim()
	if c == nil || c.State != store.ClaimClosed || !l.promoted() {
		t.Fatalf("both nodes of cluster-1 are dark and nothing was promoted: %+v", c)
	}
	an := l.w.Cluster("cluster-1").GetAnnotations()
	if an["cnpg.io/reconciliationLoop"] != "disabled" || an["cnpg.io/hibernation"] != "on" {
		t.Fatalf("a dark cluster-1 must stay fenced: %v", an)
	}
	for _, p := range l.w.Pods("cluster-1", "cluster-1") {
		if p.DeletionTimestamp == nil {
			t.Fatalf("%s is not marked for deletion, it would survive the node's return", p.Name)
		}
	}
}

func TestANodeThatGoesDarkDuringTheRunDoesNotStopIt(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.keepTerminating("n1")
	l.run(d, 32, allDown)
	if c := l.claim(); c == nil || c.State != store.ClaimOpen {
		t.Fatalf("expected an open claim, got %+v", c)
	}
	l.w.SetNodeReady("n1", false, l.clock)
	l.run(d, 60, allDown)
	if c := l.claim(); c.State != store.ClaimClosed || !l.promoted() {
		t.Fatalf("claim %+v", c)
	}
}

func TestANodeNotReadyButReportingHoldsBeforeTheFence(t *testing.T) {
	l := newLab(t)
	l.w.SetNodeStatus("n2", corev1.ConditionFalse, l.clock)
	l.run(l.decider("decider-0"), 120, allDown)
	if c := l.claim(); c == nil || c.State != store.ClaimOpen || c.Step != store.StepClaimed {
		t.Fatalf("claim %+v", c)
	}
	if n := len(l.w.Pods("cluster-1", "cluster-1")); n != 2 || l.promoted() {
		t.Fatalf("cluster-1 was touched with a fence that could not finish, %d pods left", n)
	}
	if l.m.Count("bedrock_failover_page") == 0 {
		t.Fatal("no page")
	}
}

func TestPodsThatNeverGoAwayHalt(t *testing.T) {
	l := newLab(t)
	l.w.Kube.PrependReactor("delete", "pods", func(k8stesting.Action) (bool, runtime.Object, error) { return true, nil, nil })
	l.run(l.decider("decider-0"), 200, allDown)
	if c := l.claim(); c == nil || c.State != store.ClaimHalted {
		t.Fatalf("claim %+v", c)
	}
	if l.promoted() {
		t.Fatal("promoted while old instance pods still existed")
	}
}

func TestNoReadyLiveReplicaTouchesNothing(t *testing.T) {
	l := newLab(t)
	l.w.SetStatus("cluster-2", "Cluster in healthy state", 0)
	l.run(l.decider("decider-0"), 120, allDown)
	if l.claim() != nil || len(l.w.Pods("cluster-1", "cluster-1")) != 2 {
		t.Fatal("fenced with nothing to promote")
	}
}

func TestOperatorFailingOverInsideTheClusterWaits(t *testing.T) {
	l := newLab(t)
	l.w.SetStatus("cluster-1", "Failing over", 1)
	l.run(l.decider("decider-0"), 120, allDown)
	if l.claim() != nil {
		t.Fatal("raced CNPG's own failover")
	}
}

func TestPauseHolds(t *testing.T) {
	l := newLab(t)
	obj := l.w.Cluster("cluster-1")
	obj.SetAnnotations(map[string]string{"bedrockctl.com/failover-pause": "true"})
	if _, err := l.w.Dyn.Resource(testenv.Clusters).Namespace("cluster-1").Update(context.Background(), obj, metav1.UpdateOptions{}); err != nil {
		t.Fatal(err)
	}
	l.run(l.decider("decider-0"), 120, allDown)
	if l.claim() != nil {
		t.Fatal("paused cluster failed over")
	}
}

func TestNewLeaderResumesTheSameClaim(t *testing.T) {
	l := newLab(t)
	a := l.decider("decider-0")
	l.run(a, 33, allDown)
	c := l.claim()
	if c == nil || c.Step != store.StepFencing {
		t.Fatalf("expected the fence to be under way, got %+v", c)
	}
	b := l.decider("decider-1")
	l.run(b, 10, allDown)
	c = l.claim()
	if c.State != store.ClaimClosed || c.Decider != "decider-0" || c.Epoch != 1 {
		t.Fatalf("claim %+v", c)
	}
	promotes := 0
	for _, e := range l.journal.events {
		if strings.HasPrefix(e, "patch cluster-2 ") && strings.Contains(e, `"replica":{"enabled":false}`) {
			promotes++
		}
	}
	if promotes != 1 {
		t.Fatalf("%d promotions", promotes)
	}
}

func TestAPodThatMovedAfterTheClaimIsFencedOnItsNewNode(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.run(d, 32, allDown)
	c := l.claim()
	if c == nil || c.Step != store.StepClaimed {
		t.Fatalf("expected a fresh claim, got %+v", c)
	}
	if contains(c.Nodes, "n5") {
		t.Fatalf("n5 ran no instance at claim time: %v", c.Nodes)
	}
	moved, err := l.w.Kube.CoreV1().Pods("cluster-1").Get(context.Background(), "cluster-1-2", metav1.GetOptions{})
	if err != nil {
		t.Fatal(err)
	}
	moved.Spec.NodeName = "n5"
	if err := l.w.Kube.Tracker().Update(podsGVR, moved, "cluster-1"); err != nil {
		t.Fatal(err)
	}
	l.run(d, 1, allDown)
	c = l.claim()
	if c.Step != store.StepFencing || !contains(c.Nodes, "n5") {
		t.Fatalf("the fence will not check the node the pod moved to: step %s nodes %v", c.Step, c.Nodes)
	}
}

func TestVetoBetweenClaimAndFence(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.run(d, 32, allDown)
	if c := l.claim(); c == nil || c.Step != store.StepClaimed {
		t.Fatalf("expected a fresh claim, got %+v", c)
	}
	up := allDown()
	up["n5"] = observe.BallotUp
	l.vote(up)
	l.run(d, 1, nil)
	c := l.claim()
	if c.State != store.ClaimClosed || !strings.Contains(c.Reason, "vetoed") || len(l.w.Pods("cluster-1", "cluster-1")) != 2 {
		t.Fatalf("claim %+v", c)
	}
	l.run(d, 31, allDown)
	if c := l.claim(); c.Epoch != 2 {
		t.Fatalf("a vetoed run must not start the cooldown: epoch %d", c.Epoch)
	}
}

func TestANodeThatCameBackBeforeTheFenceStartsTheRunOver(t *testing.T) {
	l := newLab(t)
	l.approve = false
	d := l.decider("decider-0")
	l.run(d, 40, allDown)
	l.clock = l.clock.Add(10 * time.Second)
	l.w.SetNodeReady("n1", true, l.clock)
	l.approve = true
	l.run(d, 5, allDown)
	if c := l.claim(); c.Epoch != 1 || c.State != store.ClaimClosed || !strings.Contains(c.Reason, "became Ready again") || len(l.w.Pods("cluster-1", "cluster-1")) != 2 {
		t.Fatalf("claim %+v", c)
	}
	l.run(d, 60, allDown)
	if c := l.claim(); c.Epoch != 2 || c.State != store.ClaimClosed || !l.promoted() {
		t.Fatalf("the next run did not finish: %+v", c)
	}
}

func TestPrimaryPodMissingRefusesToClaim(t *testing.T) {
	l := newLab(t)
	if err := l.w.Kube.Tracker().Delete(podsGVR, "cluster-1", "cluster-1-1"); err != nil {
		t.Fatal(err)
	}
	l.run(l.decider("decider-0"), 120, allDown)
	if l.claim() != nil {
		t.Fatal("claimed while the old primary's pod was missing from the API")
	}
}

func TestLosingTheLeaseFreezesAnOpenClaim(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.run(d, 32, allDown)
	before := l.claim()
	if before == nil || before.Step != store.StepClaimed {
		t.Fatalf("expected a fresh claim, got %+v", before)
	}
	l.leader = false
	l.run(d, 60, allDown)
	if c := l.claim(); c.Step != before.Step || c.State != store.ClaimOpen || len(l.w.Pods("cluster-1", "cluster-1")) != 2 {
		t.Fatalf("a decider without the lease moved the claim: %+v", c)
	}
}

func TestNoApprovalNoFence(t *testing.T) {
	l := newLab(t)
	l.approve = false
	l.run(l.decider("decider-0"), 400, allDown)
	if c := l.claim(); c == nil || len(l.w.Pods("cluster-1", "cluster-1")) != 2 || l.promoted() {
		t.Fatalf("acted without the verifier's approval: %+v", c)
	}
}

func TestATimedOutClaimIsTriedAgainAndPages(t *testing.T) {
	l := newLab(t)
	l.approve = false
	d := l.decider("decider-0")
	l.run(d, 335, allDown)
	c := l.claim()
	if c == nil || c.State != store.ClaimClosed || c.Timeouts != 1 || c.Epoch != 1 {
		t.Fatalf("a claim with no approval must close after the timeout: %+v", c)
	}
	if l.m.Count("bedrock_failover_page") == 0 {
		t.Fatal("no page after a timed out claim")
	}
	l.run(d, 60, allDown)
	if c = l.claim(); c.State != store.ClaimOpen || c.Epoch != 2 || c.Timeouts != 1 {
		t.Fatalf("no second claim after a timeout: %+v", c)
	}
	if l.m.Count("bedrock_failover_page") == 0 {
		t.Fatal("the page went away while the second claim waits")
	}
	l.approve = true
	l.run(d, 30, allDown)
	if c = l.claim(); c.State != store.ClaimClosed || !l.promoted() {
		t.Fatalf("the second claim was approved and did not finish: %+v", c)
	}
}

func TestARecoveryAfterATimeoutClearsThePage(t *testing.T) {
	l := newLab(t)
	l.approve = false
	d := l.decider("decider-0")
	l.run(d, 380, allDown)
	l.run(d, 5, func() map[string]observe.Ballot {
		return map[string]observe.Ballot{"n2": observe.BallotUp, "n3": observe.BallotUp, "n4": observe.BallotUp, "n5": observe.BallotUp}
	})
	if c := l.claim(); c.State != store.ClaimClosed || c.Timeouts != 0 || l.promoted() {
		t.Fatalf("claim %+v", c)
	}
	if n := l.m.Count("bedrock_failover_page"); n != 0 {
		t.Fatalf("%d pages for a healthy primary", n)
	}
}

func TestAFenceStartedLateIsNotCutOffByTheClaimTimeout(t *testing.T) {
	l := newLab(t)
	l.approve = false
	d := l.decider("decider-0")
	l.run(d, 325, allDown)
	l.approve = true
	l.run(d, 30, allDown)
	if c := l.claim(); c.State != store.ClaimClosed || c.Epoch != 1 || !l.promoted() {
		t.Fatalf("approved just before the timeout and never finished: %+v", c)
	}
}

func TestRevokedApprovalClosesTheClaim(t *testing.T) {
	l := newLab(t)
	l.approve = false
	d := l.decider("decider-0")
	l.run(d, 32, allDown)
	c := l.claim()
	if c == nil || c.Step != store.StepClaimed {
		t.Fatalf("claim %+v", c)
	}
	if err := l.st.SetApproval(context.Background(), target, store.Approval{State: store.ApprovalRevoked, Epoch: c.Epoch}); err != nil {
		t.Fatal(err)
	}
	l.run(d, 3, allDown)
	c = l.claim()
	if c.State != store.ClaimClosed || !strings.Contains(c.Reason, "revoked") || len(l.w.Pods("cluster-1", "cluster-1")) != 2 {
		t.Fatalf("claim %+v", c)
	}
}

func TestAnApprovalForAnotherEpochIsNotPermission(t *testing.T) {
	l := newLab(t)
	l.approve = false
	d := l.decider("decider-0")
	if err := l.st.SetApproval(context.Background(), target, store.Approval{State: store.ApprovalValid, Epoch: 7}); err != nil {
		t.Fatal(err)
	}
	l.run(d, 60, allDown)
	if len(l.w.Pods("cluster-1", "cluster-1")) != 2 {
		t.Fatal("fenced on an approval for another epoch")
	}
}

func TestALiarsUnprovenUpDoesNotVeto(t *testing.T) {
	l := newLab(t)
	l.liars = map[string]bool{"n5": true}
	d := l.decider("decider-0")
	l.run(d, 45, func() map[string]observe.Ballot {
		b := allDown()
		b["n5"] = observe.BallotUp
		return b
	})
	if c := l.claim(); c == nil || !l.promoted() {
		t.Fatalf("a liar's up without proof blocked the failover: %+v", c)
	}
}

func TestEveryWriteCarriesTheEpoch(t *testing.T) {
	l := newLab(t)
	l.run(l.decider("decider-0"), 45, allDown)
	n := 0
	for _, e := range l.journal.events {
		if strings.HasPrefix(e, "patch ") {
			n++
			if !strings.Contains(e, `"bedrockctl.com/failover-epoch":"1"`) {
				t.Fatalf("write without the epoch: %s", e)
			}
		}
	}
	if n < 3 {
		t.Fatalf("only %d writes seen", n)
	}
}

func TestOneObserverOfANodeCannotVoteItDown(t *testing.T) {
	l := newLab(t)
	l.split = map[string]observe.Ballot{"n2": observe.BallotAbstain, "n3": observe.BallotAbstain, "n4": observe.BallotAbstain}
	l.run(l.decider("decider-0"), 45, allDown)
	if c := l.claim(); c != nil {
		t.Fatalf("one observer per node voted the target down: %+v", c)
	}
}

func TestAMissingObserverMakesItsNodeAbstain(t *testing.T) {
	l := newLab(t)
	l.split = map[string]observe.Ballot{"n2": "", "n3": "", "n4": ""}
	l.run(l.decider("decider-0"), 45, allDown)
	if c := l.claim(); c != nil {
		t.Fatalf("a node with one observer counted as down: %+v", c)
	}
}

func TestOneProvenUpFromOneObserverVetoes(t *testing.T) {
	l := newLab(t)
	l.split = map[string]observe.Ballot{"n5": observe.BallotUp}
	l.run(l.decider("decider-0"), 45, allDown)
	if c := l.claim(); c != nil {
		t.Fatalf("a signed up from one observer did not stop it: %+v", c)
	}
}

func (l *lab) halt(on bool) {
	if err := l.st.PutHalts(context.Background(), map[string]bool{target: on}); err != nil {
		l.t.Fatal(err)
	}
}

func TestCheckerHaltStopsAClaim(t *testing.T) {
	l := newLab(t)
	l.approve = false
	d := l.decider("decider-0")
	l.run(d, 32, allDown)
	if c := l.claim(); c == nil || c.State != store.ClaimOpen {
		t.Fatalf("expected an open claim, got %+v", c)
	}
	l.approve = true
	l.halt(true)
	l.run(d, 5, allDown)
	if c := l.claim(); c.State != store.ClaimClosed || !strings.Contains(c.Reason, "checker") {
		t.Fatalf("the checker's halt did not stop the claim: %+v", c)
	}
	if l.journal.index("patch cluster-1") >= 0 {
		t.Fatal("fenced while the checker held everything")
	}
}

func TestCheckerHaltStopsNewClaims(t *testing.T) {
	l := newLab(t)
	l.halt(true)
	l.run(l.decider("decider-0"), 45, allDown)
	if c := l.claim(); c != nil {
		t.Fatalf("claimed while the checker held everything: %+v", c)
	}
}

func TestStaleRoundsDoNotFence(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.approve = false
	l.run(d, 32, allDown)
	l.approve = true
	l.verifier()
	l.verify = false
	l.clock = l.clock.Add(25 * time.Second)
	l.run(d, 30, allDown)
	if l.journal.index("patch cluster-1") >= 0 {
		t.Fatal("fenced on an approval while the verifier had stopped closing rounds")
	}
	l.verify = true
	l.run(d, 20, allDown)
	if l.journal.index("patch cluster-1") < 0 {
		t.Fatal("never fenced once the verifier came back")
	}
}

func TestTheClaimNamesTheInstanceThatDied(t *testing.T) {
	l := newLab(t)
	l.approve = false
	l.run(l.decider("decider-0"), 32, allDown)
	if c := l.claim(); c == nil || c.Instance != "cluster-1-1" {
		t.Fatalf("claim %+v", c)
	}
}

func TestCnpgMovingThePrimaryClosesTheClaimWithoutAFence(t *testing.T) {
	l := newLab(t)
	l.approve = false
	d := l.decider("decider-0")
	l.run(d, 32, allDown)
	obj := l.w.Cluster("cluster-1")
	_ = unstructured.SetNestedField(obj.Object, "cluster-1-2", "status", "currentPrimary")
	if _, err := l.w.Dyn.Resource(testenv.Clusters).Namespace("cluster-1").Update(context.Background(), obj, metav1.UpdateOptions{}); err != nil {
		t.Fatal(err)
	}
	l.approve = true
	l.run(d, 5, allDown)
	if c := l.claim(); c.State != store.ClaimClosed || !strings.Contains(c.Reason, "cnpg moved") {
		t.Fatalf("claim %+v", c)
	}
	if l.journal.index("patch cluster-1") >= 0 {
		t.Fatal("fenced after cnpg had already promoted a standby")
	}
}

func TestReadyStandbysGiveCnpgItsMinute(t *testing.T) {
	l := newLab(t)
	ctx := context.Background()
	p, err := l.w.Kube.CoreV1().Pods("cluster-1").Get(ctx, "cluster-1-2", metav1.GetOptions{})
	if err != nil {
		t.Fatal(err)
	}
	p.Status.Conditions = []corev1.PodCondition{{Type: corev1.PodReady, Status: corev1.ConditionTrue}}
	if _, err := l.w.Kube.CoreV1().Pods("cluster-1").UpdateStatus(ctx, p, metav1.UpdateOptions{}); err != nil {
		t.Fatal(err)
	}
	l.approve = false
	d := l.decider("decider-0")
	l.run(d, 45, allDown)
	if c := l.claim(); c != nil {
		t.Fatalf("claimed after 45s with a ready standby: %+v", c)
	}
	l.run(d, 20, allDown)
	if c := l.claim(); c == nil {
		t.Fatal("never claimed after the cnpg minute")
	}
}

func (l *lab) fenced(cluster string) bool {
	return act.New(l.w.Dyn, l.w.Kube, act.DefaultConfig()).Fenced(l.w.Cluster(cluster))
}

// model/HalfFence.tla, HalfFenceSaveAfter: the annotation lands, the pod delete fails, an up arrives, and the
// claim must not close with the cluster left fenced and unwatched.
func TestAHalfDoneFenceIsNeverOrphaned(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.w.Kube.PrependReactor("delete", "pods", func(a k8stesting.Action) (bool, runtime.Object, error) {
		if a.GetNamespace() == "cluster-1" {
			return true, nil, errors.New("apiserver hiccup")
		}
		return false, nil, nil
	})
	up := allDown()
	up["n5"] = observe.BallotUp
	for i := 0; i < 200; i++ {
		ballots := allDown
		if l.fenced("cluster-1") {
			ballots = func() map[string]observe.Ballot { return up }
		}
		l.run(d, 1, ballots)
		if c := l.claim(); l.fenced("cluster-1") && (c == nil || c.State == store.ClaimClosed) {
			t.Fatalf("cluster-1 is fenced and no open or halted claim owns it: %+v", c)
		}
	}
	if c := l.claim(); c == nil || c.State != store.ClaimHalted {
		t.Fatalf("a fence that cannot finish must halt and page, got %+v", c)
	}
}

func TestAFencedClusterNobodyOwnsPages(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	obj := l.w.Cluster("cluster-1")
	cfg := act.DefaultConfig()
	obj.SetAnnotations(map[string]string{cfg.ReconcileAnnotation: cfg.ReconcileDisabled})
	if _, err := l.w.Dyn.Resource(testenv.Clusters).Namespace("cluster-1").Update(context.Background(), obj, metav1.UpdateOptions{}); err != nil {
		t.Fatal(err)
	}
	l.run(d, 1, nil)
	if v, ok := l.m.Get("bedrock_failover_page", map[string]string{"target": target, "reason": "fenced with no failover that owns the fence, nothing watches it: a human must look"}); !ok || v != 1 {
		t.Fatal("a fenced cluster with no claim did not page")
	}
}

func TestALabelSayingFencedOnALiveClusterPages(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	obj := l.w.Cluster("cluster-1")
	obj.SetLabels(map[string]string{"bedrockctl.com/db-role": "fenced"})
	if _, err := l.w.Dyn.Resource(testenv.Clusters).Namespace("cluster-1").Update(context.Background(), obj, metav1.UpdateOptions{}); err != nil {
		t.Fatal(err)
	}
	l.run(d, 45, allDown)
	if c := l.claim(); c != nil {
		t.Fatalf("a cluster labelled fenced without the fence was acted on: %+v", c)
	}
	if v, ok := l.m.Get("bedrock_failover_page", map[string]string{"target": target, "reason": "labelled fenced but not fenced, not deciding: a human must look"}); !ok || v != 1 {
		t.Fatal("a cluster labelled fenced without the fence did not page")
	}
}

func (l *lab) readyStandby() {
	ctx := context.Background()
	p, err := l.w.Kube.CoreV1().Pods("cluster-1").Get(ctx, "cluster-1-2", metav1.GetOptions{})
	if err != nil {
		l.t.Fatal(err)
	}
	p.Status.Conditions = []corev1.PodCondition{{Type: corev1.PodReady, Status: corev1.ConditionTrue}}
	if _, err := l.w.Kube.CoreV1().Pods("cluster-1").UpdateStatus(ctx, p, metav1.UpdateOptions{}); err != nil {
		l.t.Fatal(err)
	}
}

// An unreadable count must not read as zero: zero skips the minute cnpg gets to promote its own standby.
func TestAFailedStandbyCountDecidesNothing(t *testing.T) {
	l := newLab(t)
	l.readyStandby()
	d := l.decider("decider-0")
	l.w.Kube.PrependReactor("list", "pods", func(a k8stesting.Action) (bool, runtime.Object, error) {
		if a.GetNamespace() == "cluster-1" && strings.Contains(string(debug.Stack()), "ReadyStandbys") {
			return true, nil, errors.New("apiserver hiccup")
		}
		return false, nil, nil
	})
	l.run(d, 120, allDown)
	if c := l.claim(); c != nil {
		t.Fatalf("claimed on a standby count it could not read: %+v", c)
	}
}

func TestAFailedPrimaryPodLookupDecidesNothing(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.w.Kube.PrependReactor("get", "pods", func(a k8stesting.Action) (bool, runtime.Object, error) {
		if a.GetNamespace() == "cluster-1" {
			return true, nil, errors.New("apiserver hiccup")
		}
		return false, nil, nil
	})
	l.run(d, 120, allDown)
	if c := l.claim(); c != nil {
		t.Fatalf("claimed without knowing which node runs the primary: %+v", c)
	}
}

func TestAFencedClusterIsNoLongerWatched(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	watched := func(ns string) bool {
		_, ok := l.m.Get("bedrock_failover_watched", map[string]string{"cluster_namespace": ns})
		return ok
	}
	l.run(d, 1, nil)
	if !watched("cluster-1") || !watched("cluster-2") || !watched("cluster-3") {
		t.Fatal("every cluster of the family is watched")
	}
	l.run(d, 60, allDown)
	if watched("cluster-1") || !watched("cluster-2") {
		t.Fatal("after the failover cluster-1 is fenced and cluster-2 is the primary")
	}
}

func TestAFamilyWithNoLiveReplicaIsReported(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	l.run(d, 1, nil)
	if l.m.Count("bedrock_failover_no_live_replica") != 0 {
		t.Fatal("cluster-1 has a ready live replica, nothing to report")
	}
	l.w.SetStatus("cluster-2", "Cluster in healthy state", 0)
	l.run(d, 1, nil)
	if v, ok := l.m.Get("bedrock_failover_no_live_replica", map[string]string{"target": target}); !ok || v != 1 {
		t.Fatal("a primary whose live replica has no ready instance must be reported: the next failure has nothing to promote")
	}
	l.w.SetStatus("cluster-2", "Cluster in healthy state", 2)
	l.run(d, 1, nil)
	if l.m.Count("bedrock_failover_no_live_replica") != 0 {
		t.Fatal("the report must clear once a live replica is ready again")
	}
}

// approvedThenOpen leaves a claim approved on round r and the next round open, the way the real verifier
// leaves them, with nothing closing rounds after that.
func (l *lab) approvedThenOpen(d *Decider) (r int64) {
	l.approve = false
	l.run(d, 32, allDown)
	c := l.claim()
	if c == nil || c.Step != store.StepClaimed {
		l.t.Fatalf("expected a fresh claim, got %+v", c)
	}
	l.verify = false
	r = l.round + 1
	ctx := context.Background()
	if err := l.st.SetApproval(ctx, target, store.Approval{State: store.ApprovalValid, Epoch: c.Epoch, Round: r}); err != nil {
		l.t.Fatal(err)
	}
	if err := l.st.PutRound(ctx, store.Round{Number: r + 1, Challenge: "open", Previous: "approved", IssuedAt: l.clock, ValidUps: map[string][]string{target: nil}}); err != nil {
		l.t.Fatal(err)
	}
	l.round = r + 1
	return r
}

func TestAnUpInTheRoundAfterTheApprovalHoldsTheFence(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	r := l.approvedThenOpen(d)
	up := allDown()
	up["n5"] = observe.BallotUp
	l.vote(up)
	l.run(d, 1, nil)
	if c := l.claim(); c.State != store.ClaimOpen || c.Step != store.StepClaimed || l.journal.index("patch cluster-1") >= 0 {
		t.Fatalf("fenced over an up the verifier had not judged yet: %+v", c)
	}
	ctx := context.Background()
	if err := l.st.SetApproval(ctx, target, store.Approval{State: store.ApprovalRevoked, Epoch: l.claim().Epoch, Round: r + 1}); err != nil {
		t.Fatal(err)
	}
	if err := l.st.PutRound(ctx, store.Round{Number: r + 2, Challenge: "next", Previous: "open", IssuedAt: l.clock, ValidUps: map[string][]string{target: {"n5/a", "n5/b"}}}); err != nil {
		t.Fatal(err)
	}
	l.run(d, 1, nil)
	if c := l.claim(); c.State != store.ClaimClosed || len(l.w.Pods("cluster-1", "cluster-1")) != 2 {
		t.Fatalf("claim %+v", c)
	}
}

func TestALiarHoldsTheFenceForOneRoundOnly(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	r := l.approvedThenOpen(d)
	lie := func() map[string]observe.Ballot {
		b := allDown()
		b["n5"] = observe.BallotUp
		return b
	}
	l.run(d, 3, lie)
	if l.claim().Step != store.StepClaimed {
		t.Fatal("did not wait for the verifier to judge the up")
	}
	if err := l.st.PutRound(context.Background(), store.Round{Number: r + 2, Challenge: "next", Previous: "open", IssuedAt: l.clock, ValidUps: map[string][]string{target: nil}}); err != nil {
		t.Fatal(err)
	}
	l.run(d, 1, lie)
	if c := l.claim(); c.Step == store.StepClaimed {
		t.Fatalf("a liar held the fence past one round: %+v", c)
	}
}

func TestNoFenceBeforeTheApprovedRoundIsPublished(t *testing.T) {
	l := newLab(t)
	d := l.decider("decider-0")
	r := l.approvedThenOpen(d)
	if err := l.st.PutRound(context.Background(), store.Round{Number: r, Challenge: "approved", IssuedAt: l.clock, ValidUps: map[string][]string{target: nil}}); err != nil {
		t.Fatal(err)
	}
	l.run(d, 1, allDown)
	if c := l.claim(); c.Step != store.StepClaimed {
		t.Fatalf("fenced before the round after the approval was out: %+v", c)
	}
}
