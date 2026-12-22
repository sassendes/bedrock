---
aliases: ["/reference/buckets-and-keys/"]
title: "Buckets and keys"
weight: 8
description: "The S3 buckets in Garage, the key that can use each one and the Secret that key is stored in."
---

All buckets are created by the `garage-init` Job in `software-defined-datacenter/declarations/storage/garage/buckets.yaml`. Each bucket has its own access key, scoped to that bucket only, and no key has owner rights, so no workload can change bucket settings or delete a bucket. The Job writes each key into a Secret in the namespace that uses it, with the fields `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`.

## Buckets

| Bucket | Used for | Key permissions | Secret |
|---|---|---|---|
| `<cluster>-backups` | WAL archive and base backups of each database cluster | Read and write | `<cluster>-backups` in the cluster's namespace |
| The primary's `<cluster>-backups` | Restoring the replica clusters from the primary's archive | Read only | `<primary>-backups-ro` in each replica's namespace |
| `loki-data` | Loki chunks and index | Read and write | `loki-data` in `observability` |
| `tempo-data` | Tempo trace blocks | Read and write | `tempo-data` in `observability` |

With the clusters in the repository, that means one `-backups` bucket per database cluster, plus one read-only key per replica cluster for the primary's archive. The Secret has the same name in every namespace, `cluster-1-backups-ro`, and the key behind it is its own: in Garage it is called `cluster-1-backups-ro-<namespace>`. Remaking the key of one namespace never touches another.

## Endpoint

| Setting | Value |
|---|---|
| Endpoint | `http://garage.garage.svc:3900` |
| Region | `garage` |

Clients built on recent AWS SDKs must set `AWS_REQUEST_CHECKSUM_CALCULATION` and `AWS_RESPONSE_CHECKSUM_VALIDATION` to `when_required`, because Garage does not accept the newer default checksums. The database clusters set both in their `env`.

## How the Job behaves

- It waits until every Garage node is up, then applies the cluster layout if none exists.
- It skips any bucket whose Secret already exists, so running it again never replaces a working key.
- If a bucket exists but its Secret is gone, it creates a new key for the existing bucket. The old key keeps working until it is removed with the Garage admin API.
- Its service account can create Secrets, but can only read the ones listed above, and only in the namespaces it is bound to.

## Who can reach Garage

Network policy limits S3 traffic to Loki, Tempo, the database namespaces, the blackbox exporter and Prometheus. Holding a key is not enough on its own: a pod in any other namespace cannot open a connection to port 3900.
