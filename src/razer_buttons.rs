// SPDX-FileCopyrightText: 2026 Aaron Khoo
// SPDX-FileCopyrightText: 2026 Rz3 contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Functions of the buttons of a Razer mouse, stored in the mouse. Same records as in the keyboards.

use crate::{device::*, keymap::{self, Raw}, mice::NAMES};
use serde_json::Value;
use std::collections::BTreeMap;

/// Class 2 or 5 command: class, number and data, with its size.
type Ask<'a> = &'a dyn Fn(u8, u8, &[u8]) -> Result<Vec<u8>>;
type Now = BTreeMap<u8, [Raw; 2]>;

/// Buttons of the Basilisk V3 X HyperSpeed, for mice that do not list theirs.
const COMMON: [u8; 9] = [1, 2, 3, 4, 5, 9, 10, 0x39, 0x60];
const LEFT: Raw = [1, 1, 1, 0, 0, 0, 0];
/// Records in each page, of eight bytes.
const PAGE: usize = 9;

fn name(at: usize, id: u8) -> &'static str {
    match id {
        1 => "Left",
        2 => "Right",
        3 => "Wheel",
        4 => "Back",
        5 => "Forward",
        9 => "Scroll up",
        10 => "Scroll down",
        0x34 => "Scroll left",
        0x35 => "Scroll right",
        0x0e => "Profile button",
        0x0f => "Sniper button",
        0x39 => "Hypershift",
        0x60 => "DPI button",
        0x6a => "Wheel mode",
        _ => NAMES.get(at).copied().unwrap_or("Button"),
    }
}

/// The settings go to the profile in use, and the mouse applies them right away.
pub fn slot(ask: Ask) -> Result<u8> {
    match ask(5, 0x84, &[0]) {
        Ok(r) if (1..=5).contains(&r[0]) => Ok(r[0]),
        // Without onboard profiles there is only the first.
        Err(Error::Rejected(e)) if e == "NotSupported" => Ok(1),
        Ok(_) => Err(Error::Rejected("unknown onboard profile".into())),
        Err(e) => Err(e),
    }
}

/// One per onboard profile: the mouse can change profile with its own button.
const IDS: [&str; 5] = ["buttons", "buttons_2", "buttons_3", "buttons_4", "buttons_5"];

pub fn ours(id: &str) -> bool {
    IDS.contains(&id)
}

fn ids(ask: Ask) -> Vec<u8> {
    let listed = ask(2, 0x84, &[0; 80]).ok().map(|r| r[1..].iter().take(r[0] as usize).copied().take_while(|id| *id != 0).collect::<Vec<_>>());
    listed.filter(|l| l.contains(&1)).unwrap_or(COMMON.to_vec())
}

/// One button at a time.
fn single(ask: Ask, slot: u8) -> Result<Now> {
    let one = |id, layer| {
        let r = ask(2, 0x8c, &[slot, id, layer, 0, 0, 0, 0, 0, 0, 0])?;
        if r[..2] == [slot, id] { Ok(keymap::raw(&r[3..])) } else { Err(Error::Rejected("response to another command".into())) }
    };
    ids(ask).into_iter().map(|id| Ok((id, [one(id, 0)?, one(id, 1)?]))).collect()
}

/// Every button, in pages.
fn paged(ask: Ask, slot: u8) -> Result<Now> {
    let layer = |layer| {
        let mut out = BTreeMap::new();
        loop {
            let at = out.len();
            let mut args = [0; 80];
            args[..3].copy_from_slice(&[slot, layer, at as u8]);
            let r = ask(2, 0x8e, &args)?;
            if r[..3] != args[..3] {
                return Err(Error::Rejected("response to another command".into()));
            }
            out.extend(r[3..].as_chunks::<8>().0.iter().take(PAGE).take_while(|b| b[0] != 0).map(|b| (b[0], keymap::raw(&b[1..]))));
            if out.len() < at + PAGE || out.len() > 40 {
                return Ok(out);
            }
        }
    };
    let (normal, shift) = (layer(0)?, layer(1)?);
    Ok(normal.into_iter().filter_map(|(id, r)| Some((id, [r, *shift.get(&id)?]))).collect())
}

