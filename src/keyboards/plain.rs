// SPDX-FileCopyrightText: 2019, 2023 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2021 Sergey Gavrilov (DrZlo13)
// SPDX-FileCopyrightText: 2021, 2023 Mola19
// SPDX-FileCopyrightText: 2022 Moon_darker (Vaker)
// SPDX-FileCopyrightText: 2022 Chris M (DrNo)
// SPDX-FileCopyrightText: 2022 cafeed28
// SPDX-FileCopyrightText: 2022 Morgan Guimard (morg)
// SPDX-FileCopyrightText: 2022 Jan Baier
// SPDX-FileCopyrightText: 2023 Wojciech Lazarski
// SPDX-FileCopyrightText: 2023 vlack
// SPDX-FileCopyrightText: 2023 Daniel Gibson
// SPDX-FileCopyrightText: 2024 Mohammed Julfikar Ali Mahbub (o-julfikar)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! More brands with a single protocol and nothing to ask the keyboard: Corsair K55 RGB PRO XT, Anne Pro 2, AOC, Fnatic,
//! Cougar, ZET, XPG, Thermaltake, Red Square, Dark Project, Mountain, Genesis,
//! Bloody, older ASUS, ROCCAT Horde AIMO and those with a Winbond chip.

use super::{*, Step::*};

pub struct Plain {
    pub effects: &'static [&'static [Fx]],
    pub leds: &'static [(u8, u8)],
    /// Brightness travels with the effect; if not, the protocol has none.
    pub dims: bool,
    pub encode: fn(&Look) -> Vec<Step>,
}

const STATIC: Fx = fx("static", "Static", 0, 1, 0);
const ONLY_KEYS: &[&[Fx]] = &[&[STATIC, fx("keys", "Per key", 0, 0, KEYS)]];

fn by_key(l: &Look) -> bool {
    l.fx.flags & KEYS != 0
}

/// One color out of three: all the reds, greens or blues.
fn channel(cells: &[Rgb], i: usize) -> Vec<u8> {
    cells.iter().map(|c| c[i]).collect()
}

/// Value of each effect, by its number in the table.
const XT_MODES: [u16; 11] = [0x207e, 0xad4f, 0xa5fa, 0x7bff, 0xb94c, 0xa07e, 0xab87, 0x0022, 0xb1f9, 0x09a2, 0x90c0];

/// Filler the source sends after the colors.
#[rustfmt::skip]
const XT_FILLER: [u8; 113] = [
    0x70, 0x6e, 0x4e, 0x4d, 0x4c, 0x65, 0x6f, 0x2c, 0x4b, 0x4a, 0x49, 0x48, 0x47, 0x46, 0x45, 0x05,
    0x19, 0x06, 0x1b, 0x1d, 0x64, 0x6a, 0x34, 0x6b, 0x6c, 0x69, 0x38, 0x37, 0x36, 0x10, 0x11, 0x16,
    0x04, 0x39, 0x2f, 0x13, 0x12, 0x0c, 0x18, 0x33, 0x0f, 0x0e, 0x0d, 0x0b, 0x0a, 0x09, 0x07, 0x27,
    0x7a, 0x26, 0x25, 0x24, 0x23, 0x22, 0x21, 0x20, 0x1c, 0x17, 0x15, 0x08, 0x1a, 0x14, 0x2b, 0x2d,
    0x3f, 0x3e, 0x3d, 0x3c, 0x3b, 0x3a, 0x29, 0x1f, 0x1e, 0x35, 0x44, 0x43, 0x42, 0x41, 0x40, 0x62,
    0x00, 0x5b, 0x5a, 0x59, 0x5e, 0x5d, 0x5c, 0x88, 0x87, 0x86, 0x85, 0x84, 0x83, 0x63, 0x53, 0x4f,
    0x61, 0x60, 0x5f, 0x58, 0x57, 0x56, 0x55, 0x54, 0x2a, 0x2e, 0x28, 0x32, 0x30, 0x51, 0x50, 0x52,
    0x6d,
];

