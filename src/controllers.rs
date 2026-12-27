// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Game controllers: what is connected, tests, profiles and optional emulation.

// The orders of the Windows drivers are tested everywhere.
#[cfg_attr(not(windows), allow(dead_code))]
mod bus;
mod emulate;
mod hiding;
mod models;
#[cfg_attr(target_os = "linux", path = "controllers/linux.rs")]
#[cfg_attr(windows, path = "controllers/windows.rs")]
#[cfg_attr(not(any(windows, target_os = "linux")), path = "controllers/other.rs")]
mod os;
pub(crate) mod pads;
mod shape;

use crate::{actions::check_name, device::{self, Error, Result, color, invalid, number}, service::{Service, lock}, store::{Config, Store}};
use emulate::{Run, Runs};
use models::Kind;
use pads::{Hid, Input, Proto};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shape::{Profile, Target};
use std::{collections::BTreeMap, ffi::CString, sync::{Arc, Mutex, mpsc::{Sender, channel}}, thread::{self, JoinHandle}, time::{Duration, Instant}};

const MAX_PROFILES: usize = 200;
const MAX_NAMED: usize = 50;

/// What is kept between sessions.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Saved {
    /// By model.
    pub profiles: BTreeMap<String, Profile>,
    /// Copies with a name, by model, to go from one to another. None of them says whether to emulate.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub named: BTreeMap<String, BTreeMap<String, Profile>>,
    /// What there is to undo in HidHide.
    #[serde(skip_serializing_if = "is_default")]
    pub hidden: bus::Mark,
}

fn is_default(m: &bus::Mark) -> bool {
    *m == bus::Mark::default()
}

/// What only lives while the program runs.
#[derive(Default)]
pub struct State {
    runs: Runs,
    /// Looking for controllers is not free, and several pages may ask.
    seen: Mutex<Option<(Instant, Seen)>>,
    shake: Mutex<Option<Shake>>,
}

/// The controllers, and whether each driver is there.
type Seen = (Vec<Found>, (bool, bool));

/// How to reach a controller.
#[derive(Clone, PartialEq, Debug)]
#[allow(dead_code)] // Each system has its own.
pub enum Where {
    XInput(u32),
    Hid(CString),
    Evdev(std::path::PathBuf),
}

#[derive(Clone, Debug)]
pub struct Found {
    /// `054c-0ce6`, and `054c-0ce6#2` for the second one like it.
    // ponytail: two equal ones can swap numbers when plugged in again; telling them apart takes their serial number.
    pub key: String,
    pub vid: u16,
    pub pid: u16,
    pub name: String,
    pub kind: Kind,
    pub bluetooth: Option<bool>,
    pub battery: Option<(u8, bool)>,
    pub at: Where,
}

impl Found {
    /// `name` is what it calls itself, for the ones the table does not have.
    fn new(vid: u16, pid: u16, name: &str, bluetooth: Option<bool>, battery: Option<(u8, bool)>, at: Where) -> Self {
        let (kind, known) = models::find(vid, pid).unwrap_or((Kind::Other, if name.is_empty() { "Controller" } else { name }));
        Found { key: format!("{vid:04x}-{pid:04x}"), vid, pid, name: known.into(), kind, bluetooth, battery, at }
    }

    /// Whether somebody has felt it vibrate: the Xbox Series X on Windows.
    fn tested(&self) -> bool {
        matches!((&self.at, self.vid, self.pid), (Where::XInput(_), 0x045e, 0x0b12 | 0x0b13))
    }
}

/// Whether the table has it.
pub fn known((vid, pid): (u16, u16)) -> bool {
    models::find(vid, pid).is_some()
}

/// A controller being read.
trait Source {
    /// Waits for something new, up to `ms`. Nothing if there is none.
    fn read(&mut self, ms: i32) -> Result<Option<Input>>;
    fn rumble(&mut self, strong: u8, weak: u8) -> Result<()>;
    fn light(&mut self, _color: Option<[u8; 3]>, _player: u8) -> Result<()> {
        invalid("this controller has no lights that can be changed")
    }
}

