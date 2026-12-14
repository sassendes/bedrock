pub const WEIGHTS: &[(&str, u32)] = &[
    ("file", 20),
    ("rename", 20),
    ("swap", 20),
    ("attributes", 20),
    ("signal", 20),
    ("mount", 14),
    ("sysctl", 14),
    ("cgroup", 14),
    ("kernelfaults", 14),
    ("net", 14),
    ("modules", 14),
    ("linkdown", 14),
    ("mtu", 14),
    ("routes", 14),
    ("dns", 14),
    ("clock", 10),
    ("ptrace", 10),
    ("priority", 10),
    ("oomscore", 10),
    ("device", 10),
    ("inodes", 10),
    ("rlimit", 10),
    ("conntrack", 10),
    ("cpuoffline", 10),
    ("self", 10),
    ("cpu", 2),
    ("memory", 2),
    ("io", 2),
    ("swapoff", 2),
    ("pids", 2),
    ("fds", 2),
    ("ports", 2),
    ("space", 2),
    ("reboot", 1),
    ("sysrq", 1),
];

pub fn of(name: &str) -> u32 {
    WEIGHTS
        .iter()
        .find(|(weapon, _)| *weapon == name)
        .map_or(0, |(_, weight)| *weight)
}
