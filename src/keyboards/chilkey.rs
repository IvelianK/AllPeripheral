// SPDX-FileCopyrightText: 2026 Tamer Barış Ekin
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the original's MIT license: THIRD_PARTY.md.
//! Chilkey Slice75 HE: keys, actuation, Rapid Trigger, lights and four onboard profiles. Protocol per slice75he-native
//! (MIT).

use super::{drunkdeer::changes, *};
use serde_json::Map;
use std::collections::BTreeMap;

const ID: (u16, u16) = (0x1ca3, 0x0701);
const NAME: &str = "Chilkey Slice75 HE";
/// Other brands with the same identifiers, which the maker's program refuses.
const OTHERS: [&str; 7] = ["Gaming Keyboard Pro", "Epomaker MagForce 68", "Epomaker MagForce 75", "Epomaker MagForce 33", "GATERON GT60", "GATERON GT60 Pro", "Zynoo75"];

mod op {
    pub const ORDER: u8 = 0;
    pub const SYNC: u8 = 1;
    pub const LIGHT: u8 = 0x18;
    pub const KEY: u8 = 0x23;
    pub const GLOBAL: u8 = 0x29;
    pub const COLORS: u8 = 0x2a;
    pub const MATRIX: u8 = 0x2b;
}

mod order {
    pub const VERSION: u8 = 1;
    pub const TRAVEL: u8 = 37;
    pub const RATE: u8 = 80;
    pub const PROFILE: u8 = 112;
}

/// Data of a key. The first four are its functions, by layer.
mod field {
    pub const ACT: u8 = 4;
    pub const MODE: u8 = 8;
    pub const PRESS: u8 = 20;
    pub const RELEASE: u8 = 21;
}
/// How a key reads its depth, in the high half of its mode. The low half is its advanced function.
const COMMON: u16 = 0;
const OWN: u16 = 1;
const RAPID: u16 = 2;
/// None, and the two that pair it with another key. The rest have depths of their own.
const PLAIN: [u16; 3] = [0, 8, 9];

/// Records or colors in a packet.
const MANY: usize = 14;
const PROFILES: u8 = 4;
const RATES: [&str; 7] = ["8000 Hz", "4000 Hz", "2000 Hz", "1000 Hz", "500 Hz", "250 Hz", "125 Hz"];

const PROFILE: &str = "ck_profile";
const KEYMAPS: [(&str, &str, [&str; 2]); 2] = [("ck_keymap", "Key assignments", ["Normal", "With Fn"]), ("ck_keymap_2", "Key assignments: Fn2 and Fn3", ["With Fn2", "With Fn3"])];
const TRAVEL: &str = "ck_travel";
const RATE: &str = "ck_rate";
const EFFECT: &str = "ck_effect";
const BRIGHTNESS: &str = "ck_brightness";
const SLEEP: &str = "ck_sleep";

const STATIC: u8 = 0;
const PER_KEY: u8 = 21;
const OFF: &str = "off";
const fn moving(id: &'static str, label: &'static str, code: u8) -> Fx {
    fx(id, label, code, 0, SPEED | DIR)
}
const EFFECTS: [Fx; 23] = [
    fx(OFF, "Off", 0xff, 0, 0),
    fx("static", "Static", STATIC, 1, 0),
    fx("keys", "Per key", PER_KEY, 0, KEYS),
    moving("ripple", "Ripple", 1),
    moving("tide", "Tide", 2),
    moving("gentle", "Gentle ripple", 3),
    moving("storm", "Spinning storm", 4),
    moving("lucky", "Lucky rainbow", 5),
    moving("shining", "Shining rainbow", 6),
    moving("sparkle", "Sparkle", 7),
    moving("pane", "Moving pane", 8),
    moving("waveform", "Waveform", 9),
    moving("shadows", "Shifting shadows", 10),
    moving("sine", "Sine wave", 11),
    moving("clouds", "Flowing clouds", 12),
    moving("blossoms", "Blossoms", 13),
    moving("mosaic", "Color mosaic", 14),
    moving("rain", "Rain", 15),
    moving("ceaseless", "Ceaseless motion", 16),
    moving("trail", "Snow trail", 17),
    moving("plum", "Snow plum", 18),
    moving("laser", "Laser", 19),
    moving("water", "Water ripple", 20),
];

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let ours = (d.vendor_id(), d.product_id()) == ID && (d.usage_page(), d.usage()) == (0xffa0, 1) && !OTHERS.contains(&d.product_string().unwrap_or_default().trim());
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let k = Chilkey { io: crate::device::open(api, d).map_err(io)?, resting: BTreeMap::new() };
    k.check()?;
    Ok(vec![Box::new(k)])
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    [(ID.0, ID.1, NAME.into(), vec!["profile", "keymap", "travel", "rapid", "light", "keys", "rate"])].into_iter()
}

