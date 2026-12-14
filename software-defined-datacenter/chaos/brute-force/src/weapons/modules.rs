use std::io;

use super::{Stomp, Weapon};
use crate::dice::Dice;
use crate::host::Host;
use crate::line::Fields;
use crate::pick;
use crate::sys;

pub struct Modules;

pub struct ModulesPlan {
    pub module: String,
}

impl Weapon for Modules {
    fn name(&self) -> &'static str {
        "modules"
    }

    fn aim(&self, dice: &mut Dice, host: &Host) -> Option<Box<dyn Stomp>> {
        let module = dice.pick(&pick::modules(host))?.clone();
        Some(Box::new(ModulesPlan { module }))
    }
}

impl Stomp for ModulesPlan {
    fn fields(&self) -> Fields {
        vec![
            ("syscall", String::from("delete_module")),
            ("module", self.module.clone()),
        ]
    }

    fn strike(&self, _host: &Host) -> io::Result<String> {
        let name = sys::cstr(&self.module)?;
        sys::check_long(unsafe {
            libc::syscall(libc::SYS_delete_module, name.as_ptr(), libc::O_NONBLOCK)
        })?;
        Ok(format!("unloaded {}", self.module))
    }
}
