use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

const SIGNALS: &[(libc::c_int, &str)] = &[
    (libc::SIGKILL, "SIGKILL"),
    (libc::SIGSTOP, "SIGSTOP"),
    (libc::SIGSEGV, "SIGSEGV"),
    (libc::SIGTERM, "SIGTERM"),
    (libc::SIGABRT, "SIGABRT"),
    (libc::SIGBUS, "SIGBUS"),
    (libc::SIGHUP, "SIGHUP"),
    (libc::SIGUSR1, "SIGUSR1"),
    (libc::SIGUSR2, "SIGUSR2"),
    (libc::SIGPIPE, "SIGPIPE"),
    (libc::SIGCONT, "SIGCONT"),
];

pub struct Signal;

pub struct SignalPlan {
    pub pid: u32,
    pub name: String,
    pub signal: libc::c_int,
    pub signal_name: &'static str,
}

impl Weapon for Signal {
    fn name(&self) -> &'static str {
        "signal"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let pid = pick::pid(dice, host)?;
        let (signal, signal_name) = pick::one(dice, SIGNALS);
        Some(Box::new(SignalPlan {
            pid,
            name: pick::process_name(host, pid),
            signal,
            signal_name,
        }))
    }
}

impl Stomp for SignalPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("kill")),
            ("pid", self.pid.to_string()),
            ("process", self.name.clone()),
            ("signal", self.signal_name.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        sys::check(unsafe { libc::kill(self.pid as libc::pid_t, self.signal) })?;
        Ok(format!("sent {} to {}", self.signal_name, self.pid))
    }
}
