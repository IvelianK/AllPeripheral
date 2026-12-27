// SPDX-FileCopyrightText: 2026 COOL 68 Open Driver App contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the original's MIT license: THIRD_PARTY.md.
//! Dareu COOL 68: keys, actuation, Rapid Trigger, lights and three onboard profiles. Protocol per Cool-68-open-driver
//! (MIT).

use super::{drunkdeer::changes, *};
use crate::usages::MODIFIERS;
use serde_json::Map;
use std::collections::BTreeMap;

const ID: (u16, u16) = (0x372e, 0x1083);
const NAME: &str = "Dareu COOL 68";
const REPORT: u8 = 9;

/// Reading is always the writing command plus 0x80.
mod op {
    pub const INFO: u8 = 2;
    pub const KEYS: u8 = 3;
    pub const SETTING: u8 = 4;
    pub const COLORS: u8 = 6;
    pub const PROFILE: u8 = 0x10;
    pub const TRAVEL: u8 = 0x13;
    pub const RAPID: u8 = 0x19;
    pub const GET: u8 = 0x80;
}

/// Settings of `op::SETTING`.
const LIGHT: u8 = 1;
const TOGGLES: [(&str, &str, u8); 2] = [("dareu_win_lock", "Lock the Windows key", 0x15), ("dareu_mac", "Mac layout", 0x11)];
const RATE_AT: u8 = 0x17;
const RATES: [(u8, &str); 4] = [(0, "1000 Hz"), (6, "2000 Hz"), (5, "4000 Hz"), (4, "8000 Hz")];

/// Bytes of a record, with the two of the key, and how many fit in a packet.
type Shape = (usize, usize);
const FUNCTION: Shape = (6, 9);
const COLOR: Shape = (5, 11);
const DEPTH: Shape = (5, 11);
const RAPID: Shape = (8, 6);

const PROFILES: u8 = 3;
const MAX: f64 = 4.0;
const BRIGHTEST: f64 = 20.0;
const PER_KEY: u8 = 19;
/// Several colors. With it, the keyboard does not take the one that is sent.
const MIX: u8 = 7;

const PROFILE: &str = "dareu_profile";
const KEYMAP: &str = "dareu_keymap";
const TRAVEL: &str = "dareu_travel";
const RATE: &str = "dareu_rate";
const EFFECT: &str = "dareu_effect";
const BRIGHTNESS: &str = "dareu_brightness";
/// Name of each layer.
const LAYERS: [&str; 2] = ["n", "f"];

/// Position of the keys with a usage, as rows: the first position and the usages that follow it.
#[rustfmt::skip]
const ROWS: [(usize, &[u8]); 10] = [
    (1, &[0x29]),
    (15, &[0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a]),
    (28, &[0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31]),
    (42, &[0x39, 0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0x28]),
    (55, &[0xe1, 0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xe5]),
    (67, &[0xe0, 0xe3, 0xe2, 0x2c, 0xe6]),
    (73, &[0xe4, 0x52, 0x51, 0x50, 0x4f]),
    (98, &[0x49, 0x4c]),
    (102, &[0x4b]),
    (103, &[0x4e]),
];

fn effects() -> Vec<Fx> {
    [
        &[fx("off", "Off", 0, 0, 0), fx("static", "Static", 1, 1, 0), fx("keys", "Per key", PER_KEY, 0, KEYS)][..],
        &[fx("neon", "Neon", 3, 0, SPEED), fx("windmill", "Windmill", 15, 0, SPEED), fx("waterfall", "Waterfall", 16, 0, SPEED)],
        &both!("breathing", "Breathing", 2, SPEED),
        &both!("burst", "Burst", 4, SPEED),
        &both!("rain", "Rain", 5, SPEED),
        &both!("wheel", "Wheel", 6, SPEED),
        &both!("ripple", "Reactive ripple", 7, SPEED),
        &both!("starlight", "Starlight", 8, SPEED),
        &both!("trail", "Snow trail", 9, SPEED),
        &both!("flow", "Flow", 10, SPEED),
        &both!("drift", "Drift", 11, SPEED),
        &both!("reactive", "Reactive", 12, SPEED),
        &both!("sine", "Sine wave", 13, SPEED),
        &both!("scan", "Scan", 14, SPEED),
        &both!("blossoms", "Blossoms", 17, SPEED),
        &both!("storm", "Spinning storm", 18, SPEED),
    ]
    .concat()
}

