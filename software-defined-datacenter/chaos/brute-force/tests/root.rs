mod common;

use std::fs;
use std::net::Ipv4Addr;
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aya::programs::links::LinkOrder;
use aya::programs::tc::{SchedClassifier, TcAttach, TcAttachType};
use aya::{Ebpf, include_bytes_aligned};
use brute_force::host::Host;
use brute_force::pick;
use brute_force::weapons::Stomp;
use brute_force::weapons::cgroup::CgroupPlan;
use brute_force::weapons::clock::ClockPlan;
use brute_force::weapons::cpuoffline::CpuOfflinePlan;
use brute_force::weapons::device::{DevicePlan, Hit};
use brute_force::weapons::kernelfaults::{Fault, KernelFaultsPlan};
use brute_force::weapons::linkdown::LinkDownPlan;
use brute_force::weapons::modules::ModulesPlan;
use brute_force::weapons::mtu::MtuPlan;
use brute_force::weapons::net::{self, Mode, NetPlan};
use brute_force::weapons::routes::{Cut, RoutesPlan};
use brute_force::weapons::swapoff::SwapOffPlan;
use brute_force::weapons::sysctl::SysctlPlan;
use common::{Scratch, read};

const PEER: Ipv4Addr = Ipv4Addr::new(10, 199, 0, 2);

fn enabled() -> bool {
    std::env::var_os("BRUTE_FORCE_ROOT_TESTS").is_some() && common::root()
}

fn sh(script: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(script)
        .status()
        .is_ok_and(|s| s.success())
}

fn pings() -> bool {
    sh("ping -c 1 -W 1 10.199.0.2 >/dev/null 2>&1")
}

