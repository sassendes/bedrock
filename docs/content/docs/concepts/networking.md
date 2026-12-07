---
aliases: ["/concepts/networking/"]
title: "Networking"
weight: 4
description: "How traffic moves inside a tenant cluster and how network policy decides what is allowed."
---

Inside a tenant, Cilium handles every packet between pods. It does three jobs: it routes pod traffic, it load balances Kubernetes services in place of kube-proxy, and it enforces network policy.

## Default deny

A cluster-wide policy selects every pod in every namespace with no exception. Once a pod is selected by any policy, Cilium drops all traffic to and from it that no policy allows. The cluster-wide policy allows one thing only: DNS lookups to the cluster DNS server. Nothing comes in, not even from the node.

The cluster-wide policy selects only endpoints that carry a namespace label, which every pod does. Cilium's own health and ingress endpoints carry none, so they are left alone and `cilium-health` keeps working.

Each pod then gets its own rules in its namespace's `CiliumNetworkPolicy`. Every rule selects pods by their own labels and never the whole namespace, so a pod gets only the flows it needs. Kubelet probes are opened per pod on the probe ports that pod declares. Policies only add allows, so a pod no rule selects is closed. The bootstrap checks at the end of every deploy that every namespace running pods has a policy of its own.

{{< diagram "netpol-model" "Two layers of policy. The cluster-wide policy closes everything; pod rules open named flows." >}}

## Flows are pinned on both sides

A flow between two components is allowed in two places: the sender's egress rule names the receiver, and the receiver's ingress rule names the sender. Both sides use labels on the exact pods. A peer in another namespace is named by the namespace name (`k8s:io.kubernetes.pod.namespace`) plus the pod's labels, so a rule reaches only that pod in that namespace. A database peer is named by the `bedrockctl.com/database` namespace label instead, so a replica added later is covered the moment its namespace exists. For example, Loki writes chunks to Garage on port 3900:

- the Loki policy in `observability` allows egress to pods in `garage` on 3900
- the Garage policy allows ingress on 3900 only from the Loki and Tempo pods and the database clusters

A mistake on one side is not enough to open a path. Both sides have to agree.

## Layer 7 rules

On every plain HTTP flow, the policy also names the requests the sender may make, by method and path. Each rule was written from the source code of the client at its pinned version, so it allows only the requests that client really sends. Anything else is answered with HTTP 403.

| Service | What its clients may do |
|---|---|
| Alertmanager | Prometheus may only `POST /api/v2/alerts` and read `/metrics`, Loki's ruler may only `POST /api/v2/alerts`. The silences API is unreachable from every pod. |
| Loki | Alloy may only push. Grafana may only read. Nobody can delete logs or write rules over the network. |
| Prometheus | Grafana and OpenCost may only query and read. `/api/v1/admin/*` and the lifecycle endpoints are unreachable. |
| Tempo | Grafana may only search and read traces. Alloy may only call the OTLP trace `Export` method. `/flush` and `/shutdown` are unreachable. |
| Everything scraped or probed | Prometheus may only `GET /metrics`, and the blackbox exporter only the health path it probes. |

Flows that are not plain HTTP stay at layer 4: PostgreSQL, the event buses, DNS, TLS connections such as webhooks and the kubelet, traffic between pods of the same component, and Garage's S3 API, where per-bucket keys already limit what a client can do.

An upgrade that changes the paths a client calls shows up as 403 responses in Hubble.

{{< diagram "flows" "The main flows inside a tenant. Every arrow is allowed by name on both ends; anything without an arrow is dropped." >}}

## Per component inside `observability`

The `observability` namespace holds the whole monitoring stack. Allowing all traffic inside it would let any one of those pods reach the others, so each component has its own rules instead. Only Prometheus, Loki's ruler and the blackbox exporter can reach Alertmanager, which means no other pod can create a silence and hide an alert. Only Alloy, Grafana, Prometheus and the blackbox exporter can reach Loki.

Some namespaces do allow traffic between their own pods: `kube-system`, `longhorn-system` and the database clusters. Their internal ports are chosen by their operators and change between versions, and only those operators create pods there.

## Encryption between nodes

Pod traffic that crosses from one node to another goes through a WireGuard tunnel that Cilium manages. Traffic between two pods on the same node never leaves the machine and is not encrypted.

## DNS stays inside

CoreDNS answers names inside the cluster. The `kube-system` policy gives it no egress to the outside world, so even though CoreDNS would forward unknown names upstream, those queries are dropped before they leave. A pod cannot use DNS to send data out or receive commands, because no query reaches a resolver outside the cluster.

## No exposed ports

Dashboards and APIs are `ClusterIP` services. Nothing listens on a NodePort or a LoadBalancer. Operators reach dashboards with `kubectl port-forward`, as described in [reach the dashboards]({{< relref "/docs/tasks/dashboards" >}}).

The full list of allowed connections is in the [network flows reference]({{< relref "/docs/reference/network-flows" >}}).
