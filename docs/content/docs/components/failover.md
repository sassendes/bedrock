---
aliases: ["/components/failover/"]
title: "Failover controller"
weight: 8
description: "bedrock's own controller that promotes cluster-2 when cluster-1 is lost, only on proof: how it decides, what it is allowed to do and what stops it."
---

The failover controller is written for bedrock. It watches the primary PostgreSQL cluster, and when cluster-1 is lost it fences it, promotes cluster-2, moves the other replicas to follow cluster-2 and points `postgres-rw` at cluster-2's pooler.

It does this only on proof. Postgres proves it is alive by signing a challenge. Death needs a majority of nodes and three independent witnesses. The part that acts holds no authority of its own: admission refuses every one of its writes unless a separate verifier approved that exact run.

| | |
|---|---|
| Namespace | `bedrock-failover` |
| Image | `ghcr.io/sassendes/bedrock-failover`, one image with four binaries, pinned by digest |
| Code | `software-defined-datacenter/failover/failover-basic/`, Go, with TLA+ models in `software-defined-datacenter/failover/failover-basic/model/` |
| Manifests | `software-defined-datacenter/declarations/failover/failover-basic/` |
| Deployed by | The bootstrap, when `failover_enabled` is true (the default) |
| Priority class | `bedrock-data` |

{{< diagram "failover-parts" "Observers vote, the verifier judges and approves, the leading decider acts, the checker is the fallback. Each ConfigMap has one writer." >}}

## The parts

| Part | Runs as | Does | Never does |
|---|---|---|---|
| Observer | Two DaemonSets, `bedrock-observer-a` and `bedrock-observer-b`, so two per node | Writes a heartbeat to the primary, has postgres sign the round's challenge, votes up, down or abstain | Act on a database |
| Verifier | One Deployment, `Recreate` | Issues a challenge every round, checks every signature, asks the four witnesses, approves or revokes a run | Touch a database or a cluster object |
| Decider | One Deployment with two pods on different nodes, one holds the `bedrock-decider` Lease | Counts the votes, opens a run, fences, promotes, repoints, flips | Act without the verifier's approval |
| Checker | One Deployment | Wakes when the normal path is broken. Halts everything if the database is up, pages if it is down | Fail anything over |

Each part has its own service account. The observers, the verifier and the checker can read the clusters but change nothing in them. Only the decider has write permissions on clusters, pods and services, and admission gates every one of those writes.

## Proof of life

Every observer connects to the primary as `bedrock_observer` over TLS, verifying the server certificate against OpenBao's `pki_db` intermediate, and runs two statements:

1. It writes its heartbeat row with a nonce and reads it back. The write must commit.
2. Only after the commit, it calls `bedrock.bedrock_prove(challenge, observer)`. Postgres returns an HMAC-SHA256 over the key id, the challenge, the observer, the instance, the system identifier, the timeline, the WAL position, whether it is in recovery and the time.

The key sits in `bedrock.bedrock_proof_key`. The observer login cannot read that table. The function runs as its owner, so postgres signs with a key the observer never sees. The verifier holds the same key in the `bedrock-proof-keys` Secret and checks every signature.

A signature is valid only if it covers this round's challenge, names the observer that carries it, verifies with a known key and says the instance is not in recovery. A valid signature is called an up, and one up outweighs every vote that says dead.

| Postgres state | Heartbeat write | Signed | Vote |
|---|---|---|---|
| Primary, healthy | Commits | Yes | Up |
| Standby | Refused, read only | No | Not primary |
| Primary, commit stuck (lock, synchronous standby gone, disk full) | Times out | No | Down, marked stuck |
| Primary with `default_transaction_read_only` | Refused while not in recovery | No | Down, marked stuck |
| Login refused (wrong password or a `pg_hba` reject) | Refused with SQLSTATE class 28 | No | Abstain. Postgres answered, so it is alive. The observer never asks the others |
| Not reachable | No connection | No | Asks the other observers first |

The heartbeat table, the key table, `bedrock_prove`, `bedrock_receiver` and the `pgcrypto` extension it signs with are in `software-defined-datacenter/failover/failover-basic/observe/heartbeat.sql`, in their own `bedrock` schema owned by the superuser. They are not in `public` on purpose: the application user owns its database, and with it the `public` schema, so it could drop anything there and blind the controller. The bootstrap loads them into the cluster-1 primary on every deploy and moves any older copy out of `public`. The replica clusters receive them through replication.

