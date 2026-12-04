---
aliases: ["/tasks/rotate-openbao-cert/", "/tasks/rotate-exchange-cert/", "/docs/tasks/rotate-exchange-cert/"]
title: "Rotate OpenBao's certificate"
weight: 14
description: "Give OpenBao a new listener certificate from its own PKI without taking it down."
---

OpenBao serves its API over TLS on port 8200 with a certificate from its own `pki_openbao` intermediate. Every client trusts that intermediate only: the CSI provider through the `openbao-ca` ConfigMap in `secrets-store`, and OpenBao's own raft peers through `openbao-tls`.

The bootstrap checks it on every run and issues a new one when less than 30 days are left. To rotate it now:

```sh
make rotate-openbao-cert
```

| Step | What it does |
|---|---|
| 1 | Issues a new certificate from `pki_openbao/issue/openbao` for the service, the three pod names and localhost |
| 2 | Writes it into `openbao-tls` and `openbao-ca` with both the old and the new CA, so clients trust either during the switch |
| 3 | Waits until every pod sees the new file, then sends it `SIGHUP`. OpenBao reloads its listener certificate without a restart or a seal |
| 4 | Checks that every pod serves a certificate the intermediate vouches for |
| 5 | Drops the old CA from both, then restarts the OpenBao CSI provider so it reads the new CA |

OpenBao never restarts, so it never needs unsealing. The CSI provider restart is a DaemonSet rolling one node at a time. Pods already running keep their mounted secrets.

## The other certificates

Nothing else needs a rotation by hand. The observers' exchange certificate lives 72 hours and the CSI driver renews it, and the observer reloads it from disk. The database clusters' certificates are reissued by the CSI driver and CloudNativePG reloads them through the `cnpg.io/reload` label.

## Check it

```sh
kubectl -n openbao exec openbao-0 -c openbao -- sh -c 'cat /openbao/tls/tls.crt' | openssl x509 -noout -issuer -enddate
```

The issuer is `bedrock openbao ca` and the end date is in the future. In Grafana, `bedrock_observer_exchange_cert_expiry_timestamp_seconds` shows the exchange certificate on every observer.
