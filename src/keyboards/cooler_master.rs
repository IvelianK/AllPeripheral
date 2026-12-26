// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2023 Tam D (too.manyhobbies)
// SPDX-FileCopyrightText: 2026 Wikus van Rooyen
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Cooler Master: MK, SK and CK with the MK750 protocol, MasterKeys, and the CK721, MK721 and CK351.

use super::{*, Step::*, plain::Plain};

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

const MASTERKEYS: &[&[Fx]] = &[&[
    fx("off", "Off", 0, 0, 0),
    fx("static", "Static", 0, 1, 0),
    fx("keys", "Per key", 0, 0, KEYS),
    fx("breathing", "Breathing", 1, 1, SPEED),
    fx("spectrum", "Spectrum", 2, 0, SPEED),
    fx("reactive", "Reactive", 3, 1, SPEED),
    fx("wave", "Wave", 4, 1, SPEED | DIR),
    fx("wave-vertical", "Vertical wave", VERTICAL | 4, 1, SPEED | DIR),
    fx("ripple", "Reactive ripple", 5, 2, SPEED),
    fx("cross", "Reactive cross", 6, 1, SPEED),
    fx("rain", "Rain", 7, 1, SPEED),
    fx("stars", "Starlight", 8, 1, SPEED),
    fx("snake", "Snake", 9, 0, SPEED),
]];
pub const MASTERKEYS_S: &Plain = &Plain { effects: MASTERKEYS, leds: leds::MASTERKEYS_S, dims: false, encode: |l| masterkeys(l, leds::MASTERKEYS_S) };
pub const MASTERKEYS_L: &Plain = &Plain { effects: MASTERKEYS, leds: leds::MASTERKEYS_L, dims: false, encode: |l| masterkeys(l, leds::MASTERKEYS_L) };

fn masterkeys(l: &Look, table: &[(u8, u8)]) -> Vec<Step> {
    let order = |data: &[u8]| [Write(packet(65, &[(1, data)])), Reply(100)];
    if l.fx.flags & KEYS != 0 {
        let mut out = order(&[0x41, 2]).to_vec();
        for (i, part) in l.cells(table, 128).concat().chunks(48).enumerate() {
            out.extend(order(&[&[0xc0, 2, 2 * i as u8, 0], part].concat()));
        }
        return out;
    }
    let code = l.code();
    let ([slow, normal, fast], how, end) = match code {
        1 => ([0x46, 0x36, 0x27], 0, 0xff),
        2 => ([0x96, 0x7f, 0x68], 0, 0xff),
        3 => ([0x3c, 0x35, 0x2f], 0, 0xff),
        4 => ([0x48, 0x39, 0x2a], [0, 4, 6, 2][l.sense() as usize], 0xff),
        5 => ([0x96, 0x7c, 0x62], if l.colors.is_empty() { 0x80 } else { 0 }, 0xff),
        6 => ([0x2a, 0x39, 0x48], 0, 0xff),
        7 => ([0x6a; 3], 0, [0x40, 0x24, 8][l.speed]),
        8 => ([0x46, 0x3c, 0x32], 0, 0x10),
        9 => ([0x48, 0x39, 0x2a], 0, 0xff),
        _ => ([0; 3], 0, 0),
    };
    let ([r, g, b], [x, y, z]) = (l.color(), l.colors.get(1).copied().unwrap_or_default());
    let look = [&[0x51, 0x2c, 0, 0, code, l.pick([slow, normal, fast]), how, end, 0xff, 0xff, r, g, b, x, y, z][..], &[0xff; 48]].concat();
    [order(&[0x41, 1]), order(&[0x51, 0x28, 0, 0, code]), order(&look)].concat()
}

/// Where each one keeps its settings. The effects are in every profile.
#[derive(Debug, PartialEq)]
pub struct Board {
    /// Address of the active profile, bytes per profile and per effect, and where in the profile the effect in use is.
    active: u16,
    profile: u16,
    effect: u16,
    mode: u16,
    lights: usize,
    /// Report size, data in each one and the pause between them.
    report: usize,
    part: usize,
    pause: u64,
}

const WIRED: Board = Board { active: 0x324, profile: 0xc9, effect: 10, mode: 0xc8, lights: 71, report: 65, part: 62, pause: 3 };
const RECEIVER: Board = Board { report: 33, part: 20, pause: 20, ..WIRED };
const SMALL: Board = Board { active: 0x244, profile: 0x91, effect: 9, mode: 0x90, lights: 105, ..WIRED };