#[cfg(test)]
pub fn fake(port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Chilkey { io: port, resting: BTreeMap::new() })
}

/// Text of a function that presses a key: modifiers and key follow, though this keyboard takes no modifiers.
const COMBO: &str = "0000";
const DEFAULT: u16 = 0;

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, code: u16| out.push(Action { group, label, value: text(code) });
    for (l, code) in [("Default", DEFAULT), ("Fn", 0xf001), ("Fn2", 0xf002), ("Fn3", 0xf003)] {
        add("Special", l.into(), code);
    }
    for u in crate::usages::all() {
        add(u.group, u.label, u.key.into());
    }
    for (u, l) in [
        (0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop"), (0x6f, "Screen brightness up"), (0x70, "Screen brightness down"),
        (0x192, "Calculator"), (0x194, "My computer"), (0x223, "Home page"),
    ] {
        add("Media", l.into(), 0x1000 | u);
    }
    for (l, code) in [("Left click", 0x7301), ("Right click", 0x7302), ("Middle click", 0x7303), ("Scroll up", 0x7308), ("Scroll down", 0x7309)] {
        add("Mouse", l.into(), code);
    }
    out
}

fn text(code: u16) -> String {
    if (4..0x100).contains(&code) { format!("{COMBO}{code:04x}") } else { format!("ffff{code:04x}") }
}

/// Setting, layer (`n` or `f`) and field of a function.
fn layers() -> impl Iterator<Item = (&'static str, &'static str, u8)> {
    KEYMAPS.iter().zip([0, 2]).flat_map(|(m, first)| [(m.0, "n", first), (m.0, "f", first + 1)])
}

struct Chilkey<P: Port> {
    io: P,
    /// Rapid Trigger distances set while it is off, by key.
    resting: BTreeMap<usize, [f64; 2]>,
}

/// A field of a key, with its value.
type Record = (u8, u8, u16);

struct Limits {
    /// Micrometers per step.
    step: u16,
    max: f64,
}

impl<P: Port> Chilkey<P> {
    fn send(&self, command: u8, data: &[u8]) -> Result<()> {
        let mut b = packet(65, &[(1, &[0x5c, data.len() as u8, command]), (5, data)]);
        if command == op::COLORS {
            b[5 + data.len()..].fill(0xff);
        }
        let last = data.last().copied().unwrap_or(0);
        b[4] = [0x35, b[1], b[2], b[3], last].iter().fold(0, |s: u8, x| s.wrapping_add(*x));
        self.io.write(&b)?;
        self.io.pause(2);
        Ok(())
    }

    /// The data of the reply that meets a condition.
    fn ask(&self, command: u8, data: &[u8], fits: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
        for _ in 0..3 {
            drain(&self.io)?;
            self.send(command, data)?;
            for _ in 0..8 {
                let mut b = [0; 65];
                let n = self.io.read(&mut b, 300)?;
                if n == 0 {
                    break;
                }
                if n >= 64 && (b[0], b[2]) == (0x5c, command | 0x80) && fits(&b[4..64]) {
                    return Ok(b[4..64].to_vec());
                }
            }
        }
        Err(Error::Offline)
    }

    fn order(&self, order: u8, param: Option<u8>) -> Result<Vec<u8>> {
        let data = [&[order][..], param.as_slice(), &[0xff, 0xff]].concat();
        self.ask(op::ORDER, &data, |r| r[1] == order)
    }

    fn check(&self) -> Result<()> {
        // In its loader it only takes firmware.
        if self.ask(op::SYNC, &[1, 2, 3, 4, 0xff, 0xff], |_| true)?[7] == 0xff {
            return Err(Error::Rejected("unknown response".into()));
        }
        if self.order(order::VERSION, None)?[3] & 0x0f != 1 { Err(Error::Rejected("unknown firmware version".into())) } else { Ok(()) }
    }

