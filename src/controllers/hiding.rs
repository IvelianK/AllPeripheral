// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Hiding the real controller with HidHide, and leaving HidHide as it was whatever happens.
//! On Linux the kernel does it: whoever has the controller open for itself is the only one that hears it.

use super::Found;
use crate::{device::Result, service::Service};
use std::sync::Weak;

/// The part that does not depend on Windows.
#[cfg(any(windows, test))]
mod keeper {
    use crate::{controllers::{bus::{Lists, Mark}, lock}, device::Result};
    use std::sync::Mutex;

    /// HidHide, and where the mark is saved.
    pub trait Desk {
        fn mark(&self) -> Mark;
        fn save(&self, m: &Mark) -> Result<()>;
        fn installed(&self) -> bool;
        /// Reads the lists, lets them be changed and writes them. If `change` fails, it writes nothing.
        fn edit(&self, change: &mut dyn FnMut(&mut Lists, &str) -> Result<()>) -> Result<()>;
    }

    /// What the running emulations keep hidden. Its lock covers everything from reading the mark to saving it:
    /// two controllers at once would otherwise each save theirs over that of the other.
    pub struct Keeper(pub Mutex<Vec<String>>);

    impl Keeper {
        pub fn hide(&self, d: &dyn Desk, paths: &[String]) -> Result<()> {
            let mut now = lock(&self.0);
            tidy(d, &now)?;
            let mut m = d.mark();
            // Saved before touching anything: the program may not live to tell.
            let r = d.edit(&mut |lists, me| {
                lists.hide(&mut m, me, paths)?;
                d.save(&m)
            });
            match r {
                Ok(()) => now.extend(paths.iter().cloned()),
                Err(_) => drop(tidy(d, &now)),
            }
            r
        }

        pub fn show(&self, d: &dyn Desk, paths: &[String]) {
            let mut now = lock(&self.0);
            for p in paths {
                if let Some(i) = now.iter().position(|n| n == p) {
                    now.swap_remove(i);
                }
            }
            // If it fails, the mark stays and it is tried again next time.
            let _ = tidy(d, &now);
        }

        /// If the program ended badly, HidHide still has what it added.
        pub fn recover(&self, d: &dyn Desk) {
            self.show(d, &[]);
        }
    }

    /// Takes out of HidHide what is no longer in use. Only with the lock.
    fn tidy(d: &dyn Desk, now: &[String]) -> Result<()> {
        let mut m = d.mark();
        if m == Mark::default() {
            return Ok(());
        }
        if !d.installed() {
            // It was uninstalled, and its lists with it.
            return d.save(&Mark::default());
        }
        d.edit(&mut |lists, _| {
            lists.show(&mut m, now);
            Ok(())
        })?;
        d.save(&m)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::device::Error;
        use std::{sync::atomic::{AtomicBool, Ordering::SeqCst}, thread, time::Duration};

        #[derive(Default)]
        struct Fake {
            lists: Mutex<Lists>,
            mark: Mutex<Mark>,
            /// The driver takes the first list and refuses the second.
            breaks: AtomicBool,
        }
        impl Desk for Fake {
            fn mark(&self) -> Mark {
                lock(&self.mark).clone()
            }
            fn save(&self, m: &Mark) -> Result<()> {
                thread::sleep(Duration::from_millis(1));
                *lock(&self.mark) = m.clone();
                Ok(())
            }
            fn installed(&self) -> bool {
                true
            }
            fn edit(&self, change: &mut dyn FnMut(&mut Lists, &str) -> Result<()>) -> Result<()> {
                let mut new = lock(&self.lists).clone();
                change(&mut new, "me.exe")?;
                thread::sleep(Duration::from_millis(1));
                if self.breaks.swap(false, SeqCst) {
                    lock(&self.lists).apps = new.apps;
                    return Err(Error::Offline);
                }
                *lock(&self.lists) = new;
                Ok(())
            }
        }

        fn path(i: usize) -> Vec<String> {
            vec![format!("HID\\{i}")]
        }

        #[test]
        fn several_at_once() {
            let start = Lists { devices: vec!["HID\\OTHER".into()], active: true, ..Default::default() };
            let (k, d) = (Keeper(Mutex::default()), Fake { lists: Mutex::new(start.clone()), ..Default::default() });
            thread::scope(|s| {
                for i in 0..4 {
                    let (k, d) = (&k, &d);
                    s.spawn(move || {
                        for _ in 0..15 {
                            k.hide(d, &path(i)).unwrap();
                            // Nobody else has taken it out, nor its mark.
                            assert!(lock(&d.lists).devices.contains(&path(i)[0]) && lock(&d.mark).devices.contains(&path(i)[0]));
                            k.show(d, &path(i));
                        }
                    });
                }
            });
            assert_eq!((d.lists.into_inner().unwrap(), d.mark.into_inner().unwrap()), (start, Mark::default()));
        }

        #[test]
        fn a_failure_undoes_it() {
            let (k, d) = (Keeper(Mutex::default()), Fake::default());
            k.hide(&d, &path(1)).unwrap();
            let one = (d.lists.lock().unwrap().clone(), d.mark());
            d.breaks.store(true, SeqCst);
            assert!(k.hide(&d, &path(2)).is_err());
            assert_eq!((lock(&d.lists).clone(), d.mark(), lock(&k.0).clone()), (one.0, one.1, path(1)));
            // The program dies here, and another one starts.
            Keeper(Mutex::default()).recover(&d);
            assert_eq!((lock(&d.lists).clone(), d.mark()), Default::default());
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::{*, keeper::{Desk, Keeper}};
    use crate::controllers::{bus::{Lists, Mark}, os};
    use std::sync::Mutex;

    static KEEPER: Keeper = Keeper(Mutex::new(vec![]));

    impl Desk for Service {
        fn mark(&self) -> Mark {
            crate::controllers::saved(self).hidden
        }
        fn save(&self, m: &Mark) -> Result<()> {
            self.alter(|c| {
                c.controllers.hidden = m.clone();
                Ok(())
            })
        }
        fn installed(&self) -> bool {
            os::drivers().1
        }
        fn edit(&self, change: &mut dyn FnMut(&mut Lists, &str) -> Result<()>) -> Result<()> {
            os::hidhide(change)
        }
    }

    pub fn recover(s: &Service) {
        KEEPER.recover(s);
    }

    /// Dropping it undoes it.
    pub struct Hidden {
        service: Weak<Service>,
        paths: Vec<String>,
    }

    impl Hidden {
        pub fn new(service: &Weak<Service>, f: &Found) -> Result<Option<Self>> {
            let Some(s) = service.upgrade() else { return Ok(None) };
            let paths = os::hideable(f)?;
            KEEPER.hide(&*s, &paths)?;
            Ok(Some(Hidden { service: service.clone(), paths }))
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            if let Some(s) = self.service.upgrade() {
                KEEPER.show(&*s, &self.paths);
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
