// SPDX-FileCopyrightText: 2026 Jyn (EasyRazer)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Functions a Razer key can have. Codes follow EasyRazer (GPL-3.0-or-later).

use crate::device::{Action, Result, invalid};
use crate::macros::Macro;
use crate::usages;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Function, size and up to five data bytes.
pub type Raw = [u8; 7];

/// Data past the size means nothing and is zeroed so values can be compared.
pub fn raw(b: &[u8]) -> Raw {
    let mut r = [0; 7];
    let n = 2 + b[1].min(5) as usize;
    r[..n].copy_from_slice(&b[..n]);
    r
}

/// Mice have a few more functions.
fn valid(r: &Raw, mouse: bool) -> bool {
    match (r[0], r[1]) {
        (0, 0..=5) | (2, 2) | (3, 3) | (4 | 5 | 0x0a | 0x0f, 2) | (0x0c | 0x11, 1) | (0x0d, 4) => true,
        (7, 1) => matches!(r[2], 1 | 2 | 4 | 5) || mouse && r[2] == 3,
        (7, 2) => r[2] == 3 && (1..=6).contains(&r[3]),
        (1 | 0x0b, 1) | (0x0e, 3) => (1..=10).contains(&r[2]) || mouse && r[0] == 0x0e && matches!(r[2], 0x68 | 0x69),
        (9, 1) => (0x81..=0x83).contains(&r[2]),
        (6, 1) => mouse && matches!(r[2], 1 | 2 | 6 | 7),
        (6, 5) => mouse && r[2] == 5 && r[3..5] == r[5..7] && u16::from_be_bytes([r[3], r[4]]) >= 100,
        (0x12, 1) => mouse && r[2] == 1,
        _ => false,
    }
}

fn text(r: &Raw) -> String {
    r[..2 + r[1].min(5) as usize].iter().map(|b| format!("{b:02x}")).collect()
}

fn parse(v: &Value, mouse: bool) -> Option<Raw> {
    let s = v.as_str().filter(|s| (4..=14).contains(&s.len()) && s.len() % 2 == 0 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let b: Vec<u8> = (0..s.len()).step_by(2).filter_map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect();
    (b.len() == 2 + b[1] as usize).then(|| raw(&b)).filter(|r| valid(r, mouse))
}

/// Leaves out factory functions the keyboard will not let you write, such as `070103`: they could not be restored.
pub fn to_json(m: &BTreeMap<u8, [Raw; 2]>, mouse: bool) -> Value {
    let layers = |r: &[Raw; 2]| ["n", "f"].into_iter().zip(r).filter(|(_, r)| valid(r, mouse)).map(|(l, r)| (l.into(), text(r).into())).collect::<Map<_, _>>();
    Value::Object(m.iter().map(|(id, r)| (id.to_string(), layers(r).into())).collect())
}

/// Returns only what changes: key, layer (0 normal, 1 with Fn) and function.
pub fn merge(now: &BTreeMap<u8, [Raw; 2]>, changes: &Value, mouse: bool) -> Result<Vec<(u8, u8, Raw)>> {
    let Some(changes) = changes.as_object() else { return invalid("expected an object") };
    let mut out = vec![];
    for (key, v) in changes {
        let Some((id, old)) = key.parse().ok().and_then(|id| Some((id, now.get(&id)?))) else { return invalid("unknown key") };
        let Some(layers) = v.as_object() else { return invalid("expected one object per key") };
        for (layer, v) in layers {
            let Some(l) = ["n", "f"].iter().position(|n| n == layer) else { return invalid("unknown layer") };
            if *v == text(&old[l]) {
                continue;
            }
            let Some(new) = parse(v, mouse) else { return invalid("unknown function") };
            if !valid(&old[l], mouse) {
                return invalid(if mouse { "that button has a function from another program that could not be restored" } else { "that key has a function from another program that could not be restored" });
            }
            out.push((id, l as u8, new));
        }
    }
    Ok(out)
}

pub fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: &str, value: String| out.push(Action { group, label: label.into(), value });
    add("Special", "Off", "0000".into());
    for u in usages::all() {
        // A lone modifier goes in its own byte, with no key.
        let value = if u.key >= usages::MODIFIERS { format!("0202{:02x}00", 1 << (u.key - usages::MODIFIERS)) } else { format!("020200{:02x}", u.key) };
        add(u.group, &u.label, value);
    }
    for (u, l) in [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop")] {
        add("Media", l, format!("0a0200{u:02x}"));
    }
    for (b, l) in (1..).zip(["Left click", "Right click", "Middle click", "Back", "Forward"]) {
        add("Mouse", l, format!("0101{b:02x}"));
    }
    add("Mouse", "Scroll up", "010109".into());
    add("Mouse", "Scroll down", "01010a".into());
    add("Mouse", "Double click", "0b0101".into());
    for n in 1..=6 {
        add("Keyboard", &format!("Profile {n}"), format!("070203{n:02x}"));
    }
    add("Keyboard", "Brightness up", "110108".into());
    add("Keyboard", "Brightness down", "110109".into());
    add("Keyboard", "Game mode", "110103".into());
    add("Special", "Sleep computer", "090182".into());
    out
}

