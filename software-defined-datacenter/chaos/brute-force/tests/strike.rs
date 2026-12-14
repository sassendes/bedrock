mod common;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::thread;
use std::time::Duration;

use brute_force::sys;
use brute_force::weapons::Stomp;
use brute_force::weapons::attributes::{AttributesPlan, Change};
use brute_force::weapons::cgroup::CgroupPlan;
use brute_force::weapons::conntrack::{ConntrackPlan, Jam};
use brute_force::weapons::cpu::CpuPlan;
use brute_force::weapons::cpuoffline::CpuOfflinePlan;
use brute_force::weapons::device::{DevicePlan, Hit};
use brute_force::weapons::dns::{DnsPlan, Lie};
use brute_force::weapons::fds::FdsPlan;
use brute_force::weapons::file::{Damage, FilePlan};
use brute_force::weapons::inodes::InodesPlan;
use brute_force::weapons::io_load::IoPlan;
use brute_force::weapons::kernelfaults::{Fault, KernelFaultsPlan};
use brute_force::weapons::memory::MemoryPlan;
use brute_force::weapons::modules::ModulesPlan;
use brute_force::weapons::mount::{Act, MountPlan};
use brute_force::weapons::oomscore::OomScorePlan;
use brute_force::weapons::pids::PidsPlan;
use brute_force::weapons::ports::{PortsPlan, Squeeze};
use brute_force::weapons::priority::{Move, PriorityPlan};
use brute_force::weapons::ptrace::PtracePlan;
use brute_force::weapons::rename::RenamePlan;
use brute_force::weapons::rlimit::RlimitPlan;
use brute_force::weapons::self_harm::{Harm, SelfHarmPlan};
use brute_force::weapons::signal::SignalPlan;
use brute_force::weapons::space::SpacePlan;
use brute_force::weapons::swap::SwapPlan;
use brute_force::weapons::swapoff::SwapOffPlan;
use brute_force::weapons::sysctl::SysctlPlan;
use brute_force::weapons::sysrq::SysrqPlan;
use common::{Scratch, read, root, sleeper, state};

#[test]
fn file_damage_lands_exactly_as_planned() {
    let s = Scratch::new("file");
    let host = s.host();
    let gone = s.file("var/a", "hello");
    FilePlan {
        path: gone.clone(),
        damage: Damage::Delete,
    }
    .strike(&host)
    .unwrap();
    assert!(!gone.exists());

    let empty = s.file("var/b", "hello");
    FilePlan {
        path: empty.clone(),
        damage: Damage::Empty,
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&empty), "");

    let cut = s.file("var/c", "hello");
    FilePlan {
        path: cut.clone(),
        damage: Damage::Cut(2),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&cut), "he");

    let corrupt = s.file("var/d", "hello");
    FilePlan {
        path: corrupt.clone(),
        damage: Damage::Corrupt(vec![(0, b'J'), (4, b'y')]),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&corrupt), "Jelly");

    let garbage = s.file("var/e", "hi");
    FilePlan {
        path: garbage.clone(),
        damage: Damage::Garbage(b"!!".to_vec()),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&garbage), "hi!!");
}

#[test]
fn rename_and_swap_move_things_around() {
    let s = Scratch::new("move");
    let host = s.host();
    let from = s.file("var/a/config", "one");
    let to = s.path.join("var/a/config.old");
    RenamePlan {
        from: from.clone(),
        to: to.clone(),
    }
    .strike(&host)
    .unwrap();
    assert!(!from.exists());
    assert_eq!(read(&to), "one");

    let left = s.file("var/left", "left");
    let right = s.file("opt/right", "right");
    SwapPlan {
        one: left.clone(),
        other: right.clone(),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&left), "right");
    assert_eq!(read(&right), "left");
}

