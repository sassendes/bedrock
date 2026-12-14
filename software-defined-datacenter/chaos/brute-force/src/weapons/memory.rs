use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

const MEGABYTE: u64 = 1024 * 1024;

pub struct Memory;

pub struct MemoryPlan {
    pub megabytes: u64,
    pub lock: bool,
    pub seconds: u64,
}

fn total_megabytes(host: &Host) -> u64 {
    std::fs::read_to_string(host.proc_at("meminfo"))
        .ok()
        .and_then(|info| {
            info.lines()
                .find(|l| l.starts_with("MemTotal:"))?
                .split_whitespace()
                .nth(1)?
                .parse::<u64>()
                .ok()
        })
        .map_or(1024, |kb| kb / 1024)
}

impl Weapon for Memory {
    fn name(&self) -> &'static str {
        "memory"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let total = total_megabytes(host).max(64);
        let megabytes = dice.between(64, total + total / 2);
        Some(Box::new(MemoryPlan {
            megabytes,
            lock: pick::chance(dice, 30),
            seconds: pick::seconds(dice),
        }))
    }
}

impl Stomp for MemoryPlan {
    fn fields(&self) -> Fields {
        vec![
            (
                "syscall",
                String::from(if self.lock { "mmap mlock" } else { "mmap" }),
            ),
            ("megabytes", self.megabytes.to_string()),
            ("seconds", self.seconds.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let bytes = (self.megabytes * MEGABYTE) as usize;
        let area = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                bytes,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE,
                -1,
                0,
            )
        };
        if area == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        if self.lock {
            let _ = unsafe { libc::mlock(area, bytes) };
        }
        let page = 4096;
        let base = area.cast::<u8>();
        let mut offset = 0;
        while offset < bytes {
            unsafe { base.add(offset).write_volatile(1) };
            offset += page;
        }
        sys::hold(self.seconds);
        unsafe { libc::munmap(area, bytes) };
        Ok(format!("held {} MB for {}s", self.megabytes, self.seconds))
    }
}
