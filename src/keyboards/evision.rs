// SPDX-FileCopyrightText: 2022 Le Philousophe
// SPDX-FileCopyrightText: 2026 deddroid
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and ak820-rs's MIT license: THIRD_PARTY.md.
//! Keyboards with the second EVision protocol, which can be read. Protocol per OpenRGB (GPL-2.0-or-later) and, for the
//! Ajazz AK820, ak820-rs (MIT).

use super::*;
use crate::keys::FN;
use crate::usages::{self as names, MODIFIERS};
use drunkdeer::changes;
use serde_json::Map;

const PAGE: u16 = 0xff1c;
const PART: usize = 56;

mod command {
    pub const BEGIN: u8 = 1;
    /// Also saves.
    pub const END: u8 = 2;
    pub const ABOUT: u8 = 3;
    pub const CONFIG: u8 = 5;
    pub const SET_CONFIG: u8 = 6;
    pub const KEYS: u8 = 8;
    pub const SET_KEYS: u8 = 9;
    pub const COLORS: u8 = 0x0a;
    pub const SET_COLORS: u8 = 0x0b;
}

/// Bytes of each profile. The one in use is the first byte of the configuration.
mod at {
    pub const MODE: usize = 0;
    pub const BRIGHTNESS: usize = 1;
    pub const SPEED: usize = 2;
    pub const DIRECTION: usize = 3;
    pub const RANDOM: usize = 4;
    pub const COLOR: usize = 5;
    pub const SWAP: usize = 0x12;
    pub const WIN_LOCK: usize = 0x13;
    pub const NKRO: usize = 0x14;
    pub const RATE: usize = 0x15;
    pub const DEBOUNCE: usize = 0x19;
    pub const EDGE: usize = 0x1a;
}
const PROFILES: u8 = 3;
const PROFILE_SIZE: u16 = 0x40;
/// What OpenRGB writes of a profile to change its effect.
const EFFECT_SIZE: usize = 0x12;
/// Everything ak820-rs knows about the configuration of the AK820.
const AK820_SIZE: usize = 0x1c;
/// Colors for each key that the keyboard keeps at once, and how far apart.
const SETS: u8 = 10;
const SET_SIZE: u16 = 0x200;
const KEY_SLOTS: usize = 128;
const PER_KEY: u8 = 0x14;
const OFF: u8 = 24;

type Slots = &'static [(usize, usize, &'static [u8])];

struct Model {
    id: (u16, u16),
    name: &'static str,
    /// First slot, how far apart and the usages of the keys that follow it.
    slots: [Slots; 2],
    fn_key: usize,
    /// Byte with the set of key colors in use.
    set: usize,
    edge: bool,
}

const DIGITS: &[u8] = &[0x35, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a];
const TOP: &[u8] = &[0x2b, 0x14, 0x1a, 8, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31];
const MIDDLE: &[u8] = &[0x39, 4, 0x16, 7, 9, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34];
const BOTTOM: &[u8] = &[0x1d, 0x1b, 6, 0x19, 5, 0x11, 0x10, 0x36, 0x37, 0x38];
const F_KEYS: &[u8] = &[0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45];
const SMALL: Slots = &[
    (0, 1, &[0x29]), (8, 8, F_KEYS), (1, 8, DIGITS), (2, 8, TOP), (3, 8, MIDDLE), (107, 1, &[0x28]), (4, 1, &[0xe1]), (20, 8, BOTTOM), (108, 8, &[0xe5, 0x52]),
    (5, 8, &[0xe0, 0xe3, 0xe2]), (45, 1, &[0x2c]), (77, 1, &[0xe6]), (109, 8, &[0x50, 0x51, 0x4f]),
];
const FULL: Slots = &[
    (0, 1, &[0x29]), (12, 6, F_KEYS), (84, 6, &[0x46, 0x47, 0x48]), (1, 6, DIGITS), (85, 6, &[0x49, 0x4a, 0x4b, 0x53, 0x54, 0x55, 0x56]), (2, 6, TOP), (86, 6, &[0x4c, 0x4d, 0x4e, 0x5f, 0x60, 0x61, 0x57]),
    (3, 6, MIDDLE), (75, 6, &[0x32, 0x28]), (105, 6, &[0x5c, 0x5d, 0x5e]), (4, 6, &[0xe1, 0x64]), (16, 6, BOTTOM), (82, 12, &[0xe5, 0x52]), (106, 6, &[0x59, 0x5a, 0x5b, 0x58]),
    (5, 6, &[0xe0, 0xe3, 0xe2]), (41, 1, &[0x2c]), (65, 6, &[0xe6, 0xe7]), (83, 6, &[0xe4, 0x50, 0x51, 0x4f]), (113, 6, &[0x62, 0x63]),
];
const OMNIS: Slots = &[
    (0, 1, &[0x29]), (2, 1, F_KEYS), (14, 1, &[0x46, 0x47, 0x48]), (21, 1, DIGITS), (35, 1, &[0x49, 0x4a, 0x4b, 0x53, 0x54, 0x55, 0x56]), (42, 1, TOP), (56, 1, &[0x4c, 0x4d, 0x4e, 0x5f, 0x60, 0x61, 0x57]),
    (63, 1, MIDDLE), (76, 1, &[0x28]), (80, 1, &[0x5c, 0x5d, 0x5e]), (84, 1, &[0xe1]), (86, 1, BOTTOM), (97, 2, &[0xe5, 0x52]), (101, 1, &[0x59, 0x5a, 0x5b, 0x58]),
    (105, 1, &[0xe0, 0xe3, 0xe2]), (111, 4, &[0x2c, 0xe6]), (117, 1, &[0x65, 0xe4, 0x50, 0x51, 0x4f]), (123, 1, &[0x62, 0x63]),
];

