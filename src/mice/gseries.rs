// SPDX-FileCopyrightText: 2016-2018 Thomas Hindoe Paaboel Andersen
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Logitech G300, G300s and G600, older than HID++. Each profile is one report that is read and written back whole.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    G300,
    G600,
}
use Variant::*;

const PROFILES: u8 = 3;
const LEFT: u32 = 0x0001_0000;
/// Keys have no code: only modifiers and key.
const COMBO: &str = "0000";
const G300_ACTIONS: [Act; 16] = [
    (LEFT, "Left click"), (0x0002_0000, "Right click"), (0x0003_0000, "Middle click"), (0x0004_0000, "Back"), (0x0005_0000, "Forward"), (0x0006_0000, "Button 6"), (0x0007_0000, "Button 7"), (0x0008_0000, "Button 8"),
    (0x0009_0000, "Button 9"), (0x000a_0000, "DPI up"), (0x000b_0000, "DPI down"), (0x000c_0000, "Cycle DPI"), (0x000d_0000, "Cycle profile"), (0x000e_0000, "DPI shift"), (0x000f_0000, "Default DPI"), (0, "Disabled"),
];
const G600_ACTIONS: [Act; 12] = [
    (LEFT, "Left click"), (0x0002_0000, "Right click"), (0x0003_0000, "Middle click"), (0x0004_0000, "Back"), (0x0005_0000, "Forward"), (0x0011_0000, "DPI up"), (0x0012_0000, "DPI down"), (0x0013_0000, "Cycle DPI"),
    (0x0014_0000, "Cycle profile"), (0x0015_0000, "DPI shift"), (0x0017_0000, "G-Shift"), (0, "Disabled"),
];

const G300_SLOTS: [&str; 9] = ["Left", "Right", "Wheel", "Left rear", "Left front", "Right rear", "Right front", NAMES[7], NAMES[8]];
const G600_SLOTS: [&str; 20] = [
    "Left", "Right", "Wheel", "Scroll left", "Scroll right", "G-Shift button", NAMES[6], NAMES[7], "Side 1", "Side 2", "Side 3", "Side 4", "Side 5", "Side 6", "Side 7", "Side 8", "Side 9", "Side 10", "Side 11", "Side 12",
];

/// Where each thing lives in a profile report.
struct Map {
    len: usize,
    rate: usize,
    /// In code order.
    hz: &'static [u16],
    dpi: usize,
    unit: u16,
    max: u16,
    keys: usize,
    /// Start of each layer's buttons.
    layers: &'static [(usize, &'static str)],
    actions: &'static [Act],
    effects: &'static [EffectOpt],
}

fn map(v: Variant) -> Map {
    match v {
        G300 => Map { len: 35, rate: 2, hz: &[1000, 125, 250, 500], dpi: 3, unit: 250, max: 2500, keys: 9, layers: &[(8, "Normal")], actions: &G300_ACTIONS, effects: &[OFF, STATIC] },
        G600 => Map { len: 154, rate: 11, hz: &[1000, 500, 333, 250, 200, 166, 142, 125], dpi: 14, unit: 50, max: 8200, keys: 20, layers: &[(31, "Normal"), (94, "With G-Shift")], actions: &G600_ACTIONS, effects: &[OFF, STATIC, BREATHING, SPECTRUM] },
    }
}

/// Active profile and stage, from 0.
fn active(d: &Dev, v: Variant) -> Result<(u8, u8)> {
    let b = d.get(0xf0, 4, 4)?;
    let now = (b[1] >> 4, b[1] >> 1 & if v == G300 { 7 } else { 3 });
    if now.0 < PROFILES && now.1 < 4 { Ok(now) } else { rejected("unknown profile") }
}

fn activate(d: &Dev, bits: u8) -> Result<()> {
    d.set(&[0xf0, bits], 4)
}

fn block(d: &Dev, m: &Map, profile: u8) -> Result<Vec<u8>> {
    let b = d.get(0xf3 + profile, m.len, m.len)?;
    if b[0] == 0xf3 + profile && b[m.layers[0].0..].iter().any(|x| *x != 0) { Ok(b) } else { rejected("the profile does not have the expected format") }
}

fn codes(m: &Map, b: &[u8]) -> Vec<Vec<u32>> {
    m.layers.iter().map(|(at, _)| b[*at..].as_chunks::<3>().0.iter().take(m.keys).map(|k| u32::from_be_bytes([0, k[0], k[1], k[2]])).collect()).collect()
}