The observers and the verifier read the observer password from OpenBao through the Secrets Store CSI driver and read the file again on every connection, so a changed password is picked up without a restart. See [rotate a secret]({{< relref "/docs/tasks/rotate-secret" >}}).

## Votes

An observer that cannot reach the primary does not vote down on its own. It asks the other observers over mutual TLS on port 8443, each of which checks the primary itself and signs its answer:

| What the others report | The observer votes |
|---|---|
| Down as well | Down |
| Up | Abstain, its own path is broken |
| Login refused | Abstain, postgres is answering them |
| No answers | Abstain, it is isolated |

Each observer writes its votes to its own ConfigMap, `vote-<node>-<slot>`, on every probe. The decider measures freshness from that write, so it has to happen even when the vote did not change: about three writes a second into etcd for three nodes, which etcd handles easily. Admission reads the node and the pod name from the observer's service account token, so an observer can write only its own object.

The two observers on a node run the same binary from the same image. The pair protects against one pod crashing, being stuck, losing its network path or being compromised, since one of them alone can never vote its node down. It does not protect against a bug in the code itself, which both would share.

The two observers on a node count as one vote:

| Observer a | Observer b | The node votes |
|---|---|---|
| Down | Down | Down |
| Up, signed | anything | Up |
| Down | Abstain or missing | Abstain |

The node that runs the primary does not vote on it. A vote counts only while it is fresh: the decider measures its age on its own clock from the moment its sequence number changed, and drops it after 6 seconds.

## Rounds and the verifier

The verifier closes a round every 4 seconds, whatever the evidence shows, and opens the next one with a new random challenge in `bedrock-round`. The round also keeps the previous challenge, which only the checker uses: observers pick up a new challenge on their next probe, so right after a rotation most votes still carry the old one. A signature belongs to one round, so one taken before a crash cannot be replayed later.

For each primary, the verifier counts the node votes and asks four witnesses:

| Witness | Says dead when | Says alive when | Silent when |
|---|---|---|---|
| Replicas | Every replica cluster (cluster-2, cluster-3) reports its stream from the primary gone or older than 10 seconds. The dead cluster's own standbys are never asked: a live one means CloudNativePG promotes it, a dead one died with the cluster | Any of them streams | None can be reached |
| Instance manager | `/readyz` on port 8000 answers anything but 200, over TLS checked against the `pki_db` intermediate | `/readyz` answers 200 | It cannot be reached |
| Kubelet | The postgres container is terminated, waiting or not Ready, read from the pod status in the API, or its node has not reported for 60 seconds | The container is running and Ready | The node is not Ready for any other reason or for a shorter time, so its report is stale |
| API | CloudNativePG recorded the instance as not primary | It recorded it as primary | Nothing is recorded |

The kubelet is read through the API and never through the kubelet proxy, because the permission to use that proxy also allows running commands in pods.

| Outcome | When |
|---|---|
| Up | At least one valid signature |
| Proven dead | No valid signature, a majority of eligible nodes vote down and 3 of the 4 witnesses say dead |
| Contradiction | A valid signature while 3 witnesses say dead. Nothing acts, a person is paged |
| Unknown | Anything else. Nothing acts |

A silent witness never counts as dead, with one exception: a node that has stopped reporting for 60 seconds is dark, and dark means dead. The kubelet witness then says dead, which gives the third witness when a whole zone is lost. One dead node is still CloudNativePG's job: it promotes a standby on another node, the primary moves and the run closes. This controller acts when no standby is left to promote.

A node that is Ready false but still reports is not dark. Its kubelet answers, so it stays silent here and holds the fence.

The observers on a dark node lose their vote, so the majority is counted over the nodes that still report. The API server only answers on the side that holds etcd's quorum, so the side that was cut off can never decide.

This is a choice. A zone that is only cut off and still running looks the same as a dead one. Clients stuck on its side can keep writing to cluster-1 until it comes back, and those writes are lost. cluster-1 stays fenced and its pods stay marked for deletion, so they are killed when the nodes return.

