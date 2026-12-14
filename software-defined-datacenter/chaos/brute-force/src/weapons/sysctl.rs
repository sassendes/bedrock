use std::fs;
use std::io;
use std::path::PathBuf;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;

pub struct Sysctl;

pub struct SysctlPlan {
    pub key: PathBuf,
    pub before: String,
    pub value: String,
}

pub fn twist(dice: &mut Dice, current: &str) -> Option<String> {
    let mut numbers: Vec<i64> = current
        .split_whitespace()
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    if numbers.is_empty() {
        return None;
    }
    let spot = dice.between(0, numbers.len() as u64 - 1) as usize;
    let old = numbers[spot];
    numbers[spot] = match dice.between(0, 6) {
        0 => 0,
        1 => 1,
        2 => old.saturating_mul(2),
        3 => old / 2,
        4 => -1,
        5 => i64::from(i32::MAX),
        _ => dice.between(0, 1 << 20) as i64,
    };
    let value: Vec<String> = numbers.iter().map(i64::to_string).collect();
    Some(value.join("\t"))
}

impl Weapon for Sysctl {
    fn name(&self) -> &'static str {
        "sysctl"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let key = pick::writable_files_under(dice, &host.proc_at("sys"))?;
        let before = fs::read_to_string(&key).ok()?.trim().to_string();
        let value = twist(dice, &before)?;
        Some(Box::new(SysctlPlan { key, before, value }))
    }
}

impl Stomp for SysctlPlan {
    fn fields(&self) -> Fields {
        vec![
            ("write", self.key.display().to_string()),
            ("before", self.before.clone()),
            ("value", self.value.clone()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        fs::write(&self.key, &self.value)?;
        Ok(format!("set {} to {}", self.key.display(), self.value))
    }
}
