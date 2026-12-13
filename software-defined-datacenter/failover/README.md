# failover

The Go controller that moves the primary database. Its manifests live in [`../declarations/failover/`](../declarations/failover/).

| Controller | Scope | State |
|---|---|---|
| [failover-basic](failover-basic/) | Inside one site. A dead primary cluster is fenced and cluster-2 is promoted. | Built, model checked with TLA+ and tested live. 57 seconds and 0 bytes lost. Image `ghcr.io/sassendes/bedrock-failover`. |

## Test

```bash
cd failover-basic && make vet test
```

## Release

Set `VERSION` in the controller's Makefile and push a tag named after it, such as `failover-basic/v0.7`. CI builds and pushes the image. Then pin its digest in the manifests.
