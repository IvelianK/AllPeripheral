// SPDX-FileCopyrightText: 2026 Scott Weston
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins, versions and quackctl's MIT license: THIRD_PARTY.md.
//! Ducky OK-HE-75: keys, actuation, Rapid Trigger, lights, onboard profiles and sleep. Protocol per quackctl.
//!
//! Its author only tried the lights on a real one, so everything written is read again.

use super::{drunkdeer::changes, *};
use crate::keys::FN;
use crate::usages::MODIFIERS;
use serde_json::Map;

const ID: (u16, u16) = (0x3233, 0x2603);
const NAME: &str = "Ducky OK-HE-75";

mod op {
    pub const PROFILES: [u8; 3] = [2, 3, 0];
    pub const PROFILE: [u8; 3] = [2, 3, 1];
    pub const SET_PROFILE: [u8; 3] = [2, 3, 2];
    pub const PRECISION: [u8; 3] = [2, 12, 0];
    pub const SLEEP: [u8; 3] = [2, 13, 1];
    pub const SET_SLEEP: [u8; 3] = [2, 13, 0];
    pub const ZONES: [u8; 3] = [2, 8, 0];
    pub const ROW: [u8; 2] = [3, 1];
    pub const SET_KEY: [u8; 2] = [3, 4];
    pub const FACTORY_ROW: [u8; 3] = [3, 6, 0];
    pub const TRAVEL: [u8; 2] = [4, 1];
    pub const SET_TRAVEL: [u8; 2] = [4, 2];
    pub const LIGHT: [u8; 2] = [5, 1];
    pub const SET_LIGHT: [u8; 2] = [5, 2];
    pub const COLORS: [u8; 2] = [5, 3];
    pub const SET_COLORS: [u8; 2] = [5, 4];
}

const ROWS: usize = 6;
const COLUMNS: usize = 21;
/// Fewer keys than these with a known function is not its factory layout.
const FEWEST: usize = 60;
/// Keys with a color in each message, and how many messages.
const PART: usize = 15;
const PARTS: usize = (ROWS * COLUMNS).div_ceil(PART);
const MAX: f64 = 4.0;
/// Bytes of a key in millimeter thousandths, from its mode.
mod at {
    pub const RAPID: usize = 4;
    pub const POINT: usize = 5;
    pub const FIRST: usize = 9;
    pub const DOWN: usize = 11;
    pub const UP: usize = 13;
    pub const END: usize = 27;
}
/// Bytes of the light of a zone.
const ON: usize = 4;
const MODE: usize = 5;
const BRIGHT: usize = 6;
const FAST: usize = 7;
const COLOR: usize = 9;

const PROFILE: &str = "ok_he_profile";
const KEYMAP: &str = "ok_he_keymap";
const TRAVEL: &str = "ok_he_travel";
const SLEEP: &str = "ok_he_sleep";
const SLEEPS: [u16; 8] = [0, 1, 2, 5, 10, 15, 30, 60];
/// Group, and its effect, brightness and speed.
const ZONES: [(&str, [&str; 3]); 2] = [("Lighting", ["ok_he_effect", "ok_he_brightness", "ok_he_speed"]), ("Side lights", ["ok_he_side_effect", "ok_he_side_brightness", "ok_he_side_speed"])];
const LAYERS: [&str; 2] = ["n", "f"];
/// Text of a function that presses a key: modifiers and key follow.
const COMBO: &str = "0000";

fn effects(zone: usize) -> Vec<Fx> {
    let mut all = vec![fx("off", "Off", 0, 0, 0), fx("static", "Static", 0, 1, 0)];
    if zone == 0 {
        all.push(fx("keys", "Per key", 0, 0, KEYS));
    }
    all.extend([
        both!("ripple", "Ripple", 1, 0), both!("ebb", "Ebb and flow", 2, 0), both!("gentle", "Gentle ripple", 3, 0), both!("storm", "Spinning storm", 4, 0), both!("lucky", "Lucky rainbow", 5, 0),
        both!("shining-rainbow", "Shining rainbow", 6, 0), both!("shining", "Shining", 7, 0), both!("window", "Moving window", 8, 0), both!("wave", "Wave", 9, 0), both!("shift", "Drift", 10, 0),
        both!("sine", "Sine wave", 11, 0), both!("cloud", "Flowing clouds", 12, 0), both!("blossoms", "Blossoms", 13, 0), both!("rainbow", "Rainbow", 14, 0), both!("rain", "Rain", 15, 0), both!("jump", "Jump", 16, 0),
    ].concat());
    all
}

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, code: u16| out.push(Action { group, label, value: text(code) });
    for (l, code) in [("Off", 0), ("Fn", 0xf101), ("Lock the Windows key", 0xf209)] {
        add("Special", l.into(), code);
    }
    for u in crate::usages::all().into_iter().filter(|u| key(u.key)) {
        add(u.group, u.label, u.key.into());
    }
    for (l, u) in [("Volume up", 0xe9), ("Volume down", 0xea), ("Mute", 0xe2), ("Play/pause", 0xcd), ("Next track", 0xb5), ("Previous track", 0xb6), ("Stop", 0xb7), ("Screen brightness up", 0x6f), ("Screen brightness down", 0x70)] {
        add("Media", l.into(), 0x2000 | u);
    }
    out
}