fn now(ask: Ask, slot: u8) -> Result<Now> {
    let m = match single(ask, slot) {
        Err(Error::Rejected(_)) => paged(ask, slot)?,
        r => r?,
    };
    // Without it, what was read is not a table of functions.
    if m.contains_key(&1) { Ok(m) } else { Err(Error::Rejected("the settings block does not have the expected format".into())) }
}

fn actions(now: &Now) -> Vec<Action> {
    let mut out = keymap::actions();
    // These are only for keyboards.
    out.retain(|a| a.group != "Keyboard");
    let mut add = |label: String, value: String| {
        if out.iter().all(|a| a.value != value) {
            out.push(Action { group: "Mouse", label, value });
        }
    };
    for (v, l) in [("060106", "Cycle DPI"), ("0e03680014", "Scroll left"), ("0e03690014", "Scroll right"), ("120101", "Wheel mode"), ("070103", "Previous profile"), ("070104", "Next profile"), ("0c0101", "Hypershift")] {
        add(l.into(), v.into());
    }
    // The factory ones, so that they can be restored.
    let shifts = now.values().flatten().filter(|r| r[..3] == [6, 5, 5]).map(|r| u16::from_be_bytes([r[3], r[4]]));
    for dpi in [400, 800].into_iter().chain(shifts) {
        add(format!("DPI shift to {dpi}"), format!("060505{dpi:04x}{dpi:04x}"));
    }
    if now.values().flatten().any(|r| r[..3] == [0x0c, 1, 0]) {
        add("Hypershift (factory)".into(), "0c0100".into());
    }
    out
}

pub fn read(ask: Ask) -> Result<Setting> {
    let slot = slot(ask)?;
    let now = now(ask, slot)?;
    let keys = now.keys().enumerate().map(|(i, id)| Key { id: *id, label: name(i, *id), row: (i / 8) as u8, x: (i % 8) as f32 * 2.0, w: 2.0 }).collect();
    let kind = Kind::KeyMap { keys, actions: actions(&now), layers: vec!["Normal", "With Hypershift"], combo: "0202" };
    Ok(Setting { id: IDS[slot as usize - 1], group: "Buttons", label: "Button assignments".into(), kind, value: keymap::to_json(&now, true), help: "At least one button must remain left click." })
}

