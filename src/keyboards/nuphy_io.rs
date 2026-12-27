// SPDX-FileCopyrightText: 2026 andreev-danila
// SPDX-FileCopyrightText: 2026 Fredrik Storm
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! NuPhy Air75 V3, the first with NuPhy IO: keys, knob, macros, lights, locks and sleep over the cable. Protocol per
//! nuphy-mcp and nuphyctl (both MIT), tried on a real one.
//!
//! What travels is mixed with a number both sides agree on. Another program can change it at any time, so it is agreed
//! again before each operation, and a known answer is asked for to check it.

use super::{drunkdeer::changes, *};
use crate::{macros::{self, Event, Macro}, via_keymap};
use serde_json::Map;
use std::collections::BTreeMap;

const ID: (u16, u16) = (0x19f5, 0x1028);
const NAME: &str = "NuPhy Air75 V3";
/// Any but zero, which the original avoids.
const SECRET: u8 = 0x5a;
const PART: usize = 56;

mod op {
    pub const BASE: u8 = 0xa0;
    pub const FIRMWARE: u8 = 0xa1;
    pub const KEYS: (u8, u8) = (0xb2, 0xb3);
    pub const MACROS: (u8, u8) = (0xc2, 0xc3);
    pub const COLORS: u8 = 0xd8;
    pub const LIGHT: (u8, u8) = (0xd5, 0xd6);
    pub const LOCKS: (u8, u8) = (0xe1, 0xe2);
    pub const SECRET: u8 = 0xee;
    pub const SLEEP: (u8, u8) = (0xf3, 0xf5);
    pub const CORNER: (u8, u8) = (0xfb, 0xfc);
}
/// Layers, layers per mode, rows, columns and the two turns of the knob. The mode goes before.
const SHAPE: [u8; 5] = [8, 4, 6, 16, 0x82];
const LAYER: usize = 2 * (6 * 16 + 2);
const CORNER_AT: usize = 168;

/// With its first layer: the Mac ones go first.
const KEYMAPS: [(&str, &str, usize); 4] = [
    ("nuphy_keymap_win", "Key assignments in Windows mode", 4),
    ("nuphy_keymap_win_2", "Key assignments in Windows mode: Fn2 and Fn3", 6),
    ("nuphy_keymap_mac", "Key assignments in Mac mode", 0),
    ("nuphy_keymap_mac_2", "Key assignments in Mac mode: Fn2 and Fn3", 2),
];
const MACROS: [(&str, &str); 2] = [("nuphy_macros_mac", "Keyboard macros in Mac mode"), ("nuphy_macros_win", "Keyboard macros in Windows mode")];
const MACRO_AREA: usize = 2048;
const MACRO_HEAD: usize = 64;
const MAX_MACROS: u8 = 32;
const PRESSED: u8 = 0x40;
const LAST: u8 = 0x80;
const MACRO_KEY: u16 = 0x7700;

/// Lights and locks have one ID per mode, Mac first, so what was chosen in one is never written to the other.
const EFFECT: [&str; 2] = ["nuphy_effect_mac", "nuphy_effect_win"];
const BRIGHTNESS: ([&str; 2], usize) = (["nuphy_brightness_mac", "nuphy_brightness_win"], 1);
const SIDE: [&str; 2] = ["nuphy_side_mac", "nuphy_side_win"];
const SIDE_BRIGHTNESS: ([&str; 2], usize) = (["nuphy_side_brightness_mac", "nuphy_side_brightness_win"], 10);
const LIGHT: usize = 22;
const SIDE_AT: usize = 9;
const PER_KEY: u8 = 21;

const SLEEP: &str = "nuphy_sleep";
const SLEEPS: [(&str, &str, usize); 2] = [("nuphy_sleep_1", "First level of sleep after", 1), ("nuphy_sleep_2", "Second level of sleep after", 2)];
const CORNER: &str = "nuphy_corner";
const LOCKS: [([&str; 2], &str, usize); 3] = [
    (["nuphy_win_lock_mac", "nuphy_win_lock_win"], "Lock the Windows key", 1),
    (["nuphy_alt_f4_mac", "nuphy_alt_f4_win"], "Lock Alt+F4", 2),
    (["nuphy_alt_tab_mac", "nuphy_alt_tab_win"], "Lock Alt+Tab", 3),
];

/// Position in the matrix, number in the shared layout and width. In the order of the lights.
#[rustfmt::skip]
const ROWS: [&[(u8, u8, f32)]; 6] = [
    &[(0, 110, 1.0), (1, 112, 1.0), (2, 113, 1.0), (3, 114, 1.0), (4, 115, 1.0), (5, 116, 1.0), (6, 117, 1.0), (7, 118, 1.0), (8, 119, 1.0), (9, 120, 1.0), (10, 121, 1.0), (11, 122, 1.0), (12, 123, 1.0), (13, 124, 1.0), (14, 75, 1.0)],
    &[(16, 1, 1.0), (17, 2, 1.0), (18, 3, 1.0), (19, 4, 1.0), (20, 5, 1.0), (21, 6, 1.0), (22, 7, 1.0), (23, 8, 1.0), (24, 9, 1.0), (25, 10, 1.0), (26, 11, 1.0), (27, 12, 1.0), (28, 13, 1.0), (29, 15, 2.0), (31, 85, 1.0)],
    &[(32, 16, 1.5), (33, 17, 1.0), (34, 18, 1.0), (35, 19, 1.0), (36, 20, 1.0), (37, 21, 1.0), (38, 22, 1.0), (39, 23, 1.0), (40, 24, 1.0), (41, 25, 1.0), (42, 26, 1.0), (43, 27, 1.0), (44, 28, 1.0), (45, 42, 1.5), (47, 86, 1.0)],
    &[(48, 30, 1.75), (49, 31, 1.0), (50, 32, 1.0), (51, 33, 1.0), (52, 34, 1.0), (53, 35, 1.0), (54, 36, 1.0), (55, 37, 1.0), (56, 38, 1.0), (57, 39, 1.0), (58, 40, 1.0), (59, 41, 1.0), (61, 43, 2.25), (63, 80, 1.0)],
    &[(64, 44, 2.25), (66, 46, 1.0), (67, 47, 1.0), (68, 48, 1.0), (69, 49, 1.0), (70, 50, 1.0), (71, 51, 1.0), (72, 52, 1.0), (73, 53, 1.0), (74, 54, 1.0), (75, 55, 1.0), (76, 57, 1.75), (78, 83, 1.0), (79, 81, 1.0)],
    &[(80, 58, 1.25), (81, 127, 1.25), (82, 60, 1.25), (86, 61, 6.25), (90, 62, 1.0), (91, keys::FN, 1.0), (92, 64, 1.0), (93, 79, 1.0), (94, 84, 1.0), (95, 89, 1.0)],
];
const KNOB: [(u8, &str, usize); 3] = [(201, "Knob, left", 96), (202, "Knob, press", 60), (203, "Knob, right", 97)];

