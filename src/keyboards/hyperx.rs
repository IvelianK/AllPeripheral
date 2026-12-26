// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! HyperX Alloy Elite RGB. Other HyperX models need the colors streamed nonstop.

use super::{*, Step::*};

pub const EFFECTS: &[Fx] = &[
    fx("off", "Off", 1, 0, 0),
    fx("static", "Static", 1, 1, 0),
    fx("keys", "Per key", 1, 0, KEYS),
    fx("wave", "Wave", 0, 0, SPEED | DIR),
    fx("breathing", "Breathing", 2, 2, SPEED),
];

/// Position in the report of red, green and blue for the lights that are not keys.
#[rustfmt::skip]
const EXTRA: [[u8; 22]; 3] = [
    [0x08, 0x48, 0x88, 0x09, 0x89, 0x0a, 0x8a, 0x0b, 0x8b, 0x0c, 0x8c, 0x0d, 0x8d, 0x0e, 0x8f, 0x8e, 0x0f, 0x4f, 0x92, 0x13, 0x93, 0x12],
    [0x29, 0x28, 0x78, 0x19, 0x79, 0x1a, 0x7a, 0x1b, 0x7b, 0x1c, 0x7c, 0x1d, 0x7d, 0x1e, 0x6e, 0x7e, 0x1f, 0x6f, 0x82, 0x23, 0x83, 0x22],
    [0x39, 0x38, 0x68, 0x3a, 0x69, 0x2a, 0x6a, 0x2b, 0x6b, 0x2c, 0x6c, 0x2d, 0x6d, 0x2e, 0x5e, 0x5d, 0x2f, 0x5f, 0x72, 0x33, 0x73, 0x32],
];

pub fn encode(l: &Look) -> Vec<Step> {
    let live = l.fx.code == 1;
    let mut b = packet(264, &[(0, &[7, 2, 1]), (9, &[1, l.fx.code]), (0x1b, &[0xff; 8]), (0x6b, &[9, 9, 5, 5, 6, 5, l.pick([0, 5, 9]), 9])]);
    b[0x0d..0x0f].fill(if l.fx.flags & DIR != 0 { l.way([1, 0]) } else { 0 });
    let colors = if live { &[][..] } else { &l.colors };
    for c in 0..3 {
        // One color goes in the first column; two, in the next two.
        for (i, rgb) in colors.iter().enumerate() {
            b[0x29 + 0x18 * c + i + (colors.len() > 1) as usize] = rgb[c];
        }
    }
    b[0x73..0x7b].fill([2, 0, 1][colors.len()]);
    let mut out = vec![Feature(b), Wait(100)];
    if live {
        let cells = l.cells(leds::HYPERX, 150);
        let mut last = packet(264, &[(0, &[7, 6, 1, 4])]);
        for c in 0..3 {
            let mut b = packet(264, &[(0, &[7, 6, 1, c as u8 + 1])]);
            for (_, at) in leds::HYPERX {
                b[*at as usize] = cells[*at as usize][c];
            }
            out.extend([Feature(b), Wait(5)]);
            for at in EXTRA[c] {
                last[at as usize] = l.color()[c];
            }
        }
        out.push(Feature(last));
    }
    out
}
