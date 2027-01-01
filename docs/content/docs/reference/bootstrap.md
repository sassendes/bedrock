---
aliases: ["/reference/bootstrap/"]
title: "Bootstrap"
weight: 6
description: "The files, variables and stages of the bootstrap and teardown playbooks."
---

## Commands

| Command | Runs |
|---|---|
| `make deploy` | `ansible-playbook -i software-defined-datacenter/lifecycle/kubernetes/config/hosts.ini software-defined-datacenter/lifecycle/kubernetes/bootstrap/bedrock-bootstrap.yml` |
| `make teardown` | `ansible-playbook -i software-defined-datacenter/lifecycle/kubernetes/config/hosts.ini software-defined-datacenter/lifecycle/kubernetes/bootstrap/bedrock-teardown.yml` |
| `make redeploy` | Teardown, then deploy |
| `make upgrade` | Moves every node to the RKE2 version in `config/rke2-version.yml`, one at a time, see [upgrade a component]({{< relref "/docs/tasks/upgrade-component" >}}) |
| `make check` | Syntax check of the bootstrap, upgrade and edge playbooks against the example inventories, and `make check-allowlist` |
| `make check-allowlist` | Fails if the three registry allowlist patterns are not identical |
| `make rotate-openbao-cert` | Issues OpenBao a new listener certificate and swaps it in without downtime, see [rotate OpenBao's certificate]({{< relref "/docs/tasks/rotate-openbao-cert" >}}) |
| `make rotate-openbao-seal` | Puts a new static seal key beside the old one, restarts every OpenBao pod, proves the new key alone unseals one pod and then removes the old key |
| `make rotate-proof-key` | Rotates the failover controller's proof key with an overlap, no downtime |
| `make edge` | Sets up every edge box, a fresh one or one that is already running. Uses `software-defined-datacenter/lifecycle/edge/config/hosts.ini`, or `EDGE_INVENTORY=path/to/hosts.ini` |
| `make rotate-grafana-password` | Sets a new Grafana admin password in Grafana, OpenBao and on the controller, no restart, see [rotate a secret]({{< relref "/docs/tasks/rotate-secret" >}}) |
| `make remove-longhorn-key` | Removes the Longhorn encryption key from the controller, once the cluster is known to hold the same one, see [rotate a secret]({{< relref "/docs/tasks/rotate-secret" >}}) |
| `make add-replica REPLICA=<name>` | Adds a live replica behind the current primary, see [add a live replica]({{< relref "/docs/tasks/add-replica" >}}) |

Set `INVENTORY=path/to/hosts.ini` to use another inventory file. The default `hosts.ini` is ignored by git; copy it from `hosts.example.ini`.

When the first server was rebuilt with an empty disk, the bootstrap stops before it writes anything on it. It would otherwise start a second cluster beside the one the other servers still run. Delete the old node with `kubectl delete node`, which also takes it out of etcd, then swap the two servers in `hosts.ini`: a server that still has its data goes in `server_init` and the rebuilt one in `server_join`.

The bootstrap refuses to run once a failover has happened, because it would turn the new primary back into a replica. Tagged runs, `--tags kyverno`, `longhorn`, `cnpg-operator`, `prometheus-operator`, `strimzi` or `config`, skip the database and still work, as described in [upgrade a component]({{< relref "/docs/tasks/upgrade-component" >}}).

## Inventory groups

| Group | Members |
|---|---|
| `server_init` | The first node, which creates the cluster |
| `server_join` | The other server nodes, joined one at a time |
| `rke2_servers` | Both groups together |
| `rke2_agents` | The agent nodes. They run workloads and hold no etcd |
| `rke2_nodes` | Every server and agent |

The bootstrap reads the node counts from these groups and hardcodes none of them. Servers must be an odd number so etcd keeps a majority.

## Variables

| Variable | Default | Effect |
|---|---|---|
| `rke2_version` | `v1.36.8+rke2r1` | RKE2 release to install. Set with its checksum in `software-defined-datacenter/lifecycle/kubernetes/config/rke2-version.yml` |
| `nats_enabled` | `false` | Deploy NATS JetStream |
| `valkey_enabled` | `false` | Deploy Valkey with Sentinel |
| `kafka_enabled` | `false` | Deploy Strimzi and Kafka |
| `kubeconfig` | `~/.bedrock/kubeconfig` | Where the admin kubeconfig is written on the controller |
| `failover_enabled` | `true` | Deploy the failover controller |
| `chaos_enabled` | `false` | Deploy brute-force on every node. Only for a staging cluster |
| `failover_dir` | `~/.bedrock/failover` | Where the proof keys are kept on the controller |

## Stages

| Stage | What runs |
|---|---|
| 1 | Node packages (open-iscsi, nfs-common, cryptsetup, lvm2), the etcd user, CIS kernel settings, the `dm_crypt` module, `multipathd` turned off |
| 2 | Audit policy, RKE2 configuration, Cilium configuration, RKE2 install from a checksummed release |
| 3 | The first server, then the others one at a time |
| 4 | `kubectl`, `crictl` and `ctr` links and the login profile on every node |
| 5 | Namespaces, priority classes and the ValidatingAdmissionPolicy |
| 6 | Kyverno, scaled to three admission replicas on three nodes, then its policies |
| 7 | Longhorn, with its RBAC rewritten without wildcards |
| 8 | CloudNativePG operator and prometheus-operator |
| 9 | Longhorn encryption key and storage classes, then OpenBao: five pods on raft, with a static seal key made once, initialized with 5 recovery shares and a threshold of 3, each pod unsealing itself. Then the Secrets Store CSI driver and the OpenBao CSI provider, the bedrock passwords made once on the controller, and OpenBao's kubernetes auth, the `apps` key value engine and one role per component. Then Garage and the bucket job, which read their secrets from OpenBao |
| 10 | cluster-1, the failover functions and the proof key loaded into it, the observer password set from OpenBao, the `openbao` and `bedrock_app` roles handed to OpenBao's database engine, its first backup, then cluster-2 and cluster-3 |
| 11 | Poolers, scheduled backups and disruption budgets |
| 12 | Event buses, if enabled |
| 13 | Loki, Alloy, Tempo, Prometheus and exporters, alerting, Grafana, OpenCost, Falco, dashboards |
| 14 | Token automount turned off on every default service account |
| 15 | The failover controller: its namespace, admission policies, proof key, then the workloads and their alerts |
| 16 | Network policies, then a check that every namespace running pods has one |

## Files the bootstrap writes on the nodes

| Path | Contents |
|---|---|
| `/etc/rancher/rke2/config.yaml` | RKE2 configuration, rendered from `rke2-config.yaml.j2` for the first server and the joining ones |
| `/etc/rancher/rke2/bedrock-audit.yaml` | API audit policy |
| `/var/lib/rancher/rke2/server/manifests/rke2-cilium-config.yaml` | Cilium settings |
| `/etc/sysctl.d/60-rke2-cis.conf` | CIS kernel settings and inotify limits |
| `/etc/modules-load.d/dm_crypt.conf` | Loads `dm_crypt` at boot for volume encryption |
| `/etc/profile.d/rke2.sh` | Sets `KUBECONFIG` and `CRI_CONFIG_FILE` at login |
| `/var/lib/rancher/rke2/server/logs/audit.log` | The API audit log, shipped to Loki |

## Files the bootstrap writes on the controller

| Path | Contents |
|---|---|
| `~/.bedrock/kubeconfig` | The admin kubeconfig |
| `~/.bedrock/openbao-init.json` | OpenBao's recovery shares and root token, mode 0600 |
| `~/.bedrock/openbao-seal.key`, `openbao-seal.id` | A copy of OpenBao's static seal key and its id, mode 0600. Without it a lost `openbao-seal` Secret means a lost OpenBao |
| `~/.bedrock/grafana-admin` | Grafana's admin password, also stored in OpenBao, mode 0600 |
| `~/.bedrock/valkey-password`, `valkey-replica-password`, `valkey-sentinel-password` | Valkey's `app`, `replica` and `sentinel` passwords, also stored in OpenBao, mode 0600 |
| `~/.bedrock/nats-route-password`, `nats-sys-password`, `nats-app-password` | NATS passwords, also stored in OpenBao, mode 0600 |
| `~/.bedrock/garage-rpc-secret`, `garage-admin-token` | Garage's RPC secret and admin token, also stored in OpenBao, mode 0600 |
| `~/.bedrock/failover/` | The failover controller's proof keys |