/// It shares its page with keyboards that use VIA, which this one does not answer.
pub fn known(d: &DeviceInfo) -> bool {
    (d.vendor_id(), d.product_id()) == ID && (d.usage_page(), d.usage()) == (0xff60, 0x61)
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    known(d).then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let k = Dareu::new(crate::device::open(api, d).map_err(io)?);
    k.steps()?;
    Ok(vec![Box::new(k)])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    vec![("Dareu".into(), Dareu::new(()).keys.into_iter().map(|k| k.0).collect())]
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    [(ID.0, ID.1, NAME.into(), vec!["profile", "keymap", "travel", "rapid", "light", "keys", "rate"])].into_iter()
}

#[cfg(test)]
pub fn fake(port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Dareu::new(port))
}

/// Text of a function that presses a key: modifiers and key follow.
const COMBO: &str = "0000";

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, code: u32| out.push(Action { group, label, value: text(code) });
    for (l, code) in [("Fn", 0x0d00_0000), ("Lock the Windows key", 0x0700_0001)] {
        add("Special", l.into(), code);
    }
    for u in crate::usages::all() {
        add(u.group, u.label, u.key.checked_sub(MODIFIERS).map_or(u.key.into(), |bit| 0x1_0000 << bit));
    }
    for (u, l) in [
        (0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop"), (0x6f, "Screen brightness up"), (0x70, "Screen brightness down"),
        (0x192, "Calculator"), (0x194, "My computer"), (0x223, "Home page"),
    ] {
        add("Media", l.into(), 0x0200_0000 | u);
    }
    for (l, button) in [("Left click", 1), ("Right click", 2), ("Middle click", 3), ("Back", 4), ("Forward", 5)] {
        add("Mouse", l.into(), 0x0100_0100 | button << 16);
    }
    out
}

/// A key alone has its usage at the end. With modifiers, one byte before. One that is a modifier has no usage.
fn text(code: u32) -> String {
    match code.to_be_bytes() {
        [0, 0, 0, key] => format!("{COMBO}00{key:02x}"),
        [0, mods, 0, 0] if mods.is_power_of_two() => format!("{COMBO}00{:02x}", MODIFIERS + mods.trailing_zeros() as u8),
        [0, mods, key, 0] if mods != 0 && key != 0 => format!("{COMBO}{mods:02x}{key:02x}"),
        [0, a, b, c] => format!("ff{a:02x}{b:02x}{c:02x}"),
        _ => format!("{code:08x}"),
    }
}

/// `None` if it is not something the source knows how to write.
fn parse(s: &str) -> Option<u32> {
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    match n.to_be_bytes() {
        [0, 0, 0, key @ 0xe0..=0xe7] => Some(0x1_0000 << (key - MODIFIERS)),
        [0, 0, 0, 4..=0xa4] => Some(n),
        [0, 0, mods, key @ 4..=0xa4] => Some((mods as u32) << 16 | (key as u32) << 8),
        [1, 1..=5, 1, 0] | [2, 0, 0..=3, _] | [3, 1 | 2 | 4, ..] => Some(n),
        [7, 0, 0, 1 | 4 | 0x12] | [8, 0 | 2 | 3 | 4, 0..=2, 0 | 1] | [0x0d, 0 | 1, 0, 0] => Some(n),
        _ => None,
    }
}

struct Dareu<P: Port> {
    io: P,
    keys: Vec<(Key, usize)>,
    /// Color last sent. After a power cut, the keyboard says it is black though it still shows it.
    color: Option<Rgb>,
}

/// Effect, `MIX`, color, brightness and speed.
type Light = [u8; 7];

