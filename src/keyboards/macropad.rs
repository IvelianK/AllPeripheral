// SPDX-FileCopyrightText: 2026 jvspier
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origin, version and the original's MIT license: THIRD_PARTY.md.
//! Macro pads with a CH57x chip, sold without a brand. Protocol per Macropad Rebind (MIT).
//!
//! Some pads with these identifiers use another protocol: only those that say how many keys they have are used.

use super::*;
use drunkdeer::changes;
use serde_json::Map;

const NAME: &str = "Macro pad with CH57x chip";
const IDS: [(u16, u16); 10] = [
    (0x1189, 0x8830), (0x1189, 0x8831), (0x1189, 0x8832), (0x1189, 0x8833), (0x1189, 0x8840), (0x1189, 0x8842), (0x1189, 0x8850), (0x1189, 0x8851), (0x514c, 0x8850), (0x514c, 0x8851),
];
/// Report and data.
const SIZE: usize = 65;
const SHAPE: u8 = 0xfb;
const READ: u8 = 0xfa;
const WRITE: u8 = 0xfe;
const SAVE: [&[u8]; 3] = [&[0xaa, 0xaa], &[0xfd, 0xfe, 0xff], &[0xaa, 0xaa]];
const LIGHT: u8 = 0xb0;
/// Where the steps of a key are in a record, after the report number. The firmware plays 18, whatever the count says.
const STEPS: std::ops::Range<usize> = 11..47;

/// Keys, knobs, and columns and rows of the keys.
type Shape = (u8, u8, u8, u8);
#[rustfmt::skip]
const SHAPES: [Shape; 20] = [
    (1, 0, 1, 1), (2, 0, 2, 1), (3, 0, 3, 1), (3, 1, 3, 1), (4, 0, 4, 1), (4, 1, 4, 1), (4, 3, 4, 1), (5, 0, 5, 1), (6, 0, 3, 2), (6, 1, 2, 3),
    (6, 2, 3, 2), (9, 2, 3, 3), (9, 3, 3, 3), (11, 3, 4, 3), (12, 2, 3, 4), (12, 3, 4, 3), (12, 4, 3, 4), (15, 3, 5, 3), (0, 1, 0, 0), (0, 2, 0, 0),
];
/// First slot of each knob. The fourth one uses those of the keys its pad lacks.
const KNOBS: [u8; 4] = [16, 19, 22, 13];

const LAYERS: [(&str, &str, &str); 3] = [
    ("keymap", "Key assignments, layer 1", "Saved on the pad. Its button changes the layer. On some models the keys are in other places. A key with several steps cannot be changed, because its pauses cannot be read."),
    ("keymap_2", "Key assignments, layer 2", ""),
    ("keymap_3", "Key assignments, layer 3", ""),
];
/// Text of a function that presses a key: modifiers and key follow.
const COMBO: &str = "0101";
const OFF: [u8; 4] = [1, 1, 0, 0];

const EFFECTS: [Fx; 4] = [fx("off", "Off", 0, 0, 0), fx("static", "Static", 1, 1, 0), fx("wave", "Wave on each key press", 2, 1, DIR), fx("reactive", "Reactive", 4, 1, 0)];
/// In the order of their numbers.
const COLORS: [Rgb; 8] = [[255, 255, 255], [255, 0, 0], [255, 127, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [127, 0, 255]];

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let ours = IDS.contains(&(d.vendor_id(), d.product_id())) && (d.usage_page(), d.usage()) == (0xff00, 1);
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let io = crate::device::open(api, d).map_err(io)?;
    let shape = identify(&io)?;
    Ok(vec![Box::new(Pad { io, shape, id: format!("{:04x}:{:04x}", d.vendor_id(), d.product_id()) })])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    SHAPES.iter().map(|&shape| (format!("{NAME} {shape:?}"), Pad { io: (), shape, id: String::new() }.keys().into_iter().map(|k| k.0).collect())).collect()
}

#[cfg(test)]
pub fn ids() -> impl Iterator<Item = (u16, u16)> {
    IDS.into_iter()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    IDS.iter().map(|i| (i.0, i.1, NAME.into(), vec!["keymap", "light"]))
}

#[cfg(test)]
pub fn fake(port: impl Port + 'static) -> Box<dyn Driver> {
    let shape = identify(&port).unwrap_or(SHAPES[0]);
    Box::new(Pad { io: port, shape, id: "fake".into() })
}

fn send(io: &impl Port, data: &[u8]) -> Result<()> {
    io.write(&packet(SIZE, &[(0, &[3]), (1, data)]))?;
    io.pause(6);
    Ok(())
}

