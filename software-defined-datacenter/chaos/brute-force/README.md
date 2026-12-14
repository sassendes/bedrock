# brute-force

A random monster. It wrecks the nodes at random and never undoes anything. Written in Rust with the network weapons in eBPF written in C and baked into the same binary. It runs as a privileged DaemonSet in staging only.

Each wave rolls how many stomps to throw and forks one child per stomp and runs them all at once. Most waves are small and some are huge and a rare one has no limit. About a minute passes between waves so the workload runs on the damage.

The weapons are signal and file and space and memory and cpu and clock and device and self and net. The root weapons are sysctl and cgroup and mount and ptrace and swap and rlimit. The file weapons only touch the folders that matter to bedrock.

Not started yet.
