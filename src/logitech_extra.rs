// SPDX-FileCopyrightText: 2012-2013 Daniel Pavel, 2014-2024 Solaar contributors
// SPDX-FileCopyrightText: 2026 Henry Seng
// SPDX-FileCopyrightText: 2026 Hicham Bouchikhi
// SPDX-FileCopyrightText: 2026 lamasniper7654
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! HID++ 2.0 features shown if the device declares them: lights, wheel, pointer, keyboard and buttons.
//! Based on Solaar (GPL-2.0-or-later); microphone per yeti-gx-linux (MIT), 0x8080 per PeriHub (MIT) and 0x1c00 and the times of 0x8071 also per G-Lite (MIT). No host switching: it leaves the user without a device.

use crate::{buttons::Buttons, device::*, headsets::{Input, check}, keys::{Board, arrange, board}, usages};
use serde_json::{Map, Value};
use std::{collections::{BTreeMap, HashMap}, thread::sleep, time::Duration};

type Ask<'a> = &'a dyn Fn(u16, u8, &[u8]) -> Result<Vec<u8>>;

struct Extra<'a> {
    buttons: &'a Buttons,
    ask: Ask<'a>,
    features: &'a HashMap<u16, u8>,
}

struct Feature {
    id: u16,
    /// Prefix of its setting ids.
    prefix: &'static str,
    read: fn(&Extra) -> Result<Vec<Setting>>,
    write: fn(&Extra, &str, &Input, &Value) -> Result<()>,
}

const FEATURES: &[Feature] = &[
    Feature { id: 0x2110, prefix: "smart_shift", read: |x| smart_shift(x, 0x2110, 0), write: |x, id, i, _| set_smart_shift(x, 0x2110, 0, id, i) },
    Feature { id: 0x2111, prefix: "smart_shift", read: |x| smart_shift(x, 0x2111, 1), write: |x, id, i, _| set_smart_shift(x, 0x2111, 1, id, i) },
    Feature { id: 0x2120, prefix: "hires_scroll", read: hires_scroll, write: |x, _, i, _| x.set(0x2120, 1, &[i.n as u8]) },
    Feature { id: 0x2121, prefix: "wheel_", read: wheel, write: set_wheel },
    Feature { id: 0x2150, prefix: "thumb_invert", read: thumb, write: |x, _, i, _| x.set(0x2150, 2, &[x.get(0x2150, 1, &[])?[0], i.n as u8]) },
    Feature { id: 0x2205, prefix: "pointer_speed", read: pointer, write: |x, _, i, _| x.set(0x2205, 1, &i.n.to_be_bytes()) },
    Feature { id: 0x1b04, prefix: "remap_", read: buttons, write: remap },
    Feature { id: 0x40a0, prefix: "fn_swap", read: |x| fn_swap(x, 0x40a0), write: |x, _, i, _| x.set(0x40a0, 1, &[i.n as u8]) },
    Feature { id: 0x40a2, prefix: "fn_swap", read: |x| fn_swap(x, 0x40a2), write: |x, _, i, _| x.set(0x40a2, 1, &[i.n as u8]) },
    Feature { id: 0x40a3, prefix: "fn_swap", read: |x| fn_swap(x, 0x40a3), write: |x, _, i, _| x.set(0x40a3, 1, &[host(x)?, i.n as u8]) },
    Feature { id: 0x4521, prefix: "disable_", read: disabled_keys, write: disable_key },
    Feature { id: 0x4530, prefix: "platform", read: dual_platform, write: |x, _, i, _| x.set(0x4530, 2, &[i.n as u8]) },
    Feature { id: 0x4531, prefix: "platform", read: platform, write: |x, _, i, _| x.set(0x4531, 3, &[0xff, i.n as u8]) },
    Feature { id: 0x1c00, prefix: "assign", read: assigned, write: |x, _, _, v| assign(x, v) },
    Feature { id: 0x1982, prefix: "backlight", read: backlight, write: set_backlight },
    Feature { id: 0x1983, prefix: "backlight", read: backlight_time, write: set_backlight_time },
    Feature { id: 0x8040, prefix: "brightness", read: brightness, write: set_brightness },
    Feature { id: 0x8070, prefix: "light_", read: |x| lights(x, 0x8070), write: |x, id, i, _| set_lights(x, 0x8070, id, i) },
    Feature { id: 0x8071, prefix: "light_", read: |x| lights(x, 0x8071), write: |x, id, i, _| set_lights(x, 0x8071, id, i) },
    Feature { id: 0x8071, prefix: "boot_", read: boot, write: set_boot },
    Feature { id: 0x8071, prefix: "rest_", read: rest, write: set_rest },
    Feature { id: 0x8080, prefix: "paint", read: old_per_key, write: |x, _, _, v| old_paint(x, v) },
    Feature { id: 0x8081, prefix: "paint", read: per_key, write: |x, _, _, v| paint(x, v) },
    Feature { id: 0x19b0, prefix: "haptic", read: haptic, write: |x, _, i, _| x.set(0x19b0, 2, &if i.n == 0 { [0, 0x32] } else { [1, i.n as u8] }) },
    Feature { id: 0x19c0, prefix: "force_", read: force, write: set_force },
    Feature { id: 0x1b0c, prefix: "click_", read: analog, write: set_analog },
    Feature { id: 0x4600, prefix: "crown", read: crown, write: |x, _, i, _| x.set(0x4600, 2, &[0, 2 - i.n as u8]) },
    Feature { id: 0x8370, prefix: "mic_", read: microphone, write: |x, id, i, _| x.set(0x8370, 3, &if id == "mic_gain" { [0, 1, i.n as u8] } else { [0, 5, 6 + i.n as u8] }) },
    Feature { id: 0x1f20, prefix: "idle", read: idle, write: |x, _, i, _| x.set(0x1f20, 2, &[i.n as u8]) },
];

/// A failing feature does not hide the others, but if none answers the device is gone and we stop.
pub fn read(ask: Ask, features: &HashMap<u16, u8>, buttons: &Buttons) -> Vec<Setting> {
    let x = Extra { ask, features, buttons };
    let mut out: Vec<Setting> = Vec::new();
    let mut silent = 0;
    for f in FEATURES.iter().filter(|f| x.has(f.id)) {
        match (f.read)(&x) {
            Ok(s) => {
                silent = 0;
                for s in s {
                    if out.iter().all(|o| o.id != s.id) {
                        out.push(s);
                    }
                }
            }
            Err(Error::Offline) if silent == 1 => break,
            Err(Error::Offline) => silent += 1,
            Err(_) => {}
        }
    }
    out
}

/// Gives back to the device the buttons it had handed over.
pub fn release(ask: Ask, buttons: &Buttons) {
    for cid in buttons.all() {
        let [a, b] = cid.to_be_bytes();
        buttons.free(cid);
        let _ = ask(0x1b04, 3, &[a, b, KEEP, 0, 0]);
    }
}

pub fn write(ask: Ask, features: &HashMap<u16, u8>, buttons: &Buttons, id: &str, v: &Value) -> Result<()> {
    let x = Extra { ask, features, buttons };
    for f in FEATURES.iter().filter(|f| x.has(f.id) && id.starts_with(f.prefix)) {
        if let Some(s) = (f.read)(&x)?.iter().find(|s| s.id == id) {
            let input = if matches!(s.kind, Kind::KeyMap { .. }) { Input::default() } else { check(&s.kind, v)? };
            return (f.write)(&x, id, &input, v);
        }
    }
    invalid("unknown setting")
}

impl Extra<'_> {
    fn has(&self, f: u16) -> bool {
        self.features.contains_key(&f)
    }

    /// Always at least 16 bytes: every fixed index stays in bounds.
    fn get(&self, f: u16, func: u8, args: &[u8]) -> Result<Vec<u8>> {
        let mut r = (self.ask)(f, func, args)?;
        r.resize(16.max(r.len()), 0);
        Ok(r)
    }

    fn set(&self, f: u16, func: u8, args: &[u8]) -> Result<()> {
        self.get(f, func, args).map(drop)
    }

    /// The feature table (0x0001) also gives each feature's version.
    fn version(&self, f: u16) -> Result<u8> {
        let i = self.features.get(&f).copied().unwrap_or(0);
        Ok(self.get(1, 1, &[i])?[3])
    }
}

const WHEEL: &str = "Wheel";
const KEYBOARD: &str = "Keyboard";
const LIGHT: &str = "Lighting";

fn setting(id: &'static str, group: &'static str, label: impl Into<String>, kind: Kind, value: impl Into<Value>, help: &'static str) -> Setting {
    Setting { id, group, label: label.into(), kind, value: value.into(), help }
}

fn range(min: u16, max: u16, step: u16, unit: &'static str) -> Kind {
    Kind::Range { min: min as f64, max: max as f64, step: step as f64, unit }
}

fn be(r: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([r[at], r[at + 1]])
}

/// `null` if the value read is not among the options.
fn choice(options: Vec<Opt>, value: u16) -> (Kind, Value) {
    let value = options.iter().find(|o| o.value == value).map_or(Value::Null, |o| o.value.clone());
    (Kind::Choice { options }, value)
}

/// 0x2111 is 0x2110 with one extra function in front.
fn smart_shift(x: &Extra, f: u16, first: u8) -> Result<Vec<Setting>> {
    let r = x.get(f, first, &[])?;
    let (kind, mode) = choice(vec![opt(1, "Free spin"), opt(2, "Ratchet")], r[0] as u16);
    let mut out = vec![
        setting("smart_shift_mode", WHEEL, "Wheel mode", kind, mode, ""),
        setting("smart_shift_threshold", WHEEL, "Release speed", range(1, 50, 1, ""), r[1].clamp(1, 50), "In ratchet mode, spinning faster than this switches the wheel to free spin. At 50 it never releases."),
    ];
    if first == 1 && x.get(f, 0, &[])?[0] & 1 != 0 {
        out.push(setting("smart_shift_torque", WHEEL, "Ratchet strength", range(1, 100, 1, "%"), r[2].clamp(1, 100), ""));
    }
    Ok(out)
}

/// 0 means unchanged.
fn set_smart_shift(x: &Extra, f: u16, first: u8, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let args = match id {
        "smart_shift_mode" => vec![n],
        "smart_shift_threshold" => vec![0, if n >= 50 { 255 } else { n }],
        _ => vec![x.get(f, first, &[])?[0], 0, n],
    };
    x.set(f, first + 1, &args)
}

const HIRES: &str = "May make some programs scroll too fast.";

fn hires_scroll(x: &Extra) -> Result<Vec<Setting>> {
    Ok(vec![setting("hires_scroll", WHEEL, "High-resolution scrolling", Kind::Toggle, x.get(0x2120, 0, &[])?[0] != 0, HIRES)])
}