/// Next reply to this command.
fn answer(io: &impl Port, command: u8, ms: i32) -> Result<[u8; SIZE]> {
    for _ in 0..64 {
        let mut b = [0; SIZE];
        match io.read(&mut b, ms)? {
            0 => break,
            64.. if b[..2] == [3, command] => return Ok(b),
            _ => {}
        }
    }
    Err(Error::Offline)
}

fn identify(io: &impl Port) -> Result<Shape> {
    drain(io)?;
    send(io, &[SHAPE; 3])?;
    let b = answer(io, SHAPE, 600)?;
    SHAPES.into_iter().find(|s| b[2..4] == [s.0, s.1]).ok_or_else(|| Error::Rejected("unknown response".into()))
}

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, e: [u8; 4]| out.push(Action { group, label, value: text(&e) });
    add("Special", "Off".into(), OFF);
    for u in crate::usages::all() {
        add(u.group, u.label, u.key.checked_sub(crate::usages::MODIFIERS).map_or([1, 1, 0, u.key], |bit| [1, 0, 1 << bit, 0]));
    }
    for (u, l) in [
        (0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop"), (0x6f, "Screen brightness up"), (0x70, "Screen brightness down"),
        (0x192, "Calculator"), (0x194, "My computer"), (0x223, "Home page"), (0x19e, "Lock the computer"),
    ] {
        let [lo, hi] = u16::to_le_bytes(u);
        add("Media", l.into(), [2, 0, lo, hi]);
    }
    for (l, e) in [("Left click", [3, 1, 0, 1]), ("Right click", [3, 1, 0, 2]), ("Middle click", [3, 1, 0, 4]), ("Scroll up", [3, 3, 0, 1]), ("Scroll down", [3, 3, 0, 0xff])] {
        add("Mouse", l.into(), e);
    }
    out
}

