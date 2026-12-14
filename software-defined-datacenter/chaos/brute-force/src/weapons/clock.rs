use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

const UNITS: &[(i64, &str)] = &[
    (1, "s"),
    (60, "m"),
    (3600, "h"),
    (86_400, "d"),
    (31_536_000, "y"),
];

pub struct Clock;

pub struct ClockPlan {
    pub shift: i64,
    pub said: String,
}

impl Weapon for Clock {
    fn name(&self) -> &'static str {
        "clock"
    }

    fn aim(&self, dice: &mut Dice, _host: &Host) -> Option<Box<dyn Stomp>> {
        let (size, unit) = pick::one(dice, UNITS);
        let amount = dice.between(1, 59) as i64;
        let sign = if pick::chance(dice, 50) { 1 } else { -1 };
        let shift = sign * amount * size;
        let said = format!("{}{amount}{unit}", if sign > 0 { "+" } else { "-" });
        Some(Box::new(ClockPlan { shift, said }))
    }
}

impl Stomp for ClockPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("clock_settime CLOCK_REALTIME")),
            ("shift", self.said.clone()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let mut now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        sys::check(unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut now) })?;
        now.tv_sec = now.tv_sec.saturating_add(self.shift).max(0);
        sys::check(unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &now) })?;
        Ok(format!("moved the clock {}", self.said))
    }
}