If two different instances sign as primary in two consecutive rounds, the verifier pages a split brain. One round of it is normal during a switchover.

## Deciding to act

Every database cluster declares its role with the label `bedrockctl.com/db-role`: `primary`, `live` or `delayed`. A cluster labelled `unmanaged`, such as a point in time restore, is skipped entirely: it is never watched and never reported as a problem. The controller works the role out from the spec as well (`spec.replica.enabled` false is a primary, a replica with `minApplyDelay` is delayed, any other replica is live) and the two must agree. A cluster with no label, or one whose label contradicts its spec, is refused and paged, and a refused primary takes its whole family out of every decision. A relabel by hand can therefore never get a delayed replica promoted. A promotion sets the label to `primary` in the same write that ends replica mode. The fence sets the old primary's label to `fenced` in the same write as the fence annotations, so nothing that selects the primary by label finds the dead cluster. `fenced` is valid only on a cluster whose spec is a primary. A cluster labelled `fenced` without the fence annotations, such as one unfenced by hand, is paged and never acted on.

The leading decider ticks every second. A primary becomes suspect when a majority of eligible nodes vote down and no node votes up. It is declared dead after it stays suspect for:

| Cluster-1 has | Wait |
|---|---|
| A Ready standby instance | 60 seconds, so CloudNativePG can promote it first |
| No Ready standby | 30 seconds |

CloudNativePG itself starts a promotion inside the cluster within about 10 to 30 seconds. While its phase says it is failing over, switching over, upgrading or restarting the primary, the decider waits and clears its suspicion.

Even when a primary is dead, the decider holds and pages instead of acting when:

| Hold | Reason |
|---|---|
| The cluster has the annotation `bedrockctl.com/failover-pause: "true"` | A person paused it |
| `dataDurability: required` | A dead standby looks like a dead primary when commits wait for it |
| More than one observer node abstains or is silent | The vote is too thin |
| With more than two primaries watched, two or more are suspect at once | Something wider is wrong, such as the network |
| The last failover of this primary was less than 10 minutes ago | Cooldown |
| One failover already ran in the last hour, across all primaries | Cap |
| No live replica has a Ready instance | There is nothing safe to promote |

The delayed replica, cluster-3, is never promoted automatically. The verifier does not take the API's word for which replica is delayed: it asks the candidate's postgres for `recovery_min_apply_delay` and refuses anything but 0.


## A failover run

The decider opens a run by writing `claim-<namespace>.<name>`. Writing it is a compare and swap on the object's version, so two deciders can never open the same run. The claim records an epoch, the instance that died, the candidate, the followers and the nodes that ran an instance. Every step after that reads only the claim, so a decider that takes over the lease resumes the same run.

{{< diagram "failover-run" "Each step is safe to repeat. Before the fence, any proof of life ends the run." >}}

| Step | The decider | It moves on when |
|---|---|---|
| Claimed | Waits for the verifier's approval | The approval is valid for this epoch and instance, the verifier is still closing rounds and the fence can finish: every node that ran an instance is Ready or dark. The step is saved as Fencing before cluster-1 is touched |
| Fencing | Sets `cnpg.io/reconciliationLoop: disabled`, `cnpg.io/hibernation: "on"` and `bedrockctl.com/db-role: fenced` on cluster-1 in one write, deletes its instance pods and scales its poolers to 0 | Every pooler of cluster-1 is at 0 instances and every node that ran an instance is either dark, with its pod marked for deletion, or has been Ready without a break since before the claim with no instance pod left on it |
| Fenced | Checks the fence again, then sets `spec.replica.enabled: false` on cluster-2 | The fence still holds and the patch is applied |
| Promoting | Waits for cluster-2's new primary and not for its standbys | The new primary is Ready and has signed a committed write, or cluster-2 is healthy. After 5 minutes it moves on anyway, since cluster-1 is fenced, and pages until the new primary is up |
| Promoted | Points every `ExternalName` Service labelled `bedrockctl.com/points-at` in the `-flip-namespaces` at cluster-2's pooler | Done. A flip namespace that does not exist is skipped, so with none the step passes at once. A namespace that exists with no labelled Service fails the step and pages. A retry after a crash counts the Services this run already moved, recognised by the new label, the approved host and this epoch |
| Flipped | Points every follower's `spec.replica.source` at cluster-2 | Done for every follower. One that cannot be moved pages and is tried again every second, with the clients already on cluster-2. One that no longer exists is skipped |
| Repointed | Closes the claim | |