#[test]
fn attributes_change_mode_owner_and_flags() {
    let s = Scratch::new("attributes");
    let host = s.host();
    let path = s.file("var/a", "x");
    AttributesPlan {
        path: path.clone(),
        change: Change::Mode(0o444),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o444
    );
    if !root() {
        return;
    }
    AttributesPlan {
        path: path.clone(),
        change: Change::Owner(65534, 65534),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(fs::metadata(&path).unwrap().uid(), 65534);
    match (AttributesPlan {
        path: path.clone(),
        change: Change::Immutable,
    })
    .strike(&host)
    {
        Ok(_) => {
            assert!(fs::OpenOptions::new().write(true).open(&path).is_err());
            let file = fs::File::open(&path).unwrap();
            let flags: libc::c_long = 0;
            unsafe { libc::ioctl(std::os::fd::AsRawFd::as_raw_fd(&file), 0x4008_6602, &flags) };
        }
        Err(error) => {
            let code = error.raw_os_error();
            assert!(
                code == Some(libc::ENOTTY) || code == Some(libc::EOPNOTSUPP),
                "{error}"
            );
        }
    }
}

#[test]
fn inodes_make_empty_files_and_io_cleans_up_after_itself() {
    let s = Scratch::new("inodes");
    let host = s.host();
    let folder = s.folder("var/x");
    InodesPlan {
        folder: folder.clone(),
        count: 50,
        tag: 7,
    }
    .strike(&host)
    .unwrap();
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 50);
    let busy = s.folder("var/io");
    IoPlan {
        folder: busy.clone(),
        chunk_kb: 4,
        seconds: 1,
        tag: 1,
    }
    .strike(&host)
    .unwrap();
    assert_eq!(fs::read_dir(&busy).unwrap().count(), 0);
}

#[test]
fn space_fills_a_small_tmpfs() {
    if !root() {
        return;
    }
    let s = Scratch::new("space");
    let host = s.host();
    let folder = s.folder("var/fill");
    let kind = sys::cstr("tmpfs").unwrap();
    let target = sys::cpath(&folder).unwrap();
    let size = sys::cstr("size=4m").unwrap();
    if unsafe {
        libc::mount(
            kind.as_ptr(),
            target.as_ptr(),
            kind.as_ptr(),
            0,
            size.as_ptr().cast(),
        )
    } != 0
    {
        return;
    }
    let plan = SpacePlan {
        folder: folder.clone(),
        percent: 90,
        tag: 3,
    };
    let result = plan.strike(&host);
    let filled = fs::metadata(plan.file()).map(|m| m.len()).unwrap_or(0);
    unsafe { libc::umount2(target.as_ptr(), libc::MNT_DETACH) };
    result.unwrap();
    assert!(filled > 3 << 20, "only {filled} bytes");
}

#[test]
fn signal_stops_a_process() {
    let mut child = sleeper();
    let plan = SignalPlan {
        pid: child.id(),
        name: String::from("sleep"),
        signal: libc::SIGSTOP,
        signal_name: "SIGSTOP",
    };
    plan.strike(&common::real_host()).unwrap();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(state(child.id()), 'T');
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn self_harm_kills_the_hulk_it_is_told_about() {
    let mut child = sleeper();
    SelfHarmPlan {
        harm: Harm::Kill,
        hulk: child.id(),
        forks: 0,
        seconds: 0,
    }
    .strike(&common::real_host())
    .unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success());
    let bomb = SelfHarmPlan {
        harm: Harm::ForkBomb,
        hulk: 0,
        forks: 3,
        seconds: 0,
    }
    .strike(&common::real_host())
    .unwrap();
    assert!(bomb.starts_with("forked 3 of 3"));
}

#[test]
fn ptrace_freezes_a_process_while_it_holds() {
    let mut child = sleeper();
    let pid = child.id();
    let holder = thread::spawn(move || {
        PtracePlan {
            pid,
            name: String::from("sleep"),
            seconds: 2,
        }
        .strike(&common::real_host())
    });
    thread::sleep(Duration::from_millis(500));
    let frozen = state(pid);
    let result = holder.join().unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    match result {
        Ok(_) => assert_eq!(frozen, 't'),
        Err(error) => assert_eq!(error.raw_os_error(), Some(libc::EPERM), "{error}"),
    }
}

