use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys::{self, Forked};

pub struct Cpu;

pub struct CpuPlan {
    pub cores: u64,
    pub seconds: u64,
}

impl Weapon for Cpu {
    fn name(&self) -> &'static str {
        "cpu"
    }

    fn aim(&self, dice: &mut Dice, _host: &Host) -> Option<Box<dyn Stomp>> {
        let cores = dice.between(1, sys::cpus() as u64);
        Some(Box::new(CpuPlan {
            cores,
            seconds: pick::seconds(dice),
        }))
    }
}

impl Stomp for CpuPlan {
    fn fields(&self) -> Fields {
        vec![
            ("burn", String::from("spin")),
            ("cores", self.cores.to_string()),
            ("seconds", self.seconds.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let mut burners = Vec::new();
        for core in 1..self.cores {
            match sys::fork()? {
                Forked::Child => {
                    let _ = sys::pin_to(core as usize);
                    sys::spin(self.seconds);
                    sys::exit_now(0);
                }
                Forked::Parent(burner) => burners.push(burner),
            }
        }
        let _ = sys::pin_to(0);
        sys::spin(self.seconds);
        sys::wait_for(&burners);
        Ok(format!(
            "burned {} cores for {}s",
            burners.len() + 1,
            self.seconds
        ))
    }
}
