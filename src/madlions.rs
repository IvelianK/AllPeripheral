// SPDX-FileCopyrightText: 2026 Nasir A.
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the original's MIT license: THIRD_PARTY.md.
//! Madlions hall-effect keyboards: VIA with a channel of their own for actuation, Rapid Trigger, lights and modes.
//! Protocol follows madlions-control (MIT).
//!
//! Actuation and lights are applied without saving them, so they do not wear the memory.

use crate::device::*;
use crate::via::{Io, LEN, UNHANDLED, Via};
use crate::via_layout::{Layout, Place};
use serde_json::{Map, Value, json};

const VID: u16 = 0x373b;
/// The only protocol version these layouts are known for.
const VERSION: u16 = 9;
const GET: u8 = 2;
const SET: u8 = 3;
const CHANNEL: u8 = 0x96;
const DEAD_ZONE: u8 = 0x0b;
const ACTUATION: u8 = 0x0d;
const RAPID: u8 = 0x0e;
const MODES: u8 = 0x11;
const FULL_PRESS: u8 = 0x1d;
const GAME: u8 = 0x1e;
const SET_LIGHT: u8 = 7;
const GET_LIGHT: u8 = 8;
const LIGHT: u8 = 0x41;
/// The firmware ignores a higher one.
const MAX_LIGHT: u8 = 210;
/// Hundredths of a millimeter.
const MAX_TRAVEL: f64 = 3.4;

/// Product, name and columns.
pub const BOARDS: &[(u16, &str, u8)] = &[
    (0x1053, "Madlions MAD60 HE", 14),
    (0x1054, "Madlions MAD60 HE RGB", 14),
    (0x1055, "Madlions MAD60 HE Ultra", 14),
    (0x1056, "Madlions MAD60 HE Limited", 14),
    (0x105d, "Madlions MAD60", 14),
    (0x10ad, "Madlions MAD60 Pro", 14),
    (0x1120, "Madlions MAD60 HE V2", 14),
    (0x10f6, "Madlions MAD Light 60 HE", 14),
    (0x110b, "Madlions MAD63 HE", 14),
    (0x112a, "Madlions Z60", 14),
    (0x1057, "Madlions MAD68 HE", 15),
    (0x1058, "Madlions MAD68 HE RGB", 15),
    (0x1059, "Madlions MAD68 HE Ultra", 15),
    (0x105a, "Madlions MAD68 HE Limited", 15),
    (0x10a7, "Madlions MAD68 R", 15),
    (0x10d6, "Madlions MAD68 Pro", 15),
    (0x1123, "Madlions MAD68 HE V2", 15),
    (0x1144, "Madlions MAD Light 68 HE", 15),
    (0x1136, "Madlions Z68", 15),
    (0x1139, "Madlions MAG68", 15),
    (0x10a3, "Madlions FIRE68", 15),
    (0x10a9, "Madlions FIRE68", 15),
    (0x10aa, "Madlions FIRE68 Pro", 15),
    (0x10a4, "Madlions FIRE68 Ultra", 15),
    (0x10ab, "Madlions FIRE68 Ultra", 15),
];

/// Width of each column's key, in quarters; 0 where there is none.
const LAYOUT_60: [[u8; 14]; 5] = [
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 8],
    [6, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 6],
    [7, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 9],
    [9, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 11],
    [5, 5, 5, 0, 0, 0, 25, 0, 0, 0, 5, 5, 5, 5],
];
const LAYOUT_65: [[u8; 15]; 5] = [
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 8, 4],
    [6, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 6, 4],
    [7, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 0, 9, 4],
    [9, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 7, 4, 4],
    [5, 5, 5, 0, 0, 0, 25, 0, 0, 4, 4, 4, 4, 4, 4],
];

