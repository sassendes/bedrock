use std::fs;
use std::io;
use std::path::PathBuf;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick::{self, Want};

pub struct Cgroup;

pub struct CgroupPlan {
    pub group: PathBuf,
    pub knob: &'static str,
    pub value: String,
}

impl Weapon for Cgroup {
    fn name(&self) -> &'static str {
        "cgroup"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let pods = host.sys_at("fs/cgroup/kubepods.slice");
        let start = if pods.is_dir() {
            pods
        } else {
            host.sys_at("fs/cgroup")
        };
        let group = pick::walk(dice, &start, Want::Folder)?;
        // A freeze or a pids cap on brute-force's own group, or any group above it, would hold brute-force
        // itself with nothing left to lift it. Only the self weapon is meant to be able to do that.
        if let Some(own) = pick::own_cgroup(host)
            && (own == group || own.starts_with(&group))
        {
            return None;
        }
        let (knob, value) = match dice.between(0, 3) {
            0 => {
                let used = pick::read_number(&group.join("memory.current"))
                    .unwrap_or(64 << 20)
                    .max(1 << 20);
                (
                    "memory.max",
                    (used / 100 * dice.between(50, 110) as i64).to_string(),
                )
            }
            1 => ("cpu.max", format!("{} 100000", dice.between(1000, 20000))),
            2 => ("pids.max", dice.between(1, 64).to_string()),
            _ => ("cgroup.freeze", String::from("1")),
        };
        if !group.join(knob).is_file() {
            return None;
        }
        Some(Box::new(CgroupPlan { group, knob, value }))
    }
}

impl Stomp for CgroupPlan {
    fn fields(&self) -> Fields {
        vec![
            ("write", self.group.join(self.knob).display().to_string()),
            ("value", self.value.clone()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        fs::write(self.group.join(self.knob), &self.value)?;
        Ok(format!(
            "set {} of {} to {}",
            self.knob,
            self.group.display(),
            self.value
        ))
    }
}
