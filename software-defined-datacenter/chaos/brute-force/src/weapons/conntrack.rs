use std::fs;
use std::io;
use std::net::{Ipv4Addr, UdpSocket};
use std::time::{Duration, Instant};

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Jam {
    Shrink(u64),
    Flood {
        targets: Vec<Ipv4Addr>,
        packets: u64,
        seconds: u64,
    },
}

pub struct Conntrack;

pub struct ConntrackPlan {
    pub jam: Jam,
}

impl Weapon for Conntrack {
    fn name(&self) -> &'static str {
        "conntrack"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let can_shrink = host.proc_at("sys/net/netfilter/nf_conntrack_max").is_file();
        let jam = if can_shrink && pick::chance(dice, 50) {
            Jam::Shrink(dice.between(1, 256))
        } else {
            let mut targets: Vec<Ipv4Addr> = pick::neighbors(host)
                .into_iter()
                .map(|(ip, _)| ip)
                .collect();
            if targets.is_empty() {
                targets.push(Ipv4Addr::LOCALHOST);
            }
            Jam::Flood {
                targets,
                packets: dice.between(10_000, 2_000_000),
                seconds: pick::seconds(dice),
            }
        };
        Some(Box::new(ConntrackPlan { jam }))
    }
}

impl Stomp for ConntrackPlan {
    fn fields(&self) -> Fields {
        match &self.jam {
            Jam::Shrink(size) => vec![
                (
                    "write",
                    String::from("/proc/sys/net/netfilter/nf_conntrack_max"),
                ),
                ("value", size.to_string()),
            ],
            Jam::Flood {
                targets,
                packets,
                seconds,
            } => vec![
                ("syscall", String::from("sendto udp")),
                ("targets", targets.len().to_string()),
                ("packets", packets.to_string()),
                ("seconds", seconds.to_string()),
            ],
        }
    }

    fn strike(&self, host: &Host) -> io::Result<String> {
        match &self.jam {
            Jam::Shrink(size) => {
                fs::write(
                    host.proc_at("sys/net/netfilter/nf_conntrack_max"),
                    size.to_string(),
                )?;
                Ok(format!("conntrack now holds {size} connections"))
            }
            Jam::Flood {
                targets,
                packets,
                seconds,
            } => {
                let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
                let end = Instant::now() + Duration::from_secs(*seconds);
                let mut sent: u64 = 0;
                while sent < *packets && Instant::now() < end {
                    let target = targets[(sent % targets.len() as u64) as usize];
                    let port = 1024 + (sent % 64_000) as u16;
                    let _ = socket.send_to(&[0], (target, port));
                    sent += 1;
                }
                Ok(format!(
                    "sent {sent} udp packets to {} targets",
                    targets.len()
                ))
            }
        }
    }
}
