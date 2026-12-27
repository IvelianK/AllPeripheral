// SPDX-FileCopyrightText: 2022 Mohamed Gaber
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origin and version: THIRD_PARTY.md.
//! First NuPhy Air60, Air75 and Halo75, over the cable. Protocol per Nudelta (GPL-3.0-or-later).
//!
//! The switch on the keyboard chooses between two key maps. Both are read and written whole, 256 entries of four bytes.

use super::*;
use crate::keys::{Board, board};
use crate::usages::{self as names, MODIFIERS};
use drunkdeer::changes;
use serde_json::Map;

/// Apple's identifier, which many other keyboards use too: the name they give tells them apart.
const ID: (u16, u16) = (0x05ac, 0x024f);
const ENTRIES: usize = 256;
const HEAD: usize = 8;
/// Longest report the original reads.
const LONGEST: usize = 2047;
/// The keys in this range have what they do with Fn this much later.
const LAYERED: std::ops::Range<usize> = 132..180;
const FN_LAYER: usize = 48;

struct Model {
    product: &'static str,
    name: &'static str,
    /// Index and usage of each key: in both modes, only for Windows and only for Mac.
    keys: [&'static [(u8, u8)]; 3],
    /// Map of each mode.
    maps: [u8; 2],
    /// Entries that repeat another one.
    copies: &'static [(usize, usize)],
    help: &'static str,
}

#[rustfmt::skip]
const MODELS: [Model; 3] = [
    Model {
        product: "Air75", name: "NuPhy Air75", maps: [0xd8, 0xd4], copies: &[],
        help: "On the top row, Fn + Tab + R swaps what the keys do with Fn and without it.",
        keys: [&[
            (0, 0x29), (1, 0x35), (2, 0x2b), (3, 0x39), (4, 0xe1), (5, 0xe0), (9, 0x04), (10, 0x1d), (11, 0xe3), (16, 0x1b), (17, 0xe2), (20, 0x08), (21, 0x07), (22, 0x06), (26, 0x15), (28, 0x19), (31, 0x22),
            (32, 0x17), (34, 0x05), (35, 0x2c), (37, 0x23), (38, 0x1c), (39, 0x0b), (40, 0x11), (43, 0x24), (44, 0x18), (45, 0x0d), (46, 0x10), (49, 0x25), (50, 0x0c), (51, 0x0e), (53, 0xe6), (55, 0x26), (56, 0x12),
            (57, 0x0f), (61, 0x27), (62, 0x13), (63, 0x33), (64, 0x38), (65, 0xe4), (67, 0x2d), (68, 0x2f), (69, 0x34), (73, 0x2e), (79, 0x2a), (81, 0x28), (82, 0xe5), (91, 0x4b), (92, 0x4e), (93, 0x4a), (94, 0x4d),
            (132, 0x3a), (133, 0x3b), (134, 0x3c), (135, 0x3d), (136, 0x3e), (137, 0x3f), (138, 0x40), (139, 0x41), (140, 0x42), (141, 0x43), (142, 0x44), (143, 0x45), (145, 0x1e), (146, 0x1f), (147, 0x20), (148, 0x21),
            (149, 0x52), (150, 0x51), (151, 0x50), (152, 0x4f), (158, 0x1a), (159, 0x30), (160, 0x31), (161, 0x4c), (162, 0x0a), (163, 0x16), (164, 0x36), (165, 0x37), (166, 0x09),
        ], &[(78, 0x46), (157, 0x14)], &[(8, 0x14)]],
    },
    Model {
        product: "Air60", name: "NuPhy Air60", maps: [0xd8, 0xd4], copies: &[(167, 0), (90, 94)], help: "",
        keys: [&[
            (2, 0x2b), (3, 0x39), (4, 0xe1), (5, 0xe0), (9, 0x04), (10, 0x1d), (11, 0xe3), (15, 0x16), (17, 0xe2), (21, 0x07), (32, 0x17), (34, 0x05), (35, 0x2c), (38, 0x1c), (39, 0x0b), (40, 0x11), (44, 0x18),
            (45, 0x0d), (46, 0x10), (50, 0x0c), (51, 0x0e), (53, 0xe6), (56, 0x12), (57, 0x0f), (62, 0x13), (63, 0x33), (64, 0x38), (68, 0x2f), (69, 0x34), (79, 0x2a), (81, 0x28), (82, 0xe5), (90, 0x4c), (132, 0x1e),
            (133, 0x1f), (134, 0x20), (135, 0x21), (136, 0x22), (137, 0x23), (138, 0x24), (139, 0x25), (140, 0x26), (141, 0x27), (142, 0x2d), (143, 0x2e), (145, 0x14), (146, 0x1a), (147, 0x08), (148, 0x15), (149, 0x52),
            (150, 0x51), (151, 0x50), (152, 0x4f), (158, 0x1b), (159, 0x30), (160, 0x31), (161, 0x09), (162, 0x0a), (163, 0x06), (164, 0x36), (165, 0x37), (166, 0x19), (167, 0x29),
        ], &[], &[]],
    },
    Model {
        product: "NuPhy Halo75", name: "NuPhy Halo75", maps: [0xd4, 0xd8], copies: &[], help: "",
        keys: [&[
            (1, 0x35), (2, 0x2b), (3, 0x39), (4, 0xe1), (5, 0xe0), (8, 0x14), (9, 0x04), (10, 0x1d), (14, 0x1a), (15, 0x16), (17, 0xe2), (20, 0x08), (21, 0x07), (26, 0x15), (31, 0x22), (32, 0x17), (35, 0x2c),
            (37, 0x23), (38, 0x1c), (43, 0x24), (44, 0x18), (45, 0x0d), (46, 0x10), (49, 0x25), (50, 0x0c), (51, 0x0e), (53, 0xe6), (55, 0x26), (56, 0x12), (57, 0x0f), (61, 0x27), (62, 0x13), (63, 0x33), (65, 0xe4),
            (69, 0x34), (79, 0x2a), (81, 0x28), (82, 0xe5), (84, 0x4c), (90, 0x49), (91, 0x4a), (92, 0x4d), (93, 0x4b), (94, 0x4e), (132, 0x3a), (133, 0x3b), (134, 0x3c), (135, 0x3d), (136, 0x3e), (137, 0x3f), (138, 0x40),
            (139, 0x41), (140, 0x42), (141, 0x43), (142, 0x44), (143, 0x45), (145, 0x0a), (147, 0x29), (148, 0x52), (149, 0x51), (150, 0x50), (151, 0x4f), (161, 0x1b), (162, 0x06), (163, 0x19), (164, 0x1e), (165, 0x1f),
            (166, 0x20), (167, 0x21), (168, 0x0b), (169, 0x05), (170, 0x11), (171, 0x36), (172, 0x37), (173, 0x38), (174, 0x2d), (175, 0x2e), (176, 0x09), (177, 0x31), (178, 0x2f), (179, 0x30),
        ], &[(78, 0x46), (144, 0xe3)], &[(11, 0xe3)]],
    },
];

const KEYMAPS: [(&str, &str); 2] = [("nuphy_keymap_win", "Key assignments in Windows mode"), ("nuphy_keymap_mac", "Key assignments in Mac mode")];
/// Text of a function that presses a key: modifiers and key follow.
const COMBO: &str = "0000";

/// On Windows the keyboard is two devices, one to ask and another for the data, and on the other systems just one.
pub fn link(d: &DeviceInfo) -> Option<Link> {
    let path = d.path().to_string_lossy();
    let ours = (d.vendor_id(), d.product_id()) == ID && (d.usage_page(), d.usage()) == (0xff00, 1) && model(d).is_some();
    (ours && (!cfg!(windows) || asks(&path).is_some())).then(|| Link { key: path.into_owned(), open })
}

fn model(d: &DeviceInfo) -> Option<&'static Model> {
    MODELS.iter().find(|m| Some(m.product) == d.product_string())
}

