// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Keys by HID usage (USB HID Usage Tables, page 0x07), with the name the browser gives them while recording.

use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct Usage {
    pub key: u8,
    pub code: String,
    pub label: String,
    pub group: &'static str,
    /// It can launch something without Ctrl, Alt or Win: it neither types nor moves the cursor, or not everyone uses it.
    pub alone: bool,
}

/// HID usage of the first modifier; the eight are consecutive.
pub const MODIFIERS: u8 = 0xe0;

pub const PLAY: u8 = 0xe8;
pub const PREVIOUS: u8 = 0xea;
pub const NEXT: u8 = 0xeb;
pub const LOUDER: u8 = 0xed;
pub const QUIETER: u8 = 0xee;
pub const MUTE: u8 = 0xef;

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
    let mut add = |group, key: u8, code: String, label: &str| {
        let alone = matches!(group, "F keys" | "Numeric keypad") && code != "NumLock" || matches!(code.as_str(), "Pause" | "ScrollLock" | "PrintScreen" | "Insert" | "ContextMenu");
        out.push(Usage { key, code, label: label.into(), group, alone })
    };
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

/// The media keys and the buttons of a mouse, that a shortcut can also take. In that page they have no number: these are the ones that Linux gives them.
/// macOS does not offer them to programs.
pub fn media() -> Vec<Usage> {
    const MEDIA: [(u8, &str, &str); 6] = [
        (PLAY, "MediaPlayPause", "Play/pause"), (PREVIOUS, "MediaTrackPrevious", "Previous track"), (NEXT, "MediaTrackNext", "Next track"),
        (LOUDER, "AudioVolumeUp", "Volume up"), (QUIETER, "AudioVolumeDown", "Volume down"), (MUTE, "AudioVolumeMute", "Mute"),
    ];
    let here = if cfg!(target_os = "macos") { &MEDIA[..0] } else { &MEDIA[..] };
    here.iter().map(|&(key, code, label)| Usage { key, code: code.into(), label: label.into(), group: "Media", alone: true }).chain(mouse()).collect()
}

/// The buttons of any mouse that can launch something, with numbers that no key has. Only Windows tells them to a program that is not
/// in front.
pub const MOUSE: std::ops::RangeInclusive<u8> = 0xf0..=0xf2;

pub fn mouse() -> Vec<Usage> {
    let here = if cfg!(windows) { &[("MouseMiddle", "Middle click"), ("MouseBack", "Back"), ("MouseForward", "Forward")][..] } else { &[] };
    MOUSE.zip(here).map(|(key, (code, label))| Usage { key, code: (*code).into(), label: (*label).into(), group: "Mouse", alone: true }).collect()
}

/// Set 1 scan code, with 0xe000 on extended keys. Zero if there is no simple one.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn scancode(usage: u8) -> u16 {
    const LETTERS: [u16; 26] = [0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1f, 0x14, 0x16, 0x2f, 0x11, 0x2d, 0x15, 0x2c];
    // From Enter (0x28) to the numeric keypad decimal point (0x63).
    const REST: [u16; 60] = [
        0x1c, 0x01, 0x0e, 0x0f, 0x39, 0x0c, 0x0d, 0x1a, 0x1b, 0x2b, 0x2b, 0x27, 0x28, 0x29, 0x33, 0x34, 0x35, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x57, 0x58, 0xe037, 0x46, 0, 0xe052,
        0xe047, 0xe049, 0xe053, 0xe04f, 0xe051, 0xe04d, 0xe04b, 0xe050, 0xe048, 0x45, 0xe035, 0x37, 0x4a, 0x4e, 0xe01c, 0x4f, 0x50, 0x51, 0x4b, 0x4c, 0x4d, 0x47, 0x48, 0x49, 0x52, 0x53,
    ];
    const MODS: [u16; 8] = [0x1d, 0x2a, 0x38, 0xe05b, 0xe01d, 0x36, 0xe038, 0xe05c];
    match usage {
        4..=0x1d => LETTERS[usage as usize - 4],
        0x1e..=0x27 => usage as u16 - 0x1c,
        0x28..=0x63 => REST[usage as usize - 0x28],
        0x64 => 0x56,
        0x65 => 0xe05d,
        0x68..=0x72 => usage as u16 - 4,
        0x73 => 0x76,
        MODIFIERS..=0xe7 => MODS[(usage - MODIFIERS) as usize],
        _ => 0,
    }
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

    #[test]
    fn scan_codes() {
        let code = |c: &str| scancode(all().iter().find(|u| u.code == c).unwrap().key);
        let want = [("KeyQ", 0x10), ("KeyM", 0x32), ("Digit1", 2), ("Digit0", 0x0b), ("Space", 0x39), ("F1", 0x3b), ("F12", 0x58), ("F13", 0x64), ("F23", 0x6e), ("F24", 0x76), ("ArrowUp", 0xe048), ("Delete", 0xe053), ("Numpad0", 0x52), ("NumpadDecimal", 0x53), ("NumpadEnter", 0xe01c), ("IntlBackslash", 0x56), ("ControlRight", 0xe01d), ("MetaLeft", 0xe05b), ("Pause", 0), ("NumLock", 0x45)];
        want.iter().for_each(|(c, n)| assert_eq!(code(c), *n, "{c}"));
        // The backslashes of US and other keyboards are the same key for Windows.
        let mut all: Vec<u16> = all().iter().filter(|u| u.key != 0x31).map(|u| scancode(u.key)).collect();
        all.sort();
        assert!(all.windows(2).all(|w| w[0] != w[1]), "two keys with the same code");
    }
}