For about a minute after the promotion cluster-2 can run with no standby of its own, while CloudNativePG rebuilds them on the new timeline.

The poolers go to 0 so nothing can reach cluster-1 if someone removes the fence by hand later. A client that connects to `cluster-1-pooler-rw` directly instead of `postgres-rw` finds no pgbouncer. They are scaled and never deleted, so a rejoin only scales them back.

The list of nodes the fence is verified on is taken when the claim opens and taken again when the step is saved as fencing, since reconciliation is still on in between and an instance pod can move to another node. The nodes are checked before cluster-1 is touched. If one came back after the claim opened, the run closes and the next one starts clean. If one is not Ready but still reports, the decider holds and pages. A fence is verified on node readiness, not only on the pod list. A pod that was force deleted while its node was away may still run there when the node returns, so any Ready transition after the claim fails the fence. A fence that does not verify within a minute halts the run and pages. A halted run waits for a person: once the cause is fixed, delete the `claim-<namespace>.<name>` ConfigMap in `bedrock-failover`. The controller never claims a cluster that is already fenced, so finish that failover by hand. Because the step is saved before the fence starts, a run never closes with cluster-1 half fenced. A cluster that carries a fence annotation with no open or halted run behind it pages.

The verifier approves a run only when all of these hold:

- the outcome for this round is proven dead
- the instance proven dead is the one the claim names, and it is still the current primary
- if cluster-1 has a Ready standby, the same instance was proven dead in every round for the last 60 seconds
- the checker is not halting

Then the verifier checks the candidate itself. It refuses and pages when the candidate is not a live replica of cluster-1, has no Ready instance, cannot be read, or runs with a `recovery_min_apply_delay` other than 0. It then compares how far the candidate has replayed, read with `pg_last_wal_replay_lsn()`, with the highest WAL position postgres ever signed for cluster-1:

| Candidate | The verifier |
|---|---|
| At or past the signed position | Approves at once. No signed write is lost |
| Behind, and its replay still moves | Waits. The candidate is still replaying WAL cluster-1 archived to Garage, so every second of waiting saves writes. This is also the case of a live replica bootstrapped again from Garage after an earlier failover: CloudNativePG reports it Ready while it replays, so the wait is what keeps those writes |
| Behind, and its replay has not moved for 12 seconds | Approves, so the database is never left down waiting for a person, and reports the gap in bytes. Whatever is missing was never archived and cannot be replayed. `BedrockFailoverLostWrites` pages with it |
| No signed position for cluster-1 to compare with | Follows the same rule: waits while the replay moves, approves once it stops, and reports the loss as unknown (-1). `BedrockFailoverLostWrites` pages with it |

The 12 seconds assume Garage hands over each WAL segment faster than that. If it is slower, raise `-stall`.

The approval names the candidate and the host `postgres-rw` may point at. A revoked or closed approval names neither.

Until the fence starts, the run ends without a fence when a fresh up arrives, the verifier revokes, the checker halts, or CloudNativePG has moved the primary to another instance. A claim that gets no approval within 5 minutes closes too, since nothing was touched. If cluster-1 still looks dead the decider opens the next one by itself, and it pages from the first timeout until the run goes through or the database comes back. A timed out claim does not count toward the cooldown or the hourly cap. After the fence starts, the old primary cannot sign, so the approval stands and the run is finished.

The decider also refuses to act on an approval once the verifier has stopped closing rounds for 15 seconds, measured on its own clock and from the round's issue time.

Writes made in the last seconds before cluster-1 died, after the last signature, are not covered by any proof. Like any asynchronous replica, cluster-2 can miss them.

## Admission

The decider has the permissions to fence and promote. Admission decides when it may use them. The policies are ValidatingAdmissionPolicies in `software-defined-datacenter/declarations/failover/failover-basic/admission.yaml` and run inside the API server.