const AK820: Model = Model { id: (0x320f, 0x505b), name: "Ajazz AK820", slots: [SMALL, &[(114, 1, &[0x4c]), (121, 1, &[0x4a, 0x4b, 0x4d]), (115, 1, &[0x4e]), (93, 1, &[0xe4])]], fn_key: 85, set: 0x18, edge: false };
const MODELS: [Model; 5] = [
    AK820,
    Model { id: (0x320f, 0x5041), name: "BYGG CSB-ICL01", slots: [FULL, &[]], fn_key: 77, set: 0x19, edge: false },
    Model { id: (0x320f, 0x5055), name: "Ronin Hive Rainy", slots: [SMALL, &[(104, 1, &[0x4c]), (114, 1, &[0x4b, 0x4e])]], fn_key: 101, set: 0x19, edge: false },
    Model { id: (0x320f, 0x50f6), name: "KeebMonkey WK870", slots: [SMALL, &[(113, 8, &[0x49, 0x4a]), (114, 1, &[0x4c, 0x4b]), (122, 1, &[0x4d, 0x4e])]], fn_key: 101, set: 0x19, edge: false },
    Model { id: (0x3299, 0x0012), name: "Endorfy Omnis", slots: [OMNIS, &[]], fn_key: 116, set: 0x19, edge: true },
];

/// What the wheel of the AK820 does, which in its key map are three more keys.
const KNOB: [(u8, &str, usize); 3] = [(201, "Knob, left", 111), (202, "Knob, press", 103), (203, "Knob, right", 87)];

const PROFILE: &str = "evision_profile";
const EFFECT: &str = "evision_effect";
const BRIGHTNESS: &str = "evision_brightness";
const EFFECT_SPEED: &str = "evision_speed";
const EDGE: &str = "evision_edge";
const KEYMAP: &str = "evision_keymap";
const RATE: &str = "evision_rate";
const DEBOUNCE: &str = "evision_debounce";
const FLAGS: [(&str, &str, &str, usize); 3] =
    [("evision_win_lock", "Keys", "Lock the Windows key", at::WIN_LOCK), ("evision_swap", "Keys", "Swap WASD and the arrow keys", at::SWAP), ("evision_nkro", "Performance", "N-key rollover", at::NKRO)];
/// Text of a function that presses keys: modifiers and key follow.
const COMBO: &str = "20";

/// The AK820 has its link already in the parent's `MODELS`, whose opening tries this driver first.
pub fn link(d: &DeviceInfo) -> Option<Link> {
    model(d).filter(|m| m.id != AK820.id).map(|_| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn model(d: &DeviceInfo) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == (d.vendor_id(), d.product_id()) && fits((1, PAGE, 0), (d.interface_number(), d.usage_page(), d.usage())))
}

pub fn known(d: &DeviceInfo) -> bool {
    model(d).is_some()
}

pub fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = model(d).ok_or(Error::Offline)?;
    Ok(vec![Box::new(EVision::new(crate::device::open(api, d).map_err(io)?, model)?)])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    let keys = |i| {
        let k = EVision { io: (), model: &MODELS[i], keys: place(&MODELS[i]), colors: KEY_SLOTS };
        drawing(&if k.ajazz() { k.functions() } else { k.keys })
    };
    MODELS.iter().enumerate().map(|(i, m)| (m.name.into(), keys(i))).collect()
}

