// SPDX-FileCopyrightText: 2022 Cooper Knaak
// SPDX-FileCopyrightText: 2026 QuickMythril
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Lights of the EVGA X12 and X20, stored in the mouse. From OpenRGB (GPL-2.0-or-later).

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    X12,
    /// Whether it goes through the receiver.
    X20(bool),
}
use Variant::*;

const ZONES: [Zone; 3] = [("light_front", "Front"), ("light_wheel", "Wheel"), ("light_logo", "Logo")];
const CYCLE: [[u8; 3]; 7] = [[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255], [255, 255, 255]];
const EFFECTS: [(EffectOpt, u8); 4] = [(STATIC, 1), (fx("breathing", "Breathing", 2, true, false), 2), (SPECTRUM, 3), (fx("pulse", "Pulse", 2, true, false), 4)];
const SPEEDS: [u8; 3] = [0, 50, 100];

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    match v {
        X12 => x12_read(d),
        X20(air) => {
            let mut s = Vec::new();
            let mut bright = 0;
            for (led, (id, label)) in ZONES.iter().enumerate() {
                let b = state(d, air, led as u8)?;
                bright = b[10];
                let now = match EFFECTS.iter().find(|e| e.1 == b[9]) {
                    Some((e, _)) if e.colors <= b[14] => {
                        let mut v = json!({"effect": e.value, "colors": b[15..].chunks(3).take(e.colors as usize).map(hex).collect::<Vec<_>>()});
                        if e.speed {
                            v["speed"] = json!(match b[11] {
                                0..=24 => 1,
                                25..=74 => 2,
                                _ => 3,
                            });
                        }
                        v
                    }
                    _ => Value::Null,
                };
                s.push(known(effect(id, label, &EFFECTS.map(|e| e.0)), now));
            }
            s.push(known(brightness(100), bright));
            Ok(s)
        }
    }
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let zone = ZONES.iter().position(|z| z.0 == id);
    match (v, zone) {
        (X12, _) => x12_write(d, zone, id, i),
        (X20(air), Some(led)) => {
            let Some((e, mode)) = EFFECTS.iter().find(|e| e.0.value == i.effect) else { return invalid("unknown effect") };
            let mut b = state(d, air, led as u8)?;
            b[9] = *mode;
            if e.speed {
                b[11] = pace(i, SPEEDS);
            }
            let colors = match e.colors {
                0 => CYCLE.to_vec(),
                1 => vec![i.color],
                _ => vec![i.color, i.color2],
            };
            b[14] = colors.len() as u8;
            b[15..15 + 3 * colors.len()].copy_from_slice(&colors.concat());
            call(d, air, &[0, 0, 0, 0, 0x1d, 2, 0x81, 1, led as u8, *mode])?;
            paint(d, air, b)
        }
        (X20(air), None) if id == "brightness" => {
            for led in 0..3 {
                let mut b = state(d, air, led)?;
                b[10] = i.n as u8;
                paint(d, air, b)?;
            }
            Ok(())
        }
        _ => invalid("unknown setting"),
    }
}

/// Without waiting for its answer the next command is lost.
fn call(d: &Dev, air: bool, data: &[u8]) -> Result<Vec<u8>> {
    d.set(data, 65)?;
    for _ in 0..100 {
        if air {
            d.port().pause(10);
        }
        let b = d.get(0, 65, 65)?;
        match b[1] {
            0xa0 => {}
            0xa4 => return Err(Error::Offline),
            _ => return Ok(b),
        }
    }
    rejected("the mouse is still busy")
}

/// Mode, brightness, speed, how many colors and the colors, from 9.
fn state(d: &Dev, air: bool, led: u8) -> Result<Vec<u8>> {
    let b = call(d, air, &[0, 0, 0, if air { 2 } else { 0 }, 0x1d, 2, 0x80, 2, led])?;
    if b[4..9] != [0x1d, 2, 0x80, 2, led] || b[14] > 7 {
        return rejected("unknown response");
    }
    // It has none while asleep.
    if b[14] == 0 { Err(Error::Offline) } else { Ok(b) }
}

fn paint(d: &Dev, air: bool, state: Vec<u8>) -> Result<()> {
    let mut b = vec![0, 0, 0, if air { 2 } else { 0 }, 0x1d, 2, 0, 2];
    b.extend(&state[8..15 + 3 * state[14] as usize]);
    call(d, air, &b)?;
    if state[9] == 2 {
        // Breathing only starts the second time.
        b[1] = 0xa1;
        call(d, air, &b)?;
    }
    Ok(())
}

/// The X12 drives both sides from the first one, and the second drives nothing.
const SLOTS: [usize; 3] = [0, 2, 3];
const MODES: u8 = 1;
const COLORS: u8 = 2;

fn x12_get(d: &Dev, what: u8) -> Result<Vec<u8>> {
    d.set(&[7, 0xea, 1, what], 40)?;
    for _ in 0..5 {
        d.port().pause(5);
        let b = d.get(7, 40, 40)?;
        if b[1] == 0xea && b[3] == what {
            return Ok(b);
        }
    }
    rejected("unknown response")
}

fn x12_put(d: &Dev, mut b: Vec<u8>, end: usize) -> Result<()> {
    b[2] = 2;
    for _ in 0..3 {
        d.set(&b, 40)?;
        d.port().pause(5);
        if x12_get(d, b[3])?[4..end] == b[4..end] {
            return Ok(());
        }
    }
    rejected("the mouse did not store the change")
}

