---
title: "brute-force"
weight: 9
description: "The chaos tool that breaks bedrock nodes at random to prove the platform survives what it claims to survive."
---

bedrock makes claims about failure. The [failure model](/docs/concepts/failure-model/) lists what a tenant survives. brute-force exists to test those claims the hard way. It runs on a node and breaks it at random and never undoes anything. The workload keeps running on top of the damage. If a claim is false then sooner or later brute-force finds the case that proves it.

It is dumb on purpose. It knows nothing about Kubernetes or PostgreSQL or bedrock. It has no idea which process matters and which one does not. It rolls dice and hits whatever the dice land on. So it also hits the cases nobody thought to test.

| | |
|---|---|
| Code | `software-defined-datacenter/chaos/brute-force/` |
| Language | Rust with the network and kernel programs in eBPF written in C and built into the same binary |
| Weapons | 35 |
| Output | One line of keys and values per event on stdout |

## Waves and stomps

brute-force works in waves. Each wave rolls a number of stomps and throws them all at once. A stomp is one act of damage: delete a file or kill a process or cut a network link.

The number of stomps per wave follows a heavy tail. Most waves throw one to five stomps. About one wave in 250 throws a hundred or more. There is no cap so a rare wave throws thousands.

Between waves brute-force waits between 45 and 105 seconds. That gap gives the workload time to run on the damage.

## Aim then log then strike

Every stomp goes through the same three steps.

1. **Aim.** brute-force rolls a weapon and the weapon picks its target on the live node. A weapon that finds nothing to hit is rerolled.
2. **Log.** The plan is written to stdout before anything happens. If the node dies from the stomp the log still says what was about to hit it.
3. **Strike.** brute-force forks a child process and the child carries out the plan. The parent goes straight on to the next stomp. So every stomp in a wave lands at the same time.

Some damage is permanent. A deleted file stays deleted until the node is rebuilt. Other damage is held by its child process: a frozen filesystem or a network partition or a CPU kept busy. Those last between 60 and 240 seconds and end when the child exits.

## The weapons

Each weapon has a weight. The weight decides how often it gets rolled compared to the others. The weights add up to 358.

### Files and processes

Weight 20 each. About 28 percent of all stomps.

| Weapon | What it does |
|---|---|
| file | Deletes a file or empties it or cuts it short or flips random bytes in it or appends garbage |
| rename | Renames a file or folder so whatever expects it at its old path fails |
| swap | Swaps two files with each other in one atomic step |
| attributes | Changes a file's mode or owner or makes it immutable |
| signal | Sends a random signal to a random process: SIGKILL or SIGSTOP or SIGSEGV and others |

The file weapons only touch `/var` and `/opt` and `/run` and the RKE2 config file. They never write through a symbolic link. That keeps them inside those folders.

### Kernel and network

Weight 14 each. About 39 percent of all stomps.

| Weapon | What it does |
|---|---|
| mount | Unmounts a filesystem or makes it read only or hides a folder under an empty one |
| sysctl | Rewrites a kernel setting under `/proc/sys` with a twisted value |
| cgroup | Squeezes a container group: less memory or less CPU or fewer processes or frozen solid |
| kernelfaults | Makes kernel functions fail on purpose through eBPF or the kernel's fault injection knobs |
| net | Drops or corrupts or duplicates or delays packets on an interface or partitions the node from one neighbor |
| modules | Unloads a kernel module |
| linkdown | Takes a network interface down |
| mtu | Changes an interface's MTU |
| routes | Deletes a route or forgets a neighbor |
| dns | Points the node at a bad resolver or adds a false entry to `/etc/hosts` |

The net weapon runs as an eBPF program on the interface. On kernels with TCX it runs ahead of Cilium and hands on every packet it leaves alone. So Cilium keeps working on the traffic that brute-force does not touch. When a stomp is aimed at a neighbor it runs on the interface that neighbor is reached through, so the packets it drops or delays are the ones that carry that neighbor's traffic.

### Odd ones

Weight 10 each. About 28 percent of all stomps.

