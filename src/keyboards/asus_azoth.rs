// SPDX-FileCopyrightText: 2026 the OpenAzoth contributors
// SPDX-FileCopyrightText: 2026 slimdizzy
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! ASUS ROG Azoth: keys, control lever, profiles and power, besides the lights of `asus`. Protocol per OpenAzoth, tried on
//! a real one, and rog-azoth-control (both MIT).
//!
//! The keyboard does not say what its keys do. Each one is written on its own and has a known default function, so any
//! change can be undone; what is shown is what was sent since the keyboard was connected.

use super::{drunkdeer::changes, *};
use std::collections::BTreeMap;

const IDS: [u16; 2] = [0x1a83, 0x1a85];
pub const SAVE: [u8; 2] = [0x50, 0x55];
const INFO: [u8; 2] = [0x12, 0];
const POWER: [u8; 2] = [0x12, 1];

const PROFILE: &str = "profile";
const KEYMAP: &str = "keymap";
const SLEEP: &str = "sleep";
const SAVING: &str = "saver";
const LOW: &str = "low_battery";
const SLEEPS: [(u8, &str); 6] = [(0, "1 min"), (1, "2 min"), (2, "3 min"), (3, "5 min"), (4, "10 min"), (255, "Never")];
const SAVINGS: [(u8, &str); 3] = [(0, "Off"), (1, "Turn off the lights"), (2, "Dim the lights")];

/// What the lever can do; its button goes through those that are on.
const MODES: [(&str, &str, u8); 6] = [
    ("lever_volume", "Lever: volume", 0),
    ("lever_media", "Lever: media", 1),
    ("lever_light", "Lever: key brightness", 2),
    ("lever_screen", "Lever: screen brightness", 3),
    ("lever_effect", "Lever: light effect", 4),
    ("lever_custom", "Lever: its own functions", CUSTOM),
];
const CUSTOM: u8 = 7;
/// Key, code and function it comes with.
const LEVER: [(u8, &str, u16, u16); 3] = [(201, "Lever, up", 0xa4, 0x1e8), (202, "Lever, press", 0xa5, 0x1f2), (203, "Lever, down", 0xa6, 0x1e9)];

/// Function of a key nobody has changed from here.
const UNREAD: &str = "unread";
const DEFAULT: &str = "default";
/// The two sources give next and previous track the other way round, so they are left out.
const EXTRA: [(&str, &str, u16); 10] = [
    ("Media", "Play/pause", 0xb7), ("Media", "Stop", 0xb6), ("Media", "Mute", 0xb8), ("Media", "Volume up", 0xbb), ("Media", "Volume down", 0xbc),
    ("Mouse", "Left click", 0x1f0), ("Mouse", "Right click", 0x1f1), ("Mouse", "Middle click", 0x1f2), ("Mouse", "Scroll up", 0x1e8), ("Mouse", "Scroll down", 0x1e9),
];

/// Numbers of the shared layout and widths.
const ROWS: [&[(u8, f32)]; 6] = [
    &[(110, 1.0), (112, 1.0), (113, 1.0), (114, 1.0), (115, 1.0), (116, 1.0), (117, 1.0), (118, 1.0), (119, 1.0), (120, 1.0), (121, 1.0), (122, 1.0), (123, 1.0)],
    &[(1, 1.0), (2, 1.0), (3, 1.0), (4, 1.0), (5, 1.0), (6, 1.0), (7, 1.0), (8, 1.0), (9, 1.0), (10, 1.0), (11, 1.0), (12, 1.0), (13, 1.0), (15, 2.0), (75, 1.0)],
    &[(16, 1.5), (17, 1.0), (18, 1.0), (19, 1.0), (20, 1.0), (21, 1.0), (22, 1.0), (23, 1.0), (24, 1.0), (25, 1.0), (26, 1.0), (27, 1.0), (28, 1.0), (29, 1.5), (76, 1.0)],
    &[(30, 1.75), (31, 1.0), (32, 1.0), (33, 1.0), (34, 1.0), (35, 1.0), (36, 1.0), (37, 1.0), (38, 1.0), (39, 1.0), (40, 1.0), (41, 1.0), (43, 2.25), (85, 1.0)],
    &[(44, 2.25), (46, 1.0), (47, 1.0), (48, 1.0), (49, 1.0), (50, 1.0), (51, 1.0), (52, 1.0), (53, 1.0), (54, 1.0), (55, 1.0), (57, 1.75), (83, 1.0), (86, 1.0)],
    &[(58, 1.25), (127, 1.25), (60, 1.25), (61, 6.25), (62, 1.0), (keys::FN, 1.0), (64, 1.0), (79, 1.0), (84, 1.0), (89, 1.0)],
];

