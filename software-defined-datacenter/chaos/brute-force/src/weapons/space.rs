use std::fs::OpenOptions;
use std::io;
use std::os::fd::AsRawFd;
use std::path::PathBuf;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick::{self, Want};
use crate::sys;

pub struct Space;

pub struct SpacePlan {
    pub folder: PathBuf,
    pub percent: u64,
    pub tag: u64,
}

pub fn free_bytes(path: &std::path::Path) -> io::Result<u64> {
    let c = sys::cpath(path)?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    sys::check(unsafe { libc::statvfs(c.as_ptr(), &mut stat) })?;
    Ok(stat.f_bavail * stat.f_frsize)
}

impl Weapon for Space {
    fn name(&self) -> &'static str {
        "space"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let folder = pick::target(dice, host, Want::Folder)?;
        Some(Box::new(SpacePlan {
            folder,
            percent: dice.between(80, 100),
            tag: dice.roll(),
        }))
    }
}

impl SpacePlan {
    pub fn file(&self) -> PathBuf {
        self.folder.join(format!(".bf-fill-{:016x}", self.tag))
    }
}

impl Stomp for SpacePlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("fallocate")),
            ("file", self.file().display().to_string()),
            ("percent_of_free", self.percent.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let size = free_bytes(&self.folder)? / 100 * self.percent;
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.file())?;
        sys::check(unsafe { libc::fallocate(file.as_raw_fd(), 0, 0, size as libc::off_t) })?;
        Ok(format!(
            "filled {} bytes in {}",
            size,
            self.folder.display()
        ))
    }
}
