use std::io;
use std::net::Ipv4Addr;
use std::os::fd::AsRawFd;

use super::linkdown::control_socket;
use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick::{self, Route};
use crate::sys;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cut {
    Route(Route),
    Neighbor(Ipv4Addr, String),
}

pub struct Routes;

pub struct RoutesPlan {
    pub cut: Cut,
}

fn address(ip: Ipv4Addr) -> libc::sockaddr {
    let inet = libc::sockaddr_in {
        sin_family: libc::AF_INET as libc::sa_family_t,
        sin_port: 0,
        sin_addr: libc::in_addr {
            s_addr: u32::from_ne_bytes(ip.octets()),
        },
        sin_zero: [0; 8],
    };
    unsafe { std::mem::transmute::<libc::sockaddr_in, libc::sockaddr>(inet) }
}

impl Weapon for Routes {
    fn name(&self) -> &'static str {
        "routes"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let cut = if pick::chance(dice, 50) {
            Cut::Route(dice.pick(&pick::routes(host))?.clone())
        } else {
            let (ip, interface) = dice.pick(&pick::neighbors(host))?.clone();
            Cut::Neighbor(ip, interface)
        };
        Some(Box::new(RoutesPlan { cut }))
    }
}

impl Stomp for RoutesPlan {
    fn fields(&self) -> Fields {
        match &self.cut {
            Cut::Route(route) => vec![
                ("syscall", String::from("ioctl SIOCDELRT")),
                (
                    "destination",
                    format!("{}/{}", route.destination, route.mask),
                ),
                ("gateway", route.gateway.to_string()),
                ("interface", route.interface.clone()),
            ],
            Cut::Neighbor(ip, interface) => vec![
                ("syscall", String::from("ioctl SIOCDARP")),
                ("neighbor", ip.to_string()),
                ("interface", interface.clone()),
            ],
        }
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let socket = control_socket()?;
        match &self.cut {
            Cut::Route(route) => {
                let device = sys::cstr(&route.interface)?;
                let mut entry: libc::rtentry = unsafe { std::mem::zeroed() };
                entry.rt_dst = address(route.destination);
                entry.rt_gateway = address(route.gateway);
                entry.rt_genmask = address(route.mask);
                entry.rt_flags = libc::RTF_UP;
                if !route.gateway.is_unspecified() {
                    entry.rt_flags |= libc::RTF_GATEWAY;
                }
                entry.rt_metric = (route.metric + 1) as libc::c_short;
                entry.rt_dev = device.as_ptr().cast_mut();
                sys::check(unsafe { libc::ioctl(socket.as_raw_fd(), libc::SIOCDELRT, &entry) })?;
                Ok(format!(
                    "deleted the route to {}/{}",
                    route.destination, route.mask
                ))
            }
            Cut::Neighbor(ip, interface) => {
                let mut req: libc::arpreq = unsafe { std::mem::zeroed() };
                req.arp_pa = address(*ip);
                for (slot, byte) in req
                    .arp_dev
                    .iter_mut()
                    .zip(interface.as_bytes().iter().take(15))
                {
                    *slot = *byte as libc::c_char;
                }
                sys::check(unsafe { libc::ioctl(socket.as_raw_fd(), libc::SIOCDARP, &req) })?;
                Ok(format!("forgot the neighbor {ip} on {interface}"))
            }
        }
    }
}