pub fn known(m: &Model) -> bool {
    m.vid == 0x0b05 && IDS.contains(&m.pid)
}

/// Code of a key: nearly always its number in the shared layout.
fn code(id: u8) -> u16 {
    match id {
        127 => 0x3b,
        129 => 0x41,
        id => id.into(),
    }
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    vec![("Azoth".into(), keys().into_iter().map(|k| k.0).collect())]
}

/// Keys and what each one sends as a source.
fn keys() -> Vec<(Key, usize)> {
    let labels = keys::board(keys::Board::Full);
    let mut out = vec![];
    for (row, keys) in (0u8..).zip(ROWS) {
        let mut x = 0.0;
        for &(id, w) in keys {
            // The backslash of the ANSI layout, not in the shared one.
            let label = labels.iter().find(|k| k.id == id).map_or("\\", |k| k.label);
            if id != keys::FN {
                out.push((Key::new(id, label, row, x, w), code(id).into()));
            }
            x += w;
        }
    }
    out.extend(LEVER.map(|(id, label, code, _)| (Key { x: 15.0, ..Key::control(id, label, Form::Lever) }, code as usize)));
    out
}

fn actions() -> Vec<Action> {
    let mut out: Vec<Action> = [("Default", DEFAULT), ("Unknown", UNREAD)].map(|(l, v)| Action { group: "Special", label: l.into(), value: v.into() }).into();
    let mut add = |group, label: String, code: u16| out.push(Action { group, label, value: format!("{code:04x}") });
    for u in crate::usages::all() {
        // Backslash and hash are two codes here, and one key in the shared layout.
        let id = match u.key {
            0x31 => Some(29),
            0x32 => Some(42),
            0xe7 => Some(128),
            key => (1..=129).find(|id| *id != 128 && usages(*id) == [key]),
        };
        if let Some(id) = id {
            add(u.group, u.label, code(id));
        }
    }
    for (group, label, code) in EXTRA {
        add(group, label.into(), code);
    }
    out
}

/// The reply repeats the first two bytes.
pub fn ask(io: &impl Port, order: &[u8]) -> Result<[u8; 65]> {
    drain(io)?;
    io.write(&packet(65, &[(1, order)]))?;
    let mut r = [0; 65];
    for _ in 0..16 {
        match io.read(&mut r, 1200)? {
            0 => break,
            13.. if r[..2] == order[..2] => return Ok(r),
            2.. if r[..2] == [0xff, 0xaa] => return Err(Error::Rejected("the keyboard does not support the change".into())),
            _ => {}
        }
    }
    Err(Error::Offline)
}

pub struct Azoth<P: Port> {
    lights: Lights<P>,
    /// Functions sent to each key of the current profile.
    sent: BTreeMap<usize, String>,
    profile: Option<u8>,
}

impl<P: Port> Azoth<P> {
    pub fn new(lights: Lights<P>) -> Self {
        Azoth { lights, sent: BTreeMap::new(), profile: None }
    }

    fn ask(&self, order: &[u8]) -> Result<[u8; 65]> {
        ask(&self.lights.io, order)
    }

    fn put(&self, order: &[u8]) -> Result<()> {
        self.ask(order)?;
        self.ask(&SAVE).map(drop)
    }

