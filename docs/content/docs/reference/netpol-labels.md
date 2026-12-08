---
aliases: ["/reference/netpol-labels/"]
title: "Policy labels"
weight: 12
description: "The pod labels the network policies select on. Changing one of these labels cuts a pod off."
---

Cilium policies pick pods by label. If a pod loses one of the labels below, or a new pod is deployed without it, the policies stop recognising it and its traffic is dropped. Before relabelling a bedrock workload, find it here and update the policies in `software-defined-datacenter/declarations/netpols/` at the same time.

Every rule selects pods by their own labels, never a whole namespace. A peer in another namespace is the namespace name (`k8s:io.kubernetes.pod.namespace`) and a pod label together. Database peers are the `k8s:io.cilium.k8s.namespace.labels.bedrockctl.com/database: "true"` namespace label and a pod label, so a replica added later is covered.

## Labels selected inside a namespace

These labels pick which pods a rule applies to.

| Namespace | Label | Pods | Policy file |
|---|---|---|---|
| `observability` | `app.kubernetes.io/name: prometheus` | Prometheus | `observability.yaml` |
| `observability` | `app.kubernetes.io/name: alertmanager` | Alertmanager | `observability.yaml` |
| `observability` | `app: grafana` | Grafana | `observability.yaml` |
| `observability` | `app: loki` | Loki | `observability.yaml` |
| `observability` | `app: tempo` | Tempo | `observability.yaml` |
| `observability` | `app: opencost` | OpenCost | `observability.yaml` |
| `observability` | `app: kube-state-metrics` | kube-state-metrics | `observability.yaml` |
| `observability` | `app: blackbox-exporter` | Blackbox exporter | `observability.yaml` |
| `garage` | `app: garage` | Garage nodes | `garage.yaml` |
| `garage` | `app: garage-init` | The bucket setup Job | `garage.yaml` |
| `openbao` | `app: openbao` | OpenBao, for its raft peers | `openbao.yaml` |
| `secrets-store` | `app: csi-secrets-store` | The CSI driver | `secrets-store.yaml` |
| `secrets-store` | `app.kubernetes.io/name: openbao-csi-provider` | The OpenBao CSI provider | `secrets-store.yaml` |
| `kube-system` | `k8s-app: kube-dns` | CoreDNS | `kube-system.yaml` |
| `bedrock-failover` | `app.kubernetes.io/name: bedrock-observer` | Both observer DaemonSets | `software-defined-datacenter/declarations/failover/failover-basic/netpol.yaml` |
| `bedrock-failover` | `app.kubernetes.io/name: bedrock-verifier` | The verifier | `software-defined-datacenter/declarations/failover/failover-basic/netpol.yaml` |
| `bedrock-failover` | `app.kubernetes.io/name: bedrock-checker` | The checker | `software-defined-datacenter/declarations/failover/failover-basic/netpol.yaml` |
| `bedrock-failover` | `app.kubernetes.io/name: bedrock-decider` | The deciders | `software-defined-datacenter/declarations/failover/failover-basic/netpol.yaml` |
| `observability` | `app: influxdb` | InfluxDB | `observability.yaml` |
| `node-agents` | `app: alloy` | Alloy | `node-agents.yaml` |
| `falco` | `app: falco` | Falco | `falco.yaml` |
| `reloader` | `app: reloader` | Reloader | `reloader.yaml` |
| `prometheus-operator` | `app.kubernetes.io/name: prometheus-operator` | The Prometheus operator | `prometheus-operator.yaml` |
| `cnpg-system` | `app.kubernetes.io/name: cloudnative-pg` | The CloudNativePG operator | `cnpg-sys.yaml` |
| `kyverno` | `app.kubernetes.io/component` (`admission-controller`, `background-controller`, `cleanup-controller`, `reports-controller`) | The four Kyverno controllers | `kyverno.yaml` |
| `cluster-N` | `cnpg.io/podRole: instance` | The PostgreSQL instances | `cluster-N.yaml`, `database/replica/netpol.yaml.j2` |
| `cluster-N` | `cnpg.io/podRole: pooler` | The poolers | `cluster-N.yaml`, `database/replica/netpol.yaml.j2` |
| `cluster-N` | `cnpg.io/jobRole` (any value) | CloudNativePG init, join and recovery jobs | `cluster-N.yaml`, `database/replica/netpol.yaml.j2` |
| `nats` | `app: nats` | NATS | `event-buses.yaml` |
| `valkey` | `app: valkey`, `app: valkey-proxy` | Valkey and its proxy | `event-buses.yaml` |
| `kafka` | `strimzi.io/kind: cluster-operator` | The Strimzi cluster operator | `event-buses.yaml` |
| `kafka` | `strimzi.io/name: kafka-kafka` | The Kafka brokers | `event-buses.yaml` |
| `kafka` | `strimzi.io/name: kafka-entity-operator` | The entity operator | `event-buses.yaml` |
| `longhorn-system` | `app` (`longhorn-manager`, `longhorn-csi-plugin`, `longhorn-driver-deployer`, `longhorn-global-manager`, `longhorn-ui`, `csi-attacher`, `csi-provisioner`, `csi-resizer`, `csi-snapshotter`) | The Longhorn deployments and DaemonSets | `longhorn-system.yaml` |
| `longhorn-system` | `longhorn.io/component` (`instance-manager`, `share-manager`, `backing-image-manager`, `backing-image-data-source`) | Pods the Longhorn manager creates | `longhorn-system.yaml` |
| `kube-system` | `k8s-app` (`kube-dns-autoscaler`, `hubble-relay`, `hubble-ui`), `app: rke2-metrics-server`, `app.kubernetes.io/name: rke2-snapshot-controller` | The RKE2 components on the pod network | `kube-system.yaml` |
| `kube-system` | `helmcharts.helm.cattle.io/chart` (any value) | The RKE2 chart install jobs | `kube-system.yaml` |