/// The usages its own program offers.
fn key(u: u8) -> bool {
    matches!(u, 4..=0x31 | 0x33..=0x53 | 0x65 | MODIFIERS..=0xe7)
}

fn text(code: u16) -> String {
    match code.to_be_bytes() {
        [mods @ (0 | 0x11..=0x1f), u] if key(u) => format!("{COMBO}{:02x}{u:02x}", mods & 0x0f),
        _ => format!("ff00{code:04x}"),
    }
}

/// `None` if it is not something the source names.
fn parse(s: &str) -> Option<u16> {
    let n = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    match n.to_be_bytes() {
        [0, 0, 0, u] if key(u) => Some(u.into()),
        [0, 0, mods @ 1..=0x0f, u] if key(u) => Some(0x1000 | (mods as u16) << 8 | u as u16),
        [0xff, 0, a, b] => match u16::from_be_bytes([a, b]) {
            code @ (0 | 1 | 0x206f | 0x2070 | 0x20b5..=0x20b7 | 0x20cd | 0x20e2 | 0x20e9 | 0x20ea | 0xf100..=0xf103 | 0xf209 | 0xf500..=0xf50f) => Some(code),
            _ => None,
        },
        _ => None,
    }
}

fn unknown<T>() -> Result<T> {
    Err(Error::Rejected("unknown response".into()))
}

fn known(d: &DeviceInfo) -> bool {
    (d.vendor_id(), d.product_id()) == ID && fits((2, 0, 0), (d.interface_number(), d.usage_page(), d.usage()))
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    known(d).then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let mut k = OkHe { io: crate::device::open(api, d).map_err(io)?, keys: vec![] };
    k.places()?;
    Ok(vec![Box::new(k)])
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    [(ID.0, ID.1, NAME.into(), vec!["profile", "keymap", "travel", "rapid", "light", "keys", "sleep"])].into_iter()
}

#[cfg(test)]
pub fn fake(port: impl Port + 'static) -> Box<dyn Driver> {
    let keys = keys::board(keys::Board::Tkl).into_iter().enumerate().map(|(i, k)| (k, i)).collect();
    Box::new(OkHe { io: port, keys })
}

struct OkHe<P: Port> {
    io: P,
    /// With their place in the matrix.
    keys: Vec<(Key, usize)>,
}

fn cell(place: usize) -> [u8; 2] {
    [(place / COLUMNS) as u8, (place % COLUMNS) as u8]
}

fn distances(b: &[u8]) -> Value {
    let mm = |at: usize| u16::from_le_bytes([b[at], b[at + 1]]) as f64 / 1000.0;
    let rapid = b[at::RAPID] == 1;
    json!({ "act": mm(if rapid { at::FIRST } else { at::POINT }), "rt": rapid, "down": mm(at::DOWN), "up": mm(at::UP) })
}

impl<P: Port> OkHe<P> {
    /// The first `same` bytes of the reply are those of the question.
    fn ask(&self, b: &[u8], same: usize) -> Result<Vec<u8>> {
        let sent = packet(65, &[(1, b)]);
        for _ in 0..3 {
            drain(&self.io)?;
            self.io.write(&sent)?;
            for _ in 0..64 {
                let mut r = [0; 65];
                let n = self.io.read(&mut r, 1000)?;
                if n == 0 {
                    break;
                }
                if n >= 64 && r[..same] == b[..same] {
                    return Ok(r[..64].to_vec());
                }
            }
        }
        Err(Error::Offline)
    }

