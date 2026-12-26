// SPDX-FileCopyrightText: 2026 QMK
// SPDX-FileCopyrightText: 2020 Ilya Zhuravlev (Vial)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Macros of QMK keyboards: one buffer with every macro, each ending in a zero. Format per QMK's
//! quantum/dynamic_keymap.c and Vial's macro_action.py (GPL-2.0-or-later).

use crate::device::*;
use crate::macros::{self, Event, Macro};
use crate::madlions;
use crate::usages;
use crate::via::{CHUNK, Io, UNHANDLED, Via};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const COUNT: u8 = 0x0c;
const SIZE: u8 = 0x0d;
pub const GET: u8 = 0x0e;
pub const SET: u8 = 0x0f;
const PREFIX: u8 = 1;
const TAP: u8 = 1;
const DOWN: u8 = 2;
const UP: u8 = 3;
const DELAY: u8 = 4;
const SHIFT: u8 = 0xe1;
/// Mouse keycodes since the renumbering.
const BUTTON: u8 = 0xd1;
const WHEEL: [u8; 2] = [0xda, 0xd9];
/// Longest wait in one step that every firmware can count.
const MAX_WAIT: u32 = 32_000;
/// Plenty: the largest known buffer is about 8 KB.
const MAX_SIZE: u16 = 0x7fff;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    /// No prefix and no waits.
    Old,
    /// Waits in decimal digits, ended by a bar.
    Digits,
    /// Vial and Madlions: waits in two base 255 digits.
    Base255,
}

/// Key and shift that type a character on a US keyboard, as the firmware does.
fn typed(c: u8) -> Option<(u8, bool)> {
    const SIGNS: [(&[u8; 2], u8); 11] = [(b"-_", 0x2d), (b"=+", 0x2e), (b"[{", 0x2f), (b"]}", 0x30), (b"\\|", 0x31), (b";:", 0x33), (b"'\"", 0x34), (b"`~", 0x35), (b",<", 0x36), (b".>", 0x37), (b"/?", 0x38)];
    Some(match c {
        b'a'..=b'z' => (c - b'a' + 4, false),
        b'A'..=b'Z' => (c - b'A' + 4, true),
        b'1'..=b'9' => (c - b'1' + 0x1e, false),
        b'0' => (0x27, false),
        b'\n' => (0x28, false),
        b'\t' => (0x2b, false),
        b' ' => (0x2c, false),
        _ => {
            if let Some(i) = b"!@#$%^&*()".iter().position(|s| *s == c) {
                return Some((0x1e + i as u8, true));
            }
            SIGNS.iter().find_map(|(s, k)| s.iter().position(|s| *s == c).map(|i| (*k, i == 1)))?
        }
    })
}

/// `None` if there is anything this app does not write.
pub fn decode(mut b: &[u8], f: Format) -> Option<Vec<Event>> {
    let mut out = vec![];
    while let [c, rest @ ..] = b {
        let order = match (f, rest) {
            (Format::Old, _) if (TAP..=UP).contains(c) => Some((*c, rest)),
            (Format::Old, _) => None,
            (_, [op, rest @ ..]) if *c == PREFIX => Some((*op, rest)),
            _ if *c == PREFIX => return None,
            _ => None,
        };
        let Some((op, rest)) = order else {
            let (key, shift) = typed(*c)?;
            let press = [Event::Down { key }, Event::Up { key }];
            if shift {
                out.push(Event::Down { key: SHIFT });
            }
            out.extend(press);
            if shift {
                out.push(Event::Up { key: SHIFT });
            }
            b = rest;
            continue;
        };
        b = match (op, rest) {
            (TAP..=UP, [k, rest @ ..]) => {
                let button = k.wrapping_sub(BUTTON) + 1;
                match (op, *k) {
                    (TAP, k) if WHEEL.contains(&k) => out.push(Event::Wheel { up: k == WHEEL[1] }),
                    (_, key) => {
                        let mouse = (BUTTON..BUTTON + 5).contains(&key);
                        if op != UP {
                            out.push(if mouse { Event::Press { button } } else { Event::Down { key } });
                        }
                        if op != DOWN {
                            out.push(if mouse { Event::Release { button } } else { Event::Up { key } });
                        }
                    }
                }
                rest
            }
            (DELAY, rest) if f == Format::Digits => {
                let n = rest.iter().position(|d| *d == b'|')?;
                let ms = rest[..n].iter().try_fold(0u32, |ms, d| ms.checked_mul(10)?.checked_add(d.is_ascii_digit().then(|| (d - b'0') as u32)?))?;
                out.push(Event::Wait { ms });
                &rest[n + 1..]
            }
            (DELAY, [lo, hi, rest @ ..]) if f == Format::Base255 => {
                out.push(Event::Wait { ms: lo.checked_sub(1)? as u32 + hi.checked_sub(1)? as u32 * 255 });
                rest
            }
            _ => return None,
        };
    }
    macros::check(&out).ok()?;
    Some(out)
}

