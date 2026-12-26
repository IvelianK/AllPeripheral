// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Brands with a single protocol: MSI, Ducky, Lenovo Legion K500, EVGA and Alienware.

use super::{*, Step::*, plain::Plain};

pub const MSI: &[Fx] = &[
    fx("off", "Off", 0, 0, 0),
    fx("static", "Static", 0x10, 1, 0),
    fx("rainbow", "Rainbow", 0x30, 0, SPEED | DIR),
    fx("spectrum", "Color breathing", 0x20, 0, SPEED),
    fx("breathing", "Breathing", 0x20, 1, SPEED),
    fx("meteor", "Meteor", 0x40, 0, SPEED | DIR),
    fx("ripple", "Reactive ripple", 0x50, 0, SPEED),
    fx("dimming", "Fade on press", 0x60, 1, SPEED),
];

pub fn msi(l: &Look) -> Vec<Step> {
    let c = l.color();
    let max = c[0].max(c[1]).max(c[2]);
    // It only has seven colors: red, yellow, green, cyan, blue, magenta and white.
    let index = match c.map(|v| v == max) {
        [true, false, false] => 0,
        [true, true, false] => 1,
        [false, true, false] => 2,
        [false, true, true] => 3,
        [false, false, true] => 4,
        [true, false, true] => 5,
        _ => 6,
    };
    let mut b = vec![7, 0xff, 0, 0, 0, 0, 0, 0];
    if l.fx.code != 0 && (l.colors.is_empty() || max != 0) {
        let color = if l.colors.is_empty() { 0 } else { index + (l.fx.code == 0x20) as u8 };
        let dir = if l.fx.flags & DIR != 0 { l.way([0, 1]) } else { 0 };
        b[2..7].copy_from_slice(&[l.fx.code, color, dir, l.pick([1, 2, 3]), l.bright(1, 3)]);
    }
    vec![Feature(b), Wait(10)]
}

pub const DUCKY: &[Fx] = &[
    fx("off", "Off", 0, 0, 0),
    fx("static", "Static", 0xc0, 1, 0),
    fx("random", "Random colors", 1, 0, 0),
    fx("breathing", "Breathing", 2, 1, SPEED),
    fx("spectrum", "Spectrum", 3, 0, SPEED),
    fx("reactive", "Reactive", 4, 0, SPEED),
    fx("reactive-color", "Reactive, one color", 4, 1, SPEED),
    fx("wave", "Wave", 5, 0, SPEED | DIR),
    fx("aurora", "Aurora", 6, 0, SPEED),
    fx("aurora-color", "Aurora, one color", 6, 1, SPEED),
    fx("ripple", "Reactive ripple", 7, 0, SPEED),
    fx("ripple-color", "Reactive ripple, one color", 7, 1, SPEED),
    fx("rain", "Rain", 8, 0, SPEED),
    fx("rain-color", "Rain, one color", 8, 1, SPEED),
    fx("snake", "Snake", 9, 0, SPEED),
    fx("snake-color", "Snake, one color", 9, 1, SPEED),
];

/// Ducky Shine 7 and One 2 RGB.
pub const SHINE: &Plain = &Plain {
    effects: &[&[fx("off", "Off", 0, 0, 0), fx("static", "Static", 0, 1, 0), fx("keys", "Per key", 0, 0, KEYS)]],
    leds: leds::SHINE,
    dims: false,
    encode: |l| {
        let mut out = vec![vec![(1, vec![0x41, 1])], vec![(1, vec![0x56, 0x81, 0, 0, 1, 0, 0, 0, 8]), (13, vec![0xaa; 4])]];
        let data = l.cells(leds::SHINE, 155).concat();
        out.push(vec![(1, vec![0x56, 0x83, 0, 0, 1, 0, 0, 0, 0x80, 1, 0, 0xc1]), (17, vec![0xff; 4]), (25, data[..40].to_vec())]);
        out.extend(data[40..460].chunks(60).enumerate().map(|(i, part)| vec![(1, vec![0x56, 0x83, i as u8 + 1]), (5, part.to_vec())]));
        out.push(vec![(1, vec![0x51, 0x28, 0, 0, 0xff])]);
        out.iter().flat_map(|parts| [Write(packet(65, &parts.iter().map(|(at, d)| (*at, &d[..])).collect::<Vec<_>>())), Wait(2)]).collect()
    },
};

