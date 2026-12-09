---
aliases: ["/concepts/tenant-cluster/"]
title: "Inside a tenant cluster"
weight: 3
description: "The layers of a tenant cluster, from the nodes to the services, and how they depend on each other."
---

A tenant cluster is a set of nodes running a fixed stack. Each layer builds on the one below it, and the order matters both when the cluster is installed and when something fails.

{{< diagram "tenant-layers" "A tenant cluster from the machine upwards. Applications run in their own namespaces on top of bedrock's services." >}}

## Nodes and Kubernetes

The nodes are plain Linux machines and bedrock needs 3 virtual machines minimum. bedrock does not assume a hypervisor or a cloud. It needs SSH access with keys and passwordless sudo, nothing more.

Kubernetes is RKE2 with its CIS profile turned on, secrets encrypted at rest and an audit policy that records who did what at the API. Every node is a server, so etcd keeps a majority as long as most of the nodes are up.

## Network

Cilium is the network plugin. It replaces kube-proxy, so one component handles all service traffic, and it encrypts pod traffic between nodes with WireGuard. Every pod in every namespace starts with all traffic denied, and each flow bedrock needs is allowed by name. Hubble records flows so that a blocked connection is visible. See [networking]({{< relref "networking" >}}).

## Admission

Before a pod runs, three checks look at it:

- Pod Security Admission enforces the `restricted` level on almost every namespace, so root, privileged and host-path pods are refused
- Kyverno checks images, tags and resource limits
- a native ValidatingAdmissionPolicy keeps the high priority classes for the components that need them

See the [security model]({{< relref "security-model" >}}) for how these fit together.

## Storage

Longhorn provides block volumes for everything that needs a disk. Garage runs on top of Longhorn and provides S3 for backups, logs and traces. Garage keeps a copy of every object on several nodes, and its disks are encrypted. See [data and storage]({{< relref "data-and-storage" >}}).

## Databases

CloudNativePG runs a primary PostgreSQL cluster and replica clusters that follow it, one live and one delayed. Applications connect through a connection pooler and a stable service name, so they do not need to know which cluster is active. If the primary cluster is lost, bedrock's [failover controller]({{< relref "/docs/components/failover" >}}) promotes the live replica.

## Secrets

OpenBao runs as three pods on raft in its own namespace. It unseals itself after every restart with a static seal key held in a Kubernetes Secret, so a power cut never leaves it waiting for a human. The bootstrap makes that key once and keeps a copy with the recovery shares and the root token on the controller machine only.

## Observability and runtime security

Prometheus collects metrics, Loki stores logs and audit events, Tempo stores traces and Grafana shows all three. Prometheus evaluates the alert rules and Alertmanager routes the ones that fire. Falco watches system calls on every node and reports suspicious behaviour. See [observability]({{< relref "observability" >}}).

## Namespaces

Components are grouped by what they need, not by product. The rule is that a namespace is only as privileged as its most privileged pod, so the few components that need the host live apart from everything else.

| Namespace | Holds | Pod Security |
|---|---|---|
| `observability` | Prometheus, Alertmanager, Grafana, Loki, Tempo, OpenCost, exporters | restricted |
| `node-agents` | Alloy and node-exporter, which read from the host | privileged |
| `cluster-1`, `cluster-2`, `cluster-3` | The PostgreSQL clusters and their poolers | restricted |
| `bedrock-failover` | The failover controller | restricted |
| `openbao` | OpenBao | restricted |
| `garage` | S3 object storage | restricted |
| `falco` | Runtime detection | privileged |
| `longhorn-system` | Block storage | privileged |
| `reloader` | Restarts workloads when their configuration changes | restricted |

The full list is in the [namespaces reference]({{< relref "/docs/reference/namespaces" >}}).