/// `mouse`: the firmware uses the new mouse keycodes.
pub fn encode(events: &[Event], f: Format, mouse: bool) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut events = events.iter().copied().peekable();
    while let Some(e) = events.next() {
        let (op, key) = match e {
            // One tap takes half the space of a press and a release.
            Event::Down { key } if events.next_if_eq(&Event::Up { key }).is_some() => (TAP, key),
            Event::Down { key } => (DOWN, key),
            Event::Up { key } => (UP, key),
            Event::Wait { ms } => {
                if f == Format::Old {
                    return invalid("this keyboard's firmware does not support waits in macros");
                }
                if ms > MAX_WAIT {
                    return Err(Error::Invalid(format!("each wait can last at most {MAX_WAIT} ms")));
                }
                out.extend([PREFIX, DELAY]);
                match f {
                    Format::Base255 => out.extend([(ms % 255) as u8 + 1, (ms / 255) as u8 + 1]),
                    _ => out.extend(format!("{ms}|").bytes()),
                }
                continue;
            }
            _ if !mouse => return invalid("this keyboard's firmware does not support the mouse in macros"),
            Event::Press { button } => (DOWN, BUTTON + button - 1),
            Event::Release { button } => (UP, BUTTON + button - 1),
            Event::Wheel { up } => (TAP, WHEEL[up as usize]),
        };
        if f != Format::Old {
            out.push(PREFIX);
        }
        out.extend([op, key]);
    }
    Ok(out)
}

/// The macros in the buffer, at least `count`. Whatever follows the last one is kept as more macros.
fn split(raw: &[u8], count: u8) -> Vec<Vec<u8>> {
    // The last byte is not data: it marks an unfinished write.
    let data = &raw[..raw.len().saturating_sub(1)];
    let end = data.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    let mut out: Vec<Vec<u8>> = data[..end].split(|b| *b == 0).map(<[u8]>::to_vec).collect();
    out.resize(out.len().max(count as usize), vec![]);
    out
}

impl<I: Io> Via<I> {
    fn macro_format(&self) -> Format {
        match &self.vial {
            Some(v) if v.protocol >= 2 => Format::Base255,
            None if self.version >= 11 => Format::Digits,
            None if madlions::board(self.ids.0, self.ids.1).is_some() => Format::Base255,
            _ => Format::Old,
        }
    }

    /// The whole buffer, or `None` if the firmware does not have one.
    fn macro_buffer(&self) -> Result<Option<Vec<u8>>> {
        let r = self.ask(&[SIZE])?;
        let size = u16::from_be_bytes([r[1], r[2]]);
        if r[0] == UNHANDLED || !(2..=MAX_SIZE).contains(&size) {
            return Ok(None);
        }
        let mut out = vec![];
        for at in (0..size).step_by(CHUNK) {
            let n = (CHUNK as u16).min(size - at);
            let [hi, lo] = at.to_be_bytes();
            let r = self.ask(&[GET, hi, lo, n as u8])?;
            if r[0] == UNHANDLED {
                return Ok(None);
            }
            out.extend(&r[4..4 + n as usize]);
        }
        Ok(Some(out))
    }