impl<P: Port> Dareu<P> {
    fn new(io: P) -> Self {
        let place = |k: &Key| ROWS.iter().find_map(|(first, row)| Some(first + row.iter().position(|u| usages(k.id).contains(u))?));
        let keys = keys::arranged(keys::board(keys::Board::Tkl).into_iter().filter_map(|k| Some((place(&k)?, k))).map(|(at, k)| (k, at)).collect(), None);
        Dareu { io, keys, color: None }
    }

    /// `part`: number of packets and which one this is.
    fn send(&self, command: u8, sub: u8, part: (u8, u8), data: &[u8]) -> Result<Vec<u8>> {
        let mut b = packet(64, &[(0, &[REPORT, command, sub, 0, part.0, part.1, data.len() as u8]), (7, data)]);
        b[63] = !b.iter().fold(0u8, |s, x| s.wrapping_add(*x));
        for _ in 0..2 {
            drain(&self.io)?;
            self.io.write(&b)?;
            for _ in 0..8 {
                let mut r = [0; 65];
                let n = self.io.read(&mut r, 500)?;
                if n == 0 {
                    break;
                }
                if n >= 63 && r[..3] == [REPORT, command, sub] {
                    return Ok(r[7..63].to_vec());
                }
            }
        }
        Err(Error::Offline)
    }

    fn ask(&self, command: u8, sub: u8) -> Result<Vec<u8>> {
        self.send(op::GET | command, sub, (1, 0), &[])
    }

    /// Records of these positions, without the position.
    fn table(&self, command: u8, sub: u8, (size, many): Shape, places: &[usize]) -> Result<BTreeMap<usize, Vec<u8>>> {
        let mut out = BTreeMap::new();
        for part in places.chunks(many) {
            let data: Vec<u8> = part.iter().flat_map(|p| (*p as u16).to_be_bytes()).collect();
            let r = self.send(op::GET | command, sub, (1, 0), &data)?;
            for (p, e) in part.iter().zip(r.chunks_exact(size)) {
                if e[..2] != (*p as u16).to_be_bytes() {
                    return Err(Error::Rejected("unknown response".into()));
                }
                out.insert(*p, e[2..].to_vec());
            }
        }
        Ok(out)
    }

    fn put_table(&self, command: u8, sub: u8, (_, many): Shape, records: &[(usize, Vec<u8>)]) -> Result<()> {
        for part in records.chunks(many) {
            let data: Vec<u8> = part.iter().flat_map(|(p, e)| [&(*p as u16).to_be_bytes()[..], e].concat()).collect();
            self.send(command, sub, (1, 0), &data)?;
        }
        Ok(())
    }

    fn places(&self) -> Vec<usize> {
        self.keys.iter().map(|k| k.1).collect()
    }