fn text(e: &[u8; 4]) -> String {
    e.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse(v: &Value) -> Option<[u8; 4]> {
    let s = v.as_str().filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let e = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    let ok = match e {
        OFF => true,
        [1, 1, _, n] | [1, 0, n, 0] | [3, 1 | 3, _, n] => n != 0,
        [2, 0, lo, hi] => (lo, hi) != (0, 0),
        _ => false,
    };
    ok.then_some(e)
}

/// Record of a function: kind, count or mouse action, and data.
fn record(slot: u8, layer: u8, [kind, n, a, b]: [u8; 4]) -> [u8; SIZE] {
    let mut r = [0; SIZE];
    r[..5].copy_from_slice(&[3, WRITE, slot, layer, kind]);
    r[10] = n;
    r[11] = a;
    r[if (kind, n) == (3, 3) { 15 } else { 12 }] = b;
    r
}

/// Function in a record, if it is one that `record` can write back.
fn function(r: &[u8; SIZE]) -> Option<[u8; 4]> {
    let e = match (r[4], r[10]) {
        // Never set.
        (0, 0) | (1, 0 | 1) if r[11..13] == [0, 0] => OFF,
        (1, 0 | 1) => [1, (r[12] != 0) as u8, r[11], r[12]],
        (2, 0) => [2, 0, r[11], r[12]],
        (3, 1) => [3, 1, r[11], r[12]],
        // Scrolling is written with one number and read with another.
        (3, 3 | 4) => [3, 3, r[11], r[15]],
        _ => return None,
    };
    let same = r[5..10] == [0; 5] && r[STEPS] == record(0, 0, e)[STEPS];
    parse(&json!(text(&e))).filter(|_| same)
}

struct Pad<P: Port> {
    io: P,
    shape: Shape,
    id: String,
}

impl<P: Port> Pad<P> {
    /// Slots go up each column, from the one on the left. Knobs go above.
    fn keys(&self) -> Vec<(Key, usize)> {
        let (count, knobs, _, rows) = self.shape;
        let knob = (0..knobs).flat_map(|n| {
            let labels = [format!("Knob {}, left", n + 1), format!("Knob {}, press", n + 1), format!("Knob {}, right", n + 1)];
            (0..).zip(labels).map(move |(i, l)| Key { x: 1.5 * f32::from(n), ..Key::control(KNOBS[n as usize] + i, intern(&l), Form::Dial) })
        });
        let key = (0..count).map(|n| Key::new(n + 1, intern(&format!("Key {}", n + 1)), (knobs > 0) as u8 + rows - 1 - n % rows, 1.5 * f32::from(n / rows), 1.5));
        knob.chain(key).map(|k| (k.id as usize, k)).map(|(slot, k)| (k, slot)).collect()
    }

    /// Records of a layer, by slot. They do not always come in order.
    fn load(&self, layer: u8) -> Result<Vec<Option<[u8; SIZE]>>> {
        let (count, knobs, ..) = self.shape;
        // The pad with four knobs only gives them all if asked as the largest one.
        let (count, knobs) = if knobs == 4 { (15, 3) } else { (count, knobs) };
        let slots: Vec<usize> = self.keys().into_iter().map(|k| k.1).collect();
        let mut out = vec![None; 25];
        drain(&self.io)?;
        send(&self.io, &[READ, count, knobs, layer])?;
        for _ in 0..count + 3 * knobs {
            let b = answer(&self.io, READ, 1000)?;
            let slot = b[2] as usize;
            if b[3] != layer || !slots.contains(&slot) || out[slot].is_some() {
                return Err(Error::Rejected("unknown response".into()));
            }
            out[slot] = Some(b);
        }
        Ok(out)
    }

    fn put(&self, layer: u8, v: &Value) -> Result<()> {
        let old = self.load(layer)?;
        let mut new = vec![];
        for (slot, layers) in changes(&self.keys(), v)? {
            for (name, v) in layers {
                let Some(e) = parse(v).filter(|_| name == "n") else { return invalid("unknown function") };
                match old[slot].as_ref().and_then(function) {
                    None => return invalid("that key has a function from another program that could not be restored"),
                    Some(now) if now == e => {}
                    _ => new.push(record(slot as u8, layer, e)),
                }
            }
        }
        for r in new {
            send(&self.io, &r[1..])?;
            SAVE.iter().try_for_each(|s| send(&self.io, s))?;
        }
        Ok(())
    }

    fn light(&self, v: &Value) -> Result<()> {
        let Some(f) = EFFECTS.iter().find(|f| v["effect"] == f.id) else { return invalid("unknown effect") };
        let mut code = f.code;
        if f.colors == 1 {
            let c = color(&v["colors"][0])?;
            let far = |o: &Rgb| c.iter().zip(o).map(|(a, b)| (*a as i32 - *b as i32).pow(2)).sum::<i32>();
            code |= (COLORS.iter().zip(0u8..).min_by_key(|(o, _)| far(o)).map_or(0, |(_, n)| n)) << 4;
        }
        if f.flags & DIR != 0 {
            code += whole(v.get("direction").unwrap_or(&json!(1)), 1, 2)? - 1;
        }
        for layer in 1..=LAYERS.len() as u8 {
            send(&self.io, &[WRITE, LIGHT, layer, 8, 0, 0, 0, 0, 0, 1, 0, code])?;
            send(&self.io, SAVE[1])?;
        }
        Ok(())
    }
}

impl<P: Port> Driver for Pad<P> {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn name(&self) -> String {
        NAME.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let actions = actions();
        let keys = self.keys();
        let mut out = vec![];
        for ((id, label, help), layer) in LAYERS.into_iter().zip(1..) {
            let all = self.load(layer)?;
            let value: Map<_, _> = keys.iter().map(|(k, slot)| (k.id.to_string(), all[*slot].as_ref().and_then(function).map_or(json!({}), |e| json!({ "n": text(&e) })))).collect();
            let kind = Kind::KeyMap { keys: keys.iter().map(|k| k.0.clone()).collect(), actions: actions.clone(), layers: vec!["Normal"], combo: COMBO };
            out.push(Setting { id, group: "Keys", label: label.into(), kind, value: value.into(), help });
        }
        let options = EFFECTS.iter().map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, direction: f.flags & DIR != 0, ..Default::default() }).collect();
        let help = "The pad does not let you read the current effect. It has eight colors and uses the closest one.";
        out.push(Setting { id: "effect", group: "Lighting", label: "Effect".into(), kind: Kind::Effect { options, keys: vec![] }, value: Value::Null, help });
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match LAYERS.iter().zip(1..).find(|(l, _)| l.0 == id) {
            Some((_, layer)) => self.put(layer, v),
            None if id == "effect" => self.light(v),
            None => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::{BTreeMap, VecDeque}};

    #[derive(Default)]
    struct State {
        shape: [u8; 2],
        /// By layer and slot, as it is read.
        records: BTreeMap<(u8, u8), [u8; SIZE]>,
        replies: VecDeque<[u8; SIZE]>,
        pending: Option<[u8; SIZE]>,
        light: Vec<(u8, u8)>,
        writes: usize,
        lost: usize,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (SIZE, 3));
            let r: [u8; SIZE] = d.try_into().unwrap();
            let [keys, knobs] = s.shape;
            match d[1..5] {
                [0xfb, 0xfb, 0xfb, 0] => s.replies.push_back(packet(SIZE, &[(0, &[3, 0xfb, keys, knobs])]).try_into().unwrap()),
                [0xfa, a, b, layer] => {
                    assert_eq!([a, b], if knobs == 4 { [15, 3] } else { [keys, knobs] });
                    // The last ones first.
                    let all = s.records.iter().filter(|(k, _)| k.0 == layer).rev().skip(s.lost).map(|(_, r)| *r);
                    s.replies.extend(all);
                }
                [0xfe, 0xb0, layer, 8] => {
                    assert_eq!(d[5..12], [0, 0, 0, 0, 0, 1, 0]);
                    s.light.push((layer, d[12]));
                }
                [0xfe, ..] => s.pending = Some(r),
                [0xaa, 0xaa, 0, 0] => {}
                [0xfd, 0xfe, 0xff, 0] => {
                    if let Some(mut r) = s.pending.take() {
                        r[1] = 0xfa;
                        if (r[4], r[10]) == (3, 3) {
                            r[10] = 4;
                        }
                        assert!(s.records.insert((r[3], r[2]), r).is_some());
                        s.writes += 1;
                    }
                }
                _ => panic!("{d:02x?}"),
            }
            Ok(())
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            let Some(r) = self.0.borrow_mut().replies.pop_front() else { return Ok(0) };
            b.copy_from_slice(&r);
            Ok(64)
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn fake(keys: u8, knobs: u8) -> Fake {
        let slots: Vec<u8> = (1..=keys).chain(KNOBS[..knobs as usize].iter().flat_map(|k| *k..k + 3)).collect();
        let records = (1..=3).flat_map(|l| slots.iter().map(move |s| ((l, *s), 0u8))).map(|((l, s), _)| {
            let mut r = record(s, l, [1, 1, l, 3 + s]);
            r[1] = 0xfa;
            ((l, s), r)
        });
        Fake(RefCell::new(State { shape: [keys, knobs], records: records.collect(), ..Default::default() }))
    }

    fn driver(f: &Fake) -> Pad<&Fake> {
        Pad { io: f, shape: identify(&f).unwrap(), id: String::new() }
    }

    fn value(d: &mut Pad<&Fake>, id: &str) -> Value {
        d.read().unwrap().into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn every_shape_is_read_whole() {
        for (keys, knobs, cols, rows) in SHAPES {
            assert_eq!(cols as u32 * rows as u32, keys as u32 + (keys == 11) as u32);
            let f = fake(keys, knobs);
            let mut d = driver(&f);
            let all = d.keys();
            for (i, (a, slot)) in all.iter().enumerate() {
                assert!(all[..i].iter().all(|(b, other)| slot != other && (a.form == Form::Dial || (a.row, a.x) != (b.row, b.x))), "{a:?}");
            }
            for (id, layer) in [("keymap", 1), ("keymap_3", 3)] {
                let v = value(&mut d, id);
                assert_eq!(v.as_object().unwrap().len(), (keys + 3 * knobs) as usize);
                assert!(all.iter().all(|(k, slot)| v[k.id.to_string()]["n"] == format!("0101{layer:02x}{:02x}", 3 + slot)));
            }
        }
        // The twelve keys with two knobs, as the source found them.
        let f = fake(12, 2);
        let at = |id| driver(&f).keys().into_iter().find(|k| k.1 == id).map(|(k, _)| (k.row, k.x)).unwrap();
        assert_eq!([at(4), at(1), at(12), at(9)], [(1.0, 0.0), (4.0, 0.0), (1.0, 3.0), (4.0, 3.0)]);
    }

    #[test]
    fn functions_are_written_and_read_back() {
        let f = fake(12, 4);
        let mut d = driver(&f);
        let all = actions();
        for (i, a) in all.iter().enumerate() {
            let e = parse(&json!(a.value)).unwrap();
            assert!(all[..i].iter().all(|b| b.value != a.value), "{a:?}");
            assert_eq!(function(&record(1, 1, e)), Some(e), "{a:?}");
            d.write("keymap_2", &json!({ "15": { "n": a.value } })).unwrap();
            assert_eq!(value(&mut d, "keymap_2")["15"]["n"], a.value, "{a:?}");
        }
        assert_eq!(value(&mut d, "keymap")["15"]["n"], "01010112");
        let writes = f.0.borrow().writes;
        d.write("keymap", &json!({ "15": { "n": "01010112" } })).unwrap();
        assert_eq!(f.0.borrow().writes, writes, "nothing changed");
        // Bytes per the source's encoder.
        assert_eq!(record(3, 2, [3, 3, 0, 0xff])[..16], [3, 0xfe, 3, 2, 3, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0xff]);
        assert_eq!(record(3, 2, [1, 1, 5, 6])[..13], [3, 0xfe, 3, 2, 1, 0, 0, 0, 0, 0, 1, 5, 6]);
    }

    #[test]
    fn what_it_does_not_know_is_not_replaced() {
        // Two steps, a count that lies, a drag, another kind and a delay.
        for (at, bytes) in [(10, &[2, 0, 4, 0, 5][..]), (13, &[0, 5]), (4, &[3, 0, 0, 0, 0, 0, 5, 0, 1, 9]), (4, &[7]), (5, &[9]), (46, &[1])] {
            let f = fake(3, 1);
            f.0.borrow_mut().records.get_mut(&(1, 2)).unwrap()[at..at + bytes.len()].copy_from_slice(bytes);
            let mut d = driver(&f);
            assert_eq!(value(&mut d, "keymap")["2"], json!({}), "{at}");
            assert!(d.write("keymap", &json!({ "1": { "n": "01010004" }, "2": { "n": "01010004" } })).is_err());
            assert_eq!(f.0.borrow().writes, 0);
            d.write("keymap", &json!({ "1": { "n": "01010009" } })).unwrap();
        }
        let f = fake(3, 1);
        f.0.borrow_mut().records.get_mut(&(1, 2)).unwrap()[4..].fill(0);
        assert_eq!(value(&mut driver(&f), "keymap")["2"]["n"], "01010000");
        for bad in [json!(null), json!("00000000"), json!("01010100"), json!("02000000"), json!("05000001"), json!("0101000"), json!("+1010004")] {
            assert!(driver(&f).write("keymap", &json!({ "1": { "n": bad } })).is_err(), "{bad}");
        }
        assert!(driver(&f).write("keymap", &json!({ "1": { "f": "01010004" } })).is_err());
        assert!(driver(&f).write("keymap", &json!({ "9": { "n": "01010004" } })).is_err());
    }

    #[test]
    fn incomplete_or_foreign_answers() {
        let f = fake(3, 1);
        f.0.borrow_mut().lost = 1;
        assert_eq!(driver(&f).read().unwrap_err(), Error::Offline);
        let f = fake(3, 1);
        // Another slot twice, another layer, and a slot this pad lacks.
        for (at, n) in [(2, 1), (3, 2), (2, 25)] {
            f.0.borrow_mut().records.get_mut(&(1, 3)).unwrap()[2..4].copy_from_slice(&[3, 1]);
            f.0.borrow_mut().records.get_mut(&(1, 3)).unwrap()[at] = n;
            assert!(matches!(driver(&f).read(), Err(Error::Rejected(_))));
        }
        for shape in [[0, 0], [16, 0], [3, 2], [255, 255]] {
            f.0.borrow_mut().shape = shape;
            assert!(identify(&&f).is_err(), "{shape:?}");
        }
    }

    #[test]
    fn lights_of_every_layer() {
        let f = fake(3, 0);
        let mut d = driver(&f);
        for (v, code) in [
            (json!({"effect": "off"}), 0), (json!({"effect": "static", "colors": ["#ffffff"]}), 1), (json!({"effect": "static", "colors": ["#f01010"]}), 0x11), (json!({"effect": "wave", "colors": ["#0000ff"]}), 0x62),
            (json!({"effect": "wave", "colors": ["#8010f0"], "direction": 2}), 0x73), (json!({"effect": "reactive", "colors": ["#00f0f0"]}), 0x54),
        ] {
            f.0.borrow_mut().light.clear();
            d.write("effect", &v).unwrap();
            assert_eq!(f.0.borrow().light, [(1, code), (2, code), (3, code)], "{v}");
        }
        f.0.borrow_mut().light.clear();
        for v in [json!({"effect": "static"}), json!({"effect": "rain"}), json!({"effect": "wave", "colors": ["#0000ff"], "direction": 3}), json!(null)] {
            assert!(d.write("effect", &v).is_err());
        }
        assert!(f.0.borrow().light.is_empty());
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut driver(&fake(12, 4)), &[]);
    }
}
