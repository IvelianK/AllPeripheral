// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The thread that reads a controller: while its page looks at it, or while its emulation is on. Otherwise there is none.

use super::{Found, Source, Where, hiding::Hidden, lock, open, os, pads::Input, scan, shape::{Action, Profile, Target}};
use crate::{device::{Error, Result, color}, macros::Event, service::Service};
use serde::Serialize;
use std::{collections::BTreeMap, sync::{Arc, Mutex, Weak, mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel}}, thread::{self, JoinHandle}, time::{Duration, Instant}};

/// The page asks every so often. When it stops asking, the reading ends.
const LEASE: Duration = Duration::from_secs(3);
/// XInput slots of the virtual controllers of this program.
pub static OWN: Mutex<Vec<u32>> = Mutex::new(vec![]);

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// It is not connected, or does not answer.
    #[default]
    Waiting,
    On,
    /// It has given up, and `error` says why.
    Failed,
}

#[derive(Clone, Default, Debug)]
pub struct Live {
    pub stage: Stage,
    pub error: Option<String>,
    pub input: Input,
    /// Reports per second, counted.
    pub rate: u32,
}

pub struct Run {
    stop: Option<Sender<()>>,
    join: Option<JoinHandle<()>>,
    pub live: Arc<Mutex<Live>>,
    /// Only while the page looks.
    lease: Option<Arc<Mutex<Instant>>>,
}

impl Run {
    /// With a profile, it emulates. Without one, it only reads.
    pub fn start(s: &Arc<Service>, key: &str, profile: Option<Profile>) -> Self {
        let (stop, rx) = channel();
        let live = Arc::new(Mutex::new(Live::default()));
        let lease = profile.is_none().then(|| Arc::new(Mutex::new(Instant::now())));
        let work = Work { key: key.into(), profile, live: live.clone(), lease: lease.clone(), stop: rx, service: Arc::downgrade(s), front: |s| s.upgrade().is_none_or(|s| s.in_front()) };
        Run { stop: Some(stop), join: Some(thread::spawn(move || work.run())), live, lease }
    }

    /// Goes on for a while longer. False if it is over.
    pub fn renew(&self) -> bool {
        if let Some(l) = &self.lease {
            *lock(l) = Instant::now();
        }
        self.join.as_ref().is_some_and(|j| !j.is_finished())
    }

    pub fn emulates(&self) -> bool {
        self.lease.is_none()
    }

