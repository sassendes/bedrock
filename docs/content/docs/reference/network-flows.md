---
aliases: ["/reference/network-flows/"]
title: "Network flows"
weight: 3
description: "Every connection allowed between components in a tenant, by source, destination and port."
---

Everything not listed here is dropped. Each row is allowed in both the source's and the destination's policy. Policies live in `software-defined-datacenter/declarations/netpols/`, one file per namespace, plus `cluster-default-deny.yaml`.

## Allowed for every pod

| From | To | Port |
|---|---|---|
| Any pod | CoreDNS in `kube-system` | 53 TCP and UDP |
| The node (kubelet probes) | Each pod that declares probes | only that pod's probe ports |

## Metrics collection

| From | To | Port |
|---|---|---|
| Prometheus | kube-state-metrics | 8080 |
| Prometheus | OpenCost | 9003 |
| Prometheus | blackbox exporter | 9115 |
| Prometheus | Alertmanager | 9093 |
| Prometheus | Loki | 3100 |
| Prometheus | Tempo | 3200 |
| Prometheus | Falco | 8765 |
| Prometheus | Database clusters | 9187, 9127 |
| Prometheus | Kyverno | 8000 |
| Prometheus | Longhorn manager | 9500 |
| Prometheus | Garage admin | 3903 |
| Prometheus | Failover controller | 9090, `/metrics` only |
| Prometheus | CloudNativePG operator | 8080 |
| Prometheus | Nodes: kubelet, node-exporter, etcd | 10250, 9100, 2381 |
| Prometheus | Kubernetes API | any |

## Logs, traces and alerts

| From | To | Port |
|---|---|---|
| Alloy | Loki | 3100 |
| Alloy | Tempo (OTLP) | 4317 |
| Loki | Loki (ring and gossip) | 3100, 9095, 7946 TCP and UDP |
| Loki | Alertmanager | 9093 |
| Loki | Garage S3 | 3900 |
| Tempo | Garage S3 | 3900 |

## Dashboards

| From | To | Port |
|---|---|---|
| Grafana | Prometheus | 9090 |
| Grafana | Loki | 3100 |
| Grafana | Tempo | 3200 |
| Grafana sidecar | Kubernetes API | any |
| OpenCost | Prometheus | 9090 |
| OpenCost | Kubernetes API | any |

## Probes

| From | To | Port |
|---|---|---|
| blackbox exporter | Grafana | 3000 |
| blackbox exporter | Prometheus | 9090 |
| blackbox exporter | Alertmanager | 9093 |
| blackbox exporter | Loki | 3100 |
| blackbox exporter | Tempo | 3200 |
| blackbox exporter | Garage admin | 3903 |
| blackbox exporter | Database clusters | 5432 |
| blackbox exporter | Kyverno and CloudNativePG webhooks | 9443 |
| blackbox exporter | Kubernetes API (certificate check) | any |

## Databases

A database namespace is any namespace labelled `bedrockctl.com/database: "true"`. Every rule here selects it by that label, so a replica added later gets the same flows without a new policy anywhere else.

| From | To | Port |
|---|---|---|
| Database instances | Database instances in any other database namespace (streaming replication, either way) | 5432 |
| Database instances | Instances of the same cluster (CloudNativePG isolation check) | 8000 |
| Poolers | Instances of the same cluster | 5432 |
| CloudNativePG jobs (`cnpg.io/jobRole`) | Garage S3, database instances | 3900, 5432 |
| Database instances and CloudNativePG jobs | Garage S3 (WAL and base backups) | 3900 |
| CloudNativePG operator | Database instances | 8000 |
| Database instances, poolers, CloudNativePG jobs | Kubernetes API | any |
| The nodes | Database instances | 8000, 5432 |
| The nodes | Poolers | 5432 |

## Failover controller

| From | To | Port |
|---|---|---|
| Observers | Observers (exchange, mutual TLS) | 8443 |
| Observers | Database instances | 5432 |
| Verifier | Database instances | 5432, 8000 |
| Checker | Database instances | 8000 |
| Observers, verifier, deciders, checker | Kubernetes API | any |
| The nodes | Failover controller | 9090 |

## Storage

| From | To | Port |
|---|---|---|
| Garage | Garage (cluster RPC) | 3901 |
| garage-init | Garage admin | 3903 |
| Garage | Kubernetes API (node discovery) | any |
| The nodes | Garage S3 | 3900 |

## Secrets

| From | To | Port |
|---|---|---|
| OpenBao | OpenBao (API and raft) | 8200, 8201 |
| The nodes | OpenBao | 8200 |
| OpenBao CSI provider | OpenBao | 8200 |
| Blackbox exporter | OpenBao (its certificate) | 8200 |
| OpenBao | Kubernetes API (TokenReview) | any |
| OpenBao | PostgreSQL instances in cluster-1, cluster-2 and cluster-3 (role management) | 5432 |
| CSI driver, OpenBao CSI provider | Kubernetes API | any |
| The nodes | CSI driver, OpenBao CSI provider (probes) | 9808, 8080 |

## Admission webhooks

| From | To | Port |
|---|---|---|
| Kubernetes API | Kyverno | 9443 |
| Kubernetes API | CloudNativePG operator | 9443 |

## Operators and controllers

| From | To | Port |
|---|---|---|
| Kyverno, prometheus-operator, Longhorn, Strimzi, Alloy, kube-state-metrics | Kubernetes API | any |

## Cluster services in kube-system

| From | To | Port |
|---|---|---|
| Any pod | CoreDNS | 53 TCP and UDP |
| CoreDNS, CoreDNS autoscaler, metrics-server, snapshot controller, Hubble UI, RKE2 install jobs | Kubernetes API | any |
| Kubernetes API, the nodes | metrics-server | 10250 |
| metrics-server | Kubelets on the nodes | 10250 |
| Hubble UI | Hubble relay | 4245 |
| Hubble relay | Cilium agents on the nodes | 4244 |

## Longhorn

| From | To | Port |
|---|---|---|
| Kubernetes API, the nodes | Longhorn manager (API, webhooks, recovery backend) | 9500 to 9503 |
| Longhorn managers, CSI plugin, driver deployer, UI | Longhorn manager API | 9500 |
| Longhorn manager | Instance managers | 8500 to 8504 |
| Instance managers | Instance managers (volume data between nodes) | 10000 to 20000 |
| The nodes | Instance managers (iSCSI and the rest of the data path) | any |
| Longhorn manager | Share managers | 9600 |
| CSI plugin, the nodes | Share managers (NFS for RWX volumes) | 2049 |
| Share managers | Longhorn manager (recovery backend) | 9503 |
| Longhorn manager | Backing image managers and data sources | 8000 |
| Longhorn manager, instance managers, CSI plugin | The nodes | any |

## Event buses

| From | To | Port |
|---|---|---|
| NATS | NATS (cluster routes) | 6222 |
| Valkey | Valkey (replication and Sentinel) | 6379, 26379 |
| valkey-proxy | Valkey | 6379 |
| Kafka brokers | Kafka brokers (control plane and replication) | 9090, 9091 |
| Strimzi cluster operator | Kafka brokers | 9090, 9091, 8443 |
| Strimzi entity operator | Kafka brokers | 9091 |
