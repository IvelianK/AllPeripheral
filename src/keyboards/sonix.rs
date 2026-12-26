// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Keyboards with a SONiX chip: CHERRY, EVision (Redragon, Tecware, Glorious and other brands) and Lenovo Legion K510.

use super::{*, Step::*};

const CHERRY: &[Fx] = &[
    fx("static", "Static", 3, 1, 0),
    fx("keys", "Per key", 8, 0, KEYS),
    fx("spectrum", "Spectrum", 1, 0, SPEED),
];
const CHERRY_BOTH: &[[Fx; 2]] = &[
    both!("wave", "Wave", 0, SPEED),
    both!("breathing", "Breathing", 2, SPEED),
    both!("radar", "Radar", 4, SPEED),
    both!("curve", "Curve", 0x0c, SPEED),
    both!("radiation", "Radiation", 0x12, SPEED),
    both!("ripple", "Reactive ripple", 0x13, SPEED),
    both!("reactive", "Reactive", 0x15, SPEED),
];
const CHERRY_EXTRA: &[[Fx; 2]] = &[
    both!("vortex", "Vortex", 5, SPEED),
    both!("fire", "Fire", 6, SPEED),
    both!("rain", "Rain", 0x0b, SPEED),
    both!("scan", "Scan", 0x0f, 0),
];

pub fn cherry_effects(extra: bool) -> Vec<Fx> {
    let mut out = [CHERRY, &CHERRY_BOTH.concat(), &[fx("center", "Center wave", 0x0e, 0, SPEED)]].concat();
    if extra {
        out.extend(CHERRY_EXTRA.concat());
        out.extend([fx("stars", "Starlight", 7, 0, SPEED), fx("rolling", "Rolling", 0x0a, 0, SPEED)]);
    }
    out
}

const EVISION_FIXED: &[Fx] = &[
    fx("static", "Static", 6, 1, 0),
    fx("keys", "Per key", 0x14, 0, KEYS),
    fx("spectrum", "Spectrum", 4, 0, SPEED),
    fx("circle", "Rainbow circle", 0x12, 0, 0),
];
const EVISION_BOTH: &[[Fx; 2]] = &[
    both!("wave", "Wave", 2, SPEED | DIR),
    both!("short-wave", "Short wave", 1, SPEED | DIR),
    both!("vertical", "Vertical wave", 0x0c, SPEED | DIR),
    both!("wheel", "Wheel", 3, SPEED | DIR),
    both!("breathing", "Breathing", 5, SPEED),
    both!("hurricane", "Hurricane", 0x0d, SPEED),
    both!("accumulate", "Accumulate", 0x0e, SPEED),
    both!("starlight", "Starlight", 0x0a, SPEED),
    both!("visor", "Scan", 0x10, 0),
    both!("blooming", "Flowers", 0x0b, SPEED),
    both!("reactive", "Reactive", 7, SPEED),
    both!("ripple", "Reactive ripple", 8, SPEED),
    both!("line", "Reactive line", 9, SPEED),
];

pub fn evision_effects() -> Vec<Fx> {
    [EVISION_FIXED, &EVISION_BOTH.concat()].concat()
}

const K510_FIXED: &[Fx] = &[
    fx("static", "Static", 6, 1, 0),
    fx("spectrum", "Spectrum", 4, 0, SPEED),
    fx("rainbow", "Rainbow wave", 0x0c, 0, SPEED | DIR),
    fx("flowers", "Flowers", 0x0b, 0, SPEED),
    fx("scan", "Scan", 0x10, 0, 0),
    fx("surmount", "Surmount", 0x11, 0, SPEED),
    fx("speed", "Speed", 0x12, 0, SPEED | DIR),
];
const K510_BOTH: &[[Fx; 2]] = &[
    both!("corrugated", "Corrugated", 1, SPEED | DIR),
    both!("cloud", "Cloud", 2, SPEED | DIR),
    both!("serpentine", "Serpentine", 3, SPEED | DIR),
    both!("breathing", "Breathing", 5, SPEED),
    both!("reactive", "Reactive", 7, SPEED),
    both!("ripple", "Reactive ripple", 8, SPEED),
    both!("traverse", "Traverse", 9, SPEED),
    both!("starlight", "Starlight", 0x0a, SPEED),
    both!("wave", "Wave", 0x0d, SPEED),
    both!("cartoon", "Cartoon", 0x0e, SPEED),
    both!("rain", "Rain", 0x0f, SPEED),
];

pub fn k510_effects() -> Vec<Fx> {
    [K510_FIXED, &K510_BOTH.concat()].concat()
}

/// The sum treats bytes as signed, like OpenRGB on x86.
fn order(cmd: u8, size: u8, offset: u16, parts: &[(usize, &[u8])]) -> [Step; 2] {
    let [lo, hi] = offset.to_le_bytes();
    let mut b = packet(64, parts);
    b[0] = 4;
    b[3..7].copy_from_slice(&[cmd, size, lo, hi]);
    let sum = b[3..].iter().map(|v| *v as i8 as i16).sum::<i16>();
    b[1..3].copy_from_slice(&sum.to_le_bytes());
    [Write(b), Reply(100)]
}

fn paint(cmd: u8, table: &[(u8, u8)], l: &Look) -> Vec<Step> {
    const CHUNK: usize = 0x36;
    let data = l.cells(table, 126).concat();
    data.chunks(CHUNK).enumerate().flat_map(|(i, c)| order(cmd, c.len() as u8, (i * CHUNK) as u16, &[(8, c)])).collect()
}

pub fn cherry(l: &Look) -> Vec<Step> {
    let [r, g, b] = l.color();
    let random = (l.fx.code != 8 && l.colors.is_empty()) as u8;
    let mut out = vec![];
    if l.fx.code == 8 {
        out.extend([Write(packet(64, &[(0, &[4, 1, 0, 1])])), Reply(100)]);
        out.extend(paint(0x0b, leds::CHERRY, l));
        out.extend([Write(packet(64, &[(0, &[4, 2, 0, 2])])), Reply(100)]);
    }
    out.extend(order(6, 9, 0, &[(7, &[0x55, 0, l.fx.code, l.bright(0, 4), l.pick([4, 2, 0]), 0, random, r, g, b])]));
    out
}

pub fn evision(l: &Look) -> Vec<Step> {
    let [r, g, b] = l.color();
    let custom = l.fx.code == 0x14;
    let random = (!custom && l.colors.is_empty()) as u8;
    let dir = match l.fx.flags & DIR {
        0 => 0,
        _ => l.way(if l.fx.code == 0x0c { [2, 3] } else { [0, 1] }),
    };
    let mut out = order(6, 8, 0, &[(8, &[l.fx.code, l.bright(0, 4), l.pick([5, 3, 0]), dir, random, r, g, b])]).to_vec();
    if custom {
        out.extend(paint(0x11, leds::EVISION, l));
    }
    out
}

pub fn k510(l: &Look) -> Vec<Step> {
    let [r, g, b] = l.color();
    let dir = if l.fx.flags & DIR != 0 { l.way([1, 0]) } else { 0 };
    vec![Write(packet(64, &[(0, &[4, 0, 0, 6, 0x38]), (9, &[l.fx.code, l.bright(0, 2), l.pick([4, 2, 0]), dir, l.colors.is_empty() as u8, r, g, b])]))]
}
