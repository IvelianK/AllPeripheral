// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Corsair with the protocol that predates the K55 PRO, K60 and K100.

use super::{*, Step::*};

pub const LIVE: &[Fx] = &[fx("off", "Off", 0, 0, 0), fx("static", "Static", 0, 1, 0), fx("keys", "Per key", 0, 0, KEYS)];
pub const STORED: &[Fx] = &[
    fx("wave", "Rainbow wave", 3, 0, SPEED | DIR),
    fx("spiral", "Spiral", 2, 0, SPEED | DIR),
    fx("shift", "Color shift", 0, 2, SPEED),
    fx("breathing", "Pulse", 1, 2, SPEED),
    fx("color-wave", "Color wave", 4, 2, SPEED | DIR),
    fx("visor", "Scan", 5, 2, SPEED),
    fx("rain", "Rain", 6, 2, SPEED),
    fx("reactive", "Reactive", 8, 2, SPEED),
    fx("ripple", "Reactive ripple", 9, 2, SPEED),
];

fn order(data: &[u8]) -> Step {
    Write(packet(65, &[(1, data)]))
}

/// The keyboard keeps the colors as long as it has power.
pub fn live(tail: u8, l: &Look) -> Vec<Step> {
    let cells = l.cells(leds::CORSAIR, 168);
    let mut out = vec![order(&[7, 5, 2, 0, 3])];
    for (channel, end) in [(1, 1), (2, 1), (3, 2)] {
        let data: Vec<u8> = cells.iter().map(|c| c[channel - 1]).collect();
        for (n, from, size) in [(1, 0, 60), (2, 60, 60), (3, 120, tail)] {
            out.push(Write(packet(65, &[(1, &[0x7f, n, size]), (5, &data[from..from + size as usize])])));
        }
        out.push(order(&[7, 0x28, channel as u8, 3, end]));
    }
    out
}

pub fn stored(l: &Look) -> Vec<Step> {
    let mode = l.fx.code;
    let mut b = packet(65, &[(1, &[0x7f, 1, 0x0d, 0, mode])]);
    b[if mode == 8 { 9 } else { 6 }] = l.pick([1, 2, 3]);
    if l.fx.flags & DIR != 0 {
        b[8] = l.way([1, 2]) + if mode == 2 { 4 } else { 0 };
    }
    if l.fx.colors > 0 {
        b[7] = 1;
    }
    if let Some(a) = l.colors.first() {
        let z = l.colors.get(1).unwrap_or(a);
        b[7] = 3;
        b[10..18].copy_from_slice(&[a[0], a[1], a[2], 0xff, z[0], z[1], z[2], 0xff]);
    }
    vec![order(&[7, 5, 2, 0, l.bright(0, 3)]), order(b"\x07\x17\x05\x00lght_00.d"), Write(b), order(&[7, 0x17, 9]), order(&[7, 0x17, 8]), order(&[7, 4, 1])]
}

pub fn mapped(tail: u8, mk2: bool, l: &Look) -> Vec<Step> {
    let mut out = live(tail, l);
    out[0] = Take(mk2);
    out
}

pub fn zones(l: &Look) -> Vec<Step> {
    vec![Take(false), order(&[&[7, 0x25, 0, 0][..], &[l.color(); 3].concat()].concat())]
}

/// The order that gives the lights to the computer also takes the keys away from the keyboard, so each one is told to go on typing.
/// Which ones exist depends on the layout that the keyboard says it has.
pub fn take(io: &impl Port, mk2: bool) -> Result<()> {
    const ANSI: &[u8] = &[0x31, 0x3f, 0x41, 0x42, 0x51, 0x53, 0x55, 0x6f, 0x7e, 0x7f, 0x80, 0x81];
    const ISO: &[u8] = &[0x3f, 0x41, 0x42, 0x50, 0x53, 0x55, 0x6f, 0x78, 0x7e, 0x7f, 0x80, 0x81];
    const ISO_MK2: &[u8] = &[0x3f, 0x41, 0x42, 0x50, 0x53, 0x55, 0x6f, 0x78, 0x79, 0x7a, 0x7b, 0x7c, 0x7d, 0x7e, 0x7f, 0x80, 0x81];
    let send = |data: &[u8]| io.write(&packet(65, &[(1, data)]));
    drain(io)?;
    send(&[0x0e, 1])?;
    let mut layout = None;
    for _ in 0..4 {
        let mut b = [0; 65];
        let n = io.read(&mut b, 1000)?;
        if n == 0 {
            break;
        }
        // 0xc0 is a keyboard.
        if n > 0x17 && b[..2] == [0x0e, 1] && b[0x14] == 0xc0 {
            layout = Some(b[0x17]);
            break;
        }
    }
    let missing = match layout {
        Some(1) if mk2 => ISO_MK2,
        Some(1) => ISO,
        Some(_) => ANSI,
        None => return Err(Error::Rejected("missing layout".into())),
    };
    send(&[7, 4, 2])?;
    send(&[7, 5, 2, 0, 3])?;
    send(&[7, 5, 8, 0, 1])?;
    let keys: Vec<u8> = (0..=0xff).filter(|k| !missing.contains(k)).take(120).collect();
    for part in keys.chunks(30) {
        let pairs: Vec<u8> = part.iter().flat_map(|k| [*k, 0xc0]).collect();
        send(&[&[7, 0x40, 0x1e, 0][..], &pairs].concat())?;
    }
    Ok(())
}
