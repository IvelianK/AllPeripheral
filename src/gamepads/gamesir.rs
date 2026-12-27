// SPDX-FileCopyrightText: 2026 broroeror
// SPDX-FileCopyrightText: 2026 Miguel Sanz
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! GameSir controllers that keep four profiles as a block of memory: Cyclone 2, G7 Pro 8K PC and Tarantula Pro 8K. Commands and
//! memory of the Cyclone 2 per gamesir-cyclone2-linux, and of the others per Deadband (both MIT).

use super::*;
use crate::{mice, usages};

const VID: u16 = 0x3537;
const PAGE: u16 = 0xfff0;
const REPORT: usize = 64;
/// Data in an answer.
const CHUNK: usize = 56;

const WRITE: u8 = 3;
const READ: u8 = 4;
const DATA: u8 = 5;
const SWITCH: u8 = 7;
const CURRENT: u8 = 11;
const PROFILE_IS: u8 = 12;
const HEARTBEAT: u8 = 0xf2;
/// The lights are common to the four profiles.
const LIGHTS: u8 = 0x20;

#[derive(Clone, Copy, PartialEq)]
enum Map {
    Cyclone,
    G7,
    Tarantula,
}

#[rustfmt::skip]
const MODELS: [(u16, &str, Map); 19] = [
    (0x101d, "GameSir Cyclone 2 (wired)", Map::Cyclone),
    (0x1053, "GameSir Cyclone 2 (wired)", Map::Cyclone),
    (0x0575, "GameSir Cyclone 2 (wired)", Map::Cyclone),
    (0x100b, "GameSir Cyclone 2 (receiver)", Map::Cyclone),
    (0x102a, "GameSir Cyclone 2 (receiver)", Map::Cyclone),
    (0x10c7, "GameSir G7 Pro 8K PC (wired)", Map::G7),
    (0x10c5, "GameSir G7 Pro 8K PC (wired)", Map::G7),
    (0x1032, "GameSir G7 Pro 8K PC (wired)", Map::G7),
    (0x10b7, "GameSir G7 Pro 8K PC (wired)", Map::G7),
    (0x1034, "GameSir G7 Pro 8K PC (wired)", Map::G7),
    (0x0913, "GameSir G7 Pro 8K PC (wired)", Map::G7),
    (0x10c8, "GameSir G7 Pro 8K PC (receiver)", Map::G7),
    (0x10c6, "GameSir G7 Pro 8K PC (receiver)", Map::G7),
    (0x1033, "GameSir G7 Pro 8K PC (receiver)", Map::G7),
    (0x10b9, "GameSir G7 Pro 8K PC (receiver)", Map::G7),
    (0x1035, "GameSir G7 Pro 8K PC (receiver)", Map::G7),
    (0x0914, "GameSir G7 Pro 8K PC (receiver)", Map::G7),
    (0x103d, "GameSir Tarantula Pro 8K", Map::Tarantula),
    (0x10ff, "GameSir Tarantula Pro 8K", Map::Tarantula),
];

const VIBRATION: usize = 0x20;
const RATE: usize = 0x2e;
const RATES: [u16; 6] = [250, 500, 1000, 2000, 4000, 8000];
/// The Tarantula has five blocks more of extra buttons, and after them everything goes this much further.
const SHIFT: usize = 5 * 0xa9;

const HAIR: [(&str, u8); 3] = [("Off", 0), ("Adaptive", 0x81), ("Fixed", 0x82)];
const GYRO_WHEN: [(&str, u8); 4] = [("Off", 0), ("While a button is held", 1), ("Each press of a button turns it on or off", 2), ("Always", 3)];
const GYRO_AS: [(&str, u8); 3] = [("Left stick", 1), ("Right stick", 2), ("Mouse", 4)];

