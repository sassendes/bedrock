package decider

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"time"

	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/act"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/decide"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/discovery"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/metrics"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/observe"
	"github.com/sassendes/bedrock/software-defined-datacenter/failover/failover-basic/store"

	apierrors "k8s.io/apimachinery/pkg/api/errors"
	metav1 "k8s.io/apimachinery/pkg/apis/meta/v1"
	"k8s.io/apimachinery/pkg/apis/meta/v1/unstructured"
	"k8s.io/client-go/dynamic"
	"k8s.io/client-go/kubernetes"
)

type Config struct {
	Identity           string
	Params             decide.Params
	ObserverSelector   string
	ObserverNamespace  string
	PauseAnnotation    string
	TransitionalPhases []string
	FenceVerifyTimeout time.Duration
	PromoteTimeout     time.Duration
	ClaimTimeout       time.Duration
	ClockOffset        time.Duration
	PerNode            int
	RoundStale         time.Duration
	DarkAfter          time.Duration
}

func DefaultConfig() Config {
	return Config{
		Params:             decide.DefaultParams(),
		ObserverSelector:   "app.kubernetes.io/name=bedrock-observer",
		ObserverNamespace:  "bedrock-failover",
		PauseAnnotation:    "bedrockctl.com/failover-pause",
		TransitionalPhases: []string{"Failing over", "Switchover in progress", "Upgrading cluster", "Primary instance is being restarted in-place", "Primary instance is being restarted without a switchover", "Promoting to primary cluster"},
		FenceVerifyTimeout: time.Minute,
		PromoteTimeout:     5 * time.Minute,
		ClaimTimeout:       5 * time.Minute,
		ClockOffset:        5 * time.Second,
		PerNode:            2,
		RoundStale:         15 * time.Second,
		DarkAfter:          time.Minute,
	}
}

type seen struct {
	seq uint64
	at  time.Time
}

type Decider struct {
	dyn      dynamic.Interface
	kube     kubernetes.Interface
	disc     discovery.Config
	store    *store.Store
	actor    *act.Actor
	cfg      Config
	tracker  *decide.Tracker
	leader   func() bool
	now      func() time.Time
	metrics  *metrics.Registry
	log      *slog.Logger
	freshSeq map[string]seen
	round    seen
}

func New(dyn dynamic.Interface, kube kubernetes.Interface, disc discovery.Config, st *store.Store, actor *act.Actor, cfg Config, leader func() bool, m *metrics.Registry, log *slog.Logger) (*Decider, error) {
	if err := cfg.Params.Check(); err != nil {
		return nil, err
	}
	if cfg.Identity == "" {
		return nil, errors.New("decider identity is empty")
	}
	if cfg.PerNode < 1 || cfg.RoundStale <= 0 {
		return nil, errors.New("observers per node must be at least 1 and the round staleness positive")
	}
	return &Decider{
		dyn: dyn, kube: kube, disc: disc, store: st, actor: actor, cfg: cfg,
		tracker: decide.NewTracker(cfg.Params), leader: leader, now: time.Now, metrics: m, log: log,
		freshSeq: map[string]seen{},
	}, nil
}

