---
aliases: ["/reference/repository/"]
title: "Repository layout"
weight: 7
description: "Where each part of a tenant lives in the repository."
---

| Path | Contents |
|---|---|
| `software-defined-datacenter/lifecycle/kubernetes/bootstrap/` | The bootstrap and the teardown. `bedrock-bootstrap.yml` runs `preparation/node-prep.yml`, then `preparation/server-prep.yml`, then `workloads/main.yml` |
| `software-defined-datacenter/lifecycle/kubernetes/bootstrap/workloads/` | One task file per component. `main.yml` holds the shared variables and runs them in order |
| `software-defined-datacenter/lifecycle/kubernetes/rotations/` | Rotations for OpenBao, Grafana and the failover proof key, with the task files they share |
| `software-defined-datacenter/lifecycle/kubernetes/upgrades/` | The RKE2 upgrade. `rke2.yml` checks every node and saves an etcd snapshot, then runs `rke2-node.yml` on one node at a time |
| `software-defined-datacenter/lifecycle/kubernetes/database/` | Adding a live replica |
| `software-defined-datacenter/lifecycle/kubernetes/config/` | The inventory example, the RKE2 version and its checksum, the RKE2 configuration template, the RKE2 audit policy and the Cilium configuration |
| `software-defined-datacenter/declarations/platform/` | Namespaces, priority classes and the ValidatingAdmissionPolicy |
| `software-defined-datacenter/declarations/kyverno/` | Kyverno policies and the admission controller's disruption budget |
| `software-defined-datacenter/declarations/netpols/` | Cilium network policies, one file per namespace, plus the cluster-wide default deny and the policy that freezes them |
| `software-defined-datacenter/declarations/storage/` | Garage, the bucket job, Longhorn settings and storage classes |
| `software-defined-datacenter/declarations/database/` | The CloudNativePG clusters, poolers, `postgres-rw`, scheduled backups and `pki.yaml.j2`, which issues each cluster's certificates from OpenBao |
| `software-defined-datacenter/declarations/database/replica/` | Templates `make add-replica` renders for a new live replica |
| `software-defined-datacenter/declarations/observability/` | Prometheus and exporters, Loki and Alloy, Tempo, Grafana and dashboards, alerting, OpenCost, Falco |
| `software-defined-datacenter/declarations/event-buses/` | NATS, Valkey and Kafka |
| `software-defined-datacenter/declarations/failover/failover-basic/` | The failover controller's deployment, admission policies, network policy and alerts |
| `software-defined-datacenter/declarations/openbao/` | OpenBao: five pods on raft |
| `software-defined-datacenter/declarations/secrets-store/` | The Secrets Store CSI driver and the OpenBao CSI provider |
| `software-defined-datacenter/declarations/secrets/` | The Longhorn encryption settings. The key itself is made by the bootstrap |
| `software-defined-datacenter/lifecycle/edge/` | The edge boxes outside the cluster. `edge.yml` runs `user.yml`, `hardening.yml`, `nftables.yml`, `chrony.yml`, `haproxy.yml` and `crowdsec.yml` on every box at once |
| `software-defined-datacenter/lifecycle/edge/config/` | The inventory example. The real `hosts.ini` is listed in `.gitignore` |
| `software-defined-datacenter/lifecycle/kubernetes/dependencies/` | Controller setup |
| `software-defined-datacenter/failover/failover-basic/` | The failover controller's Go code, its Dockerfile and its TLA+ models |
| `software-defined-datacenter/chaos/brute-force/` | brute-force's Rust code and its C eBPF programs |
| `software-defined-datacenter/declarations/chaos/` | The DaemonSet that runs brute-force on every node |
| `.github/workflows/` | Tests and publishes the failover controller and brute-force, scans the code and builds this site |
| `docs/` | This documentation site |
| `reports/` | The CIS 1.9 self-assessment |
| `Makefile` | The `make` commands listed in the [bootstrap reference]({{< relref "bootstrap" >}}) |

## Conventions

- Every manifest is plain YAML applied by the bootstrap. The only templates are Ansible's: `software-defined-datacenter/declarations/database/pki.yaml.j2`, rendered for every database cluster, `software-defined-datacenter/declarations/database/replica/*.j2`, rendered by `make add-replica`, and `software-defined-datacenter/lifecycle/kubernetes/config/rke2-config.yaml.j2`, the RKE2 configuration for every server.
- YAML files carry no comments and Go code only a few. Explanations live in these docs.
- `software-defined-datacenter/lifecycle/kubernetes/config/hosts.example.ini` holds placeholders only. The real `hosts.ini` is listed in `.gitignore`, so it stays out of the repository.
