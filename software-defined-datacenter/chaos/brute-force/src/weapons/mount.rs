use std::io;
use std::path::PathBuf;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick::{self, Want};
use crate::sys;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Unmount(PathBuf),
    ReadOnly(PathBuf),
    Cover(PathBuf),
}

pub struct Mount;

pub struct MountPlan {
    pub act: Act,
}

impl Weapon for Mount {
    fn name(&self) -> &'static str {
        "mount"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let act = match dice.between(0, 2) {
            0 => Act::Unmount(host.at(dice.pick(&pick::mount_points(host))?)),
            1 => Act::ReadOnly(host.at(dice.pick(&pick::mount_points(host))?)),
            _ => Act::Cover(pick::target(dice, host, Want::Folder)?),
        };
        Some(Box::new(MountPlan { act }))
    }
}

impl Stomp for MountPlan {
    fn fields(&self) -> Fields {
        match &self.act {
            Act::Unmount(point) => vec![
                ("syscall", String::from("umount2 MNT_DETACH")),
                ("mount", point.display().to_string()),
            ],
            Act::ReadOnly(point) => vec![
                (
                    "syscall",
                    String::from("mount MS_REMOUNT MS_BIND MS_RDONLY"),
                ),
                ("mount", point.display().to_string()),
            ],
            Act::Cover(folder) => vec![
                ("syscall", String::from("mount tmpfs")),
                ("folder", folder.display().to_string()),
            ],
        }
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        match &self.act {
            Act::Unmount(point) => {
                let c = sys::cpath(point)?;
                sys::check(unsafe { libc::umount2(c.as_ptr(), libc::MNT_DETACH) })?;
                Ok(format!("unmounted {}", point.display()))
            }
            Act::ReadOnly(point) => {
                let c = sys::cpath(point)?;
                let flags = libc::MS_REMOUNT | libc::MS_BIND | libc::MS_RDONLY;
                sys::check(unsafe {
                    libc::mount(
                        std::ptr::null(),
                        c.as_ptr(),
                        std::ptr::null(),
                        flags,
                        std::ptr::null(),
                    )
                })?;
                Ok(format!("made {} read only", point.display()))
            }
            Act::Cover(folder) => {
                let c = sys::cpath(folder)?;
                let kind = sys::cstr("tmpfs")?;
                sys::check(unsafe {
                    libc::mount(
                        kind.as_ptr(),
                        c.as_ptr(),
                        kind.as_ptr(),
                        0,
                        std::ptr::null(),
                    )
                })?;
                Ok(format!("hid {} under an empty tmpfs", folder.display()))
            }
        }
    }
}
