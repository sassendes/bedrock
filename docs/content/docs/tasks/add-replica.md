---
aliases: ["/tasks/add-replica/"]
title: "Add a live replica"
weight: 19
description: "Put a new live replica behind the current primary with one command, for example after a failover left none."
---

After a failover the old primary stays fenced and the delayed replica is never promoted, so there is no live replica left and `BedrockNoLiveReplica` pages. A second failover needs a new one.

```sh
make add-replica REPLICA=cluster-4
```

Names are never reused: a name whose namespace or Garage bucket already exists is refused, because the old bucket holds another database's WAL.

## What it does

1. Reads every database cluster's `bedrockctl.com/db-role` label and checks it against its spec. It stops if any label disagrees, or if there is not exactly one healthy, unfenced primary.
2. Creates the namespace, labelled `bedrockctl.com/database: "true"`, so the priority class policies and the registry allowlist cover it without any name list. Then it gives the namespace its own OpenBao policy and role `db-<replica>` and the SecretProviderClass that issues its certificates from `pki_db`, and waits for the four `<replica>-pki-*` secrets.
3. Applies the replica's own network policy. Garage, the operator, monitoring, the failover controller and the other database clusters already select database namespaces by label, so nothing outside the replica's namespace changes.
4. Runs a Garage job: a bucket and a read-write key for the replica, and one read-only key per pair below, each with its own name so no other replica's key is ever deleted.
5. Pairs the replica with every cluster that can become primary (the primary and every live replica), and every existing replica with the new one: the replica streams with its own replication certificate and `sslmode=verify-full`, since every cluster's certificate comes from the same intermediate. The stream on 5432 is already allowed by the database label rule.
6. Takes a fresh base backup of the primary, then creates the cluster, its pooler and its scheduled backups, with an `externalClusters` entry for every peer.
7. Waits until it is healthy and streaming, then adds an `externalClusters` entry for it to every other replica, so the decider can repoint them to it if it is ever promoted.

## Options

| Variable | Default |
|---|---|
| `instances` | 3 |
| `storage` | 10Gi |
| `wal_storage` | 10Gi |
| `image` | the PostgreSQL image pinned in `database/cluster-1.yaml` |

Pass them with `-e`, for example `ansible-playbook software-defined-datacenter/lifecycle/kubernetes/database/add-live-replica.yml -e replica=cluster-4 -e storage=20Gi`.
