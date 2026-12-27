// SPDX-FileCopyrightText: 2024-2025 Keychron
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! What Keychron adds to VIA: debounce, polling rate, sleep, key pairs, per-key colors and, on hall-effect keyboards,
//! profiles, actuation and Rapid Trigger. Protocol per its QMK firmware (GPL-2.0-or-later).
//!
//! Every answer repeats the command and its number. Resets, calibration and firmware flashing are never sent.

use crate::device::*;
use crate::usages;
use crate::via::{Io, LEN, UNHANDLED, Via};
use crate::via_layout::Layout;
use serde_json::{Map, Value, json};

pub const VID: u16 = 0x3434;
pub const PROFILE: &str = "kc_profile";
const DEBOUNCE: &str = "kc_debounce";
const DEBOUNCE_TIME: &str = "kc_debounce_time";
const RATE: &str = "kc_polling_rate";
const NKRO: &str = "kc_nkro";
const LIGHTS_OFF: &str = "kc_lights_off";
const SLEEP: &str = "kc_sleep";
const COLORS: &str = "kc_colors";
const COLOR_EFFECT: &str = "kc_color_effect";
const TRAVEL: &str = "kc_travel_";
const PAIR: &str = "kc_pair_";
const PAIR_MODE: &str = "kc_pair_mode_";

const FEATURES: u8 = 0xa2;
const MISC: u8 = 0xa7;
const RGB: u8 = 0xa8;
const ANALOG: u8 = 0xa9;
mod misc {
    pub const INFO: u8 = 1;
    pub const DEBOUNCE: u8 = 5;
    pub const PAIR_INFO: u8 = 7;
    pub const PAIRS: u8 = 8;
    pub const PAIR_SAVE: u8 = 0x0a;
    pub const SLEEP: u8 = 0x0b;
    pub const RATE: u8 = 0x0d;
    pub const NKRO: u8 = 0x12;
}
mod rgb {
    pub const COUNT: u8 = 5;
    pub const INDEX: u8 = 6;
    pub const TYPE: u8 = 7;
    pub const COLORS: u8 = 9;
}
mod analog {
    pub const VERSION: u8 = 1;
    pub const INFO: u8 = 0x10;
    pub const SELECT: u8 = 0x11;
    pub const RAW: u8 = 0x12;
    pub const TRAVEL: u8 = 0x14;
    pub const PAIR: u8 = 0x16;
    pub const SAVE: u8 = 0x1f;
}
/// Bits of the `misc` commands it has.
const HAS_DEBOUNCE: u8 = 1 << 2;
const HAS_PAIRS: u8 = 1 << 3;
const HAS_SLEEP: u8 = 1 << 4;
const HAS_RATE: u8 = 1 << 5;
const HAS_NKRO: u8 = 1 << 7;
/// Bits of `FEATURES`.
const HAS_ANALOG: u8 = 1 << 3;
const HAS_COLORS: u8 = 1 << 7;

const DEBOUNCES: [&str; 7] = ["Delayed, whole keyboard", "Delayed, per row", "Delayed, per key", "Instant, per row", "Instant, per key", "Instant press and delayed release, per key", "Off"];
const LAST_WINS: &str = "The last one pressed wins";
const PAIR_MODES: [&str; 5] = ["The last one pressed wins, without going back to the first", LAST_WINS, "The first key wins", "The second key wins", "Neither works"];
const DEPTH_MODES: [&str; 6] = ["The deepest one wins; both work when fully pressed", "The deepest one wins", LAST_WINS, "The first key wins", "The second key wins", "Neither works"];
const COLOR_EFFECTS: [&str; 5] = ["Static", "Breathing", "Reactive", "Reactive wide", "Reactive ripple"];

/// Version of the analog profile this app understands.
const ANALOG_VERSION: u8 = 4;
const NAME: usize = 30;
const ADVANCED: usize = 19;
const PAIR_SIZE: usize = 3;
/// Bytes that fit after the header.
const RAW: usize = LEN - 6;
const PER_REPLY: u8 = 9;

pub fn owns(id: &str) -> bool {
    id.starts_with("kc_")
}

/// Colors stay in RAM; the rest is saved by the firmware.
pub fn stored(id: &str) -> bool {
    owns(id) && id != COLORS && id != COLOR_EFFECT
}

pub fn per_profile(id: &str) -> bool {
    id.starts_with(TRAVEL) || id.starts_with(PAIR)
}

fn missing<T>() -> Result<T> {
    invalid("this keyboard does not have that setting")
}

/// Tenths of a millimeter.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Travel {
    act: u8,
    rapid: bool,
    down: u8,
    up: u8,
}

/// Key, its light and its color.
type Colors = Vec<(u8, u8, [u8; 3])>;

struct Analog {
    profile: u8,
    profiles: u8,
    /// `None` if the key does something that does not depend on these values.
    keys: Vec<Option<Travel>>,
    /// Mode, first key and second key.
    pairs: Vec<[u8; 3]>,
}

