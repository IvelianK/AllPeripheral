// SPDX-FileCopyrightText: 2016-2018 Thomas Hindoe Paaboel Andersen
// SPDX-FileCopyrightText: 2020-2021 B Horn
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT AND WTFPL
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! SteelSeries Rival, Sensei and Kinzu, four protocol generations. From libratbag and OpenRGB.

use super::{steel_buttons::{self as table, Table}, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    V1(Dpi, Old),
    /// `None`: only the lights.
    V2(Option<&'static Table>),
    V3(bool),
    /// The 700, whose lights are in `lights`, and the 500, without them.
    V3Extra(Option<lights::Variant>),
    V4,
}
use Variant::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Dpi {
    No,
    /// The only values it accepts.
    List(&'static [u16]),
    /// Step, which is also the minimum, and maximum.
    Steps(u16, u16),
    /// TrueMove Core table, up to 7200.
    Core,
}

/// First generation lights.
#[derive(Clone, Copy, PartialEq)]
pub enum Old {
    Dark,
    Rival100,
    Rival300,
    /// A single color, with intensity.
    SenseiRaw,
}

const TWO: [Zone; 2] = [("light_logo", "Logo"), ("light_wheel", "Wheel")];
const EIGHT: [Zone; 8] = [
    ("light_wheel", "Wheel"), ("light_logo", "Logo"), ("light_left_1", "Left, top"), ("light_right_1", "Right, top"), ("light_left_2", "Left, middle"), ("light_right_2", "Right, middle"),
    ("light_left_3", "Left, bottom"), ("light_right_3", "Right, bottom"),
];
const RATES: [u16; 4] = [1000, 500, 250, 125];
const SHORT: usize = 32;
const LONG: usize = 64;

fn zones(v: Variant) -> &'static [Zone] {
    match v {
        V1(_, Old::Rival100 | Old::SenseiRaw) => WHOLE,
        V1(_, Old::Rival300) | V2(_) => &TWO,
        V3(_) | V4 => &EIGHT,
        V1(_, Old::Dark) | V3Extra(_) => &[],
    }
}

fn functions(v: Variant) -> Option<&'static Table> {
    match v {
        V1(_, Old::Rival300) => Some(&table::RIVAL_300),
        V1(_, Old::SenseiRaw) => Some(&table::SENSEI_RAW),
        V2(t) => t,
        V3(true) => Some(&table::RIVAL_600),
        V3Extra(None) => Some(&table::RIVAL_500),
        V4 => Some(&table::RIVAL_650),
        _ => None,
    }
}

fn dpi(v: Variant) -> Dpi {
    match v {
        V1(d, _) => d,
        V2(Some(_)) | V3(true) | V3Extra(_) | V4 => Dpi::Steps(100, 12000),
        _ => Dpi::No,
    }
}

fn send(d: &Dev, data: &[u8], len: usize) -> Result<()> {
    d.port().pause(10);
    d.io.send(data, len)
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let now = match v {
        // The size filters out movement notices.
        V2(Some(_)) => Some(d.io.ask(&[0, 0x92], LONG, 12, |r| r.len() >= SHORT)?),
        V3(true) => Some(d.io.ask(&[0, 0x16], LONG, 1, |r| r.len() >= SHORT)?),
        _ => None,
    };
    let mut s = Vec::new();
    if dpi(v) != Dpi::No {
        s.push(rate(&RATES));
    }
    if let Some(r) = &now {
        s.push(info("dpi_stage", "Active DPI stage", r[matches!(v, V2(_)) as usize].to_string()));
    }
    for i in 0..2 {
        match dpi(v) {
            Dpi::No => {}
            Dpi::List(l) => s.push(unread(DPI[i], STAGES, &format!("Stage {}", i + 1), Kind::Choice { options: l.iter().map(|n| opt(*n, n.to_string())).collect() }, "")),
            Dpi::Core => s.push(stage(i, 200, 7200, 100)),
            Dpi::Steps(step, max) => {
                let s2 = stage(i, step, max, step);
                s.push(match &now {
                    Some(r) if matches!(v, V2(_)) => known(s2, (r[2 + 2 * i] as u16 + 1) * 100),
                    _ => s2,
                });
            }
        }
    }
    s.extend(functions(v).map(|t| t.setting(None)));
    let effects: &[EffectOpt] = match v {
        V1(_, Old::SenseiRaw) => &[fx("static", "Static", 0, false, false), fx("breathing", "Breathing", 0, true, false)],
        V1(..) => &[STATIC, BREATHING],
        V4 => &[STATIC],
        _ => &[OFF, STATIC, BREATHING, SPECTRUM],
    };
    s.extend(light_settings(zones(v), effects, false));
    if matches!(v, V1(_, Old::SenseiRaw)) {
        s.push(unread("brightness", LIGHT, "Brightness", Kind::Choice { options: vec![opt(1, "Off"), opt(2, "Low"), opt(3, "Medium"), opt(4, "High")] }, ""));
    }
    if let V3Extra(Some(l)) = v {
        s.extend(lights::read(l));
    }
    if v == V4 {
        s.push(aerox::charge(d));
    }
    Ok(s)
}