fn x12_read(d: &Dev) -> Result<Vec<Setting>> {
    let (modes, colors) = (x12_get(d, MODES)?, x12_get(d, COLORS)?);
    let mut s: Vec<Setting> = ZONES
        .iter()
        .zip(SLOTS)
        .map(|((id, label), slot)| {
            let now = match modes[4 + slot] {
                0 => json!({"effect": "off", "colors": []}),
                1 => json!({"effect": "static", "colors": [hex(&colors[5 + 4 * slot..8 + 4 * slot])]}),
                _ => Value::Null,
            };
            known(effect(id, label, &[OFF, STATIC]), now)
        })
        .collect();
    s.push(known(brightness(255), colors[4 + 4 * SLOTS[2]]));
    Ok(s)
}

fn x12_write(d: &Dev, zone: Option<usize>, id: &str, i: &Input) -> Result<()> {
    let mut b = x12_get(d, COLORS)?;
    b[20..24].fill(1);
    match zone {
        Some(zone) => {
            let slot = SLOTS[zone];
            if i.effect == "static" {
                b[5 + 4 * slot..8 + 4 * slot].copy_from_slice(&i.color);
                x12_put(d, b, 20)?;
            }
            let mut m = x12_get(d, MODES)?;
            m[4 + slot] = (i.effect == "static") as u8;
            x12_put(d, m, 8)
        }
        None if id == "brightness" => {
            for slot in SLOTS {
                b[4 + 4 * slot] = i.n as u8;
            }
            x12_put(d, b, 20)
        }
        _ => invalid("unknown setting"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;

    #[test]
    fn x20() {
        #[derive(Clone)]
        struct Mem {
            leds: [Vec<u8>; 3],
            asleep: bool,
        }
        fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
            assert!(b.len() == 65 && b[4..6] == [0x1d, 2]);
            let mut r = b.to_vec();
            let led = b[8] as usize;
            match (b[6], b[7]) {
                (0x80, 2) if m.asleep => r[1] = 0xa4,
                (0x80, 2) => r[9..].copy_from_slice(&m.leds[led][9..]),
                (0x81, 1) => m.leds[led][9] = b[9],
                (0, 2) => m.leds[led] = b.to_vec(),
                c => panic!("{c:x?}"),
            }
            let mut busy = vec![0; 65];
            busy[..8].copy_from_slice(&[0, 0xa0, 0, 2, 0x1d, 2, 0x80, 2]);
            vec![busy, r]
        }
        let led = || padded(&[0, 0, 0, 2, 0x1d, 2, 0, 2, 0, 1, 100, 100, 0, 0, 1, 1, 2, 3], 65);
        let sim = Sim::new(Mem { leds: [led(), led(), led()], asleep: false }, answer);
        let mut m = sim.clone().mouse(Proto::Evga(X20(true)));
        assert_eq!((m.val("light_logo"), m.val("brightness")), (json!({"effect": "static", "colors": ["#010203"]}), json!(100)));
        let sent = m.set("light_logo", json!({"effect": "breathing", "colors": ["#00ff00", "#0000ff"], "speed": 3})).unwrap();
        let look = [2, 2, 100, 100, 0, 0, 2, 0, 255, 0, 0, 0, 255];
        assert_eq!(sent[1], padded(&[0, 0, 0, 0, 0x1d, 2, 0x81, 1, 2, 2], 65));
        assert_eq!(sent[2], padded(&[&[0, 0, 0, 2, 0x1d, 2, 0, 2][..], &look].concat(), 65));
        assert_eq!(sent[3], padded(&[&[0, 0xa1, 0, 2, 0x1d, 2, 0, 2][..], &look].concat(), 65));
        let sent = m.set("light_wheel", json!({"effect": "spectrum", "colors": [], "speed": 2})).unwrap();
        assert_eq!((sent.len(), sent[2][14], &sent[2][15..36]), (3, 7, &CYCLE.concat()[..]));
        m.set("brightness", json!(40)).unwrap();
        m.round(&ZONES.map(|z| z.0));
        sim.edit(|s| s.asleep = true);
        assert!(m.fails());
    }

    #[test]
    fn x12() {
        type Mem = (bool, [Vec<u8>; 2]);
        fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
            assert!(b.len() == 40 && b[..2] == [7, 0xea]);
            let at = b[3] as usize - 1;
            match b[2] {
                1 => return vec![m.1[at].clone()],
                _ if !m.0 => m.1[at] = b.to_vec(),
                _ => {}
            }
            vec![]
        }
        let mem = || [padded(&[7, 0xea, 1, 1, 1, 0, 1, 1], 40), padded(&[7, 0xea, 1, 2, 255, 1, 2, 3, 9, 9, 9, 9, 255, 1, 2, 3, 255, 1, 2, 3], 40)];
        let mut m = Sim::new((false, mem()), answer).mouse(Proto::Evga(X12));
        let sent = m.set("light_wheel", json!({"effect": "static", "colors": ["#040506"]})).unwrap();
        assert_eq!(sent[1], padded(&[7, 0xea, 2, 2, 255, 1, 2, 3, 9, 9, 9, 9, 255, 4, 5, 6, 255, 1, 2, 3, 1, 1, 1, 1], 40));
        let sent = m.set("light_logo", json!({"effect": "off", "colors": []})).unwrap();
        assert_eq!(sent[2], padded(&[7, 0xea, 2, 1, 1, 0, 1, 0], 40));
        m.set("brightness", json!(7)).unwrap();
        m.round(&ZONES.map(|z| z.0));
        // One that keeps nothing.
        let mut m = Sim::new((true, mem()), answer).mouse(Proto::Evga(X12));
        assert!(m.set("brightness", json!(1)).is_err());
    }
}