pub fn write(ask: Ask, id: &str, v: &Value) -> Result<()> {
    let slot = slot(ask)?;
    if id != IDS[slot as usize - 1] {
        return invalid("the mouse is using another onboard profile");
    }
    let mut now = now(ask, slot)?;
    let mut changes = keymap::merge(&now, v, true)?;
    for (id, layer, r) in &changes {
        if let Some(n) = now.get_mut(id) {
            n[*layer as usize] = *r;
        }
    }
    if !now.values().any(|r| r[0] == LEFT) {
        return invalid("no button would be left click");
    }
    // New left clicks first, so that a cut halfway never leaves the mouse without one.
    changes.sort_by_key(|(_, layer, r)| (*layer, *r) != (0, LEFT));
    for (id, layer, r) in changes {
        ask(2, 0x0c, &[&[slot, id, layer], &r[..]].concat())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    struct Mouse {
        table: RefCell<Now>,
        single: bool,
        lists: bool,
        sent: RefCell<Vec<Vec<u8>>>,
    }

    impl Mouse {
        /// Factory functions of the Basilisk V3 Pro 35K.
        fn new(single: bool) -> Self {
            let t = [(1, &[1, 1, 1][..]), (2, &[1, 1, 2]), (3, &[1, 1, 3]), (4, &[1, 1, 4]), (5, &[1, 1, 5]), (0x34, &[0x0e, 3, 0x68, 0, 0x14]), (0x35, &[0x0e, 3, 0x69, 0, 0x14]), (0x60, &[6, 1, 6]), (0x0e, &[7, 1, 4]), (0x0f, &[6, 5, 5, 1, 0x90, 1, 0x90]), (0x6a, &[0x12, 1, 1]), (9, &[1, 1, 9]), (10, &[1, 1, 10])];
            let table = t.into_iter().map(|(id, r)| (id, [keymap::raw(r); 2])).collect();
            Mouse { table: RefCell::new(table), single, lists: true, sent: RefCell::default() }
        }

        fn ask(&self, class: u8, cmd: u8, args: &[u8]) -> Result<Vec<u8>> {
            let mut t = self.table.borrow_mut();
            let r = match (class, cmd) {
                (5, 0x84) => vec![2],
                (2, 0x84) if self.lists => [&[13, 1, 2, 3, 4, 5, 0x34, 0x35, 0x60, 0x0e, 0x0f, 0x6a, 9, 10], &[0; 66][..]].concat(),
                (2, 0x8c) if self.single && t.contains_key(&args[1]) => [&[2, args[1], 7], &t[&args[1]][args[2] as usize][..], &[0; 70]].concat(),
                (2, 0x8e) => {
                    let page = t.iter().skip(args[2] as usize).take(9).flat_map(|(id, r)| [&[*id], &r[args[1] as usize][..]].concat());
                    let mut r = args[..3].to_vec();
                    r.extend(page);
                    r.resize(80, 0);
                    r
                }
                (2, 0x0c) => {
                    self.sent.borrow_mut().push(args.to_vec());
                    t.get_mut(&args[1]).unwrap()[args[2] as usize] = args[3..].try_into().unwrap();
                    vec![0; 80]
                }
                _ => return Err(Error::Rejected("NotSupported".into())),
            };
            Ok(r)
        }
    }

    #[test]
    fn both_ways_of_reading() {
        for single in [true, false] {
            let m = Mouse::new(single);
            let ask = |a, b, c: &[u8]| m.ask(a, b, c);
            let s = read(&ask).unwrap();
            let Kind::KeyMap { keys, actions, .. } = &s.kind else { panic!() };
            assert_eq!(keys.len(), 13);
            // Every factory function can be chosen again.
            for v in s.value.as_object().unwrap().values() {
                assert!(actions.iter().any(|a| a.value == v["n"]), "{v}");
            }
            for a in actions {
                write(&ask, "buttons_2", &json!({"4": {"n": a.value}})).unwrap();
                assert_eq!(read(&ask).unwrap().value["4"]["n"], a.value);
            }
            m.sent.take();
            // Space on the tilt, from the source.
            write(&ask, "buttons_2", &json!({"52": {"n": "0202002c"}, "5": {"f": "0000"}})).unwrap();
            assert_eq!(m.sent.take(), [[2, 5, 1, 0, 0, 0, 0, 0, 0, 0], [2, 0x34, 0, 2, 2, 0, 0x2c, 0, 0, 0]]);
            write(&ask, "buttons_2", &json!({"1": {"n": "010102"}, "2": {"n": "010101"}})).unwrap();
            assert_eq!(m.sent.take().iter().map(|s| s[1]).collect::<Vec<_>>(), [2, 1]);
            write(&ask, "buttons_2", &json!({"1": {"n": "010101"}, "2": {"n": "010102"}})).unwrap();
            assert_eq!(m.sent.take().iter().map(|s| s[1]).collect::<Vec<_>>(), [1, 2]);
            for v in [json!({"1": {"n": "010102"}}), json!({"7": {"n": "0000"}}), json!({"4": {"n": "ff00"}}), json!({"4": {"n": "060109"}}), json!([])] {
                assert!(write(&ask, "buttons_2", &v).is_err(), "{v}");
            }
            assert!(m.sent.take().is_empty());
        }
    }

    #[test]
    fn without_list_or_table() {
        let mut m = Mouse::new(true);
        m.lists = false;
        m.table.borrow_mut().insert(0x39, [keymap::raw(&[0x0c, 1, 0]); 2]);
        let s = read(&|a, b, c| m.ask(a, b, c)).unwrap();
        assert_eq!((s.value.as_object().unwrap().len(), &s.value["57"]["n"]), (9, &json!("0c0100")));
        assert!(read(&|_, _, _| Err(Error::Rejected("NotSupported".into()))).is_err());
        assert!(read(&|_, _, _| Ok(vec![0; 80])).is_err());
        assert!(read(&|_, _, _| Ok(vec![0xff; 80])).is_err());
    }
}
