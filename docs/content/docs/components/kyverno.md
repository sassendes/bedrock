---
aliases: ["/components/kyverno/"]
title: "Kyverno"
weight: 2
description: "The policy engine: image, tag and resource checks on pods."
---

Kyverno v1.19.1 is installed from the release's `install.yaml`, checked against its sha256 checksum. It is the first component after the namespaces, so every pod created later passes through it.

## What the bootstrap changes

| Change | Upstream default | Why |
|---|---|---|
| Admission controller replicas | 1 | 3, so losing a node never loses admission |
| Admission controller spread | none | Required anti-affinity, at most one replica per node |
| Admission controller priority | default | `system-cluster-critical`, so it is never evicted to make room |
| Background controller priority | default | `system-cluster-critical`, the same as admission |
| Disruption budget | none | `minAvailable: 2` in `software-defined-datacenter/declarations/kyverno/admission/admission-pdb.yaml` |

The bootstrap waits for the rollout to finish before it applies the policies.

## Scoped by namespace

Most policies name the namespaces they cover in `matchConstraints.namespaceSelector`, by name or by a label such as `bedrockctl.com/database: "true"`. Kyverno registers its webhook with that selector, so the API server never sends it a request for a namespace outside the list. `disallow-ephemeral-containers` and `restrict-priority-classes` cover every namespace. This is what lets a policy fail closed for monitoring without putting storage and databases behind Kyverno.

## Policies

| Policy | Purpose |
|---|---|
| `disallow-latest-tag` | Explicit tags, never `latest` |
| `require-resource-limits` | CPU and memory limits on every container |
| `harden-run-as-nonroot` | Fills in non-root and seccomp defaults |
| `registry-allowlist-strict`, `registry-allowlist-data` and `registry-allowlist-database` | Images only from allowed publishers |
| `disallow-ephemeral-containers` | No ephemeral container is ever added to a pod |
| `restrict-priority-classes` | Reserved priority classes only where allowed |

Where each one applies and how it fails are in the [policies reference]({{< relref "/docs/reference/policies" >}}).

Kyverno copies no certificates. Every database cluster gets its own server and replication certificates from OpenBao's PKI, see [CloudNativePG]({{< relref "cloudnativepg" >}}).

## Alerts

`KyvernoAdmissionDegraded` fires when fewer than a majority of admission replicas are ready and `KyvernoAdmissionDown` when none are. Both are critical, because the policies on `observability` and `node-agents` fail closed.