pub const K55_XT: &Plain = &Plain {
    effects: &[&[
        STATIC,
        fx("pulse", "Pulse", 1, 2, SPEED),
        fx("shift", "Color shift", 2, 2, SPEED),
        fx("color-wave", "Color wave", 3, 2, SPEED | DIR),
        fx("color-wave-vertical", "Vertical color wave", VERTICAL | 3, 2, SPEED | DIR),
        fx("wave", "Rainbow wave", 4, 0, SPEED | DIR),
        fx("wave-vertical", "Vertical rainbow wave", VERTICAL | 4, 0, SPEED | DIR),
        fx("rain", "Rain", 5, 2, SPEED),
        fx("spiral", "Spiral", 6, 0, SPEED | DIR),
        fx("watercolor", "Watercolor", 7, 0, SPEED),
        fx("reactive", "Reactive", 8, 2, SPEED),
        fx("ripple", "Reactive ripple", 9, 2, SPEED),
        fx("visor", "Scan", 10, 2, SPEED | DIR),
    ]],
    leds: &[],
    dims: false,
    encode: |l| {
        let order = |b: &[u8]| Write(packet(65, &[(1, b)]));
        let code = l.code();
        let [low, high] = XT_MODES[code as usize].to_le_bytes();
        let dir = match code {
            5 => 1,
            6 => l.way([6, 7]),
            _ if l.fx.flags & DIR != 0 => [4, 5, 1, 2][l.sense() as usize],
            _ => 0,
        };
        let colors = match (&l.colors[..], code) {
            (_, 7) => vec![[255; 3]],
            ([one], c) if c != 0 => vec![*one, *one],
            (c, _) => c.to_vec(),
        };
        let kind = match (code, l.fx.colors) {
            (7, _) => 3,
            (_, 2) => 2 - !colors.is_empty() as u8,
            (_, n) => n,
        };
        let mut a = vec![0, 8, 6, 1, 0x78 + 4 * colors.len() as u8, 0, 0, 0, low, high, kind, l.pick([3, 4, 5]), dir, 0, colors.len() as u8];
        a.extend(colors.iter().flat_map(|[r, g, b]| [0xff, *b, *g, *r]));
        let (first, rest) = XT_FILLER.split_at(65 - a.len());
        let (second, third) = rest.split_at(61);
        a.extend(first);
        let next = |b: &[u8]| Write(packet(65, &[(1, &[8, 7, 1]), (4, b)]));
        vec![
            order(&[8, 1, 3, 0, 2]),
            order(&[8, 2, 0x5f]),
            order(&[8, 0x0d, 0, 1]),
            order(&[8, 0x0d, 1, 0x61, 0x6d]),
            order(&[8, 9, 1]),
            Write(a),
            next(second),
            next(third),
            order(&[8, 5, 1, 1]),
            // The keyboard takes control again, not the program.
            order(&[0, 1, 3, 0, 1]),
        ]
    },
};

pub const ANNE_PRO: &Plain = &Plain {
    effects: ONLY_KEYS,
    leds: leds::ANNE_PRO,
    dims: false,
    encode: |l| {
        let data = l.cells(leds::ANNE_PRO, 70).concat();
        let parts = data.chunks(51);
        let n = parts.len() as u8;
        parts
            .enumerate()
            .flat_map(|(i, p)| [Write(packet(64, &[(0, &[0, 123, 16, 65, n << 4 | i as u8, p.len() as u8 + 4, 0, 0, 125, 32, 3, 255, 2]), (13, p)])), Wait(50)])
            .collect()
    },
};

pub const AOC: &Plain = &Plain {
    effects: &[
        &[
            STATIC,
            fx("keys", "Per key", 9, 0, KEYS),
            fx("spectrum", "Spectrum", 0, 0, SPEED),
        ],
        &both!("breathing", "Breathing", 1, SPEED),
        &both!("reactive", "Reactive", 2, SPEED),
        &both!("ripple", "Reactive ripple", 4, SPEED),
        &both!("radar", "Radar", 5, SPEED | DIR),
        &both!("fireworks", "Fireworks", 6, SPEED),
        &both!("blink", "Blink", 7, SPEED),
        &both!("wave", "Wave", 8, SPEED | DIR),
        &both!("circles", "Concentric circles", 0x0a, SPEED | DIR),
        &both!("w-wave", "W wave", 0x0b, SPEED),
    ],
    leds: leds::AOC,
    dims: true,
    encode: |l| {
        let framed = |b: Vec<u8>| [Write(packet(64, &[(0, &[9, 0x21])])), Wait(5), Feature(b), Wait(5), Write(packet(64, &[(0, &[9, 0x22])])), Wait(10)];
        let mode = |set: [u8; 7]| {
            let mut b = packet(117, &[(0, &[0x14, 1]), (6, &[l.fx.code]), (7 + 9 * l.fx.code as usize, &set)]);
            let sum = b.iter().fold(0x4a9e_u16, |s, v| s + *v as u16);
            b[115..].copy_from_slice(&sum.to_le_bytes());
            framed(b)
        };
        if by_key(l) {
            let dim: Vec<Rgb> = l.cells(leds::AOC, 120).iter().map(|c| l.dimmed(*c)).collect();
            let keys = packet(361, &[(0, &[0x20]), (1, &channel(&dim, 0)), (121, &channel(&dim, 1)), (241, &channel(&dim, 2))]);
            [mode([0, 0, 0, 0, 1, 0, 0]), framed(keys)].concat()
        } else {
            let [r, g, b] = l.color();
            mode([r, g, b, l.colors.is_empty() as u8, l.way([0, 1]), l.pick([3, 2, 1]), l.bright(0, 3)]).to_vec()
        }
    },
};

