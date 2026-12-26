// SPDX-FileCopyrightText: 2026 Marek Pokropiński
// SPDX-FileCopyrightText: 2026 OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Laptop keyboards: four-zone Lenovo Legion and IdeaPad Gaming, ASUS ROG, Clevo, MSI and Acer Nitro.

use super::{*, Step::*};

pub const LENOVO: &Plain = &Plain {
    effects: &[&[
        fx("static", "Static", 1, 1, 0),
        fx("breathing", "Breathing", 3, 1, SPEED),
        fx("wave", "Wave", 4, 0, SPEED | DIR),
        fx("spectrum", "Spectrum", 6, 0, SPEED),
    ]],
    leds: &[],
    dims: true,
    encode: |l| {
        let mut b = packet(33, &[(0, &[0xcc, 0x16, l.fx.code, l.pick([1, 2, 4]).max(1), l.bright(1, 2)]), (5, &l.color().repeat(4))]);
        if l.fx.flags & DIR != 0 {
            b[l.way([18, 19]) as usize] = 1;
        }
        vec![Feature(b)]
    },
};

/// Without the switch-on and sleep lights, which need the model of the laptop. An effect that a laptop lacks changes nothing.
pub const ROG: &Plain = &Plain {
    effects: &[
        &[fx("static", "Static", 0, 1, 0)],
        &both!("breathing", "Breathing", 1, SPEED),
        &[
            fx("spectrum", "Spectrum", 2, 0, SPEED),
            fx("rainbow", "Rainbow wave", 3, 0, SPEED | DIR),
            fx("rainbow-vertical", "Vertical rainbow wave", VERTICAL | 3, 0, SPEED | DIR),
            fx("starlight", "Starlight", 4, 2, SPEED),
            fx("rain", "Rain", 5, 0, SPEED),
        ],
        &both!("reactive", "Reactive", 6, SPEED),
        &both!("reactive-laser", "Reactive laser", 7, SPEED),
        &both!("reactive-ripple", "Reactive ripple", 8, SPEED),
        &both!("flash", "Flash", 0x0a, SPEED),
        &[fx("comet", "Comet", 0x0b, 1, SPEED | DIR), fx("dash", "Flash and dash", 0x0c, 1, SPEED | DIR)],
    ],
    leds: &[],
    dims: true,
    encode: |l| {
        let second = l.colors.get(1).copied().unwrap_or_default();
        let random = if l.colors.is_empty() && matches!(l.code(), 1 | 4 | 6..=8 | 0x0a) { 0xff } else { 0 };
        let speed = l.pick([0xe1, 0xeb, 0xf5]);
        let effect = [&[0x5d, 0xb3, 0, l.code()][..], &l.color(), &[speed, l.sense(), random], &second].concat();
        [&effect[..], &[0x5d, 0xb4], &[0x5d, 0xba, 0xc5, 0xc4, l.bright(0, 3)]].map(|b| Feature(packet(64, &[(0, b)]))).into()
    },
};

/// The source always asks for random colors, although it offers to choose one: it is not offered here.
pub const CLEVO_8291: &Plain = &Plain {
    effects: &[&[
        fx("off", "Off", 0, 0, 0),
        fx("static", "Static", 0x33, 1, 0),
        fx("keys", "Per key", 0x33, 0, KEYS),
        fx("breathing", "Breathing", 2, 0, SPEED),
        fx("wave", "Wave", 3, 0, SPEED | DIR),
        fx("wave-vertical", "Vertical wave", VERTICAL | 3, 0, SPEED | DIR),
        fx("reactive", "Reactive", 4, 0, SPEED),
        fx("rainbow", "Rainbow", 5, 0, SPEED),
        fx("ripple", "Reactive ripple", 6, 0, SPEED),
        fx("marquee", "Running line", 9, 0, SPEED),
        fx("raindrops", "Raindrops", 0x0a, 0, SPEED),
        fx("aurora", "Aurora", 0x0e, 0, SPEED),
        fx("spark", "Reactive fireworks", 0x11, 0, SPEED),
    ]],
    leds: leds::CLEVO_8291,
    dims: true,
    encode: |l| {
        const COLUMNS: usize = 21;
        let order = |b: &[u8]| Feature(packet(8, &[(0, b)]));
        let bright = l.bright(0, 0x32);
        match l.code() {
            0 => vec![order(&[8, 1])],
            0x33 => {
                let mut out = vec![order(&[8, 2, 0x33, 0, bright])];
                for (row, cells) in (0..).zip(l.cells(leds::CLEVO_8291, 6 * COLUMNS).chunks(COLUMNS)) {
                    let data: Vec<u8> = [2, 1, 0].iter().flat_map(|i| cells.iter().map(|c| c[*i])).collect();
                    out.extend([order(&[0x16, 0, row]), Write(packet(65, &[(2, &data)]))]);
                }
                out
            }
            code => vec![order(&[8, 2, code, l.pick([10, 5, 0]), bright, 8, if code == 3 { l.sense() + 1 } else { 0 }])],
        }
    },
};