    /// Thousandths of a millimeter per count, of Rapid Trigger and of the actuation.
    fn steps(&self) -> Result<(f64, f64)> {
        let rapid = self.ask(op::INFO, 6)?[0];
        let travel = match self.ask(op::INFO, 8)?[0] {
            0 => rapid,
            n => n,
        };
        if [rapid, travel].iter().all(|n| (1..=100).contains(n)) { Ok((rapid.into(), travel.into())) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn light(&self) -> Result<Light> {
        let r = self.ask(op::SETTING, LIGHT)?;
        Ok(std::array::from_fn(|i| r[i]))
    }

    /// The effect that runs. `None` if it is unknown.
    fn running(l: &Light) -> Option<Fx> {
        let list: Vec<Fx> = effects().into_iter().filter(|f| f.code == l[0]).collect();
        list.iter().find(|f| (f.colors == 0) == (l[1] == MIX)).or(list.first().filter(|_| list.len() == 1)).copied()
    }

    fn effect(&self, l: &Light) -> Result<Value> {
        let Some(e) = Self::running(l) else { return Ok(Value::Null) };
        let mut v = json!({ "effect": e.id });
        if e.colors > 0 {
            match (l[2..5] != [0; 3]).then_some([l[2], l[3], l[4]]).or(self.color) {
                Some(c) => v["colors"] = json!([hex(&c)]),
                None => return Ok(Value::Null),
            }
        }
        if e.flags & SPEED != 0 {
            v["speed"] = json!(l[6].min(4) / 2 + 1);
        }
        if e.flags & KEYS != 0 {
            let colors = self.table(op::COLORS, 0, COLOR, &self.places())?;
            v["keys"] = self.keys.iter().map(|(k, p)| (k.id.to_string(), json!(hex(&[colors[p][0], colors[p][1], colors[p][2]])))).collect::<Map<_, _>>().into();
        }
        Ok(v)
    }

    fn put_effect(&mut self, v: &Value) -> Result<()> {
        let Some(e) = effects().into_iter().find(|e| v["effect"] == e.id) else { return invalid("unknown effect") };
        let mut l = self.light()?;
        l[0] = e.code;
        if e.colors > 0 {
            let Some([c]) = v["colors"].as_array().map(|a| &a[..]) else { return invalid("wrong number of colors for this effect") };
            let c = color(c)?;
            l[2..5].copy_from_slice(&c);
            self.color = Some(c);
        }
        if matches!(e.code, 1..PER_KEY) {
            l[1] = if e.colors > 0 { 0 } else { MIX };
        }
        if e.flags & SPEED != 0 {
            l[6] = 2 * (whole(v.get("speed").unwrap_or(&json!(2)), 1, 3)? - 1);
        }
        let mut colors = vec![];
        if e.flags & KEYS != 0 {
            let Some(map) = v["keys"].as_object() else { return invalid("key colors are missing") };
            for (id, c) in map {
                let Some((_, p)) = self.keys.iter().find(|k| k.0.id.to_string() == *id) else { return invalid("unknown key") };
                colors.extend((*p as u16).to_be_bytes().into_iter().chain(color(c)?));
            }
        }
        self.send(op::SETTING, LIGHT, (1, 0), &l)?;
        // Before the effect is on, the keyboard can lose them.
        let parts: Vec<&[u8]> = colors.chunks(COLOR.0 * COLOR.1).collect();
        for (i, part) in (0..).zip(&parts) {
            self.send(op::COLORS, 0, (parts.len() as u8, i), part)?;
        }
        Ok(())
    }

    fn put_brightness(&self, v: &Value) -> Result<()> {
        let level = (number(v, 0.0, 100.0)? / 100.0 * BRIGHTEST).round() as u8;
        let mut l = self.light()?;
        if l[1] != MIX && l[2..5] == [0; 3] && Self::running(&l).is_none_or(|e| e.colors > 0) {
            let Some(c) = self.color else { return invalid("choose an effect first: brightness is sent with it") };
            l[2..5].copy_from_slice(&c);
        }
        l[5] = level;
        self.send(op::SETTING, LIGHT, (1, 0), &l).map(drop)
    }

    fn read_travel(&self) -> Result<Setting> {
        let (rapid, travel) = self.steps()?;
        let depth = self.table(op::TRAVEL, 0, DEPTH, &self.places())?;
        let trigger = self.table(op::RAPID, 0, RAPID, &self.places())?;
        let mm = |e: &[u8], step: f64| (u16::from_be_bytes([e[0], e[1]]) as f64 * step).round() / 1000.0;
        let value: Map<_, _> = self.keys.iter().map(|(k, p)| {
            let r = &trigger[p];
            (k.id.to_string(), json!({ "act": mm(&depth[p], travel), "rt": r[0] != 0, "down": mm(&r[3..], rapid), "up": mm(&r[1..], rapid) }))
        }).collect();
        Ok(Setting { id: TRAVEL, group: "Keys", label: "Actuation and Rapid Trigger".into(), kind: Kind::KeyTravel { keys: self.keys.iter().map(|k| k.0.clone()).collect(), max: MAX }, value: value.into(), help: "" })
    }

    fn put_travel(&self, v: &Value) -> Result<()> {
        let (rapid, travel) = self.steps()?;
        let wanted = changes(&self.keys, v)?;
        let places: Vec<usize> = wanted.iter().map(|w| w.0).collect();
        let mut depth = self.table(op::TRAVEL, 0, DEPTH, &places)?;
        let mut trigger = self.table(op::RAPID, 0, RAPID, &places)?;
        let (old_depth, old_trigger) = (depth.clone(), trigger.clone());
        let counts = |v: &Value, min: f64, step: f64| Ok::<_, Error>(((number(v, min, MAX)? * 1000.0 / step).round() as u16).to_be_bytes());
        for (p, fields) in wanted {
            let (Some(d), Some(t)) = (depth.get_mut(&p), trigger.get_mut(&p)) else { return invalid("unknown key") };
            for (f, v) in fields {
                match f.as_str() {
                    "act" => d[..2].copy_from_slice(&counts(v, 0.1, travel)?),
                    "rt" => t[0] = v.as_bool().ok_or(Error::Invalid("rt must be true or false".into()))?.into(),
                    "up" => t[1..3].copy_from_slice(&counts(v, rapid / 1000.0, rapid)?),
                    "down" => t[3..5].copy_from_slice(&counts(v, rapid / 1000.0, rapid)?),
                    _ => return invalid("unknown field"),
                }
            }
        }
        // The last byte is for the value common to all the keys.
        let changed = |new: BTreeMap<usize, Vec<u8>>, old: BTreeMap<usize, Vec<u8>>, own: usize| {
            new.into_iter().filter(|(p, e)| old[p] != *e).map(|(p, mut e)| {
                e[own] = 0;
                (p, e)
            }).collect::<Vec<_>>()
        };
        self.put_table(op::TRAVEL, 0, DEPTH, &changed(depth, old_depth, 2))?;
        self.put_table(op::RAPID, 0, RAPID, &changed(trigger, old_trigger, 5))
    }

    fn put_keys(&self, v: &Value) -> Result<()> {
        let wanted = changes(&self.keys, v)?;
        if wanted.iter().any(|(_, f)| f.keys().any(|n| !LAYERS.contains(&n.as_str()))) {
            return invalid("unknown layer");
        }
        let mut out = vec![];
        for (layer, name) in (0..).zip(LAYERS) {
            let mine: Vec<(usize, &Value)> = wanted.iter().filter_map(|(p, f)| Some((*p, f.get(name)?))).collect();
            let now = self.table(op::KEYS, layer, FUNCTION, &mine.iter().map(|m| m.0).collect::<Vec<_>>())?;
            let mut records = vec![];
            for (p, v) in mine {
                let old = text(code(&now[&p]));
                if *v == old {
                    continue;
                }
                let Some(want) = v.as_str().and_then(parse) else { return invalid("unknown function") };
                if parse(&old).is_none() {
                    return invalid("that key has a function from another program that could not be restored");
                }
                records.push((p, want.to_be_bytes().to_vec()));
            }
            out.push((layer, records));
        }
        out.iter().try_for_each(|(layer, records)| self.put_table(op::KEYS, *layer, FUNCTION, records))
    }
}

fn code(e: &[u8]) -> u32 {
    e.iter().fold(0, |n, b| n << 8 | *b as u32)
}

impl<P: Port> Driver for Dareu<P> {
    fn id(&self) -> String {
        "dareu-cool-68".into()
    }
    fn name(&self) -> String {
        NAME.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let s = |id, group, label: &str, kind, value| Setting { id, group, label: label.into(), kind, value, help: "" };
        let profile = self.ask(op::PROFILE, 0)?[0];
        if profile >= PROFILES {
            return Err(Error::Rejected("unknown response".into()));
        }
        let options = (0..PROFILES).map(|n| opt(n, format!("Profile {}", n + 1))).collect();
        let mut out = vec![s(PROFILE, "Keyboard memory", "Active onboard profile", Kind::Choice { options }, json!(profile))];
        let list: Vec<Key> = self.keys.iter().map(|k| k.0.clone()).collect();

        let mut value: Map<String, Value> = list.iter().map(|k| (k.id.to_string(), json!({}))).collect();
        for (layer, name) in (0..).zip(LAYERS) {
            let now = self.table(op::KEYS, layer, FUNCTION, &self.places())?;
            for (k, p) in &self.keys {
                value[&k.id.to_string()][name] = json!(text(code(&now[p])));
            }
        }
        out.push(s(KEYMAP, "Keys", "Key assignments", Kind::KeyMap { keys: list.clone(), actions: actions(), layers: vec!["Normal", "With Fn"], combo: COMBO }, value.into()));
        out.push(self.read_travel()?);
        for (id, label, at) in TOGGLES {
            out.push(s(id, "Keys", label, Kind::Toggle, json!(self.ask(op::SETTING, at)?[0] == 1)));
        }

        let l = self.light()?;
        let options = effects().iter().map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, speed: f.flags & SPEED != 0, direction: false, keys: f.flags & KEYS != 0, exact: false }).collect();
        out.push(s(EFFECT, "Lighting", "Effect", Kind::Effect { options, keys: list }, self.effect(&l)?));
        out.push(s(BRIGHTNESS, "Lighting", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 5.0, unit: "%" }, json!(l[5].min(BRIGHTEST as u8) * 5)));

