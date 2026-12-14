use std::fs::{self, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick::{self, Want};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Damage {
    Delete,
    Empty,
    Cut(u64),
    Corrupt(Vec<(u64, u8)>),
    Garbage(Vec<u8>),
}

pub struct File;

pub fn open_in_place(path: &Path, append: bool) -> io::Result<fs::File> {
    let mut options = OpenOptions::new();
    if append {
        options.append(true);
    } else {
        options.write(true);
    }
    options
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
}

pub struct FilePlan {
    pub path: PathBuf,
    pub damage: Damage,
}

impl Weapon for File {
    fn name(&self) -> &'static str {
        "file"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let path = pick::target(dice, host, Want::File)?;
        let size = fs::symlink_metadata(&path).ok()?.len();
        let damage = match dice.between(0, 4) {
            0 => Damage::Delete,
            1 => Damage::Empty,
            2 if size > 0 => Damage::Cut(dice.between(0, size - 1)),
            3 if size > 0 => {
                let count = dice.between(1, 16);
                Damage::Corrupt(
                    (0..count)
                        .map(|_| (dice.between(0, size - 1), dice.between(0, 255) as u8))
                        .collect(),
                )
            }
            _ => Damage::Garbage(
                (0..dice.between(1, 4096))
                    .map(|_| dice.between(0, 255) as u8)
                    .collect(),
            ),
        };
        Some(Box::new(FilePlan { path, damage }))
    }
}

impl Stomp for FilePlan {
    fn fields(&self) -> Fields {
        let mut fields = vec![("path", self.path.display().to_string())];
        match &self.damage {
            Damage::Delete => fields.push(("syscall", String::from("unlink"))),
            Damage::Empty => fields.push(("syscall", String::from("truncate 0"))),
            Damage::Cut(length) => {
                fields.push(("syscall", String::from("truncate")));
                fields.push(("length", length.to_string()));
            }
            Damage::Corrupt(bytes) => {
                fields.push(("syscall", String::from("pwrite")));
                let spots: Vec<String> = bytes
                    .iter()
                    .map(|(at, value)| format!("{at}:{value:02x}"))
                    .collect();
                fields.push(("bytes", spots.join(",")));
            }
            Damage::Garbage(bytes) => {
                fields.push(("syscall", String::from("append")));
                fields.push(("garbage", bytes.len().to_string()));
            }
        }
        fields
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let path = &self.path;
        match &self.damage {
            Damage::Delete => {
                fs::remove_file(path)?;
                Ok(format!("deleted {}", path.display()))
            }
            Damage::Empty => {
                open_in_place(path, false)?.set_len(0)?;
                Ok(format!("emptied {}", path.display()))
            }
            Damage::Cut(length) => {
                open_in_place(path, false)?.set_len(*length)?;
                Ok(format!("cut {} to {length} bytes", path.display()))
            }
            Damage::Corrupt(bytes) => {
                let mut file = open_in_place(path, false)?;
                for (at, value) in bytes {
                    file.seek(SeekFrom::Start(*at))?;
                    file.write_all(&[*value])?;
                }
                file.sync_all()?;
                Ok(format!(
                    "corrupted {} bytes of {}",
                    bytes.len(),
                    path.display()
                ))
            }
            Damage::Garbage(bytes) => {
                let mut file = open_in_place(path, true)?;
                file.write_all(bytes)?;
                file.sync_all()?;
                Ok(format!(
                    "appended {} bytes to {}",
                    bytes.len(),
                    path.display()
                ))
            }
        }
    }
}
