use std::io;
use std::net::Ipv4Addr;

use aya::maps::Array;
use aya::programs::links::LinkOrder;
use aya::programs::tc::{self, SchedClassifier, TcAttach, TcAttachType};
use aya::util::KernelVersion;
use aya::{Ebpf, Pod, include_bytes_aligned};

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Mode {
    Drop = 1,
    Corrupt = 2,
    Duplicate = 3,
    Delay = 4,
    Partition = 5,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NetConfig {
    pub mode: u32,
    pub percent: u32,
    pub target: u32,
    pub delay_ms: u32,
    pub offset: u32,
    pub ingress: u32,
    pub header: u32,
    pub pad: u32,
}

unsafe impl Pod for NetConfig {}

pub struct Net;

pub fn tcx() -> bool {
    KernelVersion::current().is_ok_and(|v| v >= KernelVersion::new(6, 6, 0))
}

fn first(direction: TcAttachType) -> TcAttach {
    if tcx() {
        TcAttach::Tcx {
            attach_type: direction,
            order: LinkOrder::first(),
        }
    } else {
        TcAttach::from(direction)
    }
}

pub struct NetPlan {
    pub interface: String,
    pub index: u32,
    pub header: u32,
    pub egress: bool,
    pub mode: Mode,
    pub percent: u32,
    pub target: Option<Ipv4Addr>,
    pub delay_ms: u32,
    pub offset: u32,
    pub seconds: u64,
}

impl Weapon for Net {
    fn name(&self) -> &'static str {
        "net"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let egress = pick::chance(dice, 50);
        let modes: &[Mode] = if egress {
            &[
                Mode::Drop,
                Mode::Corrupt,
                Mode::Duplicate,
                Mode::Delay,
                Mode::Partition,
            ]
        } else {
            &[Mode::Drop, Mode::Corrupt, Mode::Partition]
        };
        let mode = pick::one(dice, modes);
        // A target is reached through one interface. Dropping on any other link, or on lo, drops none
        // of its traffic, so a targeted stomp runs on the interface the neighbor is reached through.
        let (interface, target) = if mode == Mode::Partition || pick::chance(dice, 50) {
            let (ip, device) = dice.pick(&pick::neighbors(host))?.clone();
            (device, Some(ip))
        } else {
            (dice.pick(&pick::interfaces(host))?.clone(), None)
        };
        let index = pick::interface_index(host, &interface)?;
        Some(Box::new(NetPlan {
            header: pick::link_header(host, &interface),
            interface,
            index,
            egress,
            mode,
            percent: dice.between(1, 100) as u32,
            target,
            delay_ms: dice.between(10, 2000) as u32,
            offset: dice.between(0, u64::from(u32::MAX)) as u32,
            seconds: pick::seconds(dice),
        }))
    }
}

impl NetPlan {
    pub fn config(&self) -> NetConfig {
        NetConfig {
            mode: self.mode as u32,
            percent: self.percent,
            target: self.target.map_or(0, |ip| u32::from_ne_bytes(ip.octets())),
            delay_ms: self.delay_ms,
            offset: self.offset,
            ingress: u32::from(!self.egress),
            header: self.header,
            pad: 0,
        }
    }
}

impl Stomp for NetPlan {
    fn fields(&self) -> Fields {
        let mut fields = vec![
            ("ebpf", String::from("tc classifier")),
            ("interface", self.interface.clone()),
            (
                "direction",
                String::from(if self.egress { "egress" } else { "ingress" }),
            ),
            ("mode", format!("{:?}", self.mode).to_lowercase()),
            (
                "target",
                self.target.map_or(String::from("any"), |ip| ip.to_string()),
            ),
            ("seconds", self.seconds.to_string()),
        ];
        match self.mode {
            Mode::Partition => {}
            Mode::Delay => {
                fields.push(("percent", self.percent.to_string()));
                fields.push(("delay_ms", self.delay_ms.to_string()));
            }
            _ => fields.push(("percent", self.percent.to_string())),
        }
        fields
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let mut ebpf = Ebpf::load(include_bytes_aligned!(concat!(
            env!("OUT_DIR"),
            "/net.bpf.o"
        )))
        .map_err(io::Error::other)?;
        let map = ebpf
            .map_mut("BF_CONFIG")
            .ok_or_else(|| io::Error::other("no BF_CONFIG map"))?;
        let mut config: Array<_, NetConfig> = Array::try_from(map).map_err(io::Error::other)?;
        config.set(0, &self.config(), 0).map_err(io::Error::other)?;
        let program: &mut SchedClassifier = ebpf
            .program_mut("bf_net")
            .ok_or_else(|| io::Error::other("no bf_net program"))?
            .try_into()
            .map_err(io::Error::other)?;
        program.load().map_err(io::Error::other)?;
        let direction = if self.egress {
            TcAttachType::Egress
        } else {
            TcAttachType::Ingress
        };
        if program.attach(self.index, first(direction)).is_err() {
            let _ = tc::qdisc_add_clsact(self.index);
            program
                .attach(self.index, first(direction))
                .map_err(io::Error::other)?;
        }
        sys::hold(self.seconds);
        Ok(format!(
            "{:?} on {} for {}s",
            self.mode, self.interface, self.seconds
        )
        .to_lowercase())
    }
}