        let rate = self.ask(op::SETTING, RATE_AT)?[0];
        if RATES.iter().any(|r| r.0 == rate) {
            out.push(s(RATE, "Performance", "Polling rate", Kind::Choice { options: RATES.iter().map(|(n, l)| opt(*n, *l)).collect() }, json!(rate)));
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match id {
            PROFILE => self.send(op::PROFILE, 0, (1, 0), &[whole(v, 0, PROFILES - 1)?]).map(drop),
            KEYMAP => self.put_keys(v),
            TRAVEL => self.put_travel(v),
            EFFECT => self.put_effect(v),
            BRIGHTNESS => self.put_brightness(v),
            RATE => {
                let Some(r) = RATES.iter().find(|r| *v == r.0) else { return invalid("unknown polling rate") };
                // It reconnects at once, sometimes without answering.
                let _ = self.send(op::SETTING, RATE_AT, (1, 0), &[r.0]);
                Ok(())
            }
            _ => match TOGGLES.iter().find(|t| t.0 == id) {
                Some(t) => {
                    let Some(on) = v.as_bool() else { return invalid("expected true or false") };
                    self.send(op::SETTING, t.2, (1, 0), &[on.into()]).map(drop)
                }
                None => invalid("unknown setting"),
            },
        }
    }

    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    #[derive(Default)]
    struct State {
        /// By command, layer or setting, and position.
        records: BTreeMap<(u8, u8, usize), Vec<u8>>,
        settings: BTreeMap<u8, Vec<u8>>,
        profile: u8,
        steps: [u8; 2],
        replies: VecDeque<Vec<u8>>,
        writes: Vec<Vec<u8>>,
        lost: usize,
        /// It answers about the next key.
        astray: bool,
    }
    #[derive(Clone)]
    struct Fake(Rc<RefCell<State>>);