/// Mode, actuation, press and release sensitivity, and advanced mode.
fn unpack(b: &[u8]) -> [u8; 5] {
    let n = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    [n & 3, n >> 2 & 0x3f, n >> 8 & 0x3f, n >> 14 & 0x3f, n >> 20 & 0xf].map(|v| v as u8)
}

/// Applies the global values to the keys that do not have their own, as the firmware does.
fn travels(global: [u8; 5], key: [u8; 5]) -> Option<Travel> {
    let or = |i: usize| if key[i] == 0 { global[i] } else { key[i] };
    let down = or(2);
    let up = if key[3] != 0 { key[3] } else if global[3] != 0 { global[3] } else { global[2] };
    (key[4] == 0).then(|| Travel { act: or(1), rapid: or(0) == 2, down, up })
}

fn to_hsv(c: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = c.map(|v| v as f64);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    if d == 0.0 {
        return [0, 0, max as u8];
    }
    let h = if max == r { (g - b) / d } else if max == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
    [(h.rem_euclid(6.0) * 256.0 / 6.0).round() as u16 as u8, (255.0 * d / max).round() as u8, max as u8]
}

fn to_rgb([h, s, v]: [u8; 3]) -> [u8; 3] {
    let (h, s, v) = (h as f64 * 6.0 / 256.0, s as f64 / 255.0, v as f64);
    [5.0, 3.0, 1.0].map(|n: f64| {
        let k = (n + h).rem_euclid(6.0);
        (v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)).round() as u8
    })
}

impl<I: Io> Via<I> {
    /// The answer to a command, or `None` if the firmware does not know it.
    fn kc(&self, req: &[u8]) -> Result<Option<[u8; LEN]>> {
        let r = self.exchange(req, 2)?;
        Ok((r[0] != UNHANDLED && r[2] == 0).then_some(r))
    }

    fn kc_set(&self, req: &[u8]) -> Result<()> {
        self.kc(req)?.map_or_else(|| Err(Error::Rejected("unsupported command".into())), |_| Ok(()))
    }

    fn kc_flags(&self) -> Result<u8> {
        Ok(self.kc(&[MISC, misc::INFO])?.map_or(0, |r| r[5]))
    }

    fn kc_features(&self) -> Result<u8> {
        let r = self.exchange(&[FEATURES], 1)?;
        Ok(if r[0] == UNHANDLED { 0 } else { r[2] })
    }

    fn kc_pairs(&self) -> Result<Vec<[u8; 3]>> {
        let Some(info) = self.kc(&[MISC, misc::PAIR_INFO])? else { return Ok(vec![]) };
        let mut out = vec![];
        while out.len() < info[3] as usize {
            let n = (info[3] - out.len() as u8).min(PER_REPLY);
            // The state of the answer overwrites the start of the request.
            let r = self.exchange(&[MISC, misc::PAIRS, out.len() as u8, n], 2)?;
            if r[0] == UNHANDLED || r[2] != 0 {
                return Ok(vec![]);
            }
            out.extend(r[3..3 + n as usize * 3].as_chunks::<3>().0);
        }
        Ok(out)
    }

    /// `None` if it is not a hall-effect keyboard or its profile is not the expected one.
    fn kc_analog(&self, l: &Layout) -> Result<Option<Analog>> {
        // Keys to change go as three bytes per row.
        if self.kc_features()? & HAS_ANALOG == 0 || l.rows > 8 || l.cols > 24 {
            return Ok(None);
        }
        // These two do not answer with a state in the third byte.
        let version = self.exchange(&[ANALOG, analog::VERSION], 2)?;
        let info = self.exchange(&[ANALOG, analog::INFO], 2)?;
        let [_, _, profile, profiles, lo, hi, advanced, pairs, ..] = info;
        let keys = l.rows as usize * l.cols as usize;
        let start = 4 * (keys + 1) + advanced as usize * ADVANCED;
        let end = start + pairs as usize * PAIR_SIZE;
        if version[0] == UNHANDLED || version[2] != ANALOG_VERSION || info[0] == UNHANDLED || profile >= profiles || u16::from_le_bytes([lo, hi]) as usize != end + NAME + 2 {
            return Ok(None);
        }
        let mut raw = vec![];
        while raw.len() < end {
            let n = RAW.min(end - raw.len());
            let [lo, hi] = (raw.len() as u16).to_le_bytes();
            let r = self.exchange(&[ANALOG, analog::RAW, profile, lo, hi, n as u8], 6)?;
            if r[0] == UNHANDLED {
                return Ok(None);
            }
            raw.extend(&r[6..6 + n]);
        }
        let global = unpack(&raw);
        let keys = raw[4..4 * (keys + 1)].chunks(4).map(|b| travels(global, unpack(b))).collect();
        let id = |b: u8| (b & 7) * l.cols + (b >> 3) + 1;
        let pairs = raw[start..end].as_chunks::<3>().0.iter().map(|[a, b, mode]| [*mode, id(*a), id(*b)]).collect();
        Ok(Some(Analog { profile, profiles, keys, pairs }))
    }

