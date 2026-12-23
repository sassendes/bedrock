---
aliases: ["/tasks/upgrade-component/"]
title: "Upgrade a component"
weight: 12
description: "Move a bedrock component to a new version, keeping its image pinned by digest."
---

Every image in the repository is pinned by tag and digest, and every bundle the bootstrap downloads is checked against a sha256 checksum. An upgrade changes both the version and its pin, so the cluster only ever runs exactly what was reviewed.

## Before you begin

- Read the component's release notes for the versions between yours and the target. Some components, Longhorn among them, only support upgrading one minor version at a time.
- Make sure the tenant is healthy. Follow [verify a tenant]({{< relref "verify" >}}) first.

## Upgrade an image

1. Look up the digest of the new tag. The digest of the multi-arch index is the one to pin:

   ```sh
   docker buildx imagetools inspect grafana/loki:<new tag>
   ```

   Copy the `Digest:` line at the top.

2. Change the image in the component's file to the new `tag@digest`:

   ```yaml
   image: grafana/loki:<new tag>@sha256:<digest>
   ```

3. Check that the registry is allowed. Images in `observability` and `node-agents` must come from a publisher in the [registry allowlist]({{< relref "image-publishers" >}}). A new version from the same publisher is already allowed.

4. Apply the file and wait for the rollout:

   ```sh
   kubectl apply -f software-defined-datacenter/declarations/observability/loki/loki.yaml
   kubectl -n observability rollout status statefulset/loki
   ```

The same steps work for the PostgreSQL image, `imageName` in the database cluster files. CloudNativePG restarts the replicas first and then switches over the primary, because `primaryUpdateStrategy` is `unsupervised`. A minor PostgreSQL version can be changed this way; a major version needs a new cluster.

## Upgrade a bundled operator

Kyverno, Longhorn, CloudNativePG, the Prometheus operator and Strimzi are installed from their release manifests by `software-defined-datacenter/lifecycle/kubernetes/bootstrap/bedrock-bootstrap.yml`. The bootstrap does more than apply them: it checks each download against a checksum, removes Longhorn's wildcard RBAC and its cluster-wide Secret read, moves the Prometheus operator out of `default`, and gives Kyverno's admission controller one replica per node, the top priority class and anti-affinity. Never apply a release URL directly, because that undoes all of it.

1. Download the new manifest and compute its checksum:

   ```sh
   curl -sL <new release URL> | sha256sum
   ```

2. In the bootstrap task, change the version in the task name and the URL, and replace the `checksum` with `sha256:<new sum>`.

3. Run only that operator's tasks. They are tagged `kyverno`, `longhorn`, `cnpg-operator`, `prometheus-operator` and `strimzi`:

   ```sh
   ansible-playbook -i software-defined-datacenter/lifecycle/kubernetes/config/hosts.ini software-defined-datacenter/lifecycle/kubernetes/bootstrap/bedrock-bootstrap.yml --tags longhorn
   ```

   Strimzi only installs with Kafka turned on, so add `-e kafka_enabled=true` for it. A tagged run skips the database tasks, so it also works after a failover, when a full bootstrap refuses to run.

The bootstrap task is the record of which version a tenant runs, so a fresh install uses the new version from then on.

## Upgrade RKE2

The version and its checksum live in `software-defined-datacenter/lifecycle/kubernetes/config/rke2-version.yml`.

1. Set `rke2_version` to the new release and `rke2_sha256` to the checksum of `rke2.linux-amd64.tar.gz`, taken from `sha256sum-amd64.txt` on the release page.
2. Run the upgrade:

   ```sh
   make upgrade
   ```

Before anything changes, the upgrade checks that every node is `Ready` and not cordoned, that the new version is not older and that it skips no minor version. It then downloads the release on every node and saves an etcd snapshot on the first server, in `/var/lib/rancher/rke2/server/db/snapshots`.

The servers go first, one at a time, then the agents. Each node is cordoned, gets the new release, restarts RKE2 and is uncordoned. The next node starts only once this one is `Ready` on the new version and, on a server, once its own API server and etcd answer. Nodes are not drained, so running pods stay where they are. RKE2 also updates the components it packages, Cilium and CoreDNS among them, and those pods do restart.

The upgrade stops at the first node that fails and leaves the rest on the old version. Fix that node and run `make upgrade` again: nodes already on the new version are skipped.

`make deploy` refuses to run while any node has a different version installed than the one the repository pins.
