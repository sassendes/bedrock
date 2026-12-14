use std::fs::{self, OpenOptions};
use std::io::{self, Write};

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;

const RESOLVERS: &[&str] = &[
    "nameserver 192.0.2.53\n",
    "",
    "nameserver\n",
    "search .\noptions ndots:15\n",
];
const NAMES: &[&str] = &[
    "localhost",
    "kubernetes.default.svc",
    "registry-1.docker.io",
    "ghcr.io",
    "quay.io",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lie {
    Resolver(&'static str),
    Hosts(String),
}

pub struct Dns;

pub struct DnsPlan {
    pub lie: Lie,
}

impl Weapon for Dns {
    fn name(&self) -> &'static str {
        "dns"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let lie = if pick::chance(dice, 50) {
            Lie::Resolver(pick::one(dice, RESOLVERS))
        } else {
            let hostname =
                fs::read_to_string(host.proc_at("sys/kernel/hostname")).unwrap_or_default();
            let name = if pick::chance(dice, 20) && !hostname.trim().is_empty() {
                hostname.trim().to_string()
            } else {
                pick::one(dice, NAMES).to_string()
            };
            Lie::Hosts(format!("192.0.2.{} {name}\n", dice.between(1, 254)))
        };
        Some(Box::new(DnsPlan { lie }))
    }
}

impl Stomp for DnsPlan {
    fn fields(&self) -> Fields {
        match &self.lie {
            Lie::Resolver(text) => vec![
                ("write", String::from("/etc/resolv.conf")),
                ("content", text.to_string()),
            ],
            Lie::Hosts(line) => vec![
                ("append", String::from("/etc/hosts")),
                ("line", line.trim().to_string()),
            ],
        }
    }

    fn strike(&self, host: &Host) -> io::Result<String> {
        match &self.lie {
            Lie::Resolver(text) => {
                fs::write(host.at("etc/resolv.conf"), text)?;
                Ok(String::from("rewrote resolv.conf"))
            }
            Lie::Hosts(line) => {
                OpenOptions::new()
                    .append(true)
                    .open(host.at("etc/hosts"))?
                    .write_all(line.as_bytes())?;
                Ok(format!("added {} to hosts", line.trim()))
            }
        }
    }
}