| Policy | Rule |
|---|---|
| `bedrock-failover-params-stay` | Nobody deletes the Lease, `bedrock-approvals` or `bedrock-checker`, because the policies below read them |
| `bedrock-vote-owner` | An observer writes only `vote-<its node>-<its slot>`, with matching `node` and `slot` inside, and never deletes |
| `bedrock-court-writers` | Only the verifier writes `bedrock-round` and `bedrock-approvals`, only the checker writes `bedrock-checker`, only an observer writes `vote-*`, only the decider writes `claim-*`, Kyverno writes nothing here, and none of them writes anything else here |
| `bedrock-decider-holds-lease` | A decider write comes from the pod that holds the Lease, and its only ConfigMaps are claims |
| `bedrock-decider-approved` | A cluster or Service write carries an epoch with a valid approval. A cluster write changes `spec.replica.enabled` and `spec.replica.source` and nothing else, and never turns a cluster into a replica. Only the cluster an approval names in `.candidate` is promoted. Only the approved target whose current primary is the approved instance is fenced. A fence sets both fence annotations to their one fixed value, and a decider can never take them off. No other annotation changes but the epoch. Only a follower is repointed. The only label a decider changes is `bedrockctl.com/db-role`: to `primary` only in the write that promotes, and to `fenced` only in the write that fences. A promotion that does not set `primary` is refused, and so is a write that changes the label alone. `postgres-rw` may only point at the approval's `.host`, which must end in `.svc.cluster.local`. A missing key denies. A pod delete targets an instance pod of a cluster with a valid approval. A pooler write only scales a pooler of the approved dead primary to 0 and changes nothing else in it |
| `bedrock-failover-pods` | A pod in `bedrock-failover` runs only the `bedrock-failover` image pinned by digest, with cpu and memory limits. This lives in the API server and not in Kyverno, so the controller's pods can always be recreated even while Kyverno is down |
| `bedrock-checker-halt` | While the checker holds any primary, every decider write to clusters, pods and Services is refused |

The policies that read an object deny everything they match when the object is missing. That is why `admission.yaml` creates those objects first, why their deletion is refused, and why the policies only match namespaces labelled `bedrockctl.com/failover-scope: "true"`: `cluster-1`, `cluster-2`, `cluster-3` and `bedrock-failover`. To remove the controller, delete the policies and their bindings before the namespace.

## The checker

The checker sleeps while the normal path works. It wakes for a primary when any of these is true:

- the verifier has not closed a round for 15 seconds
- the `bedrock-decider` Lease has expired
- fewer than a majority of eligible nodes have both observers voting in the current round

Awake, it calls the primary's `/readyz` itself:

| The database | The checker |
|---|---|
| Up | Writes `<target>.halt: "true"` to `bedrock-checker`. Admission blocks every decider action, the verifier revokes, the decider closes its claim. No page, a healthy database needs nobody |
| Down | Pages a person, because the normal path cannot act |

It never halts between the start of a fence and the moment the clients have moved, because finishing a run is safer than stopping half way. A run that only waits to repoint a broken follower does not hold it back. A halt on any primary holds every primary, because admission reads the halt flags as one set.

Its quorum check accepts votes carrying the current challenge or the one before it, so the normal gap between a round rotating and the observers' next probe never wakes it.

## A primary that stops writing

A primary that answers but cannot commit is not proven dead: the replicas, the instance manager, the kubelet and the API still see it alive. The controller never fails it over. Every observer reports how long its writes have been stuck in `bedrock_observer_write_stuck_seconds`, and `BedrockPrimaryNotWriting` pages when every observer has seen no commit for two minutes.

## Objects it keeps

| Object | Kind | Written by | Holds |
|---|---|---|---|
| `vote-<node>-<slot>` | ConfigMap | That observer | Its votes per primary, its public exchange key, a sequence number |
| `bedrock-round` | ConfigMap | Verifier | The round number and challenge, last round's valid ups, signers, outcomes, the highest signed WAL position, when each primary was first proven dead |
| `bedrock-approvals` | ConfigMap | Verifier | One slot per primary: state, epoch, round and the approved instance |
| `bedrock-checker` | ConfigMap | Checker | One halt flag per primary |
| `claim-<namespace>.<name>` | ConfigMap | Leading decider | One run: epoch, step, instance, candidate, followers, nodes, timings, notes |
| `bedrock-decider` | Lease | Deciders | Which decider leads |

