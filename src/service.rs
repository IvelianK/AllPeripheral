// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! One thread per physical connection. Applies the saved settings on connect and serves the interface's requests.

use crate::{actions, cameras, controllers, device::*, hotplug, parts::{self, Parts}, simple, soft::{self, Runner, Soft}, sound, store::{Aside, Ui, Config, Saved, Store}};
use hidapi::DeviceInfo;
pub use control::{Click, Item, Line, Note, Section};
pub use save::Report;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, sync::{Arc, Mutex, MutexGuard, mpsc::{Receiver, RecvTimeoutError, Sender, channel}}, thread, time::{Duration, Instant, SystemTime}};

mod control;
mod extras;
mod save;
mod turn;
mod unusable;

#[derive(Serialize, Clone, Default)]
pub struct View {
    pub name: String,
    pub category: &'static str,
    pub verified: bool,
    pub settings: Vec<Setting>,
    /// Onboard profiles of the device that can be saved to.
    pub slots: u8,
    /// Profiles saved on this computer, and whether they match the current state.
    pub profiles: BTreeMap<String, bool>,
    /// Equalizer curves saved on this computer.
    pub curves: BTreeMap<String, Vec<f64>>,
    /// Changes that can be undone, the last one first.
    pub steps: Vec<extras::Step>,
    /// Settings the device does not let us read: their value is the last one sent, or none.
    pub unread: Vec<&'static str>,
    /// The last failure, if anything failed.
    pub error: Option<String>,
    /// Its keys, if all they can do is launch what this program does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch: Option<Setting>,
    /// What was chosen and is not saved, or not everywhere.
    pub missed: Vec<save::Miss>,
    #[serde(skip)]
    link: String,
    /// It did not answer last time: the saved settings are not applied.
    #[serde(skip)]
    offline: bool,
    /// Its handle failed: it was unplugged and plugged back in, or reset.
    #[serde(skip)]
    broken: bool,
    /// Since it was read, only its battery has been asked for.
    #[serde(skip)]
    partial: bool,
}

enum Job {
    Set { device: String, id: String, value: Value, reply: Sender<Result<()>> },
    /// Changes a setting from the value it has.
    Turn { device: String, id: String, how: actions::How, reply: Sender<Result<()>> },
    Reset { device: String, reply: Sender<Result<()>> },
    Profile { device: String, op: ProfileOp, reply: Sender<Result<()>> },
    Undo { device: String, reply: Sender<Result<()>> },
    Save { device: String, reply: Sender<Result<save::Report>> },
    /// Turns the lights off, or brings them back.
    Dark(bool),
    Refresh,
    /// The same, if only the battery matters.
    Battery,
    /// Reads again and applies the saved settings, after an import.
    Apply,
    Gone,
    /// Opens them again, whatever went wrong.
    Retry,
    Stop { reply: Sender<()> },
}

/// The USB numbers of a connection and why it did not open, if so.
type Plug = ((u16, u16), Option<unusable::Why>);

pub enum ProfileOp {
    /// Saves the current state under that name.
    Save(String),
    Load(String),
    Delete(String),
    /// Copies the current state to an onboard profile of the device.
    Store(u8),
}

const MAX_PROFILES: usize = 50;
/// Each exchange with a device has its own limit. Some take most of a second per key, and giving up halfway would repeat the order.
const PATIENCE: Duration = Duration::from_secs(120);

pub struct Service {
    store: Mutex<Store>,
    views: Mutex<BTreeMap<String, View>>,
    links: Mutex<HashMap<String, Sender<Job>>>,
    /// The running software macros, if enabled, or why they are not.
    runner: Mutex<Option<Result<Runner>>>,
    /// What is plugged in, and the connections of the drivers with the ones that did not open.
    plugged: Mutex<(Vec<simple::Seen>, BTreeMap<String, Plug>)>,
    /// Asks for another look at what is plugged in.
    again: Mutex<Option<Sender<()>>>,
    /// Whether this user is the one in front of the computer.
    here: fn() -> bool,
    control: control::Control,
    past: Mutex<HashMap<String, Vec<extras::Past>>>,
    misses: Mutex<HashMap<String, Vec<save::Miss>>>,
    /// Why the settings file could not be written the last time.
    disk: Mutex<Option<save::Cause>>,
    pub parts: Parts,
    /// Held while the preferences change.
    turn: Mutex<()>,
}

/// A panic on another thread must not bring the service down: each lock protects data that stays consistent.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What goes into a profile: everything adjustable that does not live in device memory.
fn snapshot(d: &dyn Driver, settings: &[Setting]) -> Map<String, Value> {
    settings.iter().filter(|s| !matches!(s.kind, Kind::Info) && !d.stored(s.id) && !s.value.is_null()).map(|s| (s.id.into(), s.value.clone())).collect()
}

/// Does the device have what was asked for? An object may carry only some of the fields.
pub(crate) fn matches(want: &Value, got: &Value) -> bool {
    agree(want, got, 0.0, 0)
}

/// The same, with numbers that may be up to `step` apart and colors up to `shade` in each channel.
fn agree(want: &Value, got: &Value, step: f64, shade: u8) -> bool {
    match (want, got) {
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap_or(f64::NAN) - b.as_f64().unwrap_or(f64::NAN)).abs() < step.max(0.011),
        (Value::Object(a), Value::Object(b)) => a.iter().all(|(k, v)| b.get(k).is_some_and(|g| agree(v, g, step, shade))),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| agree(a, b, step, shade)),
        _ => want == got || matches!((color(want), color(got)), (Ok(a), Ok(b)) if a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= shade)),
    }
}

fn value(settings: &[Setting], id: &str) -> Option<Value> {
    settings.iter().find(|s| s.id == id && !matches!(s.kind, Kind::Info)).map(|s| s.value.clone())
}

/// Key or button functions that the device does not let be read.
fn blind_keys(now: &[Setting], id: &str) -> bool {
    now.iter().any(|s| s.id == id && s.value.is_null() && matches!(s.kind, Kind::KeyMap { .. }))
}

/// How long to wait before looking: one device shows up as several interfaces in a row. Each look has every device read,
/// so after a few without rest, as with a loose cable, they are spaced out.
fn settle(row: u32) -> Duration {
    Duration::from_millis(500) * (row.saturating_sub(3) + 1).min(8)
}

/// Waits for an order, sending in the meantime the lights that some devices drop by themselves.
fn hear(rx: &Receiver<Job>, devices: &mut [Box<dyn Driver>], most: Duration) -> std::result::Result<Job, RecvTimeoutError> {
    let end = Instant::now() + most;
    loop {
        let beat = devices.iter_mut().filter_map(|d| d.again()).min();
        let rest = end.saturating_duration_since(Instant::now());
        match rx.recv_timeout(beat.map_or(rest, |b| b.min(rest))) {
            Err(RecvTimeoutError::Timeout) if Instant::now() < end => {}
            r => return r,
        }
    }
}

/// Whether the clock jumped during a wait of a second at most, which means a suspend.
fn slept(from: SystemTime, to: SystemTime) -> bool {
    to.duration_since(from).map_or(true, |t| t > Duration::from_secs(10))
}

/// What a setting has: if it cannot be read, the last thing chosen for it.
fn last(now: &[Setting], saved: &Map<String, Value>, id: &str) -> Value {
    let v = value(now, id).filter(|v| !v.is_null()).or_else(|| saved.get(id).cloned()).unwrap_or_default();
    if v.is_null() && blind_keys(now, id) { json!({}) } else { v }
}

fn merge(into: &mut Value, from: &Value) {
    match (into, from) {
        (Value::Object(a), Value::Object(b)) => b.iter().for_each(|(k, v)| merge(a.entry(k).or_insert(Value::Null), v)),
        (a, b) => *a = b.clone(),
    }
}

/// The setting that chooses the onboard profile, on devices that have one.
fn loader(d: &dyn Driver, now: &[Setting]) -> Option<(&'static str, Value)> {
    now.iter().find(|s| d.reloads(s.id) && !s.value.is_null()).map(|s| (s.id, s.value.clone()))
}

fn slot(d: &dyn Driver, now: &[Setting]) -> Option<String> {
    loader(d, now).map(|(_, v)| v.to_string())
}

/// Before the first change, what the device has is its original state: all of it, because one change can alter other settings.
fn originals(s: &mut Saved, d: &dyn Driver, now: &[Setting]) {
    let here = slot(d, now);
    for x in now.iter().filter(|x| !matches!(x.kind, Kind::Info)) {
        let kept = match &here {
            Some(p) if d.per_profile(x.id) && !d.reloads(x.id) => s.onboard.entry(p.clone()).or_default(),
            _ => &mut s.original,
        };
        let kept = kept.entry(x.id).or_insert_with(|| x.value.clone());
        // Keys that an earlier version did not show.
        if let (Kind::KeyMap { .. } | Kind::KeyTravel { .. }, Value::Object(kept), Value::Object(now)) = (&x.kind, kept, &x.value) {
            for (key, v) in now {
                kept.entry(key).or_insert_with(|| v.clone());
            }
        }
    }
}

/// Swaps in the settings chosen for the onboard profile in use and puts away those of the previous one.
fn enter(s: &mut Saved, d: &dyn Driver, now: &[Setting]) {
    let Some((id, v)) = loader(d, now) else { return };
    let here = v.to_string();
    let own = |id: &str| d.per_profile(id) && !d.reloads(id);
    if let Some(old) = s.slot.replace(here.clone()).filter(|old| *old != here) {
        let (away, stay) = std::mem::take(&mut s.settings).into_iter().partition(|(id, _)| own(id));
        s.settings = stay;
        let away: Map<_, _> = away;
        if !away.is_empty() {
            s.others.insert(old, away);
        }
    }
    // An import puts away everything, also what all of them share.
    for m in s.others.values_mut() {
        let (own, shared) = std::mem::take(m).into_iter().partition(|(id, _)| d.per_profile(id) || d.reloads(id));
        *m = own;
        let shared: Map<_, _> = shared;
        for (id, v) in shared {
            s.settings.entry(id).or_insert(v);
        }
    }
    s.settings.extend(s.others.remove(&here).into_iter().flatten().filter(|(id, _)| own(id)));
    if let Some(chosen) = s.settings.get_mut(id) {
        *chosen = v;
    }
}

/// Writes, reads back and compares.
pub(crate) fn change(d: &mut dyn Driver, before: &[Setting], id: &str, v: &Value) -> Result<Vec<Setting>> {
    let v = &d.fit(id, v);
    d.write(id, v)?;
    settled(d, before, id, v)
}

/// Reads after writing and compares.
fn settled(d: &mut dyn Driver, before: &[Setting], id: &str, v: &Value) -> Result<Vec<Setting>> {
    let now = d.read()?;
    // Its own button, between the reading and the writing.
    if !d.reloads(id) && slot(d, before) != slot(d, &now) {
        return Err(Error::Rejected(save::MOVED.into()));
    }
    match now.iter().find(|s| s.id == id) {
        Some(s) if !matches!(s.kind, Kind::Info) && !s.value.is_null() && !save::near(&s.kind, v, &s.value) => Err(save::stayed(&s.label)),
        _ => Ok(now),
    }
}

/// After a refusal the rest can go on, unless the device is now in another onboard profile.
fn go_on(d: &mut dyn Driver, now: &mut Vec<Setting>, e: &Error) -> Result<()> {
    if matches!(e, Error::Offline | Error::Io(_)) {
        return Err(e.clone());
    }
    let before = std::mem::replace(now, d.read()?);
    if slot(d, &before) == slot(d, now) { Ok(()) } else { Err(e.clone()) }
}

/// The nearest value of the range: a later version can know the limits of a device better than the one that saved it.
fn nearest(kind: &Kind, v: &Value) -> Value {
    let near = |v: &Value, min: f64, max: f64| match v.as_f64() {
        Some(n) if n < min || n > max => {
            let n = n.clamp(min, max);
            if n.fract() == 0.0 { json!(n as i64) } else { json!(n) }
        }
        _ => v.clone(),
    };
    match (kind, v) {
        (Kind::Range { min, max, .. }, v) => near(v, *min, *max),
        (Kind::Bands { min, max, .. }, Value::Array(all)) => all.iter().map(|v| near(v, *min as f64, *max as f64)).collect(),
        _ => v.clone(),
    }
}

/// Brings the device to the given values, or gives back the last one it refused.
#[cfg(test)]
pub(crate) fn apply(d: &mut dyn Driver, mut now: Vec<Setting>, want: &Map<String, Value>) -> Result<Vec<Setting>> {
    let mut missed = vec![];
    save::attempt(d, &mut now, want, &mut missed)?;
    save::outcome(missed, now)
}

/// Writes the original values back and forgets them, or keeps them all and returns what failed.
pub(crate) fn undo(d: &mut dyn Driver, now: &mut Vec<Setting>, original: &mut Map<String, Value>) -> Result<Option<Error>> {
    let mut failed = None;
    // What was right at some point: going back can hide a setting that was only in view because of another.
    let mut seen = BTreeSet::new();
    // Up to three times: a setting may only be accepted, or only exist, once another one is back.
    for _ in 0..3 {
        failed = None;
        let mut again = false;
        // In reverse: what enables other settings is declared first and undone last.
        let ids: Vec<&'static str> = now.iter().rev().map(|s| s.id).filter(|id| !d.reloads(id)).collect();
        for id in ids {
            // What could not be read cannot be restored: it stays as last sent.
            let (Some(v), Some(got)) = (original.get(id).filter(|v| !v.is_null()), value(now, id)) else { continue };
            if matches(v, &got) {
                seen.insert(id);
                continue;
            }
            match change(d, now, id, v) {
                Ok(n) => {
                    (*now, again) = (n, again || !got.is_null());
                    seen.insert(id);
                }
                Err(Error::Invalid(_)) => again = true,
                Err(e) => {
                    go_on(d, now, &e)?;
                    failed = Some(e);
                }
            }
        }
        if !again {
            break;
        }
    }
    let left = original.iter().find(|(id, v)| {
        !v.is_null() && !d.reloads(id) && match value(now, id) {
            Some(got) => !got.is_null() && !matches(v, &got) && !seen.contains(id.as_str()),
            None => !seen.contains(id.as_str()),
        }
    });
    let left = left.map(|(id, _)| Error::Rejected(format!("{} could not be restored", now.iter().find(|s| s.id == id).map_or(id, |s| &s.label))));
    failed = failed.or(left);
    if failed.is_none() {
        original.clear();
    }
    Ok(failed)
}

/// Another user can take over without signing this one out.
#[cfg(windows)]
fn here() -> bool {
    // Every connection asks once a second, and Windows takes about half a millisecond each time.
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut last = lock(&LAST);
    match *last {
        Some((at, yes)) if at.elapsed() < Duration::from_millis(900) => yes,
        _ => last.insert((Instant::now(), active())).1,
    }
}

#[cfg(windows)]
fn active() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::*;
    let (mut state, mut size) = (std::ptr::null_mut(), 0);
    // SAFETY: on success it gives a buffer with the state, freed right here.
    unsafe {
        if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSConnectState, &mut state, &mut size) == 0 {
            return true;
        }
        let active = *(state as *const WTS_CONNECTSTATE_CLASS) == WTSActive;
        WTSFreeMemory(state as _);
        active
    }
}

// ponytail: logind and macOS can also tell; use them if someone shares a computer there.
#[cfg(not(windows))]
fn here() -> bool {
    true
}

/// On Linux it takes a udev rule to open a device.
fn denied(path: &str) -> bool {
    cfg!(target_os = "linux") && std::fs::OpenOptions::new().read(true).write(true).open(path).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
}

/// With macros off, or none defined, nothing is registered with the system.
fn run(s: &Soft, ui: &Ui, control: &control::Control) -> Option<Result<Runner>> {
    (ui.has("soft") && s.on && !s.macros.is_empty()).then(|| Runner::start(&s.macros, control.ear()))
}

