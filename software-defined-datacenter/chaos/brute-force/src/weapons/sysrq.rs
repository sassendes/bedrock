use std::fs;
use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;

const KEYS: &[(char, &str)] = &[
    ('s', "sync"),
    ('u', "remount everything read only"),
    ('f', "oom kill"),
    ('e', "sigterm everything"),
    ('i', "sigkill everything"),
    ('c', "crash"),
    ('b', "reboot"),
    ('w', "dump blocked tasks"),
];

pub struct Sysrq;

pub struct SysrqPlan {
    pub key: char,
    pub meaning: &'static str,
}

impl Weapon for Sysrq {
    fn name(&self) -> &'static str {
        "sysrq"
    }

    fn aim(&self, dice: &mut Dice, _host: &Host) -> Option<Box<dyn Stomp>> {
        let (key, meaning) = pick::one(dice, KEYS);
        Some(Box::new(SysrqPlan { key, meaning }))
    }
}

impl Stomp for SysrqPlan {
    fn fields(&self) -> Fields {
        vec![
            ("write", String::from("/proc/sysrq-trigger")),
            ("key", self.key.to_string()),
            ("meaning", self.meaning.to_string()),
        ]
    }

    fn strike(&self, host: &Host) -> io::Result<String> {
        fs::write(host.proc_at("sysrq-trigger"), self.key.to_string())?;
        Ok(format!("sysrq {} done", self.meaning))
    }
}
