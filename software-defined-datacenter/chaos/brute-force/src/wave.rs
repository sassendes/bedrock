use std::fs::File;
use std::io::{self, Write};

use crate::dice::Dice;
use crate::host::Host;
use crate::line::render;
use crate::sys::{self, Forked};
use crate::weapons::{self, Stomp, Weapon};
use crate::weights;

pub const ALPHA: f64 = 1.2;
pub const REROLLS: usize = 1000;

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub waves: Option<u64>,
    pub stomps: Option<u64>,
    pub only: Option<String>,
    pub gap: (u64, u64),
}

pub struct Wave<'a> {
    pub dice: &'a mut Dice,
    pub host: &'a Host,
    pub out: &'a File,
    pub options: Options,
    pub seq: u64,
}

impl Wave<'_> {
    pub fn run(&mut self) -> io::Result<Vec<libc::pid_t>> {
        let mut children = Vec::new();
        let mut wave = 0;
        loop {
            wave += 1;
            let count = self
                .options
                .stomps
                .unwrap_or_else(|| self.dice.heavy_tail(ALPHA));
            self.emit(&[
                ("event", String::from("wave")),
                ("wave", wave.to_string()),
                ("stomps", count.to_string()),
            ])?;
            for _ in 0..count {
                if let Some(child) = self.stomp(wave)? {
                    children.push(child);
                }
            }
            if self.options.waves.is_some_and(|last| wave >= last) {
                return Ok(children);
            }
            let (low, high) = self.options.gap;
            sys::hold(self.dice.between(low, high));
        }
    }

    fn choose(&mut self) -> Option<(&'static dyn Weapon, Box<dyn Stomp>)> {
        if let Some(name) = &self.options.only {
            let weapon = weapons::named(name)?;
            return (0..REROLLS)
                .find_map(|_| weapon.aim(self.dice, self.host))
                .map(|plan| (weapon, plan));
        }
        let table: Vec<u32> = weapons::ALL.iter().map(|w| weights::of(w.name())).collect();
        for _ in 0..REROLLS {
            let weapon = weapons::ALL[self.dice.weighted(&table)?];
            if let Some(plan) = weapon.aim(self.dice, self.host) {
                return Some((weapon, plan));
            }
        }
        None
    }

    fn stomp(&mut self, wave: u64) -> io::Result<Option<libc::pid_t>> {
        self.seq += 1;
        let seq = self.seq.to_string();
        let Some((weapon, plan)) = self.choose() else {
            self.emit(&[
                ("seq", seq),
                ("event", String::from("miss")),
                ("reason", String::from("nothing to hit")),
            ])?;
            return Ok(None);
        };
        let mut fields = vec![
            ("seq", seq.clone()),
            ("event", String::from("aim")),
            ("wave", wave.to_string()),
            ("weapon", weapon.name().to_string()),
        ];
        fields.extend(plan.fields());
        self.emit(&fields)?;
        match sys::fork() {
            Ok(Forked::Child) => {
                let result = plan.strike(self.host);
                let line = match result {
                    Ok(detail) => vec![
                        ("seq", seq),
                        ("event", String::from("hit")),
                        ("detail", detail),
                    ],
                    Err(error) => vec![
                        ("seq", seq),
                        ("event", String::from("fail")),
                        ("error", error.to_string()),
                    ],
                };
                let _ = self.emit(&line);
                sys::exit_now(0);
            }
            Ok(Forked::Parent(child)) => Ok(Some(child)),
            Err(error) => {
                self.emit(&[
                    ("seq", seq),
                    ("event", String::from("fail")),
                    ("error", format!("fork: {error}")),
                ])?;
                Ok(None)
            }
        }
    }

    fn emit(&self, fields: &[(&str, String)]) -> io::Result<()> {
        let mut out = self.out;
        out.write_all(render(fields).as_bytes())
    }
}