    fn row(&self, ask: &[u8]) -> Result<Vec<u16>> {
        Ok(self.ask(ask, 4)?[4..4 + 2 * COLUMNS].as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect())
    }

    /// Its matrix is not in the source, but the keyboard says what each place does from the factory.
    fn places(&mut self) -> Result<()> {
        let mut codes = vec![];
        for row in 0..ROWS as u8 {
            codes.extend(self.row(&[&op::FACTORY_ROW[..], &[row]].concat())?);
        }
        let place = |k: &Key| codes.iter().position(|c| if k.id == FN { *c == 0xf101 } else { usages(k.id).iter().any(|u| *u as u16 == *c && *u != 0) });
        let found: Vec<_> = keys::all().into_iter().filter_map(|k| Some((place(&k)?, k))).map(|(at, k)| (k, at)).collect();
        if found.len() < FEWEST {
            return unknown();
        }
        self.keys = keys::arranged(found, None);
        Ok(())
    }

    /// Of a layer, each place.
    fn functions(&self, layer: u8) -> Result<Vec<u16>> {
        let mut out = vec![];
        for row in 0..ROWS as u8 {
            out.extend(self.row(&[&op::ROW[..], &[layer, row]].concat())?);
        }
        Ok(out)
    }

    fn travel(&self, place: usize) -> Result<Vec<u8>> {
        let b = self.ask(&[op::TRAVEL, cell(place)].concat(), 4)?;
        if b[at::RAPID] <= 1 { Ok(b) } else { unknown() }
    }

    fn light(&self, zone: usize) -> Result<Vec<u8>> {
        let b = self.ask(&[&op::LIGHT[..], &[zone as u8, 0]].concat(), 4)?;
        if b[ON] <= 1 && b[BRIGHT] <= 100 && b[FAST] <= 100 { Ok(b) } else { unknown() }
    }

    fn put_light(&self, zone: usize, mut b: Vec<u8>) -> Result<()> {
        b[1] = op::SET_LIGHT[1];
        self.ask(&b[..=COLOR], 2)?;
        if self.light(zone)?[ON..=COLOR] == b[ON..=COLOR] { Ok(()) } else { stays() }
    }

    fn palette(&self, zone: usize) -> Result<Vec<u8>> {
        self.ask(&[&op::LIGHT[..], &[zone as u8, 1]].concat(), 4)
    }

    /// Blue, green, red and 0xff if the key does not follow the effect.
    fn colors(&self) -> Result<Vec<Vec<u8>>> {
        (0..PARTS as u8).map(|n| self.ask(&[&op::COLORS[..], &[0, n]].concat(), 4)).collect()
    }

    fn put_colors(&self, old: &[Vec<u8>], new: &[Vec<u8>]) -> Result<()> {
        for (old, new) in old.iter().zip(new).filter(|(a, b)| a != b) {
            let mut b = new.clone();
            b[1] = op::SET_COLORS[1];
            self.ask(&b, 2)?;
            if self.ask(&old[..4], 4)?[4..] != new[4..] {
                return stays();
            }
        }
        Ok(())
    }

    fn effect(&self, zone: usize, b: &[u8]) -> Result<Value> {
        if b[ON] == 0 {
            return Ok(json!({ "effect": "off" }));
        }
        let palette = self.palette(zone)?;
        let slot = 4 * (b[COLOR].clamp(1, 8) as usize);
        let main = json!(hex(&[palette[slot + 2], palette[slot + 1], palette[slot]]));
        if zone == 0 && b[MODE] == 0 {
            let all = self.colors()?;
            let own = |place: usize| Some(&all[place / PART][4 + 4 * (place % PART)..][..4]).filter(|c| c[3] == 0xff);
            if (0..ROWS * COLUMNS).any(|p| own(p).is_some()) {
                let keys: Map<_, _> = self.keys.iter().map(|(k, p)| (k.id.to_string(), own(*p).map_or(main.clone(), |c| json!(hex(&[c[2], c[1], c[0]]))))).collect();
                return Ok(json!({ "effect": "keys", "keys": keys }));
            }
        }
        let one = b[MODE] == 0 || b[COLOR] > 0;
        Ok(match effects(zone).iter().skip(1).find(|f| f.flags & KEYS == 0 && f.code == b[MODE] && (f.colors == 1) == one) {
            Some(f) if one => json!({ "effect": f.id, "colors": [main] }),
            Some(f) => json!({ "effect": f.id }),
            None => Value::Null,
        })
    }

