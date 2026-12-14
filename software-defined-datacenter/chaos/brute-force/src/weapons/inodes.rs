use std::fs::OpenOptions;
use std::io;
use std::path::PathBuf;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick::{self, Want};

pub struct Inodes;

pub struct InodesPlan {
    pub folder: PathBuf,
    pub count: u64,
    pub tag: u64,
}

impl Weapon for Inodes {
    fn name(&self) -> &'static str {
        "inodes"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let folder = pick::target(dice, host, Want::Folder)?;
        Some(Box::new(InodesPlan {
            folder,
            count: dice.between(1_000, 2_000_000),
            tag: dice.roll(),
        }))
    }
}

impl Stomp for InodesPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("creat")),
            ("folder", self.folder.display().to_string()),
            ("count", self.count.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let mut made = 0;
        for n in 0..self.count {
            let path = self.folder.join(format!(".bf-{:016x}-{n}", self.tag));
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(_) => made += 1,
                Err(error) if made == 0 => return Err(error),
                Err(error) => {
                    return Ok(format!(
                        "made {made} empty files in {} until {error}",
                        self.folder.display()
                    ));
                }
            }
        }
        Ok(format!(
            "made {made} empty files in {}",
            self.folder.display()
        ))
    }
}
