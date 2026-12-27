// SPDX-FileCopyrightText: 2026 HypestHyper
// SPDX-FileCopyrightText: 2026 redragon-k617 contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the original's MIT license: THIRD_PARTY.md.
//! Redragon K617 Fizz and Horus K609, over the cable. Protocol per redragon-k617 and k609-keyboard-control (both MIT).
//!
//! Their settings are read and written back whole. The tables of colors cannot be read, and are left out.

use super::{drunkdeer::changes, *};
use crate::keys::{Board, board};
use crate::usages::MODIFIERS;
use serde_json::Map;

const ID: (u16, u16) = (0x258a, 0x0049);
/// Report with the requests, and the one with the data.
const ASK: u8 = 5;
const DATA: u8 = 6;
const LEN: usize = 1032;
const HEAD: usize = 8;

struct Model {
    name: &'static str,
    /// Where it keeps the lights.
    block: u8,
    /// How much of it has a use.
    len: usize,
    off: u8,
    /// The last effect. Each has its brightness and its speed.
    last: u8,
    keymap: bool,
}
const MODELS: [Model; 2] = [
    Model { name: "Redragon K617 Fizz", block: 0xb6, len: 144, off: 22, last: 20, keymap: false },
    Model { name: "Redragon Horus K609", block: 0xc6, len: 262, off: 0, last: 18, keymap: true },
];

mod at {
    pub const MARK: usize = 14;
    pub const PER_KEY: usize = 20;
    pub const EFFECT: usize = 21;
    pub const LEVELS: usize = 39;
}
const MARK: [u8; 2] = [0x5a, 0xa5];
/// A color per key, from the tables that are left out.
const PAINTED: u8 = 21;
const TOP: u8 = 4;

const EFFECT: &str = "redragon_effect";
const BRIGHTNESS: &str = "redragon_brightness";
const KEYMAP: &str = "redragon_keymap";

const fn moving(id: &'static str, label: &'static str, code: u8) -> Fx {
    fx(id, label, code, 0, SPEED)
}
const EFFECTS: [Fx; 20] = [
    fx("static", "Static", 1, 0, 0),
    moving("breathing", "Breathing", 2),
    moving("neon", "Neon", 3),
    moving("burst", "Burst", 4),
    moving("raindrops", "Raindrops", 5),
    moving("wheel", "Rainbow wheel", 6),
    moving("ripple", "Reactive ripple", 7),
    moving("starlight", "Starlight", 8),
    moving("shadow", "Fading shadows", 9),
    moving("snake", "Snake", 10),
    moving("stream", "Neon stream", 11),
    moving("reactive", "Reactive", 12),
    moving("sine", "Sine wave", 13),
    moving("scan", "Scan", 14),
    moving("windmill", "Rainbow windmill", 15),
    moving("waterfall", "Waterfall", 16),
    moving("blossoms", "Blossoms", 17),
    moving("storm", "Spinning storm", 18),
    moving("collision", "Collision", 19),
    moving("perfect", "Perfect", 20),
];

