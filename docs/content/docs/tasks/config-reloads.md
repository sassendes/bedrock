---
aliases: ["/tasks/config-reloads/"]
title: "Restart a workload when its config changes"
weight: 4
description: "Alloy, Loki, Tempo and the blackbox exporter read their ConfigMap once at startup. Roll them after a change."
---

Alloy, Loki, Tempo and the blackbox exporter read their configuration file once at startup. Updating the ConfigMap changes the file on disk, but the running process keeps the old settings until it restarts. Nothing in the cluster does this by itself.

| Workload | Namespace | ConfigMap |
|---|---|---|
| `daemonset/alloy` | `node-agents` | `alloy-config` |
| `statefulset/loki` | `observability` | `loki-config` |
| `statefulset/tempo` | `observability` | `tempo-config` |
| `deployment/blackbox-exporter` | `observability` | `blackbox-exporter` |

Prometheus and Alertmanager are not in the list, because their operator already reloads them.

## With Ansible

Change the ConfigMap in its manifest, then apply the monitoring stack:

```sh
ansible-playbook -i software-defined-datacenter/lifecycle/kubernetes/config/hosts.ini software-defined-datacenter/lifecycle/kubernetes/bootstrap/bedrock-bootstrap.yml --tags config
```

The playbook writes a checksum of each ConfigMap's data in the annotation `bedrockctl.com/config-sha256` on the workload's pod template. A new checksum rolls the workload, the same one changes nothing. This also works after a failover, because a tagged run skips the database.

## By hand

```sh
kubectl apply -f software-defined-datacenter/declarations/observability/loki/loki.yaml
kubectl -n observability rollout restart statefulset/loki
kubectl -n observability rollout status statefulset/loki
```

Loki restarts one pod at a time and waits for each to be Ready, so a config it cannot read stops at the first pod.

## Add a workload

Add it to the loop of the restart task in `software-defined-datacenter/lifecycle/kubernetes/bootstrap/workloads/observability.yml`.
