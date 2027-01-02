// SPDX-FileCopyrightText: 2023 Merafour (OKS)
// SPDX-FileCopyrightText: 2026 Richard Harris
// SPDX-FileCopyrightText: 2020 Florian Heilmann (FHeilmann)
// SPDX-FileCopyrightText: 2023 An Yang
// SPDX-FileCopyrightText: 2021 Chris M (Dr_No)
// SPDX-FileCopyrightText: 2024 Givo (givowo)
// SPDX-FileCopyrightText: 2024 Adam Honse
// SPDX-FileCopyrightText: 2026 Joe Peterson
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Keyboards that only take the color of each light: GaiZhongGai, HYTE, Skyloong,
//! SteelSeries Apex M750, Turtle Beach KP7, SayoDevice E1, OKS and Wooting with its old firmware.

use super::{*, Step::*, hyperx, plain::{ONLY_KEYS, Plain}};

/// `n` lights from `first`. Green goes before red.
fn gai(l: &Look, table: &[(u8, u8)], first: usize, n: usize) -> Vec<Step> {
    let cells: Vec<Rgb> = l.cells(table, first + n).split_off(first).into_iter().map(|[r, g, b]| [g, r, b]).collect();
    cells.chunks(21).zip(0x10..).flat_map(|(part, i)| [Write(packet(65, &[(1, &[i]), (2, part.as_flattened())])), Wait(2)]).collect()
}

pub const GAI_68: &Plain = &Plain { effects: ONLY_KEYS, leds: leds::GAI_68, dims: false, encode: |l| gai(l, leds::GAI_68, 0, 68) };
pub const GAI_42: &Plain = &Plain { effects: ONLY_KEYS, leds: leds::GAI_42, dims: false, encode: |l| gai(l, leds::GAI_42, 0, 42) };
pub const GAI_17: &Plain = &Plain { effects: ONLY_KEYS, leds: leds::GAI_PAD, dims: false, encode: |l| gai(l, leds::GAI_PAD, 68, 17) };
/// With three or four lights more, which are not of a key.
pub const GAI_20: &Plain = &Plain { effects: ONLY_KEYS, leds: leds::GAI_PAD, dims: false, encode: |l| gai(l, leds::GAI_PAD, 68, 20) };
pub const GAI_DIAL: &Plain = &Plain { effects: ONLY_KEYS, leds: &[], dims: false, encode: |l| gai(l, &[], 85, 4) };

pub const HYTE: &Plain = &Plain {
    effects: ONLY_KEYS,
    leds: leds::HYTE,
    dims: false,
    encode: |l| {
        let send = |zone: u8, cells: Vec<Rgb>, reports: usize| {
            let all = packet(64 * reports, &[(0, cells.as_flattened())]);
            let mut out = vec![Feature(packet(9, &[(1, &[4, zone])]))];
            out.extend(all.chunks(64).map(|part| Write(packet(65, &[(1, part)]))));
            out
        };
        let mut out = send(0xf0, l.cells(leds::HYTE, 127), 6);
        // The lights around it have no key: they stay as they were.
        if l.fx.flags & KEYS == 0 {
            out.extend(send(0xf1, vec![l.color(); 64], 3));
        }
        out
    },
};

pub const SKYLOONG: &Plain = &Plain {
    effects: &[&[hyperx::OWN], ONLY_KEYS[0]],
    leds: leds::SKYLOONG,
    dims: true,
    encode: |l| {
        let send = |command: u8, sub: u8, at: [u8; 4], data: &[u8]| {
            let mut b = packet(65, &[(1, &[command, sub]), (3, &at), (9, data)]);
            let sum = crate::logitech_memory::crc(0xffff, &b);
            b[7..9].copy_from_slice(&sum.to_le_bytes());
            Write(b)
        };
        let own = l.fx.id == hyperx::OWN.id;
        let mut out = vec![send(0x0c, 0, [0; 4], &[]), send(0x0b, if own { 4 } else { 5 }, [0; 4], &[])];
        if !own {
            let all: Vec<u8> = l.cells(leds::SKYLOONG, 132).into_iter().flat_map(|[r, g, b]| [r, g, b, l.bright(0, 127)]).collect();
            out.extend(all.chunks(56).zip((0_u16..).step_by(56)).map(|(part, at)| {
                let [low, high] = at.to_le_bytes();
                send(0x1a, 1, [low, high, 0, part.len() as u8], part)
            }));
            out.push(send(0x1a, 2, [0; 4], &[]));
        }
        out
    },
};