// Tick reads everything again from the API: nothing the decider remembers between ticks is trusted
// for safety except vote freshness, which is measured on its own clock.
func (d *Decider) Tick(ctx context.Context) error {
	pages := metrics.NewSet()
	defer func() { d.metrics.Replace("bedrock_failover_page", pages) }()
	if !d.leader() {
		d.metrics.Set("bedrock_failover_leader", nil, 0)
		return nil
	}
	d.metrics.Set("bedrock_failover_leader", nil, 1)
	now := d.now()

	round, err := d.store.GetRound(ctx)
	if err != nil {
		pages.Add(map[string]string{"target": "", "reason": "round unreadable"})
		return err
	}
	approvals, err := d.store.GetApprovals(ctx)
	if err != nil {
		pages.Add(map[string]string{"target": "", "reason": "approvals unreadable"})
		return err
	}
	ballots, err := d.store.ListBallots(ctx)
	if err != nil {
		pages.Add(map[string]string{"target": "", "reason": "votes unreadable"})
		return err
	}
	claims, err := d.store.ListClaims(ctx)
	if err != nil {
		pages.Add(map[string]string{"target": "", "reason": "decision store unreadable"})
		return err
	}
	halts, err := d.store.GetHalts(ctx)
	if err != nil {
		pages.Add(map[string]string{"target": "", "reason": "checker object unreadable"})
		return err
	}
	halted := store.Halted(halts)
	if round != nil && uint64(round.Number) != d.round.seq {
		d.round = seen{seq: uint64(round.Number), at: now}
	}
	d.metrics.Set("bedrock_failover_checker_halts", nil, float64(len(halted)))
	byTarget := map[string]*store.Claim{}
	inWindow := 0
	for _, c := range claims {
		byTarget[c.Target] = c
		if ran(c) && now.Sub(c.StartedAt) < d.cfg.Params.CapWindow {
			inWindow++
		}
		d.metrics.Set("bedrock_failover_epoch", map[string]string{"target": c.Target}, float64(c.Epoch))
	}
	open := metrics.NewSet()
	for _, c := range claims {
		if c.State == store.ClaimOpen {
			open.Add(map[string]string{"target": c.Target, "step": string(c.Step)})
		}
	}
	d.metrics.Replace("bedrock_failover_claim_open", open)
	for _, c := range claims {
		switch c.State {
		case store.ClaimOpen:
			if err := d.advance(ctx, c, ballots, round, approvals[store.ApprovalKey(c.Target)], halted, pages); err != nil {
				d.log.Error("advance claim", "target", c.Target, "step", c.Step, "err", err)
				pages.Add(map[string]string{"target": c.Target, "reason": "step " + string(c.Step) + " failed: " + err.Error()})
			}
		case store.ClaimClosed:
			if c.Step == store.StepClaimed && c.Timeouts > 0 && now.Sub(c.StepAt) < d.cfg.ClaimTimeout {
				pages.Add(map[string]string{"target": c.Target, "reason": timedOut(c)})
			}
		case store.ClaimHalted:
			pages.Add(map[string]string{"target": c.Target, "reason": "halted at " + string(c.Step) + ": " + c.Reason})
		}
	}

	for _, c := range claims {
		if c.Unhealthy != "" {
			d.recheck(ctx, c, round, pages)
		}
	}

	disc, err := discovery.Discover(ctx, d.dyn, d.kube, d.disc)
	if err != nil {
		pages.Add(map[string]string{"target": "", "reason": "discovery failed"})
		return err
	}
	for _, p := range disc.Problems {
		pages.Add(map[string]string{"target": p.Cluster, "reason": p.Reason})
	}

	observerNodes, err := act.ObserverNodes(ctx, d.kube, d.cfg.ObserverNamespace, d.cfg.ObserverSelector, now, d.cfg.DarkAfter)
	if err != nil {
		return err
	}

	var inputs []decide.Input
	families := map[string]discovery.Family{}
	bare := metrics.NewSet()
	watched := metrics.NewSet()
	defer func() {
		d.metrics.Replace("bedrock_failover_no_live_replica", bare)
		d.metrics.Replace("bedrock_failover_watched", watched)
	}()
	for _, f := range disc.Families {
		key := f.Primary.Key()
		obj, err := d.actor.Get(ctx, key)
		if err != nil {
			return err
		}
		c := byTarget[key]
		if f.Primary.Declared == discovery.Fenced && !d.actor.Fenced(obj) {
			pages.Add(map[string]string{"target": key, "reason": "labelled fenced but not fenced, not deciding: a human must look"})
			continue
		}
		if d.actor.Fenced(obj) {
			if c == nil || (c.State == store.ClaimClosed && c.Step == store.StepClaimed) {
				pages.Add(map[string]string{"target": key, "reason": "fenced with no failover that owns the fence, nothing watches it: a human must look"})
			}
			continue
		}
		watched.Add(map[string]string{"cluster_namespace": f.Primary.Namespace})
		for _, m := range append(append([]discovery.Member{}, f.Live...), f.Delayed...) {
			watched.Add(map[string]string{"cluster_namespace": m.Namespace})
		}
		if _, ok := candidate(f); !ok {
			bare.Add(map[string]string{"target": key})
		}
		if c != nil && c.State != store.ClaimClosed {
			continue
		}
		primaryNode, err := d.primaryNode(ctx, f.Primary)
		if err != nil {
			pages.Add(map[string]string{"target": key, "reason": "cannot tell which node runs the primary, not deciding: " + err.Error()})
			continue
		}
		standbys, err := d.actor.ReadyStandbys(ctx, f.Primary)
		if err != nil {
			pages.Add(map[string]string{"target": key, "reason": "cannot count ready standbys, not deciding: " + err.Error()})
			continue
		}
		in := decide.Input{Target: key, Eligible: eligible(observerNodes, primaryNode)}
		in.Observations = d.nodeObservations(key, ballots, round, now)
		in.Paused = obj.GetAnnotations()[d.cfg.PauseAnnotation] == "true"
		in.Transitioning = contains(d.cfg.TransitionalPhases, f.Primary.Phase)
		in.StandbysReady = standbys > 0
		durability, _, _ := unstructured.NestedString(obj.Object, "spec", "postgresql", "synchronous", "dataDurability")
		in.DurabilityRequired = durability == "required"
		if c := byTarget[key]; c != nil && ran(c) {
			in.LastFailover = c.StartedAt
		}
		inputs = append(inputs, in)
		families[key] = f
	}

	for _, v := range d.tracker.Step(now, inputs, inWindow) {
		labels := map[string]string{"target": v.Target}
		d.metrics.Set("bedrock_failover_votes", with(labels, "ballot", "up"), float64(v.Ups))
		d.metrics.Set("bedrock_failover_votes", with(labels, "ballot", "down"), float64(v.Downs))
		d.metrics.Set("bedrock_failover_votes", with(labels, "ballot", "abstain"), float64(v.Abstains))
		d.metrics.Set("bedrock_failover_quorum", labels, float64(v.Q))
		for _, s := range []decide.State{decide.Alive, decide.Suspect, decide.Dead} {
			val := 0.0
			if v.State == s {
				val = 1
			}
			d.metrics.Set("bedrock_failover_state", with(labels, "state", string(s)), val)
		}
		for _, p := range v.Pages {
			pages.Add(map[string]string{"target": v.Target, "reason": p})
		}
		if v.State != decide.Dead {
			continue
		}
		if len(halted) > 0 {
			d.log.Warn("dead but the checker holds everything", "target", v.Target, "checker", halted)
			d.tracker.Clear(v.Target)
			continue
		}
		d.log.Warn("target declared dead", "target", v.Target, "down", v.Downs, "quorum", v.Q)
		if err := d.claim(ctx, families[v.Target], byTarget[v.Target], now); err != nil {
			pages.Add(map[string]string{"target": v.Target, "reason": err.Error()})
		}
		d.tracker.Clear(v.Target)
	}
	return nil
}