    fn profile(&self) -> Result<u8> {
        let p = self.order(order::PROFILE, Some(PROFILES))?[2];
        if p < PROFILES { Ok(p) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn limits(&self) -> Result<Limits> {
        let r = self.order(order::TRAVEL, None)?;
        let max = u16::from_le_bytes([r[5], r[6]]);
        // The source takes these when the keyboard gives none.
        let l = Limits { step: if r[2] == 0 { 10 } else { r[2].into() }, max: if max == 0 { 4.0 } else { max as f64 / 1000.0 } };
        if (1.0..=10.0).contains(&l.max) { Ok(l) } else { Err(Error::Rejected("unknown response".into())) }
    }

    /// Its keys go by the usage they have from the factory.
    fn keys(&self) -> Result<Vec<(Key, usize)>> {
        let mut all = vec![];
        for row in [0, 2, 4] {
            let r = self.ask(op::MATRIX, &[0, row, row + 1], |r| (r[1], r[23]) == (row, row + 1))?;
            all.extend(r[2..23].iter().chain(&r[24..45]).copied());
        }
        let keys: Vec<_> = keys::all().into_iter().filter_map(|k| Some((usages(k.id).iter().find(|u| **u != 0 && all.contains(u)).copied()? as usize, k))).map(|(u, k)| (k, u)).collect();
        if keys.is_empty() {
            return Err(Error::Rejected("unknown response".into()));
        }
        // Their numbers say nothing of their places, but the rows of the matrix do.
        let slots: Vec<(u8, usize)> = keys.iter().filter_map(|(k, u)| Some((k.id, all.iter().position(|a| *a as usize == *u)?))).collect();
        let (mut placed, usages): (Vec<Key>, Vec<usize>) = keys.into_iter().unzip();
        keys::arrange(&mut placed, slots, None);
        Ok(placed.into_iter().zip(usages).collect())
    }

    fn fields(&self, keys: &[usize], field: u8) -> Result<BTreeMap<usize, u16>> {
        let mut out = BTreeMap::new();
        for part in keys.chunks(MANY) {
            let mut data = vec![0];
            data.extend(part.iter().flat_map(|k| [*k as u8, field, 0, 0]));
            data.resize(1 + 4 * MANY, 0xff);
            let mine = |r: &[u8]| r[0] == 0 && part.iter().enumerate().all(|(i, k)| r[1 + 4 * i..][..2] == [*k as u8, field]);
            let r = self.ask(op::KEY, &data, mine)?;
            out.extend(part.iter().enumerate().map(|(i, k)| (*k, u16::from_le_bytes([r[3 + 4 * i], r[4 + 4 * i]]))));
        }
        Ok(out)
    }

    fn put(&self, records: &[Record]) -> Result<()> {
        for part in records.chunks(MANY) {
            let mut data = vec![1];
            data.extend(part.iter().flat_map(|(k, f, v)| [*k, *f, *v as u8, (*v >> 8) as u8]));
            data.resize(1 + 4 * MANY, 0);
            self.send(op::KEY, &data)?;
        }
        Ok(())
    }

    fn colors(&self, keys: &[usize]) -> Result<BTreeMap<usize, Rgb>> {
        let mut out = BTreeMap::new();
        for part in keys.chunks(MANY) {
            let mut data = vec![0];
            data.extend(part.iter().flat_map(|k| [*k as u8, 0, 0, 0]));
            let r = self.ask(op::COLORS, &data, |r| r[0] == 0 && part.iter().enumerate().all(|(i, k)| r[1 + 4 * i] == *k as u8))?;
            out.extend(part.iter().enumerate().map(|(i, k)| (*k, [r[2 + 4 * i], r[3 + 4 * i], r[4 + 4 * i]])));
        }
        Ok(out)
    }

    /// Seven colors from byte 5 as blue, green, red and 255, and from 37 what is on, brightness, effect, speed, minutes
    /// until they go off and which color is the static one.
    fn light(&self) -> Result<Vec<u8>> {
        let mut l = self.ask(op::LIGHT, &light_request(), |r| r[0] == 0)?;
        l.truncate(43);
        Ok(l)
    }

    fn put_light(&self, l: &[u8]) -> Result<()> {
        let mut data = light_request();
        data[0] = 1;
        data[5..33].copy_from_slice(&l[5..33]);
        data[8..33].iter_mut().step_by(4).for_each(|b| *b = 0xff);
        data[37..].copy_from_slice(&l[37..]);
        self.send(op::LIGHT, &data)?;
        self.io.pause(5);
        Ok(())
    }

    fn effect(&self, l: &[u8], keys: &[(Key, usize)]) -> Result<Value> {
        let code = if l[37] & 1 == 0 { 0xff } else { l[39] };
        let Some(e) = EFFECTS.iter().find(|e| e.code == code) else { return Ok(Value::Null) };
        let mut v = json!({ "effect": e.id });
        if e.flags & KEYS != 0 {
            let colors = self.colors(&places(keys))?;
            v["keys"] = keys.iter().map(|(k, u)| (k.id.to_string(), json!(hex(&colors[u])))).collect::<Map<_, _>>().into();
        }
        if e.colors > 0 {
            // The eighth is a gradient.
            let Some(at) = slot(l) else { return Ok(Value::Null) };
            v["colors"] = json!([hex(&[l[at + 2], l[at + 1], l[at]])]);
        }
        if e.flags & SPEED != 0 {
            v["speed"] = json!(l[40].min(4) / 2 + 1);
            v["direction"] = json!((l[37] >> 1 & 1) + 1);
        }
        Ok(v)
    }

    fn put_effect(&self, v: &Value) -> Result<()> {
        let Some(e) = EFFECTS.iter().find(|e| v["effect"] == e.id) else { return invalid("unknown effect") };
        let mut l = self.light()?;
        if e.id == OFF {
            l[37] &= !1;
            return self.put_light(&l);
        }
        if e.flags & KEYS != 0 {
            let keys = self.keys()?;
            let Some(map) = v["keys"].as_object() else { return invalid("key colors are missing") };
            let mut want = vec![];
            for (id, c) in map {
                let Some((_, u)) = keys.iter().find(|k| k.0.id.to_string() == *id) else { return invalid("unknown key") };
                want.push((*u, color(c)?));
            }
            let now = self.colors(&places(&keys))?;
            want.retain(|(u, c)| now[u] != *c);
            for part in want.chunks(MANY) {
                let mut data = vec![1];
                data.extend(part.iter().flat_map(|(u, [r, g, b])| [*u as u8, *r, *g, *b]));
                self.send(op::COLORS, &data)?;
            }
        }
        if e.colors > 0 {
            let Some([c]) = v["colors"].as_array().map(|a| &a[..]) else { return invalid("wrong number of colors for this effect") };
            let [r, g, b] = color(c)?;
            let at = slot(&l).unwrap_or_else(|| {
                l[42] = 0;
                5
            });
            l[at..at + 3].copy_from_slice(&[b, g, r]);
        }
        if e.flags & SPEED != 0 {
            l[40] = 2 * (whole(v.get("speed").unwrap_or(&json!(2)), 1, 3)? - 1);
            l[37] = l[37] & !2 | (whole(v.get("direction").unwrap_or(&json!(1)), 1, 2)? - 1) << 1;
        }
        l[37] |= 1;
        l[39] = e.code;
        self.put_light(&l)
    }

    /// By key: mode, actuation and the two distances of Rapid Trigger, in micrometers. Only of the keys whose depth can
    /// be changed.
    fn depths(&self, keys: &[(Key, usize)]) -> Result<BTreeMap<usize, [u16; 4]>> {
        let all = places(keys);
        let r = self.ask(op::GLOBAL, &[0; 15], |r| r[0] == 0)?;
        let common = u16::from_le_bytes([r[3], r[4]]);
        let [modes, act, press, release] = [field::MODE, field::ACT, field::PRESS, field::RELEASE].map(|f| self.fields(&all, f));
        let (modes, act, press, release) = (modes?, act?, press?, release?);
        // Never set: what the other sources start with.
        let set = |v: u16, start| if v < 100 { start } else { v };
        let known = |m: &u16| PLAIN.contains(&(m & 0x0f)) && m >> 4 <= RAPID;
        Ok(modes.iter().filter(|(_, m)| known(m)).map(|(k, m)| (*k, [*m, if m >> 4 == COMMON { common } else { act[k] }, set(press[k], 300), set(release[k], 200)])).collect())
    }

    fn read_travel(&self, keys: &[(Key, usize)]) -> Result<Setting> {
        let limits = self.limits()?;
        let depths = self.depths(keys)?;
        let mut value = Map::new();
        for (k, u) in keys {
            if let Some([mode, act, press, release]) = depths.get(u) {
                let [down, up] = self.resting.get(u).copied().filter(|_| mode >> 4 != RAPID).unwrap_or([mm(*press), mm(*release)]);
                value.insert(k.id.to_string(), json!({ "act": mm(*act), "rt": mode >> 4 == RAPID, "down": down, "up": up }));
            }
        }
        let sensors = keys.iter().filter(|k| depths.contains_key(&k.1)).map(|k| k.0.clone()).collect();
        Ok(Setting { id: TRAVEL, group: "Keys", label: "Actuation and Rapid Trigger".into(), kind: Kind::KeyTravel { keys: sensors, max: limits.max }, value: value.into(), help: "" })
    }

    fn put_travel(&mut self, v: &Value) -> Result<()> {
        let limits = self.limits()?;
        let keys = self.keys()?;
        let wanted = changes(&keys, v)?;
        let depths = self.depths(&keys)?;
        let mut resting = self.resting.clone();
        let mut out = vec![];
        for (u, fields) in wanted {
            let Some(old) = depths.get(&u) else { return invalid("unknown key") };
            let mut new = *old;
            let mut on = old[0] >> 4 == RAPID;
            for (f, v) in fields {
                let at = match f.as_str() {
                    "act" => 1,
                    "down" => 2,
                    "up" => 3,
                    "rt" => {
                        on = v.as_bool().ok_or(Error::Invalid("rt must be true or false".into()))?;
                        continue;
                    }
                    _ => return invalid("unknown field"),
                };
                // Up to the keyboard's step.
                let step = limits.step as f64;
                new[at] = ((number(v, 0.1, limits.max)? * 1000.0 / step).round() * step) as u16;
            }
            let how = if on { RAPID } else if new[1] == old[1] && old[0] >> 4 == COMMON { COMMON } else { OWN };
            new[0] = how << 4 | old[0] & 0x0f;
            if on {
                resting.remove(&u);
            } else {
                // The keyboard takes these two only with Rapid Trigger.
                resting.insert(u, [mm(new[2]), mm(new[3])]);
            }
            let k = u as u8;
            if new[..2] != old[..2] {
                out.extend([(k, field::MODE, new[0]), (k, field::ACT, new[1])]);
            }
            if on && new != *old {
                out.extend([(k, field::PRESS, new[2]), (k, field::RELEASE, new[3])]);
            }
        }
        self.put(&out)?;
        self.resting = resting;
        Ok(())
    }

    fn put_keys(&self, id: &str, v: &Value) -> Result<()> {
        let keys = self.keys()?;
        let known: BTreeMap<String, u16> = actions().into_iter().filter_map(|a| Some((a.value.clone(), u16::from_str_radix(&a.value[4..], 16).ok()?))).collect();
        let mut out = vec![];
        for (u, functions) in changes(&keys, v)? {
            for (layer, v) in functions {
                let Some((.., field)) = layers().find(|l| (l.0, l.1) == (id, layer)) else { return invalid("unknown layer") };
                let now = self.fields(&[u], field)?[&u];
                let Some(want) = v.as_str() else { return invalid("unknown function") };
                if want == text(now) {
                    continue;
                }
                let Some(code) = known.get(want) else {
                    return invalid(if want.starts_with(COMBO) { "this keyboard does not accept modifiers along with a key" } else { "unknown function" });
                };
                if !known.contains_key(&text(now)) {
                    return invalid("that key has a function from another program that could not be restored");
                }
                out.push((u as u8, field, *code));
            }
        }
        self.put(&out)
    }
}

fn light_request() -> Vec<u8> {
    let mut data = vec![0; 43];
    data[5..33].fill(0xff);
    data
}

/// Where the static color is.
fn slot(l: &[u8]) -> Option<usize> {
    (l[42] < 7).then(|| 5 + 4 * l[42] as usize)
}

fn places(keys: &[(Key, usize)]) -> Vec<usize> {
    keys.iter().map(|k| k.1).collect()
}

fn mm(micrometers: u16) -> f64 {
    micrometers as f64 / 1000.0
}

impl<P: Port> Driver for Chilkey<P> {
    fn id(&self) -> String {
        "chilkey-slice75-he".into()
    }
    fn name(&self) -> String {
        NAME.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let s = |id, group, label: &str, kind, value, help| Setting { id, group, label: label.into(), kind, value, help };
        let options = (0..PROFILES).map(|n| opt(n, format!("Profile {}", n + 1))).collect();
        let mut out = vec![s(PROFILE, "Keyboard memory", "Active onboard profile", Kind::Choice { options }, json!(self.profile()?), "")];
        let keys = self.keys()?;
        let list: Vec<Key> = keys.iter().map(|k| k.0.clone()).collect();
        for (id, label, names) in KEYMAPS {
            let mut value: Map<String, Value> = list.iter().map(|k| (k.id.to_string(), json!({}))).collect();
            for (_, layer, field) in layers().filter(|l| l.0 == id) {
                let codes = self.fields(&places(&keys), field)?;
                for (k, u) in &keys {
                    value[&k.id.to_string()][layer] = json!(text(codes[u]));
                }
            }
            out.push(s(id, "Keys", label, Kind::KeyMap { keys: list.clone(), actions: actions(), layers: names.to_vec(), combo: COMBO }, value.into(), ""));
        }
        out.push(self.read_travel(&keys)?);

        let l = self.light()?;
        let options = EFFECTS.iter().map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, speed: f.flags & SPEED != 0, direction: f.flags & DIR != 0, keys: f.flags & KEYS != 0, exact: false }).collect();
        out.push(s(EFFECT, "Lighting", "Effect", Kind::Effect { options, keys: list }, self.effect(&l, &keys)?, ""));
        out.push(s(BRIGHTNESS, "Lighting", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 25.0, unit: "%" }, json!(l[38].min(4) * 25), ""));
        out.push(s(SLEEP, "Lighting", "Turn off the lights when idle after", Kind::Range { min: 0.0, max: 255.0, step: 1.0, unit: "min" }, json!(l[41]), "With 0 they never turn off."));