#[test]
fn oomscore_rlimit_and_nice_land_on_a_process() {
    let mut child = sleeper();
    let pid = child.id();
    let host = common::real_host();
    OomScorePlan {
        pid,
        name: String::from("sleep"),
        score: 1000,
    }
    .strike(&host)
    .unwrap();
    assert_eq!(
        read(std::path::Path::new(&format!("/proc/{pid}/oom_score_adj"))).trim(),
        "1000"
    );
    RlimitPlan {
        pid,
        name: String::from("sleep"),
        resource: libc::RLIMIT_NOFILE,
        resource_name: "RLIMIT_NOFILE",
        value: 7,
    }
    .strike(&host)
    .unwrap();
    let limits = read(std::path::Path::new(&format!("/proc/{pid}/limits")));
    let line = limits
        .lines()
        .find(|l| l.starts_with("Max open files"))
        .unwrap();
    assert_eq!(line.split_whitespace().nth(3), Some("7"));
    PriorityPlan {
        action: Move::Nice,
        pid,
        name: String::from("sleep"),
        cpu: 0,
        level: 19,
        seconds: 0,
    }
    .strike(&host)
    .unwrap();
    let stat = read(std::path::Path::new(&format!("/proc/{pid}/stat")));
    let nice = stat[stat.rfind(')').unwrap() + 1..]
        .split_whitespace()
        .nth(16)
        .unwrap()
        .to_string();
    assert_eq!(nice, "19");
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn load_weapons_take_what_they_planned() {
    let host = common::real_host();
    assert!(
        FdsPlan {
            count: 100,
            seconds: 0
        }
        .strike(&host)
        .unwrap()
        .starts_with("held 100 files")
    );
    assert!(
        PidsPlan {
            count: 5,
            seconds: 0
        }
        .strike(&host)
        .unwrap()
        .starts_with("holding 5 of 5")
    );
    assert!(
        CpuPlan {
            cores: 1,
            seconds: 1
        }
        .strike(&host)
        .unwrap()
        .starts_with("burned 1 cores")
    );
    assert!(
        MemoryPlan {
            megabytes: 16,
            lock: false,
            seconds: 0
        }
        .strike(&host)
        .unwrap()
        .starts_with("held 16 MB")
    );
    let ports = PortsPlan {
        squeeze: Squeeze::Hold {
            count: 20,
            seconds: 0,
        },
    }
    .strike(&host)
    .unwrap();
    assert!(ports.starts_with("held 20 ports"), "{ports}");
    let flood = ConntrackPlan {
        jam: Jam::Flood {
            targets: vec![std::net::Ipv4Addr::LOCALHOST],
            packets: 100,
            seconds: 1,
        },
    };
    assert!(
        flood
            .strike(&host)
            .unwrap()
            .starts_with("sent 100 udp packets")
    );
    sys::wait_all();
}

#[test]
fn kernel_knob_writes_land_in_the_right_files() {
    let s = Scratch::new("knobs");
    let host = s.host();
    let key = s.file("proc/sys/vm/swappiness", "60");
    SysctlPlan {
        key: key.clone(),
        before: String::from("60"),
        value: String::from("0"),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&key), "0");
    let group = s.folder("sys/fs/cgroup/kubepods.slice/pod1");
    s.file("sys/fs/cgroup/kubepods.slice/pod1/cgroup.freeze", "0");
    CgroupPlan {
        group: group.clone(),
        knob: "cgroup.freeze",
        value: String::from("1"),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&group.join("cgroup.freeze")), "1");
    s.file("sys/devices/system/cpu/cpu3/online", "1");
    CpuOfflinePlan { cpu: 3 }.strike(&host).unwrap();
    assert_eq!(
        read(&s.path.join("sys/devices/system/cpu/cpu3/online")),
        "0"
    );
    s.file("sys/block/sda/queue/nr_requests", "256");
    DevicePlan {
        hit: Hit::Tune {
            device: String::from("sda"),
            knob: "nr_requests",
            value: "4",
        },
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&s.path.join("sys/block/sda/queue/nr_requests")), "4");
    s.file("proc/sysrq-trigger", "");
    SysrqPlan {
        key: 'w',
        meaning: "dump blocked tasks",
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&s.path.join("proc/sysrq-trigger")), "w");
    let knob = s.folder("sys/kernel/debug/failslab");
    s.file("sys/kernel/debug/failslab/ignore-gfp-wait", "Y");
    KernelFaultsPlan {
        fault: Fault::Knob {
            knob: "failslab",
            probability: 5,
            times: 10,
            device: None,
        },
    }
    .strike(&host)
    .unwrap();
    assert_eq!(read(&knob.join("probability")), "5");
    assert_eq!(read(&knob.join("times")), "10");
    assert_eq!(read(&knob.join("ignore-gfp-wait")), "N");
    s.file("proc/sys/net/ipv4/ip_local_port_range", "32768 60999");
    PortsPlan {
        squeeze: Squeeze::Narrow {
            low: 40000,
            high: 40003,
        },
    }
    .strike(&host)
    .unwrap();
    assert_eq!(
        read(&s.path.join("proc/sys/net/ipv4/ip_local_port_range")),
        "40000 40003"
    );
    s.file("proc/sys/net/netfilter/nf_conntrack_max", "262144");
    ConntrackPlan {
        jam: Jam::Shrink(16),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(
        read(&s.path.join("proc/sys/net/netfilter/nf_conntrack_max")),
        "16"
    );
}

