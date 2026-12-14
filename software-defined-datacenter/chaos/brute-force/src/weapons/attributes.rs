use std::fs::{self, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick::{self, Want};
use crate::sys;

const FS_IOC_GETFLAGS: libc::c_ulong = 0x8008_6601;
const FS_IOC_SETFLAGS: libc::c_ulong = 0x4008_6602;
const FS_IMMUTABLE_FL: libc::c_long = 0x10;
const MODES: &[u32] = &[0o000, 0o777, 0o600, 0o444, 0o200, 0o644, 0o711];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Mode(u32),
    Owner(u32, u32),
    Immutable,
}

pub struct Attributes;

pub struct AttributesPlan {
    pub path: PathBuf,
    pub change: Change,
}

impl Weapon for Attributes {
    fn name(&self) -> &'static str {
        "attributes"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let path = pick::target(dice, host, Want::Any)?;
        let link = fs::symlink_metadata(&path).ok()?.file_type().is_symlink();
        let roll = if link { 1 } else { dice.between(0, 2) };
        let change = match roll {
            0 => Change::Mode(pick::one(dice, MODES)),
            1 => {
                let random = dice.between(1, 60000) as u32;
                let id = pick::one(dice, &[0, 65534, 1000, random]);
                Change::Owner(id, pick::one(dice, &[0, 65534, id]))
            }
            _ => Change::Immutable,
        };
        Some(Box::new(AttributesPlan { path, change }))
    }
}

impl Stomp for AttributesPlan {
    fn fields(&self) -> Fields {
        let mut fields = vec![("path", self.path.display().to_string())];
        match self.change {
            Change::Mode(mode) => {
                fields.push(("syscall", String::from("chmod")));
                fields.push(("mode", format!("{mode:03o}")));
            }
            Change::Owner(uid, gid) => {
                fields.push(("syscall", String::from("lchown")));
                fields.push(("owner", format!("{uid}:{gid}")));
            }
            Change::Immutable => {
                fields.push(("syscall", String::from("ioctl FS_IOC_SETFLAGS")));
                fields.push(("flag", String::from("immutable")));
            }
        }
        fields
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let path = &self.path;
        match self.change {
            Change::Mode(mode) => {
                fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
                Ok(format!("{} is now {mode:03o}", path.display()))
            }
            Change::Owner(uid, gid) => {
                std::os::unix::fs::lchown(path, Some(uid), Some(gid))?;
                Ok(format!("{} is now owned by {uid}:{gid}", path.display()))
            }
            Change::Immutable => {
                let file = OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
                    .open(path)?;
                let mut flags: libc::c_long = 0;
                sys::check(unsafe { libc::ioctl(file.as_raw_fd(), FS_IOC_GETFLAGS, &mut flags) })?;
                flags |= FS_IMMUTABLE_FL;
                sys::check(unsafe { libc::ioctl(file.as_raw_fd(), FS_IOC_SETFLAGS, &flags) })?;
                Ok(format!("{} is now immutable", path.display()))
            }
        }
    }
}
