// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Hiding the real controller with HidHide, and leaving HidHide as it was whatever happens.
//! On Linux the kernel does it: whoever has the controller open for itself is the only one that hears it.

use super::Found;
use crate::{device::Result, service::Service};
use std::sync::Weak;

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::controllers::{bus::Mark, lock, os};
    use std::sync::Mutex;

    /// What the running emulations keep hidden.
    static NOW: Mutex<Vec<String>> = Mutex::new(vec![]);

    fn mark(s: &Service) -> Mark {
        let mut m = Mark::default();
        let _ = s.alter(|c| {
            m = c.controllers.hidden.clone();
            Ok(())
        });
        m
    }
    fn save(s: &Service, m: &Mark) -> Result<()> {
        s.alter(|c| {
            c.controllers.hidden = m.clone();
            Ok(())
        })
    }

    /// Takes out of HidHide what is no longer in use.
    fn tidy(s: &Service, now: &[String]) -> Result<()> {
        let mut m = mark(s);
        if m == Mark::default() {
            return Ok(());
        }
        if !os::drivers().1 {
            // It was uninstalled, and its lists with it.
            return save(s, &Mark::default());
        }
        os::hidhide(|lists, _| {
            lists.show(&mut m, now);
            Ok(())
        })?;
        save(s, &m)
    }

    /// If the program ended badly, HidHide still has what it added.
    pub fn recover(s: &Service) {
        let now = lock(&NOW);
        let _ = tidy(s, &now);
    }

    pub struct Hidden {
        service: Weak<Service>,
        paths: Vec<String>,
    }

    impl Hidden {
        pub fn new(service: &Weak<Service>, f: &Found) -> Result<Option<Self>> {
            let Some(s) = service.upgrade() else { return Ok(None) };
            let paths = os::hideable(f)?;
            let mut now = lock(&NOW);
            tidy(&s, &now)?;
            now.extend(paths.iter().cloned());
            drop(now);
            // From here on, dropping it undoes it.
            let hidden = Hidden { service: service.clone(), paths };
            let mut m = mark(&s);
            // Saved before touching anything: the program may not live to tell.
            os::hidhide(|lists, me| {
                lists.hide(&mut m, me, &hidden.paths)?;
                save(&s, &m)
            })?;
            Ok(Some(hidden))
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            let mut now = lock(&NOW);
            now.retain(|p| !self.paths.contains(p));
            if let Some(s) = self.service.upgrade() {
                // If it fails, the mark stays and it is tried again next time.
                let _ = tidy(&s, &now);
            }
        }
    }
}
#[cfg(windows)]
pub use windows::{Hidden, recover};

#[cfg(not(windows))]
pub struct Hidden;
#[cfg(not(windows))]
impl Hidden {
    pub fn new(_: &Weak<Service>, _: &Found) -> Result<Option<Self>> {
        Ok(None)
    }
}
#[cfg(not(windows))]
pub fn recover(_: &Service) {}
