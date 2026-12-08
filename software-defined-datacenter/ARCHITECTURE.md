# Architecture

This is the shape of the datacenter in one page. The details of every part are on the docs site.

```text
                      edge  (the firewall pair, WireGuard, ingress)
                        │
  ┌─────────────────────┴──────────────────────────────────────────────┐
  │ RKE2 + Cilium          every pod denied by default, opened per pod │
  │ Kyverno + admission    what may run and what the failover may do   │
  │                                                                    │
  │ OpenBao ──► Secrets Store CSI ──► every secret and certificate     │
  │                                                                    │
  │ cluster-1 (primary) ──► cluster-2 (live) ──► cluster-3 (delayed)   │
  │      ▲ postgres-rw                                                 │
  │      └── failover-basic: observers ► verifier ► decider            │
  │                                                                    │
  │ Longhorn (encrypted volumes)       Garage (S3 for backups and logs)│
  │ Prometheus  Loki  Tempo  Grafana  Alertmanager  Falco              │
  └─────────────────────┬──────────────────────────────────────────────┘
                        │ WAL and backups
                       dr  (the sites that take over)
```

## Layers

**Nodes.** Any machines you can reach over SSH. RKE2 turns them into a Kubernetes cluster with etcd on the servers.

**Network.** Cilium replaces kube-proxy. A cluster wide policy denies every pod in both directions except DNS. Each pod then opens exactly the flows it needs in its own policy. Hubble shows every flow and every drop.

**Admission.** Kyverno decides which images may run and how pods must be shaped. ValidatingAdmissionPolicies inside the API server bind every write of the failover decider to an approval.

**Storage.** Longhorn gives every pod a replicated block volume encrypted with LUKS. Garage is the S3 store for database backups, logs and traces.

**Secrets.** OpenBao runs three pods on raft. The Secrets Store CSI driver mounts each secret into the pod that declared it. OpenBao's PKI issues the certificates for the databases and the failover.

**Databases.** CloudNativePG runs three clusters. cluster-1 is the primary with a synchronous standby inside it. cluster-2 is a live replica cluster that can be promoted. cluster-3 replays with a delay and is never promoted. Each cluster has its own pooler. Clients connect to `postgres-rw` in the `database` namespace and the failover moves it.

**Failover.** Two observers per node probe the primary and ask it to sign a proof of life. The verifier checks the proofs and approves a failover only on a proven death. The decider fences the old primary then promotes cluster-2 then repoints cluster-3 then flips `postgres-rw`. A checker watches the whole path from the side and halts it when the database looks up.

**Observability.** Prometheus, Loki, Tempo and Grafana hold metrics, logs and traces. Alertmanager raises the alerts. Falco watches system calls on every node.

## Between sites (coming next)

**Edge.** The firewall pair is the only door in and out. WireGuard links the datacenter to its DR sites and to the people who run it.

**DR.** The DR sites pull the WAL and the backups from this one. failover-advanced promotes a DR site when this one is lost.
