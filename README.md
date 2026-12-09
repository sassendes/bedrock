<p align="center">
  <img src="docs/static/images/logo.svg" alt="bedrock" width="112">
</p>

<h1 align="center">bedrock</h1>

<p align="center">
  Production-grade Kubernetes cluster engine.
</p>

<p align="center">
  <a href="https://bedrockctl.com"><strong>Documentation</strong></a>
  &nbsp;·&nbsp;
  <a href="https://bedrockctl.com/docs/">Guides</a>
  &nbsp;·&nbsp;
  <a href="#the-platform">Architecture</a>
  &nbsp;·&nbsp;
  <a href="#getting-started">Getting started</a>
</p>

<p align="center">
  <a href="https://github.com/sassendes/bedrock/actions/workflows/failover-basic.yml"><img src="https://github.com/sassendes/bedrock/actions/workflows/failover-basic.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/sassendes/bedrock" alt="License"></a>
  <a href="https://bedrockctl.com/docs/"><img src="https://img.shields.io/badge/runs_on-RKE2-326ce5?logo=kubernetes&logoColor=white" alt="RKE2"></a>
  <a href="reports/cis-1.9.pdf"><img src="https://img.shields.io/badge/CIS_1.9-passing-brightgreen" alt="CIS 1.9"></a>
</p>

---

## Why Bedrock

Running Kubernetes in production means picking a network layer and storage and databases and secrets and observability and failover. Then you wire them together and lock every one of them down.

It sits on top of Kubernetes and turns a set of machines into a hardened production platform with one command. You run your workloads and Bedrock runs everything underneath them.

## The platform

Every Bedrock cluster runs on RKE2 with its full set of platform services built in.

<p align="center"><img src="docs/static/images/architecture.svg" alt="bedrock architecture"></p>

### Platform components

| Layer | Components |
|---|---|
| Kubernetes | RKE2 with the CIS profile, secrets encryption, audit logging |
| Network | Cilium with kube-proxy replacement, layer 7 rules on every HTTP flow, WireGuard encryption between nodes, Hubble |
| Policy | Kyverno, Pod Security Admission, native ValidatingAdmissionPolicy, registry allowlist |
| Block storage | Longhorn, every volume encrypted with LUKS |
| Object storage | Garage, encrypted at rest |
| Databases | CloudNativePG: primary with synchronous replication, live replica, delayed replica, poolers, WAL and base backups to Garage |
| Secrets | OpenBao: three pods on Raft, initialized and unsealed by bootstrap. Every certificate bedrock makes comes from its own PKI. Pods receive secrets as in-memory files through the Secrets Store CSI driver. Application database password rotates daily |
| Observability | Prometheus, Alertmanager, Loki, Tempo, Alloy, Grafana, InfluxDB, OpenCost, blackbox |
| Failover | Bedrock's own PostgreSQL failover. failover-basic is model checked with TLA+ and tested live: 57 seconds, 0 bytes lost |
| Runtime | Falco, Reloader |
| Event buses (optional) | NATS JetStream, Valkey with Sentinel behind HAProxy, Kafka on Strimzi |

## Security posture

Security is enforced across the platform, from network boundaries and workload permissions to storage and data protection.

### Network isolation

- Default deny on every pod in every namespace. Each flow is explicitly allowed and pinned to the exact pods on both sides.
- Layer 7 rules on every plain HTTP flow, written from each client's source code.
- No pod can silence an alert, delete logs or reach an admin API.
- Nothing reaches the internet. No NodePorts, no LoadBalancers, and cluster DNS has no path outside the cluster.

### Workload security

- Bedrock's own services run under the `restricted` Pod Security level.
- Only node agents that need host access run privileged, in their own namespace.
- Least-privilege RBAC: no wildcards and no component reading secrets it does not own.
- Replicas read primary backups with a read-only key.

### Data protection

- PostgreSQL superuser login is disabled and every client connection must use TLS.
- Every Longhorn volume is encrypted with LUKS.
- Kubernetes Secrets are encrypted in etcd.
- Every image is pinned by digest.
- Every upstream bundle is checksum-verified before it is applied.

### CIS benchmark

kube-bench (`rke2-cis-1.9`): every check passes except one accepted by design (operators need API tokens).

[Read the full CIS 1.9 report](reports/cis-1.9.pdf).

## Failover