/// The first of each pair keeps the colors of the keyboard.
fn effects() -> Vec<Fx> {
    [
        &both!("ray", "Ray", 1, SPEED)[..], &both!("stair", "Stair", 2, 0), &[fx("static", "Static", 3, 1, 0)], &both!("breathing", "Breathing", 4, SPEED), &both!("flower", "Flower", 5, SPEED),
        &both!("wave", "Wave", 6, SPEED | DIR), &both!("wave-vertical", "Vertical wave", 7, SPEED | DIR), &both!("fountain", "Fountain", 8, SPEED | DIR), &both!("galaxy", "Galaxy", 9, SPEED),
        &both!("rotate", "Rotate", 10, SPEED | DIR), &both!("ripple", "Reactive ripple", 11, SPEED), &both!("point", "Reactive", 12, SPEED), &both!("grid", "Grid", 13, SPEED), &both!("flow", "Flowing light", 14, SPEED),
        &both!("rain", "Rain", 15, SPEED), &[fx("ribbon", "Ribbon", 16, 0, SPEED), fx("gaming", "Game", 17, 1, SPEED), fx("identify", "Identify", 18, 1, SPEED), fx("windmill", "Windmill", 19, 1, SPEED)],
        &[fx("diagonal", "Diagonal wave", 20, 0, SPEED), fx("keys", "Per key", PER_KEY, 0, KEYS)],
    ].concat()
}

fn side_effects() -> Vec<Fx> {
    [&both!("flow", "Flowing light", 0, SPEED)[..], &[fx("neon", "Neon", 1, 0, SPEED), fx("static", "Static", 2, 1, 0)], &both!("breathing", "Breathing", 3, 0), &both!("rhythm", "Rhythm", 4, 0)].concat()
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let ours = (d.vendor_id(), d.product_id()) == ID && (d.interface_number(), d.usage_page(), d.usage()) == (3, 1, 0);
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    Ok(vec![Box::new(NuPhy::new(crate::device::open(api, d).map_err(io)?))])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    vec![(NAME.into(), keys().into_iter().map(|k| k.0).collect())]
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    std::iter::once((ID.0, ID.1, NAME.into(), vec!["keymap", "macros", "light", "keys", "sleep", "game"]))
}

#[cfg(test)]
pub fn fake(port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(NuPhy::new(port))
}

/// Keys with their position in a layer.
fn keys() -> Vec<(Key, usize)> {
    let labels = keys::board(keys::Board::Full);
    let mut out = vec![];
    for (row, keys) in (0u8..).zip(ROWS) {
        let mut x = 0.0;
        for &(at, id, w) in keys {
            let label = labels.iter().find(|k| k.id == id).map_or("", |k| k.label);
            out.push((Key::new(id, label, row, x, w), at as usize));
            x += w;
        }
    }
    out.extend(KNOB.map(|(id, label, at)| (Key { x: 15.0, ..Key::control(id, label, Form::Dial) }, at)));
    out
}

/// Keys with a light and its number. All but the turns of the knob, in order.
fn lit() -> Vec<(Key, u8)> {
    keys().into_iter().filter(|k| k.1 < 96).map(|k| k.0).zip(0..).collect()
}

fn actions(macros: &[Macro]) -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, code: u16| out.push(Action { group, label, value: via_keymap::text(code) });
    add("Special", "Off".into(), 0);
    add("Special", "Same as lower layer".into(), 1);
    for u in crate::usages::all() {
        add(u.group, u.label, u.key.into());
    }
    for (c, l) in [
        (0xa9, "Volume up"), (0xaa, "Volume down"), (0xa8, "Mute"), (0xae, "Play/pause"), (0xab, "Next track"), (0xac, "Previous track"), (0xad, "Stop"), (0xaf, "Media player"), (0xb1, "Mail"), (0xb2, "Calculator"), (0xb3, "My computer"),
        (0xb4, "Search"), (0xb5, "Home page"), (0xb6, "Browser back"), (0xb7, "Browser forward"), (0xb9, "Refresh page"), (0xbd, "Screen brightness up"), (0xbe, "Screen brightness down"),
    ] {
        add("Media", l.into(), c);
    }
    for (c, l) in (0xd1..).zip(["Left click", "Right click", "Middle click", "Back", "Forward"]).chain([(0xd9, "Scroll up"), (0xda, "Scroll down"), (0xdb, "Scroll left"), (0xdc, "Scroll right")]) {
        add("Mouse", l.into(), c);
    }
    for (c, l) in [
        (0x7e18, "Toggle light"), (0x7822, "Next effect"), (0x7823, "Next color"), (0x7824, "Previous color"), (0x7827, "Brightness up"), (0x7828, "Brightness down"), (0x7829, "Faster effect"), (0x782a, "Slower effect"),
        (0x7e0d, "Side lights: brightness up"), (0x7e0e, "Side lights: brightness down"), (0x7e0f, "Side lights: next effect"), (0x7e10, "Side lights: next color"), (0x7e3c, "Side lights: on or off"),
    ] {
        add("Lighting", l.into(), c);
    }
    for (c, l) in [
        (0x7c59, "Lock the keyboard"), (0x7e1e, "Lock the Windows key"), (0x7e15, "Show battery"), (0x7e14, "Automatic sleep on or off"), (0x7e3d, "Swap F1 to F12 with their special functions"), (0x7e01, "USB cable"), (0x7e02, "2.4 GHz receiver"),
        (0x7e0b, "Screenshot"), (0x7e40, "Lock the computer"), (0x7e45, "Show desktop"),
    ] {
        add("Special", l.into(), c);
    }
    for n in 1..=3 {
        add("Special", format!("Bluetooth device {n}"), 0x7e02 + n);
    }
    for n in 1..=3u16 {
        // Each mode has its own numbers for its layers.
        add("Layers", format!("Fn{} (Mac mode)", if n == 1 { String::new() } else { n.to_string() }), 0x5220 | n);
        add("Layers", format!("Fn{} (Windows mode)", if n == 1 { String::new() } else { n.to_string() }), 0x5224 | n);
    }
    for m in macros {
        out.push(Action { group: "Macros", label: m.name.clone(), value: via_keymap::text(MACRO_KEY | (m.id - 1) as u16) });
    }
    out
}