/// Usage of each key, its number and the entry of the map with its function. If they differ, that of the number points
/// to the other.
#[rustfmt::skip]
const KEYS_K609: [(u8, u8, u8); 67] = [
    (0x29, 1, 147), (0x1e, 7, 164), (0x1f, 13, 165), (0x20, 19, 166), (0x21, 25, 167), (0x22, 31, 168), (0x23, 37, 169), (0x24, 43, 170), (0x25, 49, 171), (0x26, 55, 172), (0x27, 61, 173),
    (0x2d, 67, 174), (0x2e, 73, 175), (0x2a, 79, 158), (0x4c, 91, 91), (0x4b, 93, 93), (0x2b, 2, 176), (0x14, 8, 177), (0x1a, 14, 160), (0x08, 20, 178), (0x15, 26, 179), (0x17, 32, 137),
    (0x1c, 38, 38), (0x18, 44, 44), (0x0c, 50, 50), (0x12, 56, 56), (0x13, 62, 62), (0x2f, 68, 132), (0x30, 74, 133), (0x31, 80, 159), (0x35, 92, 92), (0x4e, 94, 94), (0x39, 3, 143),
    (0x04, 9, 9), (0x16, 15, 15), (0x07, 21, 21), (0x09, 27, 27), (0x0a, 33, 145), (0x0b, 39, 39), (0x0d, 45, 45), (0x0e, 51, 51), (0x0f, 57, 57), (0x33, 63, 134), (0x34, 69, 135),
    (0x28, 81, 136), (0xe1, 4, 4), (0x1d, 10, 10), (0x1b, 16, 16), (0x06, 22, 22), (0x19, 28, 28), (0x05, 34, 34), (0x11, 40, 40), (0x10, 46, 46), (0x36, 52, 52), (0x37, 58, 58),
    (0x38, 64, 64), (0xe5, 82, 82), (0x52, 88, 88), (0xe0, 5, 5), (0xe3, 11, 144), (0xe2, 17, 17), (0x2c, 35, 35), (0xe6, 53, 146), (0xe4, 65, 65), (0x50, 83, 139), (0x51, 89, 89),
    (0x4f, 95, 140),
];
const POINTER: u8 = 2;
const POINTED: u8 = 132;
/// What the right Ctrl key has from the factory.
const RIGHT_CTRL: [u8; 4] = [0x20, 1, 0, 0];

/// Royal Kludge uses the same identifiers, and on Linux the same path: `open` in the parent tells them apart.
pub fn link(all: &[DeviceInfo]) -> Option<Link> {
    all.iter().find(|d| ours(d)).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn ours(d: &DeviceInfo) -> bool {
    (d.vendor_id(), d.product_id()) == ID && (d.interface_number(), d.usage_page(), d.usage()) == (1, 0xff00, 1)
}

pub fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key && ours(d)).ok_or(Error::Offline)?;
    let ask = if cfg!(windows) { Some(with_report(api, all, d, ASK).ok_or(Error::Offline)?) } else { None };
    Ok(vec![Box::new(Redragon::find(with_report(api, all, d, DATA).ok_or(Error::Offline)?, ask)?)])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    vec![("Redragon K609".into(), Redragon::<hidapi::HidDevice>::keys().into_iter().map(|k| k.0).collect())]
}

#[cfg(test)]
pub fn count() -> usize {
    MODELS.len()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    MODELS.iter().map(|m| (ID.0, ID.1, m.name.into(), if m.keymap { vec!["light", "keymap"] } else { vec!["light"] }))
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Redragon { data: port, ask: None, model: &MODELS[i] })
}

/// Text of a function that presses a key: modifiers and key follow, though this keyboard takes no modifiers.
const COMBO: &str = "0000";

fn actions() -> Vec<Action> {
    let mut out = vec![Action { group: "Special", label: "Right Ctrl, as from the factory".into(), value: text(&RIGHT_CTRL) }];
    for u in crate::usages::all() {
        let e = [if u.key >= MODIFIERS { 6 } else { 0 }, 0, 0, u.key];
        if valid(&e) {
            out.push(Action { group: u.group, label: u.label, value: text(&e) });
        }
    }
    out
}

