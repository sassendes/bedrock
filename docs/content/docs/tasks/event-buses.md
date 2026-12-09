---
aliases: ["/tasks/event-buses/"]
title: "Turn on an event bus"
weight: 3
description: "Deploy NATS, Valkey or Kafka on a tenant that needs one."
---

The three event buses are off by default, because most tenants do not need them and each one uses CPU, memory and a volume per pod. Their namespaces and network policies are always present, so turning one on needs no policy change.

| Bus | Variable | Use it for |
|---|---|---|
| NATS JetStream | `nats_enabled` | Durable, replayable streams between services. The first choice when a bus is needed. |
| Valkey with Sentinel | `valkey_enabled` | Sessions, rate limits and caches |
| Kafka (Strimzi) | `kafka_enabled` | Data pipelines, change data capture and long-term event retention |

Valkey refuses writes while none of its replicas is in sync with the primary (`min-replicas-to-write 1`, `min-replicas-max-lag 10`). A master cut off from its replicas therefore cannot accept writes that a Sentinel failover would later throw away. The cost is that Valkey stops taking writes if both replicas are down.

Applications connect to `valkey.valkey.svc:6379`, a pair of HAProxy pods that send every connection to the current primary. HAProxy checks each Valkey pod every second and only the one that answers `role:master` gets traffic. After a Sentinel failover it moves to the new primary within about two seconds and closes the connections to the old one, so clients reconnect. Applications never talk to Sentinel and need no Sentinel support in their client.

Valkey has no `default` user. Each login has its own user and password:

| User | Used by | Allowed |
|---|---|---|
| `app` | Applications | Strings, hashes, lists, sets, sorted sets, bitmaps, HyperLogLog, geo, transactions, connection commands and the key basics (`DEL`, `UNLINK`, `EXISTS`, `EXPIRE`, `TTL`, `PERSIST`, `TYPE`, `RENAME`, `SCAN`). No blocking commands, scripting, pub/sub, streams, `KEYS`, `MONITOR` or anything that wipes, saves, reconfigures or shuts Valkey down |
| `replica` | Valkey replicas syncing from the primary | `PSYNC`, `REPLCONF`, `PING` |
| `sentinel` | Sentinel, the health checks, HAProxy's check and `cli.sh` | What Sentinel needs to watch and fail over |

## Turn one on

Run the bootstrap with the variable set to `true`. For NATS:

```sh
ansible-playbook -i software-defined-datacenter/declarations/lifecycle/config/hosts.ini software-defined-datacenter/declarations/lifecycle/bootstrap/bedrock-bootstrap.yml -e nats_enabled=true
```

Several at once:

```sh
ansible-playbook -i software-defined-datacenter/declarations/lifecycle/config/hosts.ini software-defined-datacenter/declarations/lifecycle/bootstrap/bedrock-bootstrap.yml \
  -e nats_enabled=true -e valkey_enabled=true
```

The bootstrap leaves everything that is already installed as it is and waits for every pod of the bus to be ready.

{{< note "warning" >}}
The bootstrap refuses to run once a failover has happened, because it would turn the new primary back into a replica. After a failover, turn NATS or Valkey on by applying its manifest directly, since its OpenBao role, its password and its network policy are already in place:

```sh
kubectl apply -f software-defined-datacenter/declarations/event-buses/nats.yaml
kubectl apply -f software-defined-datacenter/declarations/event-buses/valkey.yaml
```

Kafka also needs the Strimzi operator, which the bootstrap downloads, checks and patches first. Follow the Strimzi and Kafka tasks in `software-defined-datacenter/declarations/lifecycle/bootstrap/bedrock-bootstrap.yml` by hand.
{{< /note >}}

## Check it

```sh
kubectl -n nats get pods
```

One pod per node, all `Running`. For Valkey use the `valkey` namespace and for Kafka the `kafka` namespace.

## Let an application use it

No bedrock component talks to the buses, so their network policies only admit traffic from their own namespace. When an application needs a bus, add an ingress rule to the bus's policy in `software-defined-datacenter/declarations/netpols/event-buses.yaml` that names the application's pods (for Valkey the `valkey-proxy` policy, on port 6379), and an egress rule in the application's own policy that names the bus. Both sides have to allow the flow.

The bootstrap makes the NATS and Valkey passwords once and stores them in OpenBao. The pods read them as files through the Secrets Store CSI driver. An application logs in to Valkey as `app` with the password at `apps/valkey/auth`, and reads the NATS `app` user's password at `apps/nats/app`, through an OpenBao role of its own. Kafka's users are made by Strimzi.

## Make it permanent

The `-e` flag applies to one run. To keep a bus on for every future deploy, set its variable to `true` in the `vars` block of the second play in `software-defined-datacenter/declarations/lifecycle/bootstrap/bedrock-bootstrap.yml`.