#[cfg(test)]
pub fn ids() -> impl Iterator<Item = (u16, u16)> {
    MODELS.iter().map(|m| m.id).filter(|id| *id != AK820.id)
}

#[cfg(test)]
pub fn count() -> usize {
    MODELS.len()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    MODELS.iter().map(|m| {
        let more = if m.id == AK820.id { &["keymap", "debounce", "rate"][..] } else { &["profile"] };
        (m.id.0, m.id.1, m.name.into(), [&["light", "keys"], more].concat())
    })
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(EVision { io: port, model: &MODELS[i], keys: place(&MODELS[i]), colors: KEY_SLOTS })
}

/// Keys in their physical place, with their slot. A key that ANSI and ISO have in different places comes twice.
fn place(m: &Model) -> Vec<(Key, usize)> {
    let slots: Vec<(usize, u8)> = m.slots.concat().iter().flat_map(|(first, step, all)| (*first..).step_by(*step).zip(all.iter().copied())).collect();
    let find = |k: &Key| if k.id == FN { vec![m.fn_key] } else { slots.iter().filter(|(_, u)| usages(k.id).contains(u)).map(|s| s.0).collect() };
    let found = keys::all().into_iter().flat_map(|k| find(&k).into_iter().map(move |s| (k.clone(), s)));
    if m.id != AK820.id {
        return keys::arranged(found.collect(), None);
    }
    // Its numbers do not follow the last column.
    let (mut keys, slots): (Vec<Key>, Vec<usize>) = found.unzip();
    keys::arrange(&mut keys, [], None);
    keys.into_iter().zip(slots).collect()
}

/// Each key once.
fn drawing(keys: &[(Key, usize)]) -> Vec<Key> {
    let mut out: Vec<Key> = keys.iter().map(|k| k.0.clone()).collect();
    out.dedup_by_key(|k| k.id);
    out
}

fn effects(ajazz: bool) -> Vec<Fx> {
    let mut all = sonix::evision_effects();
    all.extend(both!("rain", "Rain", 0x0f, SPEED));
    all.extend([fx("static-varied", "Static, varied colors", 6, 0, 0), fx("surmount", "Surmount", 0x11, 0, SPEED)]);
    all.extend(ajazz.then_some(fx("off", "Off", OFF, 0, 0)));
    all
}

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, e: [u8; 3]| out.push(Action { group, label, value: text(&e) });
    add("Special", "Off".into(), [0x20, 0, 0]);
    for u in names::all() {
        add(u.group, u.label, if u.key >= MODIFIERS { [0x20, 1 << (u.key - MODIFIERS), 0] } else { [0x20, 0, u.key] });
    }
    for (u, l) in [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop")] {
        add("Media", l.into(), [0x30, u, 0]);
    }
    for (l, e) in [("Left click", [0x40, 1, 0]), ("Right click", [0x40, 2, 0]), ("Middle click", [0x40, 4, 0]), ("Scroll up", [0x40, 0, 1]), ("Scroll down", [0x40, 0, 0xff])] {
        add("Mouse", l.into(), e);
    }
    out
}

