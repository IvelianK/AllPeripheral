// SPDX-FileCopyrightText: 2023 Debayan Sutradhar (rnayabed)
// SPDX-FileCopyrightText: 2025 Vince Mi (vinc3m1)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Lights of the Royal Kludge keyboards, over the cable. Protocol per Rangoli, with the places of the lights and the order
//! of the colors from the tables in Kludge Knight (both GPL-3.0-or-later).
//!
//! The keyboard says nothing about itself, and its key functions are written whole: they are left out.

use super::{*, Step::*};

pub const REPORT: u8 = 10;
/// Milliseconds the maker leaves between packets.
const GAP: u64 = 8;
const PER_KEY: u8 = 14;
const LIGHTS: usize = 126;
/// The lights stay on.
pub const NEVER: u8 = 5;
pub const IDLE: [(u8, &str); 5] = [(1, "5 min"), (2, "10 min"), (3, "20 min"), (4, "30 min"), (NEVER, "Never")];

#[derive(Clone, Copy)]
pub struct Kind {
    /// White lights only, with effects of their own.
    mono: bool,
    /// Green goes before red.
    swapped: bool,
    /// Empty if their places are unknown.
    pub leds: Leds,
}
type Leds = &'static [(u8, u8)];

pub const MONO: Kind = Kind { mono: true, swapped: false, leds: &[] };
pub const fn rgb(leds: Leds) -> Kind {
    Kind { mono: false, swapped: false, leds }
}
pub const fn grb(leds: Leds) -> Kind {
    Kind { swapped: true, ..rgb(leds) }
}

pub fn effects(k: Kind) -> Vec<Fx> {
    if k.mono {
        return MONO_EFFECTS.to_vec();
    }
    let mut out = [
        &[fx("off", "Off", 17, 0, 0), fx("static", "Static", 17, 1, 0), fx("static-varied", "Static, varied colors", 17, 0, 0)][..],
        &both!("breathing", "Breathing", 18, SPEED),
        &[fx("neon", "Neon", 19, 0, SPEED), fx("windmill", "Rainbow windmill", 3, 0, SPEED), fx("roulette", "Rainbow wheel", 5, 0, SPEED), fx("streamer", "Flowing light", 16, 0, SPEED)],
        &both!("stream", "Neon stream", 1, SPEED),
        &both!("sine", "Sine wave", 4, SPEED),
        &both!("starlight", "Starlight", 6, SPEED),
        &both!("layers", "Layer upon layer", 7, SPEED),
        &both!("blossoms", "Blossoms", 8, SPEED),
        &both!("marquee", "Marquee", 9, SPEED),
        &both!("storm", "Spinning storm", 10, SPEED),
        &both!("serpentine", "Serpentine", 11, SPEED),
        &both!("snake", "Snake", 12, SPEED),
        &both!("diagonal", "Diagonal change", 13, SPEED),
        &both!("ambient", "Ambient light", 15, SPEED),
        &both!("ripple", "Reactive ripple", 2, SPEED),
        &both!("shadow", "Fading shadows", 20, SPEED),
        &both!("away", "Flash away", 21, SPEED),
    ]
    .concat();
    if !k.leds.is_empty() {
        out.insert(1, fx("keys", "Per key", PER_KEY, 0, KEYS));
    }
    out
}

const MONO_EFFECTS: &[Fx] = &[
    fx("off", "Off", 1, 0, 0),
    fx("static", "Static", 1, 0, 0),
    fx("breathing", "Breathing", 3, 0, SPEED),
    fx("vanish", "Press and vanish", 4, 0, SPEED),
    fx("stream", "Neon stream", 5, 0, SPEED),
    fx("streamer", "Flowing light", 6, 0, SPEED),
    fx("ambient", "Ambient light", 7, 0, SPEED),
    fx("drops", "Raindrops", 8, 0, SPEED),
    fx("points", "Bright points", 9, 0, SPEED),
    fx("away", "Flash away", 10, 0, SPEED),
    fx("shadow", "Fading shadows", 11, 0, SPEED),
    fx("ripple", "Reactive ripple", 12, 0, SPEED),
    fx("blossoms", "Blossoms", 13, 0, SPEED),
    fx("marquee", "Marquee", 14, 0, SPEED),
    fx("storm", "Spinning storm", 15, 0, SPEED),
    fx("serpentine", "Serpentine", 16, 0, SPEED),
    fx("starlight", "Starlight", 17, 0, SPEED),
    fx("snake", "Snake", 18, 0, SPEED),
    fx("diagonal", "Diagonal change", 19, 0, SPEED),
    fx("sine", "Sine wave", 20, 0, SPEED),
];