pub const FNATIC: &Plain = &Plain {
    effects: &[
        &both!("pulse", "Pulse", 6, SPEED),
        &both!("wave", "Wave", 7, SPEED | DIR),
        &both!("wave-vertical", "Vertical wave", VERTICAL | 7, SPEED | DIR),
        &both!("reactive", "Reactive", 9, SPEED),
        &both!("ripple", "Reactive ripple", 0x0a, SPEED),
        &both!("rain", "Rain", VERTICAL | 0x0b, SPEED | DIR),
        &both!("rain-side", "Side rain", 0x0b, SPEED | DIR),
        &[fx("spectrum", "Spectrum", 0x0d, 0, SPEED), fx("gradient", "Rainbow", 0x0c, 0, 0)],
    ],
    leds: &[],
    dims: true,
    encode: |l| {
        let code = l.code();
        let speed = l.pick([0, 50, 100]);
        let [r, g, b] = l.dimmed(l.color());
        let random = l.colors.is_empty() as u8;
        const STOPS: [Rgb; 6] = [[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]];
        let stops: Vec<u8> = STOPS.iter().zip([0, 20, 40, 60, 80, 100]).flat_map(|(c, at)| { let [r, g, b] = l.dimmed(*c); [r, g, b, at] }).collect();
        let effect = match code {
            0x0c => packet(42, &[(0, &[code, 6]), (2, &stops)]),
            0x0d => packet(44, &[(0, &[code, 1, 6]), (3, &stops), (43, &[speed])]),
            7 => vec![code, random, r, g, b, speed, 1 + l.sense()],
            0x0b => vec![code, random * 2, r, g, b, speed, 1 + l.sense()],
            9 | 0x0a => vec![code, random, r, g, b, speed, 1],
            _ => vec![code, random, r, g, b, speed],
        };
        let send = |data: &[u8]| Write(packet(65, &[(1, &[data[0], data.len() as u8]), (8, data)]));
        // The last two save the effect to profile 1 and activate it.
        vec![send(&[&[5, 1, 2][..], &effect].concat()), send(&[0x13]), send(&[4, 1])]
    },
};

/// Directions on Cougar and Mountain: right, left, up and down.
const COUGAR_WAYS: [u8; 4] = [0, 4, 6, 2];

pub const COUGAR: &Plain = &Plain {
    effects: &[
        &[
            fx("off", "Off", 0x0c, 0, 0),
            STATIC,
            fx("keys", "Per key", 0x0b, 0, KEYS),
            fx("spectrum", "Spectrum", 2, 0, SPEED),
        ],
        &both!("breathing", "Breathing", 1, SPEED),
        &both!("reactive", "Reactive", 3, SPEED),
        &both!("wave", "Wave", 4, SPEED | DIR),
        &both!("wave-vertical", "Vertical wave", VERTICAL | 4, SPEED | DIR),
        &both!("ripple", "Reactive ripple", 5, SPEED),
        &both!("stars", "Starlight", 6, SPEED),
        &both!("scan", "Scan", 7, SPEED | DIR),
        &both!("scan-vertical", "Vertical scan", VERTICAL | 7, SPEED | DIR),
        &both!("rhythm", "Rhythm", 8, SPEED),
        &both!("rain", "Rain", 9, SPEED),
        &both!("snake", "Snake", 0x0a, SPEED),
    ],
    leds: leds::COUGAR,
    dims: true,
    encode: |l| {
        if by_key(l) {
            let cells = l.cells(leds::COUGAR, 256);
            let parts = leds::COUGAR_ALL.chunks(14);
            let last = parts.len() - 1;
            return parts
                .enumerate()
                .flat_map(|(i, ids)| {
                    let flag = if i == 0 { 1 } else if i == last { 3 } else { 2 };
                    let data: Vec<u8> = ids.iter().flat_map(|id| { let [r, g, b] = l.dimmed(cells[*id as usize]); [*id, r, g, b] }).collect();
                    [Write(packet(65, &[(1, &[0x14, 0x2c, 0x0b, 0, 0xff, 100, 0, flag]), (9, &data)])), Wait(1)]
                })
                .collect();
        }
        let code = l.code();
        let random = l.colors.is_empty();
        let c = l.color();
        let kind = match (code, random) {
            (0 | 0x0c, _) | (_, false) => 0,
            (4 | 8, _) => 2,
            _ => 1,
        };
        let dir = if l.fx.flags & DIR != 0 { COUGAR_WAYS[l.sense() as usize] } else { 4 };
        let mut b = packet(65, &[(1, &[0x14, 0x2c, code, 0, l.pick([10, 5, 1]), l.bright(0, 100), kind, dir])]);
        let stops = if code == 4 && !random { [1, 2, 8, 2, 1].map(|d| c.map(|v| v / d)).to_vec() } else { vec![c] };
        match code {
            2 | 0x0c => {}
            4 | 5 | 7 => {
                b[9] = if code == 4 { 2 } else { 0 };
                b[10] = stops.len() as u8;
                for (i, s) in stops.iter().enumerate() {
                    b[11 + 4 * i] = (i as u8 + 1) * (100 / stops.len() as u8);
                    b[12 + 4 * i..15 + 4 * i].copy_from_slice(s);
                }
            }
            _ => b[10..13].copy_from_slice(&c),
        }
        vec![Write(b)]
    },
};

