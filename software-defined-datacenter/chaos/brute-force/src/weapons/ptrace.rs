use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

pub struct Ptrace;

pub struct PtracePlan {
    pub pid: u32,
    pub name: String,
    pub seconds: u64,
}

impl Weapon for Ptrace {
    fn name(&self) -> &'static str {
        "ptrace"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let pid = pick::pid(dice, host)?;
        let seconds = pick::seconds(dice);
        Some(Box::new(PtracePlan {
            pid,
            name: pick::process_name(host, pid),
            seconds,
        }))
    }
}

impl Stomp for PtracePlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("ptrace")),
            ("request", String::from("PTRACE_SEIZE PTRACE_INTERRUPT")),
            ("pid", self.pid.to_string()),
            ("process", self.name.clone()),
            ("seconds", self.seconds.to_string()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let null = std::ptr::null_mut::<libc::c_void>();
        let threads = sys::thread_ids(self.pid);
        let mut frozen = 0;
        for (i, &tid) in threads.iter().enumerate() {
            let seized =
                sys::check_long(unsafe { libc::ptrace(libc::PTRACE_SEIZE, tid, null, null) });
            if i == 0 {
                seized?;
            } else if seized.is_err() {
                continue;
            }
            let _ =
                sys::check_long(unsafe { libc::ptrace(libc::PTRACE_INTERRUPT, tid, null, null) });
            frozen += 1;
        }
        sys::hold(self.seconds);
        Ok(format!(
            "froze {frozen} thread(s) of {} for {}s",
            self.pid, self.seconds
        ))
    }
}
