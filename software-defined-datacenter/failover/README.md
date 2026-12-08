# failover

The Go controllers that move the primary database. Their manifests live in [`../declarations/failover/`](../declarations/failover/).

| Controller | Scope | State |
|---|---|---|
| [failover-basic](failover-basic/) | Inside one site. A dead primary cluster is fenced and cluster-2 is promoted. | Built, model checked with TLA+ and tested live. 57 seconds and 0 bytes lost. Image `ghcr.io/sassendes/bedrock-failover`. |
| [failover-advanced](failover-advanced/) | Between sites. A DR site is promoted when this one is lost. | The beatstore is built and released as `ghcr.io/sassendes/bedrock-beatstore`. The first TLA+ models exist. |

## Test

```bash
cd failover-basic && make vet test
cd failover-advanced/beatstore && make vet test
```

## Release

Set `VERSION` in the controller's Makefile and push a tag named after it, such as `failover-basic/v0.7` or `beatstore/v1.1`. CI builds and pushes the image. Then pin its digest in the manifests.