/// Colors the light goes through: the initial one and, for each step, color and duration in 1/255 of the cycle.
fn cycle(i: &Input) -> (u16, Vec<[u8; 4]>) {
    let [r, g, b] = i.color;
    match i.effect {
        "breathing" => (pace(i, [10000, 5000, 2500]), vec![[0; 4], [r, g, b, 0x7f], [0, 0, 0, 0x7f]]),
        "spectrum" => (pace(i, [20000, 10000, 5000]), vec![[0xff, 0, 0, 0], [0, 0xff, 0, 0x55], [0, 0, 0xff, 0x55], [0xff, 0, 0, 0x55]]),
        "off" => (5000, vec![[0; 4]]),
        _ => (5000, vec![[r, g, b, 0]]),
    }
}

/// Generations 2 and 3 carry the same data in different places.
fn cycle_message(id: u8, zone: u8, i: &Input, [time, once, count, first]: [usize; 4]) -> Vec<u8> {
    let (ms, points) = cycle(i);
    let mut m = vec![0; 63];
    (m[0], m[2]) = (id, zone);
    m[time..time + 2].copy_from_slice(&ms.to_le_bytes());
    m[once] = (points.len() == 1) as u8;
    m[count] = points.len() as u8;
    m[first..first + 3].copy_from_slice(&points[0][..3]);
    for (p, at) in points.iter().zip((first + 3..).step_by(4)) {
        m[at..at + 4].copy_from_slice(p);
    }
    m
}