pub const M750: &Plain = &Plain {
    effects: ONLY_KEYS,
    leds: leds::M750,
    dims: false,
    encode: |l| {
        let mut cells = l.cells(leds::M750, 132);
        for (i, c) in cells.iter_mut().enumerate() {
            if !leds::M750.iter().any(|(_, at)| *at as usize == i) {
                *c = [0xff, 0x32, 0];
            }
        }
        let on = || Feature(packet(513, &[(4, &[1, 0, 0x85])]));
        vec![on(), Feature(packet(513, &[(4, &[3, 1, 0, 0xff])])), on(), Feature(packet(513, &[(3, &[1, 0x8e, 1, 3, 6, 0x16]), (9, cells.as_flattened())]))]
    },
};

pub const KP7: &Plain = &Plain {
    effects: hyperx::LIVE,
    leds: leds::KP7,
    dims: true,
    encode: |l| {
        let cells: Vec<Rgb> = l.cells(leds::KP7, 33).into_iter().map(|c| l.dimmed(c)).collect();
        let pages = cells.as_flattened().chunks(62).zip(0..).map(|(part, i)| Write(packet(64, &[(0, &[0xef, i]), (2, part)])));
        hyperx::live(l, vec![Feature(vec![14, 0, 1, 0, 0])], 50, pages.collect())
    },
};

/// The sum of its 16-bit words goes after the header.
fn sayo(data: &[u8]) -> Vec<u8> {
    let mut b = packet(64, &[(0, &[0x21, 0x12]), (4, data)]);
    let sum = b.as_chunks::<2>().0.iter().fold(0_u16, |n, w| n.wrapping_add(u16::from_le_bytes(*w)));
    b[2..4].copy_from_slice(&sum.to_le_bytes());
    b
}

/// A knob with one light.
pub const SAYO: &Plain = &Plain {
    effects: &[&[
        fx("off", "Off", 0, 0, 0),
        fx("static", "Static", 0, 1, 0),
        fx("breathing", "Breathing", 2, 1, SPEED),
        fx("wave", "Wave", 4, 0, SPEED),
        fx("switch", "Color cycle", 6, 0, SPEED),
        fx("blink", "Blink", 8, 1, SPEED),
    ]],
    leds: &[],
    dims: true,
    encode: |l| {
        let speed = if l.fx.code == 0 { 3 } else { l.pick([3, 2, 0]) };
        // Those without a color go through its own ones.
        let table = matches!(l.fx.code, 4 | 6) as u8;
        let [r, g, b] = l.dimmed(l.color());
        let look = [0x1c, 0, 0x11, 0, 1, 0, 0, 0, 0x15, 0, 0x28, 0, 0x26, 0, 0x4c, 0, 0x26, 0, 0, 0, speed << 6 | table << 4 | l.fx.code, 0, 0x80, 0x80, r, g, b];
        vec![Write(sayo(&look)), Drain, Write(sayo(&[6, 0, 0x0d, 0, 0x96, 0x72])), Drain]
    },
};

fn oks(command: u8, data: &[u8]) -> Step {
    let data = [data, &[0xff; 2]].concat();
    let n = data.len() as u8;
    let sum = [0x35, 0x5c, n, command, 0xff].iter().fold(0_u8, |s, b| s.wrapping_add(*b));
    Write(packet(65, &[(0, &[4, 0x5c, n, command, sum]), (5, &data)]))
}

