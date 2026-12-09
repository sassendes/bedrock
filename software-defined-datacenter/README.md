# software-defined-datacenter

The datacenter bedrock deploys. Network, compute, storage, databases, secrets, policy, observability and failover all run as software on the nodes you bring. One bootstrap builds all of it from three machines up.

| Part | What it holds |
|---|---|
| [`declarations/`](declarations/) | Everything the bootstrap applies. The Ansible playbooks and every Kubernetes manifest. |
| [`failover/`](failover/) | The Go controllers that move the primary database. failover-basic inside a site and failover-advanced between sites. |
| [`edge/`](edge/) | The way in and out of the datacenter. |
| [`dr/`](dr/) | The sites that take over when this one is gone. |

## Deploy

```bash
cp declarations/lifecycle/config/hosts.example.ini declarations/lifecycle/config/hosts.ini
ansible-playbook -i declarations/lifecycle/config/hosts.ini declarations/lifecycle/bootstrap/bedrock-bootstrap.yml
```

`make deploy` at the repository root runs the same playbook.

## Numbers

A whole PostgreSQL cluster was killed. cluster-2 took writes 57 seconds later with zero bytes lost.
