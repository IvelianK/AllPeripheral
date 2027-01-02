// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2021 Volodymyr Nazarchuk (Vavooon)
// SPDX-FileCopyrightText: 2023 Derek Huber
// SPDX-FileCopyrightText: 2026 Ricardo Amorim
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! HyperX. Only the Alloy Elite RGB keeps its lights: the others need the colors sent nonstop.

use super::{*, Step::*, plain::Plain};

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

/// What the keyboard does when nobody sends it colors.
pub const OWN: Fx = fx("own", "Its own lights", 0, 0, 0);
const OFF: Fx = fx("off", "Off", 1, 0, 0);
const STATIC: Fx = fx("static", "Static", 1, 1, 0);
pub const LIVE: &[&[Fx]] = &[&[OWN, OFF, STATIC, fx("keys", "Per key", 1, 0, KEYS)]];

/// `once` goes only when the effect is chosen, and `nonstop`, each `ms`.
pub fn live(l: &Look, once: Vec<Step>, ms: u64, nonstop: Vec<Step>) -> Vec<Step> {
    if l.fx.id == OWN.id { vec![] } else { [once, vec![Every(ms)], nonstop].concat() }
}

fn dimmed(l: &Look, table: &[(u8, u8)], n: usize) -> Vec<Rgb> {
    l.cells(table, n).into_iter().map(|c| l.dimmed(c)).collect()
}

/// An announcement and the colors, sixteen in each report.
fn marked(l: &Look, table: &[(u8, u8)], n: usize, count: u8, tail: u8, ms: u64) -> Vec<Step> {
    let cells = dimmed(l, table, n);
    let mut out = vec![Feature(packet(65, &[(1, &[4, 0xf2]), (9, &[tail])]))];
    out.extend((0..count as usize).map(|i| {
        let part = cells.chunks(16).nth(i).unwrap_or(&[[0; 3]]);
        Feature(packet(65, &[(1, &part.iter().flat_map(|[r, g, b]| [0x81, *r, *g, *b]).collect::<Vec<_>>())]))
    }));
    live(l, vec![], ms, out)
}

/// The same for the newer ones, twenty in each report.
fn numbered(l: &Look, once: Vec<Step>, table: &[(u8, u8)], n: usize) -> Vec<Step> {
    let mut out = vec![Write(packet(65, &[(0, &[0x44, 1, 4])]))];
    out.extend(dimmed(l, table, n).chunks(20).zip(0..).map(|(part, i)| Write(packet(65, &[(0, &[0x44, 2, i]), (4, part.as_flattened())]))));
    live(l, once, 50, out)
}

pub const ELITE2: &Plain = &Plain { effects: LIVE, leds: leds::ELITE2, dims: true, encode: |l| marked(l, leds::ELITE2, 144, 9, 0, 1000) };
pub const ORIGINS: &Plain = &Plain { effects: LIVE, leds: leds::ORIGINS, dims: true, encode: |l| marked(l, leds::ORIGINS, 126, 9, 9, 50) };
pub const ORIGINS_60: &Plain = &Plain { effects: LIVE, leds: leds::ORIGINS_60, dims: true, encode: |l| marked(l, leds::ORIGINS_60, 71, 5, 5, 50) };
pub const ORIGINS_65: &Plain = &Plain { effects: LIVE, leds: leds::ORIGINS_65, dims: true, encode: |l| marked(l, leds::ORIGINS_65, 77, 5, 5, 50) };
pub const ORIGINS2_65: &Plain = &Plain { effects: LIVE, leds: leds::ORIGINS2_65, dims: true, encode: |l| numbered(l, vec![], leds::ORIGINS2_65, 74) };

/// Ten zones, and the brightness apart.
pub const EVE: &Plain = &Plain {
    effects: &[&[OWN, OFF, STATIC]],
    leds: &[],
    dims: true,
    encode: |l| {
        let full = Look { level: 100.0, colors: l.colors.clone(), keys: vec![], ..*l };
        numbered(&full, vec![Write(packet(65, &[(0, &[0x40, 1, 0, 0, l.bright(0, 255)])]))], &[], 10)
    },
};

pub const FPS: &Plain = &Plain {
    effects: LIVE,
    leds: leds::HYPERX,
    dims: true,
    encode: |l| {
        let cells = dimmed(l, leds::HYPERX, 150);
        let channel = |c: usize| {
            let mut b = packet(264, &[(0, &[7, 0x16, c as u8 + 1, 0xa0])]);
            for (_, at) in leds::HYPERX {
                b[*at as usize] = cells[*at as usize][c];
            }
            [Feature(b), Wait(10)]
        };
        live(l, vec![], 50, (0..3).flat_map(channel).collect())
    },
};

/// Blocks of twelve lights: two rows of six greens, two of reds and two of blues, each followed by two zeros.
pub const ORIGINS_CORE: &Plain = &Plain {
    effects: LIVE,
    leds: leds::ORIGINS_CORE,
    dims: true,
    encode: |l| {
        let mut b = [0; 380];
        for (i, [r, g, blue]) in l.cells(leds::ORIGINS_CORE, 94).into_iter().enumerate() {
            let at = i / 12 * 48 + i / 6 % 2 * 8 + i % 6;
            (b[at], b[at + 16], b[at + 32]) = (g, r, blue);
        }
        let parts = b.chunks(60).zip(0..).map(|(part, i)| Write([&[0, 0xa2, i, 0, part.len() as u8][..], part].concat()));
        live(l, vec![Write(packet(65, &[(1, &[0xa7, 0, 0, 1, l.bright(0, 255)])]))], 50, parts.collect())
    },
};
