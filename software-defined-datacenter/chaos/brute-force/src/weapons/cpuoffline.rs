use std::fs;
use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;

pub struct CpuOffline;

pub struct CpuOfflinePlan {
    pub cpu: u32,
}

impl Weapon for CpuOffline {
    fn name(&self) -> &'static str {
        "cpuoffline"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let cpu = *dice.pick(&crate::pick::hotplug_cpus(host))?;
        Some(Box::new(CpuOfflinePlan { cpu }))
    }
}

impl Stomp for CpuOfflinePlan {
    fn fields(&self) -> Fields {
        vec![
            (
                "write",
                format!("/sys/devices/system/cpu/cpu{}/online", self.cpu),
            ),
            ("value", String::from("0")),
        ]
    }

    fn strike(&self, host: &Host) -> io::Result<String> {
        fs::write(
            host.sys_at(&format!("devices/system/cpu/cpu{}/online", self.cpu)),
            "0",
        )?;
        Ok(format!("took cpu {} offline", self.cpu))
    }
}
