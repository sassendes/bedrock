# software-defined-datacenter

The datacenter bedrock deploys. Network, compute, storage, databases, secrets, policy, observability and failover all run as software on the nodes you bring. One bootstrap builds all of it from three machines up.

| Part | What it holds |
|---|---|
| [`lifecycle/`](lifecycle/) | The Ansible playbooks that stand the datacenter up and keep it running. |
| [`declarations/`](declarations/) | Every Kubernetes manifest the bootstrap applies. |
| [`failover/`](failover/) | The Go controller that moves the primary database inside a site. |
| [`edge/`](edge/) | The way in and out of the datacenter. |
| [`dr/`](dr/) | The sites that take over when this one is gone. |

## Deploy

```bash
cp lifecycle/kubernetes/config/hosts.example.ini lifecycle/kubernetes/config/hosts.ini
ansible-playbook -i lifecycle/kubernetes/config/hosts.ini lifecycle/kubernetes/bootstrap/bedrock-bootstrap.yml
```

`make deploy` at the repository root runs the same playbook.

## Numbers

A whole PostgreSQL cluster was killed. cluster-2 took writes 57 seconds later with zero bytes lost.
