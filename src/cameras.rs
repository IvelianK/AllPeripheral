// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Cameras: the controls the system offers for each one, and those that some models add. The picture never comes through here.

mod models;
#[cfg(target_os = "linux")]
#[path = "cameras/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "cameras/windows.rs"]
mod system;

use crate::{device::{Error, Result, invalid}, service::{Service, lock}, store::Config};
use models::{Extra, Shape};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, BTreeSet}, sync::{Arc, Mutex, mpsc::{Receiver, RecvTimeoutError, Sender, channel}}, time::{Duration, Instant, SystemTime}};

/// Values by control. `null` is automatic.
type Values = BTreeMap<String, Option<i64>>;

/// What is kept between sessions.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Saved {
    cameras: BTreeMap<String, Kept>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
struct Kept {
    name: String,
    /// Sends `now` on startup and every time it is connected.
    apply: bool,
    /// What was chosen here.
    now: Values,
    profiles: BTreeMap<String, Values>,
}

/// What only lives while the program runs.
#[derive(Default)]
pub struct State {
    /// Also keeps two orders from reaching the cameras at once.
    known: Mutex<Known>,
    /// Dropping it ends the thread that applies what is saved.
    watch: Mutex<Option<Sender<()>>>,
}

#[derive(Default)]
struct Known {
    cameras: Vec<Camera>,
    asked: Option<Instant>,
}

/// A camera as the system lists it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Found {
    name: String,
    path: String,
    /// Vendor and product, if it is USB.
    id: Option<(u16, u16)>,
}

#[derive(Serialize, Clone, Debug)]
struct Camera {
    key: String,
    #[serde(skip)]
    found: Found,
    controls: Vec<Control>,
    error: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
struct Control {
    id: String,
    group: &'static str,
    label: String,
    help: &'static str,
    #[serde(flatten)]
    kind: Kind,
    /// `null` if the camera does not say.
    value: Option<i64>,
    default: Option<i64>,
    /// Whether the camera is choosing it. `null` if it has no automatic mode.
    auto: Option<bool>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Kind {
    Range { min: i64, max: i64, step: i64, unit: &'static str },
    Choice { options: Vec<Opt> },
    Toggle,
    Press { options: Vec<Opt> },
}

#[derive(Serialize, Clone, Debug, PartialEq)]
struct Opt {
    value: i64,
    label: String,
}

/// An open camera. Opening one neither turns it on nor takes it from whoever is using it.
trait Port {
    fn standard(&mut self) -> Vec<Control>;
    /// `None` is automatic.
    fn write(&mut self, id: &str, value: Option<i64>) -> Result<()>;
    /// Bytes that a selector of an extension unit carries, if the camera has it.
    fn len(&mut self, unit: u128, selector: u8) -> Option<usize>;
    fn get(&mut self, unit: u128, selector: u8, len: usize) -> Result<Vec<u8>>;
    fn put(&mut self, unit: u128, selector: u8, data: &[u8]) -> Result<()>;
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    /// The system has no public way to reach these controls.
    pub fn list() -> Result<Vec<Found>> {
        Ok(vec![])
    }
    pub fn open(_: &Found) -> Result<Box<dyn Port>> {
        invalid("unknown camera")
    }
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
const ANTIFLICKER: &[&str] = &["Off", "50 Hz", "60 Hz", "Automatic"];

/// Group, name and help of a control that both systems have.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn known(id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match id {
        "exposure" => ("Exposure", "Exposure time", "Longer is brighter, but moving things blur."),
        "gain" => ("Exposure", "Gain", "Brighter without a longer exposure, but with more noise."),
        "iris" => ("Exposure", "Iris", ""),
        "backlight" => ("Exposure", "Backlight compensation", "Brightens you when there is a window or a lamp behind."),
        "exposure_priority" => ("Exposure", "Fewer frames in the dark", "Lets the automatic exposure lower the frame rate to get more light."),
        "flicker" => ("Exposure", "Anti-flicker", "The frequency of your power grid: 50 Hz in Europe and most of the world, 60 Hz in North America."),
        "brightness" => ("Color", "Brightness", ""),
        "contrast" => ("Color", "Contrast", ""),
        "saturation" => ("Color", "Saturation", ""),
        "white" => ("Color", "White balance", "Lower is cooler and higher is warmer."),
        "red" => ("Color", "Red balance", ""),
        "blue" => ("Color", "Blue balance", ""),
        "hue" => ("Color", "Hue", ""),
        "gamma" => ("Color", "Gamma", ""),
        "sharpness" => ("Color", "Sharpness", ""),
        "color" => ("Color", "Color", ""),
        "focus" => ("Lens", "Focus", ""),
        "zoom" => ("Lens", "Zoom", ""),
        "digital_zoom" => ("Lens", "Digital zoom", ""),
        "digital_zoom_max" => ("Lens", "Digital zoom limit", ""),
        "pan" => ("Lens", "Turn", ""),
        "tilt" => ("Lens", "Tilt", ""),
        "roll" => ("Lens", "Rotation", ""),
        "mirror" => ("Lens", "Mirror the picture", ""),
        "flip" => ("Lens", "Upside down", ""),
        _ => return None,
    })
}

/// A control that goes from one number to another.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn ranged(id: &str, (min, max, step): (i64, i64, i64), unit: &'static str) -> Option<Control> {
    let (group, label, help) = known(id)?;
    if min >= max {
        return None;
    }
    let kind = match id {
        "flicker" => Kind::Choice { options: (min.max(0)..=max.min(3)).map(|n| Opt { value: n, label: ANTIFLICKER[n as usize].into() }).collect() },
        _ if (min, max) == (0, 1) => Kind::Toggle,
        _ => Kind::Range { min, max, step: step.max(1), unit },
    };
    Some(Control { id: id.into(), group, label: label.into(), help, kind, value: None, default: None, auto: None })
}