pub fn ducky(l: &Look) -> Vec<Step> {
    let order = |data: &[u8], ms| [Write(packet(65, &[(1, data)])), Reply(100), Wait(ms)];
    let marker = [0x51, 0x28, 0, 0, 0xfe];
    match l.fx.code {
        0 => return [order(&[0x41, 0], 20), order(&[0x41, 1], 10), order(&marker, 10)].concat(),
        0xc0 => {
            let [r, g, b] = l.color();
            return [order(&[0x41, 1], 10), order(&marker, 20), order(&[0x41, 2], 20), order(&[0xc0, 0xf0, 0, 0, 1], 0), order(&[0xc0, 0, 0, 0, r, g, b], 0)].concat();
        }
        _ => {}
    }
    let code = l.fx.code;
    let (speed, flag, param) = match code {
        2 => (l.pick([0x46, 0x31, 0x1c]), 0x20, 0xff),
        3 => (l.pick([0x5a, 0x31, 0x14]), 0, 0xff),
        4 => (l.pick([0x50, 0x38, 0x14]), 0, 0xff),
        5 => (l.pick([0x50, 0x3c, 0x2c]), l.way([0, 4]) | 2, 0x0a),
        6 => (l.pick([0xb4, 0x78, 0x62]), 0, 0xff),
        7 => (l.pick([0xb3, 0x6c, 0x60]), 0, 0xff),
        8 => (l.pick([0x46, 0x38, 0x1e]), 0, 0x33),
        9 => (l.pick([0x41, 0x31, 0x25]), 0, 4),
        _ => (0, 0, 0xff),
    };
    let random = l.colors.is_empty() && !matches!(code, 3 | 5);
    let mut entry = vec![0x51, 0x2b, 2, 0, code, speed, flag | if random { 0x80 } else { 0 }, param];
    entry.resize(64, 0xff);
    if let Some(c) = l.colors.first() {
        entry[10..16].copy_from_slice(&[c[0], c[1], c[2], 0, 0, 0]);
    }
    if code == 3 {
        entry[8..16].copy_from_slice(&[0xff, 0x7f, 0, 0, 0, 0, 0, 0]);
    }
    let mut activate = vec![0x51, 0x28, 0, 0, 0xe1];
    activate.resize(17, 0);
    activate.push(code);
    let apply = [order(&entry, 10), order(&[0x52, 0x28], 10), order(&activate, 10)].concat();
    let mut out = [order(&[0x41, 0], 20), order(&[0x41, 1], 10), order(&[0x51, 0x28, 0, 0, code], 10)].concat();
    out.extend(apply.iter().cloned());
    if matches!(code, 5 | 8) {
        out.push(Wait(50));
        out.extend(apply);
    }
    out
}

pub const K500: &[Fx] = &[
    fx("static", "Static", 1, 1, 0),
    fx("spiral", "Spiral", 2, 0, SPEED),
    fx("laser", "Laser", 3, 0, SPEED),
    fx("drifting", "Drift", 4, 0, SPEED),
    fx("trace", "Reactive trail", 5, 1, SPEED),
    fx("breathing", "Breathing", 7, 1, SPEED),
    fx("spectrum", "Color breathing", 8, 0, SPEED),
    fx("starlight", "Starlight", 9, 1, SPEED),
    fx("starlight-two", "Two-color starlight", 0x0a, 2, SPEED),
    fx("surfing", "Surfing", 0x0b, 0, SPEED),
];

pub fn k500(l: &Look) -> Vec<Step> {
    #[rustfmt::skip]
    const PALETTE: [u8; 32] = [
        0xff, 0, 0, 0, 0xff, 0xff, 0xff, 0, 0, 0xff, 0, 0, 0, 0, 0xff, 0,
        0xff, 0, 0xff, 0, 0xff, 0, 0xff, 0, 0xff, 0xff, 0, 0, 0, 0xff, 0xff, 0,
    ];
    let mut b = packet(65, &[(1, &[1, l.fx.code, l.bright(0, 2), l.pick([0, 2, 3])]), (0x11, &PALETTE)]);
    for (i, c) in l.colors.iter().enumerate() {
        b[0x11 + 4 * i..][..3].copy_from_slice(c);
    }
    vec![Feature(packet(9, &[(1, &[0x14, 0, 0x5a])])), Write(b)]
}

