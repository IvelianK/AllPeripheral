// SPDX-FileCopyrightText: 2026 0n113
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins, versions and cherryctl's MIT license: THIRD_PARTY.md.
//! CHERRY MC and Stream mice. From cherryctl.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// In steps of 50, or of 200 from 5000 up.
    Mc31,
    Mc21,
    Mc31New,
    /// Keeps the DPI of its stages to itself: only the one in use can be read.
    Stream,
}
use Variant::*;

const READ: u8 = 5;
const WRITE: u8 = 6;
const BEGIN: u8 = 1;
const END: u8 = 2;
const LIGHTS: u8 = 1;
/// Polling rate, DPI of each stage in one of every two, and stage in use.
const RECORD: u8 = 0x0e;
const STAGE: u8 = 0x16;
const HAPTICS: u8 = 0x17;
const TILT: u8 = 0x26;

const HZ: [u16; 4] = [125, 250, 500, 1000];
const EFFECTS: [EffectOpt; 3] = [SPECTRUM, BREATHING, STATIC];

fn ask(d: &Dev, v: Variant, cmd: u8, at: u8, size: u8, data: &[u8]) -> Result<Vec<u8>> {
    let mark = if data.is_empty() || v == Stream { 0 } else { 0x55 };
    let mut b = [&[4, 0, 0, cmd, size, at, 0, mark], data].concat();
    let sum = b[3..].iter().map(|b| *b as u16).sum::<u16>().to_le_bytes();
    b[1..3].copy_from_slice(&sum);
    d.io.drain(0)?;
    d.io.send(&b, 64)?;
    let r = d.io.receive(1500, |r| r.len() >= 8 + size as usize && r[0] == 4 && r[3..7] == b[3..7])?;
    let refused = if data.is_empty() { r[7] != 0 } else { r[7] == 0xff };
    if refused { rejected("the mouse rejected the command") } else { Ok(r[8..8 + size as usize].to_vec()) }
}

fn put(d: &Dev, v: Variant, at: u8, data: &[u8]) -> Result<()> {
    ask(d, v, WRITE, at, data.len() as u8, data).map(drop)
}

fn dpi(v: Variant, b: u8) -> u16 {
    let b = b as u16;
    match v {
        Mc31 if b < 0x63 => (b + 1) * 50,
        Mc31 => (b - 0x31) * 100,
        _ if b < 0x30 => (b + 2) * 100,
        _ => (b - 0x17) * 200,
    }
}

fn byte(v: Variant, dpi: u16) -> u8 {
    let b = match (v, dpi) {
        (Mc31, ..5000) => dpi / 50 - 1,
        (Mc31, _) => dpi / 100 + 0x31,
        (_, ..5000) => dpi / 100 - 2,
        _ => dpi / 200 + 0x17,
    };
    b as u8
}

pub(super) fn fit(v: Variant, n: u16) -> u16 {
    if v == Mc31New && n >= 5000 { n / 200 * 200 } else { n }
}

fn record(d: &Dev, v: Variant) -> Result<Vec<u8>> {
    let b = ask(d, v, READ, RECORD, 10, &[])?;
    let known = b[0] < 4 && b[9] < 4 && [b[2], b[4], b[6], b[8]] == [0; 4];
    if known { Ok(b) } else { rejected("unknown response") }
}