    /// What this app can show of the buffer, with the names it remembers, and the numbers of the rest.
    fn parse_macros(&mut self, raw: &[u8], count: u8) -> (Vec<Macro>, Vec<u8>) {
        let f = self.macro_format();
        let (mut shown, mut taken) = (BTreeMap::new(), vec![]);
        for (id, b) in (1..=count).zip(split(raw, count)).filter(|(_, b)| !b.is_empty()) {
            let Some(events) = decode(&b, f) else {
                taken.push(id);
                continue;
            };
            let name = self.macros.get(&id).filter(|m| m.events == events).map_or_else(|| format!("Macro {id}"), |m| m.name.clone());
            shown.insert(id, Macro { id, name, events, repeat: Default::default() });
        }
        self.macros = shown;
        (self.macros.values().cloned().collect(), taken)
    }

    pub fn read_macros(&mut self, out: &mut Vec<Setting>) -> Result<()> {
        let count = self.count(COUNT)?;
        if count == 0 {
            return Ok(());
        }
        // It can take hundreds of requests: read once, and again whenever it is written.
        let raw = match self.macro_raw.take() {
            Some(raw) => raw,
            None => match self.macro_buffer()? {
                Some(raw) => raw,
                None => return Ok(()),
            },
        };
        let (list, taken) = self.parse_macros(&raw, count);
        let used = split(&raw, 0).iter().map(|m| m.len() + 1).sum::<usize>();
        let free = raw.len().saturating_sub(used + 1);
        self.macro_raw = Some(raw);
        out.push(Setting { id: "macros", group: "Macros", label: "Keyboard macros".into(), kind: Kind::Macros { keys: usages::all(), max: count, repeat: false, taken }, value: json!(list), help: "They are stored unencrypted in the keyboard memory and work without any program. Do not record passwords. Many online games ban macros." });
        out.push(Setting { id: "macro_memory", group: "Information", label: "Free macro memory".into(), kind: Kind::Info, value: json!(format!("{free} bytes")), help: "" });
        Ok(())
    }

    pub fn write_macros(&mut self, v: &Value) -> Result<()> {
        let count = self.count(COUNT)?;
        let want = macros::parse(v, count, false)?;
        self.unlocked()?;
        self.macro_raw = None;
        let Some(raw) = self.macro_buffer()? else { return invalid("this keyboard does not have that setting") };
        let (now, taken) = self.parse_macros(&raw, count);
        if let Some(m) = want.iter().find(|m| taken.contains(&m.id)) {
            return Err(Error::Invalid(format!("macro {} was made with another program and cannot be read", m.id)));
        }
        let (f, mouse) = (self.macro_format(), self.codes() >= crate::via_keymap::NEW);
        let mut slots = split(&raw, count);
        for m in &now {
            if want.iter().all(|w| w.id != m.id) {
                slots[m.id as usize - 1].clear();
            }
        }
        for w in &want {
            // What does not change keeps its bytes, even if another program wrote them another way.
            if now.iter().all(|m| (m.id, &m.events) != (w.id, &w.events)) {
                slots[w.id as usize - 1] = encode(&w.events, f, mouse)?;
            }
        }
        let mut new: Vec<u8> = slots.iter().flat_map(|s| [&s[..], &[0]].concat()).collect();
        // Trailing empty macros need no room.
        new.truncate(new.iter().rposition(|b| *b != 0).map_or(0, |i| i + 2));
        if new.len() >= raw.len() {
            return invalid("it does not fit in the keyboard memory");
        }
        new.resize(raw.len(), 0);
        self.store_macros(&raw, &new)?;
        for w in want {
            self.macros.insert(w.id, w);
        }
        Ok(())
    }

