// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Corsair with the protocol that predates the K55 PRO, K60 and K100.

use super::{*, Step::*};

pub const LIVE: &[Fx] = &[fx("off", "Off", 0, 0, 0), fx("static", "Static", 0, 1, 0), fx("keys", "Per key", 0, 0, KEYS)];
pub const STORED: &[Fx] = &[
    fx("wave", "Rainbow wave", 3, 0, SPEED | DIR),
    fx("spiral", "Spiral", 2, 0, SPEED | DIR),
    fx("shift", "Color shift", 0, 2, SPEED),
    fx("breathing", "Pulse", 1, 2, SPEED),
    fx("color-wave", "Color wave", 4, 2, SPEED | DIR),
    fx("visor", "Scan", 5, 2, SPEED),
    fx("rain", "Rain", 6, 2, SPEED),
    fx("reactive", "Reactive", 8, 2, SPEED),
    fx("ripple", "Reactive ripple", 9, 2, SPEED),
];

fn order(data: &[u8]) -> Step {
    Write(packet(65, &[(1, data)]))
}

/// The keyboard keeps the colors as long as it has power.
pub fn live(tail: u8, l: &Look) -> Vec<Step> {
    let cells = l.cells(leds::CORSAIR, 168);
    let mut out = vec![order(&[7, 5, 2, 0, 3])];
    for (channel, end) in [(1, 1), (2, 1), (3, 2)] {
        let data: Vec<u8> = cells.iter().map(|c| c[channel - 1]).collect();
        for (n, from, size) in [(1, 0, 60), (2, 60, 60), (3, 120, tail)] {
            out.push(Write(packet(65, &[(1, &[0x7f, n, size]), (5, &data[from..from + size as usize])])));
        }
        out.push(order(&[7, 0x28, channel as u8, 3, end]));
    }
    out
}

pub fn stored(l: &Look) -> Vec<Step> {
    let mode = l.fx.code;
    let mut b = packet(65, &[(1, &[0x7f, 1, 0x0d, 0, mode])]);
    b[if mode == 8 { 9 } else { 6 }] = l.pick([1, 2, 3]);
    if l.fx.flags & DIR != 0 {
        b[8] = l.way([1, 2]) + if mode == 2 { 4 } else { 0 };
    }
    if l.fx.colors > 0 {
        b[7] = 1;
    }
    if let Some(a) = l.colors.first() {
        let z = l.colors.get(1).unwrap_or(a);
        b[7] = 3;
        b[10..18].copy_from_slice(&[a[0], a[1], a[2], 0xff, z[0], z[1], z[2], 0xff]);
    }
    vec![order(&[7, 5, 2, 0, l.bright(0, 3)]), order(b"\x07\x17\x05\x00lght_00.d"), Write(b), order(&[7, 0x17, 9]), order(&[7, 0x17, 8]), order(&[7, 4, 1])]
}
