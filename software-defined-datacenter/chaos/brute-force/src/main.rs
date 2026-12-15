use std::fs::{self, File};
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::process::ExitCode;

use brute_force::dice::Dice;
use brute_force::host::Host;
use brute_force::line::render;
use brute_force::sys;
use brute_force::wave::{Options, Wave};
use brute_force::weapons;

const USAGE: &str = "brute-force [--seed HEX] [--waves N] [--stomps N] [--only WEAPON] [--root PATH] [--gap LOW HIGH] [--stay]";

struct Args {
    seed: Option<String>,
    root: PathBuf,
    stay: bool,
    options: Options,
}

fn number(value: Option<String>, flag: &str) -> Result<u64, String> {
    value
        .ok_or(format!("{flag} needs a value"))?
        .parse()
        .map_err(|_| format!("{flag} needs a number"))
}

fn parse() -> Result<Args, String> {
    let mut args = Args {
        seed: None,
        root: PathBuf::from("/"),
        stay: false,
        options: Options {
            gap: (45, 105),
            ..Options::default()
        },
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--seed" => args.seed = Some(it.next().ok_or("--seed needs a value")?),
            "--waves" => args.options.waves = Some(number(it.next(), "--waves")?),
            "--stomps" => args.options.stomps = Some(number(it.next(), "--stomps")?),
            "--only" => {
                let name = it.next().ok_or("--only needs a weapon")?;
                if weapons::named(&name).is_none() {
                    return Err(format!("no weapon is called {name}"));
                }
                args.options.only = Some(name);
            }
            "--root" => args.root = PathBuf::from(it.next().ok_or("--root needs a path")?),
            "--gap" => {
                let low = number(it.next(), "--gap")?;
                let high = number(it.next(), "--gap")?;
                if low > high {
                    return Err(String::from("--gap needs the low number first"));
                }
                args.options.gap = (low, high);
            }
            "--stay" => args.stay = true,
            "--help" | "-h" => return Err(String::from(USAGE)),
            other => return Err(format!("unknown flag {other}\n{USAGE}")),
        }
    }
    Ok(args)
}

fn join_host() -> io::Result<()> {
    for kind in ["mnt", "cgroup"] {
        let host = fs::read_link(format!("/proc/1/ns/{kind}"))?;
        let mine = fs::read_link(format!("/proc/self/ns/{kind}"))?;
        if host == mine {
            continue;
        }
        let file = File::open(format!("/proc/1/ns/{kind}"))?;
        sys::check(unsafe { libc::setns(std::os::fd::AsRawFd::as_raw_fd(&file), 0) })?;
    }
    std::env::set_current_dir("/")
}

fn mount_debugfs() -> io::Result<()> {
    if fs::read_dir("/sys/kernel/debug").is_ok_and(|mut entries| entries.next().is_some()) {
        return Ok(());
    }
    let kind = sys::cstr("debugfs")?;
    let target = sys::cstr("/sys/kernel/debug")?;
    sys::check(unsafe {
        libc::mount(
            kind.as_ptr(),
            target.as_ptr(),
            kind.as_ptr(),
            0,
            std::ptr::null(),
        )
    })?;
    Ok(())
}

fn main() -> ExitCode {
    let args = match parse() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let out = match io::stdout().as_fd().try_clone_to_owned() {
        Ok(fd) => File::from(fd),
        Err(error) => {
            eprintln!("stdout: {error}");
            return ExitCode::FAILURE;
        }
    };
    if !args.stay {
        for (what, result) in [
            ("joining the host", join_host()),
            ("mounting debugfs", mount_debugfs()),
        ] {
            if let Err(error) = result {
                let line = render(&[
                    ("event", String::from("warn")),
                    ("error", format!("{what}: {error}")),
                ]);
                let _ = (&out).write_all(line.as_bytes());
            }
        }
    }
    let dice = match &args.seed {
        Some(hex) => Dice::from_hex(hex).map_err(|e| e.to_string()),
        None => Dice::from_kernel().map_err(|e| e.to_string()),
    };
    let mut dice = match dice {
        Ok(dice) => dice,
        Err(error) => {
            eprintln!("seed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let host = Host::under(&args.root);
    let hostname = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    let start = render(&[
        ("event", String::from("start")),
        ("seed", dice.hex()),
        ("pid", host.own_pid.to_string()),
        ("node", hostname.trim().to_string()),
    ]);
    if (&out).write_all(start.as_bytes()).is_err() {
        return ExitCode::FAILURE;
    }
    unsafe { libc::signal(libc::SIGCHLD, libc::SIG_IGN) };
    let mut wave = Wave {
        dice: &mut dice,
        host: &host,
        out: &out,
        options: args.options,
        seq: 0,
    };
    match wave.run() {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
