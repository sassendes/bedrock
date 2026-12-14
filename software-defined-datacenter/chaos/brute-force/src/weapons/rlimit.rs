use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

#[derive(Debug, Clone, Copy)]
struct Kind {
    resource: libc::__rlimit_resource_t,
    name: &'static str,
    low: u64,
    high: u64,
}

const KINDS: &[Kind] = &[
    Kind {
        resource: libc::RLIMIT_NOFILE,
        name: "RLIMIT_NOFILE",
        low: 1,
        high: 64,
    },
    Kind {
        resource: libc::RLIMIT_NPROC,
        name: "RLIMIT_NPROC",
        low: 1,
        high: 32,
    },
    Kind {
        resource: libc::RLIMIT_AS,
        name: "RLIMIT_AS",
        low: 1 << 20,
        high: 256 << 20,
    },
    Kind {
        resource: libc::RLIMIT_FSIZE,
        name: "RLIMIT_FSIZE",
        low: 0,
        high: 1 << 20,
    },
    Kind {
        resource: libc::RLIMIT_STACK,
        name: "RLIMIT_STACK",
        low: 16 << 10,
        high: 256 << 10,
    },
    Kind {
        resource: libc::RLIMIT_MEMLOCK,
        name: "RLIMIT_MEMLOCK",
        low: 0,
        high: 64 << 10,
    },
];

pub struct Rlimit;

pub struct RlimitPlan {
    pub pid: u32,
    pub name: String,
    pub resource: libc::__rlimit_resource_t,
    pub resource_name: &'static str,
    pub value: u64,
}

impl Weapon for Rlimit {
    fn name(&self) -> &'static str {
        "rlimit"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let pid = pick::pid(dice, host)?;
        let kind = pick::one(dice, KINDS);
        Some(Box::new(RlimitPlan {
            pid,
            name: pick::process_name(host, pid),
            resource: kind.resource,
            resource_name: kind.name,
            value: dice.between(kind.low, kind.high),
        }))
    }
}

impl Stomp for RlimitPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("prlimit")),
            ("pid", self.pid.to_string()),
            ("process", self.name.clone()),
            ("limit", self.resource_name.to_string()),
            ("value", self.value.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let limit = libc::rlimit {
            rlim_cur: self.value,
            rlim_max: self.value,
        };
        sys::check(unsafe {
            libc::prlimit(
                self.pid as libc::pid_t,
                self.resource,
                &limit,
                std::ptr::null_mut(),
            )
        })?;
        Ok(format!(
            "{} of {} is now {}",
            self.resource_name, self.pid, self.value
        ))
    }
}
