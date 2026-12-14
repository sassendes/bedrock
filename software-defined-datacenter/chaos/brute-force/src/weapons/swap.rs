use std::io;
use std::path::PathBuf;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick::{self, Want};
use crate::sys;

pub struct Swap;

pub struct SwapPlan {
    pub one: PathBuf,
    pub other: PathBuf,
}

impl Weapon for Swap {
    fn name(&self) -> &'static str {
        "swap"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let one = pick::target(dice, host, Want::File)?;
        let other = if pick::chance(dice, 50) {
            pick::walk(dice, one.parent()?, Want::File)?
        } else {
            pick::target(dice, host, Want::File)?
        };
        if one == other {
            return None;
        }
        Some(Box::new(SwapPlan { one, other }))
    }
}

impl Stomp for SwapPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("renameat2 RENAME_EXCHANGE")),
            ("one", self.one.display().to_string()),
            ("other", self.other.display().to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let one = sys::cpath(&self.one)?;
        let other = sys::cpath(&self.other)?;
        sys::check(unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                one.as_ptr(),
                libc::AT_FDCWD,
                other.as_ptr(),
                libc::RENAME_EXCHANGE,
            )
        })?;
        Ok(format!(
            "swapped {} and {}",
            self.one.display(),
            self.other.display()
        ))
    }
}
