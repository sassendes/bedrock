use std::collections::HashMap;
use std::fs;
use std::net::Ipv4Addr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::dice::Dice;
use crate::host::Host;

const KERNEL_THREAD: u64 = 0x0020_0000;
const DEEPEST: usize = 32;
const ETHERNET: i64 = 1;
const LOOPBACK: i64 = 772;
const ETHERNET_HEADER: u32 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    File,
    Folder,
    Any,
}

pub fn seconds(dice: &mut Dice) -> u64 {
    dice.between(60, 240)
}

pub fn chance(dice: &mut Dice, percent: u64) -> bool {
    dice.between(0, 99) < percent
}

pub fn one<T: Copy>(dice: &mut Dice, items: &[T]) -> T {
    *dice
        .pick(items)
        .expect("one is only called with a fixed list that is never empty")
}

pub fn pids(host: &Host) -> Vec<u32> {
    let Ok(entries) = fs::read_dir(&host.proc) else {
        return Vec::new();
    };
    let parents: HashMap<u32, u32> = entries
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .filter(|&pid| pid != 1)
        .filter_map(|pid| {
            let (parent, flags) = parent_and_flags(host, pid)?;
            (flags & KERNEL_THREAD == 0).then_some((pid, parent))
        })
        .collect();
    let mut pids: Vec<u32> = parents
        .keys()
        .copied()
        .filter(|&pid| !from_brute_force(&parents, pid, host.own_pid))
        .collect();
    pids.sort_unstable();
    pids
}

fn from_brute_force(parents: &HashMap<u32, u32>, pid: u32, own_pid: u32) -> bool {
    let mut at = pid;
    for _ in 0..parents.len() + 1 {
        if at == own_pid {
            return true;
        }
        match parents.get(&at) {
            Some(&parent) if parent > 1 => at = parent,
            _ => return false,
        }
    }
    false
}

fn parent_and_flags(host: &Host, pid: u32) -> Option<(u32, u64)> {
    let stat = fs::read_to_string(host.proc.join(pid.to_string()).join("stat")).ok()?;
    let after_name = &stat[stat.rfind(')')? + 1..];
    let mut fields = after_name.split_whitespace();
    let parent = fields.nth(1)?.parse().ok()?;
    let flags = fields.nth(4)?.parse().ok()?;
    Some((parent, flags))
}

pub fn is_kernel_thread(host: &Host, pid: u32) -> bool {
    parent_and_flags(host, pid).is_none_or(|(_, flags)| flags & KERNEL_THREAD != 0)
}

pub fn process_name(host: &Host, pid: u32) -> String {
    fs::read_to_string(host.proc.join(pid.to_string()).join("comm"))
        .map(|name| name.trim().to_string())
        .unwrap_or_else(|_| String::from("gone"))
}

pub fn pid(dice: &mut Dice, host: &Host) -> Option<u32> {
    dice.pick(&pids(host)).copied()
}

fn listing(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut list: Vec<PathBuf> = entries.filter_map(|e| Some(e.ok()?.path())).collect();
    list.sort();
    list
}

fn is_real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

pub fn walk(dice: &mut Dice, start: &Path, want: Want) -> Option<PathBuf> {
    let mut here = start.to_path_buf();
    for _ in 0..DEEPEST {
        let mut list = listing(&here);
        if want == Want::Folder {
            list.retain(|path| is_real_folder(path));
        }
        if list.is_empty() {
            return (want != Want::File && here != start).then_some(here);
        }
        let next = dice.pick(&list)?.clone();
        if is_real_folder(&next) {
            if want != Want::File && chance(dice, 30) {
                return Some(next);
            }
            here = next;
            continue;
        }
        return Some(next);
    }
    (want != Want::File && here != start).then_some(here)
}

// own_cgroup is the cgroup2 directory brute-force runs in, read from its own entry. None when it cannot
// be read, so a caller that must avoid it fails closed by treating nothing as known rather than guessing.
pub fn own_cgroup(host: &Host) -> Option<PathBuf> {
    let content = fs::read_to_string(host.proc_at("self/cgroup")).ok()?;
    let path = content
        .lines()
        .find_map(|line| line.strip_prefix("0::"))?
        .trim();
    Some(
        host.sys_at("fs/cgroup")
            .join(path.strip_prefix('/').unwrap_or(path)),
    )
}