impl Source for Hid {
    fn read(&mut self, ms: i32) -> Result<Option<Input>> {
        Hid::read(self, ms)
    }
    fn rumble(&mut self, strong: u8, weak: u8) -> Result<()> {
        Hid::rumble(self, strong, weak)
    }
    fn light(&mut self, color: Option<[u8; 3]>, player: u8) -> Result<()> {
        Hid::light(self, color, player)
    }
}

/// The ones that HID sees. Joysticks and gamepads say so in their descriptor.
fn hid() -> Vec<Found> {
    let Ok(api) = device::hid() else { return vec![] };
    api.device_list()
        .filter(|d| d.usage_page() == 1 && matches!(d.usage(), 4 | 5))
        .filter(|d| {
            let path = d.path().to_string_lossy();
            // XInput reads those with `IG_`. What another program makes up is not a controller either.
            #[cfg(windows)]
            return !path.to_lowercase().contains("&ig_") && !os::is_virtual(&path);
            #[cfg(not(windows))]
            return !path.is_empty();
        })
        .map(|d| {
            let bluetooth = match d.bus_type() {
                hidapi::BusType::Usb => Some(false),
                hidapi::BusType::Bluetooth => Some(true),
                _ => None,
            };
            Found::new(d.vendor_id(), d.product_id(), d.product_string().unwrap_or_default().trim(), bluetooth, None, Where::Hid(d.path().into()))
        })
        .collect()
}

/// Everything connected, without the virtual ones of this program. It opens none of them.
fn scan() -> Vec<Found> {
    let mut all = os::list(&lock(&emulate::OWN));
    if !cfg!(target_os = "linux") {
        all.extend(hid());
    }
    let mut count = BTreeMap::new();
    for f in &mut all {
        let n = count.entry(f.key.clone()).and_modify(|n| *n += 1).or_insert(1);
        if *n > 1 {
            f.key += &format!("#{n}");
        }
    }
    all
}

/// Whether both ways lead to the same controller, and not to another one like it.
#[cfg(target_os = "linux")]
fn same(f: &Found, hid: &std::ffi::CStr) -> bool {
    let Where::Evdev(event) = &f.at else { return true };
    let device = |class: &str, node: Option<&std::ffi::OsStr>, up: &str| std::fs::canonicalize(std::path::Path::new("/sys/class").join(class).join(node?).join(up)).ok();
    let hid = hid.to_string_lossy();
    match (device("input", event.file_name(), "device/device"), device("hidraw", std::path::Path::new(&*hid).file_name(), "device")) {
        (Some(a), Some(b)) => a == b,
        // Without knowing, the first one.
        _ => true,
    }
}

#[cfg(not(target_os = "linux"))]
fn same(_: &Found, _: &std::ffi::CStr) -> bool {
    true
}

/// Through HID, with everything it can do.
fn open_hid(f: &Found, proto: Proto) -> Result<Hid> {
    let io = |e: hidapi::HidError| Error::Io(e.to_string());
    let api = device::hid().map_err(io)?;
    let path = match &f.at {
        Where::Hid(p) => p.clone(),
        // On Linux, the kernel gives the same controller by both ways.
        _ => api.device_list().find(|d| (d.vendor_id(), d.product_id()) == (f.vid, f.pid) && same(f, d.path())).ok_or(Error::Offline)?.path().into(),
    };
    let mut h = Hid::new(Box::new(crate::device::open_path(&api, &path).map_err(io)?), proto, f.pid, f.bluetooth == Some(true));
    h.start()?;
    Ok(h)
}