const V3: &[Fx] = &[
    fx("off", "Off", 0x13, 0, 0),
    fx("static", "Static", 0, 1, 0),
    fx("keys", "Per key", 4, 0, KEYS),
    fx("wave", "Rainbow wave", 1, 0, SPEED | DIR),
    fx("wave-vertical", "Vertical rainbow wave", VERTICAL | 1, 0, SPEED | DIR),
    fx("cross", "Reactive cross", 2, 2, SPEED),
    fx("reactive", "Reactive", 3, 2, SPEED),
    fx("stars", "Starlight", 5, 2, SPEED),
    fx("snow", "Snow", 6, 2, SPEED),
    fx("spectrum", "Spectrum", 7, 0, SPEED),
    fx("breathing", "Breathing", 8, 1, SPEED),
    fx("ripple", "Reactive ripple", 9, 2, SPEED),
    fx("punch", "Reactive punch", 0x0a, 2, SPEED),
    fx("heartbeat", "Heartbeat", 0x0b, 2, SPEED),
    fx("fireball", "Fireball", 0x0c, 2, SPEED),
    fx("circle", "Rainbow circle", 0x0d, 0, SPEED | DIR),
    fx("water", "Water ripple", 0x0f, 2, SPEED),
];
const TORNADO: &[Fx] = &[fx("tornado", "Reactive tornado", 0x0e, 0, SPEED | DIR)];
pub const CK721: &Plain = &Plain { effects: &[V3, TORNADO], leds: leds::CK721, dims: true, encode: |l| v3(l, &WIRED, leds::CK721) };
pub const CK721_RECEIVER: &Plain = &Plain { effects: &[V3, TORNADO], leds: leds::CK721, dims: true, encode: |l| v3(l, &RECEIVER, leds::CK721) };
pub const CK351: &Plain = &Plain { effects: &[V3], leds: leds::CK351, dims: true, encode: |l| v3(l, &SMALL, leds::CK351) };
/// The effects of the CK351, in the order of the others.
const CK351_CODES: [u8; 20] = [0, 7, 1, 2, 6, 3, 14, 9, 4, 5, 8, 13, 11, 10, 14, 12, 15, 15, 15, 15];

fn v3(l: &Look, board: &'static Board, table: &[(u8, u8)]) -> Vec<Step> {
    let code = l.code();
    let id = if *board == SMALL { CK351_CODES[code as usize] } else { code };
    let mut values = vec![(board.mode, vec![id])];
    if code != 0x13 {
        let way = match code {
            1 => [1, 0, 2, 3][l.sense() as usize],
            0x0d | 0x0e => l.way([0, 1]),
            _ => 1,
        };
        let index = match code {
            6 => 7,
            0x0c => 1,
            0x0f => 4,
            0x0b => 0,
            _ => 6,
        };
        let two = if l.fx.colors == 2 { 0x40 } else { 0 };
        let ([r, g, b], [x, y, z], light) = (l.colors.first().copied().unwrap_or([0xff; 3]), l.colors.get(1).copied().unwrap_or_default(), l.bright(0, 0xff));
        let mut look = vec![light, light, l.pick([0, 2, 4]) | way << 4 | two, r, g, b, x, y, z, index];
        look.truncate(board.effect as usize);
        values.push((id as u16 * board.effect, look));
    }
    let mut out = vec![Store(board, values)];
    if l.fx.flags & KEYS != 0 {
        let mut data = vec![0, 0];
        data.extend((4 * board.lights as u16).to_le_bytes());
        data.extend(l.cells(table, board.lights).iter().flat_map(|[r, g, b]| [*r, *g, *b, 0xff]));
        out.extend(parts(board, 0x0a, &data).into_iter().flat_map(|b| [Write(b), Wait(board.pause)]));
    }
    out
}

/// A command in as many reports as it takes: the first one says how many.
fn parts(board: &Board, command: u8, data: &[u8]) -> Vec<Vec<u8>> {
    let all = data.chunks(board.part);
    let n = all.len() as u8;
    all.enumerate().map(|(i, part)| packet(board.report, &[(1, &[command, if i == 0 { 0x80 | n } else { i as u8 }]), (3, part)])).collect()
}

/// Writes each value at its place in the profile in use, which the keyboard has to say first.
pub fn store(io: &impl Port, board: &Board, values: &[(u16, Vec<u8>)]) -> Result<()> {
    let send = |command, data: &[u8]| {
        for b in parts(board, command, data) {
            io.write(&b)?;
            io.pause(board.pause);
        }
        Ok::<_, Error>(())
    };
    drain(io)?;
    let [lo, hi] = board.active.to_le_bytes();
    send(2, &[lo, hi, 1, 0])?;
    let mut profile = None;
    for _ in 0..4 {
        let mut b = [0; 65];
        let n = io.read(&mut b, 200)?;
        if n == 0 {
            break;
        }
        if n > 6 && b[0] == 2 && b[2..4] == [lo, hi] {
            profile = Some(b[6] as u16);
            break;
        }
    }
    let Some(profile) = profile.filter(|p| *p < 4) else { return Err(Error::Rejected("the keyboard did not say which profile it is using".into())) };
    for (at, value) in values {
        let at = (profile * board.profile + at).to_le_bytes();
        send(1, &[&at[..], &(value.len() as u16).to_le_bytes(), value].concat())?;
    }
    Ok(())
}