    fn put_keys(&mut self, v: &Value) -> Result<()> {
        let keys = keys();
        let actions = actions();
        let mut orders = vec![];
        for (from, f) in changes(&keys, v)? {
            for (layer, v) in f {
                let Some(a) = actions.iter().find(|a| layer == "n" && *v == a.value) else { return invalid("unknown function") };
                let lever = LEVER.iter().find(|l| l.2 as usize == from);
                let to = match a.value.as_str() {
                    UNREAD if !self.sent.contains_key(&from) => continue,
                    // What it did before is not known: the closest is what it comes with.
                    UNREAD | DEFAULT => lever.map_or(from as u16, |l| l.3),
                    v => u16::from_str_radix(v, 16).map_err(|_| Error::Invalid("unknown function".into()))?,
                };
                let ([a, b], from8) = (to.to_le_bytes(), from as u8);
                orders.push((from, v, if lever.is_some() { vec![0x71, 1, 0, 0, CUSTOM, from8, 0, a, b] } else { vec![0x51, 0x20, from8, 0, a, b] }));
            }
        }
        if orders.is_empty() {
            return Ok(());
        }
        for (from, v, order) in orders {
            self.ask(&order)?;
            if v == UNREAD {
                self.sent.remove(&from);
            } else {
                self.sent.insert(from, v.as_str().unwrap_or_default().into());
            }
        }
        self.ask(&SAVE).map(drop)
    }
}

impl<P: Port> Driver for Azoth<P> {
    fn id(&self) -> String {
        self.lights.id()
    }
    fn name(&self) -> String {
        self.lights.name()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        // Asleep, or behind a receiver that does not pass the question on: the lights can still be sent.
        let info = match self.ask(&INFO) {
            Err(Error::Offline | Error::Rejected(_)) => return self.lights.read(),
            r => r?,
        };
        let power = self.ask(&POWER)?;
        // The sixth is the one it comes with, and the order to choose it says 0.
        let profile = if info[10] == 6 { 0 } else { info[10] };
        if self.profile.replace(profile) != Some(profile) {
            self.sent.clear();
        }
        let mut out = vec![];
        let mut s = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        let list = |all: &[(u8, &str)]| Kind::Choice { options: all.iter().map(|(n, l)| opt(*n, *l)).collect() };
        let one_of = |all: &[(u8, &str)], n: u8| if all.iter().any(|o| o.0 == n) { json!(n) } else { Value::Null };
        if profile < 6 {
            let options = (0..6u8).map(|n| opt(n, if n == 0 { "Default".into() } else { format!("Profile {n}") })).collect();
            s(PROFILE, "Keyboard memory", "Active onboard profile", Kind::Choice { options }, json!(profile), "");
        }
        let value: serde_json::Map<_, _> = keys().iter().map(|(k, from)| (k.id.to_string(), json!({ "n": self.sent.get(from).map_or(UNREAD, |v| v) }))).collect();
        let kind = Kind::KeyMap { keys: keys().into_iter().map(|k| k.0).collect(), actions: actions(), layers: vec!["Normal"], combo: "none" };
        s(KEYMAP, "Keys", "Key assignments", kind, value.into(), "Saved in the current profile. The keyboard does not say what its keys do: only what you change here is shown, until it is disconnected.");
        for (id, label, _) in MODES {
            let help = if id == MODES[5].0 { "The functions chosen for the lever in the key assignments." } else { "" };
            s(id, "Keys", label, Kind::Toggle, Value::Null, help);
        }
        s(SLEEP, "Power", "Sleep when idle after", list(&SLEEPS), one_of(&SLEEPS, power[6]), "");
        s(SAVING, "Power", "Power saving", list(&SAVINGS), one_of(&SAVINGS, power[7]), "");
        let low = if power[9] <= 50 && power[9].is_multiple_of(10) { json!(power[9]) } else { Value::Null };
        s(LOW, "Power", "Low battery warning at", Kind::Range { min: 0.0, max: 50.0, step: 10.0, unit: "%" }, low, "");
        if power[5] <= 100 {
            s("battery", "Information", "Battery", Kind::Info, json!(format!("{} %{}", power[5], if power[8] == 1 { ", charging" } else { "" })), "");
        }
        out.extend(self.lights.read()?);
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let one_of = |all: &[(u8, &str)]| all.iter().find(|o| *v == o.0).map(|o| o.0).ok_or(Error::Invalid("unknown option".into()));
        let order = match id {
            KEYMAP => return self.put_keys(v),
            // Not saved: it only chooses among what is.
            PROFILE => return self.ask(&[0x51, 0, 0, 0, whole(v, 0, 5)?]).map(drop),
            SLEEP => [0x51, 0x38, 0, 0, one_of(&SLEEPS)?, 0],
            SAVING => [0x51, 0x39, 0, 0, one_of(&SAVINGS)?, 0],
            LOW => {
                let n = whole(v, 0, 50)?;
                if n % 10 != 0 {
                    return invalid("must be a multiple of 10");
                }
                [0x51, 0x3a, 0, 0, n, 0]
            }
            _ => {
                let Some((_, _, mode)) = MODES.iter().find(|m| m.0 == id) else { return self.lights.write(id, v) };
                [0x71, 0, 0, 0, *mode, v.as_bool().ok_or(Error::Invalid("expected true or false".into()))?.into()]
            }
        };
        self.put(&order)
    }