fn encode(events: &[Event]) -> Result<Vec<u8>> {
    let mut out: Vec<[u8; 4]> = vec![];
    for e in events {
        match *e {
            Event::Down { key } => out.push([0, 0, PRESSED, key]),
            Event::Up { key } => out.push([0, 0, 0, key]),
            Event::Wait { ms } => {
                let Some(last) = out.last_mut() else { return invalid("on this keyboard a macro cannot start with a wait") };
                let total = u16::from_le_bytes([last[0], last[1]]) as u32 + ms;
                let Ok(total) = u16::try_from(total) else { return invalid("this keyboard allows waits of 65 seconds at most") };
                last[..2].copy_from_slice(&total.to_le_bytes());
            }
            Event::Wheel { .. } => return invalid("this keyboard does not support the wheel in macros"),
            Event::Press { .. } | Event::Release { .. } => return invalid("this keyboard does not support mouse buttons in macros"),
        }
    }
    if let Some(last) = out.last_mut() {
        last[2] |= LAST;
    }
    Ok(out.concat())
}

/// `None` if there is anything this app does not write.
fn decode(steps: &[u8]) -> Option<Vec<Event>> {
    let mut out = vec![];
    for s in steps.chunks(4) {
        out.push(match s[2] & !LAST {
            PRESSED => Event::Down { key: s[3] },
            0 => Event::Up { key: s[3] },
            _ => return None,
        });
        let ms = u16::from_le_bytes([s[0], s[1]]);
        if ms > 0 {
            out.push(Event::Wait { ms: ms.into() });
        }
    }
    macros::check(&out).ok().map(|_| out)
}

/// Steps of each macro. `None` if one has no end.
fn split(raw: &[u8]) -> Option<Vec<Vec<u8>>> {
    raw[..MACRO_HEAD].chunks(2).map(|p| {
        let at = u16::from_le_bytes([p[0], p[1]]) as usize;
        if !(MACRO_HEAD..MACRO_AREA).contains(&at) || !at.is_multiple_of(4) {
            return Some(vec![]);
        }
        let steps = &raw[at..];
        let first = &steps[..4];
        if first == [0; 4] || first[2] & LAST != 0 && first[3] == 0 {
            return Some(vec![]);
        }
        let n = steps.chunks(4).position(|s| s[2] & LAST != 0)? + 1;
        Some(steps[..4 * n].to_vec())
    }).collect()
}

fn join(all: &[Vec<u8>]) -> Result<Vec<u8>> {
    let mut out = vec![0; MACRO_HEAD];
    for (n, steps) in all.iter().enumerate().filter(|m| !m.1.is_empty()) {
        let at = out.len() as u16;
        out[2 * n..][..2].copy_from_slice(&at.to_le_bytes());
        out.extend(steps);
        if out.len() > MACRO_AREA {
            return invalid("the macros do not fit in the keyboard memory");
        }
    }
    // The empty ones share an end after the last.
    let end = if out.len() < MACRO_AREA { out.len() as u16 } else { 0 };
    for (n, _) in all.iter().enumerate().filter(|m| m.1.is_empty()) {
        out[2 * n..][..2].copy_from_slice(&end.to_le_bytes());
    }
    if end > 0 {
        out.extend([0, 0, LAST, 0]);
    }
    out.resize(MACRO_AREA, 0);
    Ok(out)
}

/// What each operation starts from.
#[derive(Clone, Copy)]
struct Now {
    /// 0 with the switch on Mac, 1 on Windows.
    mode: u8,
    /// Its firmware has the lights this app knows.
    light: bool,
}

struct NuPhy<P: Port> {
    io: P,
    /// Name of each macro, by mode and number, while its steps are the same.
    names: BTreeMap<(usize, u8), (String, Vec<u8>)>,
    /// Colors last sent: the keyboard only tells the ones it is showing.
    painted: [Map<String, Value>; 2],
}

impl<P: Port> NuPhy<P> {
    fn new(io: P) -> Self {
        NuPhy { io, names: BTreeMap::new(), painted: Default::default() }
    }

    /// `head`: length, address and mode, as they travel.
    fn exchange(&self, op: u8, head: [u8; 4], data: &[u8]) -> Result<[u8; 65]> {
        let mut p = packet(65, &[(1, &[0x55, op]), (5, &head), (9, data)]);
        p[4] = p[5..].iter().fold(0, |s, b| s.wrapping_add(*b));
        drain(&self.io)?;
        self.io.write(&p)?;
        let mut r = [0; 65];
        // Notices of pressed keys can come before.
        for _ in 0..16 {
            match self.io.read(&mut r, 1000)? {
                0 => break,
                64.. if r[..2] == [0xaa, op] => {
                    let ok = r[3] == r[4..64].iter().fold(0u8, |s, b| s.wrapping_add(*b));
                    return if ok { Ok(r) } else { Err(Error::Rejected("unknown response".into())) };
                }
                _ => {}
            }
        }
        Err(Error::Offline)
    }

    fn order(&self, op: u8, at: usize, mode: u8, len: usize, data: &[u8]) -> Result<Vec<u8>> {
        let [low, high] = (at as u16).to_le_bytes();
        let head = [len as u8, low, high, mode].map(|b| b ^ SECRET);
        let mut body = [SECRET; PART];
        body.iter_mut().zip(data).for_each(|(b, d)| *b ^= d);
        let r = self.exchange(op, head, &body)?;
        if r[4..8] != head {
            return Err(Error::Rejected("unknown response".into()));
        }
        Ok(r[8..8 + len].iter().map(|b| b ^ SECRET).collect())
    }