fn light(d: &Dev, v: Variant, zone: u8, i: &Input) -> Result<()> {
    let [r, g, b] = i.color;
    let old = if i.effect == "breathing" { pace(i, [2, 3, 4]) } else { 1 };
    match v {
        V1(_, Old::Rival100) => {
            send(d, &[0, 7, 0, old], SHORT)?;
            send(d, &[0, 5, 0, r, g, b], SHORT)
        }
        V1(_, Old::SenseiRaw) => send(d, &[0, 7, zone + 1, old], SHORT),
        V1(..) => {
            send(d, &[0, 7, zone + 1, old], SHORT)?;
            send(d, &[0, 8, zone + 1, r, g, b], SHORT)
        }
        V3(_) | V3Extra(_) => {
            let mut m = cycle_message(5, zone, i, [8, 24, 29, 30]);
            m[7] = zone;
            d.port().pause(10);
            // The report has no number, and Windows checks it.
            d.set(&[&[0], &m[..]].concat(), 64)
        }
        V4 => {
            let mut m = [0; 61];
            for (at, x) in [(1, 3), (5, 0x30), (7, 0x10), (8, 0x27), (0x17, 1), (0x1f, 4), (0x23, 0xff), (0x28, 0xff), (0x2a, 0x54), (0x2d, 0xff), (0x2e, 0x54), (0x32, 0x56)] {
                m[at] = x;
            }
            m[0x20..0x23].copy_from_slice(&i.color);
            m[0x2f..0x32].copy_from_slice(&i.color);
            for m in [&m[..], &[0, 3, 0, 0x30, 0, 0x2c], &[0, 5, 0, 0x10 + zone, 0xff, 0, 0, 0, 0, 0x5c], &[0, 0x1c, 0, 0x55, 0, 0x46]] {
                send(d, m, 61)?;
            }
            Ok(())
        }
        V2(_) => {
            let mut m = vec![0];
            m.extend(cycle_message(0x5b, zone, i, [3, 19, 27, 28]));
            send(d, &m, LONG)
        }
    }
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    if let (V3Extra(Some(l)), false) = (v, id == "rate" || place(&DPI, id).is_some()) {
        return lights::write(d, l, id, i);
    }
    if let Some(at) = place(&DPI, id) {
        let slot = at as u8 + 1;
        let n = match dpi(v) {
            Dpi::Core => aerox::CORE[(i.n / 100).clamp(2, 72) as usize - 2],
            // The first generation counts from 1.
            Dpi::Steps(step, _) => (i.n / step - !matches!(v, V1(..)) as u16) as u8,
            // From highest to lowest, starting at 1.
            Dpi::List(l) => match l.iter().position(|n| *n == i.n) {
                Some(p) => (l.len() - p) as u8,
                None => return invalid("unknown DPI"),
            },
            Dpi::No => return invalid("unknown setting"),
        };
        match v {
            V1(..) => send(d, &[0, 3, slot, n], SHORT)?,
            V2(_) => send(d, &[0, 0x53, 0, slot, n, 0, 0, 0x42], LONG)?,
            V3(_) | V3Extra(_) => send(d, &[0, 3, 0, slot, n, 0, 0x42], LONG)?,
            V4 => send(d, &[0, 0x15, slot, n], LONG)?,
        }
    } else if id == "rate" {
        let n = RATES.iter().position(|r| *r == i.n).unwrap_or(0) as u8 + 1;
        match v {
            V1(..) => send(d, &[0, 4, 0, n], SHORT)?,
            V2(_) => send(d, &[0, 0x54, 0, n], LONG)?,
            V3(_) | V3Extra(_) => send(d, &[0, 4, 0, n], LONG)?,
            V4 => send(d, &[0, 0x17, n], SHORT)?,
        }
    } else if id == "brightness" {
        send(d, &[0, 5, 1, i.n as u8], SHORT)?;
    } else if let (BUTTONS, Some(t)) = (id, functions(v)) {
        for r in t.reports(i)? {
            let r = [&[0], &r[..]].concat();
            d.port().pause(10);
            match v {
                V3(_) | V3Extra(_) => d.set(&r, r.len())?,
                V1(..) => d.io.send(&r, SHORT)?,
                _ => d.io.send(&r, LONG)?,
            }
        }
    } else if let Some(zone) = zones(v).iter().position(|z| z.0 == id) {
        light(d, v, zone as u8, i)?;
        if v == V4 {
            // That command already applies the color.
            return Ok(());
        }
    } else {
        return invalid("unknown setting");
    }
    d.port().pause(20);
    match v {
        V1(..) => d.io.send(&[0, 9], SHORT),
        V2(_) => d.io.send(&[0, 0x59], LONG),
        _ => d.io.send(&[0, 9], LONG),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Test, ok, val};

    #[test]
    fn first_generation() {
        const LIST: Dpi = Dpi::List(&[250, 500, 1000, 4000]);
        let t = Test::new(Proto::SteelSeries(V1(LIST, Old::Rival100)), []);
        ok(&t, "dpi_1", json!(250), &[(&[0, 3, 1, 4], 32), (&[0, 9], 32)]);
        ok(&t, "dpi_2", json!(4000), &[(&[0, 3, 2, 1], 32), (&[0, 9], 32)]);
        ok(&t, "rate", json!(125), &[(&[0, 4, 0, 4], 32), (&[0, 9], 32)]);
        ok(&t, "light", json!({"effect": "breathing", "colors": ["#010203"], "speed": 3}), &[(&[0, 7, 0, 4], 32), (&[0, 5, 0, 1, 2, 3], 32), (&[0, 9], 32)]);
        let t = Test::new(Proto::SteelSeries(V1(Dpi::Steps(50, 6500), Old::Rival300)), []);
        // rivalcfg: 0x01 is 50 DPI, 0x82 is 6500.
        ok(&t, "dpi_1", json!(50), &[(&[0, 3, 1, 1], 32), (&[0, 9], 32)]);
        ok(&t, "dpi_1", json!(6500), &[(&[0, 3, 1, 130], 32), (&[0, 9], 32)]);
        ok(&t, "light_wheel", json!({"effect": "static", "colors": ["#010203"]}), &[(&[0, 7, 2, 1], 32), (&[0, 8, 2, 1, 2, 3], 32), (&[0, 9], 32)]);
        let t = Test::new(Proto::SteelSeries(V1(Dpi::Steps(90, 5670), Old::SenseiRaw)), []);
        ok(&t, "dpi_1", json!(5670), &[(&[0, 3, 1, 63], 32), (&[0, 9], 32)]);
        ok(&t, "brightness", json!(4), &[(&[0, 5, 1, 4], 32), (&[0, 9], 32)]);
    }

    #[test]
    fn all_that_is_offered() {
        for m in MODELS.iter().filter(|m| matches!(m.proto, Proto::SteelSeries(_))) {
            crate::fuzz::contract(crate::mice::tests::Sim::new((), |_, _| vec![vec![1; 64]]).mouse(m.proto).driver(), &["dpi_1", "dpi_2", "dpi_3", "dpi_4", "dpi_5", "dpi_stage"]); // It keeps nothing.
        }
    }

    #[test]
    fn second_and_later() {
        let mut r = vec![0x92, 2, 7, 0, 15];
        r.resize(64, 0);
        let t = Test::new(Proto::SteelSeries(V2(Some(&table::SENSEI))), [&r]);
        assert_eq!((val(&t, "dpi_1"), val(&t, "dpi_2"), val(&t, "dpi_stage")), (json!(800), json!(1600), json!("2")));
        ok(&t, "dpi_2", json!(12000), &[(&[0, 0x53, 0, 2, 119, 0, 0, 0x42], 64), (&[0, 0x59], 64)]);
        let mut m = vec![0, 0x5b, 0, 1, 0x88, 0x13];
        m.resize(20, 0);
        m.push(1);
        m.resize(28, 0);
        m.extend([1, 1, 2, 3, 1, 2, 3]);
        ok(&t, "light_wheel", json!({"effect": "static", "colors": ["#010203"]}), &[(&m, 64), (&[0, 0x59], 64)]);
        let mut m = vec![0, 0x5b, 0, 0, 0xc4, 9];
        m.resize(28, 0);
        m.extend([3, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 0x7f, 0, 0, 0, 0x7f]);
        ok(&t, "light_logo", json!({"effect": "breathing", "colors": ["#010203"], "speed": 3}), &[(&m, 64), (&[0, 0x59], 64)]);

        let t = Test::new(Proto::SteelSeries(V3(true)), [&[1; 64]]);
        ok(&t, "dpi_1", json!(100), &[(&[0, 3, 0, 1, 0, 0, 0x42], 64), (&[0, 9], 64)]);
        let mut m = vec![0, 5, 0, 7, 0, 0, 0, 0, 7, 0x88, 0x13];
        m.resize(25, 0);
        m.push(1);
        m.resize(30, 0);
        m.extend([1, 1, 2, 3, 1, 2, 3]);
        ok(&t, "light_right_3", json!({"effect": "static", "colors": ["#010203"]}), &[(&m, 64), (&[0, 9], 64)]);

        ok(&t, "rate", json!(125), &[(&[0, 4, 0, 4], 64), (&[0, 9], 64)]);
        let t = Test::new(Proto::SteelSeries(V2(Some(&table::SENSEI))), [&[1; 64]]);
        ok(&t, "rate", json!(500), &[(&[0, 0x54, 0, 2], 64), (&[0, 0x59], 64)]);
        let t = Test::new(Proto::SteelSeries(V1(Dpi::Core, Old::Rival100)), []);
        ok(&t, "dpi_2", json!(7200), &[(&[0, 3, 2, 167], 32), (&[0, 9], 32)]);
        let t = Test::new(Proto::SteelSeries(V3Extra(Some(lights::Variant::Rival700))), []);
        ok(&t, "dpi_1", json!(200), &[(&[0, 3, 0, 1, 1, 0, 0x42], 64), (&[0, 9], 64)]);

        let t = Test::new(Proto::SteelSeries(V4), []);
        ok(&t, "dpi_2", json!(1600), &[(&[0, 0x15, 2, 15], 64), (&[0, 9], 64)]);
        ok(&t, "rate", json!(500), &[(&[0, 0x17, 2], 32), (&[0, 9], 64)]);
    }
}
