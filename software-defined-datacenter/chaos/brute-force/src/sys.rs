use std::ffi::{CString, OsStr};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

pub fn check(ret: libc::c_int) -> io::Result<libc::c_int> {
    if ret < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(ret)
}

pub fn check_long(ret: libc::c_long) -> io::Result<libc::c_long> {
    if ret < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(ret)
}

pub fn cstr(value: impl AsRef<OsStr>) -> io::Result<CString> {
    CString::new(value.as_ref().as_bytes())
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
}

pub fn cpath(path: &Path) -> io::Result<CString> {
    cstr(path.as_os_str())
}

pub fn hold(seconds: u64) {
    thread::sleep(Duration::from_secs(seconds));
}

pub fn spin(seconds: u64) {
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut x: u64 = 1;
    while Instant::now() < end {
        for _ in 0..100_000 {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
        }
        std::hint::black_box(x);
    }
}

pub fn cpus() -> usize {
    let count = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_CONF) };
    usize::try_from(count).unwrap_or(1).max(1)
}

pub fn pin_to(cpu: usize) -> io::Result<()> {
    let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
    unsafe { libc::CPU_SET(cpu % libc::CPU_SETSIZE as usize, &mut set) };
    check(unsafe { libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set) })?;
    Ok(())
}

pub enum Forked {
    Child,
    Parent(libc::pid_t),
}

pub fn fork() -> io::Result<Forked> {
    let pid = check(unsafe { libc::fork() })?;
    if pid == 0 {
        return Ok(Forked::Child);
    }
    Ok(Forked::Parent(pid))
}

pub fn exit_now(code: i32) -> ! {
    unsafe { libc::_exit(code) }
}

// escape_cgroup makes a leaf cgroup beside the pod's slice and returns it, so the fork weapons can move
// their children out of the pod. The pod's pid cap would otherwise count them and stop brute-force forking.
// It returns None off a real cgroup2 filesystem, so the fork weapons just hold their children in place.
pub fn escape_cgroup(cgroup_root: &Path) -> Option<PathBuf> {
    if !cgroup_root.join("cgroup.procs").is_file() {
        return None;
    }
    let leaf = cgroup_root.join("brute-force");
    let _ = std::fs::create_dir(&leaf);
    leaf.join("cgroup.procs").is_file().then_some(leaf)
}

// thread_ids lists every thread of a process, the main one first. A process with none listed is read as
// the one thread whose id is the pid, so a caller always has at least that to act on.
pub fn thread_ids(pid: u32) -> Vec<libc::pid_t> {
    let main = pid as libc::pid_t;
    let mut tids = vec![main];
    if let Ok(dir) = std::fs::read_dir(format!("/proc/{pid}/task")) {
        let mut rest: Vec<libc::pid_t> = dir
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
            .filter(|&tid| tid != main)
            .collect();
        rest.sort_unstable();
        tids.extend(rest);
    }
    tids
}

pub fn spawn_holders(count: u64, seconds: u64, escape: Option<&Path>) -> u64 {
    let mut made = 0;
    while made < count {
        match fork() {
            Ok(Forked::Child) => {
                if let Some(dir) = escape {
                    let _ = std::fs::write(dir.join("cgroup.procs"), b"0\n");
                }
                hold(seconds);
                exit_now(0);
            }
            Ok(Forked::Parent(_)) => made += 1,
            Err(_) => break,
        }
    }
    made
}

pub fn wait_for(pids: &[libc::pid_t]) {
    for &pid in pids {
        unsafe { libc::waitpid(pid, std::ptr::null_mut(), 0) };
    }
}

pub fn wait_all() {
    loop {
        let pid = unsafe { libc::waitpid(-1, std::ptr::null_mut(), 0) };
        if pid <= 0 {
            break;
        }
    }
}