#[test]
fn dns_lies_land_in_the_host_files() {
    let s = Scratch::new("dns");
    let host = s.host();
    s.file("etc/resolv.conf", "nameserver 1.1.1.1\n");
    s.file("etc/hosts", "127.0.0.1 localhost\n");
    DnsPlan {
        lie: Lie::Resolver("nameserver 192.0.2.53\n"),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(
        read(&s.path.join("etc/resolv.conf")),
        "nameserver 192.0.2.53\n"
    );
    DnsPlan {
        lie: Lie::Hosts(String::from("192.0.2.9 ghcr.io\n")),
    }
    .strike(&host)
    .unwrap();
    assert_eq!(
        read(&s.path.join("etc/hosts")),
        "127.0.0.1 localhost\n192.0.2.9 ghcr.io\n"
    );
}

#[test]
fn kernel_calls_on_things_that_do_not_exist_fail_cleanly() {
    let host = common::real_host();
    let module = ModulesPlan {
        module: String::from("bf_no_such_module"),
    }
    .strike(&host)
    .unwrap_err();
    let code = module.raw_os_error().unwrap();
    assert!(
        [libc::ENOENT, libc::EPERM, libc::ENOSYS].contains(&code),
        "{module}"
    );
    assert!(
        SwapOffPlan {
            device: String::from("/nonexistent-bf-swap")
        }
        .strike(&host)
        .is_err()
    );
}

#[test]
fn mounts_get_hidden_unmounted_and_made_read_only() {
    if !root() {
        return;
    }
    let s = Scratch::new("mounts");
    let host = s.host();
    let covered = s.folder("var/data");
    s.file("var/data/keep", "x");
    if (MountPlan {
        act: Act::Cover(covered.clone()),
    })
    .strike(&host)
    .is_err()
    {
        return;
    }
    assert!(!covered.join("keep").exists());
    MountPlan {
        act: Act::ReadOnly(covered.clone()),
    }
    .strike(&host)
    .unwrap();
    let write = fs::write(covered.join("new"), "x").unwrap_err();
    assert_eq!(write.raw_os_error(), Some(libc::EROFS));
    MountPlan {
        act: Act::Unmount(covered.clone()),
    }
    .strike(&host)
    .unwrap();
    assert!(covered.join("keep").exists());
}

#[test]
fn file_damage_never_hangs_on_a_fifo_or_writes_through_a_link() {
    let s = Scratch::new("fifo");
    let host = s.host();
    s.folder("run");
    let fifo = s.path.join("run/pipe");
    let c = sys::cpath(&fifo).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    for damage in [
        Damage::Empty,
        Damage::Cut(0),
        Damage::Corrupt(vec![(0, 1)]),
        Damage::Garbage(vec![1]),
    ] {
        let error = FilePlan {
            path: fifo.clone(),
            damage,
        }
        .strike(&host)
        .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::ENXIO), "{error}");
    }
    let outside = s.file("etc/kept", "keep me");
    let link = s.path.join("var/link");
    s.folder("var");
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    for damage in [Damage::Empty, Damage::Garbage(vec![1])] {
        let error = FilePlan {
            path: link.clone(),
            damage,
        }
        .strike(&host)
        .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::ELOOP), "{error}");
    }
    assert_eq!(read(&outside), "keep me");
}