fn open(f: &Found, grab: bool) -> Result<Box<dyn Source>> {
    match (&f.at, pads::proto(f.vid, f.pid)) {
        (Where::Hid(_), Some(p)) => Ok(Box::new(open_hid(f, p)?)),
        (Where::Hid(_), None) => Err(Error::Busy("this program does not know how to read this controller. If it has an XInput mode, use it".into())),
        _ => os::open(f, grab),
    }
}

/// A test vibration, which always ends.
struct Shake {
    stop: Option<Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl Drop for Shake {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Shake {
    fn new(f: &Found, strong: u8, weak: u8, time: Duration) -> Result<Self> {
        let (f, (stop, rx), (ready, answer)) = (f.clone(), channel::<()>(), channel());
        let join = thread::spawn(move || {
            let mut source = match open(&f, false).and_then(|mut s| s.rumble(strong, weak).map(|()| s)) {
                Ok(s) => s,
                Err(e) => return drop(ready.send(Err(e))),
            };
            let _ = ready.send(Ok(()));
            let end = Instant::now() + time;
            // Reading keeps alive the vibration of those that need to be told again.
            while Instant::now() < end && rx.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) && source.read(20).is_ok() {}
            let _ = source.rumble(0, 0);
        });
        let shake = Shake { stop: Some(stop), join: Some(join) };
        answer.recv().unwrap_or(Err(Error::Offline)).map(|()| shake)
    }
}

fn saved(s: &Service) -> Saved {
    s.look(|c| c.controllers.clone())
}

/// What the program left hidden if it could not tidy up. HidHide only lets one program in at a time.
pub fn rescue(s: &Arc<Service>) {
    let s = s.clone();
    thread::spawn(move || {
        for _ in 0..24 {
            if hiding::recover(&s).is_ok() {
                break;
            }
            thread::sleep(Duration::from_secs(5));
        }
    });
}

/// The same for the uninstaller, once the program is closed.
pub fn clean(store: Store) -> Result<()> {
    hiding::clean(store)
}

/// On startup and when the section is turned on. It must return at once.
pub fn begin(s: &Arc<Service>) {
    *lock(&s.parts.controllers.runs) = Some(BTreeMap::new());
    let s = s.clone();
    thread::spawn(move || {
        if hiding::recover(&s).is_err() {
            rescue(&s);
        }
        // It may have been turned off meanwhile, or some of them: they are read with the lock.
        if let Some(runs) = &mut *lock(&s.parts.controllers.runs) {
            for (key, p) in saved(&s).profiles.into_iter().filter(|(_, p)| p.on) {
                // Turned off and on quickly, it may already be there: the old one first, which holds the controller.
                drop(runs.remove(&key));
                let run = Run::start(&s, &key, Some(p));
                runs.insert(key, run);
            }
        }
    });
}

/// When the section is turned off and on the way out. It releases everything it holds.
pub fn end(s: &Service) {
    let state = &s.parts.controllers;
    let runs = lock(&state.runs).take();
    if let Some(mut runs) = runs {
        // All at once, and then each one is waited for.
        runs.values_mut().for_each(Run::tell);
    }
    *lock(&state.shake) = None;
    *lock(&state.seen) = None;
}

fn seen(s: &Service, fresh: bool) -> Seen {
    let mut seen = lock(&s.parts.controllers.seen);
    if fresh || seen.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_millis(2500)) {
        *seen = Some((Instant::now(), (scan(), os::drivers())));
    }
    seen.as_ref().map(|(_, all)| all.clone()).unwrap_or_default()
}