/// ID of a macro in keyboard memory. Other IDs belong to other programs.
pub fn macro_id(id: u8) -> [u8; 2] {
    [0x41, id]
}

pub fn macro_actions(macros: &[Macro]) -> impl Iterator<Item = Action> {
    macros.iter().flat_map(|m| {
        let [hi, lo] = macro_id(m.id);
        [
            (format!("0303{hi:02x}{lo:02x}01"), m.name.clone()),
            (format!("0402{hi:02x}{lo:02x}"), format!("{} (while held)", m.name)),
            (format!("0502{hi:02x}{lo:02x}"), format!("{} (repeat until pressed again)", m.name)),
        ]
        .map(|(value, label)| Action { group: "Macros", label, value })
    })
}

/// Does the function play this macro?
pub fn plays(r: &Raw, id: u8) -> bool {
    matches!(r[0], 3..=5) && r[2..4] == macro_id(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn all_actions_parse() {
        let all = actions();
        for (i, a) in all.iter().enumerate() {
            assert!(parse(&json!(a.value), false).is_some_and(|r| text(&r) == a.value), "{a:?}");
            assert!(all[..i].iter().all(|b| b.value != a.value), "{a:?}");
        }
        let m = Macro { id: 2, name: "One".into(), repeat: Default::default(), events: vec![] };
        for a in macro_actions(&[m]) {
            let r = parse(&json!(a.value), false).unwrap();
            assert!(text(&r) == a.value && plays(&r, 2) && !plays(&r, 1), "{a:?}");
        }
        let code = |l: &str| all.iter().find(|a| a.label == l).unwrap().value.as_str();
        assert_eq!([code("W"), code("0"), code("F12"), code("F13"), code("F24"), code("Num ."), code("AltGr")], ["0202001a", "02020027", "02020045", "02020068", "02020073", "02020063", "02024000"]);
    }

    #[test]
    fn merge_changes() {
        let w = [2, 2, 0, 0x1a, 0, 0, 0];
        let now = BTreeMap::from([(18, [w, [0x12, 1, 5, 0, 0, 0, 0]])]);
        assert_eq!(raw(&[2, 2, 0, 0x1a, 9, 9, 9]), w);
        assert_eq!(to_json(&now, false), json!({"18": {"n": "0202001a"}}));
        assert_eq!(merge(&now, &to_json(&now, false), false), Ok(vec![]));
        assert!(merge(&now, &json!({"18": {"n": "0101ff"}}), false).is_err());
        assert_eq!(merge(&now, &json!({"18": {"n": "0a0200e9"}}), false), Ok(vec![(18, 0, [0x0a, 2, 0, 0xe9, 0, 0, 0])]));
        for v in [json!(1), json!({"19": {}}), json!({"18": 1}), json!({"18": {"x": "0000"}}), json!({"18": {"f": "070103"}}), json!({"18": {"n": "02ff"}}), json!({"18": {"n": "0202"}}), json!({"18": {"n": "ññ"}}), json!({"18": {"n": null}})] {
            assert!(merge(&now, &v, false).is_err(), "{v}");
        }
    }
}