| Weapon | What it does |
|---|---|
| clock | Moves the system clock by seconds or minutes or hours or days or years |
| ptrace | Attaches to a process and freezes it |
| priority | Starves a CPU with a realtime spinner or boosts a process or changes its nice value |
| oomscore | Changes how likely the kernel is to pick a process when memory runs out |
| device | Freezes a filesystem or detunes a disk's queue |
| inodes | Creates up to two million empty files to eat a filesystem's inodes |
| rlimit | Shrinks a process's limits on open files or processes or memory |
| conntrack | Shrinks the connection tracking table or floods it |
| cpuoffline | Takes a CPU offline |
| self | Kills brute-force or aborts it or launches a fork bomb |

The self weapon is the only one that can hurt brute-force. No other weapon ever targets brute-force or a process it forked. The cgroup weapon skips brute-force's own group and every group above it, so it can never throttle or freeze brute-force itself. The pids weapon and the fork bomb put their children in a cgroup beside the pod, so the pod's process cap never stops brute-force forking the next stomp.

### Load

Weight 2 each. About 4 percent of all stomps.

| Weapon | What it does |
|---|---|
| cpu | Burns CPU cores |
| memory | Takes memory and touches every page |
| io | Writes to disk as fast as it can |
| swapoff | Turns swap off |
| pids | Forks up to the kernel's process limit |
| fds | Opens files up to the kernel's file limit |
| ports | Holds ephemeral ports or narrows their range |
| space | Fills 80 to 100 percent of a filesystem's free space |

### Reboot

Weight 1 each. Fewer than 1 percent of all stomps.

| Weapon | What it does |
|---|---|
| reboot | Reboots the node or powers it off or halts it |
| sysrq | Sends a magic SysRq key: sync or remount read only or kill everything or crash the kernel and more |

## The log

brute-force writes one line per event. Each line is a list of `key=value` pairs. Values with spaces are quoted.

```
event=start seed=9f3c...e1 pid=4242 node=node-1
event=wave wave=1 stomps=2
seq=1 event=aim wave=1 weapon=signal syscall=kill pid=1873 process=containerd signal=SIGSTOP
seq=2 event=aim wave=1 weapon=file path=/var/lib/rancher/rke2/server/db/etcd/member/wal/0.wal syscall=unlink
seq=1 event=hit detail="sent SIGSTOP to 1873"
seq=2 event=hit detail="deleted /var/lib/rancher/rke2/server/db/etcd/member/wal/0.wal"
```

| Event | Means |
|---|---|
| start | brute-force started. The line carries the seed and its own pid and the node name |
| wave | A new wave began with this many stomps |
| aim | A stomp was planned. The fields say what it is about to do |
| hit | The stomp landed. `detail` says what happened |
| fail | The stomp did not land. `error` says why |
| miss | No weapon found anything to hit |

`seq` ties an `aim` line to its `hit` or `fail` line. Children finish in any order so their lines can come out of order too.

## Replaying a run

Every random choice comes from one seed. The seed is printed on the start line. Running brute-force again with `--seed` and that seed rolls the same dice in the same order. Weapons aim at what is really on the node at that moment. So the targets match only while the node looks the same at every aim. A stomp that is still landing can change what the next one sees.

| Flag | Does |
|---|---|
| `--seed HEX` | Uses this seed instead of a fresh one from the kernel |
| `--waves N` | Stops after N waves |
| `--stomps N` | Throws exactly N stomps per wave |
| `--only WEAPON` | Uses only this weapon |
| `--gap LOW HIGH` | Waits between LOW and HIGH seconds between waves |
| `--root PATH` | Treats PATH as the node's root folder |
| `--stay` | Stays in its own namespaces instead of joining the host's |

## Running it

brute-force only runs on a staging cluster. The bootstrap deploys it when `chaos_enabled` is true and the default is false. It runs as a privileged DaemonSet in the `chaos` namespace with one copy on every node including the control plane. It shares the host's process list and network and talks to nobody over the network. Its lines go to stdout like any other pod's log.

## How brute-force itself is tested

A tool that breaks things needs to be right about what it breaks. A wrong weight or a weapon that misses quietly would make a broken platform look healthy. brute-force is tested at three levels.

| Level | Where | Checks |
|---|---|---|
| Unit and aim | `cargo test` on any machine | The dice and the log format and that every weapon aims inside its limits on fake nodes |
| Root | A throwaway CI runner with root | Real stomps on real files and processes and network links and real eBPF programs |
| VM | A throwaway virtual machine in CI | The weapons that crash or reboot the machine |