    pub fn tell(&mut self) {
        self.stop = None;
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.tell();
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

enum End {
    Stop,
    /// It was unplugged or turned off.
    Gone(Option<Error>),
    /// Another user took over the computer. This session lets go of everything and waits to be back.
    Away,
    Failed(Error),
}

struct Work {
    key: String,
    profile: Option<Profile>,
    live: Arc<Mutex<Live>>,
    lease: Option<Arc<Mutex<Instant>>>,
    stop: Receiver<()>,
    service: Weak<Service>,
    /// Whether this user is the one in front of the computer.
    front: fn(&Weak<Service>) -> bool,
}

impl Work {
    fn over(&self) -> bool {
        self.stop.try_recv() == Err(TryRecvError::Disconnected) || self.lease.as_ref().is_some_and(|l| lock(l).elapsed() > LEASE)
    }

    fn run(self) {
        let mut seen = 0;
        // Right after plugging it in it may not answer yet: it is tried a few more times.
        let mut tries = 0;
        while !self.over() {
            let front = (self.front)(&self.service);
            if !front || os::changed(&mut seen) {
                tries = 5;
            }
            if front && tries > 0 {
                tries -= 1;
                if let Some(f) = scan().into_iter().find(|f| f.key == self.key) {
                    let start = Instant::now();
                    let end = self.session(&f);
                    // It worked: after a suspend it can come back with the same list of devices as before.
                    if start.elapsed() > Duration::from_secs(10) {
                        tries = 5;
                    }
                    let mut live = lock(&self.live);
                    *live = Live::default();
                    match end {
                        End::Stop => return,
                        End::Away => {}
                        End::Gone(e) => live.error = e.map(|e| e.to_string()),
                        End::Failed(e) => {
                            (live.stage, live.error) = (Stage::Failed, Some(e.to_string()));
                            return;
                        }
                    }
                }
            }
            if !matches!(self.stop.recv_timeout(Duration::from_secs(1)), Err(RecvTimeoutError::Timeout)) {
                return;
            }
        }
    }

    fn session(&self, f: &Found) -> End {
        let profile = self.profile.as_ref();
        let hide = profile.is_some_and(|p| p.hide && p.target != Target::Keys);
        let mut source = match open(f, hide) {
            Ok(s) => s,
            Err(e @ Error::Busy(_)) => return End::Failed(e),
            Err(e) => return End::Gone(Some(e)),
        };
        // In this order: when it ends, the virtual one goes first and only then the real one is shown again.
        let mut out = match profile.map(|p| Output::new(self, f, p, hide)) {
            None => None,
            Some(Ok(o)) => Some(o),
            Some(Err(e)) => return End::Failed(e),
        };
        if let Some(p) = profile.filter(|p| p.light.is_some() || p.player > 0) {
            let color = p.light.as_ref().and_then(|c| color(&c.as_str().into()).ok());
            // On Linux the controller is read by another way, which has no lights. It may have none at all.
            if source.light(color, p.player).is_err()
                && !matches!(f.at, Where::Hid(_))
                && let Some(proto) = super::pads::proto(f.vid, f.pid)
            {
                let _ = super::open_hid(f, proto).and_then(|mut h| h.light(color, p.player));
            }
        }
        lock(&self.live).stage = Stage::On;
        let end = self.pass(&mut *source, &mut out);
        if out.is_some() {
            let _ = source.rumble(0, 0);
        }
        end
    }

    fn pass(&self, source: &mut dyn Source, out: &mut Option<Output>) -> End {
        let (mut count, mut from) = (0, Instant::now());
        loop {
            if self.over() {
                return End::Stop;
            }
            match source.read(50) {
                Ok(Some(i)) => {
                    count += 1;
                    let mut live = lock(&self.live);
                    let battery = i.battery.or(live.input.battery);
                    live.input = Input { battery, ..i };
                    drop(live);
                    if let Some(Err(e)) = out.as_mut().map(|o| o.give(&i)) {
                        return End::Failed(e);
                    }
                    if let Some(told) = out.as_mut().and_then(|o| o.typing.as_mut()?.told.take()) {
                        lock(&self.live).error = told.err().map(|e| e.to_string());
                    }
                }
                Ok(None) => {}
                Err(_) => return End::Gone(None),
            }
            if let Some(o) = out {
                o.retry();
                if let Some([strong, weak]) = o.rumble() {
                    // It may not vibrate. If it is gone, reading says so.
                    let _ = source.rumble(strong, weak);
                }
            }
            if from.elapsed() >= Duration::from_secs(1) {
                if !(self.front)(&self.service) {
                    return End::Away;
                }
                if let Some(Err(e)) = out.as_mut().map(|o| o.place(&mut lock(&OWN))) {
                    return End::Failed(e);
                }
                lock(&self.live).rate = (count as f32 / from.elapsed().as_secs_f32()).round() as u32;
                (count, from) = (0, Instant::now());
            }
        }
    }
}

/// Everything the emulation holds. Dropping it lets go of it all.
struct Output<'a> {
    profile: &'a Profile,
    typing: Option<Typing>,
    pad: Option<os::Virtual>,
    slot: Option<u32>,
    /// That of the controller it reads.
    real: Option<u32>,
    _hidden: Option<Hidden>,
}

impl<'a> Output<'a> {
    fn new(w: &Work, f: &Found, profile: &'a Profile, hide: bool) -> Result<Self> {
        let hidden = if hide { Hidden::new(&w.service, f)? } else { None };
        // Nobody looks for controllers until this one is known to be ours.
        let mut own = lock(&OWN);
        let pad = match profile.target {
            Target::Keys => None,
            t => Some(os::Virtual::new(t == Target::Xbox)?),
        };
        // From here on, `drop` takes it out of `OWN`.
        let real = if let Where::XInput(n) = f.at { Some(n) } else { None };
        let mut out = Output { profile, typing: None, pad, slot: None, real, _hidden: hidden };
        let placed = out.place(&mut own);
        drop(own);
        placed?;
        out.typing = if profile.types() { Some(Typing::new(w, profile)?) } else { None };
        Ok(out)
    }

