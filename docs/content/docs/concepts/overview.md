---
aliases: ["/concepts/overview/"]
title: "What bedrock is"
linkTitle: "What bedrock is"
weight: 1
description: "The problem bedrock solves, who it is for and what it does."
---

bedrock is a production-grade Kubernetes cluster engine for your own metal: your racks, a colocation space or rented servers. It turns a set of machines into a complete Kubernetes cluster, called a **tenant**, already hardened, monitored and backed up.

## The problem

Running Kubernetes in production means picking a network layer, storage, databases, secrets, observability and failover, then wiring them together and locking every one of them down. Most teams get there through months of glue, and the result is a set of choices nobody has tested as a whole.

When many workloads share one cluster and are separated only by namespaces, the separation is a set of rules inside one system. A mistake in those rules, a noisy neighbour or a compromised control plane reaches everything at once.

## The approach

bedrock gives every tenant its own cluster on dedicated nodes. Nothing is shared between tenants: not the nodes, not the storage, not the databases, not the monitoring stack. One tenant's failure or breach stays inside that tenant.

Inside each cluster, bedrock installs the same tested stack:

| Need | What bedrock uses |
|---|---|
| Kubernetes | RKE2 with the CIS hardening profile |
| Networking and network policy | Cilium, with WireGuard between nodes |
| Admission control | Kyverno, Pod Security Admission and a native ValidatingAdmissionPolicy |
| Block storage | Longhorn |
| Object storage (S3) | Garage |
| PostgreSQL | CloudNativePG, a primary cluster and replica clusters per tenant |
| Metrics, logs, traces, dashboards | Prometheus, Loki, Tempo, Alloy, Grafana |
| Runtime threat detection | Falco |
| Event buses, when a tenant needs them | NATS, Valkey, Kafka |

The operator chooses **what** a tenant needs, such as which event buses it runs. bedrock decides **how** each part is built. Fewer free choices means fewer combinations to test, so every tenant runs a configuration that has been tested as a whole.

## Who it is for

bedrock is written for the people who operate it: the engineers who run the platform. The developers who use a tenant see a normal Kubernetes cluster and deploy their applications into their own namespaces. They do not need to know how the cluster underneath is wired.

## Scope

These docs describe the **tenant layer**: the cluster each tenant receives. It deploys from empty machines with one command and passes the CIS Kubernetes benchmark.
