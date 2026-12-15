use std::ffi::{CString, OsStr};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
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

pub fn spawn_holders(count: u64, seconds: u64) -> u64 {
    let mut made = 0;
    while made < count {
        match fork() {
            Ok(Forked::Child) => {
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