/// Id, name, row, place, where it is and the code it has when it does its own function, if it does not go empty.
type Button = (u8, &'static str, u8, f32, usize, u8);
#[rustfmt::skip]
const COMMON: [Button; 13] = [
    (1, "↑", 1, 0.0, 0x42, 0), (2, "↓", 1, 2.0, 0x49, 0), (3, "←", 1, 4.0, 0x50, 0), (4, "→", 1, 6.0, 0x57, 0),
    (5, "LB", 0, 2.0, 0x5e, 0), (6, "RB", 0, 12.0, 0x65, 0), (7, "L3", 2, 0.0, 0x6c, 0), (8, "R3", 2, 14.0, 0x73, 0),
    (9, "A", 1, 8.0, 0x7a, 0), (10, "B", 1, 10.0, 0x81, 0), (11, "X", 1, 12.0, 0x88, 0), (12, "Y", 1, 14.0, 0x8f, 0),
    (15, "Share", 2, 8.0, 0xab, 0),
];
#[rustfmt::skip]
const CYCLONE: [Button; 6] = [
    (13, "View", 2, 4.0, 0x9d, 0), (14, "Menu", 2, 6.0, 0xa4, 0), (16, "LT", 0, 0.0, 0x1f5, 0), (17, "RT", 0, 14.0, 0x211, 0), (18, "L4", 0, 6.0, 0xb2, 0), (19, "R4", 0, 8.0, 0x151, 0),
];
const G7: [Button; 4] = [(18, "L4", 0, 6.0, 0xb2, 0x11), (19, "R4", 0, 8.0, 0x15b, 0x12), (20, "L5", 0, 4.0, 0x204, 0x1f), (21, "R5", 0, 10.0, 0x2ad, 0x20)];
#[rustfmt::skip]
const TARANTULA: [Button; 13] = [
    (13, "View", 2, 4.0, 0x9d, 0), (14, "Menu", 2, 6.0, 0xa4, 0), (16, "LT", 0, 0.0, 0x35f + SHIFT, 0), (17, "RT", 0, 14.0, 0x37f + SHIFT, 0), (18, "L4", 0, 6.0, 0xb2, 0x11), (19, "R4", 0, 8.0, 0x15b, 0x12),
    (22, "C1", 3, 0.0, 0x204, 0x1f), (23, "C2", 3, 2.0, 0x2ad, 0x20), (24, "C3", 3, 4.0, 0x356, 0x21), (25, "C4", 3, 6.0, 0x3ff, 0x22), (26, "T1", 3, 8.0, 0x4a8, 0x23), (27, "T2", 3, 10.0, 0x551, 0x24), (28, "T3", 3, 12.0, 0x5fa, 0x25),
];

/// Start of the texts of the functions: a key press, or any other code.
const COMBO: &str = "0002";
const KEY: u32 = 2 << 16;
const CODE: u32 = 1 << 16;
const NOTHING: u8 = 0xff;
#[rustfmt::skip]
const TARGETS: [(&str, &str, u8); 32] = [
    ("Special", "Off", NOTHING),
    ("Buttons", "A", 9), ("Buttons", "B", 10), ("Buttons", "X", 11), ("Buttons", "Y", 12), ("Buttons", "LB", 5), ("Buttons", "RB", 6), ("Buttons", "LT", 19), ("Buttons", "RT", 20), ("Buttons", "L3", 7), ("Buttons", "R3", 8),
    ("Buttons", "↑", 1), ("Buttons", "↓", 2), ("Buttons", "←", 3), ("Buttons", "→", 4), ("Buttons", "View", 14), ("Buttons", "Menu", 15), ("Buttons", "Share", 16),
    ("Mouse", "Left click", 200), ("Mouse", "Middle click", 201), ("Mouse", "Right click", 202), ("Mouse", "Forward", 203), ("Mouse", "Back", 204), ("Mouse", "Scroll up", 205), ("Mouse", "Scroll down", 206),
    ("Media", "Play/pause", 0x95), ("Media", "Stop", 0x96), ("Media", "Next track", 0x97), ("Media", "Previous track", 0x98), ("Media", "Volume up", 0x99), ("Media", "Volume down", 0x9a), ("Media", "Mute", 0x9b),
];
/// HID usage of each key, from code 50.
#[rustfmt::skip]
const KEYS: [u8; 99] = [
    0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45,
    0x35, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a,
    0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31,
    0x39, 0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0x28,
    0xe1, 0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xe5,
    0xe0, 0xe3, 0xe2, 0x2c, 0xe6, 0xe4,
    0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e, 0x52, 0x51, 0x50, 0x4f,
    0x53, 0x54, 0x55, 0x56, 0x57, 0x63, 0x58, 0x62, 0x59, 0x5a, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60, 0x61,
];
/// One that is not offered.
const UNKNOWN: u32 = 0xffff_ffff;

fn usage(code: u8) -> Option<u8> {
    KEYS.get(code.checked_sub(50)? as usize).copied()
}

fn code_of(usage: u8) -> Option<u8> {
    KEYS.iter().position(|k| *k == usage).map(|i| i as u8 + 50)
}

/// What a button does, from its switch and up to three codes.
fn function(own: u8, r: &[u8]) -> u32 {
    let codes: Vec<u8> = r[1..4].iter().copied().filter(|c| *c != 0).collect();
    match codes[..] {
        _ if r[0] & 1 == 0 => 0,
        [] => 0,
        [c] if c == own => 0,
        [c] if usage(c).is_none() => CODE | c as u32,
        _ => {
            let (mut mods, mut keys) = (0u32, vec![]);
            for c in codes {
                match usage(c) {
                    Some(u) if u >= usages::MODIFIERS => mods |= 1 << (u - usages::MODIFIERS),
                    Some(u) => keys.push(u),
                    None => return UNKNOWN,
                }
            }
            if keys.len() > 1 { UNKNOWN } else { KEY | mods << 8 | keys.first().map_or(0, |k| *k as u32) }
        }
    }
}

fn record(own: u8, code: u32) -> Result<[u8; 4]> {
    let [_, kind, a, b] = code.to_be_bytes();
    let mut codes = match kind {
        0 if own != 0 => vec![own],
        1 => vec![b],
        2 => {
            let mods = (0..8).filter(|i| a >> i & 1 != 0).map(|i| usages::MODIFIERS + i);
            let Some(codes) = mods.chain((b != 0).then_some(b)).map(code_of).collect::<Option<Vec<_>>>() else { return invalid("this controller does not have that key") };
            codes
        }
        _ => vec![],
    };
    if codes.len() > 3 {
        return invalid("this controller only presses three keys at once");
    }
    let on = !codes.is_empty() as u8;
    codes.resize(3, 0);
    Ok([on, codes[0], codes[1], codes[2]])
}

/// Color of each frame of the lights, from left to right: left grip, right grip, left stick, Home and right stick.
type Frame = [u32; 5];
const FLOW: [Frame; 5] = [
    [0x00ff00, 0xffff00, 0x0000ff, 0xff0000, 0xff0000], [0x0000ff, 0x00ff80, 0xff0000, 0xff8000, 0xffff00], [0x800080, 0x0000ff, 0xff80ff, 0xffff00, 0x00ff00],
    [0xff0000, 0xff0000, 0x808000, 0x14ff01, 0x0000ff], [0xff0000, 0x808000, 0x008000, 0x000fff, 0xff0080],
];
const RAINBOW: [Frame; 8] = [[0xff0000; 5], [0xffa500; 5], [0xffff00; 5], [0x00ff00; 5], [0x00ffff; 5], [0x0000ff; 5], [0xff00ff; 5], [0xff0000; 5]];
const PULSE: [Frame; 2] = [[0x8000ff, 0x8000ff, 0xff0000, 0xff00c8, 0xff0000], [0x0080ff, 0x0080ff, 0, 0x0080ff, 0]];
const STANDOFF: [Frame; 1] = [[0x0040ff, 0xff0500, 0x00b3ff, 0xffffff, 0xff0500]];
const ANIMATIONS: [(&str, &[Frame]); 5] = [("off", &[[0; 5]]), ("flow", &FLOW), ("spectrum", &RAINBOW), ("pulse", &PULSE), ("standoff", &STANDOFF)];

const fn effect(value: &'static str, label: &'static str, colors: u8, speed: bool) -> EffectOpt {
    EffectOpt { value, label, colors, speed, direction: false, keys: false, exact: true }
}
const EFFECTS: [EffectOpt; 6] = [
    effect("off", "Off", 0, false), effect("static", "Static", 1, false), effect("spectrum", "Color cycle", 0, true), effect("flow", "Flow", 0, true), effect("pulse", "Pulse", 0, true), effect("standoff", "Two sides", 0, false),
];
/// Around the button in the middle: one color for each quarter.
const RING: [EffectOpt; 4] = [effect("off", "Off", 0, false), effect("static", "Static", 4, false), effect("spectrum", "Rainbow", 0, false), effect("colorful", "Colorful", 0, false)];
const RING_CODES: [u8; 4] = [0, 1, 3, 4];
const QUARTERS: usize = 0x0c;
/// Kept the other way round: twenty less this.
const SPEEDS: [u8; 3] = [15, 10, 3];
const ANIMATION: usize = 124;
const SLEEPS: [u8; 5] = [0, 1, 5, 10, 20];

fn frames(list: &[Frame]) -> Vec<u8> {
    let mut out: Vec<u8> = list.iter().flatten().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]).collect();
    out.resize(ANIMATION - 4, 0);
    out
}