pub const CLEVO_829X: &Plain = &Plain {
    effects: &[
        &[fx("off", "Off", 0, 0, 0), fx("static", "Static", 1, 1, 0), fx("keys", "Per key", 1, 0, KEYS), fx("spectrum", "Spectrum", 2, 0, SPEED)],
        &both!("wave", "Wave", 4, SPEED | DIR),
        &both!("wave-vertical", "Vertical wave", VERTICAL | 4, SPEED | DIR),
        &both!("snake", "Snake", 0x0b, SPEED),
        &both!("breathing", "Breathing", 0x0a, SPEED),
        &both!("flash", "Flash", 0x0c, SPEED),
        &[fx("random", "Random colors", 9, 0, SPEED)],
    ],
    leds: leds::CLEVO_829X,
    dims: true,
    encode: |l| {
        let order = |b: &[u8]| Feature(packet(6, &[(0, &[0xcc]), (1, b)]));
        let custom = |command, slot: u8| match l.colors[..] {
            [[r, g, b], ..] => order(&[command, 0xa1 + slot, r, g, b]),
            [] => order(&[command, 0x71 + slot]),
        };
        let shine = order(&[9, l.bright(0, 10), l.pick([0, 5, 10])]);
        let whole = |command| match l.colors[..] {
            [[r, g, b], ..] => order(&[command, 0xaa, r, g, b]),
            [] => order(&[command]),
        };
        match l.code() {
            0 => vec![order(&[9])],
            // First it clears what there was.
            1 => {
                let cells = l.cells(leds::CLEVO_829X, 256);
                let lights = (0..6u8).flat_map(|row| (0..20).map(move |column| row << 5 | column));
                [order(&[0, 0x0c]), shine].into_iter().chain(lights.map(|n| { let [r, g, b] = cells[n as usize]; order(&[1, n, r, g, b]) })).collect()
            }
            4 => vec![order(&[0, 4]), custom(0x15, [6, 7, 4, 5][l.sense() as usize]), shine],
            0x0b => vec![order(&[0, 0x0b]), custom(0x16, 0), shine],
            0x0a => vec![whole(0x0a), shine],
            0x0c => vec![whole(0x0b), shine],
            code => vec![order(&[0, code]), shine],
        }
    },
};

/// The keyboard keeps the colors as long as it has power.
pub const MSI: &Plain = &Plain {
    effects: &[&[fx("off", "Off", 0, 0, 0), fx("static", "Static", 0, 1, 0), fx("keys", "Per key", 0, 0, KEYS)]],
    leds: leds::MSI_LAPTOP,
    dims: false,
    encode: |l| {
        let cells = l.cells(leds::MSI_LAPTOP, 256);
        let parts = leds::MSI_LAPTOP.chunks(64);
        parts
            .map(|part| {
                // The keyboard skips the lights with number 0xff.
                let mut b = packet(525, &[(0, &[0, 0x0c, 0, 0x66])]);
                b[5..].iter_mut().step_by(4).for_each(|n| *n = 0xff);
                for (n, (_, led)) in part.iter().enumerate() {
                    let [r, g, blue] = cells[*led as usize];
                    b[5 + 4 * n..][..4].copy_from_slice(&[*led, r, g, blue]);
                }
                Feature(b)
            })
            .collect()
    },
};

/// Without a chosen color, those of the rainbow.
fn chosen(l: &Look) -> &[Rgb] {
    if l.colors.is_empty() { &RAINBOW } else { &l.colors }
}