Bedrock ships its own PostgreSQL failover.

**failover-basic** is the controller that runs today. It uses two observers per node and a database that proves it is alive with a signature. A separate verifier checks the proof and every action is gated by admission. Its models have been checked with TLA+ and the controller has been tested live.

> **57 seconds. 0 bytes lost.**
>
> A whole PostgreSQL cluster was killed. Cluster-2 took writes 57 seconds later with zero bytes lost.

**failover-advanced** is the failover between sites. It takes over once the edge and DR exist. Its beatstore is built and the first TLA+ models exist.

Both live in [`software-defined-datacenter/failover/`](software-defined-datacenter/failover/).

## Repository layout

```text
software-defined-datacenter/            the datacenter bedrock deploys
  declarations/                         everything the bootstrap applies
    lifecycle/                          the ansible that stands the datacenter up and keeps it running
      bootstrap/                        the bootstrap in three steps (node prep, server prep, workloads) and the teardown
        preparation/                    node prep and server prep, the machines and the RKE2 cluster
        workloads/                      one file per component, run in the order main.yml lists them
      rotations/                        openbao, grafana and failover rotations with the task files they share
      database/                         adding a live replica
      config/                           RKE2 and Cilium config, the audit policy, the inventory example
      dependencies/                     controller setup
    platform/                           reloader, namespaces, priority classes
    netpols/                            Cilium network policies, one file per namespace plus the cluster-wide default deny
    kyverno/                            admission policies
    database/                           CloudNativePG clusters, poolers, postgres-rw, backups, the add-replica templates
    failover/                           the failover controller's manifests: deployment, admission, network policy, alerts
    storage/                            Garage, bucket initialisation, Longhorn settings
    observability/                      metrics, logs, traces, dashboards, alerting, falco, influxdb
    event-buses/                        NATS, Valkey, Kafka
    openbao/                            OpenBao, three pods on raft
    secrets-store/                      the Secrets Store CSI driver and the OpenBao provider
    secrets/                            the Longhorn encryption settings, the key itself is made by the bootstrap
  failover/
    failover-basic/                     the in-site failover controller: Go code, Dockerfile, TLA+ models
    failover-advanced/                  the failover between sites: the beatstore and the TLA+ models
  edge/                                 the firewall pair, WireGuard and ingress
  dr/                                   the DR sites
.github/workflows/                      builds the failover and beatstore images and the docs site
docs/                                   the documentation site
reports/                                the CIS benchmark report
go.work                                 ties every Go module in the repo together
CHANGELOG.md                            every release of every component
Makefile                                deploy, teardown, add-replica, rotate-proof-key
```

## Getting started

### Requirements

- At least 3 virtual machines.
- 4 vCPU, 12 GB RAM and 200 GB disk per machine.
- Additional RAM when using event buses.
- SSH key access.
- A controller machine with Ansible.

### Installation

**1. Install Ansible dependencies.**

```sh
sudo ./software-defined-datacenter/declarations/lifecycle/dependencies/ansible_deps.sh
```

**2. Configure your hosts.**

```sh
cp software-defined-datacenter/declarations/lifecycle/config/hosts.example.ini software-defined-datacenter/declarations/lifecycle/config/hosts.ini
```

Fill in `hosts.ini` with your machine details. The file is ignored by Git.

**3. Deploy Bedrock.**

```sh
make deploy
```

### Commands

| Command | Description |
|---|---|
| `make deploy` | Deploy the cluster |
| `make teardown` | Remove the cluster |
| `make add-replica` | Add a database replica |
| `make rotate-proof-key` | Rotate the proof key |

**Destructive operation:** `make teardown` wipes RKE2, etcd and every Longhorn volume on all nodes. It requires you to type `destroy` first.

### Accessing dashboards

Dashboards are ClusterIP only. Reach them with `kubectl port-forward`.

For the complete deployment walkthrough, see the [First Tenant guide](https://bedrockctl.com/docs/tutorials/first-tenant/).

## Project status

The platform runs end to end on a production cluster.

failover-basic is built, model checked and tested live. A whole PostgreSQL cluster was killed and cluster-2 took writes 57 seconds later with zero bytes lost. Its next version is designed, with the beatstore built and the first models of the court checked.

---

<p align="center">
  <sub>Bedrock · Apache License 2.0</sub>
</p>