    fn kc_colors(&self, l: &Layout) -> Result<Option<Colors>> {
        if self.kc_features()? & HAS_COLORS == 0 {
            return Ok(None);
        }
        let Some(count) = self.kc(&[RGB, rgb::COUNT])?.map(|r| r[3]) else { return Ok(None) };
        let mut colors = vec![];
        while colors.len() < count as usize {
            let n = (count - colors.len() as u8).min(PER_REPLY);
            let Some(r) = self.kc(&[RGB, rgb::COLORS, colors.len() as u8, n])? else { return Ok(None) };
            colors.extend(r[3..3 + n as usize * 3].as_chunks::<3>().0);
        }
        let mut out = vec![];
        for row in 0..l.rows {
            let Some(r) = self.kc(&[RGB, rgb::INDEX, row, 0xff, 0xff, 0xff])? else { return Ok(None) };
            for p in l.keys.iter().filter(|p| p.row == row && p.col < 24) {
                if let Some(c) = colors.get(r[3 + p.col as usize] as usize) {
                    out.push((l.id(p), r[3 + p.col as usize], *c));
                }
            }
        }
        Ok(Some(out))
    }

    fn pair_settings(&self, prefix: &str, pairs: &[[u8; 3]], keys: &[Key], modes: &[&str], out: &mut Vec<Setting>) {
        let known = |id: u8| keys.iter().any(|k| k.id == id);
        let [first, second, ..] = keys else { return };
        // Those in use and one more to add.
        let shown = pairs.iter().rposition(|p| p[0] != 0).map_or(1, |i| i + 2).min(pairs.len());
        for (n, [mode, a, b]) in (1..).zip(&pairs[..shown]) {
            let id = intern(&format!("{PAIR}{prefix}{n}"));
            let on = *mode != 0;
            if on && !(known(*a) && known(*b)) {
                continue;
            }
            // The firmware may forget the keys of a pair that is off.
            let [a, b] = if on { [*a, *b] } else { self.pairs.get(id).copied().unwrap_or([first.id, second.id]) };
            out.push(Setting { id, group: "Keys", label: format!("Opposite keys {n}"), kind: Kind::KeyPair { keys: keys.to_vec() }, value: json!({"on": on, "a": a, "b": b}), help: if n == 1 { "Some games, such as Counter-Strike 2, kick you from the match for using it." } else { "" } });
            if on {
                let options = (1..).zip(modes).map(|(v, l)| opt(v, *l)).collect();
                out.push(Setting { id: intern(&format!("{PAIR_MODE}{prefix}{n}")), group: "Keys", label: format!("Opposite keys {n}: when both are held"), kind: Kind::Choice { options }, value: json!(mode), help: "" });
            }
        }
    }