// fresh measures a vote's age on the decider's own clock, from the moment its sequence changed.
// A vote seen for the first time has an unknown age and does not count until it changes.
func (d *Decider) fresh(node, target string, seq uint64, now time.Time) bool {
	k := node + "|" + target
	s, ok := d.freshSeq[k]
	switch {
	case !ok:
		d.freshSeq[k] = seen{seq: seq}
		return false
	case s.seq != seq:
		d.freshSeq[k] = seen{seq: seq, at: now}
		return true
	}
	return !s.at.IsZero() && now.Sub(s.at) < d.cfg.Params.Freshness
}

func (d *Decider) nodeObservations(target string, ballots []store.Ballots, round *store.Round, now time.Time) []decide.Observation {
	byNode := map[string][]observe.Ballot{}
	var order []string
	for _, b := range ballots {
		v, ok := b.Votes[target]
		if !ok {
			continue
		}
		if !d.fresh(b.ID(), target, v.Seq, now) {
			continue
		}
		if _, seen := byNode[b.Node]; !seen {
			order = append(order, b.Node)
		}
		byNode[b.Node] = append(byNode[b.Node], proven(round, target, b.ID(), v.Ballot))
	}
	out := make([]decide.Observation, 0, len(order))
	for _, n := range order {
		out = append(out, decide.Observation{Node: n, Ballot: observe.NodeBallot(byNode[n], d.cfg.PerNode), Fresh: true})
	}
	return out
}