pub const MSI_ONE_ZONE: &Plain = &Plain {
    effects: &[&[
        fx("off", "Off", 0, 0, 0),
        fx("static", "Static", 1, 1, 0),
        fx("breathing", "Breathing", 2, 2, SPEED),
        fx("flash", "Flash", 3, 2, SPEED),
        fx("double-flash", "Double flash", 4, 2, SPEED),
        fx("shift", "Color shift", 5, 2, SPEED),
        fx("morph", "Morph", 6, 2, SPEED),
    ]],
    leds: &[],
    dims: true,
    encode: |l| {
        let colors = chosen(l);
        let (bright, count) = if l.fx.code == 0 { (0, 0) } else { (l.bright(0, 10), colors.len()) };
        vec![Feature(packet(64, &[(0, &[2, 0, l.fx.code, l.pick([0, 1, 2]), bright, count as u8]), (6, &colors[..count].concat())]))]
    },
};

pub const MSI_FOUR_ZONES: &Plain = &Plain {
    effects: &[&[
        fx("off", "Off", 0, 0, 0),
        fx("static", "Static", 1, 1, 0),
        fx("breathing", "Breathing", 2, 2, SPEED),
        fx("shift", "Color shift", 3, 2, SPEED),
        fx("wave", "Color wave", 4, 2, SPEED | DIR),
    ]],
    leds: &[],
    dims: true,
    encode: |l| {
        let colors = if l.fx.code == 0 { &[] } else { chosen(l) };
        // Hundredths of a second that the effect lasts.
        let time = [1200u16, 750, 300][l.speed].to_be_bytes();
        let mut b = packet(64, &[(0, &[2, 2, l.fx.code, time[1], time[0], 0, 0, 0x0f, 1, l.back as u8])]);
        // Each color has its moment, in percent, and the last one is the first again.
        for (n, c) in colors.iter().chain(colors.first()).enumerate() {
            b[10 + 4 * n] = (n * 100 / colors.len()) as u8;
            b[11 + 4 * n..][..3].copy_from_slice(&l.dimmed(*c));
        }
        vec![Feature(packet(64, &[(0, &[2, 1, 15])])), Feature(b)]
    },
};

/// What an Acer keyboard reports about itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    id: u8,
    zones: u8,
    speed: u8,
    /// Supported effects, one bit each; 0 if not reported.
    modes: u32,
}

pub const NITRO: Target = Target { id: 0x21, zones: 4, speed: 9, modes: 0x07fb };

const ACER: &[Fx] = &[
    fx("off", "Off", 1, 0, 0),
    fx("static", "Static", 2, 1, 0),
    fx("breathing", "Breathing", 4, 1, SPEED),
    fx("spectrum", "Spectrum", 5, 0, SPEED),
    fx("wave", "Wave", 7, 0, SPEED | DIR),
    fx("shifting", "Shifting", 8, 0, SPEED),
    fx("zoom", "Zoom", 9, 0, SPEED),
    fx("meteor", "Meteor", 0x0a, 0, SPEED),
    fx("twinkling", "Twinkle", 0x0b, 0, SPEED),
];

pub fn acer_effects(t: Target) -> Vec<Fx> {
    ACER.iter().filter(|f| t.modes == 0 || t.modes >> (f.code - 1) & 1 != 0).copied().collect()
}

pub fn acer(t: Target, l: &Look) -> Vec<Step> {
    let [r, g, b] = l.color();
    let zones = (((1u32 << t.zones) - 1) as u16).to_le_bytes();
    let speed = l.pick([1, t.speed.div_ceil(2), t.speed]);
    vec![Feature(vec![0xa4, t.id, l.fx.code, l.bright(0, 100), speed, l.way([1, 2]), r, g, b, zones[0], zones[1]])]
}

/// The part with more than one zone is the keyboard; the others are the lid and the logo.
pub fn acer_target(io: &impl Port) -> Target {
    let mut list = [0xa1, 0, 0, 0, 0];
    if !io.get_feature(&mut list).is_ok_and(|n| n >= 5) {
        return NITRO;
    }
    list[2..2 + list[1].min(3) as usize]
        .iter()
        .filter(|id| **id != 0)
        .filter_map(|id| {
            let mut b = [0xa3, 0, 0, 0, 0, 0, 0, 0, 0];
            io.feature(&[0xa2, *id]).ok()?;
            let ok = io.get_feature(&mut b).is_ok_and(|n| n >= 9) && b[1] == *id && (2..=16).contains(&b[4]);
            ok.then(|| Target { id: *id, zones: b[4], speed: b[3].max(1), modes: u32::from_le_bytes([b[5], b[6], b[7], b[8]]) })
        })
        .next()
        .unwrap_or(NITRO)
}
