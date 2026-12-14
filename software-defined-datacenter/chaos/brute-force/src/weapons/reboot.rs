use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

const KINDS: &[(libc::c_int, &str)] = &[
    (libc::RB_AUTOBOOT, "reboot"),
    (libc::RB_POWER_OFF, "power off"),
    (libc::RB_HALT_SYSTEM, "halt"),
];

pub struct Reboot;

pub struct RebootPlan {
    pub command: libc::c_int,
    pub kind: &'static str,
}

impl Weapon for Reboot {
    fn name(&self) -> &'static str {
        "reboot"
    }

    fn aim(&self, dice: &mut Dice, _host: &Host) -> Option<Box<dyn Stomp>> {
        let (command, kind) = pick::one(dice, KINDS);
        Some(Box::new(RebootPlan { command, kind }))
    }
}

impl Stomp for RebootPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("reboot")),
            ("kind", self.kind.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        sys::check(unsafe { libc::reboot(self.command) })?;
        Ok(format!("{} returned", self.kind))
    }
}