// primaryNode is "" only when there is no primary pod to exclude. Any other error is returned: voting
// without knowing the primary's node would let its own node's observers vote on it.
func (d *Decider) primaryNode(ctx context.Context, m discovery.Member) (string, error) {
	if m.CurrentPrimary == "" {
		return "", nil
	}
	pod, err := d.kube.CoreV1().Pods(m.Namespace).Get(ctx, m.CurrentPrimary, metav1.GetOptions{})
	if apierrors.IsNotFound(err) {
		return "", nil
	}
	if err != nil {
		return "", err
	}
	return pod.Spec.NodeName, nil
}

func (d *Decider) currentPrimary(ctx context.Context, target string) (string, error) {
	obj, err := d.actor.Get(ctx, target)
	if err != nil {
		return "", err
	}
	cur, _, _ := unstructured.NestedString(obj.Object, "status", "currentPrimary")
	return cur, nil
}

func timedOut(c *store.Claim) string {
	return fmt.Sprintf("%d claim(s) timed out with no approval, nothing was fenced, trying again", c.Timeouts)
}

// promoted does not wait for the candidate's standbys to be rebuilt. A valid up is a signature made after a
// committed write outside recovery, so it proves the new primary takes writes.
func (d *Decider) promoted(ctx context.Context, c *store.Claim, round *store.Round) (bool, string, error) {
	if ok, _, err := d.actor.Promoted(ctx, c.Candidate); err != nil || ok {
		return ok, "", err
	}
	ok, reason, err := d.actor.PrimaryUp(ctx, c.Candidate)
	if err != nil || !ok {
		return false, reason, err
	}
	if round == nil || d.round.at.IsZero() || d.now().Sub(d.round.at) > d.cfg.RoundStale || len(round.ValidUps[c.Candidate]) == 0 {
		return false, "no signed write from " + c.Candidate + " yet", nil
	}
	return true, "", nil
}

// recheck keeps the page of a promotion that was not healthy in time until the new primary takes writes.
func (d *Decider) recheck(ctx context.Context, c *store.Claim, round *store.Round, pages *metrics.Set) {
	ok, reason, err := d.promoted(ctx, c, round)
	if ok && err == nil {
		if !d.leader() {
			return
		}
		c.Unhealthy = ""
		if err = d.store.Save(ctx, c); err == nil {
			return
		}
		c.Unhealthy = "healthy again"
	}
	if err != nil {
		reason = err.Error()
	}
	pages.Add(map[string]string{"target": c.Target, "reason": "promotion of " + c.Candidate + " not healthy: " + reason})
}

func ran(c *store.Claim) bool { return c.Step != store.StepClaimed }

// proven keeps an up only if the verifier checked its signature last round. A liar's plain up is an abstention.
func proven(round *store.Round, target, observer string, b observe.Ballot) observe.Ballot {
	if b != observe.BallotUp {
		return b
	}
	if round != nil && contains(round.ValidUps[target], observer) {
		return b
	}
	return observe.BallotAbstain
}

func (d *Decider) freshUp(target string, ballots []store.Ballots, round *store.Round, now time.Time) string {
	for _, b := range ballots {
		if v, ok := b.Votes[target]; ok && proven(round, target, b.ID(), v.Ballot) == observe.BallotUp && d.fresh(b.ID(), target, v.Seq, now) {
			return b.ID()
		}
	}
	return ""
}

