---
aliases: ["/reference/policies/"]
title: "Admission policies"
weight: 4
description: "Every admission policy in a tenant: what it checks, where it applies and what happens when its engine is down."
---

## Kyverno policies

Files are in `software-defined-datacenter/declarations/kyverno/`.

| Policy | Checks | Namespaces | Action | If Kyverno is down |
|---|---|---|---|---|
| `disallow-latest-tag` | Every container, init container and ephemeral container has an explicit tag that is not `latest` | `observability`, `node-agents` | Deny | Fail closed |
| `require-resource-limits` | CPU and memory limits on containers and init containers | `observability`, `node-agents` | Deny | Fail closed |
| `harden-run-as-nonroot` | Fills in `runAsNonRoot`, `seccompProfile`, `allowPrivilegeEscalation: false` and `drop: ALL` | `observability` | Mutate | Fail closed |
| `registry-allowlist-strict` | Images come from an allowed publisher | `observability`, `node-agents` | Deny | Fail closed |
| `registry-allowlist-data` | Images come from an allowed publisher | `garage`, `openbao`, `secrets-store`, `falco`, `nats`, `valkey`, `kafka`, `prometheus-operator`, `bedrock-failover`, `chaos` | Deny | Fail open |
| `registry-allowlist-database` | Images come from an allowed publisher | Any namespace labelled `bedrockctl.com/database: "true"`, such as a replica added with `make add-replica` | Deny | Fail open |
| `disallow-ephemeral-containers` | No ephemeral container is ever added to a pod, so `kubectl debug` is refused | all | Deny | Fail closed |
| `restrict-priority-classes` | Reserved priority classes are used only where allowed | all | Deny | Fail open |

## Allowed image publishers

| Registry | Allowed |
|---|---|
| Docker Hub | `grafana/*`, `falcosecurity/*`, `nats`, `haproxy`, `valkey/valkey`, `dxflrs/garage`, `alpine/k8s` |
| ghcr.io | `cloudnative-pg/*`, `opencost/*`, `sassendes/bedrock-failover`, `sassendes/bedrock-brute-force` |
| quay.io | `prometheus/*`, `prometheus-operator/*`, `strimzi/*`, `kiwigrid/k8s-sidecar`, `openbao/openbao`, `openbao/openbao-csi-provider` |
| registry.k8s.io | `kube-state-metrics/kube-state-metrics`, `csi-secrets-store/driver`, `sig-storage/csi-node-driver-registrar`, `sig-storage/livenessprobe` |

## ValidatingAdmissionPolicy

Two policies run inside the API server and need no webhook.

`bedrock-reserved-priority-classes` in `software-defined-datacenter/declarations/platform/priorityclasses.yaml` denies pod creation when:

- `bedrock-storage` is used outside `garage`
- `bedrock-data` is used outside `falco`, `bedrock-failover` and namespaces labelled `bedrockctl.com/database: "true"`
- `system-cluster-critical` or `system-node-critical` is used outside `kube-system` and `kyverno`

`bedrock-immutable-netpols` in `software-defined-datacenter/declarations/netpols/immutable.yaml` denies every update and delete of a Cilium network policy. Only `system:admin`, the user of the admin kubeconfig, and the namespace controller are let through, so no component can loosen the network after the bootstrap.

The failover controller adds seven more in `software-defined-datacenter/declarations/failover/failover-basic/admission.yaml`. They decide what the observers, the verifier, the checker and the decider may write, and they are described on the [failover controller]({{< relref "/docs/components/failover" >}}) page.

## Pod Security Admission

The `restricted` level is enforced on every namespace except `node-agents`, `falco`, `longhorn-system`, `secrets-store` and `chaos`, which are `privileged`, and the namespaces created by RKE2 and upstream bundles. See [namespaces]({{< relref "namespaces" >}}).