    /// The slot may take a while, and until it is known the virtual one passes for another real one.
    fn place(&mut self, own: &mut Vec<u32>) -> Result<()> {
        if self.slot.is_some() {
            return Ok(());
        }
        self.slot = self.pad.as_ref().and_then(|p| p.slot());
        own.extend(self.slot);
        if self.slot.is_some() && self.slot == self.real {
            return Err(Error::Busy("Windows gave the virtual controller the place of the real one. Unplug it, plug it in and try again".into()));
        }
        Ok(())
    }

    fn give(&mut self, i: &Input) -> Result<()> {
        let (pad, others) = self.profile.apply(&i.pad);
        if let Some(t) = &mut self.typing {
            t.hold(others);
        }
        self.pad.as_mut().map_or(Ok(()), |p| p.send(&pad, false))
    }

    fn retry(&mut self) {
        if let Some(t) = &mut self.typing {
            t.stuck.retain(|e| !t.keys.send(e));
        }
    }

    fn rumble(&mut self) -> Option<[u8; 2]> {
        let k = self.profile.rumble as u16;
        self.pad.as_mut()?.rumble().map(|m| m.map(|v| (v as u16 * k / 100) as u8))
    }
}

impl Drop for Output<'_> {
    fn drop(&mut self) {
        self.pad = None;
        lock(&OWN).retain(|s| Some(*s) != self.slot);
    }
}

/// First what is let go: another button may press the same key at the same time.
fn changes(before: u32, now: u32, map: &[(u32, Action)]) -> impl Iterator<Item = &(u32, Action)> {
    [before & !now, now & !before].into_iter().flat_map(move |some| map.iter().filter(move |(bit, _)| some & bit != 0))
}

/// Releases that were left to do when another user took over. The next one does them.
static OWED: Mutex<Vec<Event>> = Mutex::new(vec![]);

/// The buttons that are keys, mouse buttons or macros.
struct Typing {
    keys: os::Keys,
    /// Bit of each button, what it does, and the action.
    map: Vec<(u32, Action)>,
    held: u32,
    /// Releases that did not get through, because of the lock screen.
    stuck: Vec<Event>,
    /// It launches the software macros, which only it knows whether they are on.
    service: Weak<Service>,
    /// How the last macro went.
    told: Option<Result<()>>,
}

impl Typing {
    fn new(w: &Work, p: &Profile) -> Result<Self> {
        let map: Vec<_> = p.map.iter().filter(|(_, a)| !matches!(a, Action::Nothing | Action::Button { .. })).filter_map(|(b, a)| Some((super::pads::bit(b)?, a.clone()))).collect();
        Ok(Typing { keys: os::Keys::new()?, map, held: 0, stuck: std::mem::take(&mut lock(&OWED)), service: w.service.clone(), told: None })
    }

    fn hold(&mut self, now: u32) {
        let (before, map) = (std::mem::replace(&mut self.held, now), std::mem::take(&mut self.map));
        for (bit, action) in changes(before, now, &map) {
            // Another button may be holding the same key.
            let shared = map.iter().any(|(b, a)| b != bit && a == action && before & now & b != 0);
            match (action, now & bit != 0) {
                (Action::Key { .. } | Action::Mouse { .. }, _) if shared => {}
                (Action::Key { key }, true) => self.press(Event::Down { key: *key }),
                (Action::Key { key }, false) => self.release(Event::Up { key: *key }),
                (Action::Mouse { button }, true) => self.press(Event::Press { button: *button }),
                (Action::Mouse { button }, false) => self.release(Event::Release { button: *button }),
                (Action::Wheel { up }, true) => self.press(Event::Wheel { up: *up }),
                (Action::Macro { id }, true) => self.told = self.service.upgrade().map(|s| s.launch(*id).map(drop)),
                _ => {}
            }
        }
        self.map = map;
    }