func (d *Decider) unprovenUp(target string, ballots []store.Ballots, round *store.Round, now time.Time) string {
	for _, b := range ballots {
		if v, ok := b.Votes[target]; ok && v.Ballot == observe.BallotUp && !contains(round.ValidUps[target], b.ID()) && d.fresh(b.ID(), target, v.Seq, now) {
			return b.ID()
		}
	}
	return ""
}

func eligible(nodes []string, exclude string) []string {
	var out []string
	for _, n := range nodes {
		if n != exclude {
			out = append(out, n)
		}
	}
	return out
}

func union(a, b []string) []string {
	out := append([]string(nil), a...)
	for _, n := range b {
		if !contains(out, n) {
			out = append(out, n)
		}
	}
	return out
}

func candidate(f discovery.Family) (discovery.Member, bool) {
	for _, m := range f.Live {
		if m.ReadyInstances > 0 {
			return m, true
		}
	}
	return discovery.Member{}, false
}

// claim opens the run. Delayed and DR members are never promoted automatically.
func (d *Decider) claim(ctx context.Context, f discovery.Family, prev *store.Claim, now time.Time) error {
	target := f.Primary.Key()
	cand, ok := candidate(f)
	if !ok {
		return errors.New("dead but no ready live replica to promote, not touching anything")
	}
	pods, nodes, err := d.actor.Instances(ctx, target)
	if err != nil {
		return err
	}
	if f.Primary.CurrentPrimary == "" || !contains(pods, f.Primary.CurrentPrimary) {
		return fmt.Errorf("the old primary's pod %q is not in the API, it may still run on a node nobody can see", f.Primary.CurrentPrimary)
	}
	var followers []string
	for _, group := range [][]discovery.Member{f.Live, f.Delayed} {
		for _, m := range group {
			if m.Key() != cand.Key() {
				followers = append(followers, m.Key())
			}
		}
	}
	epoch := int64(1)
	if prev != nil {
		epoch = prev.Epoch + 1
	}
	timeouts := 0
	if prev != nil && prev.Step == store.StepClaimed && now.Sub(prev.StepAt) < d.cfg.ClaimTimeout {
		timeouts = prev.Timeouts
	}
	c := &store.Claim{
		Target: target, Epoch: epoch, State: store.ClaimOpen, Step: store.StepClaimed, Decider: d.cfg.Identity, Instance: f.Primary.CurrentPrimary,
		Candidate: cand.Key(), Followers: followers, Nodes: nodes, StartedAt: now, StepAt: now,
		Times: map[string]string{}, Timeouts: timeouts,
	}
	if !d.leader() {
		return errors.New("lost the lease before claiming")
	}
	if err := d.store.Open(ctx, c, prev); err != nil {
		return fmt.Errorf("claim: %w", err)
	}
	d.log.Warn("claimed failover", "target", target, "epoch", epoch, "candidate", c.Candidate, "nodes", nodes)
	return nil
}

func (d *Decider) move(ctx context.Context, c *store.Claim, to store.Step) error {
	now := d.now()
	c.Times[string(c.Step)+"→"+string(to)] = now.Sub(c.StepAt).Round(time.Millisecond).String()
	c.Step, c.StepAt = to, now
	if to == store.StepFlipped {
		c.Times["clients"] = now.Sub(c.StartedAt).Round(time.Millisecond).String()
	}
	if to == store.StepRepointed {
		c.State = store.ClaimClosed
		c.Times["total"] = now.Sub(c.StartedAt).Round(time.Millisecond).String()
	}
	return d.store.Save(ctx, c)
}

// stop closes a run that never fenced. Nothing was touched, so the next one may open as soon as the rule allows.
func (d *Decider) stop(ctx context.Context, c *store.Claim, reason string, timeouts int) error {
	c.State, c.Reason, c.StepAt, c.Timeouts = store.ClaimClosed, reason, d.now(), timeouts
	d.log.Warn("claim closed before the fence", "target", c.Target, "epoch", c.Epoch, "reason", reason)
	return d.store.Save(ctx, c)
}

