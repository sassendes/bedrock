use std::io;

use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;

pub mod attributes;
pub mod cgroup;
pub mod clock;
pub mod conntrack;
pub mod cpu;
pub mod cpuoffline;
pub mod device;
pub mod dns;
pub mod fds;
pub mod file;
pub mod inodes;
pub mod io_load;
pub mod kernelfaults;
pub mod linkdown;
pub mod memory;
pub mod modules;
pub mod mount;
pub mod mtu;
pub mod net;
pub mod oomscore;
pub mod pids;
pub mod ports;
pub mod priority;
pub mod ptrace;
pub mod reboot;
pub mod rename;
pub mod rlimit;
pub mod routes;
pub mod self_harm;
pub mod signal;
pub mod space;
pub mod swap;
pub mod swapoff;
pub mod sysctl;
pub mod sysrq;

pub use attributes::{Attributes, AttributesPlan};
pub use cgroup::{Cgroup, CgroupPlan};
pub use clock::{Clock, ClockPlan};
pub use conntrack::{Conntrack, ConntrackPlan};
pub use cpu::{Cpu, CpuPlan};
pub use cpuoffline::{CpuOffline, CpuOfflinePlan};
pub use device::{Device, DevicePlan};
pub use dns::{Dns, DnsPlan};
pub use fds::{Fds, FdsPlan};
pub use file::{File, FilePlan};
pub use inodes::{Inodes, InodesPlan};
pub use io_load::{Io, IoPlan};
pub use kernelfaults::{KernelFaults, KernelFaultsPlan};
pub use linkdown::{LinkDown, LinkDownPlan};
pub use memory::{Memory, MemoryPlan};
pub use modules::{Modules, ModulesPlan};
pub use mount::{Mount, MountPlan};
pub use mtu::{Mtu, MtuPlan};
pub use net::{Net, NetPlan};
pub use oomscore::{OomScore, OomScorePlan};
pub use pids::{Pids, PidsPlan};
pub use ports::{Ports, PortsPlan};
pub use priority::{Priority, PriorityPlan};
pub use ptrace::{Ptrace, PtracePlan};
pub use reboot::{Reboot, RebootPlan};
pub use rename::{Rename, RenamePlan};
pub use rlimit::{Rlimit, RlimitPlan};
pub use routes::{Routes, RoutesPlan};
pub use self_harm::{SelfHarm, SelfHarmPlan};
pub use signal::{Signal, SignalPlan};
pub use space::{Space, SpacePlan};
pub use swap::{Swap, SwapPlan};
pub use swapoff::{SwapOff, SwapOffPlan};
pub use sysctl::{Sysctl, SysctlPlan};
pub use sysrq::{Sysrq, SysrqPlan};

pub trait Weapon: Sync {
    fn name(&self) -> &'static str;
    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>>;
}

pub trait Stomp {
    fn fields(&self) -> Fields;
    fn strike(&self, host: &Host) -> io::Result<String>;
}

pub static ALL: &[&dyn Weapon] = &[
    &File,
    &Rename,
    &Swap,
    &Attributes,
    &Signal,
    &Mount,
    &Sysctl,
    &Cgroup,
    &KernelFaults,
    &Net,
    &Modules,
    &LinkDown,
    &Mtu,
    &Routes,
    &Dns,
    &Clock,
    &Ptrace,
    &Priority,
    &OomScore,
    &Device,
    &Inodes,
    &Rlimit,
    &Conntrack,
    &CpuOffline,
    &SelfHarm,
    &Cpu,
    &Memory,
    &Io,
    &SwapOff,
    &Pids,
    &Fds,
    &Ports,
    &Space,
    &Reboot,
    &Sysrq,
];

pub fn named(name: &str) -> Option<&'static dyn Weapon> {
    ALL.iter().copied().find(|weapon| weapon.name() == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weights;

    #[test]
    fn there_are_35_weapons_with_unique_names() {
        let mut names: Vec<&str> = ALL.iter().map(|w| w.name()).collect();
        assert_eq!(names.len(), 35);
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 35);
    }

    #[test]
    fn every_weapon_has_a_weight_and_every_weight_has_a_weapon() {
        for weapon in ALL {
            assert!(
                weights::of(weapon.name()) > 0,
                "{} has no weight",
                weapon.name()
            );
        }
        for (name, _) in weights::WEIGHTS {
            assert!(named(name).is_some(), "the weight {name} names no weapon");
        }
        assert_eq!(weights::WEIGHTS.len(), ALL.len());
    }
}