/// Path of the Windows device that takes the requests, given the one for the data.
fn asks(data: &str) -> Option<String> {
    let p = data.to_lowercase();
    (p.contains("&col06#") && p.contains("&0005#")).then(|| p.replace("&col06#", "&col05#").replace("&0005#", "&0004#"))
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let find = |path: &str| all.iter().find(|d| d.path().to_string_lossy().eq_ignore_ascii_case(path)).ok_or(Error::Offline);
    let d = find(key)?;
    let ask = asks(key).filter(|_| cfg!(windows)).map(|p| crate::device::open(api, find(&p)?).map_err(io)).transpose()?;
    Ok(vec![Box::new(NuPhy { data: crate::device::open(api, d).map_err(io)?, ask, model: model(d).ok_or(Error::Offline)? })])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    MODELS.iter().map(|model| (model.name.into(), NuPhy { data: (), ask: None, model }.keys(0).into_iter().map(|k| k.0).collect())).collect()
}

#[cfg(test)]
pub fn ids() -> impl Iterator<Item = (u16, u16)> {
    std::iter::once(ID)
}

#[cfg(test)]
pub fn count() -> usize {
    MODELS.len()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    MODELS.iter().map(|m| (ID.0, ID.1, m.name.into(), vec!["keymap"]))
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(NuPhy { data: port, ask: None, model: &MODELS[i] })
}

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, e: [u8; 4]| out.push(Action { group, label, value: text(&e) });
    add("Special", "Off".into(), [0; 4]);
    add("Special", "Fn".into(), [0x20, 0, 0, 0]);
    for (l, e) in [
        ("Brightness up", [0x0c, 0, 1, 0]), ("Brightness down", [0x0c, 0, 2, 0]), ("Next effect", [0x0b, 0, 3, 0]), ("Previous effect", [0x0b, 0, 2, 0]), ("Next color", [0x12, 0, 3, 0]), ("Previous color", [0x12, 0, 2, 0]),
    ] {
        add("Lighting", l.into(), e);
    }
    for u in names::all() {
        add(u.group, u.label, if u.key >= MODIFIERS { [6, 0, 0, u.key] } else { [0, 0, 0, u.key] });
    }
    for (u, l) in [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0x6f, "Screen brightness up"), (0x70, "Screen brightness down")] {
        add("Media", l.into(), [4, 0, 0, u]);
    }
    out
}