    fn load(&self, op: u8, at: usize, mode: u8, len: usize) -> Result<Vec<u8>> {
        let parts = (0..len).step_by(PART).map(|n| self.order(op, at + n, mode, (len - n).min(PART), &[]));
        Ok(parts.collect::<Result<Vec<_>>>()?.concat())
    }

    /// Only the parts that change, from the end: what points to the rest is at the start.
    fn save(&self, (read, write): (u8, u8), at: usize, mode: u8, old: &[u8], new: &[u8]) -> Result<()> {
        if old == new {
            return Ok(());
        }
        for (n, (_, new)) in old.chunks(PART).zip(new.chunks(PART)).enumerate().rev().filter(|(_, (a, b))| a != b) {
            self.order(write, at + n * PART, mode, new.len(), new)?;
        }
        if self.load(read, at, mode, new.len())? == new { Ok(()) } else { Err(Error::Rejected("the keyboard did not confirm the change".into())) }
    }

    fn start(&self) -> Result<Now> {
        // As the source recorded it, with the number where the keyboard looks for it.
        let mut data: Vec<u8> = (0..PART as u8).map(|n| n.wrapping_mul(3).wrapping_add(1)).collect();
        data[20] = SECRET;
        if self.exchange(op::SECRET, [0; 4], &data)?[4..8] != [SECRET; 4] {
            return Err(Error::Rejected("unknown response".into()));
        }
        let base = self.order(op::BASE, 0, 0, 6, &[])?;
        if base[0] > 1 || base[1..] != SHAPE {
            return Err(Error::Rejected("unknown response".into()));
        }
        let f = self.order(op::FIRMWARE, 0, 0, 6, &[])?;
        let light = f[3] == 0xaa && (f[2], f[1], f[0], u16::from_le_bytes([f[4], f[5]])) >= (1, 0, 17, 6);
        Ok(Now { mode: base[0], light })
    }

    fn macro_table(&self, mode: usize) -> Result<Vec<u8>> {
        self.load(op::MACROS.0, mode * MACRO_AREA, 0, MACRO_AREA)
    }

    fn known(&self, mode: usize, all: &[Vec<u8>]) -> Vec<Option<Macro>> {
        (1..).zip(all).map(|(id, steps)| {
            let name = self.names.get(&(mode, id)).filter(|n| n.1 == *steps).map_or_else(|| format!("Macro {id}"), |n| n.0.clone());
            Some(Macro { id, name, repeat: Default::default(), events: decode(steps)? })
        }).collect()
    }

    fn put_macros(&mut self, mode: usize, v: &Value) -> Result<()> {
        let want = macros::parse(v, MAX_MACROS, false)?;
        let raw = self.macro_table(mode)?;
        let Some(old) = split(&raw) else { return Err(Error::Rejected("unknown response".into())) };
        let known = self.known(mode, &old);
        let mut new = old.clone();
        let mut gone = vec![];
        for ((id, raw), k) in (1..).zip(&mut new).zip(&known) {
            match (want.iter().find(|m| m.id == id), k) {
                (Some(_), None) if !raw.is_empty() => return Err(Error::Invalid(format!("macro {id} was made with another program and cannot be read"))),
                (Some(m), k) if k.as_ref().is_none_or(|k| k.events != m.events) => *raw = encode(&m.events)?,
                (None, Some(k)) => {
                    raw.clear();
                    gone.push(k);
                }
                _ => {}
            }
        }
        if !gone.is_empty() {
            let keys = self.load(op::KEYS.0, mode * 4 * LAYER, 0, 4 * LAYER)?;
            if let Some(m) = gone.iter().find(|m| keys.chunks(2).any(|e| e == (MACRO_KEY | (m.id - 1) as u16).to_be_bytes())) {
                return Err(Error::Invalid(format!("\"{}\" is assigned to a key; change it before deleting the macro", m.name)));
            }
        }
        if new != old {
            self.save(op::MACROS, mode * MACRO_AREA, 0, &raw, &join(&new)?)?;
        }
        self.names.retain(|k, _| k.0 != mode);
        self.names.extend(want.into_iter().map(|m| ((mode, m.id), (m.name, new[m.id as usize - 1].clone()))));
        Ok(())
    }

    fn put_keys(&self, first: usize, v: &Value) -> Result<()> {
        let old = self.load(op::KEYS.0, first * LAYER, 0, 2 * LAYER)?;
        let mut new = old.clone();
        for (at, f) in changes(&keys(), v)? {
            for (layer, v) in f {
                let Some(n) = ["n", "f"].iter().position(|l| l == layer) else { return invalid("unknown layer") };
                let code = via_keymap::parse(v)?;
                let e = &mut new[n * LAYER + 2 * at..][..2];
                if code.to_be_bytes() == e {
                    continue;
                }
                let mac = first < 4;
                let ours = match code {
                    0x5221..=0x5223 => mac,
                    0x5225..=0x5227 => !mac,
                    MACRO_KEY..0x7720 => split(&self.macro_table(!mac as usize)?).is_some_and(|all| !all[(code & 0x1f) as usize].is_empty()),
                    0x100..0x2000 => true,
                    _ => actions(&[]).iter().any(|a| *v == a.value),
                };
                if !ours {
                    return invalid("unknown function");
                }
                e.copy_from_slice(&code.to_be_bytes());
            }
        }
        self.save(op::KEYS, first * LAYER, 0, &old, &new)
    }

    /// `l`: effect, brightness, speed, direction only in the main one, colors of its own, palette and color.
    fn effect(l: &[u8], all: &[Fx]) -> Value {
        let tail = &l[l.len() - 5..];
        let Some(e) = all.iter().filter(|e| e.code == l[0]).find(|e| (e.colors == 0) == (tail[0] == 1) || all.iter().filter(|o| o.code == e.code).count() == 1) else { return Value::Null };
        let mut v = json!({ "effect": e.id });
        if e.colors > 0 {
            v["colors"] = json!([hex(&tail[2..])]);
        }
        if e.flags & SPEED != 0 {
            v["speed"] = json!((4 - l[2].min(4)) / 2 + 1);
        }
        if e.flags & DIR != 0 {
            v["direction"] = json!((l[3] == 1) as u8 + 1);
        }
        v
    }

