// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! ROCCAT Vulcan, Pyro and Magma, and Turtle Beach Vulcan II.

use super::{*, Step::*};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Aimo,
    Tkl,
    Pro,
    TklPro,
    Two,
    Max,
    Mini2,
    /// Turtle Beach Vulcan II TKL Pro: all the red ones together, then the green ones and the blue ones.
    TklPro2,
    Pyro,
    /// Five zones.
    Magma,
}

const EFFECTS: &[Fx] = &[
    fx("default", "Keyboard effect", 2, 0, 0),
    fx("off", "Off", 1, 0, 0),
    fx("static", "Static", 1, 1, 0),
    fx("wave", "Wave", 0x0a, 0, SPEED),
    fx("keys", "Per key", 1, 0, KEYS),
];

pub fn effects(k: Kind) -> Vec<Fx> {
    EFFECTS[..EFFECTS.len() - (k == Kind::Magma) as usize].to_vec()
}

pub fn leds(k: Kind) -> &'static [(u8, u8)] {
    match k {
        Kind::Aimo => leds::AIMO,
        Kind::Tkl | Kind::TklPro => leds::VULCANTKL,
        Kind::Pro | Kind::Pyro => leds::PYRO,
        Kind::Two => leds::VULCAN2,
        Kind::Max => leds::VULCAN2MAX,
        Kind::Mini2 => leds::VULCAN2MINI,
        Kind::TklPro2 => leds::VULCAN2TKLPRO,
        Kind::Magma => &[],
    }
}

pub fn encode(k: Kind, l: &Look) -> Vec<Step> {
    // Report size and lights per red, green and blue block.
    let (len, block) = match k {
        Kind::Aimo | Kind::Tkl => (443, 12),
        Kind::Pro | Kind::TklPro => (371, 12),
        Kind::Two => (377, 1),
        Kind::Max => (542, 1),
        Kind::Mini2 => (332, 1),
        Kind::TklPro2 => (284, 91),
        Kind::Pyro => (365, 1),
        Kind::Magma => (26, 5),
    };
    let old = matches!(k, Kind::Aimo | Kind::Tkl);
    let mut b = vec![0; len];
    b[0] = if old { 0x0d } else { 0x11 };
    let [lo, hi] = (len as u16).to_le_bytes();
    let at = if hi > 0 { 3 } else { 2 };
    b[1..at].copy_from_slice(&[lo, hi][..at - 1]);
    let speed = if l.fx.flags & SPEED != 0 { l.pick([1, 6, 11]) } else { 6 };
    b[at + 1..at + 3].copy_from_slice(&[l.fx.code, speed]);
    b[at + if old { 4 } else { 3 }] = l.bright(1, 0x45);
    if k == Kind::Mini2 {
        (b[at], b[at + 4]) = (2, 0xfb);
    }
    if k == Kind::TklPro2 {
        (b[at], b[at + 4], b[at + 5]) = (3, 0x0b, 1);
    }
    if l.fx.code == 1 {
        // Color positions do not change with the header length.
        for (i, c) in l.cells(leds(k), 256).iter().enumerate() {
            let red = i / block * 3 * block + i % block + 9;
            if red + 2 * block < len - 2 {
                for (n, v) in c.iter().enumerate() {
                    b[red + n * block] = *v;
                }
            }
        }
    }
    let sum = b.iter().fold(0u16, |a, v| a.wrapping_add(*v as u16));
    b[len - 2..].copy_from_slice(&sum.to_le_bytes());
    let ready = Ready(if matches!(k, Kind::Pyro | Kind::Magma | Kind::Pro | Kind::TklPro) { 4 } else { 3 });
    // Without this it would keep waiting for colors from the program.
    let release = if old { vec![0x15, 0, 0] } else { vec![0x0e, 5, 0, 0, 0] };
    let mut out = vec![Feature(b), ready.clone()];
    if k == Kind::Mini2 && l.fx.code == 1 {
        // This one does not keep fixed colors without it.
        for _ in 0..3 {
            out.extend([Feature(packet(123, &[(0, &[0x13, 0x7b, 0x1e]), (19, &[0xa4]), (23, &[0xa5]), (67, &[0xb0]), (91, &[0xb6])])), Wait(25)]);
        }
    }
    out.extend([Feature(release), ready]);
    out
}