    fn press(&mut self, e: Event) {
        let _ = self.keys.send(&e);
    }

    fn release(&mut self, e: Event) {
        if !self.keys.send(&e) {
            self.stuck.push(e);
        }
    }
}

impl Drop for Typing {
    fn drop(&mut self) {
        self.hold(0);
        for _ in 0..4 {
            self.stuck.retain(|e| !self.keys.send(e));
            if self.stuck.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(250));
        }
        lock(&OWED).append(&mut self.stuck);
    }
}

/// Those that are on, by the key of the controller. None while the section is off.
pub type Runs = Mutex<Option<BTreeMap<String, Run>>>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{controllers::pads::Pad, device::Error};

    /// Presses more buttons every time, and is unplugged at the end.
    struct Fake(u32);
    impl Source for Fake {
        fn read(&mut self, _: i32) -> Result<Option<Input>> {
            self.0 += 1;
            match self.0 {
                1..=3 => Ok(Some(Input { pad: Pad { buttons: self.0, ..Default::default() }, battery: (self.0 == 1).then_some((50, false)), ..Default::default() })),
                4 => Ok(None),
                _ => Err(Error::Offline),
            }
        }
        fn rumble(&mut self, _: u8, _: u8) -> Result<()> {
            Ok(())
        }
    }

    fn work(lease: Option<Instant>) -> (Sender<()>, Work) {
        let (tx, stop) = channel();
        (tx, Work { key: "1234-0001".into(), profile: None, live: Default::default(), lease: lease.map(|l| Arc::new(Mutex::new(l))), stop, service: Weak::new(), front: |_| true })
    }

    #[test]
    fn reads_until_it_goes() {
        let (tx, w) = work(None);
        assert!(matches!(w.pass(&mut Fake(0), &mut None), End::Gone(None)));
        let live = lock(&w.live).clone();
        assert_eq!((live.input.pad.buttons, live.input.battery), (3, Some((50, false))), "the battery is kept when a report does not bring it");
        drop(tx);
        assert!(matches!(w.pass(&mut Fake(0), &mut None), End::Stop));
        w.run();
    }

    /// At rest, but there.
    struct Still;
    impl Source for Still {
        fn read(&mut self, ms: i32) -> Result<Option<Input>> {
            thread::sleep(Duration::from_millis(ms as u64));
            Ok(None)
        }
        fn rumble(&mut self, _: u8, _: u8) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn lets_go_before_pressing() {
        let map = [(1, Action::Key { key: 4 }), (2, Action::Key { key: 4 }), (4, Action::Key { key: 5 })];
        assert_eq!(changes(0b110, 0b101, &map).map(|(bit, _)| *bit).collect::<Vec<_>>(), [2, 1]);
    }

    #[test]
    fn another_user_takes_over() {
        let (tx, w) = work(None);
        let w = Work { front: |_| false, ..w };
        assert!(matches!(w.pass(&mut Still, &mut None), End::Away));
        // And it goes on waiting, without looking for the controller, until it is told to stop.
        let live = w.live.clone();
        let t = thread::spawn(move || w.run());
        thread::sleep(Duration::from_millis(100));
        assert!(!t.is_finished() && lock(&live).stage == Stage::Waiting);
        drop(tx);
        t.join().unwrap();
    }

    #[test]
    fn nobody_looks() {
        let Some(old) = Instant::now().checked_sub(LEASE * 2) else { return };
        let (_tx, w) = work(Some(old));
        assert!(w.over());
        w.run();
    }
}