    fn put_effect(&mut self, mode: u8, at: usize, all: &[Fx], v: &Value) -> Result<()> {
        let Some(e) = all.iter().find(|e| v["effect"] == e.id) else { return invalid("unknown effect") };
        let old = self.load(op::LIGHT.0, 0, mode, LIGHT)?;
        let mut new = old.clone();
        let l = if at == 0 { &mut new[..SIDE_AT] } else { &mut new[SIDE_AT..SIDE_AT + 8] };
        l[0] = e.code;
        if e.flags & SPEED != 0 {
            l[2] = match v["speed"].as_u64() {
                Some(n @ 1..=3) => 6 - 2 * n as u8,
                None if v["speed"].is_null() => 2,
                _ => return invalid("speed must be 1, 2 or 3"),
            };
        }
        if e.flags & DIR != 0 {
            l[3] = match v["direction"].as_u64() {
                Some(n @ 1..=2) => n as u8 - 1,
                None if v["direction"].is_null() => 0,
                _ => return invalid("direction must be 1 or 2"),
            };
        }
        let tail = l.len() - 5;
        if e.colors > 0 {
            let Some([c]) = v["colors"].as_array().map(|a| &a[..]) else { return invalid("wrong number of colors for this effect") };
            l[tail + 2..].copy_from_slice(&color(c)?);
        }
        if e.flags & KEYS == 0 {
            l[tail] = (e.colors == 0) as u8;
        } else {
            let Some(map) = v["keys"].as_object() else { return invalid("key colors are missing") };
            let keys = lit();
            if map.keys().any(|id| keys.iter().all(|k| k.0.id.to_string() != *id)) {
                return invalid("unknown key");
            }
            let mut data = vec![];
            for (k, led) in &keys {
                let [r, g, b] = map.get(&k.id.to_string()).map_or(Ok([0; 3]), color)?;
                data.extend([*led, r, g, b]);
            }
            // None: only the effect, with the colors the keyboard has, which it does not tell.
            if !map.is_empty() {
                for part in data.chunks(PART) {
                    self.order(op::COLORS, 0, mode, part.len(), part)?;
                }
                self.painted[mode as usize] = map.clone();
            }
        }
        self.put_light(mode, &old, &new)
    }

    /// It takes a moment to show the change.
    fn put_light(&self, mode: u8, old: &[u8], new: &[u8]) -> Result<()> {
        // The shape of the last bytes is left alone.
        for (from, to) in [(0, SIDE_AT), (SIDE_AT, SIDE_AT + 8)] {
            if old[from..to] != new[from..to] {
                self.order(op::LIGHT.1, from, mode, to - from, &new[from..to])?;
            }
        }
        for _ in 0..10 {
            self.io.pause(20);
            if self.load(op::LIGHT.0, 0, mode, LIGHT)?[..SIDE_AT + 8] == new[..SIDE_AT + 8] {
                return Ok(());
            }
        }
        Err(Error::Rejected("the keyboard did not confirm the change".into()))
    }

    fn put_byte(&self, op: (u8, u8), mode: u8, at: usize, value: u8) -> Result<()> {
        let old = self.load(op.0, 0, mode, 4)?;
        let mut new = old.clone();
        new[at] = value;
        self.save(op, 0, mode, &old, &new)
    }
}

