use std::fs;
use std::io;

use aya::maps::Array;
use aya::programs::KProbe;
use aya::{Ebpf, Pod, include_bytes_aligned};

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

const KNOBS: &[&str] = &[
    "failslab",
    "fail_page_alloc",
    "fail_futex",
    "fail_make_request",
    "fail_usercopy",
];
const ERRNOS: &[(i64, &str)] = &[
    (libc::ENOMEM as i64, "ENOMEM"),
    (libc::EIO as i64, "EIO"),
    (libc::EINVAL as i64, "EINVAL"),
    (libc::EAGAIN as i64, "EAGAIN"),
    (libc::ENOSPC as i64, "ENOSPC"),
    (libc::EPERM as i64, "EPERM"),
];

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FaultConfig {
    pub percent: u32,
    pub pad: u32,
    pub rc: i64,
}

unsafe impl Pod for FaultConfig {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Override {
        function: String,
        rc: i64,
        said: String,
        percent: u32,
        seconds: u64,
    },
    Knob {
        knob: &'static str,
        probability: u64,
        times: u64,
        device: Option<String>,
    },
}

pub struct KernelFaults;

pub struct KernelFaultsPlan {
    pub fault: Fault,
}

fn injectable(host: &Host) -> Vec<(String, String)> {
    let Ok(list) = fs::read_to_string(host.sys_at("kernel/debug/error_injection/list")) else {
        return Vec::new();
    };
    list.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            Some((parts.next()?.to_string(), parts.next()?.to_string()))
        })
        .collect()
}

fn aim_override(dice: &mut Dice, host: &Host) -> Option<Fault> {
    let functions = injectable(host);
    let (function, kind) = dice.pick(&functions)?.clone();
    let (errno, name) = pick::one(dice, ERRNOS);
    let (rc, said) = match kind.as_str() {
        "TRUE" => (1, String::from("1")),
        "NULL" => (0, String::from("NULL")),
        "ERRNO_NULL" if pick::chance(dice, 50) => (0, String::from("NULL")),
        _ => (-errno, format!("-{name}")),
    };
    Some(Fault::Override {
        function,
        rc,
        said,
        percent: dice.between(1, 100) as u32,
        seconds: pick::seconds(dice),
    })
}

fn aim_knob(dice: &mut Dice, host: &Host) -> Option<Fault> {
    let knobs: Vec<&'static str> = KNOBS
        .iter()
        .copied()
        .filter(|k| host.sys_at(&format!("kernel/debug/{k}")).is_dir())
        .collect();
    let knob = *dice.pick(&knobs)?;
    let device = if knob == "fail_make_request" {
        Some(dice.pick(&pick::block_devices(host))?.clone())
    } else {
        None
    };
    Some(Fault::Knob {
        knob,
        probability: dice.between(1, 100),
        times: dice.between(1, 100_000),
        device,
    })
}

impl Weapon for KernelFaults {
    fn name(&self) -> &'static str {
        "kernelfaults"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let fault = if pick::chance(dice, 60) {
            aim_override(dice, host).or_else(|| aim_knob(dice, host))?
        } else {
            aim_knob(dice, host).or_else(|| aim_override(dice, host))?
        };
        Some(Box::new(KernelFaultsPlan { fault }))
    }
}

impl Stomp for KernelFaultsPlan {
    fn fields(&self) -> Fields {
        match &self.fault {
            Fault::Override {
                function,
                said,
                percent,
                seconds,
                ..
            } => vec![
                ("ebpf", String::from("kprobe bpf_override_return")),
                ("function", function.clone()),
                ("returns", said.clone()),
                ("percent", percent.to_string()),
                ("seconds", seconds.to_string()),
            ],
            Fault::Knob {
                knob,
                probability,
                times,
                device,
            } => {
                let mut fields = vec![
                    ("write", format!("/sys/kernel/debug/{knob}")),
                    ("probability", probability.to_string()),
                    ("times", times.to_string()),
                ];
                if let Some(device) = device {
                    fields.push(("device", device.clone()));
                }
                fields
            }
        }
    }

    fn strike(&self, host: &Host) -> io::Result<String> {
        match &self.fault {
            Fault::Override {
                function,
                rc,
                said,
                percent,
                seconds,
            } => {
                let mut ebpf = Ebpf::load(include_bytes_aligned!(concat!(
                    env!("OUT_DIR"),
                    "/kernelfaults.bpf.o"
                )))
                .map_err(io::Error::other)?;
                let map = ebpf
                    .map_mut("BF_FAULT")
                    .ok_or_else(|| io::Error::other("no BF_FAULT map"))?;
                let mut config: Array<_, FaultConfig> =
                    Array::try_from(map).map_err(io::Error::other)?;
                config
                    .set(
                        0,
                        &FaultConfig {
                            percent: *percent,
                            pad: 0,
                            rc: *rc,
                        },
                        0,
                    )
                    .map_err(io::Error::other)?;
                let program: &mut KProbe = ebpf
                    .program_mut("bf_fault")
                    .ok_or_else(|| io::Error::other("no bf_fault program"))?
                    .try_into()
                    .map_err(io::Error::other)?;
                program.load().map_err(io::Error::other)?;
                program.attach(function, 0).map_err(io::Error::other)?;
                sys::hold(*seconds);
                Ok(format!(
                    "{function} returned {said} {percent}% of the time for {seconds}s"
                ))
            }
            Fault::Knob {
                knob,
                probability,
                times,
                device,
            } => {
                let folder = host.sys_at(&format!("kernel/debug/{knob}"));
                for gentle in ["ignore-gfp-wait", "ignore-gfp-highmem"] {
                    if folder.join(gentle).is_file() {
                        fs::write(folder.join(gentle), "N")?;
                    }
                }
                fs::write(folder.join("verbose"), "0")?;
                fs::write(folder.join("interval"), "1")?;
                fs::write(folder.join("times"), times.to_string())?;
                fs::write(folder.join("probability"), probability.to_string())?;
                if let Some(device) = device {
                    fs::write(host.sys_at(&format!("block/{device}/make-it-fail")), "1")?;
                }
                Ok(format!(
                    "{knob} now fails {probability}% up to {times} times"
                ))
            }
        }
    }
}