struct Link(&'static str);

impl Link {
    fn up(name: &'static str) -> Self {
        let ns = format!("{name}ns");
        assert!(sh(&format!(
            "ip netns del {ns} 2>/dev/null; ip link del {name} 2>/dev/null; \
             ip netns add {ns} && ip link add {name} type veth peer name {name}p && \
             ip link set {name}p netns {ns} && ip addr add 10.199.0.1/30 dev {name} && ip link set {name} up && \
             ip netns exec {ns} ip addr add 10.199.0.2/30 dev {name}p && ip netns exec {ns} ip link set {name}p up && \
             ip netns exec {ns} ip link set lo up"
        )));
        Self(name)
    }

    fn index(&self) -> u32 {
        pick::interface_index(&Host::node(), self.0).unwrap()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        sh(&format!(
            "ip link del {0} 2>/dev/null; ip netns del {0}ns 2>/dev/null",
            self.0
        ));
    }
}

fn net(link: &Link, mode: Mode, target: Option<Ipv4Addr>, egress: bool, seconds: u64) -> NetPlan {
    NetPlan {
        interface: link.0.to_string(),
        index: link.index(),
        header: pick::link_header(&Host::node(), link.0),
        egress,
        mode,
        percent: 100,
        target,
        delay_ms: 0,
        offset: 0,
        seconds,
    }
}

#[test]
fn ebpf_drop_and_partition_cut_traffic_then_go_away() {
    if !enabled() {
        return;
    }
    let link = Link::up("bfnet0");
    assert!(pings());
    for (mode, target, egress) in [
        (Mode::Drop, None, true),
        (Mode::Partition, Some(PEER), true),
        (Mode::Partition, Some(PEER), false),
    ] {
        let plan = net(&link, mode, target, egress, 4);
        let striking = thread::spawn(move || plan.strike(&Host::node()));
        thread::sleep(Duration::from_millis(1500));
        let during = pings();
        striking.join().unwrap().unwrap();
        assert!(!during, "{mode:?} egress {egress} let a ping through");
        assert!(
            pings(),
            "{mode:?} egress {egress} stayed after the stomp ended"
        );
    }
}

fn tail(link: &Link, name: &str) -> Ebpf {
    let mut ebpf = Ebpf::load(include_bytes_aligned!(concat!(
        env!("OUT_DIR"),
        "/tail.bpf.o"
    )))
    .unwrap();
    let program: &mut SchedClassifier = ebpf.program_mut(name).unwrap().try_into().unwrap();
    program.load().unwrap();
    program
        .attach(
            link.index(),
            TcAttach::Tcx {
                attach_type: TcAttachType::Egress,
                order: LinkOrder::last(),
            },
        )
        .unwrap();
    ebpf
}

fn pings_during(plan: NetPlan) -> bool {
    let striking = thread::spawn(move || plan.strike(&Host::node()));
    thread::sleep(Duration::from_millis(1500));
    let during = pings();
    striking.join().unwrap().unwrap();
    during
}

#[test]
fn ebpf_runs_before_a_cilium_like_program_and_hands_packets_on() {
    if !enabled() || !net::tcx() {
        return;
    }
    let link = Link::up("bftcx0");
    {
        let _cilium = tail(&link, "bf_tail_pass");
        assert!(pings());
        let plan = net(&link, Mode::Partition, Some(PEER), true, 4);
        assert!(
            !pings_during(plan),
            "a program at the tail that passes everything hid brute-force"
        );
        assert!(pings());
    }
    {
        let _cilium = tail(&link, "bf_tail_drop");
        assert!(!pings());
        let nobody = Ipv4Addr::new(10, 199, 0, 99);
        let plan = net(&link, Mode::Partition, Some(nobody), true, 4);
        assert!(
            !pings_during(plan),
            "brute-force ended the chain before the program at the tail"
        );
    }
    assert!(pings());
}

#[test]
fn links_go_down_and_mtus_change() {
    if !enabled() {
        return;
    }
    let link = Link::up("bflink0");
    MtuPlan {
        interface: link.0.to_string(),
        mtu: 1280,
    }
    .strike(&Host::node())
    .unwrap();
    assert_eq!(
        read(std::path::Path::new("/sys/class/net/bflink0/mtu")).trim(),
        "1280"
    );
    LinkDownPlan {
        interface: link.0.to_string(),
    }
    .strike(&Host::node())
    .unwrap();
    let flags = read(std::path::Path::new("/sys/class/net/bflink0/flags"));
    let flags = u32::from_str_radix(flags.trim().trim_start_matches("0x"), 16).unwrap();
    assert_eq!(flags & 1, 0);
}

#[test]
fn routes_and_neighbors_get_deleted() {
    if !enabled() {
        return;
    }
    let link = Link::up("bfroute0");
    assert!(sh("ip route add 10.200.0.0/24 via 10.199.0.2 dev bfroute0"));
    let host = Host::node();
    let route = pick::routes(&host)
        .into_iter()
        .find(|r| r.interface == link.0 && r.destination == Ipv4Addr::new(10, 200, 0, 0))
        .unwrap();
    RoutesPlan {
        cut: Cut::Route(route),
    }
    .strike(&host)
    .unwrap();
    assert!(
        !pick::routes(&host)
            .iter()
            .any(|r| r.destination == Ipv4Addr::new(10, 200, 0, 0))
    );
    assert!(pings());
    assert!(pick::neighbors(&host).iter().any(|(ip, _)| *ip == PEER));
    RoutesPlan {
        cut: Cut::Neighbor(PEER, link.0.to_string()),
    }
    .strike(&host)
    .unwrap();
}

#[test]
fn the_clock_jumps_and_comes_back() {
    if !enabled() {
        return;
    }
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    ClockPlan {
        shift: 3600,
        said: String::from("+1h"),
    }
    .strike(&Host::node())
    .unwrap();
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    ClockPlan {
        shift: -3600,
        said: String::from("-1h"),
    }
    .strike(&Host::node())
    .unwrap();
    assert!(
        (3590..3700).contains(&(after - before)),
        "moved {}",
        after - before
    );
}

#[test]
fn kernel_knobs_take_real_values() {
    if !enabled() {
        return;
    }
    let host = Host::node();
    let key = std::path::PathBuf::from("/proc/sys/vm/swappiness");
    let before = read(&key).trim().to_string();
    SysctlPlan {
        key: key.clone(),
        before: before.clone(),
        value: String::from("7"),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&key).trim(), "7");
    fs::write(&key, before).unwrap();

    let group = std::path::PathBuf::from("/sys/fs/cgroup/bf-test");
    if !std::path::Path::new("/sys/fs/cgroup/cgroup.controllers").is_file() {
        eprintln!("this machine has no cgroup v2 so the freeze is skipped");
        return;
    }
    let _ = fs::remove_dir(&group);
    fs::create_dir(&group).unwrap();
    let mut child = common::sleeper();
    fs::write(group.join("cgroup.procs"), child.id().to_string()).unwrap();
    CgroupPlan {
        group: group.clone(),
        knob: "cgroup.freeze",
        value: String::from("1"),
    }
    .strike(&host)
    .unwrap();
    thread::sleep(Duration::from_millis(300));
    assert!(read(&group.join("cgroup.events")).contains("frozen 1"));
    fs::write(group.join("cgroup.freeze"), "0").unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    thread::sleep(Duration::from_millis(200));
    let _ = fs::remove_dir(&group);
}