    pub fn read_keychron(&mut self, out: &mut Vec<Setting>) -> Result<()> {
        let flags = self.kc_flags()?;
        let mut s = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        if flags & HAS_RATE != 0
            && let Some(r) = self.kc(&[MISC, misc::RATE])?
        {
            let options = (0..7).filter(|d| r[4] >> d & 1 == 1).map(|d| opt(d, format!("{} Hz", 8000 >> d))).collect();
            s(RATE, "Performance", "Polling rate", Kind::Choice { options }, json!(r[3]), "");
        }
        if flags & HAS_DEBOUNCE != 0
            && let Some(r) = self.kc(&[MISC, misc::DEBOUNCE])?
        {
            s(DEBOUNCE, "Performance", "Debounce method", Kind::Choice { options: (0..).zip(DEBOUNCES).map(|(v, l)| opt(v, l)).collect() }, json!(r[4]), "Instant methods respond sooner, but electrical noise can cause false presses.");
            s(DEBOUNCE_TIME, "Performance", "Debounce time", Kind::Range { min: 0.0, max: 127.0, step: 1.0, unit: "ms" }, json!(r[5]), "");
        }
        if flags & HAS_NKRO != 0
            && let Some(r) = self.kc(&[MISC, misc::NKRO])?.filter(|r| r[3] & 2 != 0)
        {
            s(NKRO, "Performance", "N-key rollover", Kind::Toggle, json!(r[3] & 1 == 1), "");
        }
        if flags & HAS_SLEEP != 0
            && let Some(r) = self.kc(&[MISC, misc::SLEEP])?
        {
            let seconds = |min| Kind::Range { min, max: 65535.0, step: 1.0, unit: "s" };
            s(LIGHTS_OFF, "Power", "Turn off the lights when idle after", seconds(5.0), json!(u16::from_le_bytes([r[3], r[4]])), "Only when wireless.");
            s(SLEEP, "Power", "Sleep when idle after", seconds(60.0), json!(u16::from_le_bytes([r[5], r[6]])), "Only when wireless.");
        }
        if flags & HAS_PAIRS != 0 {
            let keys: Vec<Key> = usages::all().iter().map(|u| Key::new(u.key, intern(&u.label), 0u8, 0.0, 1.0)).collect();
            self.pair_settings("", &self.kc_pairs()?, &keys, &PAIR_MODES, out);
        }
        let Some(l) = &self.layout else { return Ok(()) };
        let codes = self.layer(l, 0)?.unwrap_or_default();
        let keys: Vec<Key> = l.keys.iter().map(|p| l.key(p, codes.get(l.id(p) as usize - 1).map_or("·", |c| l.label(p, *c)))).collect();
        if let Some(a) = self.kc_analog(l)? {
            let mm = |v: u8| v as f64 / 10.0;
            let options = (0..a.profiles).map(|p| opt(p, format!("Profile {}", p + 1))).collect();
            out.push(Setting { id: PROFILE, group: "Keyboard memory", label: "Active onboard profile".into(), kind: Kind::Choice { options }, value: json!(a.profile), help: "" });
            let own = |k: &Key| a.keys[k.id as usize - 1];
            let value: Map<String, Value> = keys.iter().filter_map(|k| own(k).map(|t| (k.id.to_string(), json!({"act": mm(t.act), "rt": t.rapid, "down": mm(t.down), "up": mm(t.up)})))).collect();
            let kind = Kind::KeyTravel { keys: keys.iter().filter(|k| own(k).is_some()).cloned().collect(), max: 3.9 };
            out.push(Setting { id: intern(&format!("{TRAVEL}{}", a.profile)), group: "Keys", label: "Actuation and Rapid Trigger".into(), kind, value: value.into(), help: "Keys with an advanced function set in Keychron's program are not shown." });
            self.pair_settings(&format!("{}_", a.profile), &a.pairs, &keys, &DEPTH_MODES, out);
        }
        if let Some(colors) = self.kc_colors(l)? {
            let value: Map<String, Value> = colors.iter().map(|(id, led, c)| {
                let sent = self.colors.get(led).filter(|rgb| to_hsv(**rgb) == *c);
                (id.to_string(), json!(hex(sent.unwrap_or(&to_rgb(*c)))))
            }).collect();
            let custom = EffectOpt { value: "custom", label: "Per key", keys: true, ..Default::default() };
            let kind = Kind::Effect { options: vec![custom], keys: keys.into_iter().filter(|k| value.contains_key(&k.id.to_string())).collect() };
            out.push(Setting { id: COLORS, group: "Key lights", label: "Key colors".into(), kind, value: json!({"effect": "custom", "keys": value}), help: "Seen while the keyboard uses its per-key effect. The brightness is the general one." });
            if let Some(r) = self.kc(&[RGB, rgb::TYPE])? {
                out.push(Setting { id: COLOR_EFFECT, group: "Key lights", label: "Movement of the key colors".into(), kind: Kind::Choice { options: (0..).zip(COLOR_EFFECTS).map(|(v, l)| opt(v, l)).collect() }, value: json!(r[3]), help: "" });
            }
        }
        Ok(())
    }

    pub fn write_keychron(&mut self, id: &str, v: &Value) -> Result<()> {
        let flags = self.kc_flags()?;
        let has = |bit| flags & bit != 0;
        let within = |min: f64, max: f64| number(v, min, max).map(|n| n.round() as u16);
        let choice = |n: usize| v.as_u64().filter(|v| *v < n as u64).map(|v| v as u8).ok_or(Error::Invalid("unknown option".into()));
        match id {
            RATE if has(HAS_RATE) => {
                let Some(now) = self.kc(&[MISC, misc::RATE])? else { return missing() };
                let div = choice(7)?;
                if now[4] >> div & 1 == 0 { invalid("unknown option") } else { self.kc_set(&[MISC, misc::RATE + 1, div]) }
            }
            DEBOUNCE | DEBOUNCE_TIME if has(HAS_DEBOUNCE) => {
                let Some(now) = self.kc(&[MISC, misc::DEBOUNCE])? else { return missing() };
                let (kind, time) = if id == DEBOUNCE { (choice(DEBOUNCES.len())?, now[5]) } else { (now[4], within(0.0, 127.0)? as u8) };
                self.kc_set(&[MISC, misc::DEBOUNCE + 1, kind, time])
            }
            NKRO if has(HAS_NKRO) => {
                let Some(on) = v.as_bool() else { return invalid("expected true or false") };
                self.kc_set(&[MISC, misc::NKRO + 1, on as u8])
            }
            LIGHTS_OFF | SLEEP if has(HAS_SLEEP) => {
                let Some(r) = self.kc(&[MISC, misc::SLEEP])? else { return missing() };
                let mut now = [[r[3], r[4]], [r[5], r[6]]];
                now[(id == SLEEP) as usize] = within(if id == SLEEP { 60.0 } else { 5.0 }, 65535.0)?.to_le_bytes();
                self.kc_set(&[&[MISC, misc::SLEEP + 1][..], &now.concat()].concat())
            }
            // Those of an analog profile have its number too.
            _ if id.strip_prefix(PAIR_MODE).or_else(|| id.strip_prefix(PAIR)).is_some_and(|n| !n.contains('_')) && has(HAS_PAIRS) => {
                let (n, pair, keys) = self.changed_pair("", id, v, &self.kc_pairs()?, &PAIR_MODES)?;
                self.kc_set(&[&[MISC, misc::PAIRS + 1, n, 1][..], &pair].concat())?;
                self.pairs.extend(keys);
                self.kc_set(&[MISC, misc::PAIR_SAVE])
            }
            _ => self.write_keychron_keys(id, v),
        }
    }

