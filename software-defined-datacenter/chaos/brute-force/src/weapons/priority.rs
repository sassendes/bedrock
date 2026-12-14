use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Starve,
    Boost,
    Nice,
}

pub struct Priority;

pub struct PriorityPlan {
    pub action: Move,
    pub pid: u32,
    pub name: String,
    pub cpu: usize,
    pub level: i32,
    pub seconds: u64,
}

impl Weapon for Priority {
    fn name(&self) -> &'static str {
        "priority"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let action = pick::one(dice, &[Move::Starve, Move::Boost, Move::Nice]);
        let pid = if action == Move::Starve {
            0
        } else {
            pick::pid(dice, host)?
        };
        let level = match action {
            Move::Starve | Move::Boost => dice.between(1, 99) as i32,
            Move::Nice => pick::one(dice, &[-20, 19]),
        };
        Some(Box::new(PriorityPlan {
            action,
            pid,
            name: if pid == 0 {
                String::from("itself")
            } else {
                pick::process_name(host, pid)
            },
            cpu: dice.between(0, sys::cpus() as u64 - 1) as usize,
            level,
            seconds: pick::seconds(dice),
        }))
    }
}

impl Stomp for PriorityPlan {
    fn fields(&self) -> Fields {
        let mut fields = vec![("action", format!("{:?}", self.action).to_lowercase())];
        match self.action {
            Move::Starve => {
                fields.push(("syscall", String::from("sched_setscheduler SCHED_FIFO")));
                fields.push(("cpu", self.cpu.to_string()));
                fields.push(("level", self.level.to_string()));
                fields.push(("seconds", self.seconds.to_string()));
            }
            Move::Boost => {
                fields.push(("syscall", String::from("sched_setscheduler SCHED_FIFO")));
                fields.push(("pid", self.pid.to_string()));
                fields.push(("process", self.name.clone()));
                fields.push(("level", self.level.to_string()));
            }
            Move::Nice => {
                fields.push(("syscall", String::from("setpriority")));
                fields.push(("pid", self.pid.to_string()));
                fields.push(("process", self.name.clone()));
                fields.push(("nice", self.level.to_string()));
            }
        }
        fields
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        match self.action {
            Move::Starve => {
                sys::pin_to(self.cpu)?;
                let param = libc::sched_param {
                    sched_priority: self.level,
                };
                sys::check(unsafe { libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) })?;
                sys::spin(self.seconds);
                Ok(format!(
                    "hogged cpu {} at fifo {} for {}s",
                    self.cpu, self.level, self.seconds
                ))
            }
            Move::Boost => {
                let param = libc::sched_param {
                    sched_priority: self.level,
                };
                sys::check(unsafe {
                    libc::sched_setscheduler(self.pid as libc::pid_t, libc::SCHED_FIFO, &param)
                })?;
                Ok(format!("{} now runs at fifo {}", self.pid, self.level))
            }
            Move::Nice => {
                sys::check(unsafe { libc::setpriority(libc::PRIO_PROCESS, self.pid, self.level) })?;
                Ok(format!("{} now has nice {}", self.pid, self.level))
            }
        }
    }
}
