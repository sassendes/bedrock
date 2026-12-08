# Contributing

## Layout

Everything bedrock deploys lives in `software-defined-datacenter/`. Kubernetes manifests and Ansible go in `declarations/`. Go code goes in its own module under `failover/` with its own `go.mod`. `go.work` at the root ties the modules together for local work.

## Rules

- YAML carries no comments. Explanations go in the docs.
- Go carries only a few comments where the code cannot say it.
- Every image is pinned by digest. Admission refuses anything else.
- A network policy is opened on both sides of a flow or not at all.
- Docs describe what is built and nothing else.

## Checks

```bash
make check
cd software-defined-datacenter/failover/failover-basic && make vet test
cd software-defined-datacenter/failover/failover-advanced/beatstore && make vet test
```

## Releases

Set `VERSION` in the component's Makefile and tag `<component>/v<VERSION>`. CI builds the image. Pin the new digest in the manifests and add the release to `CHANGELOG.md`.

## Commits

One change per commit. Plain sentences in the message.