fn text(e: &[u8]) -> String {
    e.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse(v: &Value) -> Option<[u8; 4]> {
    let s = v.as_str().filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let e = match u32::from_str_radix(s, 16).ok()?.to_be_bytes() {
        [0, 0, 0, key @ MODIFIERS..=0xe7] => [6, 0, 0, key],
        e => e,
    };
    valid(&e).then_some(e)
}

/// The functions the source knows: keys, macros already in the keyboard and that of the right Ctrl key.
fn valid(e: &[u8]) -> bool {
    matches!(*e, [0, 0, 0, 4..=0x73] | [6, 0, 0, MODIFIERS..=0xe7] | [0x10, 0, 1 | 4, 0x18..=0x1f]) || *e == RIGHT_CTRL
}

struct Redragon<P: Port> {
    data: P,
    /// On Windows each report is another device.
    ask: Option<P>,
    model: &'static Model,
}

impl<P: Port> Redragon<P> {
    /// Only the block of its lights tells the model.
    fn find(data: P, ask: Option<P>) -> Result<Self> {
        let mut k = Redragon { data, ask, model: &MODELS[0] };
        let mut last = Error::Offline;
        for m in &MODELS {
            k.model = m;
            match k.lights() {
                Ok(_) => return Ok(k),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn load(&self, op: u8, block: u8) -> Result<Vec<u8>> {
        self.ask.as_ref().unwrap_or(&self.data).feature(&[ASK, op, block, 0, 0, 0])?;
        self.data.pause(20);
        let mut b = packet(LEN, &[(0, &[DATA])]);
        if self.data.get_feature(&mut b)? < LEN {
            return Err(Error::Offline);
        }
        if b[..3] == [DATA, op, block] { Ok(b) } else { Err(Error::Rejected("unknown response".into())) }
    }

    /// Before writing it back: an old reply would undo what has changed since.
    fn current(&self, read: impl Fn(&Self) -> Result<Vec<u8>>) -> Result<Vec<u8>> {
        let first = read(self)?;
        if read(self)? == first { Ok(first) } else { Err(Error::Offline) }
    }

    fn store(&self, data: &[u8]) -> Result<()> {
        self.data.pause(30);
        self.data.feature(data)?;
        self.data.pause(40);
        Ok(())
    }

    fn lights(&self) -> Result<Vec<u8>> {
        let b = self.load(0x83, self.model.block)?;
        let m = self.model;
        let known = b[at::MARK..at::MARK + 2] == MARK
            && (b[at::EFFECT] == m.off || (1..=m.last).contains(&b[at::EFFECT]) || b[at::EFFECT] == PAINTED)
            && b[at::PER_KEY] <= 1
            && (1..=m.last).all(|n| b[Self::level(n)] >> 4 <= TOP && b[Self::level(n)] & 0x0f <= TOP);
        if known { Ok(b) } else { Err(Error::Rejected("unknown response".into())) }
    }

    /// Speed in the high half and brightness in the low one.
    fn level(effect: u8) -> usize {
        at::LEVELS + 2 * (effect as usize - 1)
    }

    fn running(&self, b: &[u8]) -> Option<&'static Fx> {
        EFFECTS.iter().find(|f| f.code == b[at::EFFECT] && f.code <= self.model.last)
    }

    fn change(&self, edit: impl FnOnce(&mut [u8]) -> Result<()>) -> Result<()> {
        let old = self.current(Self::lights)?;
        let mut new = old.clone();
        edit(&mut new)?;
        if new == old {
            return Ok(());
        }
        new[1] = 3;
        new[self.model.len..].fill(0);
        self.store(&new)
    }

    fn put_effect(&self, v: &Value) -> Result<()> {
        if v["effect"] == "off" {
            return self.change(|b| {
                (b[at::EFFECT], b[at::PER_KEY]) = (self.model.off, 0);
                Ok(())
            });
        }
        let Some(f) = EFFECTS.iter().find(|f| v["effect"] == f.id && f.code <= self.model.last) else { return invalid("unknown effect") };
        let speed = if f.flags & SPEED != 0 { whole(v.get("speed").unwrap_or(&json!(2)), 1, 3)? } else { 0 };
        self.change(|b| {
            (b[at::EFFECT], b[at::PER_KEY]) = (f.code, 0);
            let l = &mut b[Self::level(f.code)];
            if speed != 0 && speed != pace(*l) {
                *l = [1, 3, 4][speed as usize - 1] << 4 | *l & 0x0f;
            }
            Ok(())
        })
    }

    fn keys() -> Vec<(Key, usize)> {
        let find = |k: &Key| KEYS_K609.iter().find(|e| usages(k.id).contains(&e.0)).map(|e| e.2 as usize);
        keys::arranged(board(Board::Tkl).into_iter().filter_map(|k| Some((find(&k)?, k))).map(|(e, k)| (k, e)).collect(), None)
    }

    fn map(&self) -> Result<Vec<u8>> {
        let b = self.load(0x84, 0xd8)?;
        let placed = KEYS_K609.iter().all(|&(_, number, entry)| {
            let e = Self::entry(&b, number as usize);
            if e[0] == POINTER { e[3].checked_add(POINTED) == Some(entry) } else { number == entry }
        });
        if b[3..HEAD] == [0, 0x84, 0, 0, 0] && placed { Ok(b) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn entry(b: &[u8], n: usize) -> &[u8] {
        &b[HEAD + 4 * n..][..4]
    }

    fn put_keys(&self, v: &Value) -> Result<()> {
        let keys = Self::keys();
        let wanted = changes(&keys, v)?;
        let old = self.current(Self::map)?;
        let mut new = old.clone();
        for (n, layers) in wanted {
            for (layer, v) in layers {
                if layer != "n" {
                    return invalid("unknown layer");
                }
                let now = Self::entry(&old, n);
                if *v == text(now) {
                    continue;
                }
                let Some(e) = parse(v) else { return invalid("unknown function") };
                if !valid(now) {
                    return invalid("that key has a function from another program that could not be restored");
                }
                new[HEAD + 4 * n..][..4].copy_from_slice(&e);
            }
        }
        if new == old {
            return Ok(());
        }
        new[..HEAD].copy_from_slice(&[DATA, 4, 0xd8, 0, 0x40, 0, 0, 0]);
        self.store(&new)
    }
}

/// Speed in the app of one in the keyboard.
fn pace(level: u8) -> u8 {
    match level >> 4 {
        0 | 1 => 1,
        2 | 3 => 2,
        _ => 3,
    }
}

impl<P: Port> Driver for Redragon<P> {
    fn id(&self) -> String {
        self.model.name.to_lowercase().replace(' ', "-")
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = vec![];
        if self.model.keymap {
            let map = self.map()?;
            let keys = Self::keys();
            let value: Map<_, _> = keys
                .iter()
                .map(|(k, n)| {
                    let e = Self::entry(&map, *n);
                    (k.id.to_string(), if valid(e) { json!({ "n": text(e) }) } else { json!({}) })
                })
                .collect();
            let kind = Kind::KeyMap { keys: keys.into_iter().map(|k| k.0).collect(), actions: actions(), layers: vec!["Normal"], combo: COMBO };
            out.push(Setting { id: KEYMAP, group: "Keys", label: "Key assignments".into(), kind, value: value.into(), help: "" });
        }
        let b = self.lights()?;
        let running = self.running(&b);
        let value = match running {
            Some(f) if f.flags & SPEED != 0 => json!({ "effect": f.id, "speed": pace(b[Self::level(f.code)]) }),
            Some(f) => json!({ "effect": f.id }),
            None if b[at::EFFECT] == self.model.off => json!({ "effect": "off" }),
            None => Value::Null,
        };
        let off = EffectOpt { value: "off", label: "Off", colors: 0, speed: false, direction: false, keys: false, exact: false };
        let options = std::iter::once(off).chain(EFFECTS.iter().filter(|f| f.code <= self.model.last).map(|f| EffectOpt { value: f.id, label: f.label, colors: 0, speed: f.flags & SPEED != 0, direction: false, keys: false, exact: false })).collect();
        out.push(Setting { id: EFFECT, group: "Lighting", label: "Effect".into(), kind: Kind::Effect { options, keys: vec![] }, value, help: "The effects keep the colors they had: this keyboard does not let them be read." });
        if let Some(f) = running {
            let kind = Kind::Range { min: 0.0, max: TOP as f64, step: 1.0, unit: "" };
            out.push(Setting { id: BRIGHTNESS, group: "Lighting", label: "Brightness".into(), kind, value: json!(b[Self::level(f.code)] & 0x0f), help: "Each effect keeps its own." });
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match id {
            KEYMAP if self.model.keymap => self.put_keys(v),
            EFFECT => self.put_effect(v),
            BRIGHTNESS => {
                let n = whole(v, 0, TOP)?;
                self.change(|b| {
                    let Some(f) = self.running(b) else { return invalid("the current effect has no brightness") };
                    let l = &mut b[Self::level(f.code)];
                    *l = *l & 0xf0 | n;
                    Ok(())
                })
            }
            _ => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct State {
        lights: Vec<u8>,
        map: Vec<u8>,
        reply: Vec<u8>,
        /// Replies come one request late.
        late: bool,
        writes: usize,
    }
    struct Fake(RefCell<State>, &'static Model);

    impl Port for &Fake {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn feature(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            match *d {
                [5, 0x83, block, 0, 0, 0] if block == self.1.block => s.reply = s.lights.clone(),
                [5, 0x84, 0xd8, 0, 0, 0] if self.1.keymap => s.reply = s.map.clone(),
                [5, ..] => s.reply = vec![6; LEN],
                [6, 3, block, 0, 0, 0, 0, 0, ..] if d.len() == LEN && block == self.1.block => {
                    assert!(d[self.1.len..].iter().all(|b| *b == 0));
                    s.lights = d.to_vec();
                    s.lights[1] = 0x83;
                    s.writes += 1;
                }
                [6, 4, 0xd8, 0, 0x40, 0, 0, 0, ..] if d.len() == LEN => {
                    s.map[HEAD..].copy_from_slice(&d[HEAD..]);
                    s.writes += 1;
                }
                _ => panic!("{d:02x?}"),
            }
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let s = &mut *self.0.borrow_mut();
            b.copy_from_slice(&s.reply);
            if std::mem::take(&mut s.late) {
                b[Redragon::<HidDevice>::level(2)] ^= 0x10;
                b[HEAD + 4 * 200 + 3] ^= 1;
            }
            Ok(LEN)
        }
        fn pause(&self, _: u64) {}
    }

    fn fake(i: usize) -> Fake {
        let m = &MODELS[i];
        let mut lights = packet(LEN, &[(0, &[6, 0x83, m.block]), (at::MARK, &MARK), (at::EFFECT, &[1]), (LEN - 1, &[7])]);
        (1..=m.last).for_each(|n| lights[Redragon::<HidDevice>::level(n)] = 0x34);
        let mut map = packet(LEN, &[(0, &[6, 0x84, 0xd8, 0, 0x84])]);
        for (u, number, entry) in KEYS_K609 {
            if number != entry {
                map[HEAD + 4 * number as usize..][..4].copy_from_slice(&[POINTER, 0, 0, entry - POINTED]);
            }
            let e = match u {
                0xe4 => RIGHT_CTRL,
                MODIFIERS.. => [6, 0, 0, u],
                _ => [0, 0, 0, u],
            };
            map[HEAD + 4 * entry as usize..][..4].copy_from_slice(&e);
        }
        Fake(RefCell::new(State { lights, map, reply: vec![0; LEN], late: false, writes: 0 }), m)
    }

    fn value(k: &mut Redragon<&Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).map_or(Value::Null, |s| s.value)
    }

    #[test]
    fn models() {
        for (i, m) in MODELS.iter().enumerate() {
            let f = fake(i);
            assert_eq!(Redragon::find(&f, None).unwrap().name(), m.name);
            f.0.borrow_mut().lights[at::MARK] = 0;
            assert!(Redragon::find(&f, None).is_err());
        }
        assert_eq!(Redragon::<HidDevice>::keys().len(), KEYS_K609.len());
        for (i, e) in KEYS_K609.iter().enumerate() {
            assert!(KEYS_K609[..i].iter().all(|b| b.0 != e.0 && b.1 != e.1 && b.2 != e.2), "{e:?}");
        }
        let all = actions();
        for (i, a) in all.iter().enumerate() {
            assert!(parse(&json!(a.value)).is_some() && all[..i].iter().all(|b| b.value != a.value), "{a:?}");
        }
    }

    #[test]
    fn lights() {
        for i in 0..MODELS.len() {
            let f = fake(i);
            let mut k = Redragon::find(&f, None).unwrap();
            assert_eq!((value(&mut k, EFFECT), value(&mut k, BRIGHTNESS)), (json!({ "effect": "static" }), json!(4)));
            for e in EFFECTS.iter().filter(|e| e.code <= MODELS[i].last && e.flags & SPEED != 0) {
                for speed in 1..=3 {
                    let v = json!({ "effect": e.id, "speed": speed });
                    k.write(EFFECT, &v).unwrap();
                    assert_eq!(value(&mut k, EFFECT), v);
                }
            }
            // One that the app does not have stays while its speed is not changed.
            f.0.borrow_mut().lights[41] = 0x24;
            k.write(EFFECT, &json!({ "effect": "breathing", "speed": 2 })).unwrap();
            k.write(BRIGHTNESS, &json!(1)).unwrap();
            assert_eq!((&f.0.borrow().lights[20..22], &f.0.borrow().lights[39..44]), (&[0, 2][..], &[0x34, 0, 0x21, 0, 0x44][..]));
            k.write(EFFECT, &json!({ "effect": "off" })).unwrap();
            assert_eq!((value(&mut k, EFFECT), value(&mut k, BRIGHTNESS), f.0.borrow().lights[21]), (json!({ "effect": "off" }), Value::Null, [22, 0][i]));
            assert!(k.write(BRIGHTNESS, &json!(1)).is_err());
            f.0.borrow_mut().lights[20..22].copy_from_slice(&[1, 21]);
            assert!(value(&mut k, EFFECT).is_null());
            k.write(EFFECT, &json!({ "effect": "static" })).unwrap();
            assert_eq!(f.0.borrow().lights[20..22], [0, 1]);
            for bad in [json!({ "effect": "other" }), json!({ "effect": "neon", "speed": 4 }), json!(1)] {
                assert!(matches!(k.write(EFFECT, &bad), Err(Error::Invalid(_))), "{bad}");
            }
            assert_eq!(k.write(EFFECT, &json!({ "effect": "perfect" })).is_ok(), i == 0);
        }
    }

    #[test]
    fn functions() {
        let f = fake(1);
        let mut k = Redragon::find(&f, None).unwrap();
        let before = f.0.borrow().map.clone();
        assert_eq!((&value(&mut k, KEYMAP)["17"], &value(&mut k, KEYMAP)["31"]), (&json!({ "n": "00000014" }), &json!({ "n": "00000004" })));
        k.write(KEYMAP, &json!({ "17": { "n": "00000005" }, "31": { "n": "000000e0" } })).unwrap();
        let after = f.0.borrow().map.clone();
        assert_eq!((&after[8 + 4 * 177..][..4], &after[8 + 4 * 9..][..4], f.0.borrow().writes), (&[0, 0, 0, 5][..], &[6, 0, 0, 0xe0][..], 1));
        assert_eq!(after.chunks(4).zip(before.chunks(4)).filter(|(a, b)| a != b).count(), 2);
        for bad in [json!({ "17": { "n": "00000105" } }), json!({ "17": { "f": "00000005" } }), json!({ "59": { "n": "00000005" } }), json!({ "17": { "n": "20000000" } }), json!([])] {
            assert!(matches!(k.write(KEYMAP, &bad), Err(Error::Invalid(_))), "{bad}");
        }
        // A function the source does not know.
        f.0.borrow_mut().map[8 + 4 * 177..][..4].copy_from_slice(&[4, 0, 0, 0xe9]);
        assert_eq!(value(&mut k, KEYMAP)["17"], json!({}));
        assert!(matches!(k.write(KEYMAP, &json!({ "17": { "n": "00000005" } })), Err(Error::Invalid(_))));
        // Another layout.
        f.0.borrow_mut().map[8 + 4 * 8 + 3] ^= 1;
        assert!(k.read().is_err() && k.write(KEYMAP, &json!({ "31": { "n": "00000005" } })).is_err() && f.0.borrow().writes == 1);
    }

    #[test]
    fn nothing_is_written_in_doubt() {
        let f = fake(1);
        let mut k = Redragon::find(&f, None).unwrap();
        for (id, v) in [(EFFECT, json!({ "effect": "neon" })), (BRIGHTNESS, json!(0)), (KEYMAP, json!({ "31": { "n": "00000005" } }))] {
            f.0.borrow_mut().late = true;
            assert_eq!(k.write(id, &v), Err(Error::Offline), "{id}");
        }
        f.0.borrow_mut().lights[39 + 2 * 17] = 0x50;
        assert!(k.write(EFFECT, &json!({ "effect": "neon" })).is_err() && f.0.borrow().writes == 0);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut Redragon::find(&fake(1), None).unwrap(), &[]);
    }
}