        let rate = self.order(order::RATE, Some(RATES.len() as u8))?[2];
        if (rate as usize) < RATES.len() {
            out.push(s(RATE, "Performance", "Polling rate", Kind::Choice { options: (0u8..).zip(RATES).map(|(n, l)| opt(n, l)).collect() }, json!(rate), ""));
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match id {
            PROFILE => {
                self.send(op::ORDER, &[order::PROFILE, whole(v, 0, PROFILES - 1)?, 0xff, 0xff])?;
                self.io.pause(300);
                self.resting.clear();
                Ok(())
            }
            RATE => self.send(op::ORDER, &[order::RATE, whole(v, 0, RATES.len() as u8 - 1)?, 0xff, 0xff]),
            TRAVEL => self.put_travel(v),
            EFFECT => self.put_effect(v),
            BRIGHTNESS | SLEEP => {
                let (at, value) = if id == SLEEP { (41, whole(v, 0, 255)?) } else { (38, (number(v, 0.0, 100.0)? / 25.0).round() as u8) };
                let mut l = self.light()?;
                l[at] = value;
                self.put_light(&l)
            }
            _ if KEYMAPS.iter().any(|m| m.0 == id) => self.put_keys(id, v),
            _ => invalid("unknown setting"),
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

    struct State {
        matrix: [[u8; 21]; 6],
        fields: BTreeMap<(u8, u8), u16>,
        colors: BTreeMap<u8, Rgb>,
        light: Vec<u8>,
        orders: BTreeMap<u8, Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
        writes: Vec<Vec<u8>>,
        loader: bool,
    }
    #[derive(Clone)]
    struct Fake(Rc<RefCell<State>>);

    impl Port for Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            let len = d[2] as usize;
            assert_eq!((d.len(), d[0], d[1], d[4]), (65, 0, 0x5c, [0x35, 0x5c, d[2], d[3], d[4 + len]].iter().fold(0, |s: u8, b| s.wrapping_add(*b))));
            let (command, a) = (d[3], &d[5..5 + len]);
            let mut r = vec![0; 60];
            match command {
                op::SYNC => r[7] = if s.loader { 0xff } else { 1 },
                op::ORDER => {
                    if a.len() == 4 && a[1] < if a[0] == order::RATE { 7 } else { 4 } {
                        s.orders.insert(a[0], vec![a[1]]);
                        s.writes.push(a.to_vec());
                    }
                    r[1] = a[0];
                    let v = &s.orders[&a[0]];
                    r[2..2 + v.len()].copy_from_slice(v);
                }
                op::MATRIX => {
                    for (i, row) in [a[1], a[2]].into_iter().enumerate() {
                        r[1 + 22 * i] = row;
                        r[2 + 22 * i..][..21].copy_from_slice(&s.matrix[row as usize]);
                    }
                }
                op::GLOBAL => r[3..5].copy_from_slice(&2000u16.to_le_bytes()),
                op::KEY => {
                    assert_eq!(len, 57);
                    r[..57].copy_from_slice(a);
                    for c in r[1..57].chunks_mut(4).filter(|c| c[0] != 0 && c[0] != 0xff) {
                        let v = s.fields.entry((c[0], c[1])).or_insert(0);
                        if a[0] == 1 {
                            *v = u16::from_le_bytes([c[2], c[3]]);
                        }
                        c[2..].copy_from_slice(&v.to_le_bytes());
                    }
                }
                op::COLORS => {
                    r[..len].copy_from_slice(a);
                    for c in r[1..len].chunks_mut(4) {
                        let v = s.colors.entry(c[0]).or_insert([0; 3]);
                        if a[0] == 1 {
                            *v = [c[1], c[2], c[3]];
                        }
                        c[1..].copy_from_slice(v);
                    }
                }
                op::LIGHT => {
                    assert_eq!(len, 43);
                    if a[0] == 1 {
                        s.light = a.to_vec();
                    }
                    r[..43].copy_from_slice(&s.light);
                    r[0] = a[0];
                }
                _ => panic!("{command:x}"),
            }
            if a[0] == 1 && matches!(command, op::KEY | op::COLORS | op::LIGHT) {
                s.writes.push([&[command][..], a].concat());
            }
            if command == op::KEY {
                // A late reply, about another key.
                s.replies.push_back([&[0x5c, 60, command | 0x80, 0, 0, a[1] ^ 0x80, a[2]][..], &[0xee; 58]].concat());
            }
            s.replies.push_back([&[0x5c, 60, command | 0x80, 0][..], &r].concat());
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

    /// Escape, Q, A and 25 more letters and numbers.
    fn device() -> (Chilkey<Fake>, Fake) {
        let mut matrix = [[0; 21]; 6];
        matrix[0][0] = 0x29;
        matrix[5][20] = 0x2c;
        matrix[2][..20].copy_from_slice(&(4..24).collect::<Vec<u8>>());
        let fields = (4..0x30).flat_map(|k: u8| [((k, 0), k as u16), ((k, field::ACT), 1500)]).collect();
        let mut light = light_request();
        light[5..9].copy_from_slice(&[3, 2, 1, 0xff]);
        light[37..].copy_from_slice(&[0x11, 3, 0, 3, 5, 0]);
        let orders = BTreeMap::from([(order::VERSION, vec![7, 1]), (order::TRAVEL, vec![5, 0, 0, 0xac, 0x0d]), (order::RATE, vec![3]), (order::PROFILE, vec![2])]);
        let f = Fake(Rc::new(RefCell::new(State { matrix, fields, colors: BTreeMap::new(), light, orders, replies: VecDeque::new(), writes: vec![], loader: false })));
        (Chilkey { io: f.clone(), resting: BTreeMap::new() }, f)
    }

    fn value(k: &mut Chilkey<Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn what_it_is() {
        let (mut k, f) = device();
        k.check().unwrap();
        assert_eq!((value(&mut k, PROFILE), value(&mut k, RATE), value(&mut k, SLEEP), value(&mut k, BRIGHTNESS)), (json!(2), json!(3), json!(5), json!(75)));
        assert!(k.read().unwrap()[0].id == PROFILE && k.reloads(PROFILE));
        k.write(PROFILE, &json!(1)).unwrap();
        k.write(RATE, &json!(0)).unwrap();
        assert_eq!(f.0.borrow().writes, [[112, 1, 0xff, 0xff], [80, 0, 0xff, 0xff]]);
        assert!(k.write(PROFILE, &json!(4)).is_err() && k.write(RATE, &json!(7)).is_err());
        f.0.borrow_mut().orders.insert(order::VERSION, vec![0, 2]);
        assert!(k.check().is_err());
        f.0.borrow_mut().orders.insert(order::VERSION, vec![0, 1]);
        f.0.borrow_mut().loader = true;
        assert!(k.check().is_err());
    }

    #[test]
    fn functions_of_the_keys() {
        let (mut k, f) = device();
        assert_eq!(value(&mut k, "ck_keymap")["17"], json!({ "n": "00000014", "f": "ffff0000" }));
        k.write("ck_keymap", &json!({ "17": { "n": "00000004", "f": "ffff10e9" } })).unwrap();
        k.write("ck_keymap_2", &json!({ "17": { "f": "fffff003" } })).unwrap();
        let at = |field| f.0.borrow().fields[&(0x14, field)];
        assert_eq!((at(0), at(1), at(2), at(3)), (4, 0x10e9, 0, 0xf003));
        for bad in ["00000104", "fffff100", "ffff0004", "00000000", ""] {
            assert!(matches!(k.write("ck_keymap", &json!({ "17": { "n": bad } })), Err(Error::Invalid(_))), "{bad}");
        }
        f.0.borrow_mut().fields.insert((0x14, 0), 0xf100);
        assert!(k.write("ck_keymap", &json!({ "17": { "n": "00000004" } })).is_err());
        for a in actions() {
            assert_eq!(text(u16::from_str_radix(&a.value[4..], 16).unwrap()), a.value);
        }
    }

    #[test]
    fn travel() {
        let (mut k, f) = device();
        // Paired with another key, and with several depths of its own.
        f.0.borrow_mut().fields.extend([((4, field::MODE), 0x28), ((4, field::PRESS), 150), ((5, field::MODE), 1)]);
        let v = value(&mut k, TRAVEL);
        assert_eq!((&v["17"], &v["31"]), (&json!({ "act": 2.0, "rt": false, "down": 0.3, "up": 0.2 }), &json!({ "act": 1.5, "rt": true, "down": 0.15, "up": 0.2 })));
        assert!(v.get("50").is_none() && k.write(TRAVEL, &json!({ "50": { "act": 1.0 } })).is_err());
        k.write(TRAVEL, &json!({ "17": { "act": 1.234, "rt": true, "down": 0.5, "up": 0.1 }, "31": { "rt": false, "act": 1.5 } })).unwrap();
        let at = |k, field| f.0.borrow().fields[&(k, field)];
        assert_eq!((at(0x14, 8), at(0x14, 4), at(0x14, 20), at(0x14, 21), at(4, 8), at(4, 20)), (0x20, 1235, 500, 100, 0x18, 150));
        // Same as the common one: it stays with it.
        k.write(TRAVEL, &json!({ "21": { "act": 2.0, "rt": false, "down": 0.7, "up": 0.2 } })).unwrap();
        assert_eq!((at(0x17, 8), at(0x17, 20), value(&mut k, TRAVEL)["21"]["down"].clone()), (0, 0, json!(0.7)));
        for bad in [json!({ "17": { "act": 3.6 } }), json!({ "17": { "up": 0.0 } }), json!({ "17": { "rt": 1 } }), json!({ "17": { "rel": 1.0 } })] {
            assert!(matches!(k.write(TRAVEL, &bad), Err(Error::Invalid(_))), "{bad}");
        }
    }

    #[test]
    fn lights() {
        let (mut k, f) = device();
        assert_eq!(value(&mut k, EFFECT), json!({ "effect": "static", "colors": ["#010203"] }));
        k.write(EFFECT, &json!({ "effect": "tide", "speed": 3, "direction": 2 })).unwrap();
        assert_eq!((&f.0.borrow().light[..9], &f.0.borrow().light[33..]), (&[1, 0, 0, 0, 0, 3, 2, 1, 0xff][..], &[0, 0, 0, 0, 0x13, 3, 2, 4, 5, 0][..]));
        assert_eq!(value(&mut k, EFFECT), json!({ "effect": "tide", "speed": 3, "direction": 2 }));
        k.write(EFFECT, &json!({ "effect": "off" })).unwrap();
        assert_eq!((value(&mut k, EFFECT), f.0.borrow().light[37]), (json!({ "effect": "off" }), 0x12));
        k.write(EFFECT, &json!({ "effect": "keys", "keys": { "17": "#040506" } })).unwrap();
        assert_eq!((value(&mut k, EFFECT)["keys"]["17"].clone(), f.0.borrow().colors[&0x14]), (json!("#040506"), [4, 5, 6]));
        f.0.borrow_mut().light[42] = 7;
        k.write(EFFECT, &json!({ "effect": "static", "colors": ["#0a0b0c"] })).unwrap();
        assert_eq!((&f.0.borrow().light[5..9], f.0.borrow().light[42]), (&[12, 11, 10, 0xff][..], 0));
        k.write(BRIGHTNESS, &json!(100)).unwrap();
        k.write(SLEEP, &json!(0)).unwrap();
        assert_eq!(&f.0.borrow().light[37..], [0x13, 4, 0, 4, 0, 0]);
        assert!(k.write(EFFECT, &json!({ "effect": "static" })).is_err() && k.write(EFFECT, &json!({ "effect": "keys", "keys": { "110": 1 } })).is_err());
        f.0.borrow_mut().light[39] = 30;
        assert_eq!(value(&mut k, EFFECT), Value::Null);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut device().0, &[]);
    }
}
