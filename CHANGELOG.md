# Changelog

Every component is released on its own tag. The newest release is at the top of each section.

## Repository

### Unreleased

- Everything bedrock deploys moved into `software-defined-datacenter/`. `tenant-workload/` became `software-defined-datacenter/declarations/` and the failover controllers moved to `software-defined-datacenter/failover/`.
- The beatstore manifests and its network policy were removed. Its Go code stays in `failover-advanced/beatstore`.
- `go.work` ties the Go modules together.

## failover-basic

Image `ghcr.io/sassendes/bedrock-failover`. Tags `failover-basic/v*`.

### 0.7 (2026-12-08)

- The decider holds the fence on an up the verifier has not judged yet. A primary that comes back in the round after the approval is no longer fenced over its own proof.
- The decider waits until the round after the approval is published.
- `postgres-rw` is back as an ExternalName in the `database` namespace and the decider flips it.

### 0.6 (2026-12-04)

- The fenced primary is labelled `fenced` in the same write as the fence.

### 0.5 (2026-12-04)

- Every certificate comes from OpenBao's PKI through the Secrets Store CSI driver.
- The flip skips a flip namespace that does not exist.
- Live run: 57 seconds RTO and 0 bytes RPO.

### 0.4 (2026-11-30)

- First image released from a tag.

## beatstore

Image `ghcr.io/sassendes/bedrock-beatstore`. Tags `beatstore/v*`.

### 1.1 (2026-12-01)

- A `/healthz` endpoint for the Kubernetes probes.

### 1.0 (2026-11-30)

- First release. Signed beats over mTLS on two ports with one CA each.