fn wheel(x: &Extra) -> Result<Vec<Setting>> {
    let (caps, mode) = (x.get(0x2121, 0, &[])?[1], x.get(0x2121, 1, &[])?[0]);
    let mut out = vec![setting("wheel_hires", WHEEL, "High-resolution scrolling", Kind::Toggle, mode & 2 != 0, HIRES)];
    if caps & 8 != 0 {
        out.push(setting("wheel_invert", WHEEL, "Invert direction", Kind::Toggle, mode & 4 != 0, ""));
    }
    Ok(out)
}

fn set_wheel(x: &Extra, id: &str, i: &Input, _: &Value) -> Result<()> {
    let bit = if id == "wheel_hires" { 2 } else { 4 };
    let mode = x.get(0x2121, 1, &[])?[0];
    x.set(0x2121, 2, &[if i.n != 0 { mode | bit } else { mode & !bit }])
}

fn thumb(x: &Extra) -> Result<Vec<Setting>> {
    Ok(vec![setting("thumb_invert", WHEEL, "Invert thumb wheel", Kind::Toggle, x.get(0x2150, 1, &[])?[1] & 1 != 0, "")])
}

fn pointer(x: &Extra) -> Result<Vec<Setting>> {
    Ok(vec![setting("pointer_speed", "Performance", "Pointer speed", range(0x2e, 0x1ff, 1, ""), be(&x.get(0x2205, 0, &[])?, 0), "256 is the default.")])
}

/// Each answer repeats the field and gives its type: 1 is a level and 5 a list. Muting is left out: 1 is muted on the Yeti X and unmuted on the Yeti GX.
fn microphone(x: &Extra) -> Result<Vec<Setting>> {
    let field = |field, kind| match x.get(0x8370, 2, &[0, field, 0]) {
        Ok(r) if r[1..3] == [field, kind] => Ok(Some(r[3])),
        Ok(_) | Err(Error::Rejected(_)) => Ok(None),
        Err(e) => Err(e),
    };
    let mut out = Vec::new();
    if let Some(n @ 0..=100) = field(1, 1)? {
        out.push(setting("mic_gain", "Microphone", "Microphone gain", range(0, 100, 1, "%"), n, ""));
    }
    if let Some(n @ 0..=1) = field(2, 5)? {
        out.push(setting("mic_lock", "Microphone", "Lower the gain on loud sounds", Kind::Toggle, n == 1, "Logitech calls it Smart Audio Lock."));
    }
    Ok(out)
}

const REMAP: [&str; 48] = ["remap_0", "remap_1", "remap_2", "remap_3", "remap_4", "remap_5", "remap_6", "remap_7", "remap_8", "remap_9", "remap_10", "remap_11", "remap_12", "remap_13", "remap_14", "remap_15", "remap_16", "remap_17", "remap_18", "remap_19", "remap_20", "remap_21", "remap_22", "remap_23", "remap_24", "remap_25", "remap_26", "remap_27", "remap_28", "remap_29", "remap_30", "remap_31", "remap_32", "remap_33", "remap_34", "remap_35", "remap_36", "remap_37", "remap_38", "remap_39", "remap_40", "remap_41", "remap_42", "remap_43", "remap_44", "remap_45", "remap_46", "remap_47"];
/// The primary button is not offered: without it the computer may become unusable.
const LEFT_BUTTON: u16 = 0x50;

struct Control {
    cid: u16,
    task: u16,
    /// The device can hand it over to this program.
    given: bool,
    group: u8,
    mask: u8,
}

/// Bits of the state of a control: handed over, and that this bit is to be changed.
const GIVEN: u8 = 1;
const KEEP: u8 = 2;
/// Values that stand for the keys from F13 to F24, above any control. The page puts a macro, a shortcut or a scene on them.
const CARRIED: u16 = 0xff00;
const CARRIERS: std::ops::RangeInclusive<u16> = 0x68..=0x73;

fn controls(x: &Extra) -> Result<Vec<Control>> {
    (0..x.get(0x1b04, 0, &[])?[0]).map(|i| x.get(0x1b04, 1, &[i]).map(|r| Control { cid: be(&r, 0), task: be(&r, 2), given: r[4] & 0xa0 == 0x20, group: r[6], mask: r[7] })).collect()
}

/// A control can take the role of those in any group of its mask.
fn targets<'a>(all: &'a [Control], c: &'a Control) -> impl Iterator<Item = &'a Control> {
    std::iter::once(c).chain(all.iter().filter(move |t| t.cid != c.cid && (1..=8).contains(&t.group) && c.mask & (1 << (t.group - 1)) != 0))
}

fn remappable(all: &[Control]) -> impl Iterator<Item = (&'static str, &Control)> {
    let own = |c: &&Control| targets(all, c).nth(1).is_some();
    // The ones that can only be handed over go last: the others keep the ids they had before there were these.
    REMAP.into_iter().zip(all.iter().filter(own).chain(all.iter().filter(move |c| c.given && !own(c))).filter(|c| c.cid != LEFT_BUTTON))
}

fn buttons(x: &Extra) -> Result<Vec<Setting>> {
    let all = controls(x)?;
    let mut out = Vec::new();
    for (id, c) in remappable(&all) {
        let r = x.get(0x1b04, 2, &c.cid.to_be_bytes())?;
        let own = x.buttons.key(c.cid).filter(|_| r[2] & GIVEN != 0).map(|k| CARRIED + k as u16);
        let now = own.unwrap_or(if be(&r, 3) == 0 { c.cid } else { be(&r, 3) });
        let carriers = CARRIERS.filter(|_| c.given).map(|k| opt(CARRIED + k, format!("F{}", k - 0x68 + 13)));
        let (kind, value) = choice(targets(&all, c).map(|t| opt(t.cid, task_name(t))).chain(carriers).collect(), now);
        out.push(setting(id, "Buttons", task_name(c), kind, value, "Lost when the device powers off; AllPeripheral sets it again."));
    }
    Ok(out)
}

/// Zero flags leave as they are the buttons that other programs hold.
fn remap(x: &Extra, id: &str, i: &Input, _: &Value) -> Result<()> {
    let all = controls(x)?;
    let Some((_, c)) = remappable(&all).find(|(r, _)| *r == id) else { return invalid("unknown button") };
    let ([a, b], [to_a, to_b]) = (c.cid.to_be_bytes(), i.n.to_be_bytes());
    if i.n >= CARRIED {
        let index = x.features.get(&0x1b04).copied().unwrap_or(0);
        let old = x.buttons.key(c.cid);
        if !x.buttons.hold(c.cid, to_b, index) {
            return Err(Error::Busy("the buttons of the device cannot be heard".into()));
        }
        return x.set(0x1b04, 3, &[a, b, KEEP | GIVEN, 0, 0]).inspect_err(|_| {
            match old {
                Some(key) => x.buttons.hold(c.cid, key, index),
                None => x.buttons.free(c.cid),
            };
        });
    }
    let flags = if x.buttons.key(c.cid).is_some() { KEEP } else { 0 };
    x.set(0x1b04, 3, &[a, b, flags, to_a, to_b])?;
    // Only now: if the device refuses, the button goes on doing what it did.
    x.buttons.free(c.cid);
    Ok(())
}

fn task_name(c: &Control) -> String {
    known_task(c.task).map_or_else(|| format!("Control {:04x}", c.cid), Into::into)
}

fn known_task(task: u16) -> Option<&'static str> {
    const F: [&str; 7] = ["F2", "F3", "F4", "F5", "F6", "F7", "F8"];
    Some(match task {
        0x01 => "Volume up",
        0x02 => "Volume down",
        0x03 => "Mute",
        0x04 => "Play/pause",
        0x05 => "Next track",
        0x06 => "Previous track",
        0x07 => "Stop",
        0x0a => "Calculator",
        0x0e => "Mail",
        0x1a => "Home page",
        0x29 => "Search",
        0x2f => "Sleep",
        0x38 => "Left click",
        0x39 => "Right click",
        0x3a => "Wheel button",
        0x3b | 0x3c => "Back",
        0x3d | 0x3e => "Forward",
        0x3f => "Scroll left",
        0x40 => "Scroll right",
        0x43 => "Show desktop",
        0x44 => "Lock the computer",
        0x9b | 0xdf => "Screenshot",
        0x9c | 0xa9 | 0xad => "Gestures",
        0x9d => "Wheel mode (SmartShift)",
        0xa3 => "Screen brightness down",
        0xa4 => "Screen brightness up",
        0xae => "Switch to computer 1",
        0xaf => "Switch to computer 2",
        0xb0 => "Switch to computer 3",
        0xb4 => "Gestures (virtual)",
        0xbf => "Show windows",
        0xc0 => "Action center",
        0xc1 => "Backlight down",
        0xc2 => "Backlight up",
        0xc3 => "Context menu",
        0xc4 | 0xd2 => "Cycle DPI",
        0xc5 => "New tab",
        0xc6..=0xcc => F[task as usize - 0xc6],
        0xcd => "F1",
        0xd8 => "Dictation",
        0xdd => "Emojis",
        0xf1 => "Mute microphone",
        _ => return None,
    })
}

/// Kept as action, code (two bytes) and modifiers, which is also how it is sent.
type Act = [u8; 4];
const OWN: &str = "ff";
const PRESS: u8 = 1;
const CONSUMER: u8 = 7;

/// Keys that keep in the keyboard another function for this computer, 0xff. The mouse button codes are left out: the sources do not agree on them.
fn assignable(x: &Extra) -> Result<Vec<(Key, u16)>> {
    let all = controls(x)?;
    let mut out = Vec::new();
    for i in 0..x.get(0x1c00, 1, &[])?[0] {
        let cid = be(&x.get(0x1c00, 2, &[i, 0xff])?, 0);
        let name = all.iter().find(|c| c.cid == cid && cid != LEFT_BUTTON).and_then(|c| known_task(c.task));
        if let Some(label) = name {
            let at = out.len() as u8;
            out.push((Key::new(i + 1, label, at / 6, (at % 6) as f32 * 2.5, 2.5), cid));
        }
    }
    Ok(out)
}

fn hex(a: &Act) -> String {
    // The modifiers go before the key, which is where the page writes them.
    if a[0] == PRESS { format!("01{:02x}{:02x}", a[3], a[2]) } else { a[..3].iter().map(|b| format!("{b:02x}")).collect() }
}

