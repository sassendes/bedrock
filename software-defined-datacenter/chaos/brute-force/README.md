# brute-force

A random monster. It wrecks the nodes at random and never undoes anything. Written in Rust with the network weapons in eBPF written in C and baked into the same binary. It runs as a privileged DaemonSet in staging only.

Each wave rolls how many stomps to throw and forks one child per stomp and runs them all at once. Most waves are small and some are huge and a rare one has no limit. About a minute passes between waves so the workload runs on the damage.

It has 35 weapons. Breaking files is rolled the most: file and rename and swap and attributes and signal. Then the kernel and the network: mount and sysctl and cgroup and kernelfaults and net and modules and linkdown and mtu and routes and dns. Then the odd ones: clock and ptrace and priority and oomscore and device and inodes and rlimit and conntrack and cpuoffline and self. Load is rare: cpu and memory and io and swapoff and pids and fds and ports and space. Reboot and sysrq are the rarest. The weights live in src/weights.rs. The file weapons only touch /var and /opt and /run and the rke2 config.

Every stomp is aimed first and logged and only then struck in its own child process. The log is one line of keys and values per event on stdout. A run can be replayed with --seed. The same seed rolls the same dice but weapons aim at what is on the node at that moment.

Tests run at three levels. cargo test checks the aim on fake nodes and the strikes on temp files. The root job in CI runs real stomps on a throwaway runner. The vm job crashes and reboots a throwaway VM.

The bootstrap deploys it on every node when chaos_enabled is true. Its manifests are in software-defined-datacenter/declarations/chaos/brute-force. The image is built when a brute-force/v tag is pushed and the tag must match VERSION in the Makefile.

The full docs are at https://bedrockctl.com/docs/concepts/brute-force/