/// What the page shows. Only asked for while the page is open.
pub fn view(s: &Arc<Service>) -> Result<Value> {
    let (found, (driver, hider)) = seen(s, false);
    let Saved { mut profiles, named, .. } = saved(s);
    let runs = lock(&s.parts.controllers.runs);
    let live = |key: &str| {
        let run = runs.as_ref()?.get(key)?;
        let l = lock(&run.live).clone();
        let (p, on) = (l.input.pad, l.stage == emulate::Stage::On);
        Some(json!({
            "emulates": run.emulates(), "stage": l.stage, "error": l.error, "rate": on.then_some(l.rate), "motion": l.input.motion,
            "pad": on.then(|| json!({ "buttons": p.buttons, "sticks": p.sticks, "triggers": p.triggers })), "battery": l.input.battery,
        }))
    };
    let one = |key: &str, f: Option<&Found>, p: Profile| {
        let (vid, pid) = f.map(|f| (f.vid, f.pid)).or_else(|| parse(key)).unwrap_or_default();
        let (kind, name) = f.map(|f| (f.kind, f.name.clone())).unwrap_or_else(|| {
            let (k, n) = models::find(vid, pid).unwrap_or((Kind::Other, "Controller"));
            (k, n.into())
        });
        let proto = pads::proto(vid, pid);
        let live = live(key);
        json!({
            "id": key, "vid": vid, "pid": pid, "name": name, "kind": kind, "type": kind.label(), "layout": kind.layout(), "connected": f.is_some(),
            "link": f.and_then(|f| f.bluetooth).map(|b| if b { "bluetooth" } else { "usb" }),
            "battery": live.as_ref().map(|l| l["battery"].clone()).filter(|b| !b.is_null()).or_else(|| f.and_then(|f| f.battery).map(|b| json!(b))),
            // What can be done with it here.
            "reads": f.is_some_and(|f| proto.is_some() || !matches!(f.at, Where::Hid(_))),
            "tested": f.is_some_and(Found::tested),
            "color": matches!(proto, Some(Proto::DualShock4 | Proto::DualSense)),
            "players": match proto { Some(Proto::DualSense) => 5, Some(Proto::Switch | Proto::Wii) => 4, _ => 0 },
            "saved": named.get(key).into_iter().flatten().map(|(name, o)| json!({ "name": name, "on": alike(o, &p) })).collect::<Vec<_>>(),
            "profile": p, "live": live,
        })
    };
    let mut list: Vec<_> = found.iter().map(|f| one(&f.key, Some(f), profiles.remove(&f.key).unwrap_or_default())).collect();
    for key in named.keys().filter(|k| found.iter().all(|f| f.key != **k)) {
        profiles.entry(key.clone()).or_default();
    }
    list.extend(profiles.into_iter().map(|(key, p)| one(&key, None, p)));
    Ok(json!({ "controllers": list, "buttons": pads::BUTTONS, "driver": driver, "hider": hider, "emulates": cfg!(any(windows, target_os = "linux")) }))
}

fn parse(key: &str) -> Option<(u16, u16)> {
    let (v, p) = key.split('#').next()?.split_once('-')?;
    Some((u16::from_str_radix(v, 16).ok()?, u16::from_str_radix(p, 16).ok()?))
}