func (d *Decider) halt(ctx context.Context, c *store.Claim, reason string) error {
	c.State, c.Reason = store.ClaimHalted, reason
	d.log.Error("failover halted", "target", c.Target, "step", c.Step, "reason", reason)
	return d.store.Save(ctx, c)
}

// advance moves an open claim one step. Any decider holding the lease resumes the claim the same way,
// since every step is fixed in the claim and safe to repeat.
func (d *Decider) advance(ctx context.Context, c *store.Claim, ballots []store.Ballots, round *store.Round, approval store.Approval, halted []string, pages *metrics.Set) error {
	if !d.leader() {
		return nil
	}
	now := d.now()
	switch c.Step {
	case store.StepClaimed:
		if now.Sub(c.StartedAt) > d.cfg.ClaimTimeout {
			return d.stop(ctx, c, "timed out with no approval", c.Timeouts+1)
		}
		if c.Timeouts > 0 {
			pages.Add(map[string]string{"target": c.Target, "reason": timedOut(c)})
		}
		if approval.Epoch == c.Epoch && approval.State == store.ApprovalRevoked {
			return d.stop(ctx, c, "the verifier revoked the approval: the database proved it is alive", 0)
		}
		if len(halted) > 0 {
			return d.stop(ctx, c, "the checker saw the database up while the normal path was down: "+strings.Join(halted, ", "), 0)
		}
		if cur, err := d.currentPrimary(ctx, c.Target); err != nil {
			return err
		} else if cur != c.Instance {
			return d.stop(ctx, c, "cnpg moved the primary from "+c.Instance+" to "+cur+", nothing to fence", 0)
		}
		if up := d.freshUp(c.Target, ballots, round, d.now()); up != "" {
			return d.stop(ctx, c, "vetoed before the fence: fresh up from "+up, 0)
		}
		if approval.Epoch != c.Epoch || approval.State != store.ApprovalValid {
			pages.Add(map[string]string{"target": c.Target, "reason": "waiting for the verifier's approval"})
			return nil
		}
		if d.round.at.IsZero() || now.Sub(d.round.at) > d.cfg.RoundStale || round == nil || now.Sub(round.IssuedAt) > d.cfg.RoundStale+d.cfg.ClockOffset {
			d.log.Warn("approved but the verifier stopped closing rounds, not fencing on a stale view", "target", c.Target)
			return nil
		}
		// The verifier writes the approval before it publishes the next round, so until that round shows up
		// the ups proven on the approved round are not visible here yet.
		if round.Number <= approval.Round {
			pages.Add(map[string]string{"target": c.Target, "reason": "waiting for the round after the approval"})
			return nil
		}
		// An up the verifier has not proven yet may be the primary coming back. In the first round after the
		// approval it holds the fence until the verifier has judged it, so a liar costs one round and no more.
		if up := d.unprovenUp(c.Target, ballots, round, now); up != "" && round.Number <= approval.Round+1 {
			d.log.Warn("approved but an up waits for the verifier, not fencing yet", "target", c.Target, "by", up)
			pages.Add(map[string]string{"target": c.Target, "reason": "an up from " + up + " waits for the verifier"})
			return nil
		}
		// Reconciliation was still on since the claim, so an instance pod may have moved. Every node that
		// runs one now joins the list the fence is verified on.
		_, nodes, err := d.actor.Instances(ctx, c.Target)
		if err != nil {
			return err
		}
		c.Nodes = union(c.Nodes, nodes)
		can, came, reason, err := d.actor.CanFence(ctx, c.Nodes, c.StartedAt.Add(-d.cfg.ClockOffset))
		if err != nil {
			return err
		}
		if came {
			return d.stop(ctx, c, reason+", nothing was fenced", 0)
		}
		if !can {
			pages.Add(map[string]string{"target": c.Target, "reason": "approved but the fence could not finish: " + reason})
			return nil
		}
		// The step is saved before the cluster is touched: once a fence annotation can exist, no path
		// above can close the claim and leave the cluster fenced with nothing watching it.
		return d.move(ctx, c, store.StepFencing)

	case store.StepFencing:
		if err := d.actor.Fence(ctx, c.Target, c.Epoch); err != nil {
			if now.Sub(c.StepAt) > d.cfg.FenceVerifyTimeout {
				return d.halt(ctx, c, "fence could not be applied: "+err.Error())
			}
			return err
		}
		ok, reason, err := d.actor.VerifyFence(ctx, c.Target, c.Nodes, c.StartedAt.Add(-d.cfg.ClockOffset))
		if err != nil {
			return err
		}
		if !ok {
			if now.Sub(c.StepAt) > d.cfg.FenceVerifyTimeout {
				return d.halt(ctx, c, "fence unverified: "+reason)
			}
			pages.Add(map[string]string{"target": c.Target, "reason": "waiting for fence: " + reason})
			return nil
		}
		return d.move(ctx, c, store.StepFenced)

	case store.StepFenced:
		ok, reason, err := d.actor.VerifyFence(ctx, c.Target, c.Nodes, c.StartedAt.Add(-d.cfg.ClockOffset))
		if err != nil {
			return err
		}
		if !ok {
			return d.halt(ctx, c, "fence no longer holds before promote: "+reason)
		}
		if err := d.actor.Promote(ctx, c.Candidate, c.Epoch); err != nil {
			return err
		}
		return d.move(ctx, c, store.StepPromoting)

	case store.StepPromoting:
		ok, reason, err := d.promoted(ctx, c, round)
		if err != nil {
			return err
		}
		if !ok {
			if now.Sub(c.StepAt) <= d.cfg.PromoteTimeout {
				return nil
			}
			c.Notes = append(c.Notes, "promotion not healthy after "+d.cfg.PromoteTimeout.String()+": "+reason+"; flipping anyway, the old primary is fenced")
			c.Unhealthy = reason
		}
		return d.move(ctx, c, store.StepPromoted)

	case store.StepPromoted:
		flipped, err := d.actor.Flip(ctx, c.Target, c.Candidate, c.Epoch)
		if err != nil {
			return err
		}
		c.Notes = append(c.Notes, "flipped "+strings.Join(flipped, ", "))
		d.log.Warn("clients moved", "target", c.Target, "new", c.Candidate, "epoch", c.Epoch)
		return d.move(ctx, c, store.StepFlipped)

	case store.StepFlipped, store.StepRepointed:
		// Up to 0.7 a run repointed before it flipped. One left open there still has to move the clients.
		if c.Step == store.StepRepointed {
			flipped, err := d.actor.Flip(ctx, c.Target, c.Candidate, c.Epoch)
			if err != nil {
				return err
			}
			c.Notes = append(c.Notes, "flipped "+strings.Join(flipped, ", "))
		}
		var notes []string
		waiting := false
		for _, f := range c.Followers {
			ok, msg, err := d.actor.Repoint(ctx, f, c.Candidate, c.Epoch)
			if apierrors.IsNotFound(err) {
				ok, msg, err = true, f+" is gone, nothing to repoint", nil
			}
			if err != nil {
				msg = "cannot repoint " + f + ", trying again: " + err.Error()
			}
			if err != nil || !ok {
				waiting = true
				pages.Add(map[string]string{"target": f, "reason": msg})
				continue
			}
			notes = append(notes, msg)
		}
		if waiting {
			return nil
		}
		c.Notes = append(c.Notes, notes...)
		d.log.Warn("failover done", "target", c.Target, "new", c.Candidate, "epoch", c.Epoch)
		return d.move(ctx, c, store.StepRepointed)
	}
	return d.halt(ctx, c, "unknown step "+string(c.Step))
}

func with(l map[string]string, k, v string) map[string]string {
	out := map[string]string{k: v}
	for a, b := range l {
		out[a] = b
	}
	return out
}

func contains(xs []string, x string) bool {
	for _, v := range xs {
		if v == x {
			return true
		}
	}
	return false
}