/// There is one without keypad and with the same id, whose keys are in the same places.
pub const OKS: &Plain = &Plain {
    effects: ONLY_KEYS,
    leds: leds::OKS,
    dims: true,
    encode: |l| {
        let all: Vec<u8> = l.cells(leds::OKS, 126).iter().zip(0..).flat_map(|([r, g, b], at)| [at, *r, *g, *b]).collect();
        let mut out = vec![oks(0x15, &[l.bright(0, 5), 0, 0, 0, 0, 2, 1]), Wait(2)];
        out.extend(all.chunks(56).map(|part| oks(0x17, part)));
        out.push(Wait(5));
        out
    },
};

/// Which light is under each place of the board, 0xff for none, in the first firmware.
#[rustfmt::skip]
const WOOTING_LIGHTS: [u8; 126] = [
    0, 0xff, 11, 12, 23, 24, 36, 47, 85, 84, 49, 48, 59, 61, 73, 81, 80, 113, 114, 115, 116,
    2, 1, 14, 13, 26, 25, 35, 38, 37, 87, 86, 95, 51, 63, 75, 72, 74, 96, 97, 98, 99,
    3, 4, 15, 16, 27, 28, 39, 42, 40, 88, 89, 52, 53, 71, 76, 83, 77, 102, 103, 104, 100,
    5, 6, 17, 18, 29, 30, 41, 46, 44, 90, 93, 54, 57, 65, 0xff, 0xff, 0xff, 105, 106, 107, 0xff,
    9, 8, 19, 20, 31, 34, 32, 45, 43, 91, 92, 55, 0xff, 66, 0xff, 78, 0xff, 108, 109, 110, 101,
    10, 22, 21, 0xff, 0xff, 0xff, 33, 0xff, 0xff, 0xff, 94, 58, 67, 68, 70, 79, 82, 0xff, 111, 112, 0xff,
];

fn wooting(l: &Look, old: bool) -> Vec<Step> {
    let mut cells: Vec<Rgb> = l.cells(leds::WOOTING, 126).into_iter().map(|c| l.dimmed(c)).collect();
    // The 60HE has more lights below the space bar.
    let space = cells[111];
    cells[109..114].fill(space);
    let mut out = vec![Feature(packet(8, &[(1, &[0xd0, 0xda, 33])])), Wait(50)];
    if !old {
        let all: Vec<u8> = cells.iter().flat_map(|[r, g, b]| ((*r as u16 & 0xf8) << 8 | (*g as u16 & 0xfc) << 3 | *b as u16 >> 3).to_le_bytes()).collect();
        out.push(Write(packet(257, &[(1, &[0xd0, 0xda, 11]), (4, &all)])));
        return out;
    }
    let mut parts = [[0; 96]; 5];
    for (at, c) in WOOTING_LIGHTS.into_iter().zip(cells).filter(|(at, _)| *at != 0xff) {
        let at = at as usize;
        let place = at % 24 / 12 * 0x30 + at % 12 / 6 * 8 + at % 6;
        for (i, v) in c.into_iter().enumerate() {
            parts[at / 24][place + 16 * i] = v;
        }
    }
    out.extend(parts.iter().zip(0..).map(|(part, i)| {
        let mut b = packet(129, &[(1, &[0xd0, 0xda, 11, i / 2, i % 2 * 96]), (6, part)]);
        let sum = crate::logitech_memory::crc(0, &b[..127]);
        b[127..].copy_from_slice(&sum.to_le_bytes());
        Write(b)
    }));
    out
}

pub const WOOTING: &Plain = &Plain { effects: ONLY_KEYS, leds: leds::WOOTING, dims: true, encode: |l| wooting(l, false) };
pub const WOOTING_FIRST: &Plain = &Plain { effects: ONLY_KEYS, leds: leds::WOOTING, dims: true, encode: |l| wooting(l, true) };
