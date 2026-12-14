use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

pub struct SwapOff;

pub struct SwapOffPlan {
    pub device: String,
}

impl Weapon for SwapOff {
    fn name(&self) -> &'static str {
        "swapoff"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let device = dice.pick(&pick::swaps(host))?.clone();
        Some(Box::new(SwapOffPlan { device }))
    }
}

impl Stomp for SwapOffPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("swapoff")),
            ("swap", self.device.clone()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let path = sys::cstr(&self.device)?;
        sys::check(unsafe { libc::swapoff(path.as_ptr()) })?;
        Ok(format!("turned off swap on {}", self.device))
    }
}