    /// Writes only the parts that change. Until the last byte is zero again the firmware plays no macro.
    fn store_macros(&self, old: &[u8], new: &[u8]) -> Result<()> {
        if old == new {
            return Ok(());
        }
        let put = |at: usize, data: &[u8]| {
            let [hi, lo] = (at as u16).to_be_bytes();
            let r = self.ask(&[&[SET, hi, lo, data.len() as u8], data].concat())?;
            if r[0] == UNHANDLED { Err(Error::Rejected("unsupported command".into())) } else { Ok(()) }
        };
        let last = new.len() - 1;
        put(last, &[0xff])?;
        for (i, (a, b)) in old[..last].chunks(CHUNK).zip(new[..last].chunks(CHUNK)).enumerate() {
            if a != b {
                put(i * CHUNK, b)?;
            }
        }
        put(last, &[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let e = vec![Event::Down { key: 0xe0 }, Event::Down { key: 4 }, Event::Up { key: 4 }, Event::Wait { ms: 300 }, Event::Up { key: 0xe0 }, Event::Press { button: 5 }, Event::Release { button: 5 }, Event::Wheel { up: true }, Event::Wheel { up: false }];
        assert_eq!(encode(&e, Format::Digits, true).unwrap(), [&[1, 2, 0xe0, 1, 1, 4, 1, 4][..], b"300|", &[1, 3, 0xe0, 1, 2, 0xd5, 1, 3, 0xd5, 1, 1, 0xd9, 1, 1, 0xda]].concat());
        assert_eq!(encode(&e[3..4], Format::Base255, false).unwrap(), [1, 4, 46, 2]);
        assert_eq!(encode(&e[..3], Format::Old, false).unwrap(), [2, 0xe0, 1, 4]);
        for f in [Format::Digits, Format::Base255] {
            assert_eq!(decode(&encode(&e, f, true).unwrap(), f), Some(e.clone()));
            for ms in [1, 254, 255, 256, MAX_WAIT] {
                let b = encode(&[Event::Wait { ms }], f, true).unwrap();
                assert!(!b.contains(&0), "a zero would end the macro");
                assert_eq!(decode(&b, f), Some(vec![Event::Wait { ms }]));
            }
        }
        assert!(encode(&[Event::Wait { ms: MAX_WAIT + 1 }], Format::Digits, true).is_err());
        assert!(encode(&e, Format::Old, true).is_err() && encode(&e, Format::Digits, false).is_err());
    }

    #[test]
    fn made_elsewhere() {
        let tap = |key| [Event::Down { key }, Event::Up { key }];
        assert_eq!(decode(b"a?", Format::Digits), Some([&tap(4)[..], &[Event::Down { key: SHIFT }], &tap(0x38), &[Event::Up { key: SHIFT }]].concat()));
        assert_eq!(decode(&[1, 4, b'z'], Format::Old), Some([tap(4), tap(0x1d)].concat()), "in the old format 1 is a tap");
        for b in [&[1][..], &[1, 1], &[1, 2, 4], &[1, 4, b'5'], &[1, 4, b'x', b'|'], &[1, 5, 4, 4], &[1, 9, 9], &[0xc3], &[1, 1, 0xa8], b"\x01\x0499999999999|"] {
            assert_eq!(decode(b, Format::Digits), None, "{b:?}");
        }
        for c in 0..=255 {
            assert!(typed(c).is_none_or(|(k, _)| usages::all().iter().any(|u| u.key == k)));
        }
    }

    #[test]
    fn slots() {
        assert_eq!(split(&[1, 0, 0, 2, 0, 0, 0xff], 2), [vec![1], vec![], vec![2]]);
        assert_eq!(split(&[0; 5], 2), vec![Vec::<u8>::new(); 2]);
        assert_eq!(split(&[], 1), [Vec::<u8>::new()]);
    }
}