impl<P: Port> Driver for NuPhy<P> {
    fn id(&self) -> String {
        format!("{:04x}-{:04x}", ID.0, ID.1)
    }
    fn name(&self) -> String {
        NAME.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let now = self.start()?;
        let mut out = vec![];
        let mut s = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        let raw = self.load(op::KEYS.0, 0, 0, 8 * LAYER)?;
        let mut lists = vec![];
        for mode in 0..2 {
            let all = split(&self.macro_table(mode)?);
            let known = all.as_ref().map(|all| self.known(mode, all));
            let taken = all.iter().flatten().zip(known.iter().flatten()).zip(1..).filter(|((s, k), _)| !s.is_empty() && k.is_none()).map(|(_, id)| id).collect();
            lists.push((known.map(|k| k.into_iter().flatten().collect::<Vec<_>>()), taken));
        }
        for (id, label, first) in KEYMAPS {
            let value: Map<_, _> = keys().iter().map(|(k, at)| {
                let text = |layer: usize| via_keymap::text(u16::from_be_bytes([raw[layer * LAYER + 2 * at], raw[layer * LAYER + 2 * at + 1]]));
                (k.id.to_string(), json!({ "n": text(first), "f": text(first + 1) }))
            }).collect();
            let mut actions = actions(lists[(first >= 4) as usize].0.as_deref().unwrap_or_default());
            // The layers of the other mode.
            actions.retain(|a| a.group != "Layers" || a.label.contains("Windows") == (first >= 4));
            let layers = if first % 4 == 0 { vec!["Normal", "With Fn"] } else { vec!["With Fn2", "With Fn3"] };
            s(id, "Keys", label, Kind::KeyMap { keys: keys().into_iter().map(|k| k.0).collect(), actions, layers, combo: via_keymap::COMBO }, value.into(), "");
        }
        for ((id, label), (list, taken)) in MACROS.into_iter().zip(lists) {
            if let Some(list) = list {
                s(id, "Macros", label, Kind::Macros { keys: crate::usages::all(), max: MAX_MACROS, repeat: false, taken }, json!(list), MACRO_HELP);
            }
        }
        let here = now.mode as usize;
        let help = "For the mode the switch of the keyboard is in, Windows or Mac.";
        let locks = self.load(op::LOCKS.0, 0, now.mode, 4)?;
        if locks[1..].iter().all(|b| *b < 2) {
            for (id, label, at) in LOCKS {
                s(id[here], "Keys", label, Kind::Toggle, json!(locks[at] == 1), help);
            }
        }
        if let corner @ 0..=1 = self.load(op::CORNER.0, CORNER_AT, 0, 1)?[0] {
            s(CORNER, "Keys", "Fitted in the corner", Kind::Choice { options: vec![opt(0, "Knob"), opt(1, "Key")] }, json!(corner), "");
        }
        if now.light {
            let l = self.load(op::LIGHT.0, 0, now.mode, LIGHT)?;
            let kind = |all: Vec<Fx>, keys| {
                let options = all.iter().map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, speed: f.flags & SPEED != 0, direction: f.flags & DIR != 0, keys: f.flags & KEYS != 0, exact: false }).collect();
                Kind::Effect { options, keys }
            };
            let level = |n: u8| if n <= 100 { json!(n) } else { Value::Null };
            let percent = || Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" };
            let mut value = Self::effect(&l[..SIDE_AT], &effects());
            if l[0] == PER_KEY {
                value["keys"] = self.painted[here].clone().into();
            }
            s(EFFECT[here], "Lighting", "Effect", kind(effects(), lit().into_iter().map(|k| k.0).collect()), value, help);
            s(BRIGHTNESS.0[here], "Lighting", "Brightness", percent(), level(l[BRIGHTNESS.1]), "");
            s(SIDE[here], "Side lights", "Effect", kind(side_effects(), vec![]), Self::effect(&l[SIDE_AT..SIDE_AT + 8], &side_effects()), help);
            s(SIDE_BRIGHTNESS.0[here], "Side lights", "Brightness", percent(), level(l[SIDE_BRIGHTNESS.1]), "");
        }
        let sleep = self.load(op::SLEEP.0, 0, 0, 4)?;
        if sleep[0] < 2 {
            s(SLEEP, "Power", "Sleep when idle", Kind::Toggle, json!(sleep[0] == 1), "");
        }
        for (id, label, at) in SLEEPS {
            let value = if (5..=127).contains(&sleep[at]) { json!(sleep[at]) } else { Value::Null };
            s(id, "Power", label, Kind::Range { min: 5.0, max: 127.0, step: 1.0, unit: "min" }, value, "");
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let on = || v.as_bool().map(u8::from).ok_or(Error::Invalid("expected true or false".into()));
        let now = self.start()?;
        let here = now.mode as usize;
        if let Some(k) = KEYMAPS.iter().find(|k| k.0 == id) {
            return self.put_keys(k.2, v);
        }
        if let Some(mode) = MACROS.iter().position(|m| m.0 == id) {
            return self.put_macros(mode, v);
        }
        if let Some(l) = LOCKS.iter().find(|l| l.0[here] == id) {
            return self.put_byte(op::LOCKS, now.mode, l.2, on()?);
        }
        if let Some(l) = SLEEPS.iter().find(|l| l.0 == id) {
            return self.put_byte(op::SLEEP, 0, l.2, whole(v, 5, 127)?);
        }
        match id {
            SLEEP => self.put_byte(op::SLEEP, 0, 0, on()?),
            CORNER => {
                let old = self.load(op::CORNER.0, CORNER_AT, 0, 1)?;
                self.save(op::CORNER, CORNER_AT, 0, &old, &[whole(v, 0, 1)?])
            }
            _ if now.light && id == EFFECT[here] => self.put_effect(now.mode, 0, &effects(), v),
            _ if now.light && id == SIDE[here] => self.put_effect(now.mode, SIDE_AT, &side_effects(), v),
            _ => {
                let Some((_, at)) = [BRIGHTNESS, SIDE_BRIGHTNESS].into_iter().find(|b| b.0[here] == id && now.light) else { return invalid("unknown setting") };
                // Alone: the keyboard changes its color to match.
                let level = whole(v, 0, 100)?;
                self.order(op::LIGHT.1, at, now.mode, 1, &[level])?;
                if self.load(op::LIGHT.0, 0, now.mode, LIGHT)?[at] == level { Ok(()) } else { Err(Error::Rejected("the keyboard did not confirm the change".into())) }
            }
        }
    }

    fn stored(&self, id: &str) -> bool {
        MACROS.iter().any(|m| m.0 == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    /// The keyboard of the source: its numbers, with memory behind each order.
    struct State {
        secret: u8,
        firmware: [u8; 6],
        mode: u8,
        keys: Vec<u8>,
        macros: Vec<u8>,
        light: [Vec<u8>; 2],
        locks: [Vec<u8>; 2],
        sleep: Vec<u8>,
        corner: Vec<u8>,
        colors: BTreeMap<u8, [u8; 3]>,
        reply: Vec<u8>,
        /// Order, address and data.
        writes: Vec<(u8, usize, Vec<u8>)>,
    }
    #[derive(Clone)]
    struct Fake(Rc<RefCell<State>>);

    fn sum(b: &[u8]) -> u8 {
        b.iter().fold(0, |s, b| s.wrapping_add(*b))
    }

    impl Port for Fake {
        fn write(&self, p: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            let p = &p[1..];
            assert_eq!((p.len(), p[0], p[2], p[3]), (64, 0x55, 0, sum(&p[4..])));
            let mut r = vec![0; 64];
            r[..2].copy_from_slice(&[0xaa, p[1]]);
            if p[1] == 0xee {
                s.secret = p[28];
                r[4..8].fill(s.secret);
                r[8..].iter_mut().zip(&p[8..]).for_each(|(r, p)| *r = p ^ s.secret);
            } else {
                r[4..8].copy_from_slice(&p[4..8]);
                let plain: Vec<u8> = p[4..].iter().map(|b| b ^ s.secret).collect();
                let (len, at, mode, data) = (plain[0] as usize, u16::from_le_bytes([plain[1], plain[2]]) as usize, plain[3] as usize, &plain[4..]);
                let mut base = [&[s.mode], &SHAPE[..]].concat();
                let mut firmware = s.firmware.to_vec();
                let (memory, at, write) = match p[1] {
                    0xa0 => (&mut base, at, false),
                    0xa1 => (&mut firmware, at, false),
                    op @ (0xb2 | 0xb3) => (&mut s.keys, at, op == 0xb3),
                    op @ (0xc2 | 0xc3) => (&mut s.macros, at, op == 0xc3),
                    op @ (0xd5 | 0xd6) => (&mut s.light[mode], at, op == 0xd6),
                    op @ (0xe1 | 0xe2) => (&mut s.locks[mode], at, op == 0xe2),
                    op @ (0xf3 | 0xf5) => (&mut s.sleep, at, op == 0xf5),
                    op @ (0xfb | 0xfc) => (&mut s.corner, at - 168, op == 0xfc),
                    0xd8 => {
                        s.colors.extend(data[..len].chunks(4).map(|c| (c[0], [c[1], c[2], c[3]])));
                        (&mut base, 0, false)
                    }
                    op => panic!("order {op:02x}"),
                };
                if write {
                    memory[at..at + len].copy_from_slice(&data[..len]);
                    s.writes.push((p[1], at, data[..len].to_vec()));
                } else if p[1] != 0xd8 {
                    r[8..8 + len].iter_mut().zip(&memory[at..at + len]).for_each(|(r, b)| *r = b ^ s.secret);
                }
            }
            r[3] = sum(&r[4..]);
            s.reply = r;
            Ok(())
        }
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms == 0 { vec![] } else { std::mem::take(&mut self.0.borrow_mut().reply) };
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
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
        s.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// With the replies the source recorded, and the switch on Windows.
    fn keyboard() -> (NuPhy<Fake>, Fake) {
        let mut keys = vec![0; 8 * LAYER];
        for layer in [0, 4] {
            keys[layer * LAYER..][..56].copy_from_slice(&bytes("00 29 00 69 00 6a 7e 06 7e 07 7e 08 7e 16 00 ac 00 ae 00 ab 00 a8 00 aa 00 a9 7e 0b 00 49 00 00 00 35 00 1e 00 1f 00 20 00 21 00 22 00 23 00 24 00 25 00 26 00 27 00 2d"));
            for (at, code) in [(60, 0xa8), (96, 0xaa), (97, 0xa9)] {
                keys[layer * LAYER + 2 * at + 1] = code;
            }
        }
        let mut macros = vec![0; 2 * MACRO_AREA];
        macros[..MACRO_HEAD].chunks_mut(2).for_each(|p| p[0] = 0x40);
        macros[MACRO_HEAD + 2] = 0x80;
        let light = ["11 19 03 00 00 00 40 00 35 00 28 02 00 00 6f 00 33 00 ff 00 00 02", "06 32 02 00 01 00 00 05 80 04 3c 02 01 00 ff 00 00 00 00 00 00 00"].map(bytes);
        let locks = [vec![2, 0, 0, 0], vec![2, 0, 0, 0]];
        let state = State { secret: 0x11, firmware: [0, 0, 2, 0xaa, 7, 0], mode: 1, keys, macros, light, locks, sleep: vec![1, 6, 0x18, 4], corner: vec![0], colors: BTreeMap::new(), reply: vec![], writes: vec![] };
        let f = Fake(Rc::new(RefCell::new(state)));
        (NuPhy::new(f.clone()), f)
    }

    fn value(k: &mut NuPhy<Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).unwrap_or_else(|| panic!("{id}")).value
    }

    #[test]
    fn recorded_packets() {
        struct Once(RefCell<Vec<Vec<u8>>>, RefCell<Vec<u8>>);
        impl Port for Once {
            fn write(&self, b: &[u8]) -> Result<()> {
                self.0.borrow_mut().push(b[1..].to_vec());
                Ok(())
            }
            fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
                let r = if ms == 0 { vec![] } else { std::mem::take(&mut *self.1.borrow_mut()) };
                b[..r.len()].copy_from_slice(&r);
                Ok(r.len())
            }
            fn feature(&self, _: &[u8]) -> Result<()> {
                unreachable!()
            }
            fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
                unreachable!()
            }
            fn pause(&self, _: u64) {}
        }
        let mut reply = bytes("aa f3 00 c3 5e 5a 5a 5a 5b 5c 42 5e");
        reply.resize(64, 0);
        let k = NuPhy::new(Once(RefCell::default(), RefCell::new(reply)));
        assert_eq!(k.load(op::SLEEP.0, 0, 0, 4), Ok(vec![1, 6, 0x18, 4]));
        assert!(k.start().is_err());
        let sent = k.io.0.borrow();
        assert_eq!(sent[0][4..8], [0x5e, 0x5a, 0x5a, 0x5a]);
        assert_eq!(sent[1], bytes("55 ee 00 61 00 00 00 00 01 04 07 0a 0d 10 13 16 19 1c 1f 22 25 28 2b 2e 31 34 37 3a 5a 40 43 46 49 4c 4f 52 55 58 5b 5e 61 64 67 6a 6d 70 73 76 79 7c 7f 82 85 88 8b 8e 91 94 97 9a 9d a0 a3 a6"));
    }

    #[test]
    fn keys_and_knob() {
        let (mut k, f) = keyboard();
        let now = value(&mut k, "nuphy_keymap_win");
        assert_eq!((&now["110"]["n"], &now["201"]["n"], &now["202"]["n"], &now["203"]["n"]), (&json!("00000029"), &json!("000100aa"), &json!("000100a8"), &json!("000100a9")));
        k.write("nuphy_keymap_win", &json!({ "30": { "n": "00000129" }, "203": { "f": "000100bd" } })).unwrap();
        k.write("nuphy_keymap_mac_2", &json!({ "31": { "f": "00015221" } })).unwrap();
        let s = f.0.borrow();
        assert_eq!((s.keys[4 * LAYER + 96..][..2].to_vec(), s.keys[5 * LAYER + 194..][..2].to_vec(), s.keys[3 * LAYER + 98..][..2].to_vec()), (vec![1, 0x29], vec![0, 0xbd], vec![0x52, 0x21]));
        assert_eq!(s.writes.len(), 3);
        drop(s);
        // Its own layers, macros that exist, and nothing that erases or updates the keyboard.
        for bad in ["00015221", "00017700", "00017e00", "00017e13", "0001ffff", "x"] {
            assert!(k.write("nuphy_keymap_win", &json!({ "30": { "n": bad } })).is_err(), "{bad}");
        }
        assert!(k.write("nuphy_keymap_win", &json!({ "200": { "n": "00000004" } })).is_err() && k.write("nuphy_keymap_win", &json!({ "30": { "x": "00000004" } })).is_err());
        assert_eq!(f.0.borrow().writes.len(), 3);
    }

    #[test]
    fn stored_macros() {
        let (mut k, f) = keyboard();
        assert_eq!((value(&mut k, "nuphy_macros_win"), value(&mut k, "nuphy_macros_mac")), (json!([]), json!([])));
        let list = json!([{ "id": 2, "name": "Hello", "events": [{ "t": "down", "key": 4 }, { "t": "wait", "ms": 300 }, { "t": "up", "key": 4 }] }]);
        k.write("nuphy_macros_win", &list).unwrap();
        {
            let s = f.0.borrow();
            let area = &s.macros[MACRO_AREA..];
            assert_eq!((&area[..6], &area[64..76]), (&[72, 0, 64, 0, 72, 0][..], &[0x2c, 1, 0x40, 4, 0, 0, 0x80, 4, 0, 0, 0x80, 0][..]));
        }
        assert_eq!(value(&mut k, "nuphy_macros_win"), list);
        k.write("nuphy_keymap_win", &json!({ "202": { "n": "00017701" } })).unwrap();
        assert!(k.write("nuphy_keymap_mac", &json!({ "202": { "n": "00017701" } })).is_err());
        assert!(matches!(k.write("nuphy_macros_win", &json!([])), Err(Error::Invalid(m)) if m.contains("Hello")));
        for bad in [json!([{ "t": "wait", "ms": 5 }, { "t": "down", "key": 4 }, { "t": "up", "key": 4 }]), json!([{ "t": "wheel", "up": true }]), json!([{ "t": "down", "key": 4 }, { "t": "wait", "ms": 70000 }, { "t": "up", "key": 4 }])] {
            assert!(k.write("nuphy_macros_mac", &json!([{ "id": 1, "name": "x", "events": bad }])).is_err());
        }
        // 496 steps fit, and no more.
        let long = |n: usize| (0..n).flat_map(|_| [json!({ "t": "down", "key": 4 }), json!({ "t": "up", "key": 4 })]).collect::<Vec<_>>();
        assert!(k.write("nuphy_macros_mac", &json!([{ "id": 1, "name": "x", "events": long(249) }])).is_err());
        k.write("nuphy_macros_mac", &json!([{ "id": 1, "name": "x", "events": long(248) }])).unwrap();
        assert_eq!(value(&mut k, "nuphy_macros_mac")[0]["events"].as_array().unwrap().len(), 496);
    }

    #[test]
    fn lights() {
        let (mut k, f) = keyboard();
        assert_eq!(value(&mut k, EFFECT[1]), json!({ "effect": "wave", "speed": 2, "direction": 1 }));
        assert_eq!(value(&mut k, SIDE[1]), json!({ "effect": "rhythm" }));
        k.write(EFFECT[1], &json!({ "effect": "rain-color", "colors": ["#102030"], "speed": 3 })).unwrap();
        k.write(SIDE[1], &json!({ "effect": "static", "colors": ["#0000ff"] })).unwrap();
        k.write(BRIGHTNESS.0[1], &json!(80)).unwrap();
        assert_eq!(f.0.borrow().writes, [(0xd6, 0, bytes("0f 32 00 00 00 00 10 20 30")), (0xd6, 9, bytes("02 3c 02 00 00 00 00 ff")), (0xd6, 1, vec![80])]);
        assert_eq!(value(&mut k, EFFECT[1]), json!({ "effect": "rain-color", "colors": ["#102030"], "speed": 3 }));
        let keys = json!({ "110": "#ff0000", "202": "#00ff00", "89": "#0000ff" });
        k.write(EFFECT[1], &json!({ "effect": "keys", "keys": keys })).unwrap();
        assert_eq!(value(&mut k, EFFECT[1]), json!({ "effect": "keys", "keys": keys }));
        let s = f.0.borrow();
        assert_eq!((s.colors.len(), s.colors[&0], s.colors[&82], s.colors[&83], s.colors[&1]), (84, [255, 0, 0], [0, 0, 255], [0, 255, 0], [0; 3]));
        drop(s);
        f.0.borrow_mut().mode = 0;
        assert_eq!(value(&mut k, EFFECT[0]), json!({ "effect": "gaming", "colors": ["#400035"], "speed": 1 }));
        for bad in [json!({ "effect": "keys" }), json!({ "effect": "keys", "keys": { "201": "#ffffff" } }), json!({ "effect": "static" }), json!({ "effect": "wave", "speed": 4 }), json!({ "effect": "wave", "direction": 3 })] {
            assert!(k.write(EFFECT[0], &bad).is_err(), "{bad}");
        }
        // What is chosen for one mode does not reach the other.
        assert!(k.write(EFFECT[1], &json!({ "effect": "static", "colors": ["#0000ff"] })).is_err());
        // Colors the keyboard had and does not tell: going back to them does not turn them off.
        f.0.borrow_mut().light[0][0] = PER_KEY;
        let now = k.read().unwrap();
        let mut original = Map::from_iter([(EFFECT[0].to_string(), value(&mut k, EFFECT[0]))]);
        let mut now = crate::service::change(&mut k, &now, EFFECT[0], &json!({ "effect": "static", "colors": ["#0000ff"] })).unwrap();
        f.0.borrow_mut().colors.clear();
        assert_eq!(crate::service::undo(&mut k, &mut now, &mut original), Ok(None));
        assert!(f.0.borrow().light[0][0] == PER_KEY && f.0.borrow().colors.is_empty());
        // Older firmware has other lights.
        f.0.borrow_mut().firmware = [16, 0, 1, 0xaa, 6, 0];
        assert!(k.read().unwrap().iter().all(|s| !EFFECT.contains(&s.id)) && k.write(BRIGHTNESS.0[0], &json!(5)).is_err());
    }

    #[test]
    fn locks_sleep_and_corner() {
        let (mut k, f) = keyboard();
        assert_eq!([SLEEP, "nuphy_sleep_1", "nuphy_sleep_2", CORNER, "nuphy_alt_tab_win"].map(|id| value(&mut k, id)), [json!(true), json!(6), json!(24), json!(0), json!(false)]);
        for (id, v) in [("nuphy_alt_tab_win", json!(true)), ("nuphy_sleep_2", json!(127)), (SLEEP, json!(false)), (CORNER, json!(1))] {
            k.write(id, &v).unwrap();
        }
        assert_eq!(f.0.borrow().writes, [(0xe2, 0, vec![2, 0, 0, 1]), (0xf5, 0, vec![1, 6, 127, 4]), (0xf5, 0, vec![0, 6, 127, 4]), (0xfc, 0, vec![1])]);
        assert_eq!(f.0.borrow().locks[0], [2, 0, 0, 0]);
        for (id, v) in [("nuphy_sleep_1", json!(4)), ("nuphy_sleep_1", json!(128)), (CORNER, json!(2)), (SLEEP, json!(1)), ("x", json!(1))] {
            assert!(k.write(id, &v).is_err(), "{id} {v}");
        }
        assert_eq!(f.0.borrow().writes.len(), 4);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut keyboard().0, &[]);
    }
}
