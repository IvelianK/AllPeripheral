// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Keys by HID usage (USB HID Usage Tables, page 0x07), with the name the browser gives them while recording.

use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct Usage {
    pub key: u8,
    pub code: String,
    pub label: String,
    #[serde(skip)]
    pub group: &'static str,
}

/// HID usage of the first modifier; the eight are consecutive.
pub const MODIFIERS: u8 = 0xe0;

const SIGNS: &[(u8, &str, &str)] = &[
    (0x33, "Semicolon", ";"), (0x32, "Backslash", "\\"), (0x2d, "Minus", "-"), (0x2e, "Equal", "="), (0x2f, "BracketLeft", "["), (0x30, "BracketRight", "]"),
    (0x34, "Quote", "'"), (0x35, "Backquote", "`"), (0x36, "Comma", ","), (0x37, "Period", "."), (0x38, "Slash", "/"), (0x64, "IntlBackslash", "<"),
    // US keyboards send another usage for the same `code`: this one never matches a recorded key.
    (0x31, "BackslashUS", "\\ (US)"),
];
const EDITING: &[(u8, &str, &str)] = &[
    (0x28, "Enter", "Enter"), (0x29, "Escape", "Esc"), (0x2a, "Backspace", "Backspace"), (0x2b, "Tab", "Tab"), (0x2c, "Space", "Space"), (0x39, "CapsLock", "Caps Lock"),
    (0x46, "PrintScreen", "PrtSc"), (0x47, "ScrollLock", "Scroll Lock"), (0x48, "Pause", "Pause"), (0x49, "Insert", "Ins"), (0x4a, "Home", "Home"), (0x4b, "PageUp", "PgUp"),
    (0x4c, "Delete", "Del"), (0x4d, "End", "End"), (0x4e, "PageDown", "PgDn"), (0x4f, "ArrowRight", "→"), (0x50, "ArrowLeft", "←"), (0x51, "ArrowDown", "↓"), (0x52, "ArrowUp", "↑"),
    (0x65, "ContextMenu", "Menu"),
];
const NUMPAD: &[(&str, &str)] = &[
    ("NumLock", "Num Lock"), ("NumpadDivide", "/"), ("NumpadMultiply", "*"), ("NumpadSubtract", "-"), ("NumpadAdd", "+"), ("NumpadEnter", "Enter"), ("Numpad1", "1"), ("Numpad2", "2"),
    ("Numpad3", "3"), ("Numpad4", "4"), ("Numpad5", "5"), ("Numpad6", "6"), ("Numpad7", "7"), ("Numpad8", "8"), ("Numpad9", "9"), ("Numpad0", "0"), ("NumpadDecimal", "."),
];
const MODS: &[(&str, &str)] = &[
    ("ControlLeft", "Ctrl"), ("ShiftLeft", "Shift"), ("AltLeft", "Alt"), ("MetaLeft", "Win"), ("ControlRight", "Right Ctrl"), ("ShiftRight", "Right Shift"), ("AltRight", "AltGr"), ("MetaRight", "Right Win"),
];

pub fn all() -> Vec<Usage> {
    let mut out = vec![];
    let mut add = |group, key: u8, code: String, label: &str| out.push(Usage { key, code, label: label.into(), group });
    for (u, c) in (4..).zip('A'..='Z') {
        add("Letters and numbers", u, format!("Key{c}"), &c.to_string());
    }
    for (u, c) in (0x1e..).zip("1234567890".chars()) {
        add("Letters and numbers", u, format!("Digit{c}"), &c.to_string());
    }
    SIGNS.iter().for_each(|(u, c, l)| add("Symbols", *u, c.to_string(), l));
    EDITING.iter().for_each(|(u, c, l)| add("Editing and navigation", *u, c.to_string(), l));
    for n in 1..=24 {
        add("F keys", if n <= 12 { 0x39 + n } else { 0x5b + n }, format!("F{n}"), &format!("F{n}"));
    }
    for (u, (c, l)) in (0x53..).zip(NUMPAD) {
        add("Numeric keypad", u, c.to_string(), &format!("Num {l}").replace("Num Num Lock", "Num Lock"));
    }
    for (u, (c, l)) in (MODIFIERS..).zip(MODS) {
        add("Modifiers", u, c.to_string(), l);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_duplicates() {
        let all = all();
        for (i, a) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|b| b.key != a.key && b.code != a.code), "{a:?}");
        }
        let code = |c: &str| all.iter().find(|u| u.code == c).unwrap().key;
        assert_eq!([code("KeyA"), code("Digit0"), code("F13"), code("F24"), code("NumpadDecimal"), code("MetaRight")], [4, 0x27, 0x68, 0x73, 0x63, 0xe7]);
    }
}