/// An order of the page. `do` says which.
pub fn act(s: &Arc<Service>, v: &Value) -> Result<()> {
    let state = &s.parts.controllers;
    let key = v["id"].as_str().filter(|k| k.len() < 20 && parse(k).is_some()).ok_or_else(|| Error::Invalid("missing id".into()))?;
    let find = || seen(s, true).0.into_iter().find(|f| f.key == key).ok_or(Error::Offline);
    let byte = |name: &str, max: f64| number(&v[name], 0.0, max).map(|n| n as u8);
    let start = |p: Option<Profile>| {
        let mut runs = lock(&state.runs);
        let Some(runs) = &mut *runs else { return invalid("that section is turned off") };
        // The old one first: it holds the controller.
        drop(runs.remove(key));
        runs.insert(key.into(), Run::start(s, key, p));
        Ok(())
    };
    match v["do"].as_str() {
        // The page reads it. It is asked again every second, and it ends on its own when it stops asking.
        Some("look") => {
            {
                let mut runs = lock(&state.runs);
                let Some(runs) = &mut *runs else { return invalid("that section is turned off") };
                if runs.get(key).is_some_and(|r| r.renew() || r.emulates()) {
                    return Ok(());
                }
            }
            start(None)
        }
        Some("rumble") => {
            let (strong, weak, f) = (byte("strong", 255.0)?, byte("weak", 255.0)?, find()?);
            let mut shake = lock(&state.shake);
            *shake = None;
            *shake = Some(Shake::new(&f, strong, weak, Duration::from_millis(1200))?);
            Ok(())
        }
        Some("save") => {
            let old = saved(s).profiles.remove(key).unwrap_or_default();
            let new = change(&v["profile"], &old)?;
            if (&new.light, new.player) != (&old.light, old.player) {
                let f = find()?;
                let proto = pads::proto(f.vid, f.pid).ok_or_else(|| Error::Invalid("this controller has no lights that can be changed".into()))?;
                open_hid(&f, proto)?.light(new.light.as_ref().map(|c| color(&c.as_str().into())).transpose()?, new.player)?;
            }
            store(s, key, &new)?;
            if new.on { start(Some(new)) } else { Ok(()) }
        }
        Some("turn") => {
            let on = v["on"].as_bool().ok_or_else(|| Error::Invalid("missing on".into()))?;
            let mut p = saved(s).profiles.remove(key).unwrap_or_default();
            if on {
                ready(&p, os::drivers())?;
            }
            p.on = on;
            store(s, key, &p)?;
            if on {
                return start(Some(p));
            }
            let run = lock(&state.runs).as_mut().and_then(|r| r.remove(key));
            drop(run);
            Ok(())
        }
        // Copies with a name of what is set now.
        Some("keep") => {
            let name = v["name"].as_str().unwrap_or_default().trim();
            check_name(name)?;
            s.alter(|c| {
                let now = Profile { on: false, ..c.controllers.profiles.get(key).cloned().unwrap_or_default() };
                let all = c.controllers.named.entry(key.into()).or_default();
                all.insert(name.into(), now);
                if all.len() > MAX_NAMED { invalid("there are already 50 saved profiles") } else { Ok(()) }
            })
        }
        Some("use") => wear(s, key, v["name"].as_str().unwrap_or_default()),
        Some("drop") => s.alter(|c| {
            if let Some(all) = c.controllers.named.get_mut(key) {
                all.remove(v["name"].as_str().unwrap_or_default());
            }
            c.controllers.named.retain(|_, all| !all.is_empty());
            Ok(())
        }),
        // Forgets what is saved of one.
        Some("forget") => {
            let run = lock(&state.runs).as_mut().and_then(|r| r.remove(key));
            drop(run);
            s.alter(|c| {
                c.controllers.profiles.remove(key);
                Ok(())
            })
        }
        _ => invalid("unknown order"),
    }
}

/// The same but for whether it emulates.
fn alike(a: &Profile, b: &Profile) -> bool {
    Profile { on: b.on, ..a.clone() } == *b
}

/// Whether the profile with that name is the one in use.
pub fn worn(c: &Config, key: &str, name: &str) -> bool {
    let now = c.controllers.profiles.get(key).cloned().unwrap_or_default();
    c.controllers.named.get(key).and_then(|all| all.get(name)).is_some_and(|p| alike(p, &now))
}

/// Puts a saved profile in place. The emulation stays on or off, as it was. A controller that is not connected takes it when it comes.
pub fn wear(s: &Arc<Service>, key: &str, name: &str) -> Result<()> {
    let all = saved(s);
    let Some(new) = all.named.get(key).and_then(|a| a.get(name)) else { return invalid("that profile does not exist") };
    let old = all.profiles.get(key).cloned().unwrap_or_default();
    let new = Profile { on: old.on, ..new.clone() };
    if new == old {
        return Ok(());
    }
    if new.on {
        ready(&new, os::drivers())?;
    }
    if (&new.light, new.player) != (&old.light, old.player)
        && let Some(f) = seen(s, true).0.into_iter().find(|f| f.key == key)
        && let Some(proto) = pads::proto(f.vid, f.pid)
    {
        open_hid(&f, proto)?.light(new.light.as_ref().map(|c| color(&c.as_str().into())).transpose()?, new.player)?;
    }
    store(s, key, &new)?;
    if new.on
        && let Some(runs) = &mut *lock(&s.parts.controllers.runs)
    {
        // The old one first: it holds the controller.
        drop(runs.remove(key));
        runs.insert(key.into(), Run::start(s, key, Some(new)));
    }
    Ok(())
}

