use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

pub struct Pids;

pub struct PidsPlan {
    pub count: u64,
    pub seconds: u64,
}

impl Weapon for Pids {
    fn name(&self) -> &'static str {
        "pids"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let max = pick::read_number(&host.proc_at("sys/kernel/pid_max"))
            .unwrap_or(32_768)
            .max(1) as u64;
        Some(Box::new(PidsPlan {
            count: dice.between(1, max),
            seconds: pick::seconds(dice),
        }))
    }
}

impl Stomp for PidsPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("fork")),
            ("count", self.count.to_string()),
            ("seconds", self.seconds.to_string()),
        ]
    }

    fn strike(&self, host: &Host) -> io::Result<String> {
        let escape = sys::escape_cgroup(&host.sys_at("fs/cgroup"));
        let made = sys::spawn_holders(self.count, self.seconds, escape.as_deref());
        Ok(format!(
            "holding {made} of {} pids for {}s",
            self.count, self.seconds
        ))
    }
}
