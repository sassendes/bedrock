use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

const FIFREEZE: libc::c_ulong = 0xC004_5877;
const FITHAW: libc::c_ulong = 0xC004_5878;
const KNOBS: &[(&str, &[&str])] = &[
    ("nr_requests", &["4", "8", "16"]),
    ("read_ahead_kb", &["0", "4"]),
    ("max_sectors_kb", &["4", "8", "16"]),
    ("rq_affinity", &["0", "2"]),
    ("nomerges", &["2"]),
    ("scheduler", &["none", "mq-deadline", "bfq", "kyber"]),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    Freeze {
        mount: String,
        seconds: u64,
    },
    Tune {
        device: String,
        knob: &'static str,
        value: &'static str,
    },
}

pub struct Device;

pub struct DevicePlan {
    pub hit: Hit,
}

impl Weapon for Device {
    fn name(&self) -> &'static str {
        "device"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let hit = if pick::chance(dice, 50) {
            let mount = dice.pick(&pick::mount_points(host))?.clone();
            Hit::Freeze {
                mount,
                seconds: pick::seconds(dice),
            }
        } else {
            let device = dice.pick(&pick::block_devices(host))?.clone();
            let (knob, values) = pick::one(dice, KNOBS);
            Hit::Tune {
                device,
                knob,
                value: pick::one(dice, values),
            }
        };
        Some(Box::new(DevicePlan { hit }))
    }
}

impl Stomp for DevicePlan {
    fn fields(&self) -> Fields {
        match &self.hit {
            Hit::Freeze { mount, seconds } => vec![
                ("syscall", String::from("ioctl FIFREEZE")),
                ("mount", mount.clone()),
                ("seconds", seconds.to_string()),
            ],
            Hit::Tune {
                device,
                knob,
                value,
            } => vec![
                ("write", format!("/sys/block/{device}/queue/{knob}")),
                ("value", value.to_string()),
            ],
        }
    }

    fn strike(&self, host: &Host) -> io::Result<String> {
        match &self.hit {
            Hit::Freeze { mount, seconds } => {
                let folder = File::open(host.at(mount))?;
                sys::check(unsafe { libc::ioctl(folder.as_raw_fd(), FIFREEZE, 0) })?;
                sys::hold(*seconds);
                sys::check(unsafe { libc::ioctl(folder.as_raw_fd(), FITHAW, 0) })?;
                Ok(format!("froze {mount} for {seconds}s"))
            }
            Hit::Tune {
                device,
                knob,
                value,
            } => {
                fs::write(host.sys_at(&format!("block/{device}/queue/{knob}")), value)?;
                Ok(format!("set {knob} of {device} to {value}"))
            }
        }
    }
}