fn light(v: Variant, b: &[u8]) -> Value {
    let hex = |c: [u8; 3]| json!([format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])]);
    match v {
        G300 if b[1] & 7 == 0 => json!({"effect": "off", "colors": []}),
        G300 => json!({"effect": "static", "colors": hex([0, 1, 2].map(|i| if b[1] >> i & 1 != 0 { 255 } else { 0 }))}),
        G600 if b[4] == 2 => json!({"effect": "spectrum", "colors": []}),
        G600 if b[4] == 0 && b[1..4] == [0; 3] => json!({"effect": "off", "colors": []}),
        G600 => json!({"effect": if b[4] == 1 { "breathing" } else { "static" }, "colors": hex([b[1], b[2], b[3]])}),
    }
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let m = map(v);
    let (p, now) = active(d, v)?;
    let b = block(d, &m, p)?;
    // The G600 accepts any divisor of 1000; only those that round-trip exactly are offered.
    let hz = [125, 250, 500, 1000];
    let mut s = vec![profile(PROFILES, p + 1), match m.hz.get(b[m.rate] as usize) {
        Some(h) => known(rate(&hz), *h),
        None => rate(&hz),
    }];
    s.push(known(nth("dpi_stage", STAGES, "Active stage", 4), now + 1));
    s.extend((0..4).map(|i| known(stage(i, if v == G300 { 250 } else { 200 }, m.max, m.unit), (if v == G300 { b[m.dpi + i] & 0x7f } else { b[m.dpi + i] }) as u16 * m.unit)));
    s.push(with(effect("light", "Effect", m.effects), light(v, &b)));
    let mut o = actions(m.actions);
    o.extend(key_actions(0));
    let layers: Vec<_> = m.layers.iter().map(|l| l.1).collect();
    s.push(buttons(if v == G300 { &G300_SLOTS } else { &G600_SLOTS }, o, &layers, COMBO, &codes(&m, &b)));
    Ok(s)
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let m = map(v);
    let (p, now) = active(d, v)?;
    let n = i.n as u8;
    match id {
        "dpi_stage" => return activate(d, 0x40 | (n - 1) << 1),
        "profile" => {
            activate(d, 0x80 | (n - 1) << 4)?;
            // The G300 switches to the profile's default stage by itself.
            return if v == G600 { activate(d, 0x40 | (block(d, &m, n - 1)?[13].clamp(1, 4) - 1) << 1) } else { Ok(()) };
        }
        _ => {}
    }
    let mut b = block(d, &m, p)?;
    match id {
        "rate" => b[m.rate] = m.hz.iter().position(|h| *h == i.n).unwrap_or(0) as u8,
        "light" => {
            let c = if i.effect == "off" { [0; 3] } else { i.color };
            if v == G300 {
                b[1] = b[1] & !7 | (0..3).map(|k| (c[k] > 127) as u8 * (1 << k)).sum::<u8>();
            } else {
                if i.effect != "spectrum" {
                    b[1..4].copy_from_slice(&c);
                }
                b[4] = match i.effect {
                    "breathing" => 1,
                    "spectrum" => 2,
                    _ => 0,
                };
                if b[4] != 0 {
                    b[5] = pace(i, [15, 8, 3]);
                }
            }
        }
        BUTTONS => {
            remap(&mut codes(&m, &b), i, LEFT)?;
            for (layer, at, code) in &i.buttons {
                b[m.layers[*layer].0 + 3 * at..][..3].copy_from_slice(&code.to_be_bytes()[1..]);
            }
        }
        _ => match place(&DPI, id).filter(|at| *at < 4) {
            Some(at) if v == G300 => b[m.dpi + at] = b[m.dpi + at] & 0x80 | (i.n / m.unit) as u8,
            Some(at) => b[m.dpi + at] = (i.n / m.unit) as u8,
            None => return invalid("unknown setting"),
        },
    }
    d.set(&b, m.len)?;
    activate(d, 0x40 | now << 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    #[derive(Clone)]
    struct Old {
        now: u8,
        blocks: [Vec<u8>; 3],
    }

    fn answer(m: &mut Old, b: &[u8]) -> Vec<Vec<u8>> {
        match b {
            [0xf0, x, 0, 0] if x & 0x80 != 0 => m.now = m.now & 0x0f | (x & 0x70),
            [0xf0, x, 0, 0] if x & 0x40 != 0 => m.now = m.now & 0xf1 | (x & 0x0e),
            [id @ 0xf3..=0xf5, ..] if b.len() == m.blocks[0].len() => m.blocks[(id - 0xf3) as usize] = b.to_vec(),
            _ => panic!("{b:02x?}"),
        }
        vec![]
    }

    /// Reads here are not preceded by any command: the answer depends on the report number.
    #[derive(Clone)]
    struct Direct(Sim<Old>);
    impl Port for Direct {
        fn write(&self, b: &[u8]) -> Result<()> {
            self.0.write(b)
        }
        fn feature(&self, b: &[u8]) -> Result<()> {
            self.0.feature(b)
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            let mut n = 0;
            self.0.edit(|m| {
                let r = if buf[0] == 0xf0 { vec![0xf0, m.now, 0, 0] } else { m.blocks[(buf[0] - 0xf3) as usize].clone() };
                n = r.len().min(buf.len());
                buf[..n].copy_from_slice(&r[..n]);
            });
            Ok(n)
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            Ok(0)
        }
        fn input(&self, _: &mut [u8]) -> Result<usize> {
            Ok(0)
        }
        fn pause(&self, _: u64) {}
    }

    fn mouse(v: Variant) -> SimMouse<Old> {
        let blocks = [0xf3, 0xf4, 0xf5].map(|id| {
            let mut b = vec![0x55; map(v).len];
            b[0] = id;
            if v == G300 {
                b[1..8].copy_from_slice(&[0xf9, 0, 2, 0x84, 6, 10, 0x33]);
                for i in 0..9 { b[8 + 3 * i..11 + 3 * i].copy_from_slice(&[i as u8 + 1, 0, 0]); }
            } else {
                b[1..6].copy_from_slice(&[1, 2, 3, 0, 4]);
                b[11..18].copy_from_slice(&[0, 4, 2, 8, 24, 164, 0]);
                for i in 0..20 {
                    b[31 + 3 * i..34 + 3 * i].copy_from_slice(&if i < 5 { [i as u8 + 1, 0, 0] } else { [0, 0, i as u8 + 0x19] });
                    b[94 + 3 * i..97 + 3 * i].copy_from_slice(&[0, 1, i as u8 + 4]);
                }
            }
            b
        });
        let sim = Sim::new(Old { now: 0x02, blocks }, answer);
        let port = Direct(sim.clone());
        sim.mouse_at(Proto::GSeries(v), Dev::new(Io::new(Box::new(port), None), vec![0xf0]))
    }

    #[test]
    fn g300() {
        let mut m = mouse(G300);
        for (id, v) in [("profile", json!(1)), ("dpi_stage", json!(2)), ("dpi_2", json!(1000)), ("rate", json!(1000)), ("light", json!({"effect": "static", "colors": ["#ff0000"]}))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        let s = m.set("dpi_2", json!(2500)).unwrap();
        // The default stage mark and unknown data stay the same.
        assert_eq!((&s[0][..12], &s[1][..]), (&[0xf3, 0xf9, 0, 2, 0x8a, 6, 10, 0x33, 1, 0, 0, 2][..], &[0xf0, 0x42, 0, 0][..]));
        assert_eq!(m.set("light", json!({"effect": "static", "colors": ["#00ff80"]})).unwrap()[0][1], 0xfe);
        assert_eq!(m.set("rate", json!(125)).unwrap()[0][2], 1);
        assert_eq!(m.set("profile", json!(3)).unwrap(), [[0xf0, 0xa0, 0, 0]]);
        assert_eq!(m.set(BUTTONS, json!({"9": {"n": "00000104"}})).unwrap()[0][32..], [0, 1, 4]);
        m.round(&["light"]);
    }

    #[test]
    fn g600() {
        let mut m = mouse(G600);
        for (id, v) in [("dpi_3", json!(8200)), ("dpi_4", Value::Null), ("light", json!({"effect": "static", "colors": ["#010203"]}))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!(m.val(BUTTONS)["6"], json!({"n": "0000001e", "f": "00000109"}));
        let s = m.set(BUTTONS, json!({"20": {"f": "00170000"}})).unwrap();
        assert_eq!((s[0].len(), &s[0][91..97], &s[0][151..]), (154, &[0x55, 0x55, 0x55, 0, 1, 4][..], &[0x17, 0, 0][..]));
        assert_eq!(m.set("light", json!({"effect": "breathing", "colors": ["#0a0b0c"], "speed": 3})).unwrap()[0][..7], [0xf3, 10, 11, 12, 1, 3, 0x55]);
        assert_eq!(m.set("rate", json!(125)).unwrap()[0][11], 7);
        assert_eq!(m.set("profile", json!(2)).unwrap(), [[0xf0, 0x90, 0, 0], [0xf0, 0x42, 0, 0]]);
        assert!(m.set(BUTTONS, json!({"1": {"n": "00000000"}})).is_err());
        m.round(&["light"]);
        m.sim.edit(|m| m.now = 0x30);
        assert!(m.fails());
    }
}
