use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Harm {
    Kill,
    Abort,
    ForkBomb,
}

pub struct SelfHarm;

pub struct SelfHarmPlan {
    pub harm: Harm,
    pub pid: u32,
    pub forks: u64,
    pub seconds: u64,
}

impl Weapon for SelfHarm {
    fn name(&self) -> &'static str {
        "self"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let harm = pick::one(dice, &[Harm::Kill, Harm::Abort, Harm::ForkBomb]);
        let forks = dice.between(100, 100_000);
        Some(Box::new(SelfHarmPlan {
            harm,
            pid: host.own_pid,
            forks,
            seconds: pick::seconds(dice),
        }))
    }
}

impl Stomp for SelfHarmPlan {
    fn fields(&self) -> Fields {
        let mut fields = vec![
            ("harm", format!("{:?}", self.harm).to_lowercase()),
            ("pid", self.pid.to_string()),
        ];
        if self.harm == Harm::ForkBomb {
            fields.push(("syscall", String::from("fork")));
            fields.push(("forks", self.forks.to_string()));
            fields.push(("seconds", self.seconds.to_string()));
        } else {
            fields.push(("syscall", String::from("kill")));
        }
        fields
    }

    fn strike(&self, host: &Host) -> io::Result<String> {
        let pid = self.pid as libc::pid_t;
        match self.harm {
            Harm::Kill => {
                sys::check(unsafe { libc::kill(pid, libc::SIGKILL) })?;
                Ok(String::from("killed brute-force"))
            }
            Harm::Abort => {
                sys::check(unsafe { libc::kill(pid, libc::SIGABRT) })?;
                Ok(String::from("aborted brute-force"))
            }
            Harm::ForkBomb => {
                let escape = sys::escape_cgroup(&host.sys_at("fs/cgroup"));
                let made = sys::spawn_holders(self.forks, self.seconds, escape.as_deref());
                Ok(format!(
                    "forked {made} of {} for {}s",
                    self.forks, self.seconds
                ))
            }
        }
    }
}
