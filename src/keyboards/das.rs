// SPDX-FileCopyrightText: 2020 Frank Niessen (denk_mal)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Das Keyboard 4Q, 5Q and 5QS, which take one command per key.

use super::{*, Step::*};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Das {
    /// Commands in 7-byte chunks, for those that do not answer single-piece ones.
    pub split: bool,
    pub ansi: bool,
}

pub const EFFECTS: &[Fx] = &[
    fx("off", "Off", 1, 0, 0),
    fx("static", "Static", 1, 1, 0),
    fx("keys", "Per key", 1, 0, KEYS),
    fx("breathing", "Breathing", 8, 1, 0),
    fx("flashing", "Blink", 0x1f, 1, 0),
];

fn send(split: bool, data: &[u8]) -> Vec<Step> {
    let mut all = data.to_vec();
    all.push(data.iter().fold(0, |a, b| a ^ b));
    let len = if split { 7 } else { all.len() };
    all.chunks(len).flat_map(|c| [Feature(packet(len + 1, &[(0, &[1]), (1, c)])), Wait(1)]).collect()
}

pub fn encode(d: Das, l: &Look) -> Vec<Step> {
    let cells = l.cells(if d.ansi { leds::DAS_US } else { leds::DAS_EU }, 131);
    let mut out = vec![];
    for (i, [r, g, b]) in cells.into_iter().enumerate() {
        out.extend(match i {
            // The last one is the Q button.
            130 => send(d.split, &[0xea, 6, 0x78, 6, r, g, b]),
            _ => send(d.split, &[0xea, 8, 0x78, 8, i as u8, l.fx.code, r, g, b]),
        });
    }
    out.extend(send(d.split, &[0xea, 3, 0x78, 0x0a]));
    out.push(Answer);
    out
}

/// Reads the whole reply, in 8-byte chunks.
pub fn answer(io: &impl Port) -> Vec<u8> {
    let mut all = vec![];
    for _ in 0..16 {
        let mut b = packet(8, &[(0, &[1])]);
        if io.get_feature(&mut b).is_err() || b[0] == 0 {
            break;
        }
        all.extend(b);
    }
    all
}

/// Send mode and layout, from the version the keyboard reports.
pub fn identify(io: &impl Port) -> Result<Das> {
    for split in [false, true] {
        run(io, &send(split, &[0xea, 2, 0xb0]))?;
        let a = answer(io);
        if a.len() > 1 && a[1] != 0 {
            // On a damaged or wrong-sized reply the source uses the ISO layout.
            let ok = a.iter().fold(0, |x, y| x ^ y) == 0 && a[1] as usize + 2 <= a.len() && a[1] >= 20;
            return Ok(Das { split, ansi: ok && matches!(a.get(7..9), Some(b"16" | b"63")) });
        }
    }
    Ok(Das { split: true, ansi: false })
}