pub fn encode(k: Kind, l: &Look) -> Vec<Step> {
    let ordered = |[r, g, b]: Rgb| if k.swapped { [g, r, b] } else { [r, g, b] };
    let speed = if l.fx.flags & SPEED != 0 { l.pick([1, 3, 5]) } else { 3 };
    let level = if l.fx.id == "off" { 0 } else { l.bright(0, 5) };
    let varied = !k.mono && l.fx.colors == 0 && l.fx.flags & KEYS == 0;
    let mut out = send(&[&[2, 0x29, l.fx.code, 0, speed, level][..], &ordered(l.color()), &[varied as u8, l.idle]].concat());
    if l.fx.flags & KEYS != 0 {
        out.push(Wait(GAP));
        let mut data = vec![3, 0x7e, 1];
        data.extend(l.cells(k.leds, LIGHTS).into_iter().flat_map(ordered));
        out.extend(send(&data));
    }
    out
}

/// How many packets and which one this is go before the data.
fn send(data: &[u8]) -> Vec<Step> {
    let parts = data.chunks(62);
    let n = parts.len() as u8;
    let mut out: Vec<Step> = (1..).zip(parts).flat_map(|(i, p)| [Wait(GAP), Feature(packet(65, &[(0, &[REPORT, n, i]), (3, p)]))]).collect();
    out.remove(0);
    out
}

/// First light and usages of the keys that follow it, six lights apart.
type Slots = &'static [(u8, &'static [u8])];
/// F1 to Pause.
const F_KEYS: &[u8] = &[0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48];

const fn count(all: &[Slots]) -> usize {
    let (mut n, mut i) = (0, 0);
    while i < all.len() {
        let mut j = 0;
        while j < all[i].len() {
            n += all[i][j].1.len();
            j += 1;
        }
        i += 1;
    }
    n
}

const fn join<const N: usize>(all: &[Slots]) -> [(u8, u8); N] {
    let (mut out, mut n, mut i) = ([(0, 0); N], 0, 0);
    while i < all.len() {
        let mut j = 0;
        while j < all[i].len() {
            let (first, keys) = all[i][j];
            let mut k = 0;
            while k < keys.len() {
                out[n] = (keys[k], first + 6 * k as u8);
                n += 1;
                k += 1;
            }
            j += 1;
        }
        i += 1;
    }
    out
}

macro_rules! board {
    ($($name:ident = $slots:expr;)+) => {
        $(pub const $name: Leds = &join::<{ count(&[COMMON, $slots]) }>(&[COMMON, $slots]);)+
        #[cfg(test)]
        const BOARDS: &[Leds] = &[$($name),+];
    };
}

#[rustfmt::skip]
const COMMON: Slots = &[
    (2, &[0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30]), (3, &[0x39, 0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34]),
    (4, &[0xe1, 0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38]), (5, &[0xe0, 0xe3, 0xe2]), (7, &[0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a]), (35, &[0x2c]), (81, &[0x28]),
];

