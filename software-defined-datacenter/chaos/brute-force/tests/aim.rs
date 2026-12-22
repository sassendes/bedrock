mod common;

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use brute_force::pick::{self, Want};
use brute_force::weapons::net::{Mode, NetPlan};
use brute_force::weapons::{self, sysctl};
use common::{Scratch, dice};

fn fake_node() -> Scratch {
    let s = Scratch::new("node");
    s.file(
        "var/lib/rancher/rke2/server/db/etcd/member/wal/0.wal",
        "wal",
    );
    s.file(
        "var/lib/rancher/rke2/agent/etc/containerd/config.toml",
        "toml",
    );
    s.file("var/log/syslog", "log");
    s.file("opt/cni/bin/bridge", "bin");
    s.file("run/containerd/containerd.sock", "");
    s.file("etc/rancher/rke2/config.yaml", "token: x");
    s.file("home/user/secret", "never");
    s.file("boot/vmlinuz", "never");
    s.file("etc/passwd", "never");
    s.file("etc/hosts", "127.0.0.1 localhost\n");
    s.file("etc/resolv.conf", "nameserver 1.1.1.1\n");
    s.file("proc/1/stat", "1 (systemd) S 0 1 1 0 -1 4194560 0 0");
    s.file("proc/2/stat", "2 (kthreadd) S 0 0 0 0 -1 2129984 0 0");
    s.file("proc/40/stat", "40 (kworker/0:1) I 2 0 0 0 -1 69238880 0 0");
    s.file("proc/42/stat", "42 (containerd) S 1 42 42 0 -1 4194560 0 0");
    s.file("proc/42/comm", "containerd\n");
    s.file(
        "proc/77/stat",
        "77 (we ird) name) S 1 77 77 0 -1 4194304 0 0",
    );
    s.file("proc/77/comm", "we ird) name\n");
    s.file("proc/1/mountinfo", "22 1 0:21 / / rw - ext4 /dev/sda1 rw\n30 22 0:30 / /var/lib/kubelet/pods/a\\040b rw - tmpfs tmpfs rw\n31 22 0:31 / /run rw - tmpfs tmpfs rw\n");
    s.file("proc/net/arp", "IP address       HW type     Flags       HW address            Mask     Device\n10.10.0.7        0x1         0x2         aa:bb:cc:dd:ee:ff     *        eth0\n");
    s.file("proc/net/route", "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\neth0\t00000000\t01000A0A\t0003\t0\t0\t100\t00000000\t0\t0\t0\neth0\t00000A0A\t00000000\t0001\t0\t0\t100\t00F0FFFF\t0\t0\t0\n");
    s.file(
        "proc/modules",
        "wireguard 118784 0 - Live 0x0\noverlay 212992 3 - Live 0x0\n",
    );
    s.file(
        "proc/swaps",
        "Filename\tType\tSize\tUsed\tPriority\n/swap.img file 1000 0 -2\n",
    );
    s.file("proc/meminfo", "MemTotal:        2048000 kB\n");
    s.file("proc/sys/kernel/pid_max", "4194304\n");
    s.file("proc/sys/kernel/hostname", "node-1\n");
    s.file("proc/sys/vm/swappiness", "60\n");
    s.file("proc/sys/fs/file-max", "1000000\n");
    s.file("proc/sys/net/ipv4/ip_local_port_range", "32768\t60999\n");
    s.file("proc/sys/net/netfilter/nf_conntrack_max", "262144\n");
    let readonly = s.file("proc/sys/kernel/osrelease", "6.8.0\n");
    fs::set_permissions(readonly, fs::Permissions::from_mode(0o444)).unwrap();
    s.file("sys/class/net/eth0/ifindex", "2\n");
    s.file("sys/class/net/eth0/mtu", "1500\n");
    s.file("sys/class/net/lo/ifindex", "1\n");
    s.file("sys/class/net/lo/mtu", "65536\n");
    s.file("sys/block/sda/queue/nr_requests", "256\n");
    s.file("sys/block/ram0/queue/nr_requests", "256\n");
    s.file("sys/devices/system/cpu/cpu1/online", "1\n");
    s.file("sys/devices/system/cpu/cpu2/online", "1\n");
    s.folder("sys/devices/system/cpu/cpu0");
    s.file("sys/fs/cgroup/kubepods.slice/pod1/memory.max", "max\n");
    s.file(
        "sys/fs/cgroup/kubepods.slice/pod1/memory.current",
        "104857600\n",
    );
    s.file("sys/fs/cgroup/kubepods.slice/pod1/cpu.max", "max 100000\n");
    s.file("sys/fs/cgroup/kubepods.slice/pod1/pids.max", "max\n");
    s.file("sys/fs/cgroup/kubepods.slice/pod1/cgroup.freeze", "0\n");
    s.file(
        "sys/kernel/debug/error_injection/list",
        "should_failslab\tERRNO\nopen_ctree\tERRNO\nshould_fail_bio\tTRUE\n",
    );
    s.folder("sys/kernel/debug/failslab");
    s
}