fn assignments(can: u16) -> Vec<(Action, Act)> {
    const MEDIA: [(u16, &str); 9] = [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop"), (0x192, "Calculator"), (0x18a, "Mail")];
    let mut out = vec![("Special", "Off".to_string(), [0; 4])];
    if can & 1 != 0 {
        out.extend(usages::all().into_iter().map(|u| (u.group, u.label, [PRESS, 0, u.key, 0])));
    }
    if can & 0x40 != 0 {
        out.extend(MEDIA.map(|(code, label)| ("Media", label.to_string(), [CONSUMER, (code >> 8) as u8, code as u8, 0])));
    }
    out.into_iter().map(|(group, label, a)| (Action { group, label, value: hex(&a) }, a)).collect()
}

/// `None` if it is something this app does not offer.
fn does(x: &Extra, cid: u16, known: &[(Action, Act)]) -> Result<Option<String>> {
    let [a, b] = cid.to_be_bytes();
    let r = x.get(0x1c00, 3, &[a, b, 0xff])?;
    let act = [r[3], r[4], r[5], r[6]];
    Ok(match r[7] & 1 {
        0 => Some(OWN.to_string()),
        _ => known.iter().any(|(_, k)| k[..3] == act[..3] && (act[0] == PRESS || act[3] == 0)).then(|| hex(&act)),
    })
}

fn assigned(x: &Extra) -> Result<Vec<Setting>> {
    let can = be(&x.get(0x1c00, 0, &[])?, 0);
    let keys = assignable(x)?;
    if keys.is_empty() {
        return Ok(vec![]);
    }
    let known = assignments(can);
    let mut map = Map::new();
    for (k, cid) in &keys {
        map.insert(k.id.to_string(), does(x, *cid, &known)?.map_or_else(|| serde_json::json!({}), |v| serde_json::json!({ "n": v })));
    }
    let actions = std::iter::once(Action { group: "Special", label: "Default".into(), value: OWN.into() }).chain(known.into_iter().map(|k| k.0)).collect();
    let kind = Kind::KeyMap { keys: keys.into_iter().map(|k| k.0).collect(), actions, layers: vec!["Normal"], combo: if can & 1 != 0 { "01" } else { "" } };
    Ok(vec![setting("assign", "Buttons", "Key assignments", kind, map, "Stored in the device for this computer; they work without any software.")])
}

fn assign(x: &Extra, v: &Value) -> Result<()> {
    let known = assignments(be(&x.get(0x1c00, 0, &[])?, 0));
    let keys = assignable(x)?;
    let Some(changes) = v.as_object() else { return invalid("expected an object") };
    let mut orders = Vec::new();
    for (id, layers) in changes {
        let Some((_, cid)) = keys.iter().find(|(k, _)| k.id.to_string() == *id) else { return invalid("unknown key") };
        let Some(layers) = layers.as_object() else { return invalid("expected an object") };
        for (layer, act) in layers {
            let (true, Some(act)) = (layer == "n", act.as_str()) else { return invalid("unknown function") };
            if does(x, *cid, &known)?.is_none() {
                return invalid("that button does something this app could not restore");
            }
            let [a, b] = cid.to_be_bytes();
            if act == OWN {
                orders.push((5, vec![a, b, 0xff]));
                continue;
            }
            let combo = |k: &Act| k[0] == PRESS && act.len() == 6 && act.is_ascii() && act[4..] == hex(k)[4..] && act[..2] == *"01";
            let found = known.iter().find_map(|(_, k)| if hex(k) == act { Some(*k) } else if combo(k) { u8::from_str_radix(&act[2..4], 16).ok().map(|m| [k[0], k[1], k[2], m]) } else { None });
            let Some(k) = found else { return invalid("unknown function") };
            orders.push((4, vec![a, b, 0xff, k[0], k[1], k[2], k[3]]));
        }
    }
    orders.into_iter().try_for_each(|(func, args)| x.set(0x1c00, func, &args))
}

/// Only reads which host it is on; 0xff if it does not say.
fn host(x: &Extra) -> Result<u8> {
    match x.get(0x1815, 0, &[]) {
        Ok(r) => Ok(r[3]),
        Err(Error::Rejected(_)) => Ok(0xff),
        Err(e) => Err(e),
    }
}

fn fn_swap(x: &Extra, f: u16) -> Result<Vec<Setting>> {
    let on = if f == 0x40a3 { x.get(f, 0, &[host(x)?])?[1] } else { x.get(f, 0, &[])?[0] };
    Ok(vec![setting("fn_swap", KEYBOARD, "Special functions without Fn", Kind::Toggle, on & 1 != 0, "When on, F1 to F12 do their special function and act as F1 to F12 with Fn.")])
}

const LOCKS: [(&str, u8, &str); 5] = [
    ("disable_caps", 1, "Disable Caps Lock"),
    ("disable_num", 2, "Disable Num Lock"),
    ("disable_scroll", 4, "Disable Scroll Lock"),
    ("disable_insert", 8, "Disable Insert"),
    ("disable_win", 0x10, "Disable Windows key"),
];

fn disabled_keys(x: &Extra) -> Result<Vec<Setting>> {
    let (can, now) = (x.get(0x4521, 0, &[])?[0], x.get(0x4521, 1, &[])?[0]);
    Ok(LOCKS.iter().filter(|l| can & l.1 != 0).map(|(id, bit, label)| setting(id, KEYBOARD, *label, Kind::Toggle, now & bit != 0, "")).collect())
}

fn disable_key(x: &Extra, id: &str, i: &Input, _: &Value) -> Result<()> {
    let bit = LOCKS.iter().find(|l| l.0 == id).map_or(0, |l| l.1);
    let now = x.get(0x4521, 1, &[])?[0];
    x.set(0x4521, 2, &[if i.n != 0 { now | bit } else { now & !bit }])
}

const PLATFORM: &str = "Operating system for the keys";

fn dual_platform(x: &Extra) -> Result<Vec<Setting>> {
    let (kind, value) = choice(vec![opt(0, "iOS and macOS"), opt(1, "Android and Windows")], x.get(0x4530, 0, &[])?[0] as u16);
    Ok(vec![setting("platform", KEYBOARD, PLATFORM, kind, value, "")])
}

fn platform(x: &Extra) -> Result<Vec<Setting>> {
    const NAMES: [(u16, &str); 9] = [(0x0400, "Linux"), (0x2000, "macOS"), (0x0100, "Windows"), (0x4000, "iOS"), (0x1000, "Android"), (0x8000, "webOS"), (0x0800, "ChromeOS"), (0x0200, "Windows Embedded"), (1, "Tizen")];
    let r = x.get(0x4531, 0, &[])?;
    if r[0] & 2 == 0 {
        return Ok(vec![]);
    }
    let mut found = BTreeMap::<u8, Vec<&str>>::new();
    for i in 0..r[2].min(16) {
        let d = x.get(0x4531, 1, &[i])?;
        let names = found.entry(d[0]).or_default();
        for (bit, name) in NAMES {
            if be(&d, 2) & bit != 0 && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let (kind, value) = choice(found.iter().filter(|(_, n)| !n.is_empty()).map(|(p, n)| opt(*p, n.join(", "))).collect(), r[6] as u16);
    Ok(vec![setting("platform", KEYBOARD, PLATFORM, kind, value, "")])
}

const BACKLIGHT_OFF: u16 = 0xff;
const FADES: [(&str, usize, &str); 3] = [
    ("backlight_hands_out", 6, "Turn off backlight when hands move away"),
    ("backlight_hands_in", 8, "Turn off backlight with hands nearby"),
    ("backlight_powered", 10, "Turn off backlight while plugged in"),
];

fn backlight(x: &Extra) -> Result<Vec<Setting>> {
    let r = x.get(0x1982, 0, &[])?;
    let (now, can) = (if r[0] == 0 { BACKLIGHT_OFF } else { (r[1] >> 3 & 3) as u16 }, r[2]);
    let mut options = vec![opt(BACKLIGHT_OFF, "Off")];
    for (bits, value, label) in [(0x08, 1, "Automatic"), (0x20, 3, "Manual")] {
        if can & bits != 0 {
            options.push(opt(value, label));
        }
    }
    if can & 0x38 == 0 {
        options.push(opt(0, "On"));
    }
    let (kind, value) = choice(options, now);
    let mut out = vec![setting("backlight", LIGHT, "Backlight", kind, value, "")];
    if x.version(0x1982)? >= 3 {
        let levels = x.get(0x1982, 2, &[])?[0];
        if levels > 1 {
            out.push(setting("backlight_level", LIGHT, "Backlight level", range(0, levels as u16 - 1, 1, ""), r[5], "Only applies in manual mode."));
        }
        out.extend(FADES.iter().map(|(id, at, label)| setting(id, LIGHT, *label, range(5, 600, 5, "s"), u16::from_le_bytes([r[*at], r[at + 1]]) as u32 * 5, "")));
    }
    Ok(out)
}

fn set_backlight(x: &Extra, id: &str, i: &Input, _: &Value) -> Result<()> {
    let r = x.get(0x1982, 0, &[])?;
    // 0xff leaves the effect as is.
    let mut b = [r[0], r[1], 0xff, r[5], r[6], r[7], r[8], r[9], r[10], r[11]];
    match id {
        "backlight" if i.n == BACKLIGHT_OFF => b[0] = 0,
        "backlight" => (b[0], b[1]) = (1, b[1] & 7 | (i.n as u8) << 3),
        "backlight_level" if b[1] >> 3 & 3 != 3 => return invalid("set the backlight to manual first"),
        "backlight_level" => b[3] = i.n as u8,
        _ => {
            let at = FADES.iter().find(|f| f.0 == id).map_or(6, |f| f.1) - 2;
            b[at..at + 2].copy_from_slice(&(i.n / 5).to_le_bytes());
        }
    }
    b[1] &= 0x1f;
    if b[1] >> 3 != 3 {
        b[3] = 0;
    }
    x.set(0x1982, 1, &b)
}

fn backlight_time(x: &Extra) -> Result<Vec<Setting>> {
    Ok(vec![setting("backlight_time", LIGHT, "Backlight duration", range(0, 1000, 1, "s"), be(&x.get(0x1983, 1, &[])?, 0), "")])
}

fn set_backlight_time(x: &Extra, _: &str, i: &Input, _: &Value) -> Result<()> {
    let [a, b] = i.n.to_be_bytes();
    x.set(0x1983, 2, &[a, b, 9])
}

/// With few levels, the device keeps halving the maximum.
fn halves(max: u16, steps: u8) -> Vec<u16> {
    let mut v: Vec<u16> = (0..steps.saturating_sub(1).min(16)).map(|i| (max as u32).div_ceil(1 << i) as u16).collect();
    v.push(0);
    v.reverse();
    v.dedup();
    v
}

fn brightness(x: &Extra) -> Result<Vec<Setting>> {
    let r = x.get(0x8040, 0, &[])?;
    let (max, steps, switch) = (be(&r, 0), r[2] & 0x0f, r[3] & 4 != 0);
    let min = if switch { 0 } else { be(&r, 4) };
    if max <= min {
        return Ok(vec![]);
    }
    let now = if switch && x.get(0x8040, 3, &[])?[0] & 1 == 0 { 0 } else { be(&x.get(0x8040, 1, &[])?, 0) };
    let (kind, value) = if steps >= 2 { choice(halves(max, steps).into_iter().filter(|n| *n >= min).map(|n| opt(n, n.to_string())).collect(), now) } else { (range(min, max, 1, ""), now.into()) };
    Ok(vec![setting("brightness", LIGHT, "Brightness", kind, value, "")])
}

fn set_brightness(x: &Extra, _: &str, i: &Input, _: &Value) -> Result<()> {
    let r = x.get(0x8040, 0, &[])?;
    if r[3] & 4 != 0 {
        let off = i.n == 0 || i.n < be(&r, 4);
        x.set(0x8040, 4, &[!off as u8])?;
        if off {
            return Ok(());
        }
    }
    x.set(0x8040, 2, &i.n.to_be_bytes())
}

/// A zone effect and where each field sits in its 10 bytes; 0 if absent. The color always comes first.
struct Fx {
    id: u16,
    name: &'static str,
    label: &'static str,
    color: bool,
    period: usize,
    /// Slowest to fastest.
    periods: [u16; 3],
    intensity: usize,
    saturation: usize,
    direction: usize,
}

const NONE: Fx = Fx { id: 0, name: "off", label: "Off", color: false, period: 0, periods: [10000, 5000, 2000], intensity: 0, saturation: 0, direction: 0 };
const RIPPLE: [u16; 3] = [100, 20, 5];

/// Of two with the same name, the first in this list that the zone declares is used.
const EFFECTS: &[Fx] = &[
    NONE,
    Fx { id: 0x01, name: "static", label: "Static", color: true, ..NONE },
    Fx { id: 0x0a, name: "breathing", label: "Breathing", color: true, period: 3, intensity: 6, ..NONE },
    Fx { id: 0x15, name: "spectrum", label: "Color cycle", period: 6, intensity: 8, saturation: 1, ..NONE },
    Fx { id: 0x03, name: "spectrum", label: "Color cycle", period: 5, intensity: 7, ..NONE },
    Fx { id: 0x16, name: "wave", label: "Wave", period: 6, intensity: 8, saturation: 1, direction: 9, ..NONE },
    Fx { id: 0x04, name: "wave", label: "Wave", period: 6, direction: 9, ..NONE },
    Fx { id: 0x17, name: "ripple", label: "Reactive ripple", color: true, period: 6, periods: RIPPLE, saturation: 3, ..NONE },
    Fx { id: 0x0b, name: "ripple", label: "Reactive ripple", color: true, period: 4, periods: RIPPLE, ..NONE },
    Fx { id: 0x0e, name: "decomposition", label: "Decomposition", period: 6, intensity: 8, ..NONE },
    Fx { id: 0x0f, name: "signature", label: "Signature 1", period: 5, intensity: 7, ..NONE },
    Fx { id: 0x10, name: "signature2", label: "Signature 2", period: 5, intensity: 7, ..NONE },
];

impl Fx {
    fn encode(&self, i: &Input) -> [u8; 10] {
        let mut b = [0; 10];
        if self.color {
            b[..3].copy_from_slice(&i.color);
        }
        if self.period > 0 {
            b[self.period..self.period + 2].copy_from_slice(&self.periods[i.speed.clamp(1, 3) as usize - 1].to_be_bytes());
        }
        if self.intensity > 0 {
            b[self.intensity] = 100;
        }
        if self.saturation > 0 {
            b[self.saturation] = 255;
        }
        if self.direction > 0 {
            // Right and left.
            b[self.direction] = if i.direction == 2 { 6 } else { 1 };
        }
        b
    }
}

const ZONES: [&str; 12] = ["light_0", "light_1", "light_2", "light_3", "light_4", "light_5", "light_6", "light_7", "light_8", "light_9", "light_10", "light_11"];

struct Zone {
    location: u16,
    /// With the index the device gives it.
    effects: Vec<(u8, &'static Fx)>,
}

fn zone(x: &Extra, f: u16, z: u8) -> Result<Zone> {
    // On 0x8071 everything is queried with function 0 and the reply has one extra byte.
    let (func, at) = if f == 0x8071 { (0, 1) } else { (1, 0) };
    let r = x.get(f, func, &[z, 0xff, 0])?;
    let mut effects = Vec::new();
    for e in 0..r[3 + at].min(32) {
        let i = x.get(f, if f == 0x8071 { 0 } else { 2 }, &[z, e, 0])?;
        effects.extend(EFFECTS.iter().find(|k| k.id == be(&i, 2)).map(|k| (i[1], k)));
    }
    Ok(Zone { location: be(&r, 1 + at), effects })
}

impl Zone {
    fn find(&self, name: &str) -> Option<&(u8, &'static Fx)> {
        let order = |k: &Fx| EFFECTS.iter().position(|e| e.id == k.id);
        self.effects.iter().filter(|(_, k)| k.name == name).min_by_key(|(_, k)| order(k))
    }

    fn label(&self) -> String {
        match self.location {
            1 => "Main effect".into(),
            2 => "Logo effect".into(),
            3 => "Left side effect".into(),
            4 => "Right side effect".into(),
            5 => "All zones effect".into(),
            n @ 6..=0x0b => format!("Main effect {}", n - 5),
            _ => "Other zone effect".into(),
        }
    }
}

/// Seconds until the lights dim and until they turn off, lost when the device powers off. Zero and 0xffff are other things in it: with them it is left alone.
fn rest_times(x: &Extra) -> Result<Option<[u16; 2]>> {
    let r = x.get(0x8071, 7, &[0])?;
    let t = [be(&r, 3), be(&r, 5)];
    Ok((r[..3] == [0; 3] && t.iter().all(|n| (REST.0..=REST.1).contains(n))).then_some(t))
}

/// The shortest and longest of Solaar.
const REST: (u16, u16) = (15, 1800);

fn rest(x: &Extra) -> Result<Vec<Setting>> {
    let Some([dim, off]) = rest_times(x)? else { return Ok(vec![]) };
    let kind = || range(REST.0, REST.1, 1, "s");
    Ok(vec![setting("rest_dim", LIGHT, "Dim the lights when idle after", kind(), dim, ""), setting("rest_off", LIGHT, "Turn off the lights when idle after", kind(), off, "")])
}

fn set_rest(x: &Extra, id: &str, i: &Input, _: &Value) -> Result<()> {
    let Some([dim, off]) = rest_times(x)? else { return invalid("unknown setting") };
    let [a, b] = if id == "rest_dim" { [i.n, off] } else { [dim, i.n] }.map(u16::to_be_bytes);
    x.set(0x8071, 7, &[1, 0, 0, a[0], a[1], b[0], b[1]])
}

/// Model, animation and whether it takes colors. Kept in the device for good, so only on those Solaar has checked.
const BOOT: [([u8; 6], u8, bool); 3] = [
    // G502 X PLUS and G515 LIGHTSPEED TKL.
    ([0x40, 0x99, 0xc0, 0x95, 0, 0], 1, false),
    ([0xb3, 0x89, 0x40, 0xb4, 0xc3, 0x55], 1, true),
    ([0xb3, 0x89, 0x40, 0xb4, 0xc3, 0x55], 0x40, true),
];
const STARTUP: [(&str, &str); 3] = [("boot_on", "Startup animation"), ("boot_on_1", "Startup animation color 1"), ("boot_on_2", "Startup animation color 2")];
const SHUTDOWN: [(&str, &str); 3] = [("boot_off", "Shutdown animation"), ("boot_off_1", "Shutdown animation color 1"), ("boot_off_2", "Shutdown animation color 2")];
const FIXED: &str = "static";

/// On (1) or off (2) and two colors, which are kept while it is off.
fn animation(x: &Extra, which: u8) -> Result<[u8; 7]> {
    let r = x.get(0x8071, 3, &[0, 0, which])?;
    match r[3..10].try_into() {
        Ok(b) if r[..3] == [0, 0, which] && matches!(r[3], 1 | 2) => Ok(b),
        _ => Err(Error::Rejected("the settings block does not have the expected format".into())),
    }
}

fn boot(x: &Extra) -> Result<Vec<Setting>> {
    if !x.has(3) {
        return Ok(vec![]);
    }
    let model = x.get(3, 0, &[])?;
    let mut out = Vec::new();
    for (_, which, colors) in BOOT.into_iter().filter(|b| model[7..13] == b.0) {
        let names = if which == 1 { STARTUP } else { SHUTDOWN };
        let b = animation(x, which)?;
        out.push(setting(names[0].0, LIGHT, names[0].1, Kind::Toggle, b[0] == 1, "Stored in the device."));
        for (n, at) in [(1, 1), (2, 4)].into_iter().filter(|_| colors) {
            let options = vec![EffectOpt { value: FIXED, label: "Static", colors: 1, ..Default::default() }];
            let value = serde_json::json!({ "effect": FIXED, "colors": [format!("#{:02x}{:02x}{:02x}", b[at], b[at + 1], b[at + 2])] });
            out.push(setting(names[n].0, LIGHT, names[n].1, Kind::Effect { options, keys: vec![] }, value, ""));
        }
    }
    Ok(out)
}

fn set_boot(x: &Extra, id: &str, i: &Input, _: &Value) -> Result<()> {
    let which = if id.starts_with("boot_on") { 1 } else { 0x40 };
    let mut b = animation(x, which)?;
    match id.as_bytes().last() {
        Some(b'1') => b[1..4].copy_from_slice(&i.color),
        Some(b'2') => b[4..].copy_from_slice(&i.color),
        _ => b[0] = 2 - i.n as u8,
    }
    x.set(0x8071, 3, &[&[1, 0, which][..], &b].concat())
}

fn controlled(x: &Extra, f: u16) -> Result<bool> {
    Ok(if f == 0x8071 { x.get(f, 5, &[])?[1] } else { x.get(f, 7, &[])?[0] } != 0)
}

fn lights(x: &Extra, f: u16) -> Result<Vec<Setting>> {
    let count = if f == 0x8071 { x.get(f, 0, &[0xff, 0xff, 0])?[2] } else { x.get(f, 0, &[])?[0] };
    let mut out = vec![setting("light_control", LIGHT, "Lights managed by AllPeripheral", Kind::Toggle, controlled(x, f)?, "When off, the device runs its own lights. When on, it may not turn them off when idle.")];
    for (id, z) in ZONES.into_iter().zip(0..count) {
        let zone = zone(x, f, z)?;
        let mut options: Vec<EffectOpt> = Vec::new();
        for k in EFFECTS.iter().filter(|k| zone.effects.iter().any(|e| e.1.id == k.id)) {
            if options.iter().all(|o| o.value != k.name) {
                options.push(EffectOpt { value: k.name, label: k.label, colors: k.color as u8, speed: k.period > 0, direction: k.direction > 0, keys: false, exact: false });
            }
        }
        if !options.is_empty() {
            out.push(setting(id, LIGHT, zone.label(), Kind::Effect { options, keys: vec![] }, Value::Null, ""));
        }
    }
    Ok(out)
}

fn set_lights(x: &Extra, f: u16, id: &str, i: &Input) -> Result<()> {
    if id == "light_control" {
        let on = i.n != 0;
        // With onboard profiles, their lights take precedence.
        if on && f == 0x8071 && x.has(0x8100) && x.get(0x8100, 2, &[])?[0] != 2 {
            return invalid("turn on \"Managed by AllPeripheral\" first");
        }
        return match (f, on) {
            (0x8071, true) => x.set(f, 5, &[1, 3, 4]),
            (0x8071, false) => x.set(f, 5, &[1, 0, 0]),
            _ => x.set(f, 8, &[on as u8]),
        };
    }
    let Some(z) = ZONES.iter().position(|z| *z == id) else { return invalid("unknown zone") };
    let zone = zone(x, f, z as u8)?;
    let Some((index, k)) = zone.find(i.effect) else { return invalid("unknown effect") };
    let mut b = vec![z as u8, *index];
    b.extend(k.encode(i));
    must_control(x, f)?;
    if f == 0x8071 {
        b.push(1);
        x.set(f, 1, &b)
    } else {
        x.set(f, 3, &b)
    }
}

fn must_control(x: &Extra, f: u16) -> Result<()> {
    if controlled(x, f)? { Ok(()) } else { invalid("turn on \"Lights managed by AllPeripheral\" first") }
}

/// Keys of the shared layout and each one's light zone, which is its HID code minus 3.
const PAINT: &[(u8, u8)] = &[
    (110, 38), (112, 55), (113, 56), (114, 57), (115, 58), (116, 59), (117, 60), (118, 61), (119, 62), (120, 63), (121, 64), (122, 65), (123, 66), (124, 67), (125, 68), (126, 69),
    (1, 50), (2, 27), (3, 28), (4, 29), (5, 30), (6, 31), (7, 32), (8, 33), (9, 34), (10, 35), (11, 36), (12, 42), (13, 43), (15, 39), (75, 70), (80, 71), (85, 72),
    (16, 40), (17, 17), (18, 23), (19, 5), (20, 18), (21, 20), (22, 25), (23, 21), (24, 9), (25, 15), (26, 16), (27, 44), (28, 45), (76, 73), (81, 74), (86, 75),
    (30, 54), (31, 1), (32, 19), (33, 4), (34, 6), (35, 7), (36, 8), (37, 10), (38, 11), (39, 12), (40, 48), (41, 49), (42, 47), (43, 37),
    (44, 105), (45, 97), (46, 26), (47, 24), (48, 3), (49, 22), (50, 2), (51, 14), (52, 13), (53, 51), (54, 52), (55, 53), (57, 109), (83, 79),
    (58, 104), (127, 107), (60, 106), (61, 41), (62, 110), (129, 98), (64, 108), (79, 77), (84, 78), (89, 76),
    (90, 80), (95, 81), (100, 82), (105, 83), (91, 92), (96, 93), (101, 94), (106, 84), (92, 89), (97, 90), (102, 91), (93, 86), (98, 87), (103, 88), (108, 85), (99, 95), (104, 96),
];
/// Zones with no key in the layout. They keep their number, which matches no key.
const PAINT_EXTRA: [(u8, &str); 11] = [(180, "G1"), (181, "G2"), (182, "G3"), (183, "G4"), (184, "G5"), (210, "Logo"), (153, "Brightness"), (158, "Previous"), (155, "Play"), (157, "Next"), (156, "Mute")];

fn extra_key(id: u8, label: &'static str) -> Key {
    Key::control(id, label, if label.starts_with('G') { Form::Key } else { Form::Button })
}

fn paint_keys(x: &Extra) -> Result<Vec<Key>> {
    let mut map = Vec::new();
    for page in 0..3 {
        map.extend_from_slice(&x.get(0x8081, 0, &[0, page])?[2..16]);
    }
    let lit = |z: u8| map[z as usize / 8] >> (z % 8) & 1 != 0;
    let mut keys: Vec<Key> = board(Board::Full).into_iter().filter(|k| PAINT.iter().any(|(id, z)| *id == k.id && lit(*z))).collect();
    // Mice number their lights differently.
    if keys.len() < 40 {
        return Ok(vec![]);
    }
    keys.extend(PAINT_EXTRA.iter().filter(|(z, _)| lit(*z)).map(|(id, label)| extra_key(*id, label)));
    arrange(&mut keys, [], None);
    Ok(keys)
}

fn per_key(x: &Extra) -> Result<Vec<Setting>> {
    Ok(painter(paint_keys(x)?, "Visible with the main effect set to \"Static\"."))
}

fn painter(keys: Vec<Key>, help: &'static str) -> Vec<Setting> {
    if keys.is_empty() {
        return vec![];
    }
    let options = vec![EffectOpt { value: "custom", label: "One color per key", keys: true, ..Default::default() }];
    vec![setting("paint", LIGHT, "Key colors", Kind::Effect { options, keys }, Value::Null, help)]
}

/// Commands for a full paint: by color if more than three keys share it, the rest four at a time.
fn frames(colors: &BTreeMap<u8, [u8; 3]>) -> Vec<(u8, Vec<u8>)> {
    let mut by_color = BTreeMap::<[u8; 3], Vec<u8>>::new();
    for (zone, c) in colors {
        by_color.entry(*c).or_default().push(*zone);
    }
    let (many, few): (Vec<_>, Vec<_>) = by_color.iter().partition(|(_, z)| z.len() > 3);
    let mut out: Vec<_> = many.iter().flat_map(|(c, z)| z.chunks(13).map(|z| (6, [&c[..], z].concat()))).collect();
    let few: Vec<[u8; 4]> = few.iter().flat_map(|(c, z)| z.iter().map(|z| [*z, c[0], c[1], c[2]])).collect();
    out.extend(few.chunks(4).map(|z| (1, z.concat())));
    out.push((7, vec![0]));
    out
}

/// Color of each light, given what light each key has.
fn wanted<L: Ord>(keys: &[Key], v: &Value, light: impl Fn(u8) -> L) -> Result<BTreeMap<L, [u8; 3]>> {
    let Some(want) = v["keys"].as_object().filter(|m| !m.is_empty()) else { return invalid("expected one color per key") };
    let one = |(id, c): (&String, &Value)| match keys.iter().find(|k| k.id.to_string() == *id) {
        Some(k) => Ok((light(k.id), color(c)?)),
        None => invalid("unknown key"),
    };
    want.iter().map(one).collect()
}

/// Lights in each report.
const FRAME: usize = 14;
/// Kinds of light: keys, by HID code, then the G keys and the logo.
const KEYS: u16 = 1;
const GKEYS: u16 = 4;
const LOGO: u16 = 0x10;
const LOGO_KEY: u8 = 210;
const G_NAMES: [&str; 9] = ["G1", "G2", "G3", "G4", "G5", "G6", "G7", "G8", "G9"];

fn old_light(key: u8) -> (u16, u8) {
    match PAINT.iter().find(|p| p.0 == key) {
        // The modifiers are apart.
        Some((_, z)) => (KEYS, if *z < 104 { z + 3 } else { z + 120 }),
        None if key == LOGO_KEY => (LOGO, 1),
        None => (GKEYS, key - 179),
    }
}

fn old_keys(x: &Extra) -> Result<Vec<Key>> {
    let kinds = be(&x.get(0x8080, 0, &[])?, 0);
    let mut lit = vec![];
    for kind in [KEYS, GKEYS, LOGO].into_iter().filter(|k| kinds & k != 0) {
        let [hi, lo] = kind.to_be_bytes();
        let count = be(&x.get(0x8080, 1, &[hi, lo])?, 0) as usize;
        for page in 0..count.div_ceil(FRAME).min(16) {
            let r = x.get(0x8080, 2, &[hi, lo, 0, (page * FRAME) as u8, 0])?;
            lit.extend(r[4..].as_chunks::<4>().0.iter().map(|k| (kind, k[0])).filter(|k| k.1 != 0));
        }
    }
    let mut keys: Vec<Key> = board(Board::Full).into_iter().filter(|k| PAINT.iter().any(|p| p.0 == k.id) && lit.contains(&old_light(k.id))).collect();
    let extra = (180..).zip(G_NAMES).chain([(LOGO_KEY, "Logo")]).filter(|(id, _)| lit.contains(&old_light(*id)));
    keys.extend(extra.map(|(id, label)| extra_key(id, label)));
    arrange(&mut keys, [], None);
    Ok(keys)
}

fn old_per_key(x: &Extra) -> Result<Vec<Setting>> {
    Ok(painter(old_keys(x)?, "If the main effect covers them, set it to \"Off\"."))
}

fn old_paint(x: &Extra, v: &Value) -> Result<()> {
    let colors = wanted(&old_keys(x)?, v, old_light)?;
    for kind in [KEYS, GKEYS, LOGO] {
        let lights: Vec<[u8; 4]> = colors.iter().filter(|c| c.0.0 == kind).map(|((_, n), c)| [*n, c[0], c[1], c[2]]).collect();
        for some in lights.chunks(FRAME) {
            let [hi, lo] = kind.to_be_bytes();
            let mut args = [&[hi, lo, 0, some.len() as u8], some.as_flattened()].concat();
            // It only takes this in the longest report.
            args.resize(60, 0);
            insist(x, 0x8080, 3, &args)?;
        }
    }
    insist(x, 0x8080, 5, &[])
}

/// Repeats while the device is busy.
fn insist(x: &Extra, f: u16, func: u8, args: &[u8]) -> Result<()> {
    let mut r = x.set(f, func, args);
    for ms in [30, 60, 90] {
        if r != Err(Error::Rejected("Device(8)".into())) {
            break;
        }
        sleep(Duration::from_millis(ms));
        r = x.set(f, func, args);
    }
    r
}

fn paint(x: &Extra, v: &Value) -> Result<()> {
    let colors = wanted(&paint_keys(x)?, v, |id| PAINT.iter().find(|p| p.0 == id).map_or(id, |p| p.1))?;
    if x.has(0x8071) {
        must_control(x, 0x8071)?;
    }
    for (func, args) in frames(&colors) {
        insist(x, 0x8081, func, &args)?;
    }
    Ok(())
}

fn haptic(x: &Extra) -> Result<Vec<Setting>> {
    let r = x.get(0x19b0, 1, &[])?;
    let now = if r[0] & 1 == 0 { 0 } else { r[1] as u16 };
    let (kind, value) = if r[2] & 1 != 0 { choice(vec![opt(0, "Off"), opt(25, "Low"), opt(50, "Medium"), opt(75, "High"), opt(100, "Maximum")], now) } else { (range(0, 100, 1, "%"), now.into()) };
    Ok(vec![setting("haptic", "Buttons", "Haptic feedback", kind, value, "")])
}

const FORCE: [&str; 4] = ["force_0", "force_1", "force_2", "force_3"];

fn force(x: &Extra) -> Result<Vec<Setting>> {
    let count = x.get(0x19c0, 0, &[])?[0];
    let mut out = Vec::new();
    for (id, n) in FORCE.into_iter().zip(0..count) {
        let r = x.get(0x19c0, 1, &[n])?;
        let (max, min) = (be(&r, 4), be(&r, 6));
        if r[1] & 1 != 0 && max > min {
            let label = if count == 1 { "Force needed to press".into() } else { format!("Force needed to press, button {}", n + 1) };
            out.push(setting(id, "Buttons", label, range(min, max, 1, ""), be(&x.get(0x19c0, 2, &[n])?, 0), ""));
        }
    }
    Ok(out)
}

fn set_force(x: &Extra, id: &str, i: &Input, _: &Value) -> Result<()> {
    let Some(n) = FORCE.iter().position(|f| *f == id) else { return invalid("unknown button") };
    let [a, b] = i.n.to_be_bytes();
    x.set(0x19c0, 3, &[n as u8, a, b])
}

/// Main buttons without a mechanical switch. The position is that of its byte in the configuration.
const ANALOG: [(&str, u8, usize, &str); 6] = [
    ("click_left_point", 0, 1, "Left click: actuation point"),
    ("click_left_rapid", 0, 2, "Left click: Rapid Trigger"),
    ("click_left_haptic", 0, 3, "Left click: vibration"),
    ("click_right_point", 1, 1, "Right click: actuation point"),
    ("click_right_rapid", 1, 2, "Right click: Rapid Trigger"),
    ("click_right_haptic", 1, 3, "Right click: vibration"),
];

fn analog(x: &Extra) -> Result<Vec<Setting>> {
    let can = x.get(0x1b0c, 0, &[])?;
    let mut out = Vec::new();
    for n in 0..can[1].min(2) {
        let r = x.get(0x1b0c, 2, &[n])?;
        for (id, _, at, label) in ANALOG.iter().filter(|a| a.1 == n) {
            // The two low bits of each byte are not part of the value.
            let (min, max) = ((*at != 3) as u16, (can[at + 1] >> 2) as u16);
            if max > min {
                let help = match at {
                    1 => "Lower values click with less travel.",
                    2 => "Lower values release and click again with less movement.",
                    _ => "0 turns it off.",
                };
                out.push(setting(id, "Buttons", *label, range(min, max, 1, ""), r[*at] >> 2, help));
            }
        }
    }
    Ok(out)
}

fn set_analog(x: &Extra, id: &str, i: &Input, _: &Value) -> Result<()> {
    let Some((_, n, at, _)) = ANALOG.iter().find(|a| a.0 == id) else { return invalid("unknown button") };
    let r = x.get(0x1b0c, 2, &[*n])?;
    let mut b = [*n, r[1], r[2], r[3]];
    // The firmware keeps a flag of its own in the lowest bit of the Rapid Trigger byte.
    b[*at] = (i.n as u8) << 2 | if *at == 2 { r[2] & 1 } else { 0 };
    x.set(0x1b0c, 1, &b)
}

fn crown(x: &Extra) -> Result<Vec<Setting>> {
    Ok(vec![setting("crown", WHEEL, "Smooth crown rotation", Kind::Toggle, x.get(0x4600, 1, &[])?[1] == 1, "When off, the crown turns in steps.")])
}

fn idle(x: &Extra) -> Result<Vec<Setting>> {
    if x.version(0x1f20)? < 2 {
        return Ok(vec![]);
    }
    Ok(vec![setting("idle", "Power", "Power off when idle after", range(0, 255, 1, "min"), x.get(0x1f20, 1, &[])?[0], "0 means it never powers off on its own.")])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    type Call = (u16, u8, Vec<u8>);

    /// Fake device: answers by function and data, and records non-read commands.
    struct Fake {
        replies: Vec<(u16, u8, Vec<u8>, Vec<u8>)>,
        calls: RefCell<Vec<Call>>,
        buttons: Buttons,
    }

    impl Fake {
        fn new(replies: &[(u16, u8, &[u8], &[u8])]) -> Self {
            Fake { replies: replies.iter().map(|(f, n, a, r)| (*f, *n, a.to_vec(), r.to_vec())).collect(), calls: Default::default(), buttons: Buttons::default() }
        }
        fn features(&self) -> HashMap<u16, u8> {
            self.replies.iter().map(|r| (r.0, 1)).collect()
        }
        fn ask(&self, f: u16, func: u8, args: &[u8]) -> Result<Vec<u8>> {
            match self.replies.iter().find(|r| (r.0, r.1) == (f, func) && r.2 == args) {
                Some(r) => Ok(r.3.clone()),
                None => {
                    self.calls.borrow_mut().push((f, func, args.to_vec()));
                    Ok(vec![])
                }
            }
        }
        fn read(&self) -> Vec<Setting> {
            let s = read(&|f, n, a| self.ask(f, n, a), &self.features(), &self.buttons);
            self.calls.borrow_mut().clear();
            s
        }
        fn write(&self, id: &str, v: Value) -> Result<Vec<Call>> {
            self.calls.borrow_mut().clear();
            write(&|f, n, a| self.ask(f, n, a), &self.features(), &self.buttons, id, &v)?;
            Ok(self.calls.take())
        }
        fn value(&self, id: &str) -> Value {
            self.read().iter().find(|s| s.id == id).unwrap_or_else(|| panic!("missing {id}")).value.clone()
        }
    }

    #[test]
    fn yeti() {
        let f = Fake::new(&[(0x8370, 2, &[0, 1, 0], &[0, 1, 1, 0x47]), (0x8370, 2, &[0, 2, 0], &[0, 2, 5, 1])]);
        assert_eq!((f.value("mic_gain"), f.value("mic_lock")), (json!(71), json!(true)));
        assert_eq!(f.write("mic_gain", json!(100)), Ok(vec![(0x8370, 3, vec![0, 1, 100])]));
        assert_eq!(f.write("mic_lock", json!(false)), Ok(vec![(0x8370, 3, vec![0, 5, 6])]));
        // One without those fields.
        assert!(Fake::new(&[(0x8370, 2, &[0, 1, 0], &[0, 0, 0, 1])]).read().is_empty());
    }

    #[test]
    fn keys_of_the_craft() {
        // Its brightness, Task View and mute keys, as in the report G-Lite keeps, and one 0x1b04 does not name.
        let f = Fake::new(&[
            (0x1b04, 0, &[], &[3]), (0x1b04, 1, &[0], &[0, 0xc7, 0, 0xa3]), (0x1b04, 1, &[1], &[0, 0xe0, 0, 0xbf]), (0x1b04, 1, &[2], &[0, 0xe7, 0, 3]),
            (0x1c00, 0, &[], &[0, 0x41]), (0x1c00, 1, &[], &[4]),
            (0x1c00, 2, &[0, 0xff], &[0, 0xc7]), (0x1c00, 2, &[1, 0xff], &[0, 0xe0]), (0x1c00, 2, &[2, 0xff], &[0, 0x99]), (0x1c00, 2, &[3, 0xff], &[0, 0xe7]),
            (0x1c00, 3, &[0, 0xc7, 0xff], &[0, 0xc7, 0xff, 8, 0, 1, 0, 0]),
            (0x1c00, 3, &[0, 0xe0, 0xff], &[0, 0xe0, 0xff, 1, 0, 0x2b, 8, 1]),
            // A mouse button: kept, but not shown as something it is not.
            (0x1c00, 3, &[0, 0xe7, 0xff], &[0, 0xe7, 0xff, 2, 0, 2, 0, 1]),
        ]);
        assert_eq!(f.value("assign"), json!({ "1": { "n": "ff" }, "2": { "n": "01082b" }, "4": {} }));
        assert_eq!(f.write("assign", json!({ "1": { "n": "0700e9" }, "2": { "n": "ff" }, "4": {} })), Ok(vec![
            (0x1c00, 4, vec![0, 0xc7, 0xff, 7, 0, 0xe9, 0]), (0x1c00, 5, vec![0, 0xe0, 0xff]),
        ]));
        assert_eq!(f.write("assign", json!({ "2": { "n": "01050f" } })), Ok(vec![(0x1c00, 4, vec![0, 0xe0, 0xff, 1, 0, 0x0f, 5])]));
        // It could not be put back.
        for act in ["01050f", "ff"] {
            assert!(f.write("assign", json!({ "1": { "n": "ff" }, "4": { "n": act } })).is_err() && f.calls.take().is_empty());
        }
        for v in [json!(1), json!({ "3": { "n": "ff" } }), json!({ "1": { "f": "ff" } }), json!({ "1": { "n": "020002" } }), json!({ "1": { "n": "01zz0f" } }), json!({ "1": { "n": "01\u{e9}00" } }), json!({ "1": { "n": "" } }), json!({ "1": null })] {
            assert!(f.write("assign", v.clone()).is_err(), "{v}");
        }
        let kind = f.read().remove(0).kind;
        let Kind::KeyMap { actions, .. } = kind else { panic!() };
        assert!(actions.iter().enumerate().all(|(i, a)| actions[..i].iter().all(|b| a.value != b.value)));
    }

    #[test]
    fn lights_at_rest() {
        let f = Fake::new(&[(0x8071, 7, &[0], &[0, 0, 0, 0, 0x3c, 1, 0x2c])]);
        assert_eq!((f.value("rest_dim"), f.value("rest_off")), (json!(60), json!(300)));
        assert_eq!(f.write("rest_off", json!(270)), Ok(vec![(0x8071, 7, vec![1, 0, 0, 0, 0x3c, 1, 0x0e])]));
        assert_eq!(f.write("rest_off", json!(50)), Ok(vec![(0x8071, 7, vec![1, 0, 0, 0, 0x3c, 0, 50])]));
        assert_eq!(f.write("rest_dim", json!(600)), Ok(vec![(0x8071, 7, vec![1, 0, 0, 2, 0x58, 1, 0x2c])]));
        assert!(f.write("rest_dim", json!(0)).is_err() && f.write("rest_off", json!(1815)).is_err());
        for odd in [[0; 7], [0, 0, 0, 0, 0x3c, 0xff, 0xff]] {
            assert!(Fake::new(&[(0x8071, 7, &[0], &odd)]).read().iter().all(|s| !s.id.starts_with("rest_")));
        }
    }

    #[test]
    fn startup_animation() {
        let g515 = [0, 1, 2, 3, 4, 0, 7, 0xb3, 0x89, 0x40, 0xb4, 0xc3, 0x55];
        let on = [0, 0, 1, 1, 0xff, 0, 0x81, 0x80, 0xaa, 0xff];
        let off = [0, 0, 0x40, 2, 0xff, 0, 0x81, 0x80, 0xaa, 0xff];
        let f = Fake::new(&[(3, 0, &[], &g515), (0x8071, 3, &[0, 0, 1], &on), (0x8071, 3, &[0, 0, 0x40], &off)]);
        assert_eq!((f.value("boot_on"), f.value("boot_off")), (json!(true), json!(false)));
        assert_eq!(f.value("boot_off_2"), json!({ "effect": "static", "colors": ["#80aaff"] }));
        assert_eq!(f.write("boot_on", json!(false)), Ok(vec![(0x8071, 3, vec![1, 0, 1, 2, 0xff, 0, 0x81, 0x80, 0xaa, 0xff])]));
        assert_eq!(f.write("boot_off_1", json!({ "effect": "static", "colors": ["#010203"] })), Ok(vec![(0x8071, 3, vec![1, 0, 0x40, 2, 1, 2, 3, 0x80, 0xaa, 0xff])]));
        // Another model, and one that does not repeat the question.
        assert!(Fake::new(&[(3, 0, &[], &[0; 13]), (0x8071, 3, &[0, 0, 1], &on)]).read().iter().all(|s| !s.id.starts_with("boot_")));
        assert!(Fake::new(&[(3, 0, &[], &g515), (0x8071, 3, &[0, 0, 1], &[1])]).read().iter().all(|s| !s.id.starts_with("boot_")));
    }

    #[test]
    fn scroll_wheel() {
        let f = Fake::new(&[(0x2110, 0, &[], &[2, 10])]);
        assert_eq!((f.value("smart_shift_mode"), f.value("smart_shift_threshold")), (json!(2), json!(10)));
        assert_eq!(f.write("smart_shift_mode", json!(1)), Ok(vec![(0x2110, 1, vec![1])]));
        assert_eq!(f.write("smart_shift_threshold", json!(50)), Ok(vec![(0x2110, 1, vec![0, 255])]));
        assert!(f.write("smart_shift_torque", json!(50)).is_err());

        let f = Fake::new(&[(0x2111, 0, &[], &[1]), (0x2111, 1, &[], &[2, 255, 70])]);
        assert_eq!((f.value("smart_shift_threshold"), f.value("smart_shift_torque")), (json!(50), json!(70)));
        assert_eq!(f.write("smart_shift_torque", json!(30)), Ok(vec![(0x2111, 2, vec![2, 0, 30])]));

        // The diversion bit (bit 0) is preserved.
        let f = Fake::new(&[(0x2121, 0, &[], &[8, 0x0c]), (0x2121, 1, &[], &[3])]);
        assert_eq!((f.value("wheel_hires"), f.value("wheel_invert")), (json!(true), json!(false)));
        assert_eq!(f.write("wheel_invert", json!(true)), Ok(vec![(0x2121, 2, vec![7])]));
        assert_eq!(f.write("wheel_hires", json!(false)), Ok(vec![(0x2121, 2, vec![1])]));

        let f = Fake::new(&[(0x2150, 1, &[], &[0, 1]), (0x2120, 0, &[], &[1]), (0x2205, 0, &[], &[1, 0])]);
        assert_eq!((f.value("thumb_invert"), f.value("hires_scroll"), f.value("pointer_speed")), (json!(true), json!(true), json!(256)));
        assert_eq!(f.write("thumb_invert", json!(false)), Ok(vec![(0x2150, 2, vec![0, 0])]));
        assert_eq!(f.write("hires_scroll", json!(false)), Ok(vec![(0x2120, 1, vec![0])]));
        assert_eq!(f.write("pointer_speed", json!(0x1ff)), Ok(vec![(0x2205, 1, vec![1, 0xff])]));
        for v in [json!(45), json!(512), json!(1.5), json!(null)] {
            assert!(f.write("pointer_speed", v).is_err());
        }
    }

    #[test]
    fn keyboard_settings() {
        let f = Fake::new(&[(0x40a3, 0, &[1], &[1, 1]), (0x1815, 0, &[], &[0, 0, 3, 1])]);
        assert_eq!(f.value("fn_swap"), json!(true));
        assert_eq!(f.write("fn_swap", json!(false)), Ok(vec![(0x40a3, 1, vec![1, 0])]));
        let f = Fake::new(&[(0x40a2, 0, &[], &[0])]);
        assert_eq!(f.write("fn_swap", json!(true)), Ok(vec![(0x40a2, 1, vec![1])]));

        let f = Fake::new(&[(0x4521, 0, &[], &[0x11]), (0x4521, 1, &[], &[0x10])]);
        assert_eq!((f.value("disable_caps"), f.value("disable_win")), (json!(false), json!(true)));
        assert_eq!(f.write("disable_caps", json!(true)), Ok(vec![(0x4521, 2, vec![0x11])]));
        assert!(f.write("disable_num", json!(true)).is_err());

        let f = Fake::new(&[(0x4531, 0, &[], &[2, 0, 2, 0, 0, 0, 1]), (0x4531, 1, &[0], &[0, 0, 0x05, 0]), (0x4531, 1, &[1], &[1, 0, 0x20, 0])]);
        assert_eq!(f.value("platform"), json!(1));
        assert_eq!(f.write("platform", json!(0)), Ok(vec![(0x4531, 3, vec![0xff, 0])]));
        assert!(f.write("platform", json!(2)).is_err());
    }

    #[test]
    fn backlight_settings() {
        // MX Keys S example from Solaar: enabled, automatic.
        let f = Fake::new(&[(0x1982, 0, &[], &[1, 0x0d, 0x28, 0, 0, 4, 11, 0, 60, 0, 60, 0]), (0x1982, 2, &[], &[8]), (1, 1, &[1], &[0x19, 0x82, 0, 3])]);
        assert_eq!((f.value("backlight"), f.value("backlight_level"), f.value("backlight_hands_out")), (json!(1), json!(4), json!(55)));
        assert_eq!(f.write("backlight", json!(3)), Ok(vec![(0x1982, 1, vec![1, 0x1d, 0xff, 4, 11, 0, 60, 0, 60, 0])]));
        assert_eq!(f.write("backlight", json!(255)), Ok(vec![(0x1982, 1, vec![0, 0x0d, 0xff, 0, 11, 0, 60, 0, 60, 0])]));
        assert_eq!(f.write("backlight_powered", json!(600)), Ok(vec![(0x1982, 1, vec![1, 0x0d, 0xff, 0, 11, 0, 60, 0, 120, 0])]));
        assert!(matches!(f.write("backlight_level", json!(2)), Err(Error::Invalid(_))));

        let f = Fake::new(&[(0x1983, 1, &[], &[0, 30, 9])]);
        assert_eq!(f.write("backlight_time", json!(1000)), Ok(vec![(0x1983, 2, vec![3, 0xe8, 9])]));
    }

    #[test]
    fn brightness_levels() {
        assert_eq!(halves(100, 5), [0, 13, 25, 50, 100]);
        let f = Fake::new(&[(0x8040, 0, &[], &[0, 100, 5, 4, 0, 1]), (0x8040, 1, &[], &[0, 25]), (0x8040, 3, &[], &[1])]);
        assert_eq!(f.value("brightness"), json!(25));
        assert_eq!(f.write("brightness", json!(50)), Ok(vec![(0x8040, 4, vec![1]), (0x8040, 2, vec![0, 50])]));
        assert_eq!(f.write("brightness", json!(0)), Ok(vec![(0x8040, 4, vec![0])]));
        assert!(f.write("brightness", json!(51)).is_err());
        let f = Fake::new(&[(0x8040, 0, &[], &[0, 100, 0, 0, 0, 10]), (0x8040, 1, &[], &[0, 30])]);
        assert_eq!(f.write("brightness", json!(31)), Ok(vec![(0x8040, 2, vec![0, 31])]));
        assert!(f.write("brightness", json!(9)).is_err());
    }

    const HEADSET: &[(u16, u8, &[u8], &[u8])] = &[
        (0x8070, 0, &[], &[1]),
        (0x8070, 7, &[], &[1]),
        (0x8070, 1, &[0, 0xff, 0], &[0, 0, 2, 3]),
        (0x8070, 2, &[0, 0, 0], &[0, 0, 0, 0]),
        (0x8070, 2, &[0, 1, 0], &[0, 1, 0, 1]),
        (0x8070, 2, &[0, 2, 0], &[0, 2, 0, 0x0a]),
    ];

    #[test]
    fn zone_lights() {
        let f = Fake::new(HEADSET);
        assert_eq!((f.value("light_control"), f.value("light_0")), (json!(true), Value::Null));
        assert_eq!(f.write("light_control", json!(false)), Ok(vec![(0x8070, 8, vec![0])]));
        assert_eq!(f.write("light_0", json!({"effect": "static", "colors": ["#010203"]})), Ok(vec![(0x8070, 3, vec![0, 1, 1, 2, 3, 0, 0, 0, 0, 0, 0, 0])]));
        assert_eq!(f.write("light_0", json!({"effect": "breathing", "colors": ["#010203"], "speed": 3})), Ok(vec![(0x8070, 3, vec![0, 2, 1, 2, 3, 0x07, 0xd0, 0, 100, 0, 0, 0])]));
        for v in [json!({"effect": "wave"}), json!({"effect": "static"}), json!({"effect": "breathing", "colors": ["#010203"], "speed": 4}), json!(null)] {
            assert!(f.write("light_0", v).is_err());
        }

        let f = Fake::new(&[
            (0x8071, 0, &[0xff, 0xff, 0], &[0xff, 0xff, 1]),
            (0x8071, 5, &[], &[0, 3]),
            (0x8071, 0, &[0, 0xff, 0], &[0, 0xff, 0, 1, 2]),
            (0x8071, 0, &[0, 0, 0], &[0, 0, 0, 0x03]),
            (0x8071, 0, &[0, 1, 0], &[0, 1, 0, 0x16]),
        ]);
        assert_eq!(f.write("light_0", json!({"effect": "wave", "direction": 2})), Ok(vec![(0x8071, 1, vec![0, 1, 0, 255, 0, 0, 0, 0, 0x13, 0x88, 100, 6, 1])]));
        assert_eq!(f.write("light_control", json!(true)), Ok(vec![(0x8071, 5, vec![1, 3, 4])]));
        assert_eq!(f.write("light_control", json!(false)), Ok(vec![(0x8071, 5, vec![1, 0, 0])]));
    }

    #[test]
    fn lights_without_control() {
        let mut r = HEADSET.to_vec();
        r[1].3 = &[0];
        assert!(matches!(Fake::new(&r).write("light_0", json!({"effect": "off"})), Err(Error::Invalid(_))));
    }

    #[test]
    fn per_key_paint() {
        for (i, (id, z)) in PAINT.iter().enumerate() {
            assert!(PAINT[..i].iter().all(|p| p.0 != *id && p.1 != *z), "{id} {z}");
        }
        assert_eq!(PAINT.len(), board(Board::Full).len() - 1, "all but Fn");
        let mut page = [0xff; 16];
        page[..2].copy_from_slice(&[0, 0]);
        let f = Fake::new(&[(0x8081, 0, &[0, 0], &page), (0x8081, 0, &[0, 1], &page), (0x8081, 0, &[0, 2], &page)]);
        assert_eq!(f.value("paint"), Value::Null);
        // Q, W and the logo.
        let v = json!({"effect": "custom", "keys": {"17": "#010203", "18": "#010203", "210": "#040506"}});
        assert_eq!(f.write("paint", v), Ok(vec![(0x8081, 1, vec![17, 1, 2, 3, 23, 1, 2, 3, 210, 4, 5, 6]), (0x8081, 7, vec![0])]));
        for v in [json!({"effect": "custom"}), json!({"effect": "custom", "keys": {"14": "#010203"}}), json!({"effect": "custom", "keys": {"17": "red"}})] {
            assert!(f.write("paint", v).is_err());
        }
        let all: BTreeMap<u8, [u8; 3]> = (1..=14).map(|z| (z, [9, 8, 7])).collect();
        assert_eq!(frames(&all), [(6, vec![9, 8, 7, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]), (6, vec![9, 8, 7, 14]), (7, vec![0])]);
        // A mouse, with few zones, is not drawn as a keyboard.
        let f = Fake::new(&[(0x8081, 0, &[0, 0], &[0, 0, 0xfe])]);
        assert!(f.read().is_empty());
    }

    #[test]
    fn old_per_key_paint() {
        let page = |keys: &[u8]| [&[0; 4][..], &keys.iter().flat_map(|k| [*k, 0, 0, 0]).collect::<Vec<_>>()].concat();
        // Q, W, numeric keypad 1, left Control; the second page, right Windows.
        let (one, two, g, logo) = (page(&[0x14, 0x1a, 0x59, 0xe0]), page(&[0x64, 0xe5]), page(&[1, 9]), page(&[1]));
        let f = Fake::new(&[
            (0x8080, 0, &[], &[0, 0x17]),
            (0x8080, 1, &[0, 1], &[0, 16]),
            (0x8080, 1, &[0, 4], &[0, 2]),
            (0x8080, 1, &[0, 0x10], &[0, 1]),
            (0x8080, 2, &[0, 1, 0, 0, 0], &one),
            (0x8080, 2, &[0, 1, 0, 14, 0], &two),
            (0x8080, 2, &[0, 4, 0, 0, 0], &g),
            (0x8080, 2, &[0, 0x10, 0, 0, 0], &logo),
        ]);
        let s = f.read();
        let Kind::Effect { keys, .. } = &s[0].kind else { panic!() };
        let mut ids: Vec<u8> = keys.iter().map(|k| k.id).collect();
        ids.sort_unstable();
        assert_eq!(ids, [17, 18, 45, 57, 58, 93, 180, 188, 210]);
        let v = json!({"effect": "custom", "keys": {"17": "#010203", "58": "#040506", "188": "#070809"}});
        let long = |b: &[u8]| (0x8080, 3, crate::headsets::padded(b, 60));
        assert_eq!(f.write("paint", v), Ok(vec![long(&[0, 1, 0, 2, 0x14, 1, 2, 3, 0xe0, 4, 5, 6]), long(&[0, 4, 0, 1, 9, 7, 8, 9]), (0x8080, 5, vec![])]));
        assert!(f.write("paint", json!({"effect": "custom", "keys": {"19": "#010203"}})).is_err());
    }

    #[test]
    fn button_remap() {
        let f = Fake::new(&[
            (0x1b04, 0, &[], &[4]),
            (0x1b04, 1, &[0], &[0, 0x50, 0, 0x38, 1, 0, 1, 1]),
            (0x1b04, 1, &[1], &[0, 0x52, 0, 0x3a, 0x31, 0, 2, 3]),
            (0x1b04, 1, &[2], &[0, 0x53, 0, 0x3c, 0x31, 0, 2, 3]),
            (0x1b04, 1, &[3], &[0, 0xd7, 0, 0xb4, 0xa0, 0, 3, 0]),
            (0x1b04, 2, &[0, 0x52], &[0, 0x52, 0, 0, 0]),
            (0x1b04, 2, &[0, 0x53], &[0, 0x53, 0, 0, 0x52]),
        ]);
        let s = f.read();
        assert_eq!(s.iter().map(|s| (s.id, s.label.as_str(), s.value.clone())).collect::<Vec<_>>(), [("remap_0", "Wheel button", json!(0x52)), ("remap_1", "Back", json!(0x52))]);
        assert_eq!(f.write("remap_0", json!(0x53)), Ok(vec![(0x1b04, 3, vec![0, 0x52, 0, 0, 0x53])]));
        assert!(f.write("remap_0", json!(0xd7)).is_err() && f.write("remap_2", json!(0x52)).is_err());
        // Handed over to the program, and back.
        assert_eq!(f.write("remap_1", json!(0xff68)), Ok(vec![(0x1b04, 3, vec![0, 0x53, 3, 0, 0])]));
        assert_eq!(f.buttons.key(0x53), Some(0x68));
        let held = Fake { buttons: f.buttons, ..Fake::new(&[(0x1b04, 0, &[], &[2]), (0x1b04, 1, &[0], &[0, 0x53, 0, 0x3c, 0x31, 0, 2, 3]), (0x1b04, 1, &[1], &[0, 0xc3, 0, 0xa9, 0x21, 0, 3, 0]), (0x1b04, 2, &[0, 0x53], &[0, 0x53, 1, 0, 0]), (0x1b04, 2, &[0, 0xc3], &[0, 0xc3, 0, 0, 0])]) };
        // If the device refuses, the button goes on with the key it had.
        for to in [0x53, 0xff69] {
            let refuses = |f: u16, n: u8, a: &[u8]| if n == 3 { Err(Error::Offline) } else { held.ask(f, n, a) };
            assert!(write(&refuses, &held.features(), &held.buttons, "remap_0", &json!(to)).is_err());
            assert_eq!(held.buttons.key(0x53), Some(0x68));
        }
        // The second one can only be handed over.
        assert_eq!((held.value("remap_0"), held.value("remap_1")), (json!(0xff68), json!(0xc3)));
        assert_eq!(held.write("remap_0", json!(0x53)), Ok(vec![(0x1b04, 3, vec![0, 0x53, 2, 0, 0x53])]));
        assert!(held.buttons.all().is_empty());
        held.buttons.hold(0xc3, 0x69, 1);
        release(&|f, n, a| held.ask(f, n, a), &held.buttons);
        assert_eq!((held.calls.take(), held.buttons.all()), (vec![(0x1b04, 3, vec![0, 0xc3, 2, 0, 0])], vec![]));
    }

    #[test]
    fn haptics_and_power_off() {
        let f = Fake::new(&[(0x19b0, 1, &[], &[1, 50, 1])]);
        assert_eq!(f.value("haptic"), json!(50));
        assert_eq!(f.write("haptic", json!(0)), Ok(vec![(0x19b0, 2, vec![0, 0x32])]));
        assert_eq!(f.write("haptic", json!(75)), Ok(vec![(0x19b0, 2, vec![1, 75])]));
        assert!(f.write("haptic", json!(60)).is_err());
        let f = Fake::new(&[(0x1f20, 1, &[], &[15]), (1, 1, &[1], &[0x1f, 0x20, 0, 4])]);
        assert_eq!(f.write("idle", json!(30)), Ok(vec![(0x1f20, 2, vec![30])]));
        assert!(Fake::new(&[(0x1f20, 1, &[], &[15]), (1, 1, &[1], &[0x1f, 0x20, 0, 1])]).read().is_empty());
    }

    #[test]
    fn analog_buttons() {
        let f = Fake::new(&[(0x1b0c, 0, &[], &[0, 3, 40, 20, 20]), (0x1b0c, 2, &[0], &[0, 20, 13, 12]), (0x1b0c, 2, &[1], &[1, 40, 4, 0])]);
        let ids: Vec<_> = f.read().iter().map(|s| s.id).collect();
        assert_eq!(ids, ANALOG.map(|a| a.0));
        assert_eq!(["click_left_point", "click_left_rapid", "click_left_haptic", "click_right_point", "click_right_haptic"].map(|i| f.value(i)), [5, 3, 3, 10, 0].map(|n| json!(n)));
        assert_eq!(f.write("click_left_point", json!(10)), Ok(vec![(0x1b0c, 1, vec![0, 40, 13, 12])]));
        assert_eq!(f.write("click_left_rapid", json!(5)), Ok(vec![(0x1b0c, 1, vec![0, 20, 21, 12])]));
        assert_eq!(f.write("click_right_haptic", json!(5)), Ok(vec![(0x1b0c, 1, vec![1, 40, 4, 20])]));
        for (id, v) in [("click_left_point", 0), ("click_left_point", 11), ("click_left_rapid", 0), ("click_right_haptic", 6)] {
            assert!(f.write(id, json!(v)).is_err(), "{id} {v}");
        }
    }

    #[test]
    fn force_and_crown() {
        let f = Fake::new(&[(0x19c0, 0, &[], &[1]), (0x19c0, 1, &[0], &[0, 1, 0, 80, 0, 120, 0, 40]), (0x19c0, 2, &[0], &[0, 90]), (0x4600, 1, &[], &[2, 1])]);
        assert_eq!((f.value("force_0"), f.value("crown")), (json!(90), json!(true)));
        assert_eq!(f.write("force_0", json!(120)), Ok(vec![(0x19c0, 3, vec![0, 0, 120])]));
        assert!(f.write("force_0", json!(39)).is_err() && f.write("force_1", json!(50)).is_err());
        // 0 leaves the diversion as it is.
        assert_eq!(f.write("crown", json!(false)), Ok(vec![(0x4600, 2, vec![0, 2])]));
        assert_eq!(f.write("crown", json!(true)), Ok(vec![(0x4600, 2, vec![0, 1])]));
        // A button whose force is fixed.
        assert!(Fake::new(&[(0x19c0, 0, &[], &[1]), (0x19c0, 1, &[0], &[0, 0, 0, 80, 0, 120, 0, 40])]).read().is_empty());
    }

    #[test]
    fn one_failure_does_not_hide_the_rest() {
        let features = FEATURES.iter().map(|f| f.id).chain([1, 0x1815]).zip(1..).collect();
        for bad in FEATURES {
            for e in [Error::Rejected("Device(5)".into()), Error::Offline] {
                let s = read(&|f, _, _| if f == bad.id { Err(e.clone()) } else { Ok(vec![0x3f; 16]) }, &features, &Buttons::default());
                assert!(s.len() > 20, "{:04x}: {}", bad.id, s.len());
            }
        }
        // With no answers at all, it gives up on the second.
        let calls = RefCell::new(0);
        assert!(read(&|_, _, _| { *calls.borrow_mut() += 1; Err(Error::Offline) }, &features, &Buttons::default()).is_empty());
        assert_eq!(calls.take(), 2);
    }

    /// Empty or nonsense replies: no panic, no duplicate ids, nothing sent for an invalid value.
    #[test]
    fn odd_replies() {
        let features: HashMap<u16, u8> = FEATURES.iter().map(|f| f.id).chain([1, 0x1815]).zip(1..).collect();
        for len in 0..=20 {
            for fill in [0, 1, 3, 0x20, 0xff] {
                let ask = |_: u16, _: u8, _: &[u8]| Ok(vec![fill; len]);
                let s = read(&ask, &features, &Buttons::default());
                for (i, a) in s.iter().enumerate() {
                    assert!(s[..i].iter().all(|b| b.id != a.id), "{} duplicated", a.id);
                    for v in [json!(null), json!(70000), json!(-1), json!("x"), json!({})] {
                        assert!(write(&ask, &features, &Buttons::default(), a.id, &v).is_err(), "{} {v}", a.id);
                    }
                }
            }
        }
    }

    /// Features of the verified mouse: nothing in this file touches them.
    #[test]
    fn leaves_the_verified_mouse_alone() {
        let own = [0x0000, 0x0001, 0x0003, 0x0005, 0x1004, 0x2250, 0x2251, 0x2202, 0x8090, 0x80e0, 0x8061, 0x8100, 0x8110];
        assert!(FEATURES.iter().all(|f| !own.contains(&f.id)));
    }
}