    /// Settings that need to know where each key is.
    fn write_keychron_keys(&mut self, id: &str, v: &Value) -> Result<()> {
        let Some(l) = &self.layout else { return missing() };
        if id == COLOR_EFFECT || id == COLORS {
            let Some(now) = self.kc_colors(l)? else { return missing() };
            if id == COLOR_EFFECT {
                let Some(n) = v.as_u64().filter(|n| *n < COLOR_EFFECTS.len() as u64) else { return invalid("unknown effect") };
                return self.kc_set(&[RGB, rgb::TYPE + 1, n as u8]);
            }
            let Some(keys) = v["keys"].as_object().filter(|_| v["effect"] == "custom") else { return invalid("expected one color per key") };
            let mut leds = vec![];
            for (key, c) in keys {
                let Some((_, led, old)) = now.iter().find(|(id, ..)| id.to_string() == *key) else { return invalid("unknown key") };
                let c = color(c)?;
                leds.push((*led, c, to_hsv(c) != *old));
            }
            for (led, c, changed) in leds {
                if changed {
                    self.kc_set(&[&[RGB, rgb::COLORS + 1, led, 1][..], &to_hsv(c)].concat())?;
                }
                self.colors.insert(led, c);
            }
            return Ok(());
        }
        let Some(a) = self.kc_analog(l)? else { return missing() };
        if id == PROFILE {
            let Some(n) = v.as_u64().filter(|n| *n < a.profiles as u64) else { return invalid("unknown profile") };
            return self.kc_set(&[ANALOG, analog::SELECT, n as u8]);
        }
        if id.starts_with(PAIR) {
            let (n, [mode, x, y], keys) = self.changed_pair(&format!("{}_", a.profile), id, v, &a.pairs, &DEPTH_MODES)?;
            let at = |id: u8| l.keys.iter().find(|p| l.id(p) == id).map(|p| [p.row, p.col]).ok_or(Error::Invalid("unknown key".into()));
            let ([r1, c1], [r2, c2]) = (at(x)?, at(y)?);
            self.kc_set(&[ANALOG, analog::PAIR, a.profile, r1, c1, r2, c2, n, mode])?;
            self.pairs.extend(keys);
            return self.kc_set(&[ANALOG, analog::SAVE, a.profile]);
        }
        if id.strip_prefix(TRAVEL).is_none_or(|p| p != a.profile.to_string()) {
            return if id.starts_with(TRAVEL) { invalid("that profile is not the active one") } else { missing() };
        }
        let Some(changes) = v.as_object() else { return invalid("expected an object") };
        // Keys that end up the same go together.
        let mut groups: Vec<(Travel, [[u8; 3]; 8])> = vec![];
        for (key, fields) in changes {
            let Some(p) = l.keys.iter().find(|p| l.id(p).to_string() == *key) else { return invalid("unknown key") };
            let (Some(old), Some(fields)) = (a.keys[l.id(p) as usize - 1], fields.as_object()) else { return invalid("expected one object per key") };
            let mut t = old;
            for (f, v) in fields {
                let tenths = || number(v, 0.1, 3.9).map(|n| (n * 10.0).round() as u8);
                match f.as_str() {
                    "act" => t.act = tenths()?,
                    "down" => t.down = tenths()?,
                    "up" => t.up = tenths()?,
                    "rt" => t.rapid = v.as_bool().ok_or(Error::Invalid("rt must be true or false".into()))?,
                    _ => return invalid("unknown field"),
                }
            }
            if t == old {
                continue;
            }
            if groups.iter().all(|g| g.0 != t) {
                groups.push((t, [[0; 3]; 8]));
            }
            if let Some((_, rows)) = groups.iter_mut().find(|g| g.0 == t) {
                rows[p.row as usize][p.col as usize / 8] |= 1 << (p.col % 8);
            }
        }
        for (t, rows) in &groups {
            let mode = 1 + t.rapid as u8;
            self.kc_set(&[&[ANALOG, analog::TRAVEL, a.profile, mode, t.act, t.down, t.up, 0][..], &rows.concat()].concat())?;
        }
        if groups.is_empty() { Ok(()) } else { self.kc_set(&[ANALOG, analog::SAVE, a.profile]) }
    }

