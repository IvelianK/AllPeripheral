// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2021 Mola19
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
    /// Where its keypad is: 0 if there is none, 2 on the right and 3 on the left.
    Claymore(u8),
}

/// Light of each key. Empty if the source does not have it.
pub const fn leds(pid: u16) -> &'static [(u8, u8)] {
    match pid {
        0x1875 | 0x18cf | 0x18af | 0x194b | 0x18aa => leds::ASUS,
        0x19fe | 0x19fc | 0x18f8 | 0x1951 | 0x1b12 | 0x19f6 | 0x19f8 => leds::ASUS_SCOPE,
        0x190c | 0x1954 | 0x1a05 | 0x19d0 => leds::ASUS_TKL,
        0x1ab3 | 0x1ab5 => leds::ASUS_SCOPE2,
        0x1aae | 0x1b78 => leds::ASUS_96,
        0x1a83 | 0x1a85 => leds::ASUS_AZOTH,
        0x193c | 0x193e => leds::ASUS_FALCHION,
        0x1b30 | 0x1c5e => leds::ASUS_K3,
        0x184d => leds::ASUS_CLAYMORE,
        _ => &[],
    }
}

/// In these, a key of the ISO layout takes the place of another one of the ANSI layout. `release`: version declared over USB.
pub fn identify(k: Kind, table: &'static [(u8, u8)], release: u16, io: &impl Port) -> Proto {
    let ask = |order: [u8; 2]| -> Option<[u8; 2]> {
        let mut b = [0; 65];
        drain(io).and_then(|()| io.write(&packet(65, &[(1, &order)]))).and_then(|()| io.read(&mut b, 100)).ok().filter(|n| *n > 5)?;
        (b[..2] == order).then_some([b[4], b[5]])
    };
    match k {
        Kind::Claymore(_) => {
            let pad = ask([0x40, 0x60]).map_or(0, |[low, high]| high.wrapping_mul(2).wrapping_add(low));
            Proto::Asus(Kind::Claymore(if matches!(pad, 2 | 3) { pad } else { 0 }), if matches!(release >> 12, 2 | 3) { leds::ASUS_CLAYMORE_ISO } else { table })
        }
        _ if table == leds::ASUS_AZOTH && ask([0x12, 0x12]).is_some_and(|[region, _]| region == 2) => Proto::Asus(k, leds::ASUS_AZOTH_ISO),
        _ => Proto::Asus(k, table),
    }
}

pub fn effects(k: Kind, leds: &[(u8, u8)]) -> Vec<Fx> {
    let mut out = vec![fx("off", "Off", 0, 0, 0)];
    out.extend(stored(k));
    if !leds.is_empty() {
        out.insert(2, fx("keys", "Per key", 0, 0, KEYS));
    }
    out
}

/// Those the keyboard runs by itself.
fn stored(k: Kind) -> Vec<Fx> {
    if let Kind::Claymore(_) = k {
        return vec![fx("static", "Static", 0, 1, 0), fx("breathing", "Breathing", 1, 2, SPEED), fx("spectrum", "Spectrum", 2, 0, SPEED), fx("wave", "Wave", 4, 0, SPEED | DIR), fx("reactive", "Reactive", 3, 2, SPEED)];
    }
    let zones = matches!(k, Kind::K1 | Kind::K5);
    let two = if k == Kind::Ace { 1 } else { 2 };
    let mut out = vec![fx("static", "Static", 0, 1, 0), fx("breathing", "Breathing", 1, if zones { 1 } else { two }, SPEED), fx("spectrum", "Spectrum", 2, 0, SPEED)];
    out.push(fx("wave", "Wave", 4, 0, SPEED | DIR));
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

/// Sends each packet and waits for its answer.
fn exchange(packets: Vec<Vec<u8>>) -> Vec<Step> {
    packets.into_iter().flat_map(|p| [Drain, Write(p), Reply(20)]).collect()
}

fn claymore(pad: u8, table: &[(u8, u8)], l: &Look) -> Vec<Step> {
    let order = |data: &[u8]| packet(65, &[(1, data)]);
    if l.fx.flags & KEYS != 0 {
        // The keypad moves everything else when it is on the left.
        let at = |at: u8| match (pad, at) {
            (2, _) | (0, ..0x98) => Some(at),
            (3, 0x98..) => Some(at - 0x98),
            (3, _) => Some(at + 0x20),
            _ => None,
        };
        return exchange([vec![order(&[0x41, 1]), order(&[0x41, 3])], colors(table, l, at)].concat());
    }
    let mode = l.fx.code;
    let speed = match mode {
        1 => [254, 107, 0],
        2 => [254, 121, 0],
        3 => [254, 56, 0],
        _ => [254, 50, 0],
    };
    let random = matches!(mode, 1 | 3) && l.colors.is_empty();
    let mut b = order(&[0x51, 0x2c, 0, 0, mode, l.pick(speed), (random as u8) << 7 | l.way([0, 4]), 0xff, 0xff, if mode == 2 { 0x80 } else { 0xff }]);
    let colors = if mode == 4 { vec![[0xff; 3]] } else { l.colors.iter().map(|c| l.dimmed(*c)).collect() };
    b[11..11 + 3 * colors.len()].copy_from_slice(colors.as_flattened());
    (1..5).for_each(|i| b[5 + 12 * i] = 0xff);
    exchange(vec![order(&[0x41, 1]), b, order(&[0x51, 0x28, 0, 0, mode]), order(&[0x50, 0x55]), order(&[0x41, 0])])
}

/// The color of each key, 15 in each packet.
fn colors(table: &[(u8, u8)], l: &Look, at: impl Fn(u8) -> Option<u8>) -> Vec<Vec<u8>> {
    let cells = l.cells(table, 256);
    let all: Vec<u8> = table.iter().filter_map(|(_, led)| at(*led).map(|to| (to, l.dimmed(cells[*led as usize])))).flat_map(|(to, [r, g, b])| [to, r, g, b]).collect();
    all.chunks(60).map(|part| packet(65, &[(1, &[0xc0, 0x81, part.len() as u8 / 4]), (5, part)])).collect()
}

pub fn encode(k: Kind, table: &[(u8, u8)], l: &Look) -> Vec<Step> {
    if let Kind::Claymore(pad) = k {
        return claymore(pad, table, l);
    }
    if l.fx.flags & KEYS != 0 {
        return exchange(colors(table, l, Some));
    }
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
        Kind::K1 | Kind::K5 if mode == 4 => {
            let numbered: Vec<u8> = colors[..5].iter().zip(1..).flat_map(|(c, n)| [n, c[0], c[1], c[2]]).collect();
            if k == Kind::K1 {
                let head = [&[3], &head[1..]].concat();
                vec![order(&[(3, &head), (10, &numbered[16..])]), order(&[(3, &head), (10, &numbered[..16])])]
            } else {
                vec![order(&[(3, &head), (9, &[5]), (10, &numbered)])]
            }
        }
        Kind::K1 | Kind::K5 => vec![order(&[(3, &head), (9, &colors.concat())])],
        Kind::ScopeII if path => {
            let s = stops(&colors);
            vec![order(&[(3, &head), (4, &[2]), (9, &[2, 7]), (11, &s[..8])]), order(&[(3, &[mode, 1]), (5, &s[8..24])]), order(&[(3, &[mode, 0]), (5, &s[24..])])]
        }
        _ if path => vec![order(&[(3, &head), (9, &[2, colors.len() as u8]), (11, &stops(&colors))])],
        _ => vec![order(&[(3, &head), (9, &[2]), (10, &colors.concat())])],
    };
    exchange(packets)
}