const fn effect(value: &'static str, label: &'static str, colors: u8) -> EffectOpt {
    EffectOpt { value, label, colors, speed: false, direction: false, keys: false, exact: false }
}
const EFFECTS: &[(u8, EffectOpt)] = &[
    (0, effect("off", "Off", 0)),
    (2, effect("static", "Static", 1)),
    (3, effect("focus", "Focus", 1)),
    (4, effect("rainbow_vertical", "Vertical rainbow", 1)),
    (5, effect("rainbow_horizontal", "Horizontal rainbow", 1)),
    (6, effect("breathing", "Breathing", 1)),
    (7, effect("ribbon_1", "Ribbon 1", 1)),
    (8, effect("ribbon_2", "Ribbon 2", 1)),
    (9, effect("belt_1", "Rotating belt 1", 1)),
    (11, effect("belt_2", "Rotating belt 2", 1)),
    (13, effect("spectrum", "Spectrum", 0)),
    (19, effect("swirl_1", "Color swirl 1", 0)),
    (23, effect("swirl_2", "Color swirl 2", 0)),
    (25, effect("christmas", "Christmas", 0)),
    (26, effect("spectrum_breathing", "Spectrum breathing", 1)),
    (28, effect("spectrum_floating", "Floating spectrum", 1)),
    (30, effect("digital_rain", "Digital rain", 0)),
    (31, effect("reactive", "Reactive", 1)),
    (36, effect("cross", "Cross", 1)),
    (39, effect("reactive_rainbow", "Reactive rainbow", 0)),
];

const TRAVEL: &str = "mad_travel";
const TOP: &str = "mad_dead_zone_top";
const BOTTOM: &str = "mad_dead_zone_bottom";
const EFFECT: &str = "mad_effect";
const SPEED: &str = "mad_speed";
const BRIGHTNESS: &str = "mad_brightness";
/// Setting, command, position within its value and label.
const TOGGLES: [(&str, u8, usize, &str, &str); 6] = [
    ("mad_game", GAME, 0, "Game mode", ""),
    ("mad_full_press", FULL_PRESS, 0, "Bottom-out optimization", "A key that reaches the bottom counts as pressed, despite small differences between switches."),
    ("mad_nkro", MODES, 4, "N-key rollover", ""),
    ("mad_win_lock", MODES, 3, "Disable the Windows keys", ""),
    ("mad_wasd", MODES, 1, "Swap WASD and the arrows", ""),
    ("mad_mac", MODES, 2, "Mac layout", ""),
];

