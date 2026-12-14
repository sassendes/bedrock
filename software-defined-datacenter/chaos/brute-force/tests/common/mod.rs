#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};

use brute_force::dice::Dice;
use brute_force::host::Host;

static NEXT: AtomicU64 = AtomicU64::new(0);

pub struct Scratch {
    pub path: PathBuf,
}

impl Scratch {
    pub fn new(name: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("bf-test-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("make scratch folder");
        Self { path }
    }

    pub fn file(&self, relative: &str, content: &str) -> PathBuf {
        let path = self.path.join(relative);
        fs::create_dir_all(path.parent().expect("files live in a folder")).expect("make parent");
        fs::write(&path, content).expect("write file");
        path
    }

    pub fn folder(&self, relative: &str) -> PathBuf {
        let path = self.path.join(relative);
        fs::create_dir_all(&path).expect("make folder");
        path
    }

    pub fn host(&self) -> Host {
        Host::under(&self.path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn dice() -> Dice {
    Dice::from_kernel().expect("kernel randomness")
}

pub fn root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

pub fn sleeper() -> Child {
    Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("spawn sleep")
}

pub fn state(pid: u32) -> char {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    stat.rfind(')')
        .and_then(|i| stat[i + 1..].trim_start().chars().next())
        .unwrap_or('?')
}

pub fn real_host() -> Host {
    let mut host = Host::node();
    host.root = PathBuf::from("/nonexistent-bf-root");
    host
}

pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}
