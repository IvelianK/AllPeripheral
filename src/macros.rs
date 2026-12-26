// SPDX-FileCopyrightText: 2026 Jyn (EasyRazer)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Macros: events common to all devices and their encoding on Razer keyboards, based on EasyRazer (GPL-3.0-or-later).

use crate::device::{Result, invalid};
use crate::usages;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

pub const MAX_EVENTS: usize = 2000;
/// Ten minutes.
const MAX_MS: u64 = 600_000;
/// The keyboard does not return a macro's last six bytes: pad with three 1 ms waits.
pub const PAD: [u8; 6] = [0x11, 1, 0x11, 1, 0x11, 1];

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "lowercase", deny_unknown_fields)]
pub enum Event {
    Down { key: u8 },
    Up { key: u8 },
    /// Mouse button, 1 to 5.
    Press { button: u8 },
    Release { button: u8 },
    Wheel { up: bool },
    Wait { ms: u32 },
}

/// Whether a macro starts over when it ends, on devices that can.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Once,
    /// While the button is held.
    Held,
    /// Until the button is pressed again.
    Toggle,
}

impl Repeat {
    fn once(&self) -> bool {
        *self == Repeat::Once
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Macro {
    pub id: u8,
    pub name: String,
    #[serde(default, skip_serializing_if = "Repeat::once")]
    pub repeat: Repeat,
    pub events: Vec<Event>,
}

/// List sorted by `id`, no duplicates. A macro cannot leave anything pressed when it ends.
pub fn parse(v: &Value, max: u8, repeat: bool) -> Result<Vec<Macro>> {
    let Ok(list) = Vec::<Macro>::deserialize(v) else { return invalid("malformed macro list") };
    if !list.is_sorted_by(|a, b| a.id < b.id) || list.iter().any(|m| !(1..=max).contains(&m.id)) {
        return invalid("macro number duplicated, out of order or out of range");
    }
    if !repeat && list.iter().any(|m| !m.repeat.once()) {
        return invalid("this device cannot repeat a macro");
    }
    list.iter().try_for_each(valid)?;
    Ok(list)
}

/// One read from a device that fails this could not be written back, nor any list with it.
pub fn valid(m: &Macro) -> Result<()> {
    if m.name.trim().is_empty() || m.name.chars().count() > 40 || m.name.chars().any(char::is_control) {
        return invalid("a macro name must be 1 to 40 characters");
    }
    check(&m.events)
}

/// Waits in a row as a single one, for devices that keep one per step.
pub fn join_waits(v: &Value) -> Value {
    let Ok(mut list) = Vec::<Macro>::deserialize(v) else { return v.clone() };
    for m in &mut list {
        m.events.dedup_by(|next, e| match (e, next) {
            (Event::Wait { ms }, Event::Wait { ms: more }) => {
                *ms = ms.saturating_add(*more);
                true
            }
            _ => false,
        });
    }
    serde_json::json!(list)
}

/// Also tells whether a macro read from a device can be shown and edited.
pub fn check(events: &[Event]) -> Result<()> {
    if events.is_empty() || events.len() > MAX_EVENTS {
        return invalid("a macro must have 1 to 2000 steps");
    }
    let known: BTreeSet<u8> = usages::all().iter().map(|u| u.key).collect();
    let (mut keys, mut buttons, mut ms) = (BTreeSet::new(), BTreeSet::new(), 0);
    for e in events {
        let ok = match *e {
            Event::Down { key } => known.contains(&key) && keys.insert(key),
            Event::Up { key } => keys.remove(&key),
            Event::Press { button } => (1..=5).contains(&button) && buttons.insert(button),
            Event::Release { button } => buttons.remove(&button),
            Event::Wheel { .. } => true,
            Event::Wait { ms: w } => {
                ms += w as u64;
                w > 0
            }
        };
        if !ok {
            return invalid("the macro presses something already pressed, releases something not pressed or has an unknown step");
        }
    }
    if !keys.is_empty() || !buttons.is_empty() {
        return invalid("the macro leaves a key or button pressed when it ends");
    }
    if ms > MAX_MS {
        return invalid("the macro lasts over ten minutes");
    }
    Ok(())
}

/// Waits are in polling intervals, which are milliseconds at 1000 Hz.
pub fn encode(events: &[Event]) -> Vec<u8> {
    let mut out = vec![];
    let mut held = 0;
    for e in events {
        match *e {
            Event::Down { key } => out.extend([1, key]),
            Event::Up { key } => out.extend([2, key]),
            Event::Press { button } => {
                held |= 1 << (button - 1);
                out.extend([8, held]);
            }
            Event::Release { button } => {
                held &= !(1 << (button - 1));
                out.extend([8, held]);
            }
            Event::Wheel { up } => out.extend([0x0a, if up { 1 } else { 0xff }]),
            Event::Wait { ms } => {
                let b = ms.to_be_bytes();
                let skip = (ms.leading_zeros() / 8).min(3) as usize;
                out.push(0x14 - skip as u8);
                out.extend(&b[skip..]);
            }
        }
    }
    out.extend(PAD);
    out
}

/// `None` if there is anything this app does not write.
pub fn decode(body: &[u8]) -> Option<Vec<Event>> {
    let mut b = body.strip_suffix(&PAD)?;
    let mut out = vec![];
    let mut held = 0u8;
    while let [code, rest @ ..] = b {
        let n = match code {
            1 | 2 | 8 | 0x0a => 1,
            0x11..=0x14 => (code - 0x10) as usize,
            _ => return None,
        };
        let (data, next) = rest.split_at_checked(n)?;
        match code {
            1 => out.push(Event::Down { key: data[0] }),
            2 => out.push(Event::Up { key: data[0] }),
            8 => {
                let changed = held ^ data[0];
                if changed.count_ones() != 1 {
                    return None;
                }
                let button = changed.trailing_zeros() as u8 + 1;
                out.push(if data[0] & changed != 0 { Event::Press { button } } else { Event::Release { button } });
                held = data[0];
            }
            0x0a => out.push(Event::Wheel { up: data[0] == 1 }),
            _ => out.push(Event::Wait { ms: data.iter().fold(0, |a, b| a << 8 | *b as u32) }),
        }
        b = next;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trip() {
        let e = vec![
            Event::Down { key: 4 }, Event::Wait { ms: 0x32 }, Event::Up { key: 4 }, Event::Press { button: 1 }, Event::Press { button: 2 }, Event::Release { button: 1 }, Event::Release { button: 2 },
            Event::Wheel { up: false }, Event::Wait { ms: 300 }, Event::Wait { ms: 70_000 }, Event::Wait { ms: 1 },
        ];
        let b = encode(&e);
        assert_eq!(b, [&[1, 4, 0x11, 0x32, 2, 4, 8, 1, 8, 3, 8, 2, 8, 0, 0x0a, 0xff, 0x12, 1, 0x2c, 0x13, 1, 0x11, 0x70, 0x11, 1][..], &PAD].concat());
        assert_eq!(decode(&b), Some(e));
        assert_eq!(decode(&[1, 4, 2, 4]), None);
        assert_eq!(decode(&[&[1][..], &PAD].concat()), None);
        assert_eq!(decode(&[&[0x15, 0, 0, 0, 0][..], &PAD].concat()), None);
    }

    #[test]
    fn validation() {
        let ok = json!([{"id": 1, "name": "One", "events": [{"t": "down", "key": 4}, {"t": "wait", "ms": 20}, {"t": "up", "key": 4}]}]);
        assert_eq!(parse(&ok, 50, false).unwrap().len(), 1);
        assert_eq!(parse(&json!([]), 50, false), Ok(vec![]));
        let bad = |k: &str, v: Value| {
            let mut m = ok.clone();
            m[0][k] = v;
            assert!(parse(&m, 50, false).is_err(), "{m}");
        };
        bad("id", json!(0));
        bad("id", json!(51));
        bad("repeat", json!("held"));
        bad("name", json!("  "));
        bad("name", json!("a\nb"));
        bad("name", json!("x".repeat(41)));
        for e in [json!([]), json!([{"t": "down", "key": 4}]), json!([{"t": "up", "key": 4}]), json!([{"t": "press", "button": 6}, {"t": "release", "button": 6}]), json!([{"t": "wait", "ms": 0}]), json!([{"t": "wait", "ms": 600_001}]), json!([{"t": "down", "key": 3}, {"t": "up", "key": 3}]), json!([{"t": "other"}]), json!(null)] {
            bad("events", e);
        }
        let twice = json!([ok[0], ok[0]]);
        assert!(parse(&twice, 50, false).is_err() && parse(&json!(null), 50, false).is_err());
    }
}