/// The closest of red, green, blue, yellow, magenta, cyan and white, from 1. Black is 0.
fn seven(c: Rgb) -> u8 {
    let max = c.into_iter().max().unwrap_or(0);
    let bits = c.map(|v| (max > 0 && v as u16 * 2 > max as u16) as u8);
    [0, 1, 2, 4, 3, 5, 6, 7][(bits[0] | bits[1] << 1 | bits[2] << 2) as usize]
}

pub const ZET: &Plain = &Plain {
    effects: &[
        &[
            fx("off", "Off", 1, 0, 0),
            fx("static", "Static", 2, 1, 0),
            fx("keys", "Per key", 0x1c, 0, KEYS),
            fx("rain", "Rain", 9, 0, SPEED),
            fx("spectrum", "Spectrum", 0x0a, 0, SPEED),
            fx("rainbow", "Rainbow", 0x0b, 0, SPEED),
            fx("vortex", "Vortex", 0x0c, 0, SPEED),
            fx("center", "Center wave", 0x0d, 0, SPEED),
            fx("traffic", "Traffic", 0x0e, 0, SPEED),
            fx("cross", "Cross wave", 0x0f, 0, SPEED),
            fx("gradient", "Gradient", 0x15, 0, SPEED),
        ],
        &both!("breathing", "Breathing", 3, SPEED),
        &both!("reactive", "Reactive", 4, SPEED),
        &both!("raindrop", "Reactive raindrops", 5, SPEED),
        &both!("ripple", "Reactive ripple", 6, SPEED),
        &both!("laser", "Reactive laser", 7, SPEED),
        &both!("wave", "Ripple", 8, SPEED),
    ],
    leds: leds::ZET,
    dims: true,
    encode: |l| {
        let header = |speed: u8, bright: u8, color: u8| [4, 0xae, 1, 0, 0, l.fx.code, speed, bright, color];
        let bright = l.bright(0, 4);
        if by_key(l) {
            let cells = l.cells(leds::ZET, 125);
            // Positions without a light.
            const GAPS: [usize; 21] = [1, 17, 18, 19, 20, 75, 77, 78, 79, 83, 85, 96, 98, 100, 108, 109, 111, 112, 113, 116, 123];
            let all: Vec<usize> = (0..125).filter(|i| !GAPS.contains(i)).collect();
            return all
                .chunks(12)
                .flat_map(|part| {
                    let mut data: Vec<u8> = part.iter().flat_map(|i| [0x80 + *i as u8, cells[*i][0], cells[*i][1], cells[*i][2]]).collect();
                    if part.len() < 12 {
                        data.push(0xff);
                    }
                    [Write(packet(65, &[(0, &header(2, bright, 0xff)), (9, &data)])), Wait(12)]
                })
                .collect();
        }
        let color = seven(l.color());
        let (color, bright) = match l.fx.code {
            2 if color == 0 => (0, 0),
            2 => (color - 1, bright),
            _ => (color, bright),
        };
        vec![Write(packet(65, &[(0, &header(l.pick([0, 2, 4]), bright, color))])), Wait(12)]
    },
};