    fn stored(&self, id: &str) -> bool {
        id == KEYMAP
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    struct State {
        info: Vec<u8>,
        power: Vec<u8>,
        asleep: bool,
        reply: Vec<u8>,
        orders: Vec<Vec<u8>>,
    }
    #[derive(Clone)]
    struct Fake(Rc<RefCell<State>>);

    impl Port for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            assert_eq!((b.len(), b[0]), (65, 0));
            let s = &mut *self.0.borrow_mut();
            let mut r = vec![0; 64];
            match [b[1], b[2]] {
                _ if s.asleep => r.clear(),
                INFO => r[..s.info.len()].copy_from_slice(&s.info),
                POWER => r[..s.power.len()].copy_from_slice(&s.power),
                // Rejected by the firmware the source was tried on.
                [0x25, _] => r[..2].copy_from_slice(&[0xff, 0xaa]),
                _ => {
                    r[..2].copy_from_slice(&b[1..3]);
                    if b[1..5] == [0x51, 0, 0, 0] {
                        s.info[10] = if b[5] == 0 { 6 } else { b[5] };
                    }
                    if b[1..3] == [0x51, 0x38] {
                        s.power[6] = b[5];
                    }
                    if b[1..3] == [0x51, 0x39] {
                        s.power[7] = b[5];
                    }
                    if b[1..3] == [0x51, 0x3a] {
                        s.power[9] = b[5];
                    }
                    s.orders.push(b[1..1 + b.iter().rposition(|x| *x != 0).unwrap()].to_vec());
                }
            }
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

    /// With the replies OpenAzoth recorded.
    fn keyboard() -> (Azoth<Fake>, Fake) {
        let info = vec![0x12, 0, 0, 0, 0x18, 0, 4, 0, 6, 2, 6, 6, 1, 0, 0, 0];
        let power = vec![0x12, 1, 0, 0, 0, 0x64, 2, 1, 1, 0x14, 0x64, 0xfa, 0x10];
        let f = Fake(Rc::new(RefCell::new(State { info, power, asleep: false, reply: vec![], orders: vec![] })));
        let model = MODELS.iter().find(|m| known(m)).unwrap();
        (Azoth::new(Lights::new(model, f.clone(), 0)), f)
    }

    fn value(k: &mut Azoth<Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn power_and_profiles() {
        let (mut k, f) = keyboard();
        for (id, v) in [(PROFILE, json!(0)), (SLEEP, json!(2)), (SAVING, json!(1)), (LOW, json!(20)), ("battery", json!("100 %, charging"))] {
            assert_eq!(value(&mut k, id), v, "{id}");
        }
        for (id, v) in [(LOW, json!(20)), (SAVING, json!(1)), (SLEEP, json!(255)), ("lever_screen", json!(true)), (PROFILE, json!(3))] {
            k.write(id, &v).unwrap();
        }
        let save = SAVE.to_vec();
        let sent = [vec![0x51, 0x3a, 0, 0, 0x14], save.clone(), vec![0x51, 0x39, 0, 0, 1], save.clone(), vec![0x51, 0x38, 0, 0, 0xff], save.clone(), vec![0x71, 0, 0, 0, 3, 1], save, vec![0x51, 0, 0, 0, 3]];
        assert_eq!(f.0.borrow().orders, sent);
        assert_eq!((value(&mut k, PROFILE), value(&mut k, SLEEP)), (json!(3), json!(255)));
        for (id, v) in [(PROFILE, json!(6)), (SLEEP, json!(5)), (SAVING, json!(3)), (LOW, json!(25)), (LOW, json!(60)), ("lever_media", json!(1)), ("x", json!(1))] {
            assert!(k.write(id, &v).is_err(), "{id} {v}");
        }
        assert_eq!(f.0.borrow().orders.len(), 9);
    }

    #[test]
    fn keys_and_lever() {
        let (mut k, f) = keyboard();
        assert_eq!((&value(&mut k, KEYMAP)["1"], &value(&mut k, KEYMAP)["202"]), (&json!({ "n": UNREAD }), &json!({ "n": UNREAD })));
        // The backquote as Escape, as OpenAzoth recorded it, and the press of the lever as the middle button.
        k.write(KEYMAP, &json!({ "1": { "n": "006e" }, "202": { "n": "01f2" }, "2": { "n": UNREAD } })).unwrap();
        k.write(KEYMAP, &json!({ "127": { "n": DEFAULT } })).unwrap();
        k.write(KEYMAP, &json!({ "201": { "n": DEFAULT } })).unwrap();
        let save = SAVE.to_vec();
        assert_eq!(f.0.borrow().orders, [vec![0x51, 0x20, 1, 0, 0x6e], vec![0x71, 1, 0, 0, 7, 0xa5, 0, 0xf2, 1], save.clone(), vec![0x51, 0x20, 0x3b, 0, 0x3b], save.clone(), vec![0x71, 1, 0, 0, 7, 0xa4, 0, 0xe8, 1], save]);
        let now = value(&mut k, KEYMAP);
        assert_eq!((&now["1"]["n"], &now["2"]["n"], &now["202"]["n"], &now["127"]["n"]), (&json!("006e"), &json!(UNREAD), &json!("01f2"), &json!(DEFAULT)));
        for bad in [json!({ "1": { "n": "00b5" } }), json!({ "1": { "f": "006e" } }), json!({ "59": { "n": "006e" } }), json!({ "1": { "n": 5 } })] {
            assert!(matches!(k.write(KEYMAP, &bad), Err(Error::Invalid(_))), "{bad}");
        }
        k.write(KEYMAP, &json!({})).unwrap();
        assert_eq!(f.0.borrow().orders.len(), 7);
        // Another profile has other functions.
        k.write(PROFILE, &json!(1)).unwrap();
        assert_eq!(value(&mut k, KEYMAP)["1"]["n"], UNREAD);
    }

    #[test]
    fn reset_gives_the_default_functions() {
        let (mut k, f) = keyboard();
        let now = k.read().unwrap();
        let mut original = serde_json::Map::from_iter([(KEYMAP.to_string(), value(&mut k, KEYMAP))]);
        let mut now = crate::service::change(&mut k, &now, KEYMAP, &json!({ "1": { "n": "006e" }, "202": { "n": "006e" } })).unwrap();
        f.0.borrow_mut().orders.clear();
        assert_eq!(crate::service::undo(&mut k, &mut now, &mut original), Ok(None));
        assert_eq!(f.0.borrow().orders, [vec![0x51, 0x20, 1, 0, 1], vec![0x71, 1, 0, 0, 7, 0xa5, 0, 0xf2, 1], SAVE.to_vec()]);
        assert!(original.is_empty() && value(&mut k, KEYMAP)["1"]["n"] == UNREAD);
    }

    #[test]
    fn codes() {
        let all = actions();
        let find = |l: &str| all.iter().find(|a| a.label == l).unwrap_or_else(|| panic!("{l}")).value.clone();
        for (label, code) in [("\\ (US)", "001d"), ("\\", "002a"), ("Win", "003b"), ("Right Win", "0080"), ("Menu", "0041"), ("AltGr", "003e"), ("PrtSc", "007c"), ("Num 7", "005b"), ("Num Enter", "006c"), ("→", "0059")] {
            assert_eq!(find(label), code, "{label}");
        }
        assert!(all.iter().all(|a| !a.label.starts_with("F13")));
        let keys = keys();
        assert_eq!((keys.len(), keys.iter().filter(|k| k.0.label == "\\").count()), (83, 1));
    }

    #[test]
    fn asleep() {
        let (mut k, f) = keyboard();
        f.0.borrow_mut().asleep = true;
        assert!(k.read().unwrap().iter().all(|s| s.group == "Lighting"));
        assert_eq!(k.write(SLEEP, &json!(1)), Err(Error::Offline));
        f.0.borrow_mut().asleep = false;
        assert!(matches!(k.ask(&[0x25, 0x0c]), Err(Error::Rejected(_))));
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut keyboard().0, &[]);
    }
}