    fn put_effect(&self, zone: usize, v: &Value) -> Result<()> {
        let all = effects(zone);
        let Some(f) = all.iter().find(|f| v["effect"] == f.id) else { return invalid("unknown effect") };
        let colors = match &v["colors"] {
            Value::Null => vec![],
            Value::Array(a) => a.iter().map(color).collect::<Result<Vec<_>>>()?,
            _ => return invalid("colors must be a list"),
        };
        if colors.len() != f.colors as usize {
            return invalid("wrong number of colors for this effect");
        }
        let mut own = vec![];
        if f.flags & KEYS != 0 {
            let Some(map) = v["keys"].as_object() else { return invalid("key colors are missing") };
            for (id, c) in map {
                let Some((_, p)) = self.keys.iter().find(|k| k.0.id.to_string() == *id) else { return invalid("unknown key") };
                own.push((*p, color(c)?));
            }
        }
        let mut b = self.light(zone)?;
        b[ON] = (f.id != "off") as u8;
        if f.id == "off" {
            return self.put_light(zone, b);
        }
        b[MODE] = f.code;
        if let [[red, green, blue]] = colors[..] {
            let old = self.palette(zone)?;
            let mut new = old.clone();
            new[4..7].copy_from_slice(&[blue, green, red]);
            if new != old {
                new[1] = op::SET_LIGHT[1];
                self.ask(&new[..36], 2)?;
                if self.palette(zone)?[4..36] != new[4..36] {
                    return stays();
                }
            }
        }
        if f.flags & KEYS == 0 {
            b[COLOR] = f.colors;
        }
        if zone == 0 {
            let old = self.colors()?;
            let mut new = old.clone();
            // They would cover the effect.
            if f.flags & KEYS == 0 {
                new.iter_mut().for_each(|p| p[4..].as_chunks_mut::<4>().0.iter_mut().for_each(|c| c[3] = 0));
            }
            for (p, [red, green, blue]) in own {
                new[p / PART][4 + 4 * (p % PART)..][..4].copy_from_slice(&[blue, green, red, 0xff]);
            }
            self.put_colors(&old, &new)?;
        }
        self.put_light(zone, b)
    }

    fn read_travel(&self) -> Result<Setting> {
        let mut value = Map::new();
        for (k, p) in &self.keys {
            value.insert(k.id.to_string(), distances(&self.travel(*p)?));
        }
        Ok(Setting { id: TRAVEL, group: "Keys", label: "Actuation and Rapid Trigger".into(), kind: Kind::KeyTravel { keys: self.keys.iter().map(|k| k.0.clone()).collect(), max: MAX }, value: value.into(), help: "" })
    }

    fn put_travel(&self, v: &Value) -> Result<()> {
        let mut wanted = vec![];
        for (p, fields) in changes(&self.keys, v)? {
            let old = self.travel(p)?;
            let now = distances(&old);
            // What it already has can come back in a saved profile, even if it is not a distance to choose, like the zero of a key never set.
            let same = |f: &str, v: &Value| now.get(f).is_some_and(|n| n == v || n.is_number() && n.as_f64() == v.as_f64());
            wanted.push((old, fields.iter().filter(|(f, v)| !same(f, v)).collect::<Vec<_>>()));
        }
        let wanted: Vec<_> = wanted.into_iter().filter(|w| !w.1.is_empty()).collect();
        let distance = |v: &Value, min: f64| number(v, min, MAX);
        for (f, v) in wanted.iter().flat_map(|w| &w.1) {
            match f.as_str() {
                "act" => drop(distance(v, 0.1)?),
                "rt" if v.is_boolean() => {}
                "up" | "down" => drop(distance(v, 0.001)?),
                "rt" => return invalid("rt must be true or false"),
                _ => return invalid("unknown field"),
            }
        }
        // In thousandths.
        let step = match self.ask(&op::PRECISION, 2)?[3] {
            n @ 1..=100 => n as f64,
            _ => return unknown(),
        };
        let stored = |mm: f64| (((mm * 1000.0 / step).round().max(1.0) * step) as u16).to_le_bytes();
        for (old, fields) in wanted {
            let mut b = old.clone();
            for (f, v) in fields {
                let n = stored(v.as_f64().unwrap_or_default());
                match f.as_str() {
                    // One for the fixed point and another for Rapid Trigger.
                    "act" => [at::POINT, at::FIRST].into_iter().for_each(|at| b[at..at + 2].copy_from_slice(&n)),
                    "down" => b[at::DOWN..at::DOWN + 2].copy_from_slice(&n),
                    "up" => b[at::UP..at::UP + 2].copy_from_slice(&n),
                    _ => b[at::RAPID] = (*v == json!(true)) as u8,
                }
            }
            if b == old {
                continue;
            }
            if b[at::RAPID] == 1 {
                // With these at zero the key would press itself.
                if b[at::FIRST..at::DOWN] == [0, 0] {
                    b.copy_within(at::POINT..at::POINT + 2, at::FIRST);
                }
                for at in [at::FIRST, at::DOWN, at::UP] {
                    if b[at..at + 2] == [0, 0] {
                        b[at..at + 2].copy_from_slice(&stored(0.1));
                    }
                }
            }
            b[1] = op::SET_TRAVEL[1];
            self.ask(&b[..at::END], 2)?;
            if self.travel(b[2] as usize * COLUMNS + b[3] as usize)?[at::RAPID..at::UP + 2] != b[at::RAPID..at::UP + 2] {
                return stays();
            }
        }
        Ok(())
    }