A pod that carries none of these labels gets only DNS. The Longhorn engine image pods and the database PKI holder have no rule of their own on purpose, since they use no network.

## Labels other namespaces rely on

These labels are named as peers by policies in other namespaces.

| Namespace | Label | Allowed to reach it, or reached by it |
|---|---|---|
| `kube-system` | `k8s-app: kube-dns` | Every pod, for DNS |
| `observability` | `app.kubernetes.io/name: prometheus` | Scrapes every namespace that exposes metrics |
| `observability` | `app: blackbox-exporter` | Probes Garage, Kyverno, CloudNativePG and the database clusters |
| `observability` | `app: loki` | Reaches Garage; receives logs from Alloy |
| `observability` | `app: tempo` | Reaches Garage; receives traces from Alloy |
| `node-agents` | `app: alloy` | Sends to Loki and Tempo |
| `longhorn-system` | `app: longhorn-manager` | Scraped by Prometheus |
| `kyverno` | `app.kubernetes.io/component: admission-controller` | Probed by the blackbox exporter |
| `cnpg-system` | `app.kubernetes.io/name: cloudnative-pg` | Scraped and probed from `observability` |
| `garage` | `app: garage` | Scraped by Prometheus |
| `secrets-store` | `app.kubernetes.io/name: openbao-csi-provider` | Reaches OpenBao on 8200 |
| `openbao` | `app: openbao` | Reached by the OpenBao CSI provider, reaches the database clusters on 5432 |
| `bedrock-failover` | `app.kubernetes.io/name: bedrock-observer` | Reaches the database instances on 5432 |
| `bedrock-failover` | `app.kubernetes.io/name: bedrock-verifier` | Reaches the database instances on 5432 and 8000 |
| `bedrock-failover` | `app.kubernetes.io/name: bedrock-checker` | Reaches the database instances on 8000 |

The failover controller's pods also carry `bedrockctl.com/observer-slot` (`a` or `b`) on the observers, which admission reads to tell the two observers on a node apart.

## Labels set by operators

Some of these labels are set by an operator, not by the repository. Prometheus and Alertmanager get theirs from the Prometheus operator, the database pods from CloudNativePG and the Kyverno and CloudNativePG controllers from their release manifests. An operator upgrade that changed them would cut those pods off, so check the labels after upgrading one:

```sh
kubectl -n observability get pods --show-labels
```