pub fn board(vid: u16, pid: u16) -> Option<(&'static str, Layout)> {
    let (_, name, cols) = BOARDS.iter().find(|b| vid == VID && b.0 == pid)?;
    let rows: Vec<&[u8]> = if *cols == 14 { LAYOUT_60.iter().map(|r| &r[..]).collect() } else { LAYOUT_65.iter().map(|r| &r[..]).collect() };
    let mut keys = vec![];
    for (row, widths) in (0..).zip(rows) {
        let mut x = 0.0;
        for (col, w) in (0..).zip(widths).filter(|(_, w)| **w > 0) {
            let w = *w as f32 / 4.0;
            keys.push(Place { row, col, x, y: row as f32, w, h: 1.0, knob: None });
            x += w;
        }
    }
    Some((name, Layout { rows: 5, cols: *cols, keys, encoders: vec![], menus: vec![] }))
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Travel {
    act: u16,
    rapid: bool,
    down: u16,
    up: u16,
}

fn mm(v: u16) -> f64 {
    v as f64 / 100.0
}

fn hundredths(v: &Value, min: f64, max: f64) -> Result<u16> {
    number(v, min, max).map(|n| (n * 100.0).round() as u16)
}

impl<I: Io> Via<I> {
    fn mad(&self, req: &[u8]) -> Result<[u8; LEN]> {
        let r = self.exchange(req, 3)?;
        if r[0] == UNHANDLED { Err(Error::Rejected("unsupported command".into())) } else { Ok(r) }
    }

    /// `size` bytes for each key of the matrix.
    fn mad_keys(&self, sub: u8, size: usize, count: u8) -> Result<Vec<u8>> {
        let mut out = vec![];
        for at in (0..count).step_by((LEN - 8) / size) {
            let n = ((LEN - 8) / size).min((count - at) as usize);
            let r = self.mad(&[GET, CHANNEL, sub, 0, 0, 0, at, n as u8])?;
            if r[5..8] != [0, at, n as u8] {
                return Err(Error::Rejected("unknown response".into()));
            }
            out.extend(&r[8..8 + n * size]);
        }
        Ok(out)
    }

    fn mad_travel(&self, l: &Layout) -> Result<Vec<Travel>> {
        let count = l.rows * l.cols;
        let (act, rapid) = (self.mad_keys(ACTUATION, 2, count)?, self.mad_keys(RAPID, 5, count)?);
        let word = |b: &[u8]| u16::from_be_bytes([b[0], b[1]]);
        Ok(act.chunks(2).zip(rapid.chunks(5)).map(|(a, r)| Travel { act: word(a), rapid: r[0] != 0, up: word(&r[1..]), down: word(&r[3..]) }).collect())
    }

    /// Effect, unknown, speed, color and brightness.
    fn mad_light(&self) -> Result<[u8; 7]> {
        let r = self.exchange(&[GET_LIGHT, LIGHT], 2)?;
        if r[0] == UNHANDLED { Err(Error::Rejected("unsupported command".into())) } else { Ok(std::array::from_fn(|i| r[2 + i])) }
    }

    pub fn read_madlions(&self, l: &Layout, out: &mut Vec<Setting>) -> Result<()> {
        let codes = self.layer(l, 0)?.unwrap_or_default();
        let travel = self.mad_travel(l)?;
        let keys: Vec<Key> = l.keys.iter().map(|p| l.key(p, codes.get(l.id(p) as usize - 1).map_or("·", |c| crate::via_keymap::label(*c)))).collect();
        let value: Map<String, Value> = keys.iter().map(|k| (k.id.to_string(), &travel[k.id as usize - 1])).map(|(id, t)| (id, json!({"act": mm(t.act), "rt": t.rapid, "down": mm(t.down), "up": mm(t.up)}))).collect();
        let mut s = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        s(TRAVEL, "Keys", "Actuation and Rapid Trigger", Kind::KeyTravel { keys, max: MAX_TRAVEL }, value.into(), "");
        let r = self.mad(&[GET, CHANNEL, DEAD_ZONE])?;
        for (i, id, label) in [(3, TOP, "Dead zone at the top"), (5, BOTTOM, "Dead zone at the bottom")] {
            s(id, "Keys", label, Kind::Range { min: 0.0, max: 0.5, step: 0.01, unit: "mm" }, json!(mm(u16::from_be_bytes([r[i], r[i + 1]]))), "");
        }
        for (id, sub, at, label, help) in TOGGLES {
            s(id, "Performance", label, Kind::Toggle, json!(self.mad(&[GET, CHANNEL, sub])?[3 + at] != 0), help);
        }
        let light = self.mad_light()?;
        let color = self.mad_color.filter(|(_, read)| *read == light[3..6]).map_or([light[3], light[4], light[5]], |(sent, _)| sent);
        let now = EFFECTS.iter().find(|(n, _)| *n == light[0]).map_or(Value::Null, |(_, e)| if e.colors > 0 { json!({"effect": e.value, "colors": [hex(&color)]}) } else { json!({"effect": e.value}) });
        s(EFFECT, "Lighting", "Effect", Kind::Effect { options: EFFECTS.iter().map(|e| e.1.clone()).collect(), keys: vec![] }, now, "");
        s(BRIGHTNESS, "Lighting", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, json!((light[6] as f64 * 100.0 / MAX_LIGHT as f64).round().min(100.0)), "");
        s(SPEED, "Lighting", "Speed", Kind::Range { min: 1.0, max: 255.0, step: 1.0, unit: "" }, json!(light[2]), "");
        Ok(())
    }

    /// `None` if it is not one of these settings.
    pub fn write_madlions(&mut self, id: &str, v: &Value) -> Option<Result<()>> {
        let l = self.layout.as_ref().filter(|_| id.starts_with("mad_") && board(self.ids.0, self.ids.1).is_some())?;
        if id == TRAVEL {
            return Some(self.put_travel(l, v));
        }
        Some(self.put_mad(id, v))
    }

    fn put_travel(&self, l: &Layout, v: &Value) -> Result<()> {
        let now = self.mad_travel(l)?;
        let Some(changes) = v.as_object() else { return invalid("expected an object") };
        let mut orders = vec![];
        for (key, fields) in changes {
            let Some(at) = l.keys.iter().map(|p| l.id(p)).find(|id| id.to_string() == *key).map(|id| id - 1) else { return invalid("unknown key") };
            let Some(fields) = fields.as_object() else { return invalid("expected one object per key") };
            let old = now[at as usize];
            let mut t = old;
            for (f, v) in fields {
                match f.as_str() {
                    "act" => t.act = hundredths(v, 0.05, MAX_TRAVEL)?,
                    "down" => t.down = hundredths(v, 0.05, MAX_TRAVEL)?,
                    "up" => t.up = hundredths(v, 0.05, MAX_TRAVEL)?,
                    "rt" => t.rapid = v.as_bool().ok_or(Error::Invalid("rt must be true or false".into()))?,
                    _ => return invalid("unknown field"),
                }
            }
            // After the number of keys goes whether to save it: 0 does not.
            let head = |sub| [SET, CHANNEL, sub, 0, 0, 0, at, 1, 0];
            if t.act != old.act {
                orders.push([&head(ACTUATION)[..], &t.act.to_be_bytes()].concat());
            }
            if (t.rapid, t.up, t.down) != (old.rapid, old.up, old.down) {
                orders.push([&head(RAPID)[..], &[t.rapid as u8], &t.up.to_be_bytes(), &t.down.to_be_bytes()].concat());
            }
        }
        orders.iter().try_for_each(|o| self.mad(o).map(|_| ()))
    }

    fn put_mad(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some((_, sub, at, ..)) = TOGGLES.iter().find(|t| t.0 == id) {
            let Some(on) = v.as_bool() else { return invalid("expected true or false") };
            let mut now: [u8; 5] = self.mad(&[GET, CHANNEL, *sub])?[3..8].try_into().unwrap_or_default();
            now[*at] = on as u8;
            let len = if *sub == MODES { 5 } else { 1 };
            return self.mad(&[&[SET, CHANNEL, *sub][..], &now[..len]].concat()).map(|_| ());
        }
        if id == TOP || id == BOTTOM {
            let mut now: [u8; 4] = self.mad(&[GET, CHANNEL, DEAD_ZONE])?[3..7].try_into().unwrap_or_default();
            now[if id == TOP { 0..2 } else { 2..4 }].copy_from_slice(&hundredths(v, 0.0, 0.5)?.to_be_bytes());
            return self.mad(&[&[SET, CHANNEL, DEAD_ZONE][..], &now].concat()).map(|_| ());
        }
        let mut light = self.mad_light()?;
        // What it returns is not what was sent: the color goes through a correction and must not go through it twice.
        if let Some((sent, _)) = self.mad_color.filter(|(_, read)| *read == light[3..6]) {
            light[3..6].copy_from_slice(&sent);
        }
        match id {
            EFFECT => {
                let Some((n, e)) = EFFECTS.iter().find(|(_, e)| v["effect"] == e.value) else { return invalid("unknown effect") };
                light[0] = *n;
                match &v["colors"] {
                    Value::Null => {}
                    Value::Array(c) if c.len() <= e.colors as usize => c.iter().try_for_each(|c| color(c).map(|c| light[3..6].copy_from_slice(&c)))?,
                    _ => return invalid("too many colors for this effect"),
                }
            }
            BRIGHTNESS => light[6] = (number(v, 0.0, 100.0)? * MAX_LIGHT as f64 / 100.0).round() as u8,
            SPEED => light[2] = number(v, 1.0, 255.0)?.round() as u8,
            _ => return invalid("unknown setting"),
        }
        light[6] = light[6].min(MAX_LIGHT);
        let send = |light: &[u8; 7]| self.exchange(&[&[SET_LIGHT, LIGHT][..], light].concat(), 2);
        // While off it ignores everything else: it has to be on to receive it.
        if light[0] == 0 {
            let mut on = light;
            on[0] = 2;
            send(&on)?;
        }
        send(&light)?;
        let read = self.mad_light()?;
        self.mad_color = Some(([light[3], light[4], light[5]], [read[3], read[4], read[5]]));
        Ok(())
    }
}

/// Whether its firmware is the known one.
pub fn supported(version: u16) -> bool {
    version == VERSION
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct State {
        act: [[u8; 2]; 75],
        rapid: [[u8; 5]; 75],
        modes: [u8; 5],
        dead: [u8; 4],
        single: [u8; 2],
        light: [u8; 7],
        writes: Vec<[u8; LEN]>,
        inbox: Vec<[u8; LEN]>,
    }
    struct Fake(RefCell<State>);
    impl Io for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            let q: [u8; LEN] = b[1..].try_into().unwrap();
            let mut r = q;
            if q[0] == SET || q[0] == SET_LIGHT {
                s.writes.push(q);
            }
            let (at, n) = (q[6] as usize, q[7] as usize);
            match q {
                [0x11, ..] => r[1] = 4,
                [0x12, ..] => {}
                [GET, CHANNEL, ACTUATION, ..] => r[8..8 + n * 2].copy_from_slice(&s.act[at..at + n].concat()),
                [GET, CHANNEL, RAPID, ..] => r[8..8 + n * 5].copy_from_slice(&s.rapid[at..at + n].concat()),
                [SET, CHANNEL, ACTUATION, 0, 0, 0, _, 1, 0, ..] => s.act[at] = q[9..11].try_into().unwrap(),
                [SET, CHANNEL, RAPID, 0, 0, 0, _, 1, 0, ..] => s.rapid[at] = q[9..14].try_into().unwrap(),
                [GET, CHANNEL, MODES, ..] => r[3..8].copy_from_slice(&s.modes),
                [SET, CHANNEL, MODES, ..] => s.modes = q[3..8].try_into().unwrap(),
                [GET, CHANNEL, DEAD_ZONE, ..] => r[3..7].copy_from_slice(&s.dead),
                [SET, CHANNEL, DEAD_ZONE, ..] => s.dead = q[3..7].try_into().unwrap(),
                [GET, CHANNEL, sub @ (FULL_PRESS | GAME), ..] => r[3] = s.single[(sub - FULL_PRESS) as usize],
                [SET, CHANNEL, sub @ (FULL_PRESS | GAME), on, ..] => s.single[(sub - FULL_PRESS) as usize] = on,
                [GET_LIGHT, LIGHT, ..] => {
                    r[2..9].copy_from_slice(&s.light);
                    // Its color correction.
                    r[5..8].iter_mut().for_each(|c| *c = (*c as u16 * *c as u16 / 255) as u8);
                }
                [SET_LIGHT, LIGHT, ..] if q[2] != 0 && q[8] <= MAX_LIGHT => s.light = q[2..9].try_into().unwrap(),
                [SET_LIGHT, LIGHT, ..] => s.light[0] = q[2],
                _ => r[0] = UNHANDLED,
            }
            s.inbox.push(r);
            Ok(())
        }
        fn read(&self, _: i32) -> Result<Option<[u8; LEN]>> {
            Ok(self.0.borrow_mut().inbox.pop())
        }
    }

    fn keyboard() -> Via<Fake> {
        let state = State { act: [[0, 150]; 75], rapid: [[0, 0, 50, 0, 40]; 75], modes: [7, 0, 0, 0, 1], dead: [0, 5, 0, 6], single: [1, 0], light: [2, 9, 128, 255, 0, 0, 105], writes: vec![], inbox: vec![] };
        let mut k = Via::new(Fake(RefCell::new(state)), (VID, 0x1058), "x".into());
        k.version = VERSION;
        k.layout = board(VID, 0x1058).map(|b| b.1);
        k.builtin = true;
        k
    }

    fn value(k: &mut Via<Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn layouts() {
        for (pid, ..) in BOARDS {
            let (_, l) = board(VID, *pid).unwrap();
            let end = if l.cols == 14 { 15.0 } else { 16.0 };
            for row in 0..5 {
                let last = l.keys.iter().rfind(|k| k.row == row).unwrap();
                assert!((last.x + last.w - end).abs() < 0.8, "{pid:04x} {row} {}", last.x + last.w);
            }
        }
        assert_eq!(board(VID, 0x1058).unwrap().1.keys.len(), 68);
        assert_eq!(board(VID, 0x1054).unwrap().1.keys.len(), 61);
        assert!(board(VID, 0x103f).is_none() && board(1, 0x1058).is_none());
    }

    #[test]
    fn keys() {
        let mut k = keyboard();
        assert_eq!(value(&mut k, TRAVEL)["1"], json!({"act": 1.5, "rt": false, "down": 0.4, "up": 0.5}));
        k.write(TRAVEL, &json!({"1": {"act": 0.05}, "75": {"rt": true, "up": 3.4}, "2": {"act": 1.5}})).unwrap();
        assert_eq!(value(&mut k, TRAVEL)["75"], json!({"act": 1.5, "rt": true, "down": 0.4, "up": 3.4}));
        assert_eq!((k.io.0.borrow().act[0], k.io.0.borrow().writes.len()), ([0, 5], 2), "only what changes");
        for v in [json!({"1": {"act": 3.5}}), json!({"1": {"rel": 1.0}}), json!({"43": {"act": 1.0}}), json!({"76": {"act": 1.0}}), json!(null)] {
            assert!(matches!(k.write(TRAVEL, &v), Err(Error::Invalid(_))), "{v}");
        }
    }

    #[test]
    fn modes_and_lights() {
        let mut k = keyboard();
        for (id, v) in [("mad_game", json!(true)), ("mad_full_press", json!(false)), ("mad_nkro", json!(false)), ("mad_mac", json!(true)), (TOP, json!(0.5)), (BOTTOM, json!(0.0)), (BRIGHTNESS, json!(100.0)), (SPEED, json!(200)), (EFFECT, json!({"effect": "breathing", "colors": ["#804020"]})), (EFFECT, json!({"effect": "off"}))] {
            k.write(id, &v).unwrap();
            assert_eq!(value(&mut k, id), v, "{id}");
        }
        assert_eq!((k.io.0.borrow().modes, k.io.0.borrow().dead), ([7, 0, 1, 0, 0], [0, 50, 0, 0]));
        k.write(BRIGHTNESS, &json!(50)).unwrap();
        assert_eq!(k.io.0.borrow().light, [0, 9, 200, 0x80, 0x40, 0x20, 105], "the color is not corrected twice, even while off");
        for (id, v) in [("mad_game", json!(1)), (TOP, json!(0.6)), (SPEED, json!(0)), (EFFECT, json!({"effect": "off", "colors": ["#ffffff"]})), (EFFECT, json!({"effect": "x"})), ("mad_x", json!(1))] {
            assert!(matches!(k.write(id, &v), Err(Error::Invalid(_))), "{id}");
        }
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut keyboard(), &["keymap", "keymap_2"]); // Assigning keys is tried in `via`.
    }
}