/// Adds the profiles with a name of a file, without replacing those that are here.
pub fn merge_named(c: &mut Config, new: BTreeMap<String, BTreeMap<String, Profile>>) -> Result<()> {
    for (key, profiles) in new {
        if key.len() >= 20 || parse(&key).is_none() {
            return invalid("missing id");
        }
        let mine = c.controllers.named.entry(key).or_default();
        for (name, mut p) in profiles {
            check_name(&name)?;
            p.check()?;
            p.on = false;
            mine.entry(name).or_insert(p);
        }
        if mine.len() > MAX_NAMED {
            return invalid("there are already 50 saved profiles");
        }
    }
    if c.controllers.named.len() > MAX_PROFILES { invalid("there are too many controller profiles") } else { Ok(()) }
}

/// Adds the profiles of a file. The emulation of none is turned on, and one that is on here stays as it is.
pub fn merge(c: &mut Config, new: BTreeMap<String, Profile>) -> Result<()> {
    let all = &mut c.controllers.profiles;
    for (key, mut p) in new {
        if key.len() >= 20 || parse(&key).is_none() {
            return invalid("missing id");
        }
        p.check()?;
        p.on = false;
        if !all.get(&key).is_some_and(|old| old.on) {
            all.insert(key, p);
        }
    }
    if all.len() > MAX_PROFILES { invalid("there are too many controller profiles") } else { Ok(()) }
}

/// The profile that arrives, checked. Only "turn" turns it on or off.
fn change(v: &Value, old: &Profile) -> Result<Profile> {
    let mut new: Profile = serde_json::from_value(v.clone()).map_err(|e| Error::Invalid(e.to_string()))?;
    new.check()?;
    new.on = old.on;
    Ok(new)
}

/// Whether there is everything it takes to turn it on.
fn ready(p: &Profile, (driver, hider): (bool, bool)) -> Result<()> {
    if !cfg!(any(windows, target_os = "linux")) {
        return invalid("the emulation does not work on this system");
    }
    if p.target == Target::Keys && !p.types() {
        return invalid("no button does anything else yet. Give one a key, or choose a virtual controller");
    }
    // Windows simulates keys without help.
    if !driver && (p.target != Target::Keys || !cfg!(windows)) {
        return Err(Error::Busy(if cfg!(windows) { "ViGEmBus is not installed" } else { "this user cannot use /dev/uinput" }.into()));
    }
    if p.hide && p.target != Target::Keys && !hider {
        return Err(Error::Busy("HidHide is not installed".into()));
    }
    Ok(())
}