#[test]
fn pids_skip_pid_1_and_kernel_threads_and_read_odd_names() {
    let s = fake_node();
    let host = s.host();
    assert_eq!(pick::pids(&host), vec![42, 77]);
    assert_eq!(pick::process_name(&host, 77), "we ird) name");
}

#[test]
fn real_pids_never_include_pid_1_or_kernel_threads() {
    let host = brute_force::host::Host::node();
    let pids = pick::pids(&host);
    assert!(!pids.contains(&1));
    assert!(!pids.contains(&2));
    assert!(!pids.contains(&std::process::id()));
}

#[test]
fn pids_skip_brute_force_and_everything_it_forked() {
    let s = fake_node();
    s.file(
        "proc/90/stat",
        "90 (brute-force) S 42 90 90 0 -1 4194560 0 0",
    );
    s.file(
        "proc/91/stat",
        "91 (brute-force) S 90 90 90 0 -1 4194560 0 0",
    );
    let mut host = s.host();
    host.own_pid = 42;
    assert_eq!(pick::pids(&host), vec![77]);
    host.own_pid = 90;
    assert_eq!(pick::pids(&host), vec![42, 77]);
}

#[test]
fn the_link_type_decides_the_header() {
    let s = fake_node();
    s.file("sys/class/net/eth0/type", "1\n");
    s.file("sys/class/net/lo/type", "772\n");
    s.file("sys/class/net/cilium_wg0/type", "65534\n");
    let host = s.host();
    assert_eq!(pick::link_header(&host, "eth0"), 14);
    assert_eq!(pick::link_header(&host, "lo"), 14);
    assert_eq!(pick::link_header(&host, "cilium_wg0"), 0);
    assert_eq!(pick::link_header(&host, "gone0"), 14);
}

