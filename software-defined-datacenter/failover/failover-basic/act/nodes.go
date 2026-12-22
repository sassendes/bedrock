package act

import (
	"context"
	"sort"
	"time"

	corev1 "k8s.io/api/core/v1"
	metav1 "k8s.io/apimachinery/pkg/apis/meta/v1"
	"k8s.io/client-go/kubernetes"
)

type NodeState string

const (
	NodeUp       NodeState = "ready"
	NodeNotReady NodeState = "not ready but still reporting"
	NodeDark     NodeState = "dark"
)

// StateOf tells a node that stopped reporting from one whose kubelet itself says it is not ready. Only the
// first is dark: the second still answers, so its pods can be confirmed stopped. A nil node is gone.
func StateOf(n *corev1.Node) (NodeState, time.Time) {
	if n == nil {
		return NodeDark, time.Time{}
	}
	for _, c := range n.Status.Conditions {
		if c.Type != corev1.NodeReady {
			continue
		}
		switch c.Status {
		case corev1.ConditionTrue:
			return NodeUp, c.LastTransitionTime.Time
		case corev1.ConditionUnknown:
			return NodeDark, c.LastTransitionTime.Time
		}
		return NodeNotReady, c.LastTransitionTime.Time
	}
	return NodeNotReady, time.Time{}
}

func DarkFor(n *corev1.Node, now time.Time, after time.Duration) bool {
	state, since := StateOf(n)
	return state == NodeDark && now.Sub(since) >= after
}

// ObserverNodes are the nodes whose observers have a vote. A node dark for long enough has none: its
// observers cannot answer, and counting them as silent would block every failover of a lost zone.
func ObserverNodes(ctx context.Context, kube kubernetes.Interface, namespace, selector string, now time.Time, darkAfter time.Duration) ([]string, error) {
	pods, err := kube.CoreV1().Pods(namespace).List(ctx, metav1.ListOptions{LabelSelector: selector})
	if err != nil {
		return nil, err
	}
	nodes, err := kube.CoreV1().Nodes().List(ctx, metav1.ListOptions{})
	if err != nil {
		return nil, err
	}
	byName := map[string]*corev1.Node{}
	for i := range nodes.Items {
		byName[nodes.Items[i].Name] = &nodes.Items[i]
	}
	set := map[string]bool{}
	for _, p := range pods.Items {
		if p.Spec.NodeName == "" || p.DeletionTimestamp != nil || p.Status.Phase != corev1.PodRunning {
			continue
		}
		if !DarkFor(byName[p.Spec.NodeName], now, darkAfter) {
			set[p.Spec.NodeName] = true
		}
	}
	out := make([]string, 0, len(set))
	for n := range set {
		out = append(out, n)
	}
	sort.Strings(out)
	return out, nil
}
