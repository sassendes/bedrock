use std::fs;
use std::io;
use std::path::PathBuf;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick::{self, Want};

const ENDINGS: &[&str] = &["old", "bak", "1", "tmp", "orig", "moved", "x"];

pub struct Rename;

pub struct RenamePlan {
    pub from: PathBuf,
    pub to: PathBuf,
}

impl Weapon for Rename {
    fn name(&self) -> &'static str {
        "rename"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let from = pick::target(dice, host, Want::Any)?;
        let name = from.file_name()?.to_string_lossy().into_owned();
        let to = if pick::chance(dice, 25) {
            let folder = pick::target(dice, host, Want::Folder)?;
            if folder.starts_with(&from) {
                return None;
            }
            folder.join(&name)
        } else {
            from.with_file_name(format!("{name}.{}", pick::one(dice, ENDINGS)))
        };
        if to == from {
            return None;
        }
        Some(Box::new(RenamePlan { from, to }))
    }
}

impl Stomp for RenamePlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("rename")),
            ("from", self.from.display().to_string()),
            ("to", self.to.display().to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        fs::rename(&self.from, &self.to)?;
        Ok(format!(
            "moved {} to {}",
            self.from.display(),
            self.to.display()
        ))
    }
}
