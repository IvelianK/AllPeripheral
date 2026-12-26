// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! ASUS ROG and TUF Gaming.

use super::{*, Step::*};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Classic,
    Modern,
    /// Falchion Ace 75 HE: one color per effect.
    Ace,
    /// The wave takes three packets.
    ScopeII,
    K1,
    K5,
}

pub fn effects(k: Kind) -> Vec<Fx> {
    let zones = matches!(k, Kind::K1 | Kind::K5);
    let two = if k == Kind::Ace { 1 } else { 2 };
    let mut out = vec![fx("static", "Static", 0, 1, 0), fx("breathing", "Breathing", 1, if zones { 1 } else { two }, SPEED), fx("spectrum", "Spectrum", 2, 0, SPEED)];
    if k != Kind::K1 {
        out.push(fx("wave", "Wave", 4, 0, SPEED | DIR));
    }
    if !zones {
        out.extend([
            fx("reactive", "Reactive", 3, two, SPEED),
            fx("ripple", "Reactive ripple", 5, 0, SPEED),
            fx("ripple-color", "Reactive ripple, one color", 5, 1, SPEED),
            fx("starlight", "Starlight", 6, two, SPEED),
            fx("rain", "Rain", 9, two, SPEED),
        ]);
    }
    if !zones && k != Kind::Ace {
        out.push(fx("current", "Stream", 8, 2, SPEED));
    }
    if matches!(k, Kind::Classic | Kind::Modern) {
        out.push(fx("quicksand", "Quicksand", 7, 0, SPEED | DIR));
    }
    out
}

/// Each color with the percentage of the travel where it ends.
fn stops(colors: &[Rgb]) -> Vec<u8> {
    let each = 100.0 / colors.len() as f32;
    colors.iter().enumerate().flat_map(|(i, c)| if *c == [0; 3] { [0; 4] } else { [(each * (i + 1) as f32) as u8, c[0], c[1], c[2]] }).collect()
}

pub fn encode(k: Kind, l: &Look) -> Vec<Step> {
    let mode = l.fx.code;
    let speeds = match k {
        Kind::K1 => [0, 1, 2],
        Kind::Classic => [15, 8, 0],
        // It counts as a duration: more crawls and less is too fast.
        Kind::Ace => [90, 27, 8],
        _ => [255, 30, 0],
    };
    let path = matches!(mode, 4 | 5);
    let color_mode = match mode {
        1 | 3 | 6 | 8 | 9 if matches!(k, Kind::K1 | Kind::K5) => 0,
        1 | 3 | 6 | 8 | 9 if l.colors.is_empty() => 1,
        1 | 3 | 6 | 8 | 9 if l.colors.get(1) != Some(&[0; 3]) => 16,
        _ => 0,
    };
    let dir = match mode {
        4 => l.way([4, 0]),
        7 => l.way([2, 6]),
        _ => 0,
    };
    let colors = match mode {
        4 | 5 if l.colors.is_empty() => RAINBOW.to_vec(),
        7 => RAINBOW[..6].to_vec(),
        5 if k == Kind::ScopeII => l.colors.repeat(7),
        _ => l.colors.clone(),
    };
    let head = [mode, 0, l.pick(speeds), l.bright(0, 4) * 25, color_mode, dir];
    let order = |parts: &[(usize, &[u8])]| packet(65, &[&[(1, &[0x51, 0x2c][..])], parts].concat());
    let packets = match k {
        Kind::K5 if mode == 4 => {
            let numbered: Vec<u8> = colors[..5].iter().zip(1..).flat_map(|(c, n)| [n, c[0], c[1], c[2]]).collect();
            vec![order(&[(3, &head), (9, &[5]), (10, &numbered)])]
        }
        Kind::K1 | Kind::K5 => vec![order(&[(3, &head), (9, &colors.concat())])],
        Kind::ScopeII if path => {
            let s = stops(&colors);
            vec![order(&[(3, &head), (4, &[2]), (9, &[2, 7]), (11, &s[..8])]), order(&[(3, &[mode, 1]), (5, &s[8..24])]), order(&[(3, &[mode, 0]), (5, &s[24..])])]
        }
        _ if path => vec![order(&[(3, &head), (9, &[2, colors.len() as u8]), (11, &stops(&colors))])],
        _ => vec![order(&[(3, &head), (9, &[2]), (10, &colors.concat())])],
    };
    packets.into_iter().flat_map(|p| [Drain, Write(p), Reply(20)]).collect()
}