    impl Port for Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0], d.iter().fold(0u8, |s, b| s.wrapping_add(*b))), (64, 9, 0xff));
            if s.lost > 0 {
                s.lost -= 1;
                return Ok(());
            }
            let (command, sub, data) = (d[1], d[2], &d[7..7 + d[6] as usize]);
            let set = command & 0x80 == 0;
            if set {
                s.writes.push(d[1..7 + d[6] as usize].to_vec());
            }
            let mut r = vec![0; 56];
            match command & 0x7f {
                op::INFO => r[0] = s.steps[(sub == 8) as usize],
                op::PROFILE => {
                    if set {
                        s.profile = data[0];
                    }
                    r[0] = s.profile;
                }
                op::SETTING => {
                    if set {
                        s.settings.insert(sub, data.to_vec());
                    }
                    let v = s.settings.entry(sub).or_insert(vec![0]);
                    r[..v.len()].copy_from_slice(v);
                }
                c => {
                    let (size, _) = match c {
                        op::KEYS => FUNCTION,
                        op::COLORS => COLOR,
                        op::TRAVEL => DEPTH,
                        op::RAPID => RAPID,
                        _ => panic!("{c:x}"),
                    };
                    for (i, e) in data.chunks(if set { size } else { 2 }).enumerate() {
                        let p = u16::from_be_bytes([e[0], e[1]]) as usize;
                        if set {
                            s.records.insert((c, sub, p), e[2..].to_vec());
                        }
                        r[i * size..][..2].copy_from_slice(&(p as u16 + s.astray as u16).to_be_bytes());
                        r[i * size + 2..][..size - 2].copy_from_slice(s.records.entry((c, sub, p)).or_insert(vec![0; size - 2]));
                    }
                }
            }
            s.replies.push_back(packet(64, &[(0, &[9, 0x98, 1, 0, 1, 0, 6])]));
            s.replies.push_back([&[9, command, sub, 0, 1, 0, 56][..], &r, &[0]].concat());
            Ok(())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            let r = self.0.borrow_mut().replies.pop_front().unwrap_or_default();
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn device() -> (Dareu<Fake>, Fake) {
        let f = Fake(Rc::new(RefCell::new(State { steps: [5, 0], ..Default::default() })));
        let k = Dareu::new(f.clone());
        for (_, p) in &k.keys {
            let s = &mut *f.0.borrow_mut();
            s.records.insert((op::KEYS, 0, *p), vec![0, 0, 0, 4]);
            s.records.insert((op::KEYS, 1, *p), vec![8, 3, 1, 1]);
            s.records.insert((op::TRAVEL, 0, *p), vec![1, 0x2c, 1]);
            s.records.insert((op::RAPID, 0, *p), vec![0, 0, 40, 0, 60, 1]);
        }
        f.0.borrow_mut().settings.insert(LIGHT, vec![2, 0, 1, 2, 3, 10, 4]);
        (k, f)
    }

    fn value(k: &mut Dareu<Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn places_and_settings() {
        let (mut k, f) = device();
        assert_eq!(k.keys.len(), 67);
        let at = |label: &str| k.keys.iter().find(|x| x.0.label == label).unwrap().1;
        assert_eq!([at("Esc"), at("Q"), at("A"), at("M")], [1, 29, 43, 62]);
        assert!(k.read().unwrap()[0].id == PROFILE && k.reloads(PROFILE));
        k.write(PROFILE, &json!(2)).unwrap();
        k.write(RATE, &json!(4)).unwrap();
        k.write("dareu_mac", &json!(true)).unwrap();
        assert_eq!((value(&mut k, PROFILE), value(&mut k, RATE), value(&mut k, "dareu_mac"), value(&mut k, "dareu_win_lock")), (json!(2), json!(4), json!(true), json!(false)));
        assert_eq!(f.0.borrow().writes, [[0x10, 0, 0, 1, 0, 1, 2], [4, 0x17, 0, 1, 0, 1, 4], [4, 0x11, 0, 1, 0, 1, 1]]);
        assert!(k.write(PROFILE, &json!(3)).is_err() && k.write(RATE, &json!(1)).is_err());
        f.0.borrow_mut().lost = 1;
        k.write(PROFILE, &json!(0)).unwrap();
        f.0.borrow_mut().lost = 2;
        assert!(matches!(k.write(PROFILE, &json!(0)), Err(Error::Offline)));
        f.0.borrow_mut().steps = [0, 0];
        assert!(k.steps().is_err());
    }

    #[test]
    fn functions_of_the_keys() {
        let (mut k, f) = device();
        assert_eq!(value(&mut k, KEYMAP)["17"], json!({ "n": "00000004", "f": "08030101" }));
        k.write(KEYMAP, &json!({ "17": { "n": "00000106", "f": "000000e1" } })).unwrap();
        assert_eq!(f.0.borrow().writes, [[3, 0, 0, 1, 0, 6, 0, 29, 0, 1, 6, 0], [3, 1, 0, 1, 0, 6, 0, 29, 0, 2, 0, 0]]);
        assert_eq!(value(&mut k, KEYMAP)["17"], json!({ "n": "00000106", "f": "000000e1" }));
        // What was there can be put back.
        k.write(KEYMAP, &json!({ "17": { "n": "00000004", "f": "08030101" } })).unwrap();
        for bad in ["00000000", "000001e0", "0d020000", "ff010203", "07000002", ""] {
            assert!(matches!(k.write(KEYMAP, &json!({ "17": { "n": bad } })), Err(Error::Invalid(_))), "{bad}");
        }
        f.0.borrow_mut().records.insert((op::KEYS, 0, 29), vec![0x0a, 0, 0, 0]);
        assert!(k.write(KEYMAP, &json!({ "17": { "n": "00000004" } })).is_err());
        for a in actions() {
            assert_eq!(text(parse(&a.value).unwrap()), a.value, "{}", a.label);
        }
    }

    #[test]
    fn travel() {
        let (mut k, f) = device();
        assert_eq!(value(&mut k, TRAVEL)["17"], json!({ "act": 1.5, "rt": false, "down": 0.3, "up": 0.2 }));
        k.write(TRAVEL, &json!({ "17": { "act": 4.0, "rt": false }, "31": { "rt": true, "down": 0.005, "up": 0.5 } })).unwrap();
        assert_eq!(f.0.borrow().writes, [vec![0x13, 0, 0, 1, 0, 5, 0, 29, 3, 0x20, 0], vec![0x19, 0, 0, 1, 0, 8, 0, 43, 1, 0, 100, 0, 1, 0]]);
        for bad in [json!({ "17": { "act": 4.1 } }), json!({ "17": { "down": 0.0 } }), json!({ "17": { "rel": 1.0 } }), json!({ "17": { "rt": 1 } }), json!({ "112": {} })] {
            assert!(matches!(k.write(TRAVEL, &bad), Err(Error::Invalid(_))), "{bad}");
        }
        f.0.borrow_mut().astray = true;
        assert!(matches!(k.write(TRAVEL, &json!({ "17": { "act": 1.0 } })), Err(Error::Rejected(_))));
    }

    #[test]
    fn mouse_buttons() {
        let codes: Vec<_> = actions().into_iter().filter(|a| a.group == "Mouse").map(|a| (a.label, a.value)).collect();
        let expected = [("Left click", "01010100"), ("Right click", "01020100"), ("Middle click", "01030100"), ("Back", "01040100"), ("Forward", "01050100")];
        assert_eq!(codes, expected.map(|(l, v)| (l.to_string(), v.to_string())));
        assert!(actions().iter().all(|a| parse(&a.value).is_some()));
    }

    #[test]
    fn lights() {
        let (mut k, f) = device();
        assert_eq!(value(&mut k, EFFECT), json!({ "effect": "breathing-color", "colors": ["#010203"], "speed": 3 }));
        k.write(EFFECT, &json!({ "effect": "sine", "speed": 1 })).unwrap();
        assert_eq!(f.0.borrow().settings[&LIGHT], [13, 7, 1, 2, 3, 10, 0]);
        // Black: the keyboard lost power, though its color is another.
        f.0.borrow_mut().settings.insert(LIGHT, vec![1, 0, 0, 0, 0, 10, 0]);
        assert!(value(&mut k, EFFECT).is_null() && k.write(BRIGHTNESS, &json!(50)).is_err());
        k.write(EFFECT, &json!({ "effect": "static", "colors": ["#040506"] })).unwrap();
        f.0.borrow_mut().settings.insert(LIGHT, vec![1, 0, 0, 0, 0, 10, 0]);
        k.write(BRIGHTNESS, &json!(100)).unwrap();
        assert_eq!(f.0.borrow().settings[&LIGHT], [1, 0, 4, 5, 6, 20, 0]);
        f.0.borrow_mut().writes.clear();
        let all: Map<_, _> = k.keys.iter().map(|(k, _)| (k.id.to_string(), json!("#070809"))).collect();
        k.write(EFFECT, &json!({ "effect": "keys", "keys": all })).unwrap();
        let s = f.0.borrow();
        assert_eq!((s.writes.len(), &s.writes[0][..2], &s.writes[1][..6], &s.writes[7][..6]), (8, &[4, 1][..], &[6, 0, 0, 7, 0, 55][..], &[6, 0, 0, 7, 6, 5][..]));
        drop(s);
        assert_eq!(value(&mut k, EFFECT)["keys"], Value::Object(all));
        assert!(k.write(EFFECT, &json!({ "effect": "keys", "keys": { "112": "#000000" } })).is_err() && k.write(EFFECT, &json!({ "effect": "static" })).is_err());
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut device().0, &[]);
    }
}