    /// Position of the pair, its new mode and keys, and the keys to remember under each setting.
    #[allow(clippy::type_complexity)]
    fn changed_pair(&self, prefix: &str, id: &str, v: &Value, pairs: &[[u8; 3]], modes: &[&str]) -> Result<(u8, [u8; 3], Option<(&'static str, [u8; 2])>)> {
        let mode = id.strip_prefix(PAIR_MODE);
        let Some((n, now)) = mode.or_else(|| id.strip_prefix(PAIR)).and_then(|s| s.strip_prefix(prefix)).and_then(|n| n.parse::<u8>().ok()).and_then(|n| Some((n.checked_sub(1)?, pairs.get(n as usize - 1)?))) else { return missing() };
        if mode.is_some() {
            let Some(m) = v.as_u64().filter(|m| (1..=modes.len() as u64).contains(m) && now[0] != 0) else { return invalid("unknown option") };
            return Ok((n, [m as u8, now[1], now[2]], None));
        }
        let key = |f: &str| v[f].as_u64().and_then(|k| u8::try_from(k).ok()).filter(|k| *k > 0);
        let (Some(on), Some(a), Some(b)) = (v["on"].as_bool(), key("a"), key("b")) else { return invalid("expected two keys") };
        if a == b {
            return invalid("the two keys must be different");
        }
        let mode = match (on, now[0]) {
            (false, _) => 0,
            (true, 0) => modes.iter().position(|m| *m == LAST_WINS).map_or(1, |i| i as u8 + 1),
            (true, m) => m,
        };
        Ok((n, [mode, a, b], Some((intern(id), [a, b]))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::via_layout;
    use std::cell::RefCell;

    const ROWS: usize = 2;
    const COLS: usize = 3;
    const PAIRS: usize = 2;
    const PAIRS_AT: usize = 4 * (ROWS * COLS + 1) + ADVANCED;
    const END: usize = PAIRS_AT + PAIRS * PAIR_SIZE;

    struct State {
        flags: u8,
        features: u8,
        debounce: [u8; 2],
        rate: u8,
        nkro: u8,
        sleep: [u8; 4],
        pairs: [[u8; 3]; 11],
        profile: u8,
        raw: [[u8; END]; 3],
        colors: [[u8; 3]; 12],
        effect: u8,
        saved: Vec<(u8, u8)>,
        inbox: Vec<[u8; LEN]>,
    }
    /// Fake firmware with two rows and three columns.
    struct Fake(RefCell<State>);
    impl Io for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            let q: [u8; LEN] = b[1..].try_into().unwrap();
            let mut r = q;
            let mut ok = true;
            match q {
                [0x11, ..] => r[1] = 1,
                [0x12, _, at, n, ..] => r[4..4 + n as usize].copy_from_slice(&[0, 4, 0, 22, 0, 7, 0, 5, 0, 6, 0x7c, 0][at as usize..][..n as usize]),
                [FEATURES, ..] => r[1..4].copy_from_slice(&[0, s.features, 0]),
                [MISC, 1, ..] => r[2..6].copy_from_slice(&[0, 2, 0, s.flags]),
                [MISC, 5, ..] => r[2..6].copy_from_slice(&[0, 6, s.debounce[0], s.debounce[1]]),
                [MISC, 6, a, b, ..] => (r[2], ok, s.debounce) = (0, a < 7, [a, b]),
                [MISC, 7, ..] => r[2..4].copy_from_slice(&[0, 11]),
                [MISC, 8, at, n, ..] => {
                    r[3..3 + n as usize * 3].copy_from_slice(&s.pairs[at as usize..][..n as usize].concat());
                    r[2] = 0;
                }
                [MISC, 9, at, 1, m, a, b, ..] => (r[2], s.pairs[at as usize]) = (0, [m, a, b]),
                [MISC, 0x0a, ..] | [ANALOG, 0x1f, ..] => {
                    s.saved.push((q[0], q[2]));
                    r[2] = 0;
                }
                [MISC, 0x0b, ..] => r[3..7].copy_from_slice(&s.sleep),
                [MISC, 0x0c, ..] => (r[2], s.sleep) = (0, q[2..6].try_into().unwrap()),
                [MISC, 0x0d, ..] => r[3..5].copy_from_slice(&[s.rate, 0b1001000]),
                [MISC, 0x0e, d, ..] => (r[2], s.rate) = (0, d),
                [MISC, 0x12, ..] => r[3] = 2 | s.nkro,
                [MISC, 0x13, on, ..] => (r[2], s.nkro) = (0, on),
                [RGB, 5, ..] => r[3] = 12,
                [RGB, 6, row, 0xff, 0xff, 0xff, ..] => (r[2], r[3], r[4], r[5]) = (0, row * 3 + 2, row * 3 + 3, 0xff),
                [RGB, 7, ..] => r[3] = s.effect,
                [RGB, 8, e, ..] => (r[2], s.effect) = (0, e),
                [RGB, 9, at, n, ..] => {
                    r[3..3 + n as usize * 3].copy_from_slice(&s.colors[at as usize..][..n as usize].concat());
                    r[2] = 0;
                }
                [RGB, 0x0a, at, 1, h, c, v, ..] => (r[2], s.colors[at as usize]) = (0, [h, c, v]),
                [ANALOG, 1, ..] => r[2] = ANALOG_VERSION,
                [ANALOG, 0x10, ..] => r[2..8].copy_from_slice(&[s.profile, 3, (END + NAME + 2) as u8, 0, 1, PAIRS as u8]),
                [ANALOG, 0x11, p, ..] => (r[2], s.profile) = (0, p),
                [ANALOG, 0x12, p, at, 0, n, ..] => r[6..6 + n as usize].copy_from_slice(&s.raw[p as usize][at as usize..][..n as usize]),
                [ANALOG, 0x14, p, mode, act, down, up, 0, ..] => {
                    for k in 0..ROWS * COLS {
                        if q[8 + k / COLS * 3] >> (k % COLS) & 1 == 1 {
                            s.raw[p as usize][4 + k * 4..][..4].copy_from_slice(&key(mode, act, down, up, 0));
                        }
                    }
                    r[2] = 0;
                }
                [ANALOG, 0x16, p, r1, c1, r2, c2, n, mode, ..] => {
                    let pair = if mode == 0 { [0; 3] } else { [r1 | c1 << 3, r2 | c2 << 3, mode] };
                    s.raw[p as usize][PAIRS_AT + n as usize * 3..][..3].copy_from_slice(&pair);
                    r[2] = 0;
                }
                _ => r[0] = UNHANDLED,
            }
            if !ok {
                r[2] = 1;
            }
            // An unrequested notice arrives first.
            s.inbox.extend([r, [0xa4; LEN]]);
            Ok(())
        }
        fn read(&self, _: i32) -> Result<Option<[u8; LEN]>> {
            Ok(self.0.borrow_mut().inbox.pop())
        }
    }

    fn key(mode: u8, act: u8, down: u8, up: u8, advanced: u8) -> [u8; 4] {
        (mode as u32 | (act as u32) << 2 | (down as u32) << 8 | (up as u32) << 14 | (advanced as u32) << 20).to_le_bytes()
    }

    fn keyboard(flags: u8, features: u8) -> Via<Fake> {
        let mut raw = [0; END];
        raw[..12].copy_from_slice(&[key(1, 20, 3, 0, 0), key(0, 0, 0, 0, 0), key(2, 12, 5, 6, 0)].concat());
        raw[12..16].copy_from_slice(&key(0, 0, 0, 0, 3));
        let state = State { flags, features, debounce: [2, 5], rate: 3, nkro: 1, sleep: [0x2c, 1, 0x58, 2], pairs: [[0; 3]; 11], profile: 1, raw: [raw; 3], colors: [[0, 255, 255]; 12], effect: 0, saved: vec![], inbox: vec![] };
        let mut k = Via::new(Fake(RefCell::new(state)), (VID, 1), "x".into());
        k.version = 12;
        k.layout = via_layout::parse(&json!({"matrix": {"rows": ROWS, "cols": COLS}, "layouts": {"keymap": [["0,0", "0,1", "0,2"], ["1,0", "1,1", "1,2"]]}})).ok();
        k
    }

    fn value(k: &mut Via<Fake>, id: &str) -> Option<Value> {
        k.read().unwrap().into_iter().find(|s| s.id == id).map(|s| s.value)
    }

    fn check(k: &mut Via<Fake>, id: &str, v: Value) {
        k.write(id, &v).unwrap();
        assert_eq!(value(k, id), Some(v), "{id}");
    }

    #[test]
    fn general_settings() {
        let mut k = keyboard(HAS_DEBOUNCE | HAS_PAIRS | HAS_SLEEP | HAS_RATE | HAS_NKRO, 0);
        let all = k.read().unwrap();
        assert!(all.iter().any(|s| s.id == RATE && matches!(&s.kind, Kind::Choice { options } if options.iter().map(|o| &o.label[..]).collect::<Vec<_>>() == ["1000 Hz", "125 Hz"])));
        assert_eq!([DEBOUNCE, DEBOUNCE_TIME, NKRO, LIGHTS_OFF, SLEEP].map(|i| value(&mut k, i).unwrap()), [json!(2), json!(5), json!(true), json!(300), json!(600)]);
        for (id, v) in [(RATE, json!(6)), (DEBOUNCE, json!(4)), (DEBOUNCE_TIME, json!(20)), (NKRO, json!(false)), (LIGHTS_OFF, json!(30)), (SLEEP, json!(3600))] {
            check(&mut k, id, v);
        }
        assert_eq!(k.io.0.borrow().debounce, [4, 20]);
        for (id, v) in [(RATE, json!(0)), (DEBOUNCE, json!(7)), (DEBOUNCE_TIME, json!(128)), (NKRO, json!(1)), (SLEEP, json!(59)), (PROFILE, json!(0)), (COLORS, json!({})), ("kc_x", json!(1)), ("kc_pair_12", json!({"on": true, "a": 4, "b": 7})), ("kc_pair_0", json!({"on": true, "a": 4, "b": 7})), ("kc_pair_1", json!({"on": true, "a": 4, "b": 4})), ("kc_pair_mode_1", json!(2))] {
            assert!(matches!(k.write(id, &v), Err(Error::Invalid(_))), "{id}");
        }
    }

    #[test]
    fn key_pairs() {
        let mut k = keyboard(HAS_PAIRS, 0);
        check(&mut k, "kc_pair_1", json!({"on": true, "a": 4, "b": 7}));
        assert_eq!(k.io.0.borrow().pairs[0], [2, 4, 7], "by default the last one wins");
        check(&mut k, "kc_pair_mode_1", json!(5));
        check(&mut k, "kc_pair_2", json!({"on": true, "a": 22, "b": 26}));
        check(&mut k, "kc_pair_1", json!({"on": false, "a": 4, "b": 7}));
        assert_eq!((k.io.0.borrow().pairs[..2].to_vec(), k.io.0.borrow().saved.len()), (vec![[0, 4, 7], [2, 22, 26]], 4));
    }

    #[test]
    fn hall_effect() {
        let mut k = keyboard(0, HAS_ANALOG);
        let travel = value(&mut k, "kc_travel_1").unwrap();
        assert_eq!(travel["1"], json!({"act": 2.0, "rt": false, "down": 0.3, "up": 0.3}), "the global values");
        assert_eq!(travel["2"], json!({"act": 1.2, "rt": true, "down": 0.5, "up": 0.6}));
        assert_eq!(travel.get("3"), None, "advanced");
        k.write("kc_travel_1", &json!({"1": {"act": 3.9}, "2": {"act": 1.2}, "5": {"act": 3.9, "rt": false}, "6": {"rt": true, "up": 0.1}})).unwrap();
        let now = value(&mut k, "kc_travel_1").unwrap();
        assert_eq!([&now["1"], &now["5"], &now["6"], &now["2"]], [&json!({"act": 3.9, "rt": false, "down": 0.3, "up": 0.3}), &json!({"act": 3.9, "rt": false, "down": 0.3, "up": 0.3}), &json!({"act": 2.0, "rt": true, "down": 0.3, "up": 0.1}), &travel["2"]]);
        assert_eq!(k.io.0.borrow().saved, [(ANALOG, 1)]);

        check(&mut k, "kc_pair_1_1", json!({"on": true, "a": 1, "b": 6}));
        assert_eq!(k.io.0.borrow().raw[1][PAIRS_AT..][..3], [0, 1 | 2 << 3, 3]);
        check(&mut k, "kc_pair_mode_1_1", json!(6));
        check(&mut k, "kc_pair_1_1", json!({"on": false, "a": 1, "b": 6}));

        for (id, v) in [("kc_travel_0", json!({})), ("kc_travel_1", json!({"3": {"act": 1.0}})), ("kc_travel_1", json!({"7": {"act": 1.0}})), ("kc_travel_1", json!({"1": {"act": 4.0}})), ("kc_travel_1", json!({"1": {"rel": 1.0}})), ("kc_pair_0_1", json!({"on": true, "a": 1, "b": 2})), ("kc_pair_1_1", json!({"on": true, "a": 1, "b": 9})), (PROFILE, json!(3))] {
            assert!(matches!(k.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert_eq!(k.read().unwrap()[0].id, PROFILE);
        check(&mut k, PROFILE, json!(2));
        assert!(value(&mut k, "kc_travel_2").is_some() && k.reloads(PROFILE) && k.stored("kc_travel_2"));
    }

    #[test]
    fn another_matrix() {
        let mut k = keyboard(0, HAS_ANALOG);
        k.layout = via_layout::parse(&json!({"matrix": {"rows": 2, "cols": 4}, "layouts": {"keymap": [["0,0"]]}})).ok();
        assert_eq!(k.kc_analog(k.layout.as_ref().unwrap()).map(|a| a.is_none()), Ok(true));
    }

    #[test]
    fn key_colors() {
        let mut k = keyboard(0, HAS_COLORS);
        assert_eq!(value(&mut k, COLORS), Some(json!({"effect": "custom", "keys": {"1": "#ff0000", "2": "#ff0000", "4": "#ff0000", "5": "#ff0000"}})), "keys without light do not appear");
        k.write(COLORS, &json!({"effect": "custom", "keys": {"5": "#123457"}})).unwrap();
        assert_eq!(value(&mut k, COLORS).unwrap()["keys"]["5"], json!("#123457"));
        assert_eq!(k.io.0.borrow().colors[6], to_hsv([0x12, 0x34, 0x57]));
        check(&mut k, COLOR_EFFECT, json!(4));
        for v in [json!({"effect": "custom", "keys": {"3": "#123457"}}), json!({"effect": "custom", "keys": {"1": "red"}}), json!({"keys": {}}), json!(null)] {
            assert!(matches!(k.write(COLORS, &v), Err(Error::Invalid(_))), "{v}");
        }
    }

    #[test]
    fn color_conversion() {
        for c in [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255], [0, 0, 0], [255, 128, 0], [12, 200, 99], [255, 0, 1]] {
            assert!(to_rgb(to_hsv(c)).iter().zip(c).all(|(a, b)| a.abs_diff(b) <= 4), "{c:?} {:?}", to_rgb(to_hsv(c)));
        }
    }

    #[test]
    fn what_is_offered_and_only_that() {
        for features in [0, HAS_ANALOG, HAS_COLORS] {
            // Assigning keys is tried in `via`.
            crate::fuzz::contract(&mut keyboard(HAS_DEBOUNCE | HAS_PAIRS | HAS_SLEEP | HAS_RATE | HAS_NKRO, features), &["keymap"]);
        }
    }
}