fn text(e: &[u8]) -> String {
    e.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse(v: &Value) -> Option<[u8; 4]> {
    let s = v.as_str().filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    Some(u32::from_str_radix(s, 16).ok()?.to_be_bytes()).filter(|e| valid(e))
}

/// The functions the source knows, including those the factory gives to some keys.
fn valid(e: &[u8]) -> bool {
    match *e {
        [0, 0, mods, _] => mods < 0x10,
        [6, 0, 0, key] => (MODIFIERS..MODIFIERS + 8).contains(&key),
        [4 | 0x0e, 0, 0, 1..=255] | [0x20, 0, 0, 0] | [0x0b | 0x12, 0, 2 | 3, 0] | [0x0c | 0x0d, 0, 1 | 2, 0] => true,
        _ => false,
    }
}

struct NuPhy<P: Port> {
    data: P,
    ask: Option<P>,
    model: &'static Model,
}

impl<P: Port> NuPhy<P> {
    /// All keys but Fn, in their physical place, with their entry.
    fn keys(&self, mode: usize) -> Vec<(Key, usize)> {
        let all = || self.model.keys[0].iter().chain(self.model.keys[1 + mode]);
        keys::arranged(board(Board::Tkl).into_iter().filter_map(|k| Some((all().find(|(_, u)| usages(k.id).contains(u))?.0 as usize, k))).map(|(i, k)| (k, i)).collect(), None)
    }

    fn load(&self, mode: usize) -> Result<Vec<u8>> {
        self.ask.as_ref().unwrap_or(&self.data).feature(&[5, 0x84, self.model.maps[mode], 0, 0, 0])?;
        let mut b = packet(LONGEST, &[(0, &[6])]);
        let n = self.data.get_feature(&mut b)?.min(b.len());
        let map = b[..n].get(HEAD..HEAD + 4 * ENTRIES).ok_or(Error::Offline)?;
        // Kinds of entry in the factory maps. Anything else is not a map.
        let known = map.chunks(4).all(|e| matches!(e[0], 0..=2 | 4 | 6 | 0x0b..=0x0e | 0x12 | 0x20));
        let keys = map.chunks(4).filter(|e| e[0] == 0 && e[3] != 0).count();
        if known && keys >= 20 { Ok(map.to_vec()) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn put(&self, mode: usize, v: &Value) -> Result<()> {
        let old = self.load(mode)?;
        // No reply says which map it brings. The other one, asked in between, shows if they arrive late.
        self.load(1 - mode)?;
        if self.load(mode)? != old {
            return Err(Error::Offline);
        }
        let mut new = old.clone();
        for (slot, layers) in changes(&self.keys(mode), v)? {
            for (layer, v) in layers {
                let entry = match layer.as_str() {
                    "n" => slot,
                    "f" if LAYERED.contains(&slot) => slot + FN_LAYER,
                    _ => return invalid("unknown layer"),
                };
                let at = 4 * entry..4 * entry + 4;
                if *v == text(&old[at.clone()]) {
                    continue;
                }
                let Some(e) = parse(v) else { return invalid("unknown function") };
                if !valid(&old[at.clone()]) {
                    return invalid("that key has a function from another program that could not be restored");
                }
                new[at].copy_from_slice(&e);
            }
        }
        if new == old {
            return Ok(());
        }
        for (from, to) in self.model.copies {
            new.copy_within(4 * from..4 * from + 4, 4 * to);
        }
        self.data.feature(&[&[6, 4, self.model.maps[mode], 0, 0x40, 0, 0, 0], &new[..]].concat())
    }
}

impl<P: Port> Driver for NuPhy<P> {
    fn id(&self) -> String {
        format!("{:04x}:{:04x}-{}", ID.0, ID.1, self.model.name.to_lowercase().replace(' ', "-"))
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let actions = actions();
        KEYMAPS
            .iter()
            .enumerate()
            .map(|(mode, (id, label))| {
                let map = self.load(mode)?;
                let keys = self.keys(mode);
                let entry = |i: usize| Some(&map[4 * i..][..4]).filter(|e| valid(e)).map(|e| json!(text(e)));
                let value: Map<_, _> = keys
                    .iter()
                    .map(|(k, i)| {
                        let layers = [("n", entry(*i)), ("f", LAYERED.contains(i).then(|| entry(i + FN_LAYER)).flatten())];
                        (k.id.to_string(), layers.into_iter().filter_map(|(l, e)| Some((l.to_string(), e?))).collect::<Map<_, _>>().into())
                    })
                    .collect();
                let kind = Kind::KeyMap { keys: keys.into_iter().map(|k| k.0).collect(), actions: actions.clone(), layers: vec!["Normal", "With Fn"], combo: COMBO };
                Ok(Setting { id, group: "Keys", label: (*label).into(), kind, value: value.into(), help: self.model.help })
            })
            .collect()
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let Some(mode) = KEYMAPS.iter().position(|k| k.0 == id) else { return invalid("unknown setting") };
        self.put(mode, v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct State {
        maps: [Vec<u8>; 2],
        asked: Vec<u8>,
        /// Replies come one request late.
        late: bool,
        short: usize,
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
            if d.len() == 6 {
                assert_eq!((&d[..2], &d[3..]), (&[5, 0x84][..], &[0; 3][..]));
                s.asked.push(d[2]);
            } else {
                assert_eq!((d.len(), &d[..2], &d[3..8]), (1032, &[6, 4][..], &[0, 0x40, 0, 0, 0][..]));
                s.maps[self.1.maps.iter().position(|m| *m == d[2]).unwrap()] = d[8..].to_vec();
                s.writes += 1;
            }
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let s = self.0.borrow();
            let which = s.asked[s.asked.len().saturating_sub(1 + usize::from(s.late)).min(s.asked.len() - 1)];
            b[8..1032].copy_from_slice(&s.maps[self.1.maps.iter().position(|m| *m == which).unwrap()]);
            Ok(1032 - s.short)
        }
        fn pause(&self, _: u64) {}
    }

    fn fake(i: usize) -> Fake {
        let m = &MODELS[i];
        let maps = [0, 1].map(|mode| {
            let mut map = vec![0; 1024];
            for (at, u) in m.keys[0].iter().chain(m.keys[1 + mode]) {
                map[4 * *at as usize..][..4].copy_from_slice(&if *u >= MODIFIERS { [6, 0, 0, *u] } else { [0, 0, 0, *u] });
            }
            m.copies.iter().for_each(|(from, to)| map.copy_within(4 * from..4 * from + 4, 4 * to));
            map
        });
        Fake(RefCell::new(State { maps, asked: vec![], late: false, short: 0, writes: 0 }), m)
    }

    fn driver(f: &Fake) -> NuPhy<&Fake> {
        NuPhy { data: f, ask: None, model: f.1 }
    }

    #[test]
    fn tables() {
        for (i, m) in MODELS.iter().enumerate() {
            for mode in 0..2 {
                let all: Vec<_> = m.keys[0].iter().chain(m.keys[1 + mode]).collect();
                for (n, a) in all.iter().enumerate() {
                    assert!(a.0 < 180 && all[..n].iter().all(|b| b.0 != a.0 && b.1 != a.1), "{} {a:?}", m.name);
                }
                let f = fake(i);
                assert_eq!(driver(&f).keys(mode).len(), all.len(), "{}", m.name);
            }
        }
        let all = actions();
        for (i, a) in all.iter().enumerate() {
            assert!(parse(&json!(a.value)).is_some() && all[..i].iter().all(|b| b.value != a.value), "{a:?}");
        }
        for v in [json!("0000ff04"), json!("060000df"), json!("0000000"), json!("ñññññññ"), json!("01000000"), json!(4)] {
            assert_eq!(parse(&v), None, "{v}");
        }
        assert_eq!(asks(r"\\?\HID#VID_05AC&PID_024F&MI_01&Col06#8&12ab&0&0005#{4d}").as_deref(), Some(r"\\?\hid#vid_05ac&pid_024f&mi_01&col05#8&12ab&0&0004#{4d}"));
        assert_eq!(asks(r"\\?\hid#vid_05ac&pid_024f&mi_01&col05#8&12ab&0&0004#{4d}"), None);
    }

    #[test]
    fn functions() {
        for (i, model) in MODELS.iter().enumerate() {
            let f = fake(i);
            let mut k = driver(&f);
            let before = f.0.borrow().maps.clone();
            assert_eq!(k.read().unwrap()[1].value["31"], json!({ "n": "00000004" }));
            k.write("nuphy_keymap_mac", &json!({ "31": { "n": "00000506" }, "110": { "n": "060000e0" } })).unwrap();
            let got = k.read().unwrap();
            assert_eq!((&got[1].value["31"]["n"], &got[1].value["110"]["n"], &got[0].value["31"]["n"]), (&json!("00000506"), &json!("060000e0"), &json!("00000004")));
            let s = f.0.borrow();
            assert_eq!((s.writes, &s.maps[0]), (1, &before[0]));
            for (from, to) in model.copies {
                assert_eq!(s.maps[1][4 * from..][..4], s.maps[1][4 * to..][..4]);
            }
            let changed = s.maps[1].chunks(4).zip(before[1].chunks(4)).filter(|(a, b)| a != b).count();
            assert_eq!(changed, 2 + usize::from(i == 1));
        }
    }

    #[test]
    fn nothing_is_written_in_doubt() {
        let f = fake(0);
        let mut k = driver(&f);
        let v = json!({ "31": { "n": "00000005" } });
        for bad in [json!({ "31": { "f": "00000005" } }), json!({ "59": { "n": "00000005" } }), json!({ "31": { "n": "0f000000" } }), json!([])] {
            assert!(matches!(k.write("nuphy_keymap_win", &bad), Err(Error::Invalid(_))), "{bad}");
        }
        // With both maps equal at first, a late reply only shows when the other is asked for.
        f.0.borrow_mut().maps[1][36..40].copy_from_slice(&[0, 0, 0, 9]);
        f.0.borrow_mut().late = true;
        assert_eq!(k.write("nuphy_keymap_win", &v), Err(Error::Offline));
        f.0.borrow_mut().late = false;
        f.0.borrow_mut().short = 1;
        assert_eq!(k.write("nuphy_keymap_win", &v), Err(Error::Offline));
        f.0.borrow_mut().short = 0;
        f.0.borrow_mut().maps[0][36..40].copy_from_slice(&[1, 0, 0, 7]);
        assert!(k.read().unwrap()[0].value["31"].as_object().unwrap().is_empty());
        assert!(matches!(k.write("nuphy_keymap_win", &v), Err(Error::Invalid(_))));
        f.0.borrow_mut().maps[0][36] = 0x55;
        assert!(k.read().is_err() && k.write("nuphy_keymap_win", &v).is_err());
        f.0.borrow_mut().maps[0].fill(0);
        assert!(k.write("nuphy_keymap_win", &v).is_err() && f.0.borrow().writes == 0);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut driver(&fake(0)), &[]);
    }
}
