// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Common model: each driver describes its settings as data and the interface is generated from them.

use crate::usages::Usage;
use hidapi::{DeviceInfo, HidApi};
use serde::Serialize;
use serde_json::{Map, Value};
use std::{collections::{BTreeMap, BTreeSet}, sync::Mutex};

#[derive(Serialize, Clone, Debug)]
pub struct Setting {
    pub id: &'static str,
    pub group: &'static str,
    pub label: String,
    #[serde(flatten)]
    pub kind: Kind,
    /// `null` if the device does not allow reading it.
    pub value: Value,
    pub help: &'static str,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    Info,
    Toggle,
    Range { min: f64, max: f64, step: f64, unit: &'static str },
    Choice { options: Vec<Opt> },
    /// `{effect, colors: ["#rrggbb"], speed, direction, keys: {key id: "#rrggbb"}}`
    Effect { options: Vec<EffectOpt>, keys: Vec<Key> },
    /// `{on, a, b}` with key ids.
    KeyPair { keys: Vec<Key> },
    /// `{key id: {act, rel, rt, down, up}}` in millimeters. When writing, only the keys that change are needed.
    KeyTravel { keys: Vec<Key>, max: f64 },
    /// `{key id: {n, f}}`: what it does on each layer. When writing, only the keys that change are needed.
    /// A function starting with `combo` is a key press: a HID modifier byte and a key byte follow, in hexadecimal.
    KeyMap { keys: Vec<Key>, actions: Vec<Action>, layers: Vec<&'static str>, combo: &'static str },
    /// List of `crate::macros::Macro`, sorted by `id`. `taken` are the numbers of macros that cannot be shown.
    Macros { keys: Vec<Usage>, max: u8, repeat: bool, #[serde(skip_serializing_if = "Vec::is_empty")] taken: Vec<u8> },
    /// One gain per band.
    Bands { labels: Vec<String>, min: i8, max: i8 },
    /// `{key id: {do, text, color}}`: a `crate::actions::Action` or null, and what the key shows. When writing, only what changes is needed.
    /// `screens` have text and color, `lights` only color. `names`: the text of the keys that have an action and no text of their own.
    Deck { keys: Vec<Key>, screens: Vec<u8>, lights: Vec<u8>, names: BTreeMap<String, String> },
}

#[derive(Serialize, Clone, Debug)]
pub struct Opt {
    pub value: Value,
    pub label: String,
}

pub fn opt(value: impl Into<Value>, label: impl Into<String>) -> Opt {
    Opt { value: value.into(), label: label.into() }
}

#[derive(Serialize, Clone, Debug)]
pub struct Action {
    pub group: &'static str,
    pub label: String,
    pub value: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct EffectOpt {
    pub value: &'static str,
    pub label: &'static str,
    pub colors: u8,
    pub speed: bool,
    pub direction: bool,
    /// One color per key.
    pub keys: bool,
    /// It needs all its colors: fewer do not mean one color or random ones.
    pub exact: bool,
}

/// What a control looks like. Actions of the same control share its place, and its name before the comma.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    #[default]
    Key,
    Button,
    Dial,
    Lever,
}

/// Row, position, width and height, in key units.
pub type Spot = [f32; 4];

#[derive(Serialize, Clone, Debug)]
pub struct Key {
    pub id: u8,
    pub label: &'static str,
    pub row: f32,
    pub x: f32,
    pub w: f32,
    pub h: f32,
    pub form: Form,
    /// Where it is on the "ansi" and "jis" versions of a keyboard that does not say which one it is. `None`: it is not there.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other: Vec<(&'static str, Option<Spot>)>,
    /// It keeps the function given to it but always sends this media key, one of `usages`. Zero: nothing a program can see.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sends: Option<u8>,
}

impl Key {
    pub fn new(id: u8, label: &'static str, row: impl Into<f32>, x: f32, w: f32) -> Self {
        Key { id, label, row: row.into(), x, w, h: 1.0, form: Form::Key, other: vec![], sends: None }
    }

    /// A control that is not a key. `keys::arrange` gives it a place.
    pub fn control(id: u8, label: &'static str, form: Form) -> Self {
        Key { form, ..Key::new(id, label, 0u8, 0.0, 1.0) }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The value is invalid: nothing was sent.
    Invalid(String),
    /// The device is asleep, off or out of range.
    Offline,
    /// The device rejects the command.
    Rejected(String),
    Io(String),
    /// Something on the computer, not the device, prevents it.
    Busy(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::Invalid(e) => write!(f, "Invalid value: {e}."),
            Error::Offline => write!(f, "Not responding. It may be off, asleep or out of range."),
            Error::Rejected(e) => write!(f, "The device rejected the command ({e})."),
            Error::Busy(e) => write!(f, "Cannot enable: {e}."),
            Error::Io(e) => write!(f, "Communication error: {e}."),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// `last` with those batteries, or `None` if it had others or if something else that was asked on the way has changed.
pub(crate) fn recharged(last: &[Setting], now: impl IntoIterator<Item = (&'static str, Value)>) -> Option<Vec<Setting>> {
    let battery = |id: &str| matches!(id, "battery" | "battery_left" | "battery_right" | "battery_case" | "battery_spare");
    let mut out = last.to_vec();
    let mut left = out.iter().filter(|s| battery(s.id)).count();
    if left == 0 {
        return None;
    }
    for (id, value) in now {
        let s = out.iter_mut().find(|s| s.id == id)?;
        if battery(id) {
            (s.value, left) = (value, left.checked_sub(1)?);
        } else if s.value != value {
            return None;
        }
    }
    (left == 0).then_some(out)
}

/// The same with settings.
pub(crate) fn recharged_with(last: &[Setting], now: Vec<Setting>) -> Option<Vec<Setting>> {
    recharged(last, now.into_iter().map(|s| (s.id, s.value)))
}

/// Permanent copy of a text that is only known once the device is read. Each different text is kept once.
pub fn intern(s: &str) -> &'static str {
    static SEEN: Mutex<BTreeSet<&str>> = Mutex::new(BTreeSet::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = seen.get(s) {
        return old;
    }
    let new: &'static str = String::from(s).leak();
    seen.insert(new);
    new
}

pub fn invalid<T>(msg: &str) -> Result<T> {
    Err(Error::Invalid(msg.into()))
}

/// Names of the models tested on real hardware. CONTRIBUTING.md says what that takes.
pub const TESTED: &[&str] = &["Razer Huntsman V3 Pro TKL", "Logitech PRO X SUPERLIGHT 2c"];

/// Always created and used on its connection's thread.
pub trait Driver {
    /// Stable across reconnections. No plain-text serial number.
    fn id(&self) -> String;
    fn name(&self) -> String;
    /// `keyboard`, `mouse`, `headset`, `controller`, `deck` or `accessory`.
    fn category(&self) -> &'static str;
    /// Someone has used it on the real device.
    fn verified(&self) -> bool {
        TESTED.contains(&self.name().as_str())
    }
    fn read(&mut self) -> Result<Vec<Setting>>;
    /// `last`, which is what `read` gave, with the battery of now and with the orders that `read` has for it, or `None` if everything
    /// has to be read. Before the battery goes what tells `read` that the device is awake and, if there is one, the profile in use.
    fn read_battery(&mut self, _last: &[Setting]) -> Result<Option<Vec<Setting>>> {
        Ok(None)
    }
    /// Whether the device has reconnected, going by what it has already said. Asked every second: it also keeps alive what needs it.
    fn reconnected(&mut self) -> bool {
        false
    }
    /// Sends once more the lights that the device drops by itself, and says how long until the next time. `None` if nothing has to be repeated.
    fn again(&mut self) -> Option<std::time::Duration> {
        None
    }
    /// Validates before sending. The caller reads back to verify.
    fn write(&mut self, id: &str, value: &Value) -> Result<()>;
    /// Setting that lives in device memory: it is not part of the application's profiles.
    fn stored(&self, _id: &str) -> bool {
        false
    }
    /// Setting that, when changed, makes the device load other values into the rest.
    fn reloads(&self, _id: &str) -> bool {
        false
    }
    /// On devices with onboard profiles, whether each one has its own value. The rest is common to all of them.
    fn per_profile(&self, _id: &str) -> bool {
        true
    }
    /// The nearest value the device can store, for ranges whose real step grows along the way.
    fn fit(&self, _id: &str, value: &Value) -> Value {
        value.clone()
    }
    /// Onboard profiles the current state can be saved to.
    fn slots(&self) -> u8 {
        0
    }
    fn read_slot(&mut self, _slot: u8) -> Result<Map<String, Value>> {
        invalid("this device does not store profiles")
    }
    /// Writes those settings to the onboard profile.
    fn write_slot(&mut self, _slot: u8, _settings: &Map<String, Value>) -> Result<()> {
        invalid("this device does not store profiles")
    }
}

pub type Devices = Vec<Box<dyn Driver>>;

/// One physical connection. Devices on the same receiver share it and must be used from a single thread.
pub struct Link {
    pub key: String,
    pub open: fn(&HidApi, &[DeviceInfo], &str) -> Result<Devices>,
}

static ONE: Mutex<()> = Mutex::new(());

/// One at a time on macOS, where hidapi keeps the last error in one place for every thread.
fn alone() -> Option<std::sync::MutexGuard<'static, ()>> {
    cfg!(target_os = "macos").then(|| ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

pub fn open(api: &HidApi, d: &DeviceInfo) -> hidapi::HidResult<hidapi::HidDevice> {
    let _guard = alone();
    d.open_device(api)
}

pub fn open_path(api: &HidApi, path: &std::ffi::CStr) -> hidapi::HidResult<hidapi::HidDevice> {
    let _guard = alone();
    api.open_path(path)
}

/// On macOS every caller shares one IOKit manager, tied to the first thread that lists devices: once that thread ends, listing
/// them again crashes the program. So the first one never ends, and they go one at a time.
pub fn hid() -> hidapi::HidResult<HidApi> {
    let _guard = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    #[cfg(target_os = "macos")]
    {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(HidApi::new().is_ok());
                loop {
                    std::thread::park();
                }
            });
            let _ = rx.recv();
        });
    }
    HidApi::new()
}

/// To open what is already known, without listing every device again. Its own list is that of the first time.
pub fn opener() -> hidapi::HidResult<&'static HidApi> {
    static API: std::sync::OnceLock<HidApi> = std::sync::OnceLock::new();
    if let Some(api) = API.get() {
        return Ok(api);
    }
    let api = hid()?;
    Ok(API.get_or_init(|| api))
}

/// Another way in to a device already open, for a thread that waits for what it says.
pub fn reopen(path: &std::ffi::CStr) -> Result<hidapi::HidDevice> {
    opener().and_then(|api| open_path(api, path)).map_err(|e| Error::Io(e.to_string()))
}

pub fn links(all: &[DeviceInfo]) -> Vec<Link> {
    let lamps = crate::lamps::links(all, |d| !own_links(d).is_empty());
    own_links(all).into_iter().chain(lamps).collect()
}

fn own_links(all: &[DeviceInfo]) -> Vec<Link> {
    all.iter().filter_map(|d| crate::razer_keyboard::link(d).or_else(|| crate::razer_lights::link(d)).or_else(|| crate::razer_mouse::link(d)).or_else(|| crate::via::link(d)).or_else(|| crate::logitech::link(d))).chain(crate::headsets::links(all)).chain(crate::keyboards::links(all)).chain(crate::mice::links(all)).chain(crate::gamepads::links(all)).chain(crate::decks::links(all)).collect()
}

pub fn number(v: &Value, min: f64, max: f64) -> Result<f64> {
    match v.as_f64() {
        Some(n) if (min..=max).contains(&n) => Ok(n),
        _ => Err(Error::Invalid(format!("expected a number between {min} and {max}"))),
    }
}

pub fn color(v: &Value) -> Result<[u8; 3]> {
    let parse = || {
        let h = v.as_str()?.strip_prefix('#')?;
        if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(h, 16).ok()?;
        Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
    };
    parse().map_or_else(|| invalid("expected a #rrggbb color"), Ok)
}

pub fn hex(c: &[u8]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_batteries_change() {
        let s = |id, value| Setting { id, group: "", label: String::new(), kind: Kind::Info, value, help: "" };
        let last = [s("dpi", json!(800)), s("battery_left", json!("50 %")), s("battery_right", json!("40 %"))];
        let now = |list: &[(&'static str, Value)]| recharged(&last, list.iter().cloned()).map(|s| s.iter().map(|s| s.value.clone()).collect::<Vec<_>>());
        let (left, right) = (("battery_left", json!("49 %")), ("battery_right", json!("39 %")));
        assert_eq!(now(&[("dpi", json!(800)), left.clone(), right.clone()]), Some(vec![json!(800), json!("49 %"), json!("39 %")]));
        // One is missing, there is one more, another setting changed or was not there.
        for list in [vec![], vec![left.clone()], vec![left.clone(), right.clone(), ("battery", json!("1 %"))], vec![("dpi", json!(900)), left.clone(), right.clone()], vec![("profile", json!(1)), left, right]] {
            assert_eq!(now(&list), None, "{list:?}");
        }
        assert!(recharged(&last[..1], [("dpi", json!(800))]).is_none());
    }
    use serde_json::json;

    #[test]
    fn values() {
        assert_eq!(color(&json!("#ff8000")), Ok([255, 128, 0]));
        for v in [json!("#ff80"), json!("ff8000"), json!("#+f8000"), json!("#ñññ"), json!(5), json!(null)] {
            assert!(color(&v).is_err(), "{v}");
        }
        assert_eq!(number(&json!(5), 0.0, 5.0), Ok(5.0));
        for v in [json!(6), json!(-1), json!("5"), json!(null)] {
            assert!(number(&v, 0.0, 5.0).is_err(), "{v}");
        }
    }
}