fn lights(d: &Dev, v: Variant) -> Result<Vec<u8>> {
    let b = ask(d, v, READ, LIGHTS, 8, &[])?;
    if b[1] <= 4 && b[2] <= 4 { Ok(b) } else { rejected("unknown response") }
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    if v == Stream {
        let b = ask(d, v, READ, STAGE, 2, &[])?;
        let tilt = ask(d, v, READ, TILT, 1, &[])?[0];
        if b[0] > 3 || b[1] > 3 || tilt > 1 {
            return rejected("unknown response");
        }
        return Ok(vec![
            with(nth("dpi_stage", STAGES, "Active stage", 4), b[0] + 1),
            with(nth("wheel_feel", "Wheel", "Haptic feedback", 4), b[1] + 1),
            with(unread("wheel_tilt", "Wheel", "Horizontal scroll", Kind::Toggle, ""), tilt == 1),
        ]);
    }
    let (r, l) = (record(d, v)?, lights(d, v)?);
    let (min, max, step) = match v {
        Mc31 => (50, 5000, 50),
        Mc21 => (200, 5000, 100),
        _ => (200, 8000, 100),
    };
    let mut s = vec![known(rate(&HZ), HZ[r[0] as usize]), with(nth("dpi_stage", STAGES, "Active stage", 4), r[9] + 1)];
    s.extend((0..4).map(|i| known(stage(i, min, max, step), dpi(v, r[1 + 2 * i]))));
    let light = effect("light", "Effect", &EFFECTS);
    s.push(match EFFECTS.get(l[0] as usize) {
        // Breathing in many colors is not offered.
        Some(e) if e.colors == 0 || l[4] == 0 => {
            let colors: Vec<_> = l[5..].chunks(3).take(e.colors as usize).map(hex).collect();
            let speed = match l[2] {
                0 | 1 => 3,
                2 => 2,
                _ => 1,
            };
            with(light, json!({ "effect": e.value, "colors": colors, "speed": speed, "direction": 1 }))
        }
        _ => light,
    });
    s.push(with(brightness(4), l[1]));
    Ok(s)
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    if v == Stream {
        return match id {
            "dpi_stage" => put(d, v, STAGE, &[n - 1]),
            "wheel_feel" => put(d, v, HAPTICS, &[n - 1]),
            "wheel_tilt" => put(d, v, TILT, &[n]),
            _ => invalid("unknown setting"),
        };
    }
    if matches!(id, "light" | "brightness") {
        let mut l = lights(d, v)?;
        if id == "brightness" {
            l[1] = n;
        } else {
            let Some(at) = EFFECTS.iter().position(|e| e.value == i.effect) else { return invalid("unknown effect") };
            let e = &EFFECTS[at];
            (l[0], l[4]) = (at as u8, (e.colors == 0) as u8);
            if e.speed {
                l[2] = pace(i, [4, 2, 0]);
            }
            if e.colors > 0 {
                l[5..].copy_from_slice(&i.color);
            }
        }
        ask(d, v, BEGIN, 0, 0, &[])?;
        let sent = put(d, v, LIGHTS, &l);
        let ended = ask(d, v, END, 0, 0, &[]).map(drop);
        return sent.and(ended);
    }
    let mut r = record(d, v)?;
    match (id, place(&DPI[..4], id)) {
        (_, Some(at)) => r[1 + 2 * at] = byte(v, i.n),
        ("rate", _) => r[0] = HZ.iter().position(|h| *h == i.n).unwrap_or(3) as u8,
        ("dpi_stage", _) => r[9] = n - 1,
        _ => return invalid("unknown setting"),
    }
    put(d, v, RECORD, &r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    fn answer(m: &mut [u8], b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!((b.len(), b[0], u16::from_le_bytes([b[1], b[2]])), (64, 4, b[3..].iter().map(|b| *b as u16).sum()));
        let (at, size) = (b[5] as usize, b[4] as usize);
        let mut r = b.to_vec();
        match b[3] {
            READ => r[8..8 + size].copy_from_slice(&m[at..at + size]),
            WRITE => m[at..at + size].copy_from_slice(&b[8..8 + size]),
            BEGIN | END => {}
            c => panic!("command {c:02x}"),
        }
        // It moves meanwhile.
        vec![vec![1, 0, 5, 5, 0, 0, 0, 0, 0], r]
    }

    fn mouse(v: Variant) -> SimMouse<Vec<u8>> {
        let mut m = vec![0; 64];
        if v == Stream {
            (m[0x16], m[0x17], m[0x26]) = (0, 3, 1);
        } else {
            m[1..9].copy_from_slice(&[2, 4, 2, 0, 0, 0xff, 0x80, 1]);
            m[0x0e..0x18].copy_from_slice(&[3, 6, 0, 14, 0, 22, 0, 30, 0, 1]);
        }
        Sim::new(m, |m: &mut Vec<u8>, b: &[u8]| answer(m, b)).mouse(Proto::Cherry(v))
    }

    #[test]
    fn cherry() {
        for v in [Mc31, Mc21, Mc31New, Stream] {
            mouse(v).round(&["light"]);
        }
        let mut m = mouse(Mc21);
        for (id, v) in [("rate", json!(1000)), ("dpi_stage", json!(2)), ("dpi_1", json!(800)), ("dpi_4", json!(3200)), ("brightness", json!(4)), ("light", json!({ "effect": "static", "colors": ["#ff8001"], "speed": 2, "direction": 1 }))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        let writes = |s: Vec<Vec<u8>>| s.into_iter().filter(|b| b[3] != READ).map(|b| b[3..18].to_vec()).collect::<Vec<_>>();
        assert_eq!(writes(m.set("dpi_2", json!(5000)).unwrap()), [[6, 10, 0x0e, 0, 0x55, 3, 6, 0, 0x30, 0, 22, 0, 30, 0, 1]]);
        let s = writes(m.set("light", json!({ "effect": "breathing", "colors": ["#010203"], "speed": 3, "direction": 1 })).unwrap());
        assert_eq!(s, [[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], [6, 8, 1, 0, 0x55, 1, 4, 0, 0, 0, 1, 2, 3, 0, 0], [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]]);
        // The question and the answer of the source.
        let mut m = mouse(Stream);
        assert_eq!((m.val("dpi_stage"), m.val("wheel_feel"), m.val("wheel_tilt")), (json!(1), json!(4), json!(true)));
        assert_eq!(m.set("dpi_stage", json!(4)).unwrap()[0][..9], [4, 0x20, 0, 6, 1, 0x16, 0, 0, 3]);
        m.sim.edit(|m| m[0x16] = 9);
        assert!(m.fails());
    }

    #[test]
    fn every_dpi() {
        for (v, all) in [(Mc31, 50..=5000), (Mc21, 200..=5000), (Mc31New, 200..=8000)] {
            for n in all.step_by(if v == Mc31 { 50 } else { 100 }) {
                assert_eq!(dpi(v, byte(v, n)), fit(v, n), "{n}");
            }
        }
        assert_eq!([byte(Mc31, 50), byte(Mc31, 5000), byte(Mc21, 200), byte(Mc31New, 4900), byte(Mc31New, 8000)], [0, 99, 0, 47, 63]);
    }
}