#[test]
fn a_cpu_goes_offline() {
    if !enabled() {
        return;
    }
    let host = Host::node();
    if std::path::Path::new("/sys/devices/system/cpu/cpu1/online").is_file() {
        CpuOfflinePlan { cpu: 1 }.strike(&host).unwrap();
        assert_eq!(
            read(std::path::Path::new("/sys/devices/system/cpu/cpu1/online")).trim(),
            "0"
        );
        fs::write("/sys/devices/system/cpu/cpu1/online", "1").unwrap();
    }
}

#[test]
fn modules_unload_and_swap_turns_off() {
    if !enabled() {
        return;
    }
    let host = Host::node();
    if sh("modprobe nlmon") {
        ModulesPlan {
            module: String::from("nlmon"),
        }
        .strike(&host)
        .unwrap();
        assert!(!pick::modules(&host).contains(&String::from("nlmon")));
    }
    let s = Scratch::new("swap");
    let file = s.path.join("swapfile");
    if sh(&format!(
        "dd if=/dev/zero of={0} bs=1M count=16 status=none && chmod 600 {0} && mkswap -q {0} && swapon {0}",
        file.display()
    )) {
        SwapOffPlan {
            device: file.display().to_string(),
        }
        .strike(&host)
        .unwrap();
        assert!(!pick::swaps(&host).contains(&file.display().to_string()));
    }
}

#[test]
fn a_filesystem_freezes_and_thaws() {
    if !enabled() {
        return;
    }
    let s = Scratch::new("freeze");
    let image = s.path.join("disk.img");
    let point = s.folder("mnt");
    if !sh(&format!(
        "truncate -s 32M {0} && mkfs.ext4 -q {0} && mount -o loop {0} {1}",
        image.display(),
        point.display()
    )) {
        return;
    }
    let plan = DevicePlan {
        hit: Hit::Freeze {
            mount: point.display().to_string(),
            seconds: 1,
        },
    };
    let result = plan.strike(&Host::node());
    sh(&format!("umount {}", point.display()));
    result.unwrap();
}

#[test]
fn kernel_fault_override_attaches_when_the_kernel_allows_it() {
    if !enabled() {
        return;
    }
    let list = read(std::path::Path::new(
        "/sys/kernel/debug/error_injection/list",
    ));
    let Some(function) = list.lines().find_map(|l| l.split_whitespace().next()) else {
        eprintln!("this kernel lists no injectable functions");
        return;
    };
    let plan = KernelFaultsPlan {
        fault: Fault::Override {
            function: function.to_string(),
            rc: -12,
            said: String::from("-ENOMEM"),
            percent: 0,
            seconds: 1,
        },
    };
    match plan.strike(&Host::node()) {
        Ok(_) => {}
        Err(error)
            if error
                .to_string()
                .contains("cannot use helper bpf_override_return") =>
        {
            eprintln!("this kernel was built without CONFIG_BPF_KPROBE_OVERRIDE");
        }
        Err(error) => panic!("{error}"),
    }
}