pub const XPG: &Plain = &Plain {
    effects: ONLY_KEYS,
    leds: leds::XPG,
    dims: false,
    encode: |l| {
        let data: Vec<u8> = l.cells(leds::XPG, 126).iter().flat_map(|[r, g, b]| [100, *r, *g, *b]).collect();
        let mut out = vec![Write(packet(265, &[(0, &[7, 0xea])])), Wait(2)];
        for (i, part) in data.chunks(256).enumerate() {
            out.extend([Write(packet(265, &[(0, &[7, 0xa3, 8, 0, i as u8]), (6, part)])), Wait(2)]);
        }
        out
    },
};

pub const POSEIDON: &Plain = &Plain {
    effects: &[&[
        STATIC,
        fx("keys", "Per key", 0, 0, KEYS),
        fx("wave", "Wave", 3, 0, SPEED | DIR),
        fx("ripple", "Reactive ripple", 4, 0, 0),
        fx("reactive", "Reactive", 1, 0, 0),
    ]],
    leds: leds::POSEIDON,
    dims: true,
    encode: |l| {
        let mut out = vec![];
        if l.fx.code == 0 {
            let cells = l.cells(leds::POSEIDON, 130);
            for i in 0..3 {
                // Positions count from the start of the report and the first eight belong to no key.
                out.extend([Feature(packet(264, &[(8, &channel(&cells, i)[8..]), (0, &[7, 9, 1, i as u8 + 1])])), Wait(10)]);
            }
        }
        let set = [1, 0, l.way([0, 1]), 0, l.fx.code, l.bright(0, 4), 0, 0, 8, 0, l.pick([0x10, 0x0a, 5]), 0x50];
        out.extend([Feature(packet(264, &[(0, &[7, 2, 1]), (8, &set)])), Wait(200)]);
        out
    },
};

pub const KEYROX: &Plain = &Plain {
    effects: &[
        &[
            fx("static", "Static", 1, 1, 0),
            fx("keys", "Per key", 0x0c, 0, KEYS),
            fx("wave", "Wave", 0, 0, SPEED | DIR),
            fx("wave-vertical", "Vertical wave", VERTICAL, 0, SPEED | DIR),
            fx("winnower", "Winnower", 5, 0, SPEED | DIR),
            fx("spectrum", "Spectrum", 7, 0, SPEED),
            fx("rotate", "Rotate", 0x0a, 0, SPEED | DIR),
        ],
        &both!("breathing", "Breathing", 2, SPEED),
        &both!("heartbeat", "Heartbeat", 3, SPEED),
        &both!("point", "Point", 4, SPEED),
        &both!("stars", "Starlight", 6, SPEED),
        &both!("flower", "Flower", 8, SPEED),
        &both!("shoot", "Shoot", 9, SPEED),
        &both!("ripple", "Ripple", 0x0b, SPEED),
    ],
    leds: leds::KEYROX,
    dims: true,
    encode: |l| {
        let code = l.code();
        let data = if by_key(l) {
            let bright = l.bright(0, 0xff);
            let cells: Vec<u8> = l.cells(leds::KEYROX, 107).iter().flat_map(|[r, g, b]| [*r, *g, *b, bright]).collect();
            packet(521, &[(5, &[0xb0, 1, 7]), (9, &cells)])
        } else {
            let mut set = l.pick([0, 2, 4]);
            // Keyboard colors instead of one, or direction.
            set += match code {
                0 => l.sense() << 4,
                5 | 0x0a => l.way([0xa0, 0xb0]),
                _ if l.colors.is_empty() => 0x80,
                _ => 0,
            };
            let mut b = packet(521, &[(5, &[9, 0, 5, code, l.bright(0, 0x7f), 0xff, set, 0xff])]);
            if let Some(c) = l.colors.first() {
                b[12..15].copy_from_slice(c);
            }
            b
        };
        vec![Feature(packet(521, &[(5, &[1, 0, 4, 0, code])])), Wait(10), Feature(data), Wait(10)]
    },
};

pub const DARK_PROJECT: &Plain = &Plain {
    effects: ONLY_KEYS,
    leds: leds::DARK_PROJECT,
    dims: false,
    encode: |l| {
        let cells = l.cells(leds::DARK_PROJECT, 102);
        let [r, g, b] = [0, 1, 2].map(|i| channel(&cells, i));
        vec![Write(packet(256, &[(0, &[8, 7]), (5, &r), (107, &g)])), Write(packet(256, &[(0, &[8, 7, 0, 1]), (5, &b)]))]
    },
};