fn store(s: &Service, key: &str, p: &Profile) -> Result<()> {
    s.alter(|c| {
        if *p == Profile::default() {
            c.controllers.profiles.remove(key);
        } else {
            c.controllers.profiles.insert(key.into(), p.clone());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_profile_never_turns_it_on() {
        let key = "1234-0001";
        let p = |inner, on| Profile { left: shape::Stick { inner, ..Default::default() }, on, ..Default::default() };
        let mut c = Config::default();
        merge_named(&mut c, [(key.into(), [("Race".into(), p(20, true))].into())].into()).unwrap();
        assert!(!c.controllers.named[key]["Race"].on);
        assert!(!worn(&c, key, "Race") && !worn(&c, key, "Other"));
        c.controllers.profiles.insert(key.into(), p(20, true));
        assert!(worn(&c, key, "Race"));
        // What is here stays.
        merge_named(&mut c, [(key.into(), [("Race".into(), p(5, false))].into())].into()).unwrap();
        assert_eq!(c.controllers.named[key]["Race"].left.inner, 20);
        for bad in [("x", "a", 5), (key, " ", 5), (key, "a", 99)] {
            assert!(merge_named(&mut c.clone(), [(bad.0.into(), [(bad.1.into(), p(bad.2, false))].into())].into()).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn saving_never_turns_it_on() {
        let old = Profile { on: true, ..Default::default() };
        let new = json!({"left": {"inner": 12}, "map": {"a": {"t": "key", "key": 4}}, "on": true});
        assert!(!change(&new, &Profile::default()).unwrap().on);
        assert!(change(&json!({"on": false}), &old).unwrap().on);
        for bad in [json!({"left": {"inner": 99}}), json!({"map": {"a": {"t": "run", "path": "x"}}}), json!({"player": -1}), json!(3), Value::Null] {
            assert!(change(&bad, &old).is_err(), "{bad}");
        }
        let kept = Saved { profiles: [("054c-0ce6".to_string(), change(&new, &old).unwrap())].into(), ..Default::default() };
        let text = serde_json::to_string(&kept).unwrap();
        assert!(!text.contains("hidden"));
        assert_eq!(serde_json::from_str::<Saved>(&text).unwrap(), kept);
        assert_eq!(serde_json::from_str::<Saved>("{}").unwrap(), Saved::default());
    }

    #[test]
    fn from_a_file() {
        let p = |player, on| Profile { player, on, ..Default::default() };
        let file = |key: &str, p: Profile| BTreeMap::from([(key.to_string(), p)]);
        let mut c = Config::default();
        merge(&mut c, file("054c-0ce6", p(1, true))).unwrap();
        assert_eq!(c.controllers.profiles, file("054c-0ce6", p(1, false)));
        c.controllers.profiles = file("054c-0ce6", p(2, true));
        merge(&mut c, file("054c-0ce6", p(3, true))).unwrap();
        assert_eq!(c.controllers.profiles, file("054c-0ce6", p(2, true)));
        assert!(merge(&mut c, file("x", p(1, false))).is_err() && merge(&mut c, file("054c-0ce6", p(9, false))).is_err());
        assert!(merge(&mut c, (0..=MAX_PROFILES).map(|i| (format!("{i:04x}-0001"), p(1, false))).collect()).is_err());
    }

    #[test]
    fn what_is_missing() {
        let keys = Profile { map: [("a".to_string(), shape::Action::Key { key: 4 })].into(), ..Default::default() };
        let pad = Profile { target: Target::Xbox, hide: true, ..Default::default() };
        assert!(ready(&Profile::default(), (true, true)).is_err(), "it would do nothing");
        assert_eq!(ready(&keys, (false, false)).is_ok(), cfg!(windows));
        assert!(ready(&pad, (false, true)).is_err() && ready(&pad, (true, false)).is_err());
        let can = cfg!(any(windows, target_os = "linux"));
        assert_eq!(ready(&pad, (true, true)).is_ok(), can);
        assert_eq!(ready(&Profile { hide: false, ..pad }, (true, false)).is_ok(), can);
    }

    #[test]
    fn keys() {
        assert_eq!(parse("054c-0ce6#2"), Some((0x054c, 0x0ce6)));
        assert_eq!(parse("054c"), None);
        let f = Found::new(0x1234, 1, "Some pad", None, None, Where::XInput(0));
        assert_eq!((f.key.as_str(), f.name.as_str(), f.kind), ("1234-0001", "Some pad", Kind::Other));
        let xbox = |at| Found::new(0x045e, 0x0b13, "", None, None, at).tested();
        assert!(xbox(Where::XInput(0)) && !xbox(Where::Evdev("x".into())) && !f.tested());
    }
}