    fn put_keys(&self, v: &Value) -> Result<()> {
        let mut wanted = vec![];
        for (p, fields) in changes(&self.keys, v)? {
            for (name, v) in fields {
                let Some(layer) = LAYERS.iter().position(|l| l == name) else { return invalid("unknown layer") };
                let Some(s) = v.as_str() else { return invalid("unknown function") };
                wanted.push((layer, p, s, parse(s)));
            }
        }
        // What another program left can be sent back, as long as it is the same.
        if wanted.iter().any(|w| w.3.is_none() && !(w.2.len() == 8 && w.2.starts_with("ff00"))) {
            return invalid("unknown function");
        }
        for layer in 0..LAYERS.len() {
            let mine: Vec<_> = wanted.iter().filter(|w| w.0 == layer).collect();
            if mine.is_empty() {
                continue;
            }
            let now = self.functions(layer as u8)?;
            let mut sent = vec![];
            for (_, p, s, code) in mine {
                if text(now[*p]) == *s {
                    continue;
                }
                let Some(code) = code else { return invalid("unknown function") };
                if parse(&text(now[*p])).is_none() {
                    return invalid("that key has a function from another program that could not be restored");
                }
                sent.push((*p, *code));
            }
            for (p, code) in &sent {
                self.ask(&[&op::SET_KEY[..], &[layer as u8], &cell(*p), &code.to_le_bytes()].concat(), 2)?;
            }
            if !sent.is_empty() {
                let now = self.functions(layer as u8)?;
                if sent.iter().any(|(p, code)| now[*p] != *code) {
                    return stays();
                }
            }
        }
        Ok(())
    }

    fn sleep(&self) -> Result<u16> {
        let b = self.ask(&op::SLEEP, 2)?;
        Ok(u16::from_le_bytes([b[3], b[4]]))
    }
}

fn stays<T>() -> Result<T> {
    Err(Error::Rejected("it did not store the change".into()))
}