/// Per-key color on Winbond chips: eight reports of 18 lights.
fn winbond_keys(order: u8, cells: &[Rgb]) -> Vec<Step> {
    cells.chunks(18).enumerate().map(|(i, c)| Write(packet(64, &[(0, &[1, order, 0, 0, i as u8, 3 * c.len() as u8]), (6, &c.concat())]))).collect()
}

pub const WINBOND: &Plain = &Plain {
    effects: &[&[
        STATIC,
        fx("keys", "Per key", 0x0a, 0, KEYS),
        fx("spectrum", "Neon", 3, 2, SPEED),
        fx("breathing", "Breathing", 1, 2, SPEED),
        fx("wave", "Wave", 2, 2, SPEED | DIR),
        fx("wave-vertical", "Vertical wave", VERTICAL | 2, 2, SPEED | DIR),
        fx("snake", "Snake", 5, 2, SPEED | DIR),
        fx("aurora", "Reactive aurora", 7, 2, SPEED | DIR),
        fx("ripple", "Reactive ripple", 8, 2, SPEED),
        fx("reactive", "Reactive", 6, 2, SPEED),
    ]],
    leds: leds::WINBOND,
    dims: true,
    encode: |l| {
        let code = l.code();
        let dir = match code {
            2 => l.sense(),
            5 => l.way([6, 7]),
            7 => l.way([4, 5]),
            _ => 0,
        };
        let a = l.colors.first().copied().unwrap_or(if by_key(l) { [0, 0, 255] } else { [255, 0, 0] });
        let z = l.colors.get(1).copied().unwrap_or_default();
        let set = [1, 7, 0, 0, 0, 0x0e, code, l.bright(0, 4), l.pick([0, 2, 4])];
        let mut out = vec![Write(packet(64, &[(0, &set), (9, &a), (12, &z), (15, &[dir, l.colors.is_empty() as u8])]))];
        if by_key(l) {
            // Its maximum per channel is 0xc1.
            let cells: Vec<Rgb> = l.cells(leds::WINBOND, 132).iter().map(|c| c.map(|v| (v as u16 * 0xc1 / 0xff) as u8)).collect();
            out.extend(winbond_keys(9, &cells));
        }
        out
    },
};

pub const WITMOD: &Plain = &Plain {
    effects: &[&[
        STATIC,
        fx("keys", "Per key", 0x0a, 0, KEYS),
        fx("wave", "Wave", 2, 2, SPEED | DIR),
        fx("wave-vertical", "Vertical wave", VERTICAL | 2, 2, SPEED | DIR),
        fx("breathing", "Breathing", 3, 2, SPEED),
        fx("radar", "Radar", 4, 2, SPEED | DIR),
        fx("star", "Reactive star", 6, 2, SPEED),
        fx("line", "Reactive line", 7, 2, SPEED | DIR),
        fx("ripple", "Reactive ripple", 8, 2, SPEED),
        fx("stars", "Starlight", 9, 2, SPEED),
        fx("cross", "Reactive cross", 0x0b, 2, SPEED),
        fx("bars", "Reactive bars", 0x0c, 2, DIR),
        fx("ripple-random", "Random ripple", 0x0e, 2, SPEED),
        fx("running", "Running line", 0x0f, 2, SPEED | DIR),
        fx("fireworks", "Reactive fireworks", 0x10, 2, SPEED),
    ]],
    leds: leds::WINBOND,
    dims: true,
    encode: |l| {
        let code = l.code();
        let dir = match code {
            2 => l.sense(),
            4 | 0x0f => l.way([7, 6]),
            7 => l.way([4, 5]),
            0x0c => l.way([2, 3]),
            _ => 0,
        };
        let random = l.colors.is_empty() && !by_key(l);
        let z = l.colors.get(1).copied().unwrap_or_default();
        let set = [1, 7, 0, 0, 0, 0, code, l.bright(0, 4), l.pick([0, 2, 4])];
        let mut out = vec![Write(packet(64, &[(0, &set), (9, &l.color()), (12, &z), (15, &[dir, random as u8])])), Wait(10)];
        if by_key(l) {
            out.extend(winbond_keys(0x0f, &l.cells(leds::WINBOND, 132)));
            out.push(Wait(10));
        }
        out
    },
};

