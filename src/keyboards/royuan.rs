// SPDX-FileCopyrightText: 2023 Alvaro Munoz (alvaromunoz)
// SPDX-FileCopyrightText: 2026 Titan
// SPDX-FileCopyrightText: 2026 OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Keyboards with ROYUAN electronics: Akko, Dukharo, Epomaker, Attack Shark and Skyloong.

use super::{*, Step::*};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Akko,
    Akko5075,
    Gk68,
    /// Epomaker and Attack Shark.
    Legacy,
}
use self::Kind::*;

const LEGACY: &[&[Fx]] = &[
    &[
        fx("off", "Off", 0, 0, 0),
        fx("static", "Static", 1, 1, 0),
        fx("breathing", "Breathing", 2, 1, SPEED),
        fx("spectrum", "Spectrum", 3, 0, SPEED),
    ],
    &both!("drift", "Drift", 4, SPEED | DIR),
    &both!("drift-vertical", "Vertical drift", VERTICAL | 4, SPEED | DIR),
    &both!("ripple", "Ripple", 5, 0),
    &both!("stars", "Starlight", 6, SPEED),
    &both!("stream", "Stream", 7, SPEED | DIR),
    &both!("reactive", "Reactive", 8, SPEED),
    &both!("peaks", "Peaks", 9, SPEED),
    &both!("sine", "Sine wave", 0x0a, SPEED),
    &both!("spring", "Spring", 0x0b, SPEED | DIR),
    &both!("flowers", "Flowers", 0x0c, SPEED | DIR),
    &both!("laser", "Laser", 0x0e, SPEED),
    &both!("turn", "Rotate", 0x0f, SPEED | DIR),
    &both!("rain", "Slanted rain", 0x10, SPEED),
    &both!("snow", "Snow", 0x11, SPEED),
    &both!("meteor", "Meteor", 0x12, SPEED),
    &both!("steps", "Footsteps in the snow", 0x13, SPEED),
];

const AKKO: &[&[Fx]] = &[
    &[
        fx("off", "Off", 0, 0, 0),
        fx("static", "Static", 1, 1, 0),
        fx("spectrum", "Spectrum", 3, 0, SPEED),
    ],
    &both!("breathing", "Breathing", 2, SPEED),
    &both!("wave", "Wave", 4, SPEED | DIR),
    &both!("wave-vertical", "Vertical wave", VERTICAL | 4, SPEED | DIR),
    &both!("ripple", "Ripple", 5, SPEED),
    &both!("raindrop", "Raindrops", 6, SPEED),
    &both!("snake", "Snake", 7, SPEED),
    &both!("reactive", "Reactive", 8, SPEED),
    &both!("converge", "Converge", 9, SPEED),
    &both!("sine", "Sine wave", 0x0a, SPEED),
    &both!("kaleidoscope", "Kaleidoscope", 0x0b, SPEED),
    &both!("line", "Line wave", 0x0c, SPEED | DIR),
    &both!("laser", "Laser", 0x0e, SPEED),
    &both!("circle", "Circular wave", 0x0f, SPEED),
    &both!("dazzle", "Sparkle", 0x10, SPEED),
    &both!("rain", "Rain", 0x11, SPEED),
    &both!("meteor", "Meteor", 0x12, SPEED),
    &both!("reactive-off", "Fade on press", 0x13, SPEED),
    &both!("train", "Train", 0x17, SPEED),
    &both!("fireworks", "Fireworks", 0x18, SPEED | DIR),
];

const GK68: &[&[Fx]] = &[
    &[fx("static", "Static", 1, 1, 0), fx("spectrum", "Spectrum", 3, 0, SPEED)],
    &both!("breathing", "Breathing", 2, SPEED),
    &both!("wave", "Wave", 4, SPEED | DIR),
    &both!("wave-vertical", "Vertical wave", VERTICAL | 4, SPEED | DIR),
    &both!("ripple", "Ripple", 5, SPEED),
    &both!("stars", "Starlight", 6, SPEED),
    &both!("stream", "Stream", 7, SPEED | DIR),
    &both!("reactive", "Reactive", 8, SPEED),
    &both!("mountain", "Mountains", 9, SPEED),
    &both!("sine", "Sine wave", 0x0a, SPEED),
    &both!("spring", "Spring", 0x0b, SPEED),
    &both!("flowers", "Flowers", 0x0c, SPEED | DIR),
    &both!("two-birds", "Two birds with one stone", 0x0e, SPEED),
    &both!("circle", "Circular wave", 0x0f, SPEED | DIR),
    &both!("cross", "Cross", 0x10, SPEED),
    &both!("snow", "Snow", 0x11, SPEED),
    &both!("meteor", "Meteor", 0x12, SPEED),
    &both!("steps", "Footsteps in the snow", 0x13, SPEED),
];

pub fn effects(k: Kind) -> Vec<Fx> {
    match k {
        Akko | Akko5075 => AKKO,
        Gk68 => GK68,
        Legacy => LEGACY,
    }
    .concat()
}

/// Report with its checksum, which follows the data.
fn report(k: Kind, data: &[u8]) -> Vec<u8> {
    let sum: u32 = data.iter().map(|v| *v as u32).sum();
    let check = if k == Legacy { (sum.next_power_of_two() - sum).wrapping_sub(1) } else { !sum };
    packet(65, &[(1, data), (1 + data.len(), &[check as u8])])
}

pub fn encode(k: Kind, l: &Look) -> Vec<Step> {
    let code = l.code();
    let speed = match (k, code) {
        (Legacy, 3 | 0x0f | 0x11..=0x13) => l.pick([0, 2, 4]),
        (Legacy, _) => l.pick([0, 3, 5]),
        _ => 4 - l.pick([0, 2, 4]),
    };
    let (one, random) = if k == Akko5075 { (8, 7) } else { (7, 8) };
    let single = !l.colors.is_empty() || (code == 3 && k != Akko && k != Akko5075) || (code == 0 && k == Legacy);
    let option = l.sense() << 4 | if single { one } else { random };
    // The 5075B Plus has no off effect: it is turned off with brightness.
    let (mode, bright) = if code == 0 { ((k == Akko5075) as u8, 0) } else { (code, l.bright(0, 4)) };
    let [r, g, b] = l.color();
    let set = Feature(report(k, &[7, mode, speed, bright, option, r, g, b]));
    // Akko needs these delays between one command and the next.
    if matches!(k, Akko | Akko5075) { vec![Wait(500), set, Wait(1500)] } else { vec![set] }
}

/// Several brands share product IDs: the name tells the 5075B Plus from the K86,
/// and Akko and Skyloong ones must answer the effect query, which is used for nothing else.
pub fn identify(k: Kind, pid: u16, product: &str, io: &impl Port) -> Result<Kind> {
    let k = if pid == 0x4015 && product.contains("Akko") { Akko5075 } else { k };
    if k == Legacy {
        return Ok(k);
    }
    io.feature(&report(k, &[0x87, 0, 0, 0, 0, 0, 0]))?;
    for _ in 0..5 {
        io.pause(80);
        let mut b = [0; 65];
        if io.get_feature(&mut b).is_ok_and(|n| n > 8) && b[1] == 0x87 {
            return Ok(k);
        }
    }
    Err(Error::Rejected("not one of the supported keyboards: it does not answer the query".into()))
}