fn text(e: &[u8]) -> String {
    e.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse(v: &Value) -> Option<[u8; 3]> {
    let s = v.as_str().filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let [_, e @ ..] = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    valid(&e).then_some(e)
}

/// The functions the source knows.
fn valid(e: &[u8]) -> bool {
    matches!(e, [0x20 | 0x30 | 0x70, ..] | [0x40, 1 | 2 | 4, 0] | [0x40, 0, 1 | 0xff] | [0xa0, 1, 0])
}

struct EVision<P: Port> {
    io: P,
    model: &'static Model,
    keys: Vec<(Key, usize)>,
    /// Slots with a color.
    colors: usize,
}

impl<P: Port> EVision<P> {
    fn new(io: P, model: &'static Model) -> Result<Self> {
        let mut k = EVision { io, model, keys: place(model), colors: KEY_SLOTS };
        if k.ajazz() {
            k.config()?;
            return Ok(k);
        }
        let about = k.load(command::ABOUT, 0, 7)?;
        k.colors = about[5] as usize;
        let known = about[..2] == [0xaa, 0x55] && 3 * k.colors <= SET_SIZE as usize && k.keys.iter().all(|(_, s)| *s < k.colors);
        if known { Ok(k) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn ajazz(&self) -> bool {
        self.model.id == AK820.id
    }

    /// The reply repeats the sum, the command and the offset of what it answers.
    fn ask(&self, command: u8, offset: u16, size: usize, data: &[u8]) -> Result<Vec<u8>> {
        let [low, high] = offset.to_le_bytes();
        let mut b = packet(64, &[(0, &[4, 0, 0, command, size as u8, low, high]), (8, data)]);
        let sum = b[3..].iter().map(|b| *b as u16).sum::<u16>().to_le_bytes();
        b[1..3].copy_from_slice(&sum);
        drain(&self.io)?;
        self.io.write(&b)?;
        for _ in 0..64 {
            let mut r = [0; 65];
            let n = self.io.read(&mut r, 1000)?;
            if n == 0 {
                break;
            }
            if n >= 64 && r[..4] == b[..4] && r[5..7] == b[5..7] {
                let size = r[4] as usize;
                return if r[7] == 0 && size <= PART { Ok(r[8..8 + size].to_vec()) } else { Err(Error::Rejected("the keyboard rejected the command".into())) };
            }
        }
        Err(Error::Offline)
    }

    fn load(&self, command: u8, offset: u16, len: usize) -> Result<Vec<u8>> {
        let mut out = vec![];
        while out.len() < len {
            let size = (len - out.len()).min(PART);
            let part = self.ask(command, offset + out.len() as u16, size, &[])?;
            if part.is_empty() || part.len() > size {
                return Err(Error::Rejected("unknown response".into()));
            }
            out.extend(part);
        }
        Ok(out)
    }

    /// `parts`: command, offset and data. The keyboard saves when it is told that there is no more.
    fn store(&self, parts: &[(u8, u16, &[u8])]) -> Result<()> {
        self.ask(command::BEGIN, 0, 0, &[])?;
        let all = parts.iter().flat_map(|(c, offset, data)| (0..).step_by(PART).zip(data.chunks(PART)).map(move |(i, d)| (*c, offset + i, d)));
        let sent = all.into_iter().try_for_each(|(c, offset, d)| self.ask(c, offset, d.len(), d).map(drop));
        self.io.pause(10);
        let ended = self.ask(command::END, 0, 0, &[]).map(drop);
        sent.and(ended)
    }

    fn profile(&self) -> Result<u8> {
        let last = if self.ajazz() { 0 } else { PROFILES - 1 };
        Ok(self.load(command::CONFIG, 0, 1)?[0]).and_then(|p| if p <= last { Ok(p) } else { Err(Error::Rejected("unknown response".into())) })
    }

    /// Offset of the profile in use and what is known of it.
    fn config(&self) -> Result<(u16, Vec<u8>)> {
        let base = 1 + PROFILE_SIZE * self.profile()? as u16;
        let c = self.load(command::CONFIG, base, if self.ajazz() { AK820_SIZE } else { at::EDGE + 1 })?;
        let known = matches!(c[at::MODE], 0..=0x12 | PER_KEY | OFF) && c[at::BRIGHTNESS] <= 4 && c[at::SPEED] <= 5;
        if known { Ok((base, c)) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn change(&self, at: usize, v: u8) -> Result<()> {
        let (base, c) = self.config()?;
        if c[at] == v { Ok(()) } else { self.store(&[(command::SET_CONFIG, base + at as u16, &[v])]) }
    }

    fn paint(&self, set: u8) -> Result<Vec<u8>> {
        self.load(command::COLORS, SET_SIZE * set as u16, 3 * self.colors)
    }

    fn slowest(&self) -> u8 {
        if self.ajazz() { 4 } else { 5 }
    }

    fn effect_value(&self, c: &[u8]) -> Result<Value> {
        let code = if c[at::MODE] == 0 { OFF } else { c[at::MODE] };
        let one = c[at::RANDOM] == 0;
        let all = effects(self.ajazz());
        let same = |f: &&Fx| f.code == code;
        let Some(f) = all.iter().filter(same).find(|f| (f.colors == 1) == one).or(all.iter().find(same)) else { return Ok(Value::Null) };
        let mut v = json!({ "effect": f.id });
        if f.flags & KEYS != 0 {
            let set = c[self.model.set];
            if set >= SETS {
                return Ok(Value::Null);
            }
            let all = self.paint(set)?;
            v["keys"] = self.keys.iter().rev().map(|(k, s)| (k.id.to_string(), json!(hex(&[all[3 * s], all[3 * s + 1], all[3 * s + 2]])))).collect::<Map<_, _>>().into();
        }
        if f.colors == 1 {
            v["colors"] = json!([hex(&[c[at::COLOR], c[at::COLOR + 1], c[at::COLOR + 2]])]);
        }
        if f.flags & DIR != 0 {
            v["direction"] = json!(1 + (c[at::DIRECTION] & 1));
        }
        Ok(v)
    }

    fn put_effect(&self, v: &Value) -> Result<()> {
        let all = effects(self.ajazz());
        let Some(f) = all.iter().find(|f| v["effect"] == f.id) else { return invalid("unknown effect") };
        let colors = match &v["colors"] {
            Value::Null => vec![],
            Value::Array(a) => a.iter().map(color).collect::<Result<Vec<_>>>()?,
            _ => return invalid("colors must be a list"),
        };
        if colors.len() != f.colors as usize {
            return invalid("wrong number of colors for this effect");
        }
        let way = whole(v.get("direction").filter(|_| f.flags & DIR != 0).unwrap_or(&json!(1)), 1, 2)? - 1;
        let mut edits = vec![];
        if f.flags & KEYS != 0 {
            let Some(map) = v["keys"].as_object() else { return invalid("key colors are missing") };
            for (id, c) in map {
                let c = color(c)?;
                let before = edits.len();
                edits.extend(self.keys.iter().filter(|k| k.0.id.to_string() == *id).map(|k| (3 * k.1, c)));
                if edits.len() == before {
                    return invalid("unknown key");
                }
            }
        }
        let (base, old) = self.config()?;
        let mut new = old.clone();
        new[at::MODE] = f.code;
        if let [c] = colors[..] {
            new[at::COLOR..at::COLOR + 3].copy_from_slice(&c);
        }
        if !matches!(f.code, OFF | PER_KEY) && (f.colors == 0) != (old[at::RANDOM] != 0) {
            new[at::RANDOM] = match f.colors {
                0 if self.ajazz() => 1,
                0 => 255,
                _ => 0,
            };
        }
        if f.flags & DIR != 0 {
            new[at::DIRECTION] = way;
        }
        let set = self.model.set;
        let mut paint = vec![];
        if f.code == PER_KEY {
            if new[set] >= SETS {
                new[set] = 0;
            }
            let now = self.paint(new[set])?;
            paint = now.clone();
            for (at, c) in edits {
                paint[at..at + 3].copy_from_slice(&c);
            }
            if paint == now {
                paint.clear();
            }
        }
        let mut parts: Vec<(u8, u16, &[u8])> = vec![];
        if new[..EFFECT_SIZE] != old[..EFFECT_SIZE] {
            parts.push((command::SET_CONFIG, base, &new[..EFFECT_SIZE]));
        }
        if new[set] != old[set] {
            parts.push((command::SET_CONFIG, base + set as u16, &new[set..=set]));
        }
        if !paint.is_empty() {
            parts.push((command::SET_COLORS, SET_SIZE * new[set] as u16, &paint));
        }
        if parts.is_empty() { Ok(()) } else { self.store(&parts) }
    }

    /// Every key but Fn, and the knob.
    fn functions(&self) -> Vec<(Key, usize)> {
        let knob = KNOB.iter().map(|(id, label, slot)| (Key::control(*id, label, Form::Dial), *slot));
        keys::arranged(self.keys.iter().filter(|k| k.0.id != FN).cloned().chain(knob).collect(), None)
    }

    fn put_keys(&self, v: &Value) -> Result<()> {
        let old = self.load(command::KEYS, 0, 3 * KEY_SLOTS)?;
        let mut new = old.clone();
        for (slot, layers) in changes(&self.functions(), v)? {
            for (layer, v) in layers {
                if layer != "n" {
                    return invalid("unknown layer");
                }
                let at = 3 * slot..3 * slot + 3;
                if *v == text(&old[at.clone()]) {
                    continue;
                }
                let Some(e) = parse(v) else { return invalid("unknown function") };
                if !valid(&old[at.clone()]) {
                    return invalid("that key has a function from another program that could not be restored");
                }
                new[at].copy_from_slice(&e);
            }
        }
        if new == old { Ok(()) } else { self.store(&[(command::SET_KEYS, 0, &new)]) }
    }
}

impl<P: Port> Driver for EVision<P> {
    fn id(&self) -> String {
        format!("evision-{:04x}:{:04x}", self.model.id.0, self.model.id.1)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let (base, c) = self.config()?;
        let mut out = vec![];
        let mut s = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        if !self.ajazz() {
            let options = (0..PROFILES).map(|n| opt(n, format!("Profile {}", n + 1))).collect();
            s(PROFILE, "Profile", "Profile", Kind::Choice { options }, json!(base / PROFILE_SIZE), "Everything else is saved to the selected profile.");
        }
        let options = effects(self.ajazz()).iter().map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, speed: false, direction: f.flags & DIR != 0, keys: f.flags & KEYS != 0, exact: false }).collect();
        s(EFFECT, "Lighting", "Effect", Kind::Effect { options, keys: drawing(&self.keys) }, self.effect_value(&c)?, "");
        let range = |max: u8| Kind::Range { min: 0.0, max: max as f64, step: 1.0, unit: "" };
        s(BRIGHTNESS, "Lighting", "Brightness", range(4), json!(c[at::BRIGHTNESS]), "");
        // The keyboard counts from the fastest.
        s(EFFECT_SPEED, "Lighting", "Speed", range(self.slowest()), json!(self.slowest().saturating_sub(c[at::SPEED])), "");
        if self.model.edge && c[at::EDGE] <= 5 {
            let options = ["Freeze", "Wave", "Spectrum", "Breathing", "Static", "Off"].iter().enumerate().map(|(i, l)| opt(i, *l)).collect();
            s(EDGE, "Light strip", "Effect", Kind::Choice { options }, json!(c[at::EDGE]), "");
        }
        if self.ajazz() {
            for (id, group, label, at) in FLAGS.into_iter().filter(|f| c[f.3] <= 1) {
                s(id, group, label, Kind::Toggle, json!(c[at] == 1), "");
            }
            if c[at::RATE] <= 3 {
                let options = ["125 Hz", "250 Hz", "500 Hz", "1000 Hz"].iter().enumerate().map(|(i, l)| opt(i, *l)).collect();
                s(RATE, "Performance", "Polling rate", Kind::Choice { options }, json!(c[at::RATE]), "");
            }
            if c[at::DEBOUNCE] <= 3 {
                let kind = Kind::Range { min: 1.0, max: 4.0, step: 1.0, unit: "" };
                s(DEBOUNCE, "Performance", "Debounce level", kind, json!(c[at::DEBOUNCE] + 1), "1 is the fastest. Raise it if a key types twice.");
            }
            let map = self.load(command::KEYS, 0, 3 * KEY_SLOTS)?;
            let keys = self.functions();
            let entry = |slot: usize| Some(&map[3 * slot..3 * slot + 3]).filter(|e| valid(e)).map(|e| ("n".to_string(), json!(text(e))));
            let value: Map<_, _> = keys.iter().map(|(k, slot)| (k.id.to_string(), entry(*slot).into_iter().collect::<Map<_, _>>().into())).collect();
            s(KEYMAP, "Keys", "Key assignments", Kind::KeyMap { keys: drawing(&keys), actions: actions(), layers: vec!["Normal"], combo: COMBO }, value.into(), "");
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let flag = FLAGS.iter().find(|f| f.0 == id && self.ajazz());
        match id {
            PROFILE if !self.ajazz() => {
                let to = whole(v, 0, PROFILES - 1)?;
                if self.profile()? == to { Ok(()) } else { self.store(&[(command::SET_CONFIG, 0, &[to])]) }
            }
            EFFECT => self.put_effect(v),
            BRIGHTNESS => self.change(at::BRIGHTNESS, whole(v, 0, 4)?),
            EFFECT_SPEED => self.change(at::SPEED, self.slowest() - whole(v, 0, self.slowest())?),
            EDGE if self.model.edge => self.change(at::EDGE, whole(v, 0, 5)?),
            RATE if self.ajazz() => self.change(at::RATE, whole(v, 0, 3)?),
            DEBOUNCE if self.ajazz() => self.change(at::DEBOUNCE, whole(v, 1, 4)? - 1),
            KEYMAP if self.ajazz() => self.put_keys(v),
            _ => match flag {
                Some(f) => self.change(f.3, u8::from(v.as_bool().ok_or(Error::Invalid("expected true or false".into()))?)),
                None => invalid("unknown setting"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct State {
        config: Vec<u8>,
        colors: Vec<u8>,
        keys: Vec<u8>,
        replies: VecDeque<[u8; 64]>,
        /// Commands that change something.
        log: Vec<(u8, u16, u8)>,
        /// The first reply is an old one.
        late: bool,
        /// Status for the writes.
        refuse: u8,
        editing: bool,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (64, 4));
            assert_eq!(u16::from_le_bytes([d[1], d[2]]), d[3..].iter().map(|b| *b as u16).sum::<u16>());
            let (size, offset) = (d[4] as usize, u16::from_le_bytes([d[5], d[6]]) as usize);
            let mut r: [u8; 64] = d.try_into().unwrap();
            if s.late {
                s.replies.push_back(packet(64, &[(0, &[4, 9, 9, d[3], d[4], d[5], d[6], 0, 0xee, 0xee, 0xee])]).try_into().unwrap());
            }
            let memory = match d[3] {
                1 | 2 => {
                    s.editing = d[3] == 1;
                    s.log.push((d[3], 0, 0));
                    s.replies.push_back(r);
                    return Ok(());
                }
                3 => &mut vec![0xaa, 0x55, 0, 0, 0, 128, 4],
                5 | 6 => &mut s.config,
                8 | 9 => &mut s.keys,
                0x0a | 0x0b => &mut s.colors,
                c => panic!("{c}"),
            };
            if matches!(d[3], 6 | 9 | 0x0b) {
                assert!(s.editing);
                s.log.push((d[3], offset as u16, d[4]));
                r[7] = s.refuse;
                if s.refuse == 0 {
                    memory[offset..offset + size].copy_from_slice(&d[8..8 + size]);
                }
            } else {
                r[8..8 + size].copy_from_slice(&memory[offset..offset + size]);
            }
            s.replies.push_back(r);
            Ok(())
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            let Some(r) = self.0.borrow_mut().replies.pop_front() else { return Ok(0) };
            b[..64].copy_from_slice(&r);
            Ok(64)
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    /// The factory configuration according to ak820-rs, in each profile.
    fn fake(m: &Model) -> Fake {
        let mut config = vec![0; 0xc1];
        for p in 0..3 {
            let c = &mut config[1 + 0x40 * p..][..0x1c];
            c[..8].copy_from_slice(&[1, 4, 1, 0, 1, 255, 255, 255]);
            (c[at::NKRO], c[at::RATE]) = (1, 3);
            c[if m.id == AK820.id { at::DEBOUNCE } else { at::EDGE }] = 1;
        }
        let mut keys = vec![0; 384];
        for (k, slot) in place(m) {
            let e = match usages(k.id) {
                _ if k.id == FN => [0xa0, 1, 0],
                [u @ 0xe0..=255, ..] => [0x20, 1 << (u - 0xe0), 0],
                [u, ..] => [0x20, 0, *u],
                [] => panic!(),
            };
            keys[3 * slot..][..3].copy_from_slice(&e);
        }
        for (slot, u) in [(87, 0xe9), (103, 0xe2), (111, 0xea)] {
            keys[3 * slot..][..3].copy_from_slice(&[0x30, u, 0]);
        }
        Fake(RefCell::new(State { config, keys, colors: vec![0; 0x1400], ..Default::default() }))
    }

    fn value(k: &mut EVision<&Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn slots() {
        for (m, count) in MODELS.iter().zip([82, 106, 79, 82, 104]) {
            let all = place(m);
            let slots: std::collections::BTreeSet<_> = all.iter().map(|k| k.1).collect();
            assert_eq!((slots.len(), all.len()), (count, count), "{}", m.name);
            assert!(*slots.last().unwrap() < KEY_SLOTS);
        }
        let at = |m: &Model, label| place(m).into_iter().find(|k| k.0.label == label).unwrap().1;
        assert_eq!(["Esc", "F12", "Z", "Enter", "Fn"].map(|l| at(&AK820, l)), [0, 96, 20, 107, 85]);
        assert_eq!(["Num 0", "Num +", "Fn"].map(|l| at(&MODELS[1], l)), [113, 122, 77]);
    }

    #[test]
    fn effects_and_options() {
        let f = fake(&AK820);
        f.0.borrow_mut().late = true;
        let mut k = EVision::new(&f, &AK820).unwrap();
        let first = json!({ "effect": "short-wave", "direction": 1 });
        assert_eq!(value(&mut k, EFFECT), first);
        assert_eq!([BRIGHTNESS, EFFECT_SPEED, RATE, DEBOUNCE, "evision_nkro"].map(|i| value(&mut k, i)), [json!(4), json!(3), json!(3), json!(2), json!(true)]);
        for v in [json!({ "effect": "wave-color", "colors": ["#0a0b0c"], "direction": 2 }), json!({ "effect": "static", "colors": ["#010203"] }), json!({ "effect": "static-varied" }), json!({ "effect": "spectrum" }), json!({ "effect": "off" }), first] {
            k.write(EFFECT, &v).unwrap();
            assert_eq!(value(&mut k, EFFECT), v);
        }
        k.write(EFFECT_SPEED, &json!(0)).unwrap();
        k.write("evision_swap", &json!(true)).unwrap();
        k.write(DEBOUNCE, &json!(4)).unwrap();
        assert_eq!(f.0.borrow().config[1..0x1c], [1, 4, 4, 0, 1, 1, 2, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 3, 0, 0, 0, 3, 0]);
        let before = f.0.borrow().log.len();
        k.write(DEBOUNCE, &json!(4)).unwrap();
        for (id, v) in [(BRIGHTNESS, json!(5)), (DEBOUNCE, json!(0)), (PROFILE, json!(1)), (EDGE, json!(1)), ("evision_swap", json!(1)), (EFFECT, json!({ "effect": "static" })), (EFFECT, json!({ "effect": "keys", "keys": { "250": "#000000" } }))] {
            assert!(k.write(id, &v).is_err(), "{id} {v}");
        }
        assert_eq!(f.0.borrow().log.len(), before);
    }

    #[test]
    fn key_colors_in_the_set_and_profile_in_use() {
        let m = &MODELS[1];
        let f = fake(m);
        f.0.borrow_mut().config[0x41 + m.set] = 3;
        let mut k = EVision::new(&f, m).unwrap();
        k.write(PROFILE, &json!(1)).unwrap();
        assert_eq!((value(&mut k, PROFILE), f.0.borrow().config[0]), (json!(1), 1));
        k.write(EFFECT, &json!({ "effect": "keys", "keys": { "110": "#010203", "42": "#040506" } })).unwrap();
        let v = value(&mut k, EFFECT);
        assert_eq!((&v["keys"]["110"], &v["keys"]["42"], &v["keys"]["2"]), (&json!("#010203"), &json!("#040506"), &json!("#000000")));
        let s = f.0.borrow();
        assert_eq!((s.config[1], s.config[0x41], s.config[0x41 + m.set]), (1, PER_KEY, 3));
        assert_eq!((&s.colors[0x600..0x603], &s.colors[0x600 + 240..][..3], &s.colors[0x600 + 225..][..3]), (&[1, 2, 3][..], &[4, 5, 6][..], &[4, 5, 6][..]));
        assert_eq!(s.colors.iter().filter(|b| **b != 0).count(), 9);
    }

    #[test]
    fn functions_of_the_keys() {
        let f = fake(&AK820);
        let mut k = EVision::new(&f, &AK820).unwrap();
        let v = value(&mut k, KEYMAP);
        assert_eq!((&v["110"]["n"], &v["203"]["n"], v.get("59")), (&json!("200029"), &json!("30e900"), None));
        let old = f.0.borrow().keys.clone();
        k.write(KEYMAP, &json!({ "110": { "n": "200504" }, "201": { "n": "400001" } })).unwrap();
        {
            let s = &mut *f.0.borrow_mut();
            assert_eq!((&s.keys[..3], &s.keys[333..336]), (&[0x20, 5, 4][..], &[0x40, 0, 1][..]));
            assert_eq!(s.keys.iter().zip(&old).filter(|(a, b)| a != b).count(), 5);
            s.keys[3..6].copy_from_slice(&[0x55, 1, 2]);
        }
        for bad in [json!({ "1": { "n": "200004" } }), json!({ "110": { "f": "200004" } }), json!({ "110": { "n": "990000" } }), json!({ "59": { "n": "200004" } })] {
            assert!(k.write(KEYMAP, &bad).is_err(), "{bad}");
        }
        assert_eq!(value(&mut k, KEYMAP)["1"], json!({}));
        for a in actions() {
            assert!(parse(&json!(a.value)).is_some(), "{}", a.label);
        }
    }

    #[test]
    fn a_refused_write_is_reported_and_closed() {
        let f = fake(&AK820);
        f.0.borrow_mut().refuse = 0xff;
        let mut k = EVision::new(&f, &AK820).unwrap();
        assert!(k.write(BRIGHTNESS, &json!(1)).is_err());
        assert!(!f.0.borrow().editing);
        // A profile the source does not describe.
        f.0.borrow_mut().config[0] = 1;
        assert!(k.read().is_err() && EVision::new(&f, &AK820).is_err());
        let mut k = EVision::new(&f, &MODELS[4]).unwrap();
        f.0.borrow_mut().refuse = 0;
        k.write(EDGE, &json!(4)).unwrap();
        assert_eq!((value(&mut k, EDGE), f.0.borrow().config[0x41 + at::EDGE]), (json!(4), 4));
    }

    #[test]
    fn what_is_offered_and_only_that() {
        for m in [&AK820, &MODELS[4]] {
            crate::fuzz::contract(&mut EVision::new(&fake(m), m).unwrap(), &[]);
        }
    }
}