pub fn target(dice: &mut Dice, host: &Host, want: Want) -> Option<PathBuf> {
    let folders = host.allowed_folders();
    let files = if want == Want::Folder {
        Vec::new()
    } else {
        host.allowed_files()
    };
    let total = folders.len() + files.len();
    if total == 0 {
        return None;
    }
    let roll = dice.between(0, total as u64 - 1) as usize;
    if roll >= folders.len() {
        return Some(files[roll - folders.len()].clone());
    }
    walk(dice, &folders[roll], want)
}

pub fn writable_files_under(dice: &mut Dice, start: &Path) -> Option<PathBuf> {
    for _ in 0..16 {
        let found = walk(dice, start, Want::File)?;
        let writable = fs::metadata(&found).is_ok_and(|m| m.permissions().mode() & 0o200 != 0);
        if writable {
            return Some(found);
        }
    }
    None
}

pub fn interfaces(host: &Host) -> Vec<String> {
    let mut names: Vec<String> = listing(&host.sys_at("class/net"))
        .iter()
        .filter_map(|p| Some(p.file_name()?.to_str()?.to_string()))
        .collect();
    names.sort();
    names
}

pub fn interface_index(host: &Host, name: &str) -> Option<u32> {
    fs::read_to_string(host.sys_at(&format!("class/net/{name}/ifindex")))
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub fn link_header(host: &Host, name: &str) -> u32 {
    match read_number(&host.sys_at(&format!("class/net/{name}/type"))) {
        Some(ETHERNET | LOOPBACK) | None => ETHERNET_HEADER,
        Some(_) => 0,
    }
}

pub fn block_devices(host: &Host) -> Vec<String> {
    listing(&host.sys_at("block"))
        .iter()
        .filter_map(|p| Some(p.file_name()?.to_str()?.to_string()))
        .filter(|name| !name.starts_with("ram"))
        .collect()
}

pub fn mount_points(host: &Host) -> Vec<String> {
    let Ok(info) = fs::read_to_string(host.proc_at("1/mountinfo")) else {
        return Vec::new();
    };
    info.lines()
        .filter_map(|line| line.split_whitespace().nth(4))
        .map(unescape_octal)
        .filter(|point| point != "/")
        .collect()
}

fn unescape_octal(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 4]
                .iter()
                .all(|b| (b'0'..=b'7').contains(b))
        {
            let value =
                (bytes[i + 1] - b'0') * 64 + (bytes[i + 2] - b'0') * 8 + (bytes[i + 3] - b'0');
            out.push(value);
            i += 4;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn neighbors(host: &Host) -> Vec<(Ipv4Addr, String)> {
    let Ok(table) = fs::read_to_string(host.proc_at("net/arp")) else {
        return Vec::new();
    };
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            Some((fields.first()?.parse().ok()?, fields.get(5)?.to_string()))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub interface: String,
    pub destination: Ipv4Addr,
    pub gateway: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub metric: u32,
}

fn hex_address(field: &str) -> Option<Ipv4Addr> {
    let raw = u32::from_str_radix(field, 16).ok()?;
    Some(Ipv4Addr::from(raw.swap_bytes()))
}

pub fn routes(host: &Host) -> Vec<Route> {
    let Ok(table) = fs::read_to_string(host.proc_at("net/route")) else {
        return Vec::new();
    };
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            Some(Route {
                interface: f.first()?.to_string(),
                destination: hex_address(f.get(1)?)?,
                gateway: hex_address(f.get(2)?)?,
                mask: hex_address(f.get(7)?)?,
                metric: f.get(6)?.parse().ok()?,
            })
        })
        .collect()
}

pub fn modules(host: &Host) -> Vec<String> {
    let Ok(list) = fs::read_to_string(host.proc_at("modules")) else {
        return Vec::new();
    };
    list.lines()
        .filter_map(|line| Some(line.split_whitespace().next()?.to_string()))
        .collect()
}

pub fn swaps(host: &Host) -> Vec<String> {
    let Ok(list) = fs::read_to_string(host.proc_at("swaps")) else {
        return Vec::new();
    };
    list.lines()
        .skip(1)
        .filter_map(|line| Some(line.split_whitespace().next()?.to_string()))
        .collect()
}

pub fn hotplug_cpus(host: &Host) -> Vec<u32> {
    listing(&host.sys_at("devices/system/cpu"))
        .iter()
        .filter(|p| p.join("online").is_file())
        .filter_map(|p| p.file_name()?.to_str()?.strip_prefix("cpu")?.parse().ok())
        .collect()
}

pub fn read_number(path: &Path) -> Option<i64> {
    fs::read_to_string(path)
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}