#[test]
fn net_never_duplicates_or_delays_on_ingress_and_tells_the_program_its_side() {
    let s = fake_node();
    let host = s.host();
    let net = weapons::named("net").unwrap();
    let mut d = dice();
    let mut ingress = 0;
    for _ in 0..500 {
        let plan = net.aim(&mut d, &host).unwrap();
        let fields = plan.fields();
        let field = |key: &str| {
            fields
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        if field("direction") == "ingress" {
            ingress += 1;
            assert!(
                !["duplicate", "delay"].contains(&field("mode").as_str()),
                "{fields:?}"
            );
        }
    }
    assert!(ingress > 100);
    let plan = NetPlan {
        interface: String::from("eth0"),
        index: 2,
        header: 14,
        egress: false,
        mode: Mode::Partition,
        percent: 100,
        target: Some("10.10.0.7".parse().unwrap()),
        delay_ms: 0,
        offset: 0,
        seconds: 1,
    };
    let config = plan.config();
    assert_eq!(config.ingress, 1);
    assert_eq!(config.header, 14);
    assert_eq!(config.target.to_ne_bytes(), [10, 10, 0, 7]);
}

#[test]
fn attributes_on_a_link_only_change_its_owner() {
    let s = Scratch::new("attr-links");
    let outside = s.file("etc/kept", "x");
    s.folder("var");
    symlink(&outside, s.path.join("var/link")).unwrap();
    let host = s.host();
    let attributes = weapons::named("attributes").unwrap();
    let mut d = dice();
    for _ in 0..300 {
        let plan = attributes.aim(&mut d, &host).unwrap();
        let fields = plan.fields();
        assert!(
            fields.contains(&("syscall", String::from("lchown"))),
            "{fields:?}"
        );
    }
}

#[test]
fn targets_stay_inside_the_allowlist() {
    let s = fake_node();
    let host = s.host();
    let mut d = dice();
    let mut seen = HashSet::new();
    for _ in 0..3000 {
        for want in [Want::File, Want::Folder, Want::Any] {
            let Some(found) = pick::target(&mut d, &host, want) else {
                continue;
            };
            let relative = found.strip_prefix(&s.path).unwrap().to_path_buf();
            let first = relative
                .components()
                .next()
                .unwrap()
                .as_os_str()
                .to_str()
                .unwrap()
                .to_string();
            assert!(
                ["var", "opt", "run"].contains(&first.as_str())
                    || relative.to_str() == Some("etc/rancher/rke2/config.yaml"),
                "{relative:?} is outside the allowlist"
            );
            if want == Want::File {
                assert!(!found.is_dir(), "{found:?} is a folder");
            }
            if want == Want::Folder {
                assert!(found.is_dir(), "{found:?} is not a folder");
            }
            seen.insert(relative);
        }
    }
    assert!(seen.len() > 8, "the walk only ever found {seen:?}");
}

#[test]
fn the_walk_never_follows_a_symlink_out() {
    let s = Scratch::new("links");
    s.file("var/a/file", "x");
    symlink("/", s.path.join("var/a/escape")).unwrap();
    symlink("/etc", s.path.join("var/escape2")).unwrap();
    let host = s.host();
    let mut d = dice();
    for _ in 0..2000 {
        if let Some(found) = pick::target(&mut d, &host, Want::Any) {
            assert!(found.starts_with(&s.path), "{found:?} escaped");
            let inside = found.strip_prefix(&s.path).unwrap();
            let inside = inside.to_str().unwrap();
            assert!(
                !inside.starts_with("var/a/escape/"),
                "{found:?} went through a link"
            );
            assert!(
                !inside.starts_with("var/escape2/"),
                "{found:?} went through a link"
            );
        }
    }
}

#[test]
fn kernel_lists_are_read_right() {
    let s = fake_node();
    let host = s.host();
    assert_eq!(
        pick::mount_points(&host),
        vec!["/var/lib/kubelet/pods/a b", "/run"]
    );
    assert_eq!(
        pick::neighbors(&host),
        vec![("10.10.0.7".parse().unwrap(), String::from("eth0"))]
    );
    let routes = pick::routes(&host);
    assert_eq!(routes.len(), 2);
    assert_eq!(routes[0].gateway.to_string(), "10.10.0.1");
    assert_eq!(routes[1].destination.to_string(), "10.10.0.0");
    assert_eq!(routes[1].mask.to_string(), "255.255.240.0");
    assert_eq!(pick::modules(&host), vec!["wireguard", "overlay"]);
    assert_eq!(pick::swaps(&host), vec!["/swap.img"]);
    let mut cpus = pick::hotplug_cpus(&host);
    cpus.sort_unstable();
    assert_eq!(cpus, vec![1, 2]);
    assert_eq!(pick::interfaces(&host), vec!["eth0", "lo"]);
    assert_eq!(pick::interface_index(&host, "eth0"), Some(2));
    assert_eq!(pick::block_devices(&host), vec!["sda"]);
}

#[test]
fn sysctl_only_picks_writable_keys_and_keeps_the_shape() {
    let s = fake_node();
    let host = s.host();
    let mut d = dice();
    for _ in 0..500 {
        if let Some(key) = pick::writable_files_under(&mut d, &host.proc_at("sys")) {
            assert!(!key.ends_with("osrelease"));
        }
    }
    for _ in 0..500 {
        let twisted = sysctl::twist(&mut d, "4096\t87380\t6291456").unwrap();
        assert_eq!(twisted.split('\t').count(), 3);
    }
    assert!(sysctl::twist(&mut d, "cubic").is_none());
}

#[test]
fn every_weapon_aims_on_a_fake_node_and_on_an_empty_one_without_panicking() {
    let s = fake_node();
    let empty = Scratch::new("empty");
    let mut d = dice();
    for weapon in weapons::ALL {
        let mut aimed = 0;
        for _ in 0..300 {
            if let Some(plan) = weapon.aim(&mut d, &s.host()) {
                aimed += 1;
                let fields = plan.fields();
                assert!(!fields.is_empty(), "{} gave no fields", weapon.name());
                let mut keys: Vec<&str> = fields.iter().map(|(k, _)| *k).collect();
                let total = keys.len();
                keys.sort_unstable();
                keys.dedup();
                assert_eq!(keys.len(), total, "{} repeats a field", weapon.name());
            }
            let _ = weapon.aim(&mut d, &empty.host());
        }
        if weapon.name() != "net" {
            assert!(
                aimed > 0,
                "{} never found a target on the fake node",
                weapon.name()
            );
        }
    }
}

#[test]
fn net_needs_a_neighbor_to_partition() {
    let s = fake_node();
    fs::write(
        s.path.join("proc/net/arp"),
        "IP address HW type Flags HW address Mask Device\n",
    )
    .unwrap();
    let mut d = dice();
    let net = weapons::named("net").unwrap();
    for _ in 0..300 {
        if let Some(plan) = net.aim(&mut d, &s.host()) {
            let fields = plan.fields();
            assert!(fields.iter().any(|(k, v)| *k == "target" && v == "any"));
            assert!(!fields.iter().any(|(k, v)| *k == "mode" && v == "partition"));
        }
    }
}

#[test]
fn a_targeted_net_stomp_hits_on_the_neighbors_own_interface() {
    let s = fake_node();
    s.file("sys/class/net/cilium0/ifindex", "9\n");
    let host = s.host();
    let net = weapons::named("net").unwrap();
    let mut d = dice();
    let mut targeted = 0;
    for _ in 0..1000 {
        let plan = net.aim(&mut d, &host).unwrap();
        let fields = plan.fields();
        let field = |key: &str| {
            fields
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        if field("target") != "any" {
            targeted += 1;
            assert_eq!(
                field("interface"),
                "eth0",
                "the only neighbor is on eth0: {fields:?}"
            );
        }
    }
    assert!(
        targeted > 100,
        "only {targeted} of 1000 stomps aimed at a neighbor"
    );
}

#[test]
fn cgroup_never_freezes_its_own_group_or_one_above_it() {
    let s = fake_node();
    s.file("proc/self/cgroup", "0::/kubepods.slice/pod1\n");
    for knob in [
        "memory.max",
        "memory.current",
        "cpu.max",
        "pids.max",
        "cgroup.freeze",
    ] {
        s.file(&format!("sys/fs/cgroup/kubepods.slice/pod2/{knob}"), "x\n");
    }
    let host = s.host();
    let cgroup = weapons::named("cgroup").unwrap();
    let mut d = dice();
    let mut other = 0;
    for _ in 0..1000 {
        let Some(plan) = cgroup.aim(&mut d, &host) else {
            continue;
        };
        let target = plan
            .fields()
            .iter()
            .find(|(k, _)| *k == "write")
            .map(|(_, v)| v.clone())
            .unwrap();
        assert!(
            !target.contains("kubepods.slice/pod1"),
            "aimed at its own group: {target}"
        );
        assert!(target.contains("pod2"), "{target}");
        other += 1;
    }
    assert!(other > 0, "never found a group it was allowed to hit");
}

#[test]
fn walk_for_a_folder_does_not_give_up_on_the_files_beside_it() {
    let s = Scratch::new("walk-folder");
    for i in 0..12 {
        s.file(&format!("var/f{i}"), "x");
    }
    s.folder("var/keep");
    let host = s.host();
    let mut d = dice();
    let mut found = 0;
    for _ in 0..300 {
        if let Some(path) = pick::walk(&mut d, &host.at("var"), Want::Folder) {
            assert!(path.is_dir(), "{path:?} is not a folder");
            found += 1;
        }
    }
    assert!(
        found > 250,
        "a folder was there every time, found only {found} of 300"
    );
}

#[test]
fn the_same_seed_aims_the_same_way() {
    let s = fake_node();
    let host = s.host();
    let hex = dice().hex();
    let mut first = brute_force::dice::Dice::from_hex(&hex).unwrap();
    let mut again = brute_force::dice::Dice::from_hex(&hex).unwrap();
    for weapon in weapons::ALL {
        if ["cpu", "priority"].contains(&weapon.name()) {
            continue;
        }
        let a = weapon.aim(&mut first, &host).map(|p| p.fields());
        let b = weapon.aim(&mut again, &host).map(|p| p.fields());
        assert_eq!(
            a,
            b,
            "{} aimed differently from the same seed",
            weapon.name()
        );
    }
}
