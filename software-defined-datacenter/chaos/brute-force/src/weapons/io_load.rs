use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick::{self, Want};

pub struct Io;

pub struct IoPlan {
    pub folder: PathBuf,
    pub chunk_kb: u64,
    pub seconds: u64,
    pub tag: u64,
}

impl Weapon for Io {
    fn name(&self) -> &'static str {
        "io"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let folder = pick::target(dice, host, Want::Folder)?;
        Some(Box::new(IoPlan {
            folder,
            chunk_kb: dice.between(4, 4096),
            seconds: pick::seconds(dice),
            tag: dice.roll(),
        }))
    }
}

impl Stomp for IoPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("write fsync")),
            ("folder", self.folder.display().to_string()),
            ("chunk_kb", self.chunk_kb.to_string()),
            ("seconds", self.seconds.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let path = self.folder.join(format!(".bf-io-{:016x}", self.tag));
        let chunk = vec![0x5a_u8; (self.chunk_kb * 1024) as usize];
        let end = Instant::now() + Duration::from_secs(self.seconds);
        let mut written: u64 = 0;
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)?;
        while Instant::now() < end {
            file.write_all(&chunk)?;
            file.sync_data()?;
            written += chunk.len() as u64;
            if written > 1 << 30 {
                file.set_len(0)?;
                written = 0;
            }
        }
        drop(file);
        let _ = fs::remove_file(&path);
        Ok(format!(
            "hammered {} for {}s",
            self.folder.display(),
            self.seconds
        ))
    }
}