impl<P: Port> Driver for OkHe<P> {
    fn id(&self) -> String {
        "ducky-ok-he-75".into()
    }
    fn name(&self) -> String {
        NAME.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = vec![];
        let mut s = |id, group, label: &str, kind, value| out.push(Setting { id, group, label: label.into(), kind, value, help: "" });
        let (count, profile) = (self.ask(&op::PROFILES, 2)?[3], self.ask(&op::PROFILE, 2)?[3]);
        if (2..=8).contains(&count) && profile < count {
            s(PROFILE, "Keyboard memory", "Active onboard profile", Kind::Choice { options: (0..count).map(|n| opt(n, format!("Profile {}", n + 1))).collect() }, json!(profile));
        }
        let list: Vec<Key> = self.keys.iter().map(|k| k.0.clone()).collect();
        let mut value: Map<String, Value> = list.iter().map(|k| (k.id.to_string(), json!({}))).collect();
        for (layer, name) in (0..).zip(LAYERS) {
            let now = self.functions(layer)?;
            for (k, p) in &self.keys {
                value[&k.id.to_string()][name] = json!(text(now[*p]));
            }
        }
        s(KEYMAP, "Keys", "Key assignments", Kind::KeyMap { keys: list.clone(), actions: actions(), layers: vec!["Normal", "With Fn"], combo: COMBO }, value.into());
        let zones = self.ask(&op::ZONES, 2)?;
        let has = |zone: usize| zones[4..].as_chunks::<4>().0.iter().take(zones[3] as usize).any(|z| z[0] as usize == zone);
        for (zone, (group, [effect, brightness, speed])) in ZONES.into_iter().enumerate().filter(|z| has(z.0)) {
            let b = self.light(zone)?;
            let options = effects(zone).iter().map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, speed: false, direction: false, keys: f.flags & KEYS != 0, exact: false }).collect();
            s(effect, group, "Effect", Kind::Effect { options, keys: if zone == 0 { list.clone() } else { vec![] } }, self.effect(zone, &b)?);
            let percent = || Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" };
            s(brightness, group, "Brightness", percent(), json!(b[BRIGHT]));
            s(speed, group, "Speed", percent(), json!(b[FAST]));
        }
        let name = |n: u16| if n == 0 { "Never".into() } else { format!("{n} min") };
        let sleep = self.sleep()?;
        s(SLEEP, "Power", "Turn off the lights when idle after", Kind::Choice { options: SLEEPS.map(|n| opt(n, name(n))).to_vec() }, json!(Some(sleep).filter(|n| SLEEPS.contains(n))));
        out.push(self.read_travel()?);
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some((zone, what)) = ZONES.iter().enumerate().find_map(|(z, (_, ids))| Some((z, ids.iter().position(|i| *i == id)?))) {
            if what == 0 {
                return self.put_effect(zone, v);
            }
            let n = whole(v, 0, 100)?;
            let mut b = self.light(zone)?;
            b[if what == 1 { BRIGHT } else { FAST }] = n;
            return self.put_light(zone, b);
        }
        match id {
            PROFILE => {
                let n = whole(v, 0, 7)?;
                if n >= self.ask(&op::PROFILES, 2)?[3] {
                    return invalid("unknown profile");
                }
                self.ask(&[&op::SET_PROFILE[..], &[n]].concat(), 2)?;
                if self.ask(&op::PROFILE, 2)?[3] == n { Ok(()) } else { stays() }
            }
            KEYMAP => self.put_keys(v),
            TRAVEL => self.put_travel(v),
            SLEEP => {
                let Some(n) = SLEEPS.iter().find(|n| *v == **n) else { return invalid("unknown time") };
                self.ask(&[&op::SET_SLEEP[..], &n.to_le_bytes()].concat(), 2)?;
                if self.sleep()? == *n { Ok(()) } else { stays() }
            }
            _ => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::{BTreeMap, VecDeque}};

    /// What the keyboard answers, by its first four bytes, or by three and a half for what has no place.
    #[derive(Default)]
    struct State {
        memory: BTreeMap<Vec<u8>, Vec<u8>>,
        profile: u8,
        sleep: [u8; 2],
        replies: VecDeque<Vec<u8>>,
        writes: Vec<Vec<u8>>,
        stuck: bool,
    }
    struct Fake(RefCell<State>);

    /// The rows of the source: a 75% keyboard.
    const LAYOUT: [&[u16]; ROWS] = [
        &[0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x4c],
        &[0x35, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a, 0x49],
        &[0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31, 0x4d],
        &[0x39, 0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0x28, 0x4b],
        &[0xe1, 0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xe5, 0x52, 0x4e],
        &[0xe0, 0xe3, 0xe2, 0x2c, 0xe6, 0xf101, 0xe4, 0x50, 0x51, 0x4f],
    ];

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (65, 0));
            let d = &d[1..];
            let mut r = d.to_vec();
            let same = |s: &State, key: Vec<u8>| s.memory.get(&key).cloned().unwrap_or(packet(64, &[(0, &key)]));
            match [d[0], d[1]] {
                [2, 3] => {
                    if d[2] == 2 {
                        s.writes.push(d[..4].to_vec());
                        s.profile = d[3];
                    }
                    r[3] = if d[2] == 0 { 4 } else { s.profile };
                }
                [2, 12] => r[3] = 10,
                [2, 13] => {
                    if d[2] == 0 {
                        s.writes.push(d[..5].to_vec());
                        s.sleep = [d[3], d[4]];
                    }
                    r[3..5].copy_from_slice(&s.sleep);
                }
                [2, 8] => r[3..12].copy_from_slice(&[2, 0, 17, 6, 21, 1, 17, 1, 10]),
                [3, 1] | [4, 1] | [5, 1] | [5, 3] => r = same(s, d[..4].to_vec()),
                [3, 6] => {
                    for (i, c) in LAYOUT[d[3] as usize].iter().enumerate() {
                        r[4 + 2 * i..][..2].copy_from_slice(&c.to_le_bytes());
                    }
                }
                [3, 4] => {
                    s.writes.push(d[..7].to_vec());
                    let mut row = same(s, vec![3, 1, d[2], d[3]]);
                    row[4 + 2 * d[4] as usize..][..2].copy_from_slice(&d[5..7]);
                    s.memory.insert(vec![3, 1, d[2], d[3]], row);
                }
                [4 | 5, 2 | 4] => {
                    s.writes.push(d.to_vec());
                    if !s.stuck {
                        r[1] -= 1;
                        s.memory.insert(r[..4].to_vec(), r.clone());
                        r[1] += 1;
                    }
                }
                c => panic!("{c:?}"),
            }
            // Another answer was still on its way.
            s.replies.extend([packet(64, &[(0, &[9, 9])]), r]);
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

    fn device() -> Fake {
        let mut s = State { sleep: [5, 0], ..Default::default() };
        for (row, codes) in LAYOUT.iter().enumerate() {
            let row = row as u8;
            let codes: Vec<u8> = codes.iter().flat_map(|c| c.to_le_bytes()).collect();
            s.memory.insert(vec![3, 1, 0, row], packet(64, &[(0, &[3, 1, 0, row]), (4, &codes)]));
            for col in 0..COLUMNS as u8 {
                // The key of the source's test: Rapid Trigger with 1.5, 0.2 and 0.25 mm.
                let b = packet(64, &[(0, &[4, 1, row, col, 1, 0xdc, 5, 0, 0, 0xdc, 5, 200, 0, 250, 0, 0, 0, 0, 0, 3, 0, 7, 0, 0xac, 13, 9, 0])]);
                s.memory.insert(vec![4, 1, row, col], b);
            }
        }
        for zone in 0..2 {
            s.memory.insert(vec![5, 1, zone, 0], packet(64, &[(0, &[5, 1, zone, 0, 1, 14, 40, 20, 0, 1])]));
            s.memory.insert(vec![5, 1, zone, 1], packet(64, &[(0, &[5, 1, zone, 1, 3, 2, 1, 0])]));
        }
        Fake(RefCell::new(s))
    }

    fn driver(f: &Fake) -> OkHe<&Fake> {
        let mut k = OkHe { io: f, keys: vec![] };
        k.places().unwrap();
        k
    }

    fn value(k: &mut OkHe<&Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn keys_and_profiles() {
        let f = device();
        let mut k = driver(&f);
        assert_eq!(k.keys.iter().map(|k| k.1).collect::<std::collections::BTreeSet<_>>().len(), 82);
        assert_eq!(value(&mut k, KEYMAP)["17"], json!({ "n": "00000014", "f": "ff000000" }));
        k.write(KEYMAP, &json!({ "17": { "n": "00000106", "f": "ff0020e2" } })).unwrap();
        k.write(PROFILE, &json!(3)).unwrap();
        k.write(SLEEP, &json!(30)).unwrap();
        // Ctrl + C, as in the source.
        assert_eq!(f.0.borrow().writes, [vec![3, 4, 0, 2, 1, 6, 0x11], vec![3, 4, 1, 2, 1, 0xe2, 0x20], vec![2, 3, 2, 3], vec![2, 13, 0, 30, 0]]);
        assert_eq!((value(&mut k, KEYMAP)["17"].clone(), value(&mut k, PROFILE), value(&mut k, SLEEP)), (json!({ "n": "00000106", "f": "ff0020e2" }), json!(3), json!(30)));
        for bad in ["00001006", "000001ff", "ff00f200", "ff00f203", "x", ""] {
            assert!(k.write(KEYMAP, &json!({ "17": { "n": bad } })).is_err(), "{bad}");
        }
        assert!(k.write(PROFILE, &json!(4)).is_err() && k.write(SLEEP, &json!(3)).is_err());
        for a in actions() {
            assert_eq!(text(parse(&a.value).unwrap()), a.value, "{}", a.label);
        }
    }

    #[test]
    fn travel() {
        let f = device();
        let mut k = driver(&f);
        assert_eq!(value(&mut k, TRAVEL)["17"], json!({ "act": 1.5, "rt": true, "down": 0.2, "up": 0.25 }));
        k.write(TRAVEL, &json!({ "17": { "act": 2.0, "rt": false, "up": 0.304 } })).unwrap();
        assert_eq!(f.0.borrow().writes[0][..27], [4, 2, 2, 1, 0, 0xd0, 7, 0, 0, 0xd0, 7, 200, 0, 0x2c, 1, 0, 0, 0, 0, 3, 0, 7, 0, 0xac, 13, 9, 0]);
        assert_eq!(value(&mut k, TRAVEL)["17"], json!({ "act": 2.0, "rt": false, "down": 0.2, "up": 0.3 }));
        // A key never set: its profile comes back whole, and Rapid Trigger does not start at zero.
        f.0.borrow_mut().memory.insert(vec![4, 1, 2, 1], packet(64, &[(0, &[4, 1, 2, 1, 0, 0xb0, 4])]));
        f.0.borrow_mut().writes.clear();
        let all = value(&mut k, TRAVEL);
        assert_eq!(all["17"], json!({ "act": 1.2, "rt": false, "down": 0.0, "up": 0.0 }));
        k.write(TRAVEL, &all).unwrap();
        k.write(TRAVEL, &json!({ "17": { "act": 1.2, "rt": false, "down": 0, "up": 0 } })).unwrap();
        assert!(f.0.borrow().writes.is_empty() && k.write(TRAVEL, &json!({ "17": { "up": 0.0, "act": 0 } })).is_err());
        k.write(TRAVEL, &json!({ "17": { "rt": true } })).unwrap();
        assert_eq!(value(&mut k, TRAVEL)["17"], json!({ "act": 1.2, "rt": true, "down": 0.1, "up": 0.1 }));
        f.0.borrow_mut().stuck = true;
        assert!(matches!(k.write(TRAVEL, &json!({ "17": { "act": 1.0 } })), Err(Error::Rejected(_))));
    }

    #[test]
    fn lights() {
        let f = device();
        let mut k = driver(&f);
        assert_eq!(value(&mut k, "ok_he_effect"), json!({ "effect": "rainbow-color", "colors": ["#010203"] }));
        k.write("ok_he_brightness", &json!(80)).unwrap();
        assert_eq!(f.0.borrow().writes[0][..11], [5, 2, 0, 0, 1, 14, 80, 20, 0, 1, 0]);
        f.0.borrow_mut().writes.clear();
        k.write("ok_he_side_effect", &json!({ "effect": "static", "colors": ["#0a0b0c"] })).unwrap();
        assert_eq!(f.0.borrow().writes.iter().map(|w| w[..10].to_vec()).collect::<Vec<_>>(), [[5, 2, 1, 1, 0x0c, 0x0b, 0x0a, 0, 0, 0], [5, 2, 1, 0, 1, 0, 40, 20, 0, 1]]);
        f.0.borrow_mut().writes.clear();
        // Q is the key 43 of the matrix: the thirteenth of the third message.
        k.write("ok_he_effect", &json!({ "effect": "keys", "keys": { "17": "#040506" } })).unwrap();
        assert_eq!((f.0.borrow().writes[0][..4].to_vec(), f.0.borrow().writes[0][56..].to_vec()), (vec![5, 4, 0, 2], vec![6, 5, 4, 0xff, 0, 0, 0, 0]));
        let v = value(&mut k, "ok_he_effect");
        assert_eq!((&v["effect"], &v["keys"]["17"], &v["keys"]["18"]), (&json!("keys"), &json!("#040506"), &json!("#010203")));
        for v in [json!({ "effect": "rain" }), json!({ "effect": "off" }), json!({ "effect": "static", "colors": ["#0a0b0c"] })] {
            k.write("ok_he_effect", &v).unwrap();
            assert_eq!(value(&mut k, "ok_he_effect"), v);
        }
        f.0.borrow_mut().memory.insert(vec![5, 1, 0, 0], packet(64, &[(0, &[5, 1, 0, 0, 7])]));
        assert!(k.read().is_err());
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut driver(&device()), &[]);
    }
}
