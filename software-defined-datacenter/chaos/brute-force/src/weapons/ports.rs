use std::fs;
use std::io;
use std::net::{Ipv4Addr, TcpListener, UdpSocket};

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Squeeze {
    Hold { count: u64, seconds: u64 },
    Narrow { low: u64, high: u64 },
}

pub struct Ports;

pub struct PortsPlan {
    pub squeeze: Squeeze,
}

impl Weapon for Ports {
    fn name(&self) -> &'static str {
        "ports"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let can_narrow = host.proc_at("sys/net/ipv4/ip_local_port_range").is_file();
        let squeeze = if can_narrow && pick::chance(dice, 50) {
            let low = dice.between(32_768, 60_000);
            Squeeze::Narrow {
                low,
                high: low + dice.between(0, 16),
            }
        } else {
            Squeeze::Hold {
                count: dice.between(1_000, 70_000),
                seconds: pick::seconds(dice),
            }
        };
        Some(Box::new(PortsPlan { squeeze }))
    }
}

impl Stomp for PortsPlan {
    fn fields(&self) -> Fields {
        match &self.squeeze {
            Squeeze::Hold { count, seconds } => vec![
                ("syscall", String::from("bind")),
                ("count", count.to_string()),
                ("seconds", seconds.to_string()),
            ],
            Squeeze::Narrow { low, high } => vec![
                (
                    "write",
                    String::from("/proc/sys/net/ipv4/ip_local_port_range"),
                ),
                ("value", format!("{low} {high}")),
            ],
        }
    }

    fn strike(&self, host: &Host) -> io::Result<String> {
        match &self.squeeze {
            Squeeze::Hold { count, seconds } => {
                let mut limit = libc::rlimit {
                    rlim_cur: 0,
                    rlim_max: 0,
                };
                sys::check(unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) })?;
                limit.rlim_cur = limit.rlim_max;
                let _ = unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) };
                let mut tcp = Vec::new();
                let mut udp = Vec::new();
                while ((tcp.len() + udp.len()) as u64) < *count {
                    let Ok(listener) = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
                        break;
                    };
                    tcp.push(listener);
                    let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
                        break;
                    };
                    udp.push(socket);
                }
                sys::hold(*seconds);
                Ok(format!(
                    "held {} ports for {seconds}s",
                    tcp.len() + udp.len()
                ))
            }
            Squeeze::Narrow { low, high } => {
                fs::write(
                    host.proc_at("sys/net/ipv4/ip_local_port_range"),
                    format!("{low} {high}"),
                )?;
                Ok(format!("ephemeral ports are now {low} to {high}"))
            }
        }
    }
}