/// Vendor and product, and in which collection. The one with id 0575 is also a receiver of another with nothing connected.
fn model(d: &DeviceInfo) -> Option<&'static (u16, &'static str, Map)> {
    let cyclone = || d.product_string().is_some_and(|p| p.to_lowercase().contains("cyclone"));
    (d.vendor_id() == VID && d.usage_page() == PAGE && (d.product_id() != 0x0575 || cyclone())).then(|| MODELS.iter().find(|m| m.0 == d.product_id()))?
}

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    MODELS.iter().filter_map(|m| all.iter().find(|d| model(d).is_some_and(|f| f.0 == m.0))).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let m = all.iter().find(|d| d.path().to_string_lossy() == key).and_then(model).ok_or(Error::Offline)?;
    // Some have two interfaces like this one, and only one of them answers.
    let mut last = Error::Offline;
    for d in all.iter().filter(|d| model(d).is_some_and(|f| f.0 == m.0)) {
        let pad = Pad { io: open_path(api, d)?, pid: m.0, name: m.1, map: m.2 };
        match pad.profile() {
            Ok(_) => return Ok(vec![Box::new(pad)]),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, &'static str, Vec<&'static str>)> {
    MODELS.iter().map(|m| (VID, m.0, m.1, vec!["profile rate buttons vibration_left stick_left_start trigger_left_start gyro", if m.2 == Map::Tarantula { "buttons" } else { "battery effect sleep" }]))
}

#[cfg(test)]
pub const COUNT: usize = MODELS.len();

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    let m = MODELS[i];
    Box::new(Pad { io: port, pid: m.0, name: m.1, map: m.2 })
}

struct Pad<P: Port> {
    io: P,
    pid: u16,
    name: &'static str,
    map: Map,
}

impl Map {
    fn size(self) -> usize {
        match self {
            Map::Cyclone => 680,
            Map::G7 => 0x430,
            Map::Tarantula => 0x780,
        }
    }

    fn light_size(self) -> usize {
        match self {
            Map::Cyclone => 635,
            Map::G7 => 0xa4,
            Map::Tarantula => 0,
        }
    }

    fn after(self) -> usize {
        if self == Map::Tarantula { SHIFT } else { 0 }
    }

    /// The new ones keep tenths in two bytes.
    fn wide(self) -> bool {
        self != Map::Cyclone
    }

    /// Where each of `ZONES` is.
    fn zones(self) -> [usize; 4] {
        if self.wide() { [0x397, 0x3bb, 0x357, 0x377].map(|a| a + self.after()) } else { [0x229, 0x249, 0x1f1, 0x20d] }
    }

    /// Circular or square, which is how it comes out of the sensor.
    fn round(self) -> [(&'static str, &'static str, usize); 2] {
        let [left, right] = if self.wide() { [0x395, 0x3b9].map(|a| a + self.after()) } else { [0x227, 0x247] };
        [("stick_left_round", "Left stick: circular range", left), ("stick_right_round", "Right stick: circular range", right)]
    }

    fn hair(self) -> [(&'static str, &'static str, usize); 2] {
        let [left, right] = if self.wide() { [0x364, 0x384].map(|a| a + self.after()) } else { [0x1fa, 0x216] };
        [("trigger_left_hair", "Left trigger: hair trigger", left), ("trigger_right_hair", "Right trigger: hair trigger", right)]
    }

    /// When the gyroscope works, with which button and what it moves, and the switch of this last one.
    fn gyro(self) -> [usize; 4] {
        if self.wide() { [0x3dc, 0x3dd, 0x3fd, 0x3f7].map(|a| a + self.after()) } else { [0x266, 0x267, 0x280, 0x27b] }
    }

    fn buttons(self) -> Vec<Button> {
        let own: &[Button] = match self {
            Map::Cyclone => &CYCLONE,
            Map::G7 => &G7,
            Map::Tarantula => &TARANTULA,
        };
        COMMON.iter().chain(own).copied().collect()
    }

    fn rates(self) -> &'static [u16] {
        if self.wide() { &RATES } else { &RATES[..3] }
    }
}

fn gyro_buttons() -> impl Iterator<Item = (&'static str, u8)> {
    [("None", NOTHING)].into_iter().chain(TARGETS[1..15].iter().map(|t| (t.1, t.2)))
}