## Secrets

| Secret | Used by | Source |
|---|---|---|
| `apps/failover/observer` in OpenBao | Observers, verifier | Mounted through the SecretProviderClasses `bedrock-observer-pg` and `bedrock-verifier-pg` (`software-defined-datacenter/declarations/failover/failover-basic/openbao-secrets.yaml`) |
| `bedrock-proof-keys` | Verifier | Created by the bootstrap from `~/.bedrock/failover/proof-keys` on the controller machine |
| `bedrock-observer-exchange` | Observers | A SecretProviderClass that issues a 72 hour certificate from OpenBao's `pki_failover` intermediate and mounts it with the intermediate's CA. The CSI driver renews it and the observer reloads it from disk without a restart |
| `bedrock-db-ca` | Observers, verifier, checker | A SecretProviderClass that mounts `pki_db/cert/ca` at `/etc/bedrock/db-ca` (`-ca-dir`). Every database cluster's certificates come from that intermediate, so a cluster added later is trusted with no change here. Only the intermediate is trusted, so a certificate from another intermediate under the same root is refused |

The proof key is generated once on the controller machine and never leaves it except into postgres and the verifier. To replace it, see [rotate the proof key]({{< relref "/docs/tasks/rotate-proof-key" >}}).

## Network

`software-defined-datacenter/declarations/failover/failover-basic/netpol.yaml` covers the namespace. The database namespaces allow the matching ingress.

| From | To | Port |
|---|---|---|
| Observers | Observers | 8443 |
| Observers | Database instances | 5432 |
| Verifier | Database instances | 5432, 8000 |
| Checker | Database instances | 8000 |
| All four | API server | 6443 |
| Prometheus | All four | 9090, `/metrics` only |
| Kubelet | All four | 9090, `/healthz` |

## Settings

Every value is a flag on the binary. The defaults are the values in use.

| Flag | Binary | Default | Effect |
|---|---|---|---|
| `-probe-interval` | observer | 2s | Time between checks |
| `-suspect-probe-interval` | observer | 500ms | Time between checks while a primary looks down |
| `-check-timeout` | observer, verifier | 1s | Deadline of one check, also the `statement_timeout` |
| `-ask-timeout` | observer | 1.5s | How long to wait for the other observers |
| `-round` | verifier | 4s | Length of a round |
| `-dead-witnesses` | verifier | 3 | Witnesses that must say dead |
| `-cnpg-grace` | verifier, decider | 1m | CloudNativePG's time to promote inside the cluster |
| `-max-stream-lag` | verifier | 10s | A replica stream older than this counts as gone |
| `-stall` | verifier | 12s | A candidate behind the last signed position is approved once its replay has not moved for this long |
| `-dead-after` | decider | 30s | Time suspect before dead, without a Ready standby |
| `-freshness` | decider | 6s | How long a vote counts |
| `-cooldown` | decider | 10m | No second failover of the same primary within this |
| `-cap-count`, `-cap-window` | decider | 1, 1h | Failovers allowed per window, all primaries together |
| `-brake-count` | decider | 2 | Primaries suspect at once that stop every decision |
| `-max-abstain` | decider | 1 | Abstaining or silent nodes tolerated |
| `-dark-after` | decider, verifier | 60s | A node that stopped reporting for this long counts as dead and loses its vote |
| `-claim-timeout` | decider | 5m | A claim with no approval after this long closes, pages and is tried again |
| `-fence-verify-timeout` | decider | 1m | A fence not verified within this halts |
| `-promote-timeout` | decider | 5m | How long to wait for the promoted cluster to be healthy |
| `-round-stale` | decider, checker | 15s | The verifier counts as stalled after this |
| `-observers-per-node` | decider, verifier, checker | 2 | Observers folded into one node vote |
| `-flip-namespaces` | decider | none | The only namespaces whose `ExternalName` Services are repointed. A namespace that does not exist is skipped |

## Pausing failover

Set the annotation on the primary cluster:

```sh
kubectl -n cluster-1 annotate cluster cluster-1 bedrockctl.com/failover-pause=true
```

The controller keeps watching and paging but never acts on that cluster. Remove the annotation to resume:

