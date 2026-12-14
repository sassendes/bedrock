use std::fs;
use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;

pub struct OomScore;

pub struct OomScorePlan {
    pub pid: u32,
    pub name: String,
    pub score: i64,
}

impl Weapon for OomScore {
    fn name(&self) -> &'static str {
        "oomscore"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let pid = pick::pid(dice, host)?;
        let score = if pick::chance(dice, 70) {
            1000
        } else {
            dice.between(0, 2000) as i64 - 1000
        };
        Some(Box::new(OomScorePlan {
            pid,
            name: pick::process_name(host, pid),
            score,
        }))
    }
}

impl Stomp for OomScorePlan {
    fn fields(&self) -> Fields {
        vec![
            ("write", format!("/proc/{}/oom_score_adj", self.pid)),
            ("process", self.name.clone()),
            ("score", self.score.to_string()),
        ]
    }

    fn strike(&self, host: &Host) -> io::Result<String> {
        fs::write(
            host.proc_at(&format!("{}/oom_score_adj", self.pid)),
            self.score.to_string(),
        )?;
        Ok(format!("{} now has oom score {}", self.pid, self.score))
    }
}
