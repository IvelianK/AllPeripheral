// SPDX-FileCopyrightText: 2026 QMK
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! QMK key functions. Codes per QMK's quantum/keycodes.h (GPL-2.0-or-later).
//!
//! In the UI a key is `0000`, HID modifiers and key; any other function is `0001` and its code.

use crate::device::{Action, Result, invalid};
use crate::usages::{self, Usage};
use serde_json::Value;
use std::sync::LazyLock;

pub const COMBO: &str = "0000";
const OTHER: &str = "0001";
/// Non-basic keycodes were renumbered in this protocol.
pub const NEW: u16 = 12;
const NONE: u16 = 0;
const TRANSPARENT: u16 = 1;
const MODS: std::ops::RangeInclusive<u16> = 0x0100..=0x1fff;
/// Marks the modifiers as right-hand ones.
const RIGHT: u8 = 0x10;
const TO: u16 = 0x5200;
const MOMENTARY: u16 = 0x5220;
const TOGGLE: u16 = 0x5260;
const ONE_SHOT_LAYER: u16 = 0x5280;
const ONE_SHOT_MODS: u16 = 0x52a0;
/// Toggle, then the rest in the order of `actions`. Older firmware uses the first ones for both kinds of light.
const UNDERGLOW: u16 = 0x7820;
const RGB_MATRIX: u16 = 0x7842;
const MACRO: u16 = 0x7700;
const TAP_DANCE: u16 = 0x5700;

static KEYS: LazyLock<Vec<Usage>> = LazyLock::new(usages::all);

fn known(key: u8) -> Option<&'static Usage> {
    KEYS.iter().find(|u| u.key == key)
}

pub fn text(code: u16) -> String {
    let [mods, key] = code.to_be_bytes();
    let hid = if mods & RIGHT != 0 { mods << 4 } else { mods };
    if known(key).is_some() && (code < 0x100 || MODS.contains(&code) && hid != 0) { format!("{COMBO}{hid:02x}{key:02x}") } else { format!("{OTHER}{code:04x}") }
}

pub fn parse(v: &Value) -> Result<u16> {
    let s = v.as_str().filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    let Some((kind, code)) = s.and_then(|s| Some((&s[..4], u16::from_str_radix(&s[4..], 16).ok()?))) else { return invalid("unknown function") };
    match kind {
        COMBO => {
            let [hid, key] = code.to_be_bytes();
            let mods = match (hid & 0xf, hid >> 4) {
                (l, 0) => l,
                (0, r) => RIGHT | r,
                _ => return invalid("QMK does not allow mixing left and right modifiers"),
            };
            if known(key).is_none() { invalid("unknown key") } else { Ok(u16::from_be_bytes([mods, key])) }
        }
        OTHER => Ok(code),
        _ => invalid("unknown function"),
    }
}

/// Key legend: the firmware does not say what is printed on it.
pub fn label(code: u16) -> &'static str {
    match (known(code as u8), code) {
        (Some(u), 0..=0xff) => &u.label,
        (_, TO..=0x52ff) => "Fn",
        _ => "·",
    }
}

