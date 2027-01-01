# backplane

The brain of bedrock. It lives in the infra cluster as a lean daemon that holds the whole platform in memory: machines, the edge, both clusters, data, network, releases and upgrades.

Small workers do the work with their own logic. The failover, the shipper, the node controller, the limits bumper and the upgrades are separate components. backplane sees what each of them cannot see alone.

- It holds the dependency graph: what starts first, what stops first and what depends on what.
- A worker announces what it is about to do. backplane can object, ask it to wait or command it.
- Silence means go. When backplane is down every worker keeps running on its own checks.
- The failover keeps its own vote and never waits for it.

Written in Go and served as an aggregated API with one UI. bedrockctl is its CLI.

Not started yet.