```sh
kubectl -n cluster-1 annotate cluster cluster-1 bedrockctl.com/failover-pause-
```

## Monitoring

All four parts serve `/metrics` and `/healthz` on port 9090. `/healthz` returns 503 when the last good round is older than about three intervals, so a part that hangs is restarted. A PodMonitor in `software-defined-datacenter/declarations/failover/failover-basic/monitoring.yaml` scrapes them, and the same file holds the alerts, listed in [alert rules]({{< relref "/docs/reference/alerts" >}}).

| Metric | Meaning |
|---|---|
| `bedrock_observer_ballot` | Each observer's current vote per primary |
| `bedrock_observer_write_stuck_seconds` | How long the primary has answered without committing |
| `bedrock_observer_peers` | Other observers this one reaches |
| `bedrock_observer_exchange_cert_expiry_timestamp_seconds` | When the exchange certificate this observer loaded expires |
| `bedrock_verifier_outcome` | Up, proven dead, contradiction or unknown, per primary |
| `bedrock_verifier_dead_witnesses` | Witnesses that say dead |
| `bedrock_verifier_round` | The current round number |
| `bedrock_verifier_promoted_behind_bytes` | Signed WAL the new primary did not have at approval, per run; 0 when nothing was lost, -1 when unknown |
| `bedrock_failover_state` | Alive, suspect or dead, per primary |
| `bedrock_failover_votes` | Up, down and abstain counts, per primary |
| `bedrock_failover_claim_open` | Open runs and their step |
| `bedrock_failover_watched` | The namespace of every cluster the controller watches. A fenced or `unmanaged` one is not in it |
| `bedrock_failover_leader` | 1 on the decider that leads |
| `bedrock_checker_active`, `bedrock_checker_halt` | Whether the checker is awake and halting, per primary |

## Model checking

Each rule was written as a TLA+ model and checked with TLC before it was coded. The models are in `software-defined-datacenter/failover/failover-basic/model/`. Every rule has a variant with the rule removed that TLC must break, and canaries that prove the good paths are reached.

| Model | Checks |
|---|---|
| `Proof` | An up cannot be forged, no failover while the API tells the truth, liars cannot block a real outage |
| `Evidence` | Witnesses and votes never prove a live database dead |
| `Approval` | One approval slot per primary, no write from an old run |
| `Instances` | Two instances signing as primary in two consecutive rounds page a split brain, a switchover does not |
| `Pairs` | Two observers per node: two liars anywhere cannot vote a live database down |
| `Halt` | A stalled verifier with a recovered database never leads to a fence |
| `Promotion` | Sign after commit, the CloudNativePG minute, the instance pin, the stuck write page. No run ever waits for a person. Catch-up is modelled here as a fixed window; the rule in the code, waiting while replay moves, is checked in `Candidate` |
| `Candidate` | Only a ready live replica with no apply delay is promoted, and only what the verifier checked. Fence, promote and flip are bound to the approval. A candidate is never promoted while its replay could still move |
| `HalfFence` | The run is saved as fencing before the fence starts, so a half done fence is never orphaned |
| `Signer` | A signature counts for the cluster it names, never a sibling sharing the system identifier |
| `Decider` | The claim steps, and a force deleted pod on a node that comes back never leaves two primaries. That holds when the fence saw every node. The `DeciderDark` variants cover a promotion over a dark node, where a second primary can run until the node returns and is stopped then. They were added after the code and have not been run with TLC yet |
| `Exchange`, `Fallback` | The observer exchange, and how observers hand over when quorum is lost |

## What it does not do

- It does not handle a bad `DROP`, `DELETE` or `UPDATE`. Pausing cluster-3's replay and rolling it forward is done by a person.
- It does not handle one dead node while cluster-1 still has a standby. CloudNativePG promotes that standby inside cluster-1.
- It does not save writes made on the wrong side of a cut. A dark zone counts as dead.
- It does not add a live replica after a failover. cluster-1 stays fenced and there is no live replica left, so `BedrockNoLiveReplica` pages and a person runs `make add-replica REPLICA=<new name>`. The new replica streams from the current primary, and every other replica is prepared to follow it if it is promoted later.
- It does not fail over a primary that is alive but not writing. It pages.
