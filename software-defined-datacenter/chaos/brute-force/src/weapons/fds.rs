use std::fs::File;
use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

pub struct Fds;

pub struct FdsPlan {
    pub count: u64,
    pub seconds: u64,
}

impl Weapon for Fds {
    fn name(&self) -> &'static str {
        "fds"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let max = pick::read_number(&host.proc_at("sys/fs/file-max"))
            .unwrap_or(1_048_576)
            .clamp(1, 1 << 30) as u64;
        Some(Box::new(FdsPlan {
            count: dice.between(1, max),
            seconds: pick::seconds(dice),
        }))
    }
}

impl Stomp for FdsPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("open")),
            ("count", self.count.to_string()),
            ("seconds", self.seconds.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        sys::check(unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) })?;
        limit.rlim_cur = limit.rlim_max;
        let _ = unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) };
        let mut held = Vec::new();
        let mut stopped = None;
        while (held.len() as u64) < self.count {
            match File::open("/dev/null") {
                Ok(file) => held.push(file),
                Err(error) => {
                    stopped = Some(error);
                    break;
                }
            }
        }
        sys::hold(self.seconds);
        let reason = stopped.map_or(String::new(), |e| format!(" until {e}"));
        Ok(format!(
            "held {} files open for {}s{reason}",
            held.len(),
            self.seconds
        ))
    }
}
