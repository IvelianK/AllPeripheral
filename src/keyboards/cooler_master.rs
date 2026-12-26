// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Cooler Master MK, SK and CK with the MK750 protocol.

use super::{*, Step::*};

pub const EFFECTS: &[Fx] = &[
    fx("off", "Off", 0, 0, 0),
    fx("static", "Static", 1, 1, 0),
    fx("wave", "Wave", 2, 0, SPEED | DIR),
    fx("spectrum", "Spectrum", 3, 0, SPEED),
    fx("breathing", "Breathing", 4, 1, SPEED),
    fx("circle", "Rainbow circle", 5, 0, SPEED | DIR),
    fx("tornado", "Reactive tornado", 6, 0, SPEED | DIR),
];

pub fn encode(l: &Look) -> Vec<Step> {
    let [r, g, b] = l.color();
    let br = l.bright(0, 255);
    let [spin1, spin2] = if l.back { [l.pick([0, 2, 4]), l.pick([0x0c, 8, 0])] } else { [l.pick([0xff, 0xfd, 0xfc]), l.pick([4, 8, 0])] };
    let look: Vec<u8> = match l.fx.code {
        0 => vec![],
        1 => vec![1, 0, 0xc1, 0, 0, 0, 0, r, g, b, br],
        2 => vec![0x32, 0, 0xc1, l.pick([0x17, 7, 8]), 0, 0, 0, 0xff, 0xff, 0xff, br, 0, l.way([4, 0]), l.pick([1, 6, 0x11]), 0, 0, 4, 8],
        3 => vec![0x31, 0, 0xc1, l.pick([0x10, 8, 0]), 0, 0, 0, 0x40, 0, 0xff, br, 0, 0, 3],
        4 => vec![0x30, 0, 0xc1, l.pick([8, 0x0c, 9]), 0, 0, 0, r, g, b, br, 1, 0, l.pick([1, 4, 9])],
        5 => vec![0x34, 0, 0xc1, 4, 0, 0, 0, 0, 0, 0xff, br, 0, 0, spin1, 0, 0, spin2, 0, 4, 0xa0, 0, 0x30],
        _ => vec![0x83, 0, 0xc1, 4, 0, 0, 0, 0, 0, 0xff, br, 0, 0, spin1, 0, 0, spin2, 0, 0, 0x30, 0, 0x10],
    };
    let zone = [if l.fx.code == 2 { 0x99 } else { 0x88 }; 4];
    let mut out = vec![vec![(1, vec![0x41, 0x80])], vec![(1, vec![0x52])]];
    if l.fx.code == 0 {
        out = vec![vec![(1, vec![0x51, 0x28, 0, 0, 0x10])], vec![(1, vec![0x41, 0x80])]];
    } else {
        out.push(vec![(1, vec![0x56, 0x81, 0, 0, 1, 0, 0, 0, 1]), (13, zone.to_vec())]);
        out.push(vec![(1, vec![0x56, 0x83, 0, 0, 1]), (10, look)]);
        out.push(vec![(1, vec![0x41, 0x80])]);
        out.push(vec![(1, vec![0x51, 0x28, 0, 0, 0xff])]);
    }
    out.iter().flat_map(|parts| [Write(packet(65, &parts.iter().map(|(at, d)| (*at, &d[..])).collect::<Vec<_>>())), Reply(50)]).collect()
}