impl Service {
    fn new(store: Store) -> Self {
        let control = control::Control::default();
        let runner = Mutex::new(run(&store.config.soft, &store.config.ui, &control));
        Service { store: Mutex::new(store), views: Default::default(), links: Default::default(), runner, plugged: Default::default(), again: Default::default(), here, control, past: Default::default(), misses: Default::default(), disk: Default::default(), parts: Default::default(), turn: Default::default() }
    }

    pub fn start(store: Store) -> Arc<Self> {
        let s = Arc::new(Self::new(store));
        s.begin();
        let ui = s.ui();
        parts::ALL.iter().filter(|p| ui.has(p)).for_each(|p| parts::begin(&s, p));
        if !ui.has("controllers") {
            controllers::rescue(&s);
        }
        let me = s.clone();
        thread::spawn(move || {
            let (tx, rx) = channel();
            let _ = tx.send(());
            *lock(&me.again) = Some(tx.clone());
            hotplug::watch(tx);
            let (mut row, mut last) = (0, None::<Instant>);
            while rx.recv().is_ok() {
                row = if last.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) { row + 1 } else { 0 };
                thread::sleep(settle(row));
                while rx.try_recv().is_ok() {}
                me.scan();
                last = Some(Instant::now());
            }
        });
        s
    }

    fn scan(self: &Arc<Self>) {
        let Ok(api) = crate::device::hid() else { return };
        let all: Vec<DeviceInfo> = api.device_list().cloned().collect();
        let found = links(&all);
        {
            let mut plugged = lock(&self.plugged);
            let before = std::mem::take(&mut plugged.1);
            plugged.0 = all.iter().map(simple::Seen::new).collect();
            plugged.1 = found.iter().filter_map(|l| {
                let d = all.iter().find(|d| d.path().to_string_lossy() == l.key)?;
                let why = if denied(&l.key) { Some(unusable::Why::Permission) } else { before.get(&l.key).and_then(|p| p.1).filter(|w| *w != unusable::Why::Permission) };
                Some((l.key.clone(), ((d.vendor_id(), d.product_id()), why)))
            }).collect();
        }
        self.follow(found, &all);
    }

    /// Tells the connections that are still here, lets go of the others and starts the new ones.
    fn follow(self: &Arc<Self>, found: Vec<Link>, all: &[DeviceInfo]) {
        let mut links = lock(&self.links);
        links.retain(|key, tx| {
            let here = found.iter().any(|l| l.key == *key);
            // Something changed: a device that left and came back at once has the same key and a dead handle.
            tx.send(if here { Job::Refresh } else { Job::Gone }).is_ok() && here
        });
        for l in found {
            if !links.contains_key(&l.key) {
                let (tx, rx) = channel();
                links.insert(l.key.clone(), tx);
                let me = self.clone();
                let all = all.to_vec();
                thread::spawn(move || {
                    me.work(&l, &all, &rx);
                    // If it has reconnected, these entries already belong to the new thread.
                    if !lock(&me.links).contains_key(&l.key) {
                        lock(&me.views).retain(|_, v| v.link != l.key);
                        // Another unit of the same model may still be there.
                        me.refresh();
                    }
                });
            }
        }
    }

    fn work(&self, l: &Link, all: &[DeviceInfo], rx: &Receiver<Job>) {
        let mut devices: Devices = Vec::new();
        let mut open = true;
        let mut retries = 5;
        let (mut idle, mut tried) = (0u32, false);
        let (mut pending, mut away) = (None, false);
        let mut dark = extras::Dark::new();
        loop {
            // With several sessions open, each user has a copy running: the devices follow whoever is in front.
            // While fwupd writes the firmware of one, they are all left alone.
            match ((self.here)() && !self.parts.firmware.writing(), away) {
                (false, _) => away = true,
                (true, true) => (away, open, retries) = (false, true, 5),
                _ => {}
            }
            if open && !away {
                devices.clear();
                match crate::device::opener().map_err(|e| Error::Io(e.to_string())).and_then(|api| (l.open)(api, all, &l.key)) {
                    Ok(d) => {
                        (devices, retries) = (d, 5);
                        self.opened(l, None);
                    }
                    Err(e) => {
                        retries -= 1;
                        // Just plugged in, the first attempts can fail.
                        if retries <= 0 {
                            self.opened(l, unusable::why(&e));
                        }
                    }
                }
                lock(&self.views).retain(|id, v| v.link != l.key || devices.iter().any(|d| d.id() == *id));
                dark.clear();
                for d in &mut devices {
                    self.wake(d.as_mut(), l, &mut dark);
                }
                open = false;
            }
            let tick = SystemTime::now();
            // ponytail: wake every second to check notifications already received; sends nothing to the device but the lights it drops.
            let job = pending.take().map_or_else(|| hear(rx, if away { &mut [] } else { &mut devices }, Duration::from_secs(1)), Ok);
            // The device may have lost what it held in RAM. That goes first.
            if slept(tick, SystemTime::now()) {
                (open, retries, pending) = (true, 5, job.ok());
                continue;
            }
            // One reading answers all those asked for so far.
            while matches!(job, Ok(Job::Refresh)) && pending.is_none() {
                match rx.try_recv() {
                    Ok(Job::Refresh) => {}
                    Ok(other) => pending = Some(other),
                    Err(_) => break,
                }
            }
            match job {
                Err(RecvTimeoutError::Timeout) | Ok(Job::Refresh | Job::Battery | Job::Apply) if away => {}
                Err(RecvTimeoutError::Timeout) => {
                    idle = idle.wrapping_add(1);
                    // ponytail: once every 30 s, only for what does not answer.
                    let again = idle.is_multiple_of(30);
                    let broken = lock(&self.views).values().any(|v| v.link == l.key && v.broken);
                    open = (devices.is_empty() && (again || (1..5).contains(&retries))) || (broken && (again || !tried)) || devices.iter_mut().any(|d| d.reconnected());
                    tried = broken;
                    if again && !open {
                        for d in &mut devices {
                            self.restore_late(d.as_mut(), l, &mut dark);
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) | Ok(Job::Gone) => return,
                Ok(Job::Stop { reply }) => {
                    self.relight(&mut devices, &mut dark, l, None);
                    // Closing one may have something to give back to the device.
                    devices.clear();
                    let _ = reply.send(());
                    return;
                }
                Ok(Job::Refresh | Job::Battery) if devices.is_empty() => (open, retries) = (true, 5),
                Ok(Job::Battery) => {
                    for d in &mut devices {
                        if !self.restore_late(d.as_mut(), l, &mut dark) {
                            self.recharge(d.as_mut(), l);
                        }
                    }
                }
                Ok(Job::Refresh) => {
                    for d in &mut devices {
                        if !self.restore_late(d.as_mut(), l, &mut dark) {
                            let r = d.read();
                            self.publish(d.as_ref(), l, r);
                        }
                    }
                }
                Ok(Job::Apply) => {
                    for d in &mut devices {
                        self.forget(&d.id());
                        self.wake(d.as_mut(), l, &mut dark);
                    }
                }
                Ok(Job::Retry) => (open, retries) = (true, 5),
                // They belong to whoever is in front.
                Ok(Job::Dark(_)) if away => {}
                // What does not take them back gets everything again.
                Ok(Job::Dark(false)) => {
                    if !self.relight(&mut devices, &mut dark, l, None) {
                        (open, retries) = (true, 5);
                    }
                }
                Ok(Job::Dark(true)) => devices.iter_mut().for_each(|d| self.dusk(d.as_mut(), &mut dark)),
                Ok(Job::Undo { device, reply }) => {
                    let _ = reply.send(self.lit(&mut devices, &mut dark, l, &device, |d| self.step_back(d, l)));
                }
                Ok(Job::Save { device, reply }) => {
                    let _ = reply.send(self.lit(&mut devices, &mut dark, l, &device, |d| Ok(self.save_all(d, l))));
                }
                Ok(Job::Set { device, id, value, reply }) => {
                    let _ = reply.send(self.lit(&mut devices, &mut dark, l, &device, |d| self.set(d, l, &id, &value)));
                }
                Ok(Job::Turn { device, id, how, reply }) => {
                    let _ = reply.send(self.lit(&mut devices, &mut dark, l, &device, |d| self.turn(d, l, &id, &how)));
                }
                Ok(Job::Profile { device, op, reply }) => {
                    let _ = reply.send(self.lit(&mut devices, &mut dark, l, &device, |d| self.profile(d, l, op)));
                }
                Ok(Job::Reset { device, reply }) => {
                    let _ = reply.send(self.lit(&mut devices, &mut dark, l, &device, |d| self.reset(d, l)));
                }
            }
        }
    }

    fn publish(&self, d: &dyn Driver, l: &Link, r: Result<Vec<Setting>>) {
        let mut views = lock(&self.views);
        let v = views.entry(d.id()).or_insert_with(|| View { name: d.name(), category: d.category(), verified: d.verified(), settings: vec![], slots: d.slots(), profiles: Default::default(), curves: Default::default(), steps: vec![], unread: vec![], error: None, launch: None, missed: vec![], link: l.key.clone(), offline: false, broken: false, partial: false });
        v.partial = false;
        v.offline = matches!(r, Err(Error::Offline));
        v.broken = matches!(r, Err(Error::Io(_)));
        v.link = l.key.clone();
        // A sleeping device does not report its full name, nor its model, until it wakes.
        (v.name, v.verified) = (d.name(), d.verified());
        match r {
            Ok(s) => (v.settings, v.error) = (s, None),
            Err(e) => v.error = Some(e.to_string()),
        }
    }

    /// Asks for the battery alone where it can be done, and else for everything.
    fn recharge(&self, d: &mut dyn Driver, l: &Link) {
        // After a failure, only a whole reading tells that it is over.
        let last = lock(&self.views).get(&d.id()).filter(|v| v.error.is_none() && control::battery(v).is_some()).map(|v| v.settings.clone());
        let r = match last.map(|s| d.read_battery(&s)) {
            Some(Ok(Some(s))) => Ok(s),
            Some(Err(e @ (Error::Offline | Error::Io(_)))) => Err(e),
            _ => {
                let r = d.read();
                return self.publish(d, l, r);
            }
        };
        self.publish(d, l, r);
        if let Some(v) = lock(&self.views).get_mut(&d.id()) {
            v.partial = v.error.is_none();
        }
    }

    /// Someone is looking: the devices whose battery was read alone are read whole. It does not wait.
    pub(crate) fn catch_up(&self) {
        let links: BTreeSet<String> = lock(&self.views).values_mut().filter_map(|v| std::mem::take(&mut v.partial).then(|| v.link.clone())).collect();
        lock(&self.links).iter().filter(|(key, _)| links.contains(*key)).for_each(|(_, t)| drop(t.send(Job::Refresh)));
    }

    fn restore(&self, d: &mut dyn Driver, l: &Link) {
        let r = self.bring(d);
        self.show(d, l, r);
    }

    /// Publishes a result. After a failure, what the device has is read again.
    fn show(&self, d: &mut dyn Driver, l: &Link, r: Result<Vec<Setting>>) {
        if matches!(r, Err(Error::Rejected(_) | Error::Invalid(_))) {
            let now = d.read();
            self.publish(d, l, now);
        }
        self.publish(d, l, r);
    }

    /// Applies the saved settings, those of an onboard profile only to that profile.
    fn bring(&self, d: &mut dyn Driver) -> Result<Vec<Setting>> {
        let now = d.read()?;
        let mut saved = self.saved(d);
        if saved.settings.is_empty() && saved.others.is_empty() {
            return Ok(now);
        }
        // Once tried, the owner decides again which profile is in use. Another import may arrive while this one is applied.
        if saved.imported {
            self.save(d, |s| {
                saved = s.clone();
                s.imported = false;
            })?;
        }
        let r = self.bring_from(d, &saved, now);
        if saved.imported && matches!(r, Err(Error::Offline | Error::Io(_))) {
            self.save(d, |s| s.imported = true)?;
        }
        r
    }

    fn bring_from(&self, d: &mut dyn Driver, saved: &Saved, mut now: Vec<Setting>) -> Result<Vec<Setting>> {
        self.save(d, |s| originals(s, d, &now))?;
        let mut refused = None;
        if let Some((id, got)) = loader(d, &now) {
            // The profile chosen here, if any. An import also has to reach its own.
            let own = || saved.slot.as_ref().filter(|_| saved.imported).and_then(|s| serde_json::from_str(s).ok());
            if let Some(v) = saved.settings.get(id).cloned().or_else(own).filter(|v| !matches(v, &got)) {
                match change(d, &now, id, &v) {
                    Ok(n) => now = n,
                    Err(e @ (Error::Offline | Error::Io(_))) => return Err(e),
                    // One that no longer exists: what belongs to it is put away, and the rest is applied to the one in use.
                    Err(e) => {
                        now = d.read()?;
                        self.save(d, |s| {
                            s.slot.get_or_insert_with(|| v.to_string());
                        })?;
                        refused = Some((id, v, e));
                    }
                }
            }
        }
        self.save(d, |s| {
            enter(s, d, &now);
            originals(s, d, &now);
            // It is still what was chosen.
            if let Some((id, v, _)) = &refused
                && let Some(chosen) = s.settings.get_mut(*id)
            {
                *chosen = v.clone();
            }
        })?;
        let want = self.saved(d).settings;
        let r = self.applied(d, now.clone(), &want);
        let Some((id, v, e)) = refused else { return r };
        self.miss(d, &now, id, &v, &e);
        r.and(Err(e))
    }

    fn saved(&self, d: &dyn Driver) -> Saved {
        lock(&self.store).config.devices.get(&d.id()).cloned().unwrap_or_default()
    }

    /// Applies the saved settings to a device that was off when its receiver connected.
    fn restore_late(&self, d: &mut dyn Driver, l: &Link, dark: &mut extras::Dark) -> bool {
        let offline = lock(&self.views).get(&d.id()).is_some_and(|v| v.offline);
        if offline {
            self.wake(d, l, dark);
        }
        offline
    }

    /// The saved settings bring its lights back, which stay off if the screen is locked.
    fn wake(&self, d: &mut dyn Driver, l: &Link, dark: &mut extras::Dark) {
        dark.remove(&d.id());
        self.restore(d, l);
        self.dusk(d, dark);
    }

    fn dusk(&self, d: &mut dyn Driver, dark: &mut extras::Dark) {
        if *lock(&self.control.dark)
            && !dark.contains_key(&d.id())
            && let Ok(off) = self.darken(d)
        {
            dark.insert(d.id(), off);
        }
    }

    /// Whoever is not here gets its lights with the rest of its settings when it comes back.
    /// Gives back whether the others have theirs. With `only`, the rest stay as they are.
    fn relight(&self, devices: &mut Devices, dark: &mut extras::Dark, l: &Link, only: Option<&str>) -> bool {
        let (back, stay) = std::mem::take(dark).into_iter().partition(|(id, _)| only.is_none_or(|o| o == id));
        *dark = stay;
        let mut done = true;
        for (id, mut off) in back.into_iter().filter(|(_, off): &(String, Vec<extras::Off>)| !off.is_empty()) {
            let Some(d) = devices.iter_mut().find(|d| d.id() == id) else { continue };
            // Its button may have changed the onboard profile, whose lights were never turned off.
            if let Ok(now) = d.read() {
                let _ = self.save(d.as_ref(), |s| enter(s, d.as_ref(), &now));
                let saved = self.saved(d.as_ref()).settings;
                // Something else may have been chosen meanwhile.
                off.retain(|o| saved.get(o.id).is_some_and(|now| d.write(o.id, if *now == o.saved { &o.was } else { now }).is_err()));
            }
            let r = d.read();
            self.publish(d.as_ref(), l, r);
            if !off.is_empty() {
                dark.insert(id, off);
                done = false;
            }
        }
        done
    }

    /// Does something to a device with its lights as they were: turned off for a while, that would pass for what it had.
    fn lit<T>(&self, devices: &mut Devices, dark: &mut extras::Dark, l: &Link, id: &str, f: impl FnOnce(&mut dyn Driver) -> Result<T>) -> Result<T> {
        let Some(at) = devices.iter().position(|d| d.id() == id) else { return Err(Error::Offline) };
        self.relight(devices, dark, l, Some(id));
        self.restore_late(devices[at].as_mut(), l, dark);
        let r = f(devices[at].as_mut());
        self.dusk(devices[at].as_mut(), dark);
        r
    }

    /// What fails stays in view.
    fn set(&self, d: &mut dyn Driver, l: &Link, id: &str, v: &Value) -> Result<()> {
        let r = self.choose(d, l, id, v);
        if let Err(e) = &r {
            let now = lock(&self.views).get(&d.id()).map(|v| v.settings.clone()).unwrap_or_default();
            self.miss(d, &now, id, v, e);
        }
        r
    }

    fn choose(&self, d: &mut dyn Driver, l: &Link, id: &str, v: &Value) -> Result<()> {
        let before = d.read()?;
        let was = last(&before, &self.saved(d).settings, id);
        let what = before.iter().find(|s| s.id == id).map_or_else(String::new, |s| s.label.clone());
        if blind_keys(&before, id) {
            // It is written whole, so the changes from before go too.
            let mut all = self.saved(d).settings.get(id).cloned().unwrap_or_else(|| json!({}));
            merge(&mut all, v);
            self.put(d, l, id, &all)?;
        } else {
            self.put(d, l, id, v)?;
        }
        let now = lock(&self.views).get(&d.id()).map(|v| v.settings.clone()).unwrap_or_default();
        self.remember(d, &what, id, Map::from_iter([(id.into(), was)]), &now);
        Ok(())
    }

    fn put(&self, d: &mut dyn Driver, l: &Link, id: &str, v: &Value) -> Result<()> {
        let before = d.read()?;
        let Some(s) = before.iter().find(|s| s.id == id && !matches!(s.kind, Kind::Info)) else { return invalid("unknown setting") };
        // A curve saved with wider limits comes whole each time one of its bands is moved.
        let near = if matches!(s.kind, Kind::Bands { .. }) { nearest(&s.kind, v) } else { v.clone() };
        let v = &d.fit(id, &near);
        let old = self.saved(d);
        // The original state is saved to disk before touching anything.
        self.save(d, |s| {
            enter(s, d, &before);
            originals(s, d, &before);
            // Going back to the factory functions is the closest to the original there is.
            if blind_keys(&before, id) {
                s.original.insert(id.into(), json!({}));
            }
        })?;
        let wrote = d.write(id, v);
        let mut r = wrote.clone().and_then(|()| settled(d, &before, id, v));
        if matches!(r, Err(Error::Invalid(_))) {
            self.save(d, |s| (s.original, s.onboard) = (old.original, old.onboard))?;
        }
        let mut out = r.as_ref().map(|_| ()).map_err(Clone::clone);
        // Some keyboards take a new polling rate and reconnect with it: it is done, and the one before must not come back.
        if wrote.is_ok() && matches!(r, Err(Error::Offline | Error::Io(_))) {
            let kept = self.save(d, |s| drop(s.settings.insert(id.into(), v.clone())));
            if matches!(r, Err(Error::Io(_))) {
                out = kept;
            }
        }
        if let Ok(now) = &r {
            let got = value(now, id).filter(|g| !g.is_null()).unwrap_or_else(|| v.clone());
            out = self.save(d, |s| {
                s.settings.insert(id.into(), got);
                // Editing the memory of a mouse puts it in use: the next connection must not take it out.
                if let (Some(kept), Some(got)) = (s.settings.get_mut("managed"), value(now, "managed"))
                    && value(&before, "managed").as_ref() != Some(&got)
                {
                    *kept = got;
                }
                enter(s, d, now);
            });
            // The profile loads what it has stored; what was chosen here for it may not be there.
            if out.is_ok() && d.reloads(id) {
                let want = self.saved(d).settings;
                r = self.applied(d, now.clone(), &want);
                out = r.as_ref().map(|_| ()).map_err(Clone::clone);
            }
        }
        if let (Ok(()), Ok(now)) = (&out, &r) {
            self.put_right(d, now, id, v);
        }
        // An invalid value is the requester's fault, not the device's.
        if !matches!(out, Err(Error::Invalid(_))) {
            self.publish(d, l, r);
        }
        out
    }

    fn reset(&self, d: &mut dyn Driver, l: &Link) -> Result<()> {
        self.forget(&d.id());
        match self.undo_all(d) {
            Ok((now, failed)) => {
                self.publish(d, l, Ok(now));
                failed.map_or(Ok(()), Err)
            }
            Err(e) => {
                self.publish(d, l, Err(e.clone()));
                Err(e)
            }
        }
    }

    /// Returns what the device has at the end and the last failure.
    fn undo_all(&self, d: &mut dyn Driver) -> Result<(Vec<Setting>, Option<Error>)> {
        let mut now = d.read()?;
        let here = loader(d, &now);
        if let Some((id, v)) = &here {
            // If this stops halfway, the next attempt has to end in the same profile.
            self.save(d, |s| {
                s.original.entry(*id).or_insert_with(|| v.clone());
            })?;
        }
        let mut left = self.saved(d);
        let chosen = (left.settings.clone(), left.others.clone());
        let mut failed = None;
        for (slot, old) in std::mem::take(&mut left.memory) {
            match d.write_slot(slot, &old).and_then(|()| d.read_slot(slot)) {
                Ok(got) if old.iter().all(|(id, v)| v.is_null() || got.get(id).is_some_and(|g| matches(v, g))) => {}
                Err(e @ (Error::Offline | Error::Io(_))) => return Err(e),
                r => {
                    failed = Some(r.err().unwrap_or_else(|| Error::Rejected(format!("Onboard profile {slot} could not be restored"))));
                    left.memory.insert(slot, old);
                }
            }
        }
        if let Some((id, here)) = here {
            let home = left.original.get(id).cloned().unwrap_or(here);
            let mut slots: Vec<(Value, Map<String, Value>)> = vec![];
            for (p, m) in std::mem::take(&mut left.onboard) {
                match serde_json::from_str(&p) {
                    Ok(v) => slots.push((v, m)),
                    Err(_) => drop(left.onboard.insert(p, m)),
                }
            }
            if slots.iter().all(|(p, _)| *p != home) {
                slots.push((home.clone(), Map::new()));
            }
            // The profile the device had goes last, and stays in use.
            slots.sort_by_key(|(p, _)| *p == home);
            for (p, mut original) in slots {
                let there = if value(&now, id).is_some_and(|v| matches(&p, &v)) { Ok(now.clone()) } else { change(d, &now, id, &p) };
                let r = there.and_then(|n| {
                    now = n;
                    undo(d, &mut now, &mut original)
                });
                match r {
                    Ok(e) => failed = e.or(failed),
                    Err(e @ (Error::Offline | Error::Io(_))) => return Err(e),
                    Err(e) => failed = Some(e),
                }
                if !original.is_empty() {
                    left.onboard.insert(p.to_string(), original);
                }
            }
        }
        failed = undo(d, &mut now, &mut left.original)?.or(failed);
        self.save(d, |s| {
            // Unless a file was imported meanwhile.
            if (&s.settings, &s.others) == (&chosen.0, &chosen.1) {
                s.settings.clear();
                s.others.clear();
                (s.slot, s.imported) = (None, false);
            }
            (s.original, s.onboard, s.memory) = (left.original, left.onboard, left.memory);
        })?;
        Ok((now, failed))
    }

    fn profile(&self, d: &mut dyn Driver, l: &Link, op: ProfileOp) -> Result<()> {
        let id = d.id();
        let known = |name: &str| lock(&self.store).config.devices.get(&id).and_then(|s| s.profiles.get(name).cloned());
        match op {
            ProfileOp::Save(name) => {
                let name = name.trim().to_string();
                if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
                    return invalid("the name must have between 1 and 60 characters");
                }
                let now = d.read()?;
                let mut p = self.current(d, &now);
                p.retain(|id, _| !d.stored(id));
                if p.is_empty() {
                    return invalid("everything this device has is in its own memory");
                }
                self.keep(d, name, p)
            }
            ProfileOp::Load(name) => {
                let Some(mut p) = known(&name) else { return invalid("that profile does not exist") };
                p.retain(|id, v| !d.reloads(id) && !v.is_null());
                let before = d.read()?;
                let mut was = Map::new();
                self.save(d, |s| {
                    enter(s, d, &before);
                    originals(s, d, &before);
                    was = p.keys().filter(|id| value(&before, id).is_some()).map(|id| (id.clone(), last(&before, &s.settings, id))).collect();
                    s.settings.extend(p.clone());
                })?;
                if let Some(list) = lock(&self.misses).get_mut(&id) {
                    list.retain(|m| !p.contains_key(&m.id));
                }
                let mut r = self.applied(d, before, &p);
                if let Ok(now) = &r
                    && loader(d, now).is_some()
                    && p.keys().any(|id| value(now, id).is_none())
                {
                    self.save(d, |s| s.settings.retain(|id, _| !p.contains_key(id) || value(now, id).is_some()))?;
                    r = Err(Error::Rejected("part of that profile belongs to another onboard profile".into()));
                }
                let out = r.as_ref().map(|_| ()).map_err(Clone::clone);
                self.show(d, l, r);
                // Also if something was refused: the rest did change.
                let now = lock(&self.views).get(&d.id()).map(|v| v.settings.clone()).unwrap_or_default();
                self.remember(d, &name, "", was, &now);
                out
            }
            ProfileOp::Delete(name) => self.save(d, |s| {
                s.profiles.remove(&name);
            }),
            ProfileOp::Store(slot) => {
                // What was there the first time, not what the application has already written.
                let old = match self.saved(d).memory.remove(&slot) {
                    Some(old) => old,
                    None => d.read_slot(slot)?,
                };
                let now = d.read()?;
                let p = self.current(d, &now);
                let copy = format!("Copy of onboard profile {slot}");
                if known(&copy).is_none() {
                    // What cannot be read cannot be loaded back.
                    self.keep(d, copy, old.clone().into_iter().filter(|(_, v)| !v.is_null()).collect())?;
                }
                self.save(d, |s| {
                    // If that profile comes into use, what it loads is no longer the original.
                    let kept = s.onboard.entry(slot.to_string()).or_default();
                    for (id, v) in old.iter().filter(|(id, _)| d.per_profile(id)) {
                        kept.entry(id.clone()).or_insert_with(|| v.clone());
                    }
                    s.memory.insert(slot, old);
                })?;
                d.write_slot(slot, &p)?;
                let now = d.read_slot(slot)?;
                let r = d.read();
                let of = |id: &str| r.iter().flatten().find(|s| s.id == id);
                let bad = now.iter().find(|(id, v)| !v.is_null() && p.get(*id).is_some_and(|w| !of(id).map_or_else(|| matches(w, v), |s| save::near(&s.kind, w, v))));
                let out = bad.map_or(Ok(()), |(id, _)| Err(Error::Rejected(format!("{} was not stored", of(id).map_or(id.as_str(), |s| &s.label)))));
                self.publish(d, l, r);
                out
            }
        }
    }

    /// What is in use, with the last value sent where it cannot be read.
    fn current(&self, d: &dyn Driver, now: &[Setting]) -> Map<String, Value> {
        let mut s = self.saved(d);
        enter(&mut s, d, now);
        s.settings.extend(snapshot(d, now));
        s.settings
    }

    fn keep(&self, d: &dyn Driver, name: String, p: Map<String, Value>) -> Result<()> {
        let full = lock(&self.store).config.devices.get(&d.id()).is_some_and(|s| s.profiles.len() >= MAX_PROFILES && !s.profiles.contains_key(&name));
        if full {
            return invalid("there are already 50 saved profiles");
        }
        self.save(d, |s| {
            s.profiles.insert(name, p);
        })
    }

    fn save(&self, d: &dyn Driver, f: impl FnOnce(&mut Saved)) -> Result<()> {
        self.alter(|c| {
            let s = c.devices.entry(d.id()).or_default();
            s.name = d.name();
            f(s);
            Ok(())
        })
    }

    /// Changes the configuration and writes it to disk, or leaves it as it was.
    pub(crate) fn alter(&self, f: impl FnOnce(&mut Config) -> Result<()>) -> Result<()> {
        let mut store = lock(&self.store);
        let before = store.config.clone();
        let mut r = f(&mut store.config);
        if r.is_ok() && store.config != before {
            r = self.write_file(&store);
        }
        if r.is_err() {
            store.config = before;
        }
        r
    }

    /// Reads something of the configuration without copying the rest.
    pub(crate) fn look<T>(&self, f: impl FnOnce(&Config) -> T) -> T {
        f(&lock(&self.store).config)
    }

    fn opened(&self, l: &Link, why: Option<unusable::Why>) {
        if let Some(p) = lock(&self.plugged).1.get_mut(&l.key) {
            p.1 = why;
        }
    }

    /// What is plugged in and cannot be set up.
    pub fn unusable(&self) -> Vec<unusable::Unusable> {
        let plugged = lock(&self.plugged);
        unusable::list(&plugged.0, &plugged.1.values().copied().collect::<Vec<_>>())
    }

    /// Opens again a device or, without saying which, everything that went wrong. It does not wait.
    pub fn retry(&self, device: Option<&str>) {
        let good: BTreeSet<String> = {
            let views = lock(&self.views);
            let bad: BTreeSet<&String> = views.iter().filter(|(id, v)| device.map_or(v.error.is_some(), |d| d == id.as_str())).map(|(_, v)| &v.link).collect();
            views.values().map(|v| &v.link).filter(|l| !bad.contains(l)).cloned().collect()
        };
        lock(&self.links).iter().filter(|(key, _)| !good.contains(*key)).for_each(|(_, t)| drop(t.send(Job::Retry)));
        if let Some(tx) = &*lock(&self.again) {
            let _ = tx.send(());
        }
    }

    /// The settings file that could not be read whole when starting.
    pub fn aside(&self) -> Option<Aside> {
        lock(&self.store).aside.clone()
    }

    /// What the device does not allow reading shows the last value sent.
    pub fn views(&self) -> BTreeMap<String, View> {
        let mut views = lock(&self.views).clone();
        let store = lock(&self.store);
        for (id, v) in &mut views {
            let saved = store.config.devices.get(id).map(|s| &s.settings);
            v.unread = v.settings.iter().filter(|s| s.value.is_null()).map(|s| s.id).collect();
            for s in v.settings.iter_mut().filter(|s| s.value.is_null()) {
                let sent = saved.and_then(|m| m.get(s.id)).map(|v| nearest(&s.kind, v));
                s.value = match &s.kind {
                    Kind::Bands { labels, .. } => sent.filter(|v| v.as_array().is_some_and(|a| a.len() == labels.len())).unwrap_or_default(),
                    Kind::KeyMap { .. } => sent.unwrap_or_else(|| json!({})),
                    _ => sent.unwrap_or_default(),
                };
            }
            v.steps = self.steps(id);
            v.missed = self.missed(id);
            v.missed.sort_by_key(|m| v.settings.iter().position(|s| s.id == m.id));
            v.curves = store.config.devices.get(id).map(|s| s.curves.clone()).unwrap_or_default();
            let all = store.config.devices.get(id).map(|s| &s.profiles);
            v.profiles = all.into_iter().flatten().map(|(name, p)| (name.clone(), p.iter().all(|(id, want)| value(&v.settings, id).is_some_and(|got| matches(want, &got))))).collect();
        }
        views
    }

    /// What the page shows: also the devices this program knows nothing about, or could not open.
    pub fn on_page(&self) -> BTreeMap<String, View> {
        let mut views = self.views();
        let known: BTreeSet<String> = views.values().map(|v| v.name.to_lowercase()).collect();
        let (seen, taken) = {
            let plugged = lock(&self.plugged);
            (plugged.0.clone(), plugged.1.values().filter(|p| p.1.is_none()).map(|p| p.0).collect::<Vec<_>>())
        };
        // With the same name, it is the cable of one that is also here through its receiver.
        let others = simple::found(&seen, &taken).into_iter().filter(|(_, name, _)| !known.contains(&name.to_lowercase()));
        let others: Vec<_> = others.map(|(id, name, category)| (id, View { name, category, launch: simple::launchers(category, &[]), ..View::default() })).collect();
        // Of one that sleeps, nobody knows yet what it keeps.
        views.values_mut().filter(|v| !v.settings.is_empty()).for_each(|v| v.launch = simple::launchers(v.category, &v.settings));
        views.extend(others);
        views
    }

    fn send<T>(&self, device: &str, job: impl FnOnce(Sender<Result<T>>) -> Job) -> Result<T> {
        let link = lock(&self.views).get(device).map(|v| v.link.clone()).ok_or(Error::Offline)?;
        let tx = lock(&self.links).get(&link).cloned().ok_or(Error::Offline)?;
        let (reply, rx) = channel();
        tx.send(job(reply)).map_err(|_| Error::Offline)?;
        rx.recv_timeout(PATIENCE).unwrap_or(Err(Error::Offline))
    }

    pub fn request_set(&self, device: &str, id: &str, value: Value) -> Result<()> {
        self.light_chosen(device, id, &value);
        self.send(device, |reply| Job::Set { device: device.into(), id: id.into(), value, reply })
    }

    pub fn request_profile(&self, device: &str, op: ProfileOp) -> Result<()> {
        self.send(device, |reply| Job::Profile { device: device.into(), op, reply })
    }

    /// There is something to restore.
    pub fn changed(&self, device: &str) -> bool {
        lock(&self.store).config.devices.get(device).is_some_and(|s| !s.original.is_empty() || !s.onboard.is_empty())
    }

    pub fn request_reset(&self, device: &str) -> Result<()> {
        self.send(device, |reply| Job::Reset { device: device.into(), reply })
    }

    pub fn soft(&self) -> Value {
        let runner = lock(&self.runner);
        soft::view(&lock(&self.store).config.soft, runner.as_ref().and_then(|r| r.as_ref().err()))
    }

    /// If it cannot be enabled or saved, the previous state stays.
    pub fn set_soft(&self, v: &Value) -> Result<()> {
        let new = soft::parse(v)?;
        if new.on && lock(&self.store).config.shortcuts.iter().any(|s| new.macros.iter().any(|m| soft::trigger(m.id) == s.keys.key)) {
            return invalid("a shortcut already uses the key of a macro");
        }
        let mut runner = lock(&self.runner);
        let mut store = lock(&self.store);
        // Release the previous hotkeys first: they would be the same ones.
        *runner = None;
        let next = run(&new, &store.config.ui, &self.control).transpose();
        let old = std::mem::replace(&mut store.config.soft, new);
        let r = next.and_then(|n| {
            *runner = n.map(Ok);
            self.write_file(&store)
        });
        if r.is_err() {
            *runner = None;
            *runner = run(&old, &store.config.ui, &self.control);
            store.config.soft = old;
        }
        r
    }

    /// Starts a software macro, or stops the one under way, and says its name.
    pub(crate) fn launch(&self, id: u8) -> Result<String> {
        let name = lock(&self.store).config.soft.macros.iter().find(|m| m.id == id).map(|m| m.name.clone());
        let Some(name) = name else { return invalid("that macro does not exist") };
        match &*lock(&self.runner) {
            Some(Ok(r)) => r.launch(id),
            Some(Err(e)) => return Err(e.clone()),
            None => return invalid("software macros are turned off"),
        }
        Ok(name)
    }

    /// Whether this user is the one in front of the computer.
    pub(crate) fn in_front(&self) -> bool {
        (self.here)()
    }

    fn restart_soft(&self) {
        let mut runner = lock(&self.runner);
        *runner = None;
        let store = lock(&self.store);
        *runner = run(&store.config.soft, &store.config.ui, &self.control);
    }

    pub fn ui(&self) -> Ui {
        self.look(|c| c.ui.clone())
    }

    pub fn set_ui(self: &Arc<Self>, ui: Ui) -> Result<()> {
        if !ui.valid() {
            return invalid("unknown preference");
        }
        // One at a time: starting and stopping what changes has to end as the settings say.
        let _turn = lock(&self.turn);
        let old = self.ui();
        let (before, now) = (old.updates, ui.updates);
        let new = ui.clone();
        self.alter(|c| {
            c.ui = ui;
            Ok(())
        })?;
        if old.icon != new.icon {
            self.see_batteries();
        }
        if before != now {
            self.updates_changed(now);
        }
        if old.has("shortcuts") != new.has("shortcuts") {
            self.rearm();
        }
        if old.has("soft") != new.has("soft") {
            self.restart_soft();
        }
        for p in parts::ALL {
            match (old.has(p), new.has(p)) {
                (false, true) => parts::begin(self, p),
                (true, false) => parts::end(self, p),
                _ => {}
            }
        }
        if !new.has("controllers") {
            controllers::rescue(self);
        }
        Ok(())
    }

    pub fn refresh(&self) {
        lock(&self.links).values().for_each(|t| drop(t.send(Job::Refresh)));
    }

    /// Closes the connections once each one finishes what it is doing.
    pub fn stop(&self) {
        *lock(&self.runner) = None;
        self.disarm();
        parts::ALL.iter().for_each(|p| parts::end(self, p));
        // All at once, and in less than what `--quit` waits.
        let (reply, done) = channel();
        lock(&self.links).values().for_each(|tx| drop(tx.send(Job::Stop { reply: reply.clone() })));
        drop(reply);
        let end = Instant::now() + Duration::from_secs(25);
        while done.recv_timeout(end.saturating_duration_since(Instant::now())).is_ok() {}
    }

    /// Without the original values, which only make sense on this computer.
    pub fn export(&self) -> Config {
        let mut c = lock(&self.store).config.clone();
        c.devices.values_mut().for_each(|s| {
            s.original.clear();
            s.onboard.clear();
            s.memory.clear();
        });
        // Paths of this computer, of no use anywhere else.
        c.controllers.hidden = Default::default();
        c.devices.retain(|_, s| !s.settings.is_empty() || !s.others.is_empty() || !s.profiles.is_empty() || !s.curves.is_empty());
        c
    }

    /// Each driver validates the values when applying them. Software macros never enable themselves:
    /// they arrive off, and only if there were none here.
    pub fn import(&self, c: Config) -> Result<()> {
        let soft = json!({ "on": false, "macros": c.soft.macros });
        soft::parse(&soft)?;
        // A profile on its own waits to be used.
        let apply = c.devices.values().any(|s| !s.settings.is_empty() || !s.others.is_empty());
        self.alter(|config| {
            control::merge(config, c.shortcuts, c.scenes)?;
            sound::merge(config, c.sound)?;
            controllers::merge(config, c.controllers.profiles)?;
            controllers::merge_named(config, c.controllers.named)?;
            cameras::merge(config, c.cameras)?;
            c.layout.iter().try_for_each(|(page, cards)| extras::check_layout(page, cards))?;
            config.layout.extend(c.layout);
            if config.layout.len() > extras::MAX_CARDS {
                return invalid("unknown layout");
            }
            for (id, new) in c.devices {
                let s = config.devices.entry(id).or_default();
                s.name = new.name;
                if !new.settings.is_empty() {
                    // Those of one onboard profile do not mix with those of another.
                    if s.slot != new.slot
                        && let Some(old) = &s.slot
                    {
                        s.others.insert(old.clone(), std::mem::take(&mut s.settings));
                        s.settings = new.slot.as_ref().and_then(|n| s.others.remove(n)).unwrap_or_default();
                    }
                    (s.slot, s.imported) = (new.slot, true);
                }
                s.settings.extend(new.settings);
                for (slot, all) in new.others {
                    s.others.entry(slot).or_default().extend(all);
                }
                new.profiles.keys().chain(new.curves.keys()).try_for_each(|n| actions::check_name(n))?;
                new.curves.values().try_for_each(|g| control::check_curve(g))?;
                s.profiles.extend(new.profiles);
                if s.profiles.len() > MAX_PROFILES {
                    return invalid("there are more than 50 profiles for one device");
                }
                s.curves.extend(new.curves);
                if s.curves.len() > MAX_PROFILES {
                    return invalid("there are more than 50 curves for one device");
                }
            }
            Ok(())
        })?;
        if apply {
            lock(&self.links).values().for_each(|t| drop(t.send(Job::Apply)));
        }
        // The settings are already in: the page of the sound says whether they are applied.
        let _ = sound::sync(self).map_err(|e| eprintln!("{e}"));
        if !c.soft.macros.is_empty() && lock(&self.store).config.soft.macros.is_empty() {
            self.set_soft(&soft)?;
        }
        self.rearm();
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use hidapi::HidApi;

    /// For the tests of the drivers: what the page asks for, with a folder of its own.
    pub(crate) struct Bench(Service, std::path::PathBuf);

    impl Bench {
        pub fn new(name: &str) -> Self {
            let (s, dir) = service(name);
            Bench(s, dir)
        }
        pub fn set(&self, d: &mut dyn Driver, id: &str, v: Value) -> Result<()> {
            self.0.set(d, &link(), id, &v)
        }
        pub fn undo(&self, d: &mut dyn Driver) -> Result<()> {
            self.0.step_back(d, &link())
        }
        pub fn reset(&self, d: &mut dyn Driver) -> Result<()> {
            self.0.reset(d, &link())
        }
        pub fn reconnect(&self, d: &mut dyn Driver) {
            self.0.restore(d, &link());
        }
        pub fn darken(&self, d: &mut dyn Driver) -> usize {
            self.0.darken(d).unwrap().len()
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }

    /// Simulated device: "b" can only be written while "a" is on.
    struct Fake {
        a: bool,
        b: u64,
        writes: Vec<String>,
    }
    impl Driver for Fake {
        fn id(&self) -> String {
            "fake".into()
        }
        fn name(&self) -> String {
            "Fake".into()
        }
        fn category(&self) -> &'static str {
            "mouse"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            let s = |id, kind, value| Setting { id, group: "", label: "".into(), kind, value, help: "" };
            Ok(vec![s("a", Kind::Toggle, json!(self.a)), s("b", Kind::Range { min: 0.0, max: 9.0, step: 1.0, unit: "" }, json!(self.b))])
        }
        fn write(&mut self, id: &str, v: &Value) -> Result<()> {
            match id {
                "a" => self.a = v.as_bool().unwrap(),
                _ if !self.a => return invalid("a"),
                // It accepts 7 without applying it.
                _ if v == 7 => {}
                _ => self.b = v.as_u64().unwrap(),
            }
            self.writes.push(id.into());
            Ok(())
        }
        /// Up there only odd values exist.
        fn fit(&self, id: &str, v: &Value) -> Value {
            if id == "b" && *v == 8 { json!(9) } else { v.clone() }
        }
    }

    #[test]
    fn apply_in_order_and_only_differences() {
        let mut f = Fake { a: false, b: 1, writes: vec![] };
        let want = json!({"b": 5, "a": true, "unknown": 1});
        let now = f.read().unwrap();
        apply(&mut f, now, want.as_object().unwrap()).unwrap();
        assert_eq!((f.b, f.writes.as_slice()), (5, &["a".to_string(), "b".to_string()][..]));
        let now = f.read().unwrap();
        apply(&mut f, now, want.as_object().unwrap()).unwrap();
        assert_eq!(f.writes.len(), 2);
        assert!(matches!(change(&mut f, &[], "b", &json!(7)), Err(Error::Rejected(_))));
    }

    #[test]
    fn keys_seen_later_keep_their_original() {
        let map = |value| [Setting { id: "keymap", group: "", label: "".into(), kind: Kind::KeyMap { keys: vec![], actions: vec![], layers: vec![], combo: "" }, value, help: "" }];
        let (mut s, f) = (Saved::default(), Fake { a: false, b: 0, writes: vec![] });
        originals(&mut s, &f, &map(json!({"1": {"n": "x"}})));
        originals(&mut s, &f, &map(json!({"1": {"n": "y"}, "2": {"n": "z"}})));
        assert_eq!(s.original["keymap"], json!({"1": {"n": "x"}, "2": {"n": "z"}}));
    }

    #[test]
    fn software_macros() {
        let dir = std::env::temp_dir().join(format!("allperipheral-soft-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = Service::new(Store::open(dir.join("config.json")).unwrap());
        assert!(!s.export().soft.on);
        let m = json!([{"id": 1, "name": "x", "events": [{"t": "down", "key": 4}, {"t": "up", "key": 4}]}]);
        s.set_soft(&json!({"on": false, "macros": m})).unwrap();
        assert!(s.set_soft(&json!({"on": false, "macros": 1})).is_err());
        assert!(s.launch(1).is_err_and(|e| e.to_string().contains("turned off")) && s.launch(2).is_err());
        // Turned on, but with their section off.
        let ui = Ui { off: ["soft".into()].into(), ..s.ui() };
        s.alter(|c| { (c.soft.on, c.ui) = (true, ui); Ok(()) }).unwrap();
        s.restart_soft();
        assert!(s.launch(1).is_err_and(|e| e.to_string().contains("turned off")));
        s.alter(|c| { (c.soft.on, c.ui) = (false, Default::default()); Ok(()) }).unwrap();
        // What there is to undo in HidHide stays in this computer: it neither goes out nor comes in.
        s.alter(|c| { c.controllers.hidden.devices = vec![r"HID\MINE".into()]; Ok(()) }).unwrap();
        let mut other = s.export();
        assert!(!serde_json::to_string(&other).unwrap().contains("MINE"));
        other.controllers.hidden.devices = vec![r"HID\THEIRS".into()];
        s.import(other).unwrap();
        assert_eq!(lock(&s.store).config.controllers.hidden.devices, [r"HID\MINE"]);
        let mut c = s.export();
        assert_eq!(c.soft.macros.len(), 1);
        // A file with only a profile does not touch the device.
        let (tx, rx) = channel();
        lock(&s.links).insert("k".into(), tx);
        let one = |more: Value| {
            let mut d = json!({"name": "Fake", "profiles": {"Lent": {"a": true}}});
            merge(&mut d, &more);
            serde_json::from_value(json!({"version": 1, "devices": {"fake": d}})).unwrap()
        };
        s.import(one(json!({}))).unwrap();
        assert!(rx.try_recv().is_err() && s.look(|c| c.devices["fake"].profiles["Lent"]["a"] == true));
        s.import(one(json!({"settings": {"a": true}}))).unwrap();
        assert!(matches!(rx.try_recv(), Ok(Job::Apply)));
        lock(&s.links).clear();
        // Importing never turns them on or overwrites existing ones.
        c.soft.on = true;
        c.soft.macros[0].name = "y".into();
        s.import(c.clone()).unwrap();
        assert!(!s.export().soft.on && s.export().soft.macros[0].name == "x");
        s.set_soft(&json!({"on": false, "macros": []})).unwrap();
        s.import(c).unwrap();
        assert!(!s.export().soft.on && s.export().soft.macros[0].name == "y");
        assert!(lock(&s.runner).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_fitted_value_is_not_a_rejected_one() {
        let (s, dir) = service("fit");
        let mut f = Fake { a: true, b: 1, writes: vec![] };
        s.set(&mut f, &link(), "b", &json!(8)).unwrap();
        assert_eq!((f.b, &lock(&s.store).config.devices["fake"].settings["b"]), (9, &json!(9)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Buttons that cannot be read, written whole each time.
    struct Unread(Value);
    impl Driver for Unread {
        fn id(&self) -> String {
            "unread".into()
        }
        fn name(&self) -> String {
            "Unread".into()
        }
        fn category(&self) -> &'static str {
            "mouse"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            let kind = Kind::KeyMap { keys: vec![], actions: vec![], layers: vec![], combo: "" };
            Ok(vec![Setting { id: "buttons", group: "", label: "".into(), kind, value: Value::Null, help: "" }])
        }
        fn write(&mut self, _: &str, v: &Value) -> Result<()> {
            self.0 = v.clone();
            Ok(())
        }
    }

    #[test]
    fn unread_buttons_keep_the_changes_from_before() {
        let (s, dir) = service("unread");
        let (mut d, l) = (Unread(Value::Null), link());
        s.restore(&mut d, &l);
        assert_eq!((&d.0, &s.views()["unread"].settings[0].value), (&Value::Null, &json!({})));
        s.set(&mut d, &l, "buttons", &json!({"4": {"n": "x"}})).unwrap();
        s.set(&mut d, &l, "buttons", &json!({"5": {"n": "y"}, "4": {"f": "z"}})).unwrap();
        let all = json!({"4": {"n": "x", "f": "z"}, "5": {"n": "y"}});
        assert_eq!((&d.0, &s.views()["unread"].settings[0].value), (&all, &all));
        s.step_back(&mut d, &l).unwrap();
        assert_eq!(d.0, json!({}));
        s.set(&mut d, &l, "buttons", &json!({"4": {"n": "x"}})).unwrap();
        s.reset(&mut d, &l).unwrap();
        assert_eq!((&d.0, &s.views()["unread"].settings[0].value), (&json!({}), &json!({})));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undo_goes_back_one_change_at_a_time() {
        let (s, dir) = service("undo");
        let mut f = Fake { a: true, b: 1, writes: vec![] };
        let l = link();
        assert!(s.step_back(&mut f, &l).is_err());
        s.set(&mut f, &l, "b", &json!(3)).unwrap();
        // Two changes in a row to the same setting are one.
        s.set(&mut f, &l, "b", &json!(5)).unwrap();
        s.set(&mut f, &l, "a", &json!(false)).unwrap();
        // Nothing changes: nothing to undo.
        s.set(&mut f, &l, "a", &json!(false)).unwrap();
        assert_eq!(s.steps("fake").len(), 2);
        s.step_back(&mut f, &l).unwrap();
        assert_eq!((f.a, f.b), (true, 5));
        s.step_back(&mut f, &l).unwrap();
        assert_eq!((f.a, f.b, s.steps("fake").len()), (true, 1, 0));
        assert_eq!(lock(&s.store).config.devices["fake"].settings["b"], 1);
        // One that fails can be tried again.
        s.set(&mut f, &l, "b", &json!(3)).unwrap();
        f.a = false;
        assert!(s.step_back(&mut f, &l).is_err() && s.steps("fake").len() == 1);
        f.a = true;
        s.profile(&mut f, &l, ProfileOp::Save("p".into())).unwrap();
        s.set(&mut f, &l, "b", &json!(5)).unwrap();
        s.profile(&mut f, &l, ProfileOp::Load("p".into())).unwrap();
        assert_eq!(f.b, 3);
        s.step_back(&mut f, &l).unwrap();
        assert_eq!(f.b, 5);
        s.reset(&mut f, &l).unwrap();
        assert!(s.steps("fake").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_light_for_all_fills_every_color() {
        let options = [(1, false), (2, false), (2, true)].map(|(colors, exact)| EffectOpt { value: "static", colors, exact, ..Default::default() });
        assert_eq!(options.each_ref().map(|o| extras::plain(o, "#112233")["colors"].as_array().unwrap().len()), [1, 1, 2]);
        let kind = Kind::Effect { options: options[2..].to_vec(), keys: vec![] };
        crate::headsets::check(&kind, &extras::plain(&options[2], "#112233")).unwrap();
    }

    /// A light that says what it has.
    struct Lamp(Value);
    impl Driver for Lamp {
        fn id(&self) -> String {
            "lamp".into()
        }
        fn name(&self) -> String {
            "Lamp".into()
        }
        fn category(&self) -> &'static str {
            "mouse"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            let options = ["off", "static"].map(|value| EffectOpt { value, ..Default::default() }).to_vec();
            Ok(vec![Setting { id: "effect", group: "", label: "".into(), kind: Kind::Effect { options, keys: vec![] }, value: self.0.clone(), help: "" }])
        }
        fn write(&mut self, _: &str, v: &Value) -> Result<()> {
            self.0 = v.clone();
            Ok(())
        }
    }

    #[test]
    fn lights_come_back_after_the_dark() {
        let (s, dir) = service("dark");
        let red = json!({"effect": "static", "colors": ["#ff0000"]});
        let mut lamp = Lamp(red.clone());
        let off = s.darken(&mut lamp).unwrap();
        assert_eq!((&lamp.0["effect"], &s.saved(&lamp).settings["effect"]), (&json!("off"), &red));
        // If it ended here, the next start would bring them back.
        assert_eq!(s.bring(&mut lamp).unwrap()[0].value, red);
        let mut all: Devices = vec![Box::new(Lamp(json!({"effect": "off"})))];
        assert!(s.darken(all[0].as_mut()).unwrap().is_empty());
        assert!(s.relight(&mut all, &mut extras::Dark::from([("lamp".into(), off)]), &link(), None));
        assert_eq!(all[0].read().unwrap()[0].value, red);
        // Another program had changed the light: it comes back as it was, and what was chosen is still saved.
        let blue = json!({"effect": "static", "colors": ["#0000ff"]});
        all[0].write("effect", &blue).unwrap();
        let mut dark = extras::Dark::from([("lamp".into(), s.darken(all[0].as_mut()).unwrap())]);
        assert_eq!(s.saved(all[0].as_ref()).settings["effect"], red);
        assert!(s.relight(&mut all, &mut dark, &link(), None));
        assert_eq!(all[0].read().unwrap()[0].value, blue);
        // Changed while they are off: what it had is not the darkness, and it is dark again afterwards.
        *lock(&s.control.dark) = true;
        s.dusk(all[0].as_mut(), &mut dark);
        s.lit(&mut all, &mut dark, &link(), "lamp", |d| s.set(d, &link(), "effect", &red)).unwrap();
        assert_eq!((&all[0].read().unwrap()[0].value["effect"], &s.saved(all[0].as_ref()).settings["effect"]), (&json!("off"), &red));
        s.lit(&mut all, &mut dark, &link(), "lamp", |d| s.step_back(d, &link())).unwrap();
        *lock(&s.control.dark) = false;
        assert!(s.relight(&mut all, &mut dark, &link(), None));
        assert_eq!(all[0].read().unwrap()[0].value, blue);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A lamp the threads of the service can share: the light, and whether it is asleep.
    static SHARED: Mutex<(Value, bool)> = Mutex::new((Value::Null, false));
    struct Seen;
    impl Driver for Seen {
        fn id(&self) -> String {
            "lamp".into()
        }
        fn name(&self) -> String {
            "Lamp".into()
        }
        fn category(&self) -> &'static str {
            "mouse"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            let now = lock(&SHARED).clone();
            if now.1 { Err(Error::Offline) } else { Lamp(now.0).read() }
        }
        fn write(&mut self, _: &str, v: &Value) -> Result<()> {
            lock(&SHARED).0 = v.clone();
            Ok(())
        }
    }

    #[test]
    fn a_jump_of_the_clock_is_a_suspend() {
        let t = SystemTime::now();
        let after = |s| slept(t, t + Duration::from_secs(s));
        assert_eq!([0, 10, 11].map(after), [false, false, true]);
        assert!(slept(t, t - Duration::from_secs(1)));
    }

    #[test]
    fn whatever_arrives_while_locked_stays_dark() {
        use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
        static HERE: AtomicBool = AtomicBool::new(true);
        static OPENED: AtomicU32 = AtomicU32::new(0);
        let (mut s, dir) = service("locked");
        s.here = || HERE.load(SeqCst);
        let s = Arc::new(s);
        let light = |effect: &str| json!({ "effect": effect });
        let is = |effect: &str| {
            let end = Instant::now() + Duration::from_secs(5);
            while lock(&SHARED).0 != light(effect) {
                assert!(Instant::now() < end, "it is not {effect}");
                thread::sleep(Duration::from_millis(10));
            }
        };
        let (tx, rx) = channel();
        let done = |job: Job| {
            tx.send(job).unwrap();
            // The next one is answered once this one is over.
            let (reply, wait) = channel();
            tx.send(Job::Undo { device: String::new(), reply }).unwrap();
            let _ = wait.recv();
        };
        lock(&SHARED).0 = light("static");
        *lock(&s.control.dark) = true;
        let me = s.clone();
        let open = |_: &HidApi, _: &[DeviceInfo], _: &str| {
            OPENED.fetch_add(1, SeqCst);
            Ok(vec![Box::new(Seen) as Box<dyn Driver>])
        };
        let t = thread::spawn(move || me.work(&Link { key: "k".into(), open }, &[], &rx));
        // Plugged in with the screen locked.
        is("off");
        // Opened again, as after a suspend: the color was with the saved settings, and must wait.
        HERE.store(false, SeqCst);
        thread::sleep(Duration::from_millis(1500));
        HERE.store(true, SeqCst);
        let end = Instant::now() + Duration::from_secs(5);
        while OPENED.load(SeqCst) < 2 {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(10));
        }
        done(Job::Refresh);
        is("off");
        // It fell asleep, and forgot.
        lock(&SHARED).1 = true;
        done(Job::Refresh);
        *lock(&SHARED) = (light("static"), false);
        done(Job::Refresh);
        is("off");
        // The color comes back, and it can go out again.
        *lock(&s.control.dark) = false;
        done(Job::Dark(false));
        is("static");
        *lock(&s.control.dark) = true;
        done(Job::Dark(true));
        is("off");
        // What is chosen meanwhile is what comes back.
        let (reply, wait) = channel();
        lock(&s.store).config.devices.get_mut("lamp").unwrap().settings.insert("effect".into(), json!({ "effect": "static", "speed": 3 }));
        *lock(&s.control.dark) = false;
        done(Job::Dark(false));
        assert_eq!(lock(&SHARED).0["speed"], 3);
        tx.send(Job::Stop { reply }).unwrap();
        wait.recv().unwrap();
        t.join().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_profile_refused_in_part_can_be_undone() {
        let (s, dir) = service("profile-part");
        let (mut f, l) = (Fake { a: false, b: 1, writes: vec![] }, link());
        // It takes 7 without applying it.
        lock(&s.store).config.devices.entry("fake".into()).or_default().profiles.insert("p".into(), Map::from_iter([("a".into(), json!(true)), ("b".into(), json!(7))]));
        assert!(s.profile(&mut f, &l, ProfileOp::Load("p".into())).is_err());
        assert!(f.a);
        s.step_back(&mut f, &l).unwrap();
        assert!(!f.a);
        // What cannot be read comes back as it was last chosen.
        let mut b = Blind { off: false, writes: vec![] };
        s.set(&mut b, &l, "tone", &json!(3)).unwrap();
        s.profile(&mut b, &l, ProfileOp::Save("p".into())).unwrap();
        s.set(&mut b, &l, "tone", &json!(5)).unwrap();
        s.profile(&mut b, &l, ProfileOp::Load("p".into())).unwrap();
        s.step_back(&mut b, &l).unwrap();
        assert_eq!(b.writes.last(), Some(&json!(5)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn layout_is_kept_until_reset() {
        let (s, dir) = service("layout");
        let card = |id: &str, width| crate::store::Card { id: id.into(), width, hidden: true, at: [(3, (2, 5))].into() };
        let at = |columns, first| crate::store::Card { at: [(columns, (first, 0))].into(), ..card("x", 1) };
        s.set_layout("home", Some(vec![card("audio", 2)])).unwrap();
        assert_eq!(Store::open(dir.join("config.json")).unwrap().config.layout["home"], [card("audio", 2)]);
        for bad in [vec![card("", 1)], vec![card("x", 0)], vec![card("x", 5)], vec![card("x", 1); 201], vec![at(3, 3)], vec![at(5, 0)], vec![at(0, 0)]] {
            assert!(s.set_layout("home", Some(bad)).is_err());
        }
        assert!(s.set_layout("", None).is_err());
        s.set_layout("home", None).unwrap();
        assert!(s.layout().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn compare() {
        assert!(matches(&json!({"18": {"act": 1}}), &json!({"18": {"act": 1.0, "rel": 2}, "19": {}})));
        assert!(!matches(&json!({"20": {}}), &json!({"18": {}})));
        assert!(!matches(&json!([1]), &json!([1, 2])));
        assert!(!matches(&json!(true), &json!(false)));
    }

    /// Device with two settings that cannot be read. It may be off.
    #[derive(Default)]
    struct Blind {
        off: bool,
        writes: Vec<Value>,
    }
    impl Driver for Blind {
        fn id(&self) -> String {
            "blind".into()
        }
        fn name(&self) -> String {
            "Blind".into()
        }
        fn category(&self) -> &'static str {
            "headset"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            if self.off {
                return Err(Error::Offline);
            }
            let s = |id, kind| Setting { id, group: "", label: "".into(), kind, value: Value::Null, help: "" };
            Ok(vec![s("eq", Kind::Bands { labels: vec!["1".into(), "2".into()], min: -6, max: 6 }), s("tone", Kind::Range { min: 0.0, max: 9.0, step: 1.0, unit: "" })])
        }
        fn write(&mut self, _: &str, v: &Value) -> Result<()> {
            if v.is_null() {
                return invalid("null");
            }
            self.writes.push(v.clone());
            Ok(())
        }
    }

    /// "profile" loads another value into "x". There is only one onboard profile, number 1.
    struct Memory {
        profile: u64,
        x: u64,
        slot: u64,
    }
    impl Driver for Memory {
        fn id(&self) -> String {
            "memory".into()
        }
        fn name(&self) -> String {
            "Memory".into()
        }
        fn category(&self) -> &'static str {
            "keyboard"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            let s = |id, value: u64| Setting { id, group: "", label: "".into(), kind: Kind::Range { min: 0.0, max: 99.0, step: 1.0, unit: "" }, value: value.into(), help: "" };
            Ok(vec![s("profile", self.profile), s("x", self.x)])
        }
        fn write(&mut self, id: &str, v: &Value) -> Result<()> {
            let n = v.as_u64().ok_or(Error::Offline)?;
            match id {
                "profile" => (self.profile, self.x) = (n, n * 10),
                _ => self.x = n,
            }
            Ok(())
        }
        fn stored(&self, id: &str) -> bool {
            id == "profile"
        }
        fn reloads(&self, id: &str) -> bool {
            id == "profile"
        }
        fn slots(&self) -> u8 {
            1
        }
        fn read_slot(&mut self, _: u8) -> Result<Map<String, Value>> {
            Ok(Map::from_iter([("x".into(), self.slot.into())]))
        }
        fn write_slot(&mut self, _: u8, s: &Map<String, Value>) -> Result<()> {
            self.slot = s["x"].as_u64().ok_or(Error::Offline)?;
            Ok(())
        }
    }

    pub(crate) fn service(name: &str) -> (Service, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("allperipheral-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (Service::new(Store::open(dir.join("config.json")).unwrap()), dir)
    }

    #[test]
    fn lights_rest_when_the_computer_does() {
        use extras::unused;
        const FIVE: u32 = 5 * 60_000;
        for (last, now, before, rests) in [
            (1000, 1000 + FIVE - 1, None, false),
            (1000, 1000 + FIVE, None, true),
            (0, FIVE, None, true),
            // The count started over in between.
            (u32::MAX - 10, 10, None, false),
            (u32::MAX - 10, FIVE, None, true),
            // An input dated after now.
            (1000, 990, None, false),
            // A month later, nobody has come back.
            (1000, 1000 + 30 * 86_400_000, Some(1000), true),
            (1000, 1000, Some(1000), true),
            (2000, 2100, Some(1000), false),
        ] {
            assert_eq!(unused(last, now, 5, before), rests.then_some(last), "{last} {now} {before:?}");
        }
        assert_eq!(unused(0, 255 * 60_000, 255, None), Some(0));
        assert_eq!(crate::store::parse(br#"{"version":1,"ui":{"dark":true}}"#).unwrap().ui.idle, 0);
    }

    #[test]
    fn what_was_told_is_optional_and_bounded() {
        let old = crate::store::parse(br#"{"version":1,"ui":{"lang":"es","off":[]}}"#).unwrap().ui;
        assert!(old.seen.is_empty() && old.valid());
        for (what, ok) in [("untested 1038-22a1 Arctis Nova 7", true), ("", false), ("a\nb", false), (&"a".repeat(201), false)] {
            assert_eq!(Ui { seen: [what.to_string()].into(), ..old.clone() }.valid(), ok, "{what}");
        }
    }

    #[test]
    fn retrying_leaves_alone_what_works() {
        let (s, dir) = service("retry");
        let l = |key: &str| Link { key: key.into(), ..link() };
        s.publish(&Blind::default(), &l("good"), Ok(vec![]));
        let jobs: BTreeMap<_, _> = ["good", "unopened"].map(|key| {
            let (tx, rx) = channel();
            lock(&s.links).insert(key.into(), tx);
            (key, rx)
        }).into();
        let asked = || jobs.iter().filter(|(_, rx)| matches!(rx.try_recv(), Ok(Job::Retry))).map(|(key, _)| *key).collect::<Vec<_>>();
        s.retry(None);
        assert_eq!(asked(), ["unopened"]);
        s.publish(&Blind::default(), &l("good"), Err(Error::Offline));
        s.retry(None);
        assert_eq!(asked(), ["good", "unopened"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// With a connected device, of which only what the page asks for is attended.
    pub(crate) fn served(name: &str, open: fn() -> Box<dyn Driver>) -> (Arc<Service>, std::path::PathBuf) {
        let (s, dir) = service(name);
        let (s, (tx, rx), (ready, wait)) = (Arc::new(s), channel(), channel());
        lock(&s.links).insert(link().key, tx);
        let me = s.clone();
        thread::spawn(move || {
            let (mut d, l) = (open(), link());
            me.restore(d.as_mut(), &l);
            let _ = ready.send(());
            for job in rx {
                match job {
                    Job::Set { id, value, reply, .. } => drop(reply.send(me.set(d.as_mut(), &l, &id, &value))),
                    Job::Turn { id, how, reply, .. } => drop(reply.send(me.turn(d.as_mut(), &l, &id, &how))),
                    Job::Profile { op, reply, .. } => drop(reply.send(me.profile(d.as_mut(), &l, op))),
                    Job::Reset { reply, .. } => drop(reply.send(me.reset(d.as_mut(), &l))),
                    Job::Undo { reply, .. } => drop(reply.send(me.step_back(d.as_mut(), &l))),
                    Job::Save { reply, .. } => drop(reply.send(Ok(me.save_all(d.as_mut(), &l)))),
                    Job::Apply => me.restore(d.as_mut(), &l),
                    _ => {}
                }
            }
        });
        wait.recv().unwrap();
        (s, dir)
    }

    fn link() -> Link {
        Link { key: "k".into(), open: |_, _, _| Err(Error::Offline) }
    }

    #[test]
    fn imported_while_off_can_be_undone() {
        let (s, dir) = service("import");
        s.import(serde_json::from_value(json!({"version": 1, "devices": {"fake": {"name": "Fake", "settings": {"a": true, "b": 5}}}})).unwrap()).unwrap();
        let mut f = Fake { a: false, b: 1, writes: vec![] };
        s.restore(&mut f, &link());
        assert_eq!((f.a, f.b), (true, 5));
        s.reset(&mut f, &link()).unwrap();
        assert_eq!((f.a, f.b), (false, 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The settings file of 0.1.0-alpha.9, which did not know where the keys of this keyboard are.
    #[test]
    fn a_keyboard_that_gets_its_definition_keeps_what_was_saved() {
        use crate::via::tests::{bought, state};
        let (s, dir) = service("definition");
        drop(s);
        let file = dir.join("config.json");
        let saved = json!({"version": 1, "app": "0.1.0-alpha.9", "devices": {"cb00-1337": {
            "name": "1337",
            "settings": {"glow_effect": 7, "glow_brightness": 40, "glow_hue": 120, "glow_saturation": 50, "back_brightness": 20},
            "original": {"back_brightness": 100.0, "back_effect": 0.0, "glow_brightness": 100.0, "glow_effect": 1.0, "glow_hue": 10.0, "glow_saturation": 100.0, "glow_speed": 0.0},
            "profiles": {"Night": {"back_brightness": 0.0, "back_effect": 1.0, "glow_brightness": 10.0, "glow_effect": 200.0, "glow_hue": 3.0, "glow_saturation": 100.0, "glow_speed": 2.0}},
        }}});
        let run = |known: bool| {
            std::fs::write(&file, saved.to_string()).unwrap();
            let s = Service::new(Store::open(file.clone()).unwrap());
            let mut k = bought(known);
            let mut states = vec![];
            s.restore(&mut k, &link());
            states.push(state(&k));
            assert_eq!(s.look(|c| c.devices["cb00-1337"].settings["glow_effect"].clone()), 7);
            s.profile(&mut k, &link(), ProfileOp::Load("Night".into())).unwrap();
            states.push(state(&k));
            assert!(s.look(|c| c.devices["cb00-1337"].profiles["Night"].len()) == 7);
            s.reset(&mut k, &link()).unwrap();
            states.push(state(&k));
            states
        };
        let (before, after) = (run(false), run(true));
        assert_eq!(before, after);
        assert_eq!((after[0].0[&(2, 2)][0], after[1].0[&(2, 2)][0], &after[2]), (7, 200, &state(&bought(true))), "and no key is written");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reset_returns_to_the_first_profile_as_it_was() {
        let (s, dir) = service("first-profile");
        let mut d = Memory { profile: 1, x: 5, slot: 0 };
        s.set(&mut d, &link(), "profile", &json!(3)).unwrap();
        s.set(&mut d, &link(), "x", &json!(31)).unwrap();
        s.reset(&mut d, &link()).unwrap();
        assert_eq!((d.profile, d.x), (1, 5));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Mouse with three onboard profiles of up to three DPI stages. Its button changes profile without telling anyone.
    struct Onboard {
        at: usize,
        dpi: [Vec<u64>; 3],
    }
    impl Driver for Onboard {
        fn id(&self) -> String {
            "onboard".into()
        }
        fn name(&self) -> String {
            "Onboard".into()
        }
        fn category(&self) -> &'static str {
            "mouse"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            let s = |id, value: u64| Setting { id, group: "", label: "".into(), kind: Kind::Range { min: 0.0, max: 9.0, step: 1.0, unit: "" }, value: value.into(), help: "" };
            let d = &self.dpi[self.at];
            Ok([s("profile", self.at as u64), s("stages", d.len() as u64)].into_iter().chain(["d1", "d2", "d3"].into_iter().zip(d).map(|(id, v)| s(id, *v))).collect())
        }
        fn write(&mut self, id: &str, v: &Value) -> Result<()> {
            let n = v.as_u64().ok_or(Error::Offline)?;
            let d = &mut self.dpi[self.at];
            match id {
                "profile" => self.at = n as usize,
                "stages" => d.resize(n as usize, 9),
                _ => d[id[1..].parse::<usize>().unwrap() - 1] = n,
            }
            Ok(())
        }
        fn stored(&self, id: &str) -> bool {
            id == "profile"
        }
        fn reloads(&self, id: &str) -> bool {
            id == "profile"
        }
    }

    #[test]
    fn each_onboard_profile_keeps_its_own() {
        let (s, dir) = service("onboard");
        let l = link();
        let factory = [vec![1, 2, 3], vec![4, 5, 6], vec![7]];
        let mut d = Onboard { at: 0, dpi: factory.clone() };
        s.set(&mut d, &l, "d1", &json!(8)).unwrap();
        // Another profile, chosen with the button: reconnecting must not write the values of the first.
        d.at = 1;
        s.restore(&mut d, &l);
        assert_eq!((d.at, &d.dpi), (1, &[vec![8, 2, 3], vec![4, 5, 6], vec![7]]));
        s.set(&mut d, &l, "stages", &json!(1)).unwrap();
        s.set(&mut d, &l, "stages", &json!(2)).unwrap();
        s.set(&mut d, &l, "d2", &json!(0)).unwrap();
        assert_eq!(d.dpi[1], [4, 0]);
        // Back to the first, which was not touched since.
        d.at = 0;
        s.restore(&mut d, &l);
        assert_eq!((d.at, &d.dpi[0]), (0, &vec![8, 2, 3]));
        // Restoring reaches every profile it changed and stays where the owner is.
        s.reset(&mut d, &l).unwrap();
        assert_eq!((d.at, &d.dpi), (0, &factory));
        assert!(lock(&s.store).config.devices["onboard"].onboard.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Two onboard profiles with their own "x", a "common" setting, and "ram", which the device never reports.
    struct Mixed {
        at: usize,
        x: [u64; 2],
        common: u64,
        slots: [u64; 2],
        /// It stops accepting "x".
        stuck: bool,
    }
    impl Driver for Mixed {
        fn id(&self) -> String {
            "mixed".into()
        }
        fn name(&self) -> String {
            "Mixed".into()
        }
        fn category(&self) -> &'static str {
            "keyboard"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            let s = |id, value: Value| Setting { id, group: "", label: id.into(), kind: Kind::Range { min: 0.0, max: 9.0, step: 1.0, unit: "" }, value, help: "" };
            Ok(vec![s("profile", json!(self.at)), s("x", json!(self.x[self.at])), s("common", json!(self.common)), s("ram", Value::Null)])
        }
        fn write(&mut self, id: &str, v: &Value) -> Result<()> {
            let n = v.as_u64().ok_or(Error::Offline)?;
            match id {
                "profile" if n > 1 => return invalid("unknown profile"),
                "profile" => self.at = n as usize,
                "x" if self.stuck => return invalid("stuck"),
                "x" => self.x[self.at] = n,
                "common" => self.common = n,
                _ => {}
            }
            Ok(())
        }
        fn stored(&self, id: &str) -> bool {
            id == "profile"
        }
        fn reloads(&self, id: &str) -> bool {
            id == "profile"
        }
        fn per_profile(&self, id: &str) -> bool {
            id != "common"
        }
        fn slots(&self) -> u8 {
            2
        }
        fn read_slot(&mut self, slot: u8) -> Result<Map<String, Value>> {
            Ok(Map::from_iter([("x".into(), self.slots[slot as usize - 1].into())]))
        }
        fn write_slot(&mut self, slot: u8, s: &Map<String, Value>) -> Result<()> {
            self.slots[slot as usize - 1] = s["x"].as_u64().ok_or(Error::Offline)?;
            Ok(())
        }
    }

    fn mixed() -> Mixed {
        Mixed { at: 0, x: [1, 2], common: 3, slots: [4, 5], stuck: false }
    }

    #[test]
    fn common_settings_are_undone_once_and_follow_every_profile() {
        let (s, dir) = service("common");
        let l = link();
        let mut d = mixed();
        s.set(&mut d, &l, "common", &json!(6)).unwrap();
        d.at = 1;
        s.set(&mut d, &l, "common", &json!(7)).unwrap();
        s.set(&mut d, &l, "x", &json!(8)).unwrap();
        // It loses the common one when unplugged, and the owner is in the other profile.
        (d.common, d.at) = (3, 0);
        s.restore(&mut d, &l);
        assert_eq!((d.at, d.x, d.common), (0, [1, 8], 7));
        s.profile(&mut d, &l, ProfileOp::Store(1)).unwrap();
        assert_eq!(d.slots, [1, 5]);
        s.reset(&mut d, &l).unwrap();
        assert_eq!((d.at, d.x, d.common, d.slots), (0, [1, 2], 3, [4, 5]));
        let saved = lock(&s.store).config.devices["mixed"].clone();
        assert!(saved.original.is_empty() && saved.onboard.is_empty() && saved.memory.is_empty() && saved.settings.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_import_reaches_its_own_profile() {
        let (a, dir_a) = service("import-a");
        let (b, dir_b) = service("import-b");
        let l = link();
        let mut d = Mixed { at: 1, ..mixed() };
        a.set(&mut d, &l, "x", &json!(9)).unwrap();
        let mut d = mixed();
        b.import(a.export()).unwrap();
        b.restore(&mut d, &l);
        assert_eq!((d.at, d.x), (1, [1, 9]));
        // Only the first time: later the owner decides.
        d.at = 0;
        b.restore(&mut d, &l);
        assert_eq!((d.at, d.x), (0, [1, 9]));
        b.reset(&mut d, &l).unwrap();
        assert_eq!((d.at, d.x), (0, [1, 2]));
        [dir_a, dir_b].iter().for_each(|p| std::fs::remove_dir_all(p).unwrap());
    }

    /// What changes in a profile is lost when it loads another one.
    struct Volatile {
        at: usize,
        x: u64,
        stages: u64,
        /// Someone presses its profile button right after the next change.
        press: bool,
        /// It goes to sleep right after the next change.
        sleepy: bool,
        off: bool,
    }
    impl Volatile {
        fn new() -> Self {
            Volatile { at: 0, x: 1, stages: 3, press: false, sleepy: false, off: false }
        }
        fn load(&mut self, at: usize) {
            (self.at, self.x) = (at, at as u64 + 1);
        }
    }
    impl Driver for Volatile {
        fn id(&self) -> String {
            "volatile".into()
        }
        fn name(&self) -> String {
            "Volatile".into()
        }
        fn category(&self) -> &'static str {
            "keyboard"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            if self.off {
                return Err(Error::Offline);
            }
            let s = |id, value: u64| Setting { id, group: "", label: id.into(), kind: Kind::Range { min: 0.0, max: 9.0, step: 1.0, unit: "" }, value: json!(value), help: "" };
            let mut out = vec![s("profile", self.at as u64), s("stages", self.stages), s("x", self.x), s("fixed", 0)];
            if self.stages > 2 {
                out.push(s("third", 7));
            }
            Ok(out)
        }
        fn write(&mut self, id: &str, v: &Value) -> Result<()> {
            let n = v.as_u64().filter(|n| *n < 10).ok_or(Error::Invalid("too much".into()))?;
            match id {
                "profile" => self.load(n as usize),
                "stages" => self.stages = n,
                "x" => self.x = n,
                _ => {}
            }
            if std::mem::take(&mut self.press) {
                self.load(1 - self.at);
            }
            self.off = std::mem::take(&mut self.sleepy);
            Ok(())
        }
        fn stored(&self, id: &str) -> bool {
            id == "profile"
        }
        fn reloads(&self, id: &str) -> bool {
            id == "profile"
        }
    }

    #[test]
    fn each_profile_keeps_what_was_chosen_in_it() {
        let (s, dir) = service("chosen");
        let l = link();
        let mut d = Volatile::new();
        s.set(&mut d, &l, "x", &json!(9)).unwrap();
        d.load(1);
        s.profile(&mut d, &l, ProfileOp::Save("p".into())).unwrap();
        assert!(s.set(&mut d, &l, "x", &json!(77)).is_err());
        s.set(&mut d, &l, "x", &json!(8)).unwrap();
        for (at, x) in [(0, 9), (1, 8)] {
            d.load(at);
            s.restore(&mut d, &l);
            assert_eq!((d.at, d.x), (at, x));
        }
        s.reset(&mut d, &l).unwrap();
        assert_eq!((d.at, d.x), (0, 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_rejected_value_leaves_nothing_to_restore() {
        let (s, dir) = service("rejected");
        let mut d = Volatile::new();
        assert!(s.set(&mut d, &link(), "x", &json!(77)).is_err());
        assert!(!s.changed("volatile"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn its_profile_button_stops_what_was_being_applied() {
        let (s, dir) = service("button");
        let l = link();
        let mut d = Volatile::new();
        s.set(&mut d, &l, "x", &json!(9)).unwrap();
        s.set(&mut d, &l, "stages", &json!(2)).unwrap();
        s.profile(&mut d, &l, ProfileOp::Save("p".into())).unwrap();
        s.reset(&mut d, &l).unwrap();
        d.press = true;
        assert!(matches!(s.profile(&mut d, &l, ProfileOp::Load("p".into())), Err(Error::Rejected(_))));
        assert_eq!((d.at, d.x), (1, 2), "nothing more was written to the other profile");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn asleep_after_a_change_keeps_every_original() {
        let (s, dir) = service("asleep");
        let l = link();
        let mut d = Volatile { sleepy: true, ..Volatile::new() };
        assert!(matches!(s.set(&mut d, &l, "stages", &json!(2)), Err(Error::Offline)));
        assert_eq!(lock(&s.store).config.devices["volatile"].onboard["0"]["third"], 7);
        d.off = false;
        s.reset(&mut d, &l).unwrap();
        assert!(d.stages == 3 && !s.changed("volatile"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Its rate makes it reconnect. The curve could reach 12 dB in another version.
    struct Reconnects {
        rate: u64,
        gone: bool,
        curve: Value,
    }

    impl Driver for Reconnects {
        fn id(&self) -> String {
            "reconnects".into()
        }
        fn name(&self) -> String {
            "Reconnects".into()
        }
        fn category(&self) -> &'static str {
            "keyboard"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            if self.gone {
                return Err(Error::Io("gone".into()));
            }
            let s = |id, kind, value| Setting { id, group: "", label: id.into(), kind, value, help: "" };
            Ok(vec![s("rate", Kind::Range { min: 1.0, max: 8.0, step: 1.0, unit: "" }, json!(self.rate)), s("eq", Kind::Bands { labels: vec!["1".into(), "2".into()], min: -8, max: 8 }, Value::Null)])
        }
        fn write(&mut self, id: &str, v: &Value) -> Result<()> {
            if id == "rate" {
                (self.rate, self.gone) = (v.as_u64().unwrap(), true);
            } else if v.as_array().unwrap().iter().any(|g| g.as_f64().unwrap().abs() > 8.0) {
                return invalid("too much");
            } else {
                self.curve = v.clone();
            }
            Ok(())
        }
    }

    #[test]
    fn a_rate_that_reconnects_is_kept_and_an_old_curve_still_moves() {
        let (s, dir) = with_saved("reconnects", json!({"name": "R", "settings": {"rate": 1, "eq": [12, -12]}}));
        let l = link();
        s.alter(|c| { let d = c.devices.remove("strict").unwrap(); c.devices.insert("reconnects".into(), d); Ok(()) }).unwrap();
        let mut d = Reconnects { rate: 1, gone: false, curve: Value::Null };
        let r = d.read();
        s.publish(&d, &l, r);
        assert_eq!(s.views()["reconnects"].settings[1].value, json!([8, -8]));
        s.set(&mut d, &l, "eq", &json!([12, 3])).unwrap();
        assert_eq!(d.curve, json!([8, 3]));
        s.set(&mut d, &l, "rate", &json!(8)).unwrap();
        assert_eq!(s.saved(&d).settings["rate"], json!(8));
        d.gone = false;
        s.restore(&mut d, &l);
        assert_eq!(d.rate, 8);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_import_that_does_not_fit_is_tried_once() {
        let (s, dir) = service("misfit");
        let l = link();
        let mut d = Volatile::new();
        s.import(serde_json::from_value(json!({"version": 1, "devices": {"volatile": {"name": "V", "slot": "1", "settings": {"x": 9, "fixed": 5}}}})).unwrap()).unwrap();
        s.restore(&mut d, &l);
        assert_eq!((d.at, d.x), (1, 9));
        d.load(0);
        s.restore(&mut d, &l);
        assert_eq!((d.at, d.x), (0, 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nothing_unread_moves_to_another_profile() {
        let (s, dir) = service("unread");
        let l = link();
        let mut d = mixed();
        s.set(&mut d, &l, "ram", &json!(5)).unwrap();
        d.at = 1;
        s.set(&mut d, &l, "x", &json!(4)).unwrap();
        assert_eq!(lock(&s.store).config.devices["mixed"].settings, *json!({"x": 4}).as_object().unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_reset_says_so_and_can_be_repeated() {
        let (s, dir) = service("stuck");
        let l = link();
        let mut d = mixed();
        s.set(&mut d, &l, "x", &json!(4)).unwrap();
        d.stuck = true;
        assert!(matches!(s.reset(&mut d, &l), Err(Error::Rejected(e)) if e == "x could not be restored"));
        d.stuck = false;
        s.reset(&mut d, &l).unwrap();
        assert_eq!(d.x, [1, 2]);
        // An active profile that does not exist still leaves the controls in view.
        s.import(serde_json::from_value(json!({"version": 1, "devices": {"mixed": {"name": "M", "settings": {"profile": 7}}}})).unwrap()).unwrap();
        s.restore(&mut d, &l);
        let v = &s.views()["mixed"];
        assert!(v.error.is_some() && v.settings.len() == 4);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_was_saved_with_wider_limits_goes_to_the_nearest() {
        let bands = Kind::Bands { labels: vec!["1".into(), "2".into()], min: -8, max: 8 };
        assert_eq!(nearest(&bands, &json!([-12.0, 3.5])), json!([-8, 3.5]));
        let dpi = Kind::Range { min: 100.0, max: 26000.0, step: 50.0, unit: "" };
        assert_eq!([json!(30000), json!(50), json!(800), Value::Null, json!("x")].map(|v| nearest(&dpi, &v)), [json!(26000), json!(100), json!(800), Value::Null, json!("x")]);
        assert_eq!(nearest(&Kind::Toggle, &json!(9)), json!(9));
    }

    #[test]
    fn applying_reaches_settings_that_appear() {
        let mut d = Onboard { at: 2, dpi: [vec![], vec![], vec![7]] };
        let now = d.read().unwrap();
        apply(&mut d, now, json!({"stages": 3, "d3": 5}).as_object().unwrap()).unwrap();
        assert_eq!(d.dpi[2], [7, 9, 5]);
    }

    #[test]
    fn reset_undoes_what_depends_on_another_setting() {
        let (s, dir) = service("gated");
        let mut f = Fake { a: true, b: 1, writes: vec![] };
        s.set(&mut f, &link(), "b", &json!(5)).unwrap();
        s.set(&mut f, &link(), "a", &json!(false)).unwrap();
        s.reset(&mut f, &link()).unwrap();
        assert_eq!((f.a, f.b), (true, 1));
        assert!(lock(&s.store).config.devices["fake"].original.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_rejected_setting_does_not_hide_the_rest() {
        let (s, dir) = service("rejected-rest");
        lock(&s.store).config.devices.entry("fake".into()).or_default().settings.insert("b".into(), json!(7));
        s.restore(&mut Fake { a: true, b: 1, writes: vec![] }, &link());
        let v = &s.views()["fake"];
        assert!(v.error.is_some() && v.settings.len() == 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The handle of the first open fails once the device has been unplugged.
    struct Handle(bool);
    impl Driver for Handle {
        fn id(&self) -> String {
            "handle".into()
        }
        fn name(&self) -> String {
            "Handle".into()
        }
        fn category(&self) -> &'static str {
            "mouse"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            if self.0 { Err(Error::Io("not connected".into())) } else { Ok(vec![]) }
        }
        fn write(&mut self, _: &str, _: &Value) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn devices_follow_the_user_in_front() {
        use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
        static HERE: AtomicBool = AtomicBool::new(false);
        static OPENED: AtomicU32 = AtomicU32::new(0);
        let (mut s, dir) = service("sessions");
        s.here = || HERE.load(SeqCst);
        let s = Arc::new(s);
        let (tx, rx) = channel();
        let me = s.clone();
        let open = |_: &HidApi, _: &[DeviceInfo], _: &str| {
            OPENED.fetch_add(1, SeqCst);
            Ok(vec![Box::new(Handle(false)) as Box<dyn Driver>])
        };
        let t = thread::spawn(move || me.work(&Link { key: "k".into(), open }, &[], &rx));
        tx.send(Job::Refresh).unwrap();
        thread::sleep(Duration::from_millis(1500));
        assert_eq!(OPENED.load(SeqCst), 0);
        for times in 1..=2 {
            HERE.store(true, SeqCst);
            thread::sleep(Duration::from_millis(1500));
            assert_eq!(OPENED.load(SeqCst), times);
            HERE.store(false, SeqCst);
            thread::sleep(Duration::from_millis(1500));
        }
        tx.send(Job::Gone).unwrap();
        t.join().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_loose_cable_is_looked_at_less_often() {
        assert_eq!([0, 3, 4, 10, u32::MAX].map(|n| settle(n).as_millis()), [500, 500, 1000, 4000, 4000]);
    }

    #[test]
    fn nothing_stays_after_many_reconnections() {
        let (s, dir) = service("reconnections");
        let s = Arc::new(s);
        let open = |_: &HidApi, _: &[DeviceInfo], _: &str| Ok(vec![Box::new(Handle(false)) as Box<dyn Driver>]);
        let found = |keys: &[&str]| keys.iter().map(|k| Link { key: k.to_string(), open }).collect();
        for i in 0..300 {
            s.follow(found(&["a", "b"]), &[]);
            s.follow(found(if i % 2 == 0 { &[] } else { &["b"] }), &[]);
        }
        s.follow(vec![], &[]);
        let end = Instant::now() + Duration::from_secs(20);
        let left = || (Arc::strong_count(&s), lock(&s.views).len(), lock(&s.links).len());
        while left() != (1, 0, 0) && Instant::now() < end {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(left(), (1, 0, 0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_reading_answers_all_those_asked_for() {
        static READS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        /// It takes its time to not answer.
        struct Mute;
        impl Driver for Mute {
            fn id(&self) -> String {
                "mute".into()
            }
            fn name(&self) -> String {
                "Mute".into()
            }
            fn category(&self) -> &'static str {
                "mouse"
            }
            fn read(&mut self) -> Result<Vec<Setting>> {
                READS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                thread::sleep(Duration::from_millis(100));
                Err(Error::Offline)
            }
            fn write(&mut self, _: &str, _: &Value) -> Result<()> {
                Err(Error::Offline)
            }
        }
        let (s, dir) = service("mute");
        let (tx, rx) = channel();
        (0..30).for_each(|_| tx.send(Job::Refresh).unwrap());
        tx.send(Job::Gone).unwrap();
        s.work(&Link { key: "k".into(), open: |_, _, _| Ok(vec![Box::new(Mute)]) }, &[], &rx);
        // On opening, and once for the rest.
        assert_eq!(READS.load(std::sync::atomic::Ordering::SeqCst), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What it says, how often it was read whole and how often only its battery.
    #[derive(Default)]
    struct Cell {
        level: String,
        profile: u8,
        gone: Option<Error>,
        refuses: bool,
        whole: u32,
        alone: u32,
    }

    impl Cell {
        fn orders(&self) -> (u32, u32) {
            (self.whole, self.alone)
        }
    }

    struct Wireless(Arc<Mutex<Cell>>);

    impl Driver for Wireless {
        fn id(&self) -> String {
            "wireless".into()
        }
        fn name(&self) -> String {
            "Wireless".into()
        }
        fn category(&self) -> &'static str {
            "mouse"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            let mut c = lock(&self.0);
            c.whole += 1;
            let s = |id, value| Setting { id, group: "", label: "".into(), kind: Kind::Info, value, help: "" };
            c.gone.clone().map_or_else(|| Ok(vec![s("profile", json!(c.profile)), s("battery", json!(c.level))]), Err)
        }
        fn read_battery(&mut self, last: &[Setting]) -> Result<Option<Vec<Setting>>> {
            let mut c = lock(&self.0);
            c.alone += 1;
            match &c.gone {
                Some(e) => Err(e.clone()),
                None if c.refuses => Err(Error::Rejected("no".into())),
                None => Ok(recharged(last, [("profile", json!(c.profile)), ("battery", json!(c.level))])),
            }
        }
        fn write(&mut self, _: &str, _: &Value) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_battery_alone_shows_the_same() {
        let (light, dir) = service("battery_light");
        let (heavy, other) = service("battery_heavy");
        let cell = Arc::new(Mutex::new(Cell { level: "80 %".into(), profile: 1, ..Default::default() }));
        let mut d = Wireless(cell.clone());
        let r = d.read();
        [&light, &heavy].iter().for_each(|s| s.publish(&d, &link(), r.clone()));
        let off = Some(Error::Offline);
        let gone = Some(Error::Io("gone".into()));
        let mut alerts = 0;
        // What happens, and how many readings it takes: whole and of the battery.
        for (level, profile, now, refuses, whole, alone) in [
            ("79 %", 1, None, false, 0, 1), ("79 %, charging", 1, None, false, 0, 1), ("100 %, charging", 1, None, false, 0, 1), ("15 %", 1, None, false, 0, 1),
            // Its own button.
            ("15 %", 2, None, false, 1, 1),
            ("14 %", 2, None, true, 1, 1),
            // It sleeps, goes on sleeping and comes back.
            ("14 %", 2, off.clone(), false, 0, 1), ("14 %", 2, off, false, 1, 0), ("13 %", 2, None, false, 1, 0), ("12 %", 2, None, false, 0, 1),
            ("12 %", 2, gone, false, 0, 1), ("90 %", 2, None, false, 1, 0),
            // Without a level there is nothing to compare.
            ("Charging", 2, None, false, 0, 1), ("50 %", 2, None, false, 1, 0),
        ] {
            *lock(&cell) = Cell { level: level.into(), profile, gone: now, refuses, whole: 0, alone: 0 };
            light.recharge(&mut d, &link());
            let done = lock(&cell).orders();
            assert_eq!(done, (whole, alone), "{level}");
            let r = d.read();
            heavy.publish(&d, &link(), r);
            let seen = |s: &Service| {
                let v = &lock(&s.views)["wireless"];
                (json!(v), v.offline, v.broken, control::battery(v))
            };
            assert_eq!(seen(&light), seen(&heavy), "{level}");
            let told = (light.newly_low(20), light.newly_full());
            assert_eq!(told, (heavy.newly_low(20), heavy.newly_full()), "{level}");
            alerts += told.0.len() + told.1.len();
        }
        assert!(alerts >= 2);
        [dir, other].iter().for_each(|d| std::fs::remove_dir_all(d).unwrap());
    }

    #[test]
    fn whoever_looks_gets_a_whole_reading() {
        let (s, dir) = service("battery_looked_at");
        let (tx, rx) = channel();
        lock(&s.links).insert("k".into(), tx);
        let cell = Arc::new(Mutex::new(Cell { level: "80 %".into(), profile: 1, ..Default::default() }));
        let mut d = Wireless(cell.clone());
        let r = d.read();
        s.publish(&d, &link(), r);
        s.catch_up();
        assert!(rx.try_recv().is_err());
        s.recharge(&mut d, &link());
        // Once, however many look.
        s.sections();
        s.catch_up();
        assert!(matches!(rx.try_recv(), Ok(Job::Refresh)) && rx.try_recv().is_err());
        // The one that was read whole in the end, or that does not answer, has nothing left.
        lock(&cell).profile = 2;
        s.recharge(&mut d, &link());
        lock(&cell).gone = Some(Error::Offline);
        s.recharge(&mut d, &link());
        s.catch_up();
        assert!(rx.try_recv().is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_dead_handle_is_opened_again() {
        static OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let (s, dir) = service("replug");
        let s = Arc::new(s);
        let (tx, rx) = channel();
        let me = s.clone();
        let open = |_: &HidApi, _: &[DeviceInfo], _: &str| Ok(vec![Box::new(Handle(!OPENED.swap(true, std::sync::atomic::Ordering::SeqCst))) as Box<dyn Driver>]);
        let t = thread::spawn(move || me.work(&Link { key: "k".into(), open }, &[], &rx));
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while lock(&s.views).get("handle").is_none_or(|v| v.broken) {
            assert!(std::time::Instant::now() < end);
            thread::sleep(Duration::from_millis(50));
        }
        tx.send(Job::Gone).unwrap();
        t.join().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn profiles() {
        let dir = std::env::temp_dir().join(format!("allperipheral-profiles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = Service::new(Store::open(dir.join("config.json")).unwrap());
        let l = Link { key: "l".into(), open: |_, _, _| Err(Error::Offline) };
        let mut d = Memory { profile: 1, x: 5, slot: 7 };
        let saved = |s: &Service| lock(&s.store).config.devices["memory"].clone();

        s.set(&mut d, &l, "x", &json!(6)).unwrap();
        s.profile(&mut d, &l, ProfileOp::Save(" one ".into())).unwrap();
        assert_eq!(saved(&s).profiles["one"], *json!({"x": 6}).as_object().unwrap());
        s.set(&mut d, &l, "x", &json!(8)).unwrap();
        assert!(!s.views()["memory"].profiles["one"]);
        s.profile(&mut d, &l, ProfileOp::Load("one".into())).unwrap();
        assert!(d.x == 6 && saved(&s).settings["x"] == 6 && s.views()["memory"].profiles["one"]);

        // Switching onboard profiles does not keep the previous one's values saved.
        s.set(&mut d, &l, "profile", &json!(3)).unwrap();
        assert!(d.x == 30 && !saved(&s).settings.contains_key("x") && saved(&s).others["1"]["x"] == 6);

        s.profile(&mut d, &l, ProfileOp::Store(1)).unwrap();
        d.x = 31;
        s.profile(&mut d, &l, ProfileOp::Store(1)).unwrap();
        assert!(d.slot == 31 && saved(&s).profiles["Copy of onboard profile 1"]["x"] == 7);

        s.profile(&mut d, &l, ProfileOp::Delete("one".into())).unwrap();
        assert!(!saved(&s).profiles.contains_key("one"));
        for op in [ProfileOp::Load("one".into()), ProfileOp::Save("  ".into()), ProfileOp::Save("a\n".repeat(2)), ProfileOp::Save("x".repeat(61))] {
            assert!(matches!(s.profile(&mut d, &l, op), Err(Error::Invalid(_))));
        }

        // Restoring loads the profile first and then the original values.
        lock(&s.store).config.devices.get_mut("memory").unwrap().original.insert("other".into(), json!(1));
        assert!(matches!(s.reset(&mut d, &l), Err(Error::Rejected(e)) if e == "other could not be restored"), "what is not in view was not restored");
        assert_eq!((d.profile, d.x, saved(&s).original["other"].clone()), (1, 5, json!(1)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Onboard profiles 0 and 1 load their own "x" and "light", which cannot be read from them. "all" is common.
    /// "dpi" is only accepted in managed mode, and leaving it loads another.
    #[derive(Default)]
    struct Board {
        at: usize,
        x: u64,
        all: u64,
        light: Value,
        managed: bool,
        dpi: u64,
        hook: Option<Box<dyn FnOnce()>>,
    }
    impl Driver for Board {
        fn id(&self) -> String {
            "board".into()
        }
        fn name(&self) -> String {
            "Board".into()
        }
        fn category(&self) -> &'static str {
            "keyboard"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            let s = |id, value| Setting { id, group: "", label: "".into(), kind: Kind::Range { min: 0.0, max: 9999.0, step: 1.0, unit: "" }, value, help: "" };
            Ok(vec![s("profile", json!(self.at)), s("x", json!(self.x)), s("all", json!(self.all)), s("light", self.light.clone()), s("managed", json!(self.managed)), s("dpi", json!(self.dpi))])
        }
        fn write(&mut self, id: &str, v: &Value) -> Result<()> {
            if let Some(f) = self.hook.take() {
                f();
            }
            let n = v.as_u64().unwrap_or(0);
            match id {
                "profile" => (self.at, self.x, self.light) = (n as usize, n + 1, json!("stored")),
                "x" => self.x = n,
                "all" => self.all = n,
                "light" if v.is_null() => return invalid("null"),
                "light" => self.light = v.clone(),
                "managed" => {
                    self.managed = v == true;
                    self.dpi = if self.managed { self.dpi } else { 800 };
                }
                _ if !self.managed => return invalid("not managed"),
                _ => self.dpi = n,
            }
            Ok(())
        }
        fn stored(&self, id: &str) -> bool {
            id == "profile"
        }
        fn reloads(&self, id: &str) -> bool {
            id == "profile"
        }
        fn per_profile(&self, id: &str) -> bool {
            matches!(id, "x" | "light")
        }
        fn slots(&self) -> u8 {
            1
        }
        fn read_slot(&mut self, _: u8) -> Result<Map<String, Value>> {
            Ok(Map::from_iter([("light".into(), Value::Null)]))
        }
        fn write_slot(&mut self, _: u8, _: &Map<String, Value>) -> Result<()> {
            Ok(())
        }
    }

    fn board() -> Board {
        Board { x: 1, all: 1, light: json!("stored"), dpi: 1600, ..Default::default() }
    }

    fn file(slot: &str, x: u64) -> Config {
        serde_json::from_value(json!({"version": 1, "devices": {"board": {"name": "Board", "slot": slot, "settings": {"x": x}}}})).unwrap()
    }

    #[test]
    fn imports_with_onboard_profiles() {
        let (s, dir) = service("import-slots");
        let l = link();
        let mut d = board();
        s.set(&mut d, &l, "all", &json!(7)).unwrap();
        s.set(&mut d, &l, "profile", &json!(1)).unwrap();
        s.set(&mut d, &l, "x", &json!(9)).unwrap();
        let copy = s.export();
        s.set(&mut d, &l, "x", &json!(5)).unwrap();
        s.set(&mut d, &l, "profile", &json!(0)).unwrap();
        s.set(&mut d, &l, "x", &json!(4)).unwrap();
        s.import(copy).unwrap();
        s.restore(&mut d, &l);
        assert_eq!((d.at, d.x), (1, 9), "what the file has wins");

        s.import(file("0", 3)).unwrap();
        s.restore(&mut d, &l);
        let mut d = board();
        s.restore(&mut d, &l);
        assert_eq!((d.at, d.x, d.all), (0, 3, 7), "what all profiles share is still applied");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_import_during_another() {
        let (s, dir) = service("import-twice");
        let s = Arc::new(s);
        let me = s.clone();
        s.import(file("0", 4)).unwrap();
        let mut d = Board { hook: Some(Box::new(move || me.import(file("1", 9)).unwrap())), ..board() };
        s.restore(&mut d, &link());
        s.restore(&mut d, &link());
        assert_eq!((d.at, d.x), (1, 9));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_refused_import_changes_nothing() {
        let (s, dir) = service("import-refused");
        let many: Map<String, Value> = (0..=MAX_PROFILES).map(|i| (i.to_string(), json!({}))).collect();
        let events = json!([{"t": "down", "key": 4}, {"t": "up", "key": 4}]);
        let c = json!({"version": 1, "devices": {"board": {"name": "Board", "profiles": many}}, "soft": {"on": false, "macros": [{"id": 1, "name": "x", "events": events}]}});
        assert!(s.import(serde_json::from_value(c).unwrap()).is_err());
        assert!(s.export().soft.macros.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_was_chosen_in_each_onboard_profile() {
        let (s, dir) = service("chosen-slots");
        let l = link();
        let mut d = board();
        s.set(&mut d, &l, "x", &json!(9)).unwrap();
        s.set(&mut d, &l, "light", &json!("red")).unwrap();
        s.set(&mut d, &l, "profile", &json!(1)).unwrap();
        assert_eq!(d.x, 2);
        s.set(&mut d, &l, "profile", &json!(0)).unwrap();
        assert_eq!((d.x, &d.light), (9, &json!("red")));

        // The copy of a profile with a light that cannot be read does not erase the chosen one.
        s.profile(&mut d, &l, ProfileOp::Store(1)).unwrap();
        s.profile(&mut d, &l, ProfileOp::Load("Copy of onboard profile 1".into())).unwrap();
        assert_eq!(s.saved(&d).settings["light"], "red");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn restoring_loads_another_stage() {
        let (s, dir) = service("stage");
        let l = link();
        let mut d = board();
        s.set(&mut d, &l, "managed", &json!(true)).unwrap();
        s.set(&mut d, &l, "dpi", &json!(3200)).unwrap();
        s.reset(&mut d, &l).unwrap();
        assert!(!d.managed && !s.changed("board"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn settings_that_cannot_be_read() {
        let dir = std::env::temp_dir().join(format!("allperipheral-null-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = Service::new(Store::open(dir.join("config.json")).unwrap());
        let l = Link { key: "l".into(), open: |_, _, _| Err(Error::Offline) };
        let shown = |s: &Service| s.views()["blind"].settings.iter().map(|s| s.value.clone()).collect::<Vec<_>>();
        let mut d = Blind::default();

        s.restore(&mut d, &l);
        assert!(d.writes.is_empty());
        assert_eq!(shown(&s), [json!(null), json!(null)]);

        s.set(&mut d, &l, "tone", &json!(4)).unwrap();
        s.set(&mut d, &l, "eq", &json!([1, -1])).unwrap();
        assert_eq!(shown(&s), [json!([1, -1]), json!(4)]);
        assert!(lock(&s.store).config.devices["blind"].original.values().all(Value::is_null));

        // On connect each one is sent once, and reading again does not repeat them.
        let mut d = Blind::default();
        s.restore(&mut d, &l);
        assert_eq!(d.writes, [json!([1, -1]), json!(4)]);
        assert!(!s.restore_late(&mut d, &l, &mut Default::default()));

        // Off on connect: sent when it answers again.
        let mut d = Blind { off: true, ..Default::default() };
        s.restore(&mut d, &l);
        s.restore_late(&mut d, &l, &mut Default::default());
        assert!(d.writes.is_empty());
        d.off = false;
        assert!(s.restore_late(&mut d, &l, &mut Default::default()));
        assert!(!s.restore_late(&mut d, &l, &mut Default::default()));
        assert_eq!(d.writes.len(), 2);

        // Importing does not take the last value sent as the original value.
        let mut c = s.export();
        lock(&s.store).config.devices.clear();
        c.devices.get_mut("blind").unwrap().settings.insert("eq".into(), json!("bad"));
        s.import(c).unwrap();
        assert!(lock(&s.store).config.devices["blind"].original.values().all(Value::is_null));
        assert_eq!(shown(&s)[0], json!(null));

        s.reset(&mut d, &l).unwrap();
        assert_eq!(d.writes.len(), 2);
        assert_eq!(shown(&s), [json!(null), json!(null)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Mouse with onboard profiles, each with its own `x`. The light is the same in all of them.
    struct Strict {
        at: u64,
        top: u64,
        x: Vec<u64>,
        light: u64,
    }
    impl Driver for Strict {
        fn id(&self) -> String {
            "strict".into()
        }
        fn name(&self) -> String {
            "Strict".into()
        }
        fn category(&self) -> &'static str {
            "mouse"
        }
        fn read(&mut self) -> Result<Vec<Setting>> {
            let s = |id, value: u64| Setting { id, group: "", label: "".into(), kind: Kind::Range { min: 0.0, max: 9.0, step: 1.0, unit: "" }, value: value.into(), help: "" };
            Ok(vec![s("profile", self.at), s("x", self.x[self.at as usize]), s("light", self.light)])
        }
        fn write(&mut self, id: &str, v: &Value) -> Result<()> {
            let n = number(v, 0.0, if id == "profile" { self.top as f64 } else { 9.0 })? as u64;
            match id {
                "profile" => self.at = n,
                "x" => self.x[self.at as usize] = n,
                "light" => self.light = n,
                _ => return invalid("unknown setting"),
            }
            Ok(())
        }
        fn stored(&self, id: &str) -> bool {
            id == "profile"
        }
        fn reloads(&self, id: &str) -> bool {
            id == "profile"
        }
        fn per_profile(&self, id: &str) -> bool {
            id != "light"
        }
    }

    fn with_saved(name: &str, saved: Value) -> (Service, std::path::PathBuf) {
        let (s, dir) = service(name);
        s.alter(|c| {
            c.devices.insert("strict".into(), serde_json::from_value(saved).unwrap());
            Ok(())
        })
        .unwrap();
        (s, dir)
    }

    #[test]
    fn an_onboard_profile_that_is_gone_does_not_stop_the_rest() {
        let profiles = json!({"P": {"x": 1, "gone": 2}});
        let (s, dir) = with_saved("gone-profile", json!({"name": "Strict", "settings": {"profile": 3, "x": 5, "gone": 1, "light": 7}, "slot": "3", "others": {"1": {"x": 4}, "odd": {"x": 2}}, "profiles": profiles}));
        let mut d = Strict { at: 1, top: 2, x: vec![0; 4], light: 0 };
        s.restore(&mut d, &link());
        // What belongs to the one that is gone does not go to another one.
        assert_eq!((d.at, &d.x[..], d.light), (1, &[0, 4, 0, 0][..], 7));
        assert!(s.views()["strict"].error.is_some());
        let kept = s.saved(&d);
        assert_eq!((json!(kept.settings), json!(kept.others), json!(kept.profiles)), (json!({"profile": 3, "x": 4, "light": 7}), json!({"3": {"x": 5, "gone": 1}, "odd": {"x": 2}}), profiles));
        // With a version that has it again, everything is in its place.
        d.top = 3;
        s.restore(&mut d, &link());
        assert_eq!((d.at, &d.x[..], s.views()["strict"].error.as_ref()), (3, &[0, 4, 0, 5][..], None));
        assert_eq!(json!(s.saved(&d).settings), json!({"profile": 3, "x": 5, "gone": 1, "light": 7}));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_value_that_is_no_longer_valid_stays_saved_and_does_not_stop_the_rest() {
        let settings = json!({"x": "fast", "gone": {"a": [1]}, "light": 7});
        let (s, dir) = with_saved("gone-value", json!({"name": "Strict", "settings": settings, "original": {"light": 2, "gone": 0}, "onboard": {"not json": {"x": 1}}, "profiles": {"P": {"x": 99, "gone": 1, "light": 3}}}));
        let mut d = Strict { at: 1, top: 2, x: vec![0; 4], light: 0 };
        s.restore(&mut d, &link());
        assert_eq!((d.x[1], d.light, json!(s.saved(&d).settings)), (0, 7, settings));
        let _ = s.profile(&mut d, &link(), ProfileOp::Load("P".into()));
        // A number out of range, the nearest.
        assert_eq!((d.x[1], d.light, json!(s.saved(&d).profiles["P"])), (9, 3, json!({"x": 99, "gone": 1, "light": 3})));
        // What can be put back is put back. The rest is still there, and it says so.
        assert!(s.reset(&mut d, &link()).is_err());
        assert_eq!((d.light, &s.saved(&d).original["gone"], &s.saved(&d).onboard["not json"]["x"]), (2, &json!(0), &json!(1)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