pub const MOUNTAIN: &Plain = &Plain {
    effects: &[&[
        fx("off", "Off", 0x0c, 0, 0),
        STATIC,
        fx("keys", "Per key", 0x0a, 0, KEYS),
        fx("wave", "Wave", 4, 2, SPEED | DIR),
        fx("wave-vertical", "Vertical wave", VERTICAL | 4, 2, SPEED | DIR),
        fx("tornado", "Tornado", 7, 0, SPEED | DIR),
        fx("tornado-color", "Tornado, one color", 7, 1, SPEED | DIR),
        fx("breathing", "Breathing", 1, 2, SPEED),
        fx("reactive", "Reactive", 3, 1, SPEED),
        fx("matrix", "Matrix", 9, 1, SPEED),
    ]],
    leds: leds::MOUNTAIN,
    dims: true,
    encode: |l| {
        let code = l.code();
        let bright = l.bright(0, 100);
        // The keyboard numbers the effects differently when selecting them.
        let mode = match code { 4 => 1, 7 => 2, 1 => 3, 3 => 4, 9 => 5, 0x0a => 6, 0x0c => 8, _ => 0 };
        let mut out = vec![Write(packet(65, &[(1, &[0x14, 0, 0, 0, 1, mode])])), Wait(200)];
        if by_key(l) {
            let mut start = vec![0xff; 65];
            start[..5].copy_from_slice(&[0, 0x14, 0x2c, 0x0a, 0]);
            start[6] = bright;
            out.extend([Write(start), Wait(10)]);
            for (i, part) in l.cells(leds::MOUNTAIN, 126).concat().chunks(57).enumerate() {
                out.extend([Write(packet(65, &[(1, &[0x14, 0x2c, 0, 1, i as u8, bright]), (8, part)])), Wait(5)]);
            }
            for i in 0..3 {
                out.extend([Write(packet(65, &[(1, &[0x14, 0xa0, i])])), Wait(10)]);
            }
            return out;
        }
        let speed = match code {
            0 | 0x0c => 0xff,
            4 | 7 => l.pick([10, 8, 6]),
            9 => l.pick([20, 10, 0]),
            _ => l.pick([5, 3, 0]),
        };
        let dir = if code == 7 { l.way([9, 0x0a]) } else { COUGAR_WAYS[l.sense() as usize] };
        let one = |c: Rgb| [&[1, 100][..], &c, &[0xff]].concat();
        // From byte 7 on.
        let rest = match (code, &l.colors[..]) {
            (0x0c, _) => vec![0xff; 3],
            (4 | 7, []) => vec![2, dir, 2, 0, 0xff, 0, 0, 0, 0xff],
            (4 | 7, [c]) => [&[0, dir, 0][..], &one(*c)].concat(),
            (4 | 7, [a, z, ..]) => [&[0, dir, 2, 4, 0x19][..], a, &[0x32], z, &[0x4b], a, &[0x64], z].concat(),
            (1, []) => vec![2, 0xff, 0xff],
            (1, [a, z, ..]) => [&[0x10, 0xff, 0xff][..], a, z].concat(),
            // On press effects, the background stays off.
            _ => [&[0, 0xff, 0xff][..], &l.color()].concat(),
        };
        let bright = if code == 0x0c { 100 } else { bright };
        out.extend([Write(packet(65, &[(1, &[0x14, 0x2c, code, 0, speed, bright]), (7, &rest)])), Wait(10)]);
        out
    },
};

pub const THOR: &Plain = &Plain {
    effects: &[
        &[
            fx("off", "Off", 0x10, 0, 0),
            fx("static", "Static", 0x13, 1, 0),
            fx("keys", "Per key", 0x13, 0, KEYS),
            fx("rotation", "Rotation", 6, 0, SPEED | DIR),
            fx("blossoms", "Blossoms", 3, 0, SPEED),
            fx("wave", "Rainbow wave", 4, 0, SPEED),
            fx("reactive-rainbow", "Reactive rainbow", 8, 0, SPEED),
        ],
        &both!("breathing", "Breathing", 1, SPEED),
        &both!("neon", "Neon", 0x0d, SPEED),
        &both!("raindrops", "Raindrops", 0x11, SPEED),
        &both!("reactive", "Reactive", 0x0f, SPEED),
        &both!("snake", "Snake", 0x0a, SPEED),
        &both!("stars", "Starlight", 0x0e, SPEED),
        &both!("tornado", "Tornado", 0x0c, SPEED),
    ],
    leds: leds::THOR,
    dims: true,
    encode: |l| {
        let send = |data: &[u8]| Feature(packet(8, &[(0, &[0x0a]), (1, data)]));
        let mode = |code: u8, bright: u8, speed: u8, color: u8| [send(&[3, 1]), send(&[0x0a, code, bright, speed, color])];
        let bright = l.bright(0, 4);
        match l.fx.code {
            0x10 => mode(0x10, 0, 2, 7).to_vec(),
            0x13 => {
                let cells = l.cells(leds::THOR, 256);
                let light = |at: u8, [r, g, b]: Rgb| send(&[0x0c, 1, at, r, g, b]);
                let mut out = mode(0x13, bright, 2, 7).to_vec();
                out.extend(leds::THOR.iter().map(|(_, at)| light(*at, cells[*at as usize])));
                // The Fn key, and the end.
                out.extend([light(0x7d, l.color()), light(0x89, [0; 3])]);
                out
            }
            code => {
                let color = if l.colors.is_empty() { 7 } else { seven(l.color()).max(1) - 1 };
                mode(l.way([code, if code == 6 { 9 } else { code }]), bright, l.pick([0, 2, 4]), color).to_vec()
            }
        }
    },
};

