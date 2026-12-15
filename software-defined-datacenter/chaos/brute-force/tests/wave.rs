mod common;

use std::fs::{self, OpenOptions};

use brute_force::dice::Dice;
use brute_force::sys;
use brute_force::wave::{Options, Wave};
use common::Scratch;

fn run(s: &Scratch, seed: &str, options: Options) -> Vec<String> {
    let log = s.path.join("wave.log");
    let out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .unwrap();
    let host = s.host();
    let mut dice = Dice::from_hex(seed).unwrap();
    let mut wave = Wave {
        dice: &mut dice,
        host: &host,
        out: &out,
        options,
        seq: 0,
    };
    let children = wave.run().unwrap();
    for child in children {
        unsafe { libc::waitpid(child, std::ptr::null_mut(), 0) };
    }
    sys::wait_all();
    fs::read_to_string(log)
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

#[test]
fn a_wave_aims_logs_and_strikes_every_stomp_in_a_child() {
    let s = Scratch::new("wave");
    for i in 0..10 {
        s.file(&format!("var/lib/f{i}"), "x");
    }
    let seed = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let lines = run(
        &s,
        seed,
        Options {
            waves: Some(1),
            stomps: Some(4),
            only: Some(String::from("rename")),
            gap: (0, 0),
        },
    );
    assert_eq!(lines[0], "event=wave wave=1 stomps=4");
    let aims: Vec<&String> = lines.iter().filter(|l| l.contains("event=aim")).collect();
    let hits: Vec<&String> = lines
        .iter()
        .filter(|l| l.contains("event=hit") || l.contains("event=fail"))
        .collect();
    assert_eq!(aims.len(), 4, "{lines:#?}");
    assert_eq!(hits.len(), 4, "{lines:#?}");
    for seq in 1..=4 {
        let aim = lines
            .iter()
            .position(|l| l.starts_with(&format!("seq={seq} event=aim")))
            .unwrap();
        let hit = lines
            .iter()
            .position(|l| {
                l.starts_with(&format!("seq={seq} event=hit"))
                    || l.starts_with(&format!("seq={seq} event=fail"))
            })
            .unwrap();
        assert!(aim < hit, "seq {seq} landed before it was logged");
    }
}

#[test]
fn the_same_seed_gives_the_same_aims() {
    let seed = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    let mut aims = Vec::new();
    for _ in 0..2 {
        let s = Scratch::new("replay");
        for i in 0..10 {
            s.file(&format!("var/lib/f{i}"), "x");
        }
        let lines = run(
            &s,
            seed,
            Options {
                waves: Some(2),
                stomps: None,
                only: Some(String::from("attributes")),
                gap: (0, 0),
            },
        );
        let root = s.path.display().to_string();
        aims.push(
            lines
                .into_iter()
                .filter(|l| l.contains("event=aim"))
                .map(|l| l.replace(&root, "ROOT"))
                .collect::<Vec<_>>(),
        );
    }
    assert!(!aims[0].is_empty());
    assert_eq!(aims[0], aims[1]);
}

#[test]
fn a_node_with_nothing_to_hit_logs_a_miss() {
    let s = Scratch::new("miss");
    let seed = "00000000000000000000000000000000000000000000000000000000000000aa";
    let lines = run(
        &s,
        seed,
        Options {
            waves: Some(1),
            stomps: Some(1),
            only: Some(String::from("rename")),
            gap: (0, 0),
        },
    );
    assert_eq!(lines[1], "seq=1 event=miss reason=\"nothing to hit\"");
}