impl Control {
    fn allows(&self, n: i64) -> bool {
        match &self.kind {
            Kind::Range { min, max, step, .. } => (*min..=*max).contains(&n) && (n - min) % step == 0,
            Kind::Choice { options } | Kind::Press { options } => options.iter().any(|o| o.value == n),
            Kind::Toggle => n == 0 || n == 1,
        }
    }

    fn check(&self, want: Option<i64>) -> Result<()> {
        match want {
            None if self.auto.is_none() => invalid("this control has no automatic mode"),
            Some(n) if !self.allows(n) => invalid("the camera does not accept that value"),
            _ => Ok(()),
        }
    }

    /// What it has now, as it is saved.
    fn now(&self) -> Option<Option<i64>> {
        match self.auto {
            Some(true) => Some(None),
            _ if matches!(self.kind, Kind::Press { .. }) => None,
            _ => self.value.filter(|n| self.allows(*n)).map(Some),
        }
    }
}

/// Little-endian number.
fn number(b: &[u8]) -> i64 {
    b.iter().rev().fold(0, |n, b| n << 8 | *b as i64)
}

/// The extras this camera really has, with their length.
fn extras(p: &mut dyn Port, id: Option<(u16, u16)>) -> Vec<(&'static Extra, usize)> {
    let mut out: Vec<(&'static Extra, usize)> = vec![];
    for x in id.into_iter().flat_map(models::extras) {
        if !out.iter().any(|(o, _)| o.id == x.id)
            && let Some(n) = p.len(x.unit, x.selector)
            && n > 0
            && (x.len == n || x.len == 0)
        {
            out.push((x, n));
        }
    }
    out
}

fn extra(p: &mut dyn Port, x: &Extra, len: usize) -> Option<Control> {
    let list = |all: &mut dyn Iterator<Item = (i64, &'static str)>| all.map(|(value, l)| Opt { value, label: l.into() }).collect();
    // Orders without anything to look at are not even asked: some cameras do not let them be read.
    let read = match x.shape {
        Shape::Orders(all) => all.iter().any(|o| !o.seen.is_empty()),
        Shape::Press(_) => false,
        _ => true,
    };
    let now = if read { p.get(x.unit, x.selector, len).ok().filter(|b| b.len() == len) } else { None };
    let (kind, value) = match x.shape {
        // What cannot be read cannot be written back either.
        Shape::Byte { .. } | Shape::Toggle { .. } | Shape::Number { .. } if now.is_none() => return None,
        Shape::Byte { at, options } => (Kind::Choice { options: list(&mut options.iter().map(|(v, l)| (*v as i64, *l))) }, now.map(|b| b[at] as i64)),
        Shape::Toggle { at } => (Kind::Toggle, now.map(|b| b[at] as i64)),
        Shape::Number { at, bytes, min, max, unit } => (Kind::Range { min, max, step: 1, unit }, now.map(|b| number(&b[at..at + bytes]))),
        Shape::Orders(all) => (Kind::Choice { options: list(&mut all.iter().enumerate().map(|(i, o)| (i as i64, o.label))) }, now.and_then(|b| all.iter().position(|o| !o.seen.is_empty() && o.seen.iter().all(|(at, v)| b.get(*at) == Some(v)))).map(|i| i as i64)),
        Shape::Press(all) => (Kind::Press { options: list(&mut all.iter().enumerate().map(|(i, (l, _))| (i as i64, *l))) }, None),
    };
    // Off and on by orders is still a switch.
    let kind = match kind {
        Kind::Choice { options } if options.len() == 2 && options[0].label == "Off" && options[1].label == "On" => Kind::Toggle,
        k => k,
    };
    Some(Control { id: x.id.into(), group: "Of this model", label: x.label.into(), help: x.help, kind, value, default: None, auto: None })
}

fn read(p: &mut dyn Port, id: Option<(u16, u16)>) -> Vec<Control> {
    let mut all = p.standard();
    for (x, len) in extras(p, id) {
        all.extend(extra(p, x, len));
    }
    all
}

fn write(p: &mut dyn Port, id: Option<(u16, u16)>, c: &Control, want: Option<i64>) -> Result<()> {
    c.check(want)?;
    if !c.id.starts_with("x_") {
        return p.write(&c.id, want);
    }
    let (Some((x, len)), Some(n)) = (extras(p, id).into_iter().find(|(x, _)| x.id == c.id), want) else { return Err(Error::Offline) };
    let mut whole = |bytes: &[u8]| {
        let mut b = bytes.to_vec();
        b.resize(len, 0);
        p.put(x.unit, x.selector, &b)
    };
    match x.shape {
        Shape::Orders(all) => all[n as usize].send.iter().try_for_each(|m| whole(m)),
        Shape::Press(all) => whole(all[n as usize].1),
        Shape::Byte { at, .. } | Shape::Toggle { at } => replace(p, x, len, at, &[n as u8]),
        Shape::Number { at, bytes, .. } => replace(p, x, len, at, &n.to_le_bytes()[..bytes]),
    }
}

/// Changes some bytes and leaves the rest as the camera had them.
fn replace(p: &mut dyn Port, x: &Extra, len: usize, at: usize, new: &[u8]) -> Result<()> {
    let mut b = p.get(x.unit, x.selector, len)?;
    if b.len() != len {
        return Err(Error::Rejected("short answer".into()));
    }
    b[at..at + new.len()].copy_from_slice(new);
    p.put(x.unit, x.selector, &b)
}

/// Sends what is different. Answers with what could not be set; the rest is.
fn apply(p: &mut dyn Port, id: Option<(u16, u16)>, want: &Values) -> Vec<String> {
    let mut failed = vec![];
    for c in read(p, id) {
        if let Some(w) = want.get(&c.id)
            && !matches!(c.kind, Kind::Press { .. })
            && c.now() != Some(*w)
            && write(p, id, &c, *w).is_err()
        {
            failed.push(c.label);
        }
    }
    failed
}

/// Automatic where there is, and the factory value in the rest.
fn factory(controls: &[Control]) -> Values {
    controls.iter().filter_map(|c| if c.auto.is_some() { Some((c.id.clone(), None)) } else { c.default.filter(|n| c.allows(*n)).map(|n| (c.id.clone(), Some(n))) }).collect()
}

/// What goes into a profile. What the camera does not say is what was sent last.
fn snapshot(controls: &[Control], sent: &Values) -> Values {
    controls.iter().filter_map(|c| c.now().or_else(|| if c.value.is_none() { sent.get(&c.id).copied() } else { None }).map(|v| (c.id.clone(), v))).collect()
}

/// A name for each camera that survives moving it to another port. Those of the same model are told apart by their order.
fn keys(mut found: Vec<Found>) -> Vec<(String, Found)> {
    found.sort_by(|a, b| a.path.cmp(&b.path));
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    found.into_iter().map(|f| {
        let base = match f.id {
            Some((vid, pid)) => format!("{vid:04x}:{pid:04x}"),
            None => f.name.to_lowercase().replace(|c: char| !c.is_alphanumeric(), "-"),
        };
        let n = seen.entry(base.clone()).or_default();
        *n += 1;
        (if *n == 1 { base } else { format!("{base}/{n}") }, f)
    }).collect()
}

fn load(key: String, found: Found) -> Camera {
    let (controls, error) = match system::open(&found) {
        Ok(mut p) => (read(&mut *p, found.id), None),
        Err(e) => (vec![], Some(e.to_string())),
    };
    Camera { key, found, controls, error }
}

fn saved(s: &Service) -> BTreeMap<String, Kept> {
    s.look(|c| c.cameras.cameras.clone())
}

/// Adds what a file has. Each value is checked against the camera when it is sent.
pub fn merge(c: &mut Config, new: Saved) -> Result<()> {
    for (key, k) in new.cameras {
        let old = c.cameras.cameras.entry(key).or_default();
        (old.name, old.apply) = (k.name, k.apply);
        old.now.extend(k.now);
        old.profiles.extend(k.profiles);
        if old.profiles.len() > MAX_PROFILES {
            return invalid("there are more than 50 profiles for one camera");
        }
    }
    if c.cameras.cameras.len() > MAX_CAMERAS { invalid("there are too many cameras") } else { Ok(()) }
}

/// Changes what is kept of a camera.
fn keep(s: &Service, c: &Camera, f: impl FnOnce(&mut Kept) -> Result<()>) -> Result<()> {
    s.alter(|config| {
        let k = config.cameras.cameras.entry(c.key.clone()).or_default();
        k.name = c.found.name.clone();
        f(k)
    })
}

/// On startup, when the section is turned on and after an import. It must return at once.
pub fn begin(s: &Arc<Service>) {
    if !saved(s).values().any(|k| k.apply && !k.now.is_empty()) {
        return;
    }
    let mut watch = lock(&s.parts.cameras.watch);
    // Looked at with the lock: the section may have been turned off while an order finished.
    if !s.ui().has("cameras") {
        return;
    }
    // Already looking after them: it starts over with what is saved now.
    if watch.as_ref().is_some_and(|w| w.send(()).is_ok()) {
        return;
    }
    let (tx, rx) = channel::<()>();
    *watch = Some(tx);
    drop(watch);
    let s = Arc::downgrade(s);
    std::thread::spawn(move || {
        // Done, or given up after a few tries.
        let mut done: BTreeMap<String, u8> = BTreeMap::new();
        let mut clock = SystemTime::now();
        loop {
            let Some(s) = s.upgrade() else { return };
            round(&s, &mut done);
            drop(s);
            if !wait(&rx, EVERY, &mut done) {
                return;
            }
            // The clock jumps when the computer wakes up, and many cameras have forgotten by then.
            if clock.elapsed().is_ok_and(|t| t > EVERY * 4) {
                done.clear();
            }
            clock = SystemTime::now();
        }
    });
}

/// Until the next round. Asked to start over, nothing is done yet. `false` is that it is over.
fn wait(rx: &Receiver<()>, time: Duration, done: &mut BTreeMap<String, u8>) -> bool {
    match rx.recv_timeout(time) {
        Ok(()) => done.clear(),
        Err(RecvTimeoutError::Timeout) => {}
        Err(RecvTimeoutError::Disconnected) => return false,
    }
    true
}

const MAX_PROFILES: usize = 50;
const MAX_CAMERAS: usize = 100;
const EVERY: Duration = Duration::from_secs(5);
const TRIES: u8 = 3;

/// Applies what is saved to the cameras that have just appeared.
fn round(s: &Service, done: &mut BTreeMap<String, u8>) {
    let mut known = lock(&s.parts.cameras.known);
    let Ok(found) = system::list() else { return };
    let (found, saved) = (keys(found), saved(s));
    done.retain(|k, _| found.iter().any(|(f, _)| f == k));
    for (key, f) in found {
        let tries = done.entry(key.clone()).or_default();
        let Some(k) = saved.get(&key).filter(|k| k.apply && *tries < TRIES) else { continue };
        *tries = match system::open(&f).map(|mut p| apply(&mut *p, f.id, &k.now)) {
            Ok(failed) if failed.is_empty() => TRIES,
            _ => *tries + 1,
        };
        known.cameras.retain(|c| c.key != key);
    }
}

/// When the section is turned off and on the way out. It releases everything it holds.
pub fn end(s: &Service) {
    *lock(&s.parts.cameras.watch) = None;
    *lock(&s.parts.cameras.known) = Known::default();
}

/// The ones there are, by name and USB id.
pub fn connected() -> Vec<(String, Option<(u16, u16)>)> {
    system::list().unwrap_or_default().into_iter().map(|f| (f.name, f.id)).collect()
}

/// What the page shows. Only asked for while the page is open.
pub fn view(s: &Arc<Service>) -> Result<Value> {
    let mut known = lock(&s.parts.cameras.known);
    // Reading a camera wakes it up: only when it appears, when something changes and when the page is opened.
    if known.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(12)) {
        known.cameras.clear();
    }
    known.asked = Some(Instant::now());
    let mut old = std::mem::take(&mut known.cameras);
    known.cameras = keys(system::list()?).into_iter().map(|(key, f)| match old.iter().position(|c| c.key == key && c.found == f && c.error.is_none()) {
        Some(i) => old.swap_remove(i),
        None => load(key, f),
    }).collect();
    let saved = saved(s);
    let none = Kept::default();
    let cameras: Vec<Value> = known.cameras.iter().map(|c| {
        let k = saved.get(&c.key).unwrap_or(&none);
        let blind: Vec<&str> = c.controls.iter().filter(|c| c.value.is_none() && !matches!(c.kind, Kind::Press { .. })).map(|c| c.id.as_str()).collect();
        let mut controls = c.controls.clone();
        for c in &mut controls {
            if c.value.is_none() {
                c.value = k.now.get(&c.id).copied().flatten();
            }
        }
        json!({
            "key": c.key, "name": c.found.name, "id": c.found.id.map(|(v, p)| format!("{v:04x}:{p:04x}")), "error": c.error, "controls": controls, "unread": blind,
            "apply": k.apply, "chosen": k.now.len(), "profiles": k.profiles.keys().collect::<Vec<_>>(),
        })
    }).collect();
    let here: BTreeSet<&String> = known.cameras.iter().map(|c| &c.key).collect();
    let away: Vec<Value> = saved.iter().filter(|(k, _)| !here.contains(k)).map(|(k, c)| json!({ "key": k, "name": c.name })).collect();
    Ok(json!({ "cameras": cameras, "away": away, "controls": !cfg!(target_os = "macos") }))
}

/// An order of the page. `do` says which.
pub fn act(s: &Arc<Service>, v: &Value) -> Result<()> {
    let text = |k: &str| v[k].as_str().unwrap_or_default();
    let key = text("camera");
    if text("do") == "forget" {
        return s.alter(|c| c.cameras.cameras.remove(key).map(drop).ok_or(Error::Invalid("unknown camera".into())));
    }
    let mut known = lock(&s.parts.cameras.known);
    if text("do") == "read" {
        known.cameras.clear();
        return Ok(());
    }
    let Some(camera) = known.cameras.iter().find(|c| c.key == key).cloned() else { return invalid("unknown camera") };
    let id = camera.found.id;
    let kept = saved(s).remove(key).unwrap_or_default();
    // Whatever happens, the page shows what the camera has afterwards.
    let mut touch = || {
        known.cameras.retain(|c| c.key != key);
        system::open(&camera.found)
    };
    let sure = |failed: Vec<String>| if failed.is_empty() { Ok(()) } else { Err(Error::Rejected(failed.join(", "))) };
    match text("do") {
        "set" => {
            let Some(c) = camera.controls.iter().find(|c| c.id == text("id")) else { return invalid("unknown control") };
            let want = match &v["value"] {
                Value::Null => None,
                n => Some(n.as_i64().ok_or(Error::Invalid("the camera does not accept that value".into()))?),
            };
            c.check(want)?;
            write(&mut *touch()?, id, c, want)?;
            if matches!(c.kind, Kind::Press { .. }) {
                return Ok(());
            }
            keep(s, &camera, |k| {
                k.now.insert(c.id.clone(), want);
                Ok(())
            })?;
        }
        "reset" => {
            let failed = apply(&mut *touch()?, id, &factory(&camera.controls));
            keep(s, &camera, |k| {
                k.now.clear();
                Ok(())
            })?;
            sure(failed)?;
        }
        "save" => {
            let name = text("name").trim();
            if name.is_empty() || name.chars().count() > 60 {
                return invalid("the name must have between 1 and 60 characters");
            }
            // The automatic values move on their own: read again.
            let now = read(&mut *touch()?, id);
            keep(s, &camera, |k| {
                k.profiles.insert(name.into(), snapshot(&now, &kept.now));
                if k.profiles.len() > MAX_PROFILES { invalid("there are more than 50 profiles for one camera") } else { Ok(()) }
            })?;
        }
        "load" => {
            let Some(p) = kept.profiles.get(text("name")) else { return invalid("unknown profile") };
            let failed = apply(&mut *touch()?, id, p);
            keep(s, &camera, |k| {
                k.now = p.clone();
                Ok(())
            })?;
            sure(failed)?;
        }
        "delete" => keep(s, &camera, |k| k.profiles.remove(text("name")).map(drop).ok_or(Error::Invalid("unknown profile".into())))?,
        "apply" => {
            let Some(on) = v["on"].as_bool() else { return invalid("unknown order") };
            keep(s, &camera, |k| {
                k.apply = on;
                Ok(())
            })?;
        }
        _ => return invalid("unknown order"),
    }
    drop(known);
    if !saved(s).values().any(|k| k.apply) {
        *lock(&s.parts.cameras.watch) = None;
    } else if lock(&s.parts.cameras.watch).is_none() {
        begin(s);
    }
    Ok(())
}

/// `usb#vid_046d&pid_085e…`, as Windows names its devices.
#[cfg(any(windows, test))]
fn usb_id(path: &str) -> Option<(u16, u16)> {
    let path = path.to_lowercase();
    let after = |tag: &str| path.split_once(tag).and_then(|(_, r)| u16::from_str_radix(r.get(..4)?, 16).ok());
    Some((after("vid_")?, after("pid_")?))
}

#[cfg(test)]
mod tests;
