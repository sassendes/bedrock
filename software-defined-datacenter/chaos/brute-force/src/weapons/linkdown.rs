use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

pub struct LinkDown;

pub struct LinkDownPlan {
    pub interface: String,
}

pub fn request(interface: &str) -> io::Result<libc::ifreq> {
    let mut req: libc::ifreq = unsafe { std::mem::zeroed() };
    let bytes = interface.as_bytes();
    if bytes.len() >= req.ifr_name.len() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    for (slot, byte) in req.ifr_name.iter_mut().zip(bytes) {
        *slot = *byte as libc::c_char;
    }
    Ok(req)
}

pub fn control_socket() -> io::Result<std::os::fd::OwnedFd> {
    let fd = sys::check(unsafe {
        libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0)
    })?;
    Ok(unsafe { std::os::fd::FromRawFd::from_raw_fd(fd) })
}

impl Weapon for LinkDown {
    fn name(&self) -> &'static str {
        "linkdown"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let interface = dice.pick(&pick::interfaces(host))?.clone();
        Some(Box::new(LinkDownPlan { interface }))
    }
}

impl Stomp for LinkDownPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("ioctl SIOCSIFFLAGS")),
            ("interface", self.interface.clone()),
            ("flag", String::from("down")),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        use std::os::fd::AsRawFd;
        let socket = control_socket()?;
        let mut req = request(&self.interface)?;
        sys::check(unsafe { libc::ioctl(socket.as_raw_fd(), libc::SIOCGIFFLAGS, &mut req) })?;
        unsafe { req.ifr_ifru.ifru_flags &= !(libc::IFF_UP as libc::c_short) };
        sys::check(unsafe { libc::ioctl(socket.as_raw_fd(), libc::SIOCSIFFLAGS, &req) })?;
        Ok(format!("took {} down", self.interface))
    }
}