pub const EVGA: &[Fx] = &[
    fx("static", "Static", 1, 1, 0),
    fx("breathing", "Breathing", 2, 1, SPEED),
    fx("pulse", "Flash", 3, 2, SPEED),
    fx("spiral", "Spiral", 4, 0, SPEED | DIR),
    fx("wave", "Wave", 5, 0, SPEED | DIR),
    fx("starlight", "Starlight", 6, 0, SPEED),
    fx("reactive", "Reactive", 7, 1, SPEED),
];

pub fn evga(l: &Look) -> Vec<Step> {
    let mode = l.fx.code;
    let br = l.bright(0, 255);
    let dir = match mode {
        4 => l.way([1, 0]),
        5 => l.way([3, 2]),
        _ => 0,
    };
    let speed = l.pick([if mode == 5 { 0x3e } else { 0x64 }, 0x32, 5]) as u16 * if mode == 7 { 10 } else { 100 };
    let colors = match (mode, &l.colors[..]) {
        (3..=5, []) => RAINBOW.to_vec(),
        (3, [c]) => vec![*c, [0; 3]],
        _ => l.colors.clone(),
    };
    let fill: Vec<u8> = colors.iter().flat_map(|c| [br, c[0], c[1], c[2]]).collect();
    let [lo, hi] = speed.to_le_bytes();
    let mut b = packet(136, &[(0, &[7, 0xea, 2, 0x0c + mode]), (8, &[0x80]), (24, &[lo, hi, colors.len() as u8])]);
    let mut put = |at: usize, d: &[u8]| b[at..at + d.len()].copy_from_slice(d);
    match mode {
        1 => put(24, &fill),
        2 => put(26, &[&[0x0a], &fill[..]].concat()),
        3 => {
            put(27, &[0x0a, 0x0a, 0xff]);
            put(33, &fill);
        }
        4 => {
            put(11, &[dir]);
            put(27, &fill);
        }
        5 => {
            put(12, &[dir]);
            put(27, &fill);
        }
        6 => {
            put(3, &[0x0c + mode + 1]);
            put(26, &[br]);
        }
        _ => {
            put(3, &[0x0c + mode - 1]);
            put(12, &[1]);
            put(27, &fill);
        }
    }
    let signed = |mut b: Vec<u8>| {
        b[7] = b[8..].iter().fold(0u8, |a, v| a.wrapping_sub(*v));
        Feature(b)
    };
    vec![Feature(packet(792, &[(0, &[6, 0xea, 2])])), signed(packet(136, &[(0, &[7, 0xea, 2, 0x0c]), (8, &[mode, dir])])), signed(b)]
}

pub const ALIENWARE: &[Fx] = &[
    fx("off", "Off", 0, 0, 0),
    fx("static", "Static", 0x13, 1, 0),
    fx("breathing", "Breathing", 7, 1, SPEED),
    fx("pulse", "Pulse", 2, 1, SPEED),
    fx("morph", "Morph", 3, 2, SPEED),
    fx("spectrum", "Spectrum", 8, 0, SPEED),
    fx("wave", "Rainbow wave", 0x10, 0, SPEED | DIR),
    fx("color-wave", "One-color wave", 0x0f, 1, SPEED | DIR),
];

pub fn alienware(l: &Look) -> Vec<Step> {
    let mode = l.fx.code;
    let color_mode = match mode {
        3 => 2,
        8 | 0x10 => 3,
        _ => 1,
    };
    // Pulse and morph top out at normal speed.
    let speed = l.pick(if matches!(mode, 2 | 3) { [0x2d, 0x23, 0x19] } else { [0x2d, 0x19, 0x0a] });
    let dir = if l.fx.flags & DIR != 0 { l.way([1, 2]) } else { 0 };
    let mut colors = l.colors.clone();
    if let (3, [c]) = (mode, &colors[..]) {
        colors = vec![*c, [0; 3]];
    }
    let look = packet(65, &[(1, &[5, 1, mode]), (4, &colors.concat()), (0x0a, &[speed, 0x0a, 0, 1, color_mode, dir])]);
    let mut out = vec![Feature(packet(65, &[(1, &[5, 1, 0x51])])), Wait(10), Write(look)];
    if mode != 3 {
        out.extend([Write(packet(65, &[(1, &[5, 1]), (0x0a, &[0x10, 0x0a, 1, 2, 1])])), Wait(20)]);
    }
    out
}