fn choice(id: &'static str, group: &'static str, label: &str, options: impl Iterator<Item = (&'static str, u8)>, now: u8) -> Setting {
    let options: Vec<_> = options.map(|(l, v)| opt(v, l)).collect();
    let now = options.iter().find(|o| o.value == json!(now)).map_or(Value::Null, |o| o.value.clone());
    setting(id, group, label, Kind::Choice { options }, now)
}

fn chosen(v: &Value, mut options: impl Iterator<Item = u8>) -> Result<u8> {
    options.find(|o| *v == json!(o)).map_or_else(|| invalid("unknown value"), Ok)
}

impl<P: Port> Pad<P> {
    /// Repeats it, because it is lost if it arrives right after another. Between answers it says how the buttons are.
    fn ask(&self, command: &[u8], answer: &[u8]) -> Result<Vec<u8>> {
        let mut b = [&[0x0f], command].concat();
        b.resize(REPORT, 0);
        for _ in 0..4 {
            // One that came late would pass for this one, and the profile could be another by now.
            drain(&self.io)?;
            self.io.write(&b)?;
            for _ in 0..500 {
                let mut r = [0; REPORT + 1];
                let n = self.io.read(&mut r, 200)?;
                if n == 0 {
                    break;
                }
                if r[0] == 0x10 && r[1..].starts_with(answer) {
                    return Ok(r[..n.min(REPORT)].to_vec());
                }
            }
        }
        Err(Error::Offline)
    }

    fn profile(&self) -> Result<u8> {
        match self.ask(&[CURRENT], &[PROFILE_IS])?.get(2) {
            Some(0) => Ok(1),
            Some(n @ 1..=4) => Ok(*n),
            _ => Err(Error::Rejected("unknown response".into())),
        }
    }

    fn get(&self, bank: u8, at: usize, size: usize) -> Result<Vec<u8>> {
        let mut out = vec![];
        while out.len() < size {
            let [hi, lo] = ((at + out.len()) as u16).to_be_bytes();
            let n = CHUNK.min(size - out.len());
            let r = self.ask(&[READ, bank, hi, lo, n as u8], &[DATA, bank, hi, lo, n as u8])?;
            let Some(data) = r.get(6..6 + n) else { return Err(Error::Rejected("unknown response".into())) };
            out.extend(data);
        }
        Ok(out)
    }

    /// With its memory erased, no stick or trigger ends after it starts.
    fn check(&self, p: u8) -> Result<()> {
        let zones = self.map.zones();
        let from = zones.into_iter().min().unwrap_or(0);
        let b = self.get(p, from, 104)?;
        let fits = |at: usize| match &b[at - from..] {
            z if self.map.wide() => (u16::from_be_bytes([z[0], z[1]])..1001).contains(&u16::from_be_bytes([z[2], z[3]])) && z[..2] != z[2..4],
            z => z[0] < z[1] && z[1] <= 100,
        };
        if zones.into_iter().any(fits) { Ok(()) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn lights(&self) -> Result<Vec<u8>> {
        let l = self.get(LIGHTS, 0, self.map.light_size())?;
        match self.light_places(&l) {
            Some((bright, _)) if l[bright] <= 100 && l.iter().any(|b| *b != 0) => Ok(l),
            _ => Err(Error::Rejected("unknown response".into())),
        }
    }

    /// It saves it at once. It says that it has it, but it is surer to read it.
    fn put(&self, bank: u8, at: usize, data: &[u8]) -> Result<()> {
        for (i, part) in data.chunks(CHUNK).enumerate() {
            let at = at + i * CHUNK;
            let [hi, lo] = (at as u16).to_be_bytes();
            let mut b = [&[0x0f, WRITE, bank, hi, lo, part.len() as u8], part].concat();
            b.resize(REPORT, 0);
            let mut there = false;
            for _ in 0..3 {
                self.io.write(&b)?;
                self.io.pause(20);
                there = self.get(bank, at, part.len())? == part;
                if there {
                    break;
                }
            }
            if !there {
                return Err(Error::Rejected("it did not save the change".into()));
            }
        }
        Ok(())
    }

    /// It only says it while it is asked to.
    fn battery(&self) -> Result<Option<(u8, bool)>> {
        let mut b = [0; REPORT];
        b[..2].copy_from_slice(&[0x0f, HEARTBEAT]);
        self.io.write(&b)?;
        for _ in 0..100 {
            let mut r = [0; REPORT + 1];
            if self.io.read(&mut r, 100)? == 0 {
                break;
            }
            // With nothing connected to the receiver, all are zeros.
            if r[0] == 0x12 && r[1..5] != [0; 4] && (1..=100).contains(&r[36]) {
                return Ok(Some((r[36], r[35] & 1 != 0)));
            }
        }
        Ok(None)
    }

    fn assignments(&self, image: &[u8]) -> Setting {
        let mut actions = vec![action("Special", "Default", 0)];
        // The G7 is not known to take these three.
        actions.extend(TARGETS.iter().filter(|t| self.map != Map::G7 || !(14..=16).contains(&t.2)).map(|t| action(t.0, t.1, CODE | t.2 as u32)));
        actions.extend(mice::key_actions(2).filter(|a| u8::from_str_radix(&a.value[6..], 16).is_ok_and(|u| u == 0 || code_of(u).is_some())).filter(|a| a.value != "00028000"));
        let all = self.map.buttons();
        let value: serde_json::Map<_, _> = all.iter().map(|b| {
            let code = mice::text(function(b.5, &image[b.4..b.4 + 4]));
            (b.0.to_string(), if mice::offered(&actions, COMBO, &code) { json!({ "n": code }) } else { json!({}) })
        }).collect();
        let keys = all.iter().map(|b| Key::new(b.0, b.1, b.2, b.3, 2.0)).collect();
        setting(BUTTONS, "Buttons", "Button assignments", Kind::KeyMap { keys, actions, layers: vec!["Normal"], combo: COMBO }, value.into())
    }

    /// The animation in use and its lights, or `None` if it is another one.
    fn light(&self, lights: &[u8]) -> Option<Value> {
        if self.map == Map::G7 {
            let i = RING_CODES.iter().position(|c| *c == lights[0])?;
            let quarters: Vec<_> = lights[QUARTERS..QUARTERS + 16].chunks(4).map(|q| hex(&rgb(u16::from_be_bytes([q[0], q[1]]), q[2], q[3]))).collect();
            return Some(if i == 1 { json!({ "effect": RING[i].value, "colors": quarters }) } else { json!({ "effect": RING[i].value }) });
        }
        let a = animation(lights)?;
        let used = a[4..].get(..a[0] as usize * 15)?;
        let speed = 1 + SPEEDS.iter().enumerate().min_by_key(|s| s.1.abs_diff(a[2])).map_or(1, |s| s.0);
        match ANIMATIONS.iter().find(|n| used.len() == n.1.len() * 15 && frames(n.1).starts_with(used)) {
            Some((id @ ("off" | "standoff"), _)) => Some(json!({ "effect": id })),
            Some((id, _)) => Some(json!({ "effect": id, "speed": speed })),
            None => (used.len() == 15 && used.chunks(3).all(|c| *c == used[..3])).then(|| json!({ "effect": "static", "colors": [hex(&used[..3])] })),
        }
    }

    fn set_light(&self, v: &Value) -> Result<()> {
        let lights = self.lights()?;
        if self.map == Map::G7 {
            let (id, colors) = look(&RING, v)?;
            if self.light(&lights).is_none() {
                return invalid("those lights come from another program and could not be restored");
            }
            if id == "static" {
                let quarters: Vec<u8> = colors.iter().flat_map(|c| {
                    let (h, s, v) = hue(*c);
                    [h.to_be_bytes().to_vec(), vec![s, v]].concat()
                }).collect();
                self.put(LIGHTS, QUARTERS, &quarters)?;
            }
            let i = RING.iter().position(|e| e.value == id).unwrap_or(0);
            return self.put(LIGHTS, 0, &[RING_CODES[i]]);
        }
        let (id, colors) = look(&EFFECTS, v)?;
        let speed = pace(v, SPEEDS)?;
        let Some(a) = animation(&lights) else { return Err(Error::Rejected("unknown response".into())) };
        if self.light(&lights).is_none() {
            return invalid("those lights come from another program and could not be restored");
        }
        let still = |c: [u8; 3]| [[u32::from_be_bytes([0, c[0], c[1], c[2]]); 5]];
        let list = match colors.first() {
            Some(c) => &still(*c)[..],
            None => ANIMATIONS.iter().find(|n| n.0 == id).map_or(&[][..], |n| n.1),
        };
        let speed = if EFFECTS.iter().any(|e| e.value == id && e.speed) { speed } else { a[2] };
        let data = [&[list.len() as u8, a[1], speed, a[3]][..], &frames(list)].concat();
        let at = 1 + lights[0] as usize * ANIMATION;
        // Off until the whole of it is there: with half of it, it would be one that this program does not know.
        if 4 + 15 * list.len() > CHUNK {
            self.put(LIGHTS, at, &[&[1, a[1], a[2], a[3]][..], &[0; 15]].concat())?;
            self.put(LIGHTS, at + CHUNK, &data[CHUNK..])?;
        }
        self.put(LIGHTS, at, if 4 + 15 * list.len() > CHUNK { &data[..CHUNK] } else { &data })
    }

    /// Where the brightness and the time to sleep are.
    fn light_places(&self, lights: &[u8]) -> Option<(usize, usize)> {
        match self.map {
            Map::Cyclone => animation(lights).map(|_| (4 + lights[0] as usize * ANIMATION, 627)),
            Map::G7 => Some((1, 0xa1)),
            Map::Tarantula => None,
        }
    }
}

/// The one in use, of the four that can be chosen with the controller.
fn animation(lights: &[u8]) -> Option<&[u8]> {
    let i = *lights.first()? as usize;
    (i < 4).then(|| lights.get(1 + i * ANIMATION..1 + (i + 1) * ANIMATION))?
}

impl<P: Port> Driver for Pad<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.pid)
    }
    fn name(&self) -> String {
        self.name.into()
    }
    fn category(&self) -> &'static str {
        CATEGORY
    }
    fn stored(&self, _: &str) -> bool {
        true
    }
    fn fit(&self, id: &str, v: &Value) -> Value {
        if id != "effect" || self.map != Map::G7 {
            return v.clone();
        }
        tinted(v, |c| {
            let (h, s, v) = hue(c);
            rgb(h, s, v)
        })
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }
    fn per_profile(&self, id: &str) -> bool {
        !matches!(id, "battery" | "sleep" | "effect" | "brightness")
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let p = self.profile()?;
        let image = self.get(p, 0, self.map.size())?;
        let lights = self.get(LIGHTS, 0, self.map.light_size())?;
        let options = (1..=4).map(|n| opt(n, n.to_string())).collect();
        let mut out = vec![Setting { help: mice::OF_PROFILE, ..setting(PROFILE, mice::PROFILE, "Active profile", Kind::Choice { options }, json!(p)) }];
        if self.map != Map::Tarantula && let Some((level, charging)) = self.battery()? {
            out.push(setting("battery", "Information", "Battery", Kind::Info, json!(format!("{level} %{}", if charging { ", charging" } else { "" }))));
        }
        let rates = self.map.rates();
        let options = rates.iter().map(|r| opt(*r, format!("{r} Hz"))).collect();
        out.push(setting("rate", "Performance", "Polling rate", Kind::Choice { options }, rates.get(image[RATE] as usize).map_or(Value::Null, |r| json!(r))));
        out.push(self.assignments(&image));
        for (at, (ids, labels, group)) in self.map.zones().into_iter().zip(ZONES) {
            let v = if self.map.wide() { [0, 2, 4].map(|o| u16::from_be_bytes([image[at + o], image[at + o + 1]]) as f64 / 10.0) } else { [0, 1, 2].map(|o| image[at + o] as f64) };
            for (i, v) in v.into_iter().enumerate() {
                out.push(percent(ids[i], group, labels[i], json!(v.round().min(100.0))));
            }
        }
        out.extend(self.map.round().map(|(id, label, at)| setting(id, "Sticks", label, Kind::Toggle, json!(image[at] == 0))));
        if self.map == Map::Cyclone {
            out.extend(INVERT.map(|(id, label, at)| setting(id, "Sticks", label, Kind::Toggle, json!(image[at] & 1 != 0))));
        }
        out.extend(self.map.hair().map(|(id, label, at)| choice(id, "Triggers", label, HAIR.into_iter(), image[at])));
        out.extend((0..2).map(|i| percent(MOTORS[i].0, "Vibration", MOTORS[i].1, json!(image[VIBRATION + i].min(100)))));
        let [when, button, target, _] = self.map.gyro();
        out.push(choice("gyro", "Gyroscope", "When it works", GYRO_WHEN.into_iter(), image[when]));
        out.push(choice("gyro_button", "Gyroscope", "Button that turns it on", gyro_buttons(), if image[button] == 0 { NOTHING } else { image[button] }));
        out.push(choice("gyro_output", "Gyroscope", "What it moves", GYRO_AS.into_iter(), image[target]));
        if let Some((bright, sleep)) = self.light_places(&lights) {
            let options = if self.map == Map::G7 { RING.to_vec() } else { EFFECTS.to_vec() };
            out.push(setting("effect", "Lighting", "Effect", Kind::Effect { options, keys: vec![] }, self.light(&lights).unwrap_or(Value::Null)));
            out.push(percent("brightness", "Lighting", "Brightness", json!(lights[bright].min(100))));
            let options = SLEEPS.iter().map(|m| opt(*m, if *m == 0 { "Never".into() } else { format!("{m} min") })).collect();
            out.push(setting("sleep", "Power", "Sleep when idle after", Kind::Choice { options }, if SLEEPS.contains(&lights[sleep]) { json!(lights[sleep]) } else { Value::Null }));
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let p = self.profile()?;
        if id == PROFILE {
            let n = chosen(v, 1..=4)?;
            // It says which one it has now, and not that it has changed.
            for _ in 0..4 {
                let mut b = [0; REPORT];
                b[..3].copy_from_slice(&[0x0f, SWITCH, n]);
                self.io.write(&b)?;
                self.io.pause(40);
                if self.profile()? == n {
                    return Ok(());
                }
            }
            return Err(Error::Rejected("it did not save the change".into()));
        }
        if !matches!(id, "effect" | "brightness" | "sleep") {
            self.check(p)?;
        }
        if id == "rate" {
            let Some(code) = self.map.rates().iter().position(|r| *v == json!(r)) else { return invalid("unknown polling rate") };
            // Some connect again when it changes, before saying anything.
            return match self.put(p, RATE, &[code as u8]) {
                Err(Error::Offline | Error::Io(_)) => Ok(()),
                r => r,
            };
        }
        if let Some((zone, i)) = zone(id) {
            let at = self.map.zones()[zone];
            let new = number(v, 0.0, 100.0)?.round() as u16;
            let (size, of) = if self.map.wide() { (2, 10) } else { (1, 1) };
            let old = self.get(p, at, 2 * size)?;
            let now = |i: usize| old[i * size..(i + 1) * size].iter().fold(0, |n, b| n << 8 | *b as u16);
            if i == 0 && new * of >= now(1) || i == 1 && new * of <= now(0) {
                return invalid("the start must be below the end");
            }
            return self.put(p, at + i * size, &(new * of).to_be_bytes()[2 - size..]);
        }
        if let Some(i) = MOTORS.iter().position(|m| m.0 == id) {
            return self.put(p, VIBRATION + i, &[number(v, 0.0, 100.0)?.round() as u8]);
        }
        if let Some((.., at)) = self.map.round().iter().find(|f| f.0 == id) {
            return self.put(p, *at, &[!toggle(v)? as u8]);
        }
        if self.map == Map::Cyclone && let Some((.., at)) = INVERT.iter().find(|f| f.0 == id) {
            return self.put(p, *at, &[toggle(v)? as u8]);
        }
        if let Some((.., at)) = self.map.hair().iter().find(|f| f.0 == id) {
            return self.put(p, *at, &[chosen(v, HAIR.iter().map(|h| h.1))?]);
        }
        let [when, button, target, switch] = self.map.gyro();
        match id {
            BUTTONS => {
                let image = self.get(p, 0, self.map.size())?;
                let all = self.map.buttons();
                let new = mice::changes(&self.assignments(&image), v)?.into_iter().filter_map(|(_, n, code)| all.iter().find(|b| b.0 as usize == n + 1).map(|b| Ok((b.4, record(b.5, code)?)))).collect::<Result<Vec<_>>>()?;
                new.into_iter().try_for_each(|(at, r)| self.put(p, at, &r))
            }
            "gyro" => self.put(p, when, &[chosen(v, GYRO_WHEN.iter().map(|o| o.1))?]),
            "gyro_button" => self.put(p, button, &[chosen(v, gyro_buttons().map(|o| o.1))?]),
            "gyro_output" => {
                let new = chosen(v, GYRO_AS.iter().map(|o| o.1))?;
                self.put(p, switch, &[1])?;
                self.put(p, target, &[new])
            }
            "effect" if self.map != Map::Tarantula => self.set_light(v),
            "brightness" if self.map != Map::Tarantula => {
                let new = number(v, 0.0, 100.0)?.round() as u8;
                let (at, _) = self.light_places(&self.lights()?).ok_or(Error::Rejected("unknown response".into()))?;
                self.put(LIGHTS, at, &[new])
            }
            "sleep" if self.map != Map::Tarantula => {
                let new = chosen(v, SLEEPS.into_iter())?;
                self.lights()?;
                let at = if self.map == Map::G7 { 0xa1 } else { 627 };
                self.put(LIGHTS, at, &[new])
            }
            _ => invalid("unknown setting"),
        }
    }
}