/// Excludes functions that erase memory or enter firmware flashing mode.
pub fn actions(version: u16, layers: u8, macros: u8, tap_dances: u8) -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, code| out.push(Action { group, label, value: text(code) });
    add("Special", "Disabled".into(), NONE);
    add("Special", "Same as lower layer".into(), TRANSPARENT);
    for u in KEYS.iter() {
        add(u.group, u.label.clone(), u.key as u16);
    }
    for (c, l) in [(0xa9, "Volume up"), (0xaa, "Volume down"), (0xa8, "Mute"), (0xae, "Play/pause"), (0xab, "Next track"), (0xac, "Previous track"), (0xad, "Stop"), (0xaf, "Media player"), (0xb1, "Mail"), (0xb2, "Calculator"), (0xb3, "My computer"), (0xb4, "Search"), (0xb5, "Home page"), (0xb6, "Browser back"), (0xb7, "Browser forward"), (0xb9, "Refresh page"), (0xbd, "Screen brightness up"), (0xbe, "Screen brightness down")] {
        add("Media", l.into(), c);
    }
    add("Special", "Sleep computer".into(), 0xa6);
    if version < NEW {
        return out;
    }
    for (c, l) in (0xd1..).zip(["Left click", "Right click", "Middle click", "Back", "Forward"]).chain([(0xd9, "Scroll up"), (0xda, "Scroll down"), (0xdb, "Scroll left"), (0xdc, "Scroll right")]) {
        add("Mouse, if the firmware supports it", l.into(), c);
    }
    for n in 0..layers.min(32) as u16 {
        if n > 0 {
            add("Layers", format!("Layer {n} while held"), MOMENTARY | n);
            add("Layers", format!("Toggle layer {n}"), TOGGLE | n);
            add("Layers", format!("Layer {n} for the next key"), ONE_SHOT_LAYER | n);
        }
        add("Layers", format!("Switch to layer {n}"), TO | n);
    }
    for (mods, l) in [(1, "Ctrl"), (2, "Shift"), (4, "Alt"), (8, "Win"), (0x14, "AltGr")] {
        add("Special", format!("{l} for the next key"), ONE_SHOT_MODS | mods);
    }
    let lights = ["Toggle light", "Next effect", "Previous effect", "Next color", "Previous color", "More saturation", "Less saturation", "Brightness up", "Brightness down", "Faster effect", "Slower effect"];
    for (c, l) in (0..).zip(lights) {
        add("Lighting, if the firmware supports it", l.into(), UNDERGLOW + c);
        add("Lighting, if the firmware supports it", format!("{l} (RGB matrix)"), RGB_MATRIX + c);
    }
    for n in 0..macros.min(128) as u16 {
        add("Keyboard macros", format!("Macro {}", n + 1), MACRO | n);
    }
    for n in 0..tap_dances as u16 {
        add("Tap dance", format!("Tap dance {}", n + 1), TAP_DANCE | n);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codes() {
        for (code, s) in [(4, "00000004"), (0x0104, "00000104"), (0x0f3b, "00000f3b"), (0x1404, "00004004"), (0xe0, "000000e0"), (0, "00010000"), (1, "00010001"), (0xa8, "000100a8"), (0x1004, "00011004"), (0x2104, "00012104"), (0x5221, "00015221"), (0x7c00, "00017c00")] {
            assert_eq!(text(code), s);
        }
        for code in 0..=u16::MAX {
            assert_eq!(parse(&json!(text(code))), Ok(code), "round trip");
        }
        for v in [json!("00001104"), json!("00000001"), json!("00020004"), json!("0000004"), json!("0000+004"), json!("ññññ"), json!(4), json!(null)] {
            assert!(parse(&v).is_err(), "{v}");
        }
        assert_eq!([label(4), label(0x5221), label(0), label(0x0104)], ["A", "Fn", "·", "·"]);
    }

    #[test]
    fn action_list() {
        let all = actions(12, 4, 16, 2);
        for (i, a) in all.iter().enumerate() {
            let code = parse(&json!(a.value)).unwrap();
            assert!(!(0x7c00..=0x7dff).contains(&code) && all[..i].iter().all(|b| b.value != a.value), "{a:?}");
        }
        let code = |l: &str| all.iter().find(|a| a.label == l).map(|a| a.value.as_str());
        assert_eq!([code("Layer 1 while held"), code("Macro 16"), code("Volume up"), code("Layer 0 while held")], [Some("00015221"), Some("0001770f"), Some("000100a9"), None]);
        assert_eq!([code("Calculator"), code("Shift for the next key"), code("Layer 3 for the next key"), code("Brightness up"), code("Slower effect"), code("Next effect (RGB matrix)"), code("Slower effect (RGB matrix)")], [Some("000100b2"), Some("000152a2"), Some("00015283"), Some("00017827"), Some("0001782a"), Some("00017843"), Some("0001784c")]);
        assert!(actions(11, 4, 16, 2).iter().all(|a| !matches!(parse(&json!(a.value)), Ok(0xd0..=0xdf | 0x5000..))));
    }
}
