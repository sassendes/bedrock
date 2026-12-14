use std::io;
use std::os::fd::AsRawFd;

use super::linkdown::{control_socket, request};
use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

pub struct Mtu;

pub struct MtuPlan {
    pub interface: String,
    pub mtu: i32,
}

impl Weapon for Mtu {
    fn name(&self) -> &'static str {
        "mtu"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let interface = dice.pick(&pick::interfaces(host))?.clone();
        let current = pick::read_number(&host.sys_at(&format!("class/net/{interface}/mtu")))
            .unwrap_or(1500) as i32;
        let mtu = pick::one(
            dice,
            &[
                68,
                576,
                1280,
                1400,
                1450,
                1500,
                9000,
                current - 1,
                current - 80,
            ],
        )
        .max(68);
        Some(Box::new(MtuPlan { interface, mtu }))
    }
}

impl Stomp for MtuPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("ioctl SIOCSIFMTU")),
            ("interface", self.interface.clone()),
            ("mtu", self.mtu.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let socket = control_socket()?;
        let mut req = request(&self.interface)?;
        req.ifr_ifru.ifru_mtu = self.mtu;
        sys::check(unsafe { libc::ioctl(socket.as_raw_fd(), libc::SIOCSIFMTU, &req) })?;
        Ok(format!("{} now has mtu {}", self.interface, self.mtu))
    }
}