#[rustfmt::skip]
board! {
    I68 = &[(1, &[0x29]), (53, &[0xe6, 0xe7, 0xe4]), (70, &[0xe5, 0x64]), (75, &[0x31]), (83, &[0x50, 0x51, 0x4f]), (88, &[0x52, 0x4e]), (91, &[0x35]), (92, &[0x4c]), (93, &[0x4b])];
    K87 = &[(0, &[0x29]), (1, &[0x35]), (12, F_KEYS), (53, &[0xe6, 0xe7, 0x65]), (80, &[0x31, 0x4c, 0x4d, 0x4e]), (82, &[0xe5]), (83, &[0xe4, 0x50, 0x51, 0x4f]), (85, &[0x49, 0x4a, 0x4b]), (94, &[0x52])];
    K68 = &[(1, &[0x29]), (53, &[0xe6, 0xe7, 0xe4]), (70, &[0xe5]), (80, &[0x31]), (83, &[0x50, 0x51, 0x4f]), (88, &[0x52, 0x4e]), (91, &[0x35]), (92, &[0x4c]), (93, &[0x4b])];
    K84 = &[(0, &[0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x48, 0x4c]), (1, &[0x35]), (53, &[0xe6, 0xe7, 0xe4]), (70, &[0xe5]), (80, &[0x31]), (83, &[0x50, 0x51, 0x4f]), (88, &[0x52, 0x4e]), (91, &[0x4a]), (92, &[0x4d]), (93, &[0x4b])];
    K104 = &[(0, &[0x29]), (1, &[0x35]), (12, F_KEYS), (53, &[0xe6, 0xe7, 0x65]), (80, &[0x31, 0x4c, 0x4d, 0x4e, 0x5f, 0x60, 0x61, 0x57]), (82, &[0xe5]), (83, &[0xe4, 0x50, 0x51, 0x4f, 0x62]), (85, &[0x49, 0x4a, 0x4b, 0x53, 0x54, 0x55, 0x56]), (94, &[0x52]), (105, &[0x5c, 0x5d, 0x5e]), (106, &[0x59, 0x5a, 0x5b, 0x58]), (119, &[0x63])];
    K61 = &[(1, &[0x29]), (53, &[0xe6, 0x65, 0xe4]), (80, &[0x31]), (82, &[0xe5]), (83, &[0xe7])];
    K100 = &[(0, &[0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x4c, 0x4a, 0x49, 0x4b, 0x4e]), (1, &[0x35]), (53, &[0xe6, 0xe7, 0xe4]), (70, &[0xe5]), (80, &[0x31]), (83, &[0x50, 0x51, 0x4f, 0x62, 0x63]), (88, &[0x52, 0x59, 0x5a, 0x5b, 0x58]), (91, &[0x53, 0x54, 0x55, 0x56]), (92, &[0x5f, 0x60, 0x61, 0x57]), (93, &[0x5c, 0x5d, 0x5e])];
    K71 = &[(1, &[0x29]), (53, &[0xe6, 0xe7, 0xe4]), (80, &[0x31, 0x4c, 0x4d]), (82, &[0xe5, 0x52, 0x4e]), (83, &[0x50, 0x51, 0x4f]), (85, &[0x49, 0x4a]), (87, &[0x48, 0x4b])];
    I61 = &[(1, &[0x29]), (53, &[0xe6, 0x65, 0xe4]), (75, &[0x31]), (76, &[0x64, 0xe5]), (83, &[0xe7])];
    K68_PLUS = &[(1, &[0x29]), (53, &[0xe6, 0xe7]), (70, &[0xe5]), (77, &[0xe4, 0x50, 0x51, 0x4f]), (80, &[0x31, 0x4c, 0x4e]), (85, &[0x49, 0x4b]), (88, &[0x52])];
    K98 = &[(0, &[0x29]), (1, &[0x35]), (12, &[0x3a, 0x3b, 0x3c, 0x3d]), (42, &[0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x4c, 0x46, 0x4b, 0x4e]), (53, &[0xe6, 0xe7, 0xe4]), (70, &[0xe5]), (80, &[0x31]), (83, &[0x50, 0x51, 0x4f, 0x62, 0x63]), (88, &[0x52, 0x59, 0x5a, 0x5b, 0x58]), (91, &[0x53, 0x54, 0x55, 0x56]), (92, &[0x5f, 0x60, 0x61, 0x57]), (93, &[0x5c, 0x5d, 0x5e])];
    K96 = &[(0, &[0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x4c]), (1, &[0x35]), (59, &[0xe6, 0xe7]), (77, &[0xe4, 0x50, 0x51, 0x4f, 0x62, 0x63]), (80, &[0x31]), (82, &[0xe5, 0x52, 0x59, 0x5a, 0x5b, 0x58]), (91, &[0x53, 0x54, 0x55, 0x56]), (92, &[0x5f, 0x60, 0x61, 0x57]), (93, &[0x5c, 0x5d, 0x5e])];
    K920 = &[(0, &[0x29]), (1, &[0x35]), (12, F_KEYS), (53, &[0xe6, 0xe7, 0x65]), (76, &[0xe5]), (80, &[0x31, 0x4c, 0x4d, 0x4e, 0x5f, 0x60, 0x61, 0x57]), (83, &[0xe4, 0x50, 0x51, 0x4f, 0x62]), (85, &[0x49, 0x4a, 0x4b, 0x53, 0x54, 0x55, 0x56]), (94, &[0x52]), (105, &[0x5c, 0x5d, 0x5e]), (106, &[0x59, 0x5a, 0x5b, 0x58]), (119, &[0x63])];
    K89 = &[(0, &[0x29]), (1, &[0x35]), (12, &[0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45]), (53, &[0xe6, 0xe7, 0x65]), (80, &[0x31, 0x5c, 0x5d, 0x5e]), (82, &[0xe5, 0x62, 0x52, 0x63]), (83, &[0xe4, 0x50, 0x51, 0x4f]), (85, &[0x5f, 0x60, 0x61]), (87, &[0x59, 0x5a, 0x5b])];
    K92 = &[(0, &[0x29]), (1, &[0x35]), (12, &[0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x5f, 0x60, 0x61]), (53, &[0xe6, 0xe7, 0x65]), (80, &[0x31, 0x59, 0x5a, 0x5b]), (82, &[0xe5, 0x4e, 0x52]), (83, &[0xe4, 0x50, 0x51, 0x4f]), (85, &[0x5c, 0x5d, 0x5e]), (87, &[0x4b, 0x62, 0x63])];
    K932 = &[(0, &[0x29]), (1, &[0x35]), (12, F_KEYS), (53, &[0xe6, 0xe7, 0x65]), (80, &[0x31, 0x4c, 0x4d, 0x4e, 0x5f, 0x60, 0x61, 0x57]), (82, &[0xe5]), (83, &[0xe4, 0x50, 0x51, 0x4f]), (85, &[0x49, 0x4a, 0x4b, 0x53, 0x54, 0x55, 0x56]), (94, &[0x52]), (105, &[0x5c, 0x5d, 0x5e]), (106, &[0x59, 0x5a, 0x5b, 0x58]), (113, &[0x62, 0x63])];
    K98_N = &[(0, &[0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x4c, 0x4a, 0x49, 0x4b, 0x4e]), (1, &[0x35]), (59, &[0xe6, 0xe7]), (77, &[0xe4, 0x50, 0x51, 0x4f, 0x62, 0x63]), (80, &[0x31]), (82, &[0xe5, 0x52, 0x59, 0x5a, 0x5b, 0x58]), (91, &[0x53, 0x54, 0x55, 0x56]), (92, &[0x5f, 0x60, 0x61, 0x57]), (93, &[0x5c, 0x5d, 0x5e])];
    ROUND = &[(1, &[0x29]), (53, &[0xe6, 0xe7, 0xe4]), (80, &[0x31]), (82, &[0xe5, 0x52, 0x4e]), (83, &[0x50, 0x51, 0x4f]), (91, &[0x35]), (92, &[0x4c]), (93, &[0x4b])];
    K68_PLUS_N = &[(1, &[0x29]), (53, &[0xe6, 0xe7, 0xe4]), (70, &[0xe5]), (80, &[0x31, 0x4c, 0x4e]), (83, &[0x50, 0x51, 0x4f]), (85, &[0x49, 0x4b]), (88, &[0x52])];
    I87 = &[(0, &[0x29]), (1, &[0x35]), (12, F_KEYS), (53, &[0xe6, 0xe7, 0x65]), (70, &[0x64, 0xe5]), (80, &[0x31, 0x4c, 0x4d, 0x4e]), (83, &[0xe4, 0x50, 0x51, 0x4f]), (85, &[0x49, 0x4a, 0x4b]), (94, &[0x52])];
    I84 = &[(0, &[0x29, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x48, 0x4c]), (1, &[0x35]), (53, &[0xe6, 0xe7, 0xe4]), (70, &[0xe5, 0x64]), (75, &[0x31]), (83, &[0x50, 0x51, 0x4f]), (88, &[0x52, 0x4e]), (91, &[0x4a]), (92, &[0x4d]), (93, &[0x4b])];
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(pid: u16, v: Value, level: f64) -> Vec<Vec<u8>> {
        let m = MODELS.iter().find(|m| (m.vid, m.pid) == (0x258a, pid)).unwrap();
        m.proto.encode(&m.look(&v, level).unwrap()).into_iter().filter_map(|s| if let Feature(b) = s { Some(b) } else { None }).collect()
    }

    #[test]
    fn a_light_per_key() {
        for b in BOARDS {
            let (mut keys, mut lights): (Vec<u8>, Vec<u8>) = b.iter().copied().unzip();
            keys.sort_unstable();
            lights.sort_unstable();
            assert!(keys.windows(2).chain(lights.windows(2)).all(|p| p[0] != p[1]) && *lights.last().unwrap() < LIGHTS as u8);
        }
        let labels = |pid| MODELS.iter().find(|m| (m.vid, m.pid) == (0x258a, pid)).unwrap().keys().len();
        assert_eq!((labels(0x5e), labels(0xc8), labels(0x4a), labels(0x5b), labels(0x60)), (67, 83, 60, 86, 0));
    }

    #[test]
    fn bytes_of_the_effects() {
        let one = |b: &[u8]| vec![packet(65, &[(0, &[10, 1, 1, 2, 0x29]), (5, b)])];
        assert_eq!(steps(0xc8, json!({ "effect": "static", "colors": ["#010203"] }), 100.0), one(&[17, 0, 3, 5, 1, 2, 3, 0, 5]));
        assert_eq!(steps(0x5b, json!({ "effect": "sine-color", "colors": ["#010203"], "speed": 3 }), 40.0), one(&[4, 0, 5, 2, 2, 1, 3, 0, 5]));
        assert_eq!(steps(0xc8, json!({ "effect": "breathing", "speed": 1 }), 0.0), one(&[18, 0, 1, 0, 0, 0, 0, 1, 5]));
        assert_eq!(steps(0x60, json!({ "effect": "sine" }), 100.0), one(&[20, 0, 3, 5, 0, 0, 0, 0, 5]));
        assert_eq!(steps(0x60, json!({ "effect": "off" }), 100.0)[0][8], 0);
    }

    #[test]
    fn a_color_per_key() {
        let s = steps(0x68, json!({ "effect": "keys", "keys": { "110": "#010203", "79": "#040506" } }), 100.0);
        assert_eq!((s.len(), &s[0][5..14], &s[1][..10]), (8, &[14, 0, 3, 5, 0, 0, 0, 0, 5][..], &[10, 7, 1, 3, 0x7e, 1, 2, 1, 3, 0][..]));
        assert!(s[1..].iter().enumerate().all(|(i, b)| b[..3] == [10, 7, i as u8 + 1] && b.len() == 65));
        let table = [&s[1][6..], &s[2][3..], &s[3][3..], &s[4][3..], &s[5][3..], &s[6][3..], &s[7][3..]].concat();
        assert_eq!((&table[89 * 3..90 * 3], table.iter().filter(|b| **b != 0).count()), (&[5, 4, 6][..], 6));
    }
}