#[rustfmt::skip]
const INVERT: [(&str, &str, usize); 4] = [
    ("stick_left_invert_x", "Left stick: invert horizontally", 571), ("stick_left_invert_y", "Left stick: invert vertically", 572),
    ("stick_right_invert_x", "Right stick: invert horizontally", 603), ("stick_right_invert_y", "Right stick: invert vertically", 604),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::{BTreeMap, VecDeque}};

    struct State {
        profile: u8,
        banks: BTreeMap<u8, Vec<u8>>,
        out: VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
        asleep: bool,
        /// Orders it loses.
        lost: usize,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (64, 0x0f));
            if s.asleep {
                return Ok(());
            }
            if s.lost > 0 {
                s.lost -= 1;
                return Ok(());
            }
            let mut state = [0; 64];
            state[..7].copy_from_slice(&[0x12, 128, 128, 128, 128, 15, 0]);
            state[35..37].copy_from_slice(&[1, 80]);
            s.out.push_back(state.to_vec());
            let mut r = match d[1] {
                CURRENT => vec![0x10, PROFILE_IS, s.profile],
                READ => {
                    let at = u16::from_be_bytes([d[3], d[4]]) as usize;
                    [&[0x10, DATA][..], &d[2..6], &s.banks[&d[2]][at..at + d[5] as usize]].concat()
                }
                WRITE => {
                    let (at, n) = (u16::from_be_bytes([d[3], d[4]]) as usize, d[5] as usize);
                    s.sent.push(d[2..6 + n].to_vec());
                    s.banks.get_mut(&d[2]).unwrap()[at..at + n].copy_from_slice(&d[6..6 + n]);
                    vec![0x10, 6, 0]
                }
                SWITCH => {
                    s.sent.push(d[1..3].to_vec());
                    s.profile = d[2];
                    vec![0x10, 6, 0]
                }
                HEARTBEAT => return Ok(()),
                _ => unreachable!(),
            };
            r.resize(64, 0);
            s.out.push_back(r);
            Ok(())
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            Ok(self.0.borrow_mut().out.pop_front().map_or(0, |r| {
                b[..r.len()].copy_from_slice(&r);
                r.len()
            }))
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn bytes(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn fake(banks: BTreeMap<u8, Vec<u8>>) -> Fake {
        Fake(RefCell::new(State { profile: 1, banks, out: VecDeque::new(), sent: vec![], asleep: false, lost: 0 }))
    }

    fn pad(f: &Fake, pid: u16) -> Pad<&Fake> {
        let m = MODELS.iter().find(|m| m.0 == pid).unwrap();
        Pad { io: f, pid, name: m.1, map: m.2 }
    }

    /// Pieces of the copy of a real one that comes with the source: its first profile and its lights.
    fn cyclone() -> Fake {
        let mut p = vec![0; 680];
        for (at, s) in [
            (32, "64644b4b"), (46, "02"), (178, "0107"), (337, "0114"),
            (494, "0000010500640000000000 00810a5a010064000039408080c6bfffff00000105 5f00640000000000810a5a010064000039408080c6bfffff"),
            (550, "0100010064006401006400002929 8080d6d6ffff010000323201000000000000 0100010a640064010064000028298080d7d6ffff010000323202000000000000"),
            (614, "0113 03011e640064010364000028298080d7d6ffff0100003232020000000000 0000ff02010a640064010064000028298080d7d6ffff010000323202000000000000"),
        ] {
            let b = bytes(&s.replace(' ', ""));
            p[at..at + b.len()].copy_from_slice(&b);
        }
        let mut l = vec![0; 635];
        l[0] = 1;
        for (at, s) in [(1, "01050a140040ffff050000b3ffffffffff0500"), (125, "05050364"), (621, "0101ffffff0105")] {
            let b = bytes(s);
            l[at..at + b.len()].copy_from_slice(&b);
        }
        // As the source has it.
        let flow = "00ff00ffff000000ffff0000ff00000000ff00ff80ff0000ff8000ffff008000800000ffff80ffffff0000ff00ff0000ff000080800014ff010000ffff0000808000008000000fffff0080";
        l[129..129 + 75].copy_from_slice(&bytes(flow));
        fake([(1, p.clone()), (2, p.clone()), (3, p.clone()), (4, p), (LIGHTS, l)].into())
    }

    fn all(d: &mut dyn Driver) -> BTreeMap<&'static str, Value> {
        d.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect()
    }

    fn sent(f: &Fake, d: &mut dyn Driver, id: &str, v: Value) -> Vec<Vec<u8>> {
        f.0.borrow_mut().sent.clear();
        d.write(id, &v).unwrap();
        std::mem::take(&mut f.0.borrow_mut().sent)
    }

    #[test]
    fn cyclone_2() {
        let f = cyclone();
        let d = &mut pad(&f, 0x1053);
        let now = all(d);
        for (id, v) in [
            (PROFILE, json!(1)), ("battery", json!("80 %, charging")), ("rate", json!(1000)), ("vibration_left", json!(100)), ("stick_left_start", json!(0.0)), ("stick_left_end", json!(100.0)), ("stick_right_start", json!(10.0)),
            ("stick_left_round", json!(true)), ("stick_left_invert_x", json!(false)), ("trigger_right_start", json!(5.0)), ("trigger_right_end", json!(95.0)), ("trigger_right_hair", json!(0x81)), ("gyro", json!(1)), ("gyro_button", json!(19)),
            ("gyro_output", json!(2)), ("effect", json!({ "effect": "flow", "speed": 3 })), ("brightness", json!(100)), ("sleep", json!(5)),
        ] {
            assert_eq!(now[id], v, "{id}");
        }
        // The one on the left of the back is L3 and the one on the right, RT.
        assert_eq!((&now[BUTTONS]["18"]["n"], &now[BUTTONS]["19"]["n"], &now[BUTTONS]["9"]["n"]), (&json!("00010007"), &json!("00010014"), &json!("00000000")));
        // Profile, address, size and data.
        assert_eq!(sent(&f, d, "stick_right_start", json!(12)), [[1, 2, 0x49, 1, 12]]);
        assert_eq!(sent(&f, d, "trigger_right_end", json!(80)), [[1, 2, 0x0e, 1, 80]]);
        assert_eq!(sent(&f, d, "trigger_left_hair", json!(0x82)), [[1, 1, 0xfa, 1, 0x82]]);
        assert_eq!(sent(&f, d, "rate", json!(250)), [[1, 0, 0x2e, 1, 0]]);
        assert_eq!(sent(&f, d, "stick_right_round", json!(false)), [[1, 2, 0x47, 1, 1]]);
        assert_eq!(sent(&f, d, "stick_right_invert_y", json!(true)), [[1, 2, 0x5c, 1, 1]]);
        assert_eq!(sent(&f, d, "gyro_output", json!(4)), [[1, 2, 0x7b, 1, 1], [1, 2, 0x80, 1, 4]]);
        // Ctrl + Shift + F12, as the source saves it.
        assert_eq!(sent(&f, d, BUTTONS, json!({ "18": { "n": "00020345" } })), [[1, 0, 0xb2, 4, 1, 0x74, 0x68, 0x3e]]);
        assert_eq!(all(d)[BUTTONS]["18"]["n"], "00020345");
        assert_eq!(sent(&f, d, BUTTONS, json!({ "18": { "n": "00000000" } })), [[1, 0, 0xb2, 4, 0, 0, 0, 0]]);
        assert_eq!(sent(&f, d, "sleep", json!(20)), [[0x20, 2, 0x73, 1, 20]]);
        assert_eq!(sent(&f, d, "brightness", json!(40)), [[0x20, 0, 0x80, 1, 40]]);
        let r = sent(&f, d, "effect", json!({ "effect": "static", "colors": ["#102030"] }));
        assert_eq!((r.len(), &r[0][..14]), (3, &[0x20, 0, 125, 56, 1, 5, 3, 40, 0x10, 0x20, 0x30, 0x10, 0x20, 0x30][..]));
        assert_eq!(all(d)["effect"], json!({ "effect": "static", "colors": ["#102030"] }));
        for e in ["off", "standoff"] {
            d.write("effect", &json!({ "effect": e })).unwrap();
            assert_eq!(all(d)["effect"], json!({ "effect": e }));
        }
        for (e, speed) in [("spectrum", 1), ("pulse", 2), ("flow", 3)] {
            d.write("effect", &json!({ "effect": e, "speed": speed })).unwrap();
            assert_eq!(all(d)["effect"], json!({ "effect": e, "speed": speed }));
        }
        assert_eq!(sent(&f, d, PROFILE, json!(3)), [[7, 3]]);
        assert_eq!(sent(&f, d, "vibration_left", json!(50)), [[3, 0, 0x20, 1, 50]]);
    }

    #[test]
    fn keys() {
        // The ones the source checked one by one.
        for (code, u) in [(0x32, 0x29), (0x5c, 4), (0x40, 0x1e), (0x33, 0x3a), (0x68, 0xe1), (0x74, 0xe0), (0x79, 0xe4), (0x80, 0x52), (0x89, 0x63), (0x94, 0x61)] {
            assert_eq!((usage(code), code_of(u)), (Some(u), Some(code)));
        }
        let f = cyclone();
        let d = &mut pad(&f, 0x1053);
        let Kind::KeyMap { actions, .. } = d.read().unwrap().into_iter().find(|s| s.id == BUTTONS).unwrap().kind else { panic!() };
        for a in actions {
            d.write(BUTTONS, &json!({ "18": { "n": a.value } })).unwrap();
            assert_eq!(all(d)[BUTTONS]["18"]["n"], a.value, "{a:?}");
        }
    }

    /// Addresses and values that the source gives for the G7 Pro 8K, and the Tarantula further on.
    fn wide(shift: usize) -> Fake {
        let mut p = vec![0; 0x780];
        p[0x20..0x22].copy_from_slice(&[75, 75]);
        p[RATE] = 5;
        for (at, own) in [(0xb2, 0x11), (0x15b, 0x12), (0x204, 0x1f), (0x2ad, 0x20)] {
            p[at..at + 2].copy_from_slice(&[1, own]);
        }
        for (at, v) in [(0x357, 50u16), (0x359, 950), (0x377, 50), (0x379, 950), (0x397, 50), (0x399, 1000), (0x3bb, 50), (0x3bd, 1000)] {
            p[at + shift..at + shift + 2].copy_from_slice(&v.to_be_bytes());
        }
        let mut l = vec![0; 0xa4];
        l[0] = 1;
        l[1] = 75;
        for q in 0..4 {
            l[QUARTERS + 4 * q..][..4].copy_from_slice(&[0, 0x3c, 100, 100]);
        }
        l[0xa1] = 10;
        fake([(1, p), (LIGHTS, l)].into())
    }

    #[test]
    fn eight_thousand() {
        for (pid, shift) in [(0x10c8u16, 0usize), (0x103d, 0x34d)] {
            let f = wide(shift);
            let d = &mut pad(&f, pid);
            let now = all(d);
            assert_eq!((&now["rate"], &now["stick_left_start"], &now["trigger_right_end"], &now["gyro_button"]), (&json!(8000), &json!(5.0), &json!(95.0), &json!(0xff)));
            assert_eq!(now[BUTTONS]["19"]["n"], "00000000");
            let at = |a: usize| ((a + shift) as u16).to_be_bytes();
            let [hi, lo] = at(0x397);
            assert_eq!(sent(&f, d, "stick_left_start", json!(12)), [[1, hi, lo, 2, 0, 120]]);
            let [hi, lo] = at(0x384);
            assert_eq!(sent(&f, d, "trigger_right_hair", json!(0x81)), [[1, hi, lo, 1, 0x81]]);
            assert_eq!(sent(&f, d, BUTTONS, json!({ "19": { "n": "00010009" } })), [[1, 1, 0x5b, 4, 1, 9, 0, 0]]);
            assert_eq!(sent(&f, d, BUTTONS, json!({ "19": { "n": "00000000" } })), [[1, 1, 0x5b, 4, 1, 0x12, 0, 0]]);
            if shift > 0 {
                assert!(["battery", "effect", "sleep"].iter().all(|id| !now.contains_key(id)) && d.write("effect", &json!({ "effect": "off" })).is_err());
                continue;
            }
            // Yellow, as it comes.
            assert_eq!((&now["effect"], &now["sleep"]), (&json!({ "effect": "static", "colors": ["#ffff00", "#ffff00", "#ffff00", "#ffff00"] }), &json!(10)));
            let r = sent(&f, d, "effect", json!({ "effect": "static", "colors": ["#ff0000", "#0000ff", "#ff0004", "#ffffff"] }));
            assert_eq!(r[0], [0x20, 0, 0x0c, 16, 0, 0, 100, 100, 0, 240, 100, 100, 1, 0x67, 100, 100, 0, 0, 0, 100]);
            assert_eq!(sent(&f, d, "effect", json!({ "effect": "spectrum" })), [[0x20, 0, 0, 1, 3]]);
        }
    }

    #[test]
    fn on_a_bad_day() {
        fn memory(f: &Fake) -> Vec<u8> {
            let s = f.0.borrow();
            s.banks.values().flatten().copied().chain([s.profile]).collect()
        }
        for (pid, make) in [(0x1053, cyclone as fn() -> Fake), (0x10c8, || wide(0)), (0x103d, || wide(0x34d))] {
            // There is nothing on the others.
            let make = || {
                let f = make();
                let p = f.0.borrow().banks[&1].clone();
                f.0.borrow_mut().banks.extend((2..5).map(|n| (n, p.clone())));
                f
            };
            crate::fuzz::contract(&mut pad(&make(), pid), &[]);
            let m = MODELS.iter().find(|m| m.0 == pid).unwrap();
            // An animation is changed whole, with what is left of it.
            let animation = 4 * 680 + 1 + ANIMATION + 4..4 * 680 + 1 + 2 * ANIMATION;
            // Some connect again when the rate changes. The long lights go through off.
            crate::fuzz::ordeal(make, |io| Box::new(Pad { io, pid, name: m.1, map: m.2 }), memory, &["rate", "~effect"]);
            crate::fuzz::strangers(make, |f| Box::new(pad(f, pid)), memory, |f, at, b| {
                let mut s = f.0.borrow_mut();
                let mut n = at;
                for bank in s.banks.values_mut() {
                    if n < bank.len() {
                        return bank[n] = b;
                    }
                    n -= bank.len();
                }
            }, |at| at + 1 == memory(&make()).len() || pid == 0x1053 && animation.contains(&at));
            crate::fuzz::erased(make, |f| Box::new(pad(f, pid)), |f| memory(f)[..memory(f).len() - 1].to_vec(), |f, b| f.0.borrow_mut().banks.values_mut().for_each(|bank| bank.fill(b)), &[]);
        }
    }

    #[test]
    fn what_it_refuses() {
        let f = cyclone();
        let d = &mut pad(&f, 0x1053);
        for (id, v) in [
            (PROFILE, json!(5)), ("rate", json!(8000)), ("stick_right_start", json!(100)), ("trigger_left_end", json!(5)), ("vibration_left", json!(101)), ("stick_left_round", json!(1)), ("trigger_left_hair", json!(1)), ("gyro", json!(4)),
            ("gyro_output", json!(3)), ("sleep", json!(2)), ("effect", json!({ "effect": "static" })), ("other", json!(1)),
            // Three modifiers and a key, and one that it does not have.
            (BUTTONS, json!({ "18": { "n": "00020704" } })), (BUTTONS, json!({ "18": { "n": "00028004" } })), (BUTTONS, json!({ "18": { "n": "00020068" } })), (BUTTONS, json!({ "20": { "n": "00010009" } })),
        ] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert!(f.0.borrow().sent.is_empty());
        // An animation of the user, and a button that is also the shift one.
        f.0.borrow_mut().banks.get_mut(&LIGHTS).unwrap()[130] ^= 1;
        f.0.borrow_mut().banks.get_mut(&1).unwrap()[0xb3] = 0xe7;
        let now = all(d);
        assert_eq!((&now["effect"], &now[BUTTONS]["18"]), (&json!(null), &json!({})));
        assert!(d.write("effect", &json!({ "effect": "off" })).is_err() && d.write(BUTTONS, &json!({ "18": { "n": "00010009" } })).is_err());
        // An order that gets lost is sent again, and asleep it says nothing.
        f.0.borrow_mut().lost = 1;
        assert_eq!(sent(&f, d, "vibration_left", json!(10)), [[1, 0, 0x20, 1, 10]]);
        f.0.borrow_mut().asleep = true;
        assert_eq!(d.read().unwrap_err(), Error::Offline);
    }
}