pub const CERBERUS: &Plain = &Plain {
    effects: &[&[
        STATIC,
        fx("keys", "Per key", 7, 0, KEYS),
        fx("breathing", "Breathing", 1, 1, 0),
        fx("reactive", "Reactive", 2, 1, 0),
        fx("explosion", "Reactive explosion", 3, 1, 0),
        fx("spectrum", "Color cycle", 4, 0, 0),
        fx("wave", "Rainbow wave", 6, 0, DIR),
    ]],
    leds: leds::CERBERUS,
    dims: true,
    encode: |l| {
        let send = |data: &[u8]| Feature(packet(8, &[(0, &[7]), (1, data)]));
        let [r, g, b] = if by_key(l) { [0; 3] } else { l.color() };
        let way = if by_key(l) { 1 } else { l.back as u8 };
        let mut out = vec![send(&[3, 1])];
        if by_key(l) {
            // Every key fixed, none breathing.
            out.extend((0..4).map(|i| send(&[0x0e, 1, i])));
        }
        out.extend([send(&[0x0a, 1, l.fx.code, way]), send(&[0x0b, 1, l.fx.code, r, g, b]), send(&[0x0c, 1, l.bright(0, 4)])]);
        if by_key(l) {
            let cells = l.cells(leds::CERBERUS, 256);
            out.extend(leds::CERBERUS.iter().map(|(_, at)| (*at, cells[*at as usize])).chain([(0x7d, [0; 3]), (255, [0; 3])]).map(|(at, [r, g, b])| send(&[0x0d, 1, at, r, g, b])));
        }
        out
    },
};

pub const SAGARIS: &Plain = &Plain {
    effects: &[&[fx("off", "Off", 0, 0, 0), fx("static", "Static", 1, 1, 0), fx("breathing", "Breathing", 4, 1, SPEED), fx("reactive", "Reactive", 5, 1, SPEED), fx("laser", "Laser", 7, 1, SPEED)]],
    leds: &[],
    dims: true,
    encode: |l| {
        let send = |data: &[u8]| Write(packet(65, &[(0, &[6, 0x0b]), (2, data)]));
        let [r, g, b] = l.color().map(|v| v / 16);
        // These go through seven colors.
        let colors = match l.fx.code {
            0 => 0,
            4 | 7 => 7,
            _ => 1,
        };
        let mut out: Vec<Step> = (0..colors).map(|i| send(&[4, 0, i, r, g, b])).collect();
        out.extend([Drain, send(&[1, l.fx.code, l.bright(0, 3), l.pick([0, 2, 3])]), Reply(20)]);
        out
    },
};

pub const B820R: &Plain = &Plain {
    effects: ONLY_KEYS,
    leds: leds::B820R,
    dims: false,
    encode: |l| {
        let cells = l.cells(leds::B820R, 104);
        let send = |at: usize, data: &[u8], order: u8| Feature(packet(64, &[(0, &[7, 3, 6, order]), (at, data)]));
        let mut out = vec![send(0, &[], 1), send(8, &[1], 0)];
        for i in 0..3 {
            out.extend(channel(&cells, i).chunks(58).enumerate().map(|(n, part)| send(6, part, 7 + 2 * i as u8 + n as u8)));
        }
        out
    },
};

pub const HORDE: &Plain = &Plain {
    effects: &[&[STATIC]],
    leds: &[],
    dims: false,
    encode: |l| {
        let mut b = [vec![0x18, 24, 0xff, 0xff], l.color().repeat(6)].concat();
        let sum = b.iter().map(|v| *v as u16).sum::<u16>();
        b.extend(sum.to_le_bytes());
        vec![Feature(packet(8, &[(0, &[0x13, 8, 1])])), Feature(b)]
    },
};
