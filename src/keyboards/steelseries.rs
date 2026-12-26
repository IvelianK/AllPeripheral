// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! SteelSeries Apex.

use super::{*, Step::*};

#[derive(Clone, Copy)]
pub struct Apex {
    /// 1: 2019 to 2022; 2: 2023; 3: Gen 3 and older ones on new firmware.
    pub generation: u8,
    pub upgradable: bool,
    pub wireless: bool,
    /// Size of the color report: with any other, the keyboard freezes.
    pub len: usize,
}

pub const APEX: &[Fx] = &[fx("profile", "Keyboard profile", 0, 0, 0), fx("off", "Off", 1, 0, 0), fx("static", "Static", 1, 1, 0), fx("keys", "Per key", 1, 0, KEYS)];
pub const FIXED: &[Fx] = &[fx("off", "Off", 0, 0, 0), fx("static", "Static", 0, 1, 0)];
pub const APEX3_TKL: &[Fx] = &[FIXED[0], FIXED[1], fx("wave", "Wave", 1, 0, 0)];

#[rustfmt::skip]
const LEDS: [u8; 112] = [
    0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17,
    0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x2b,
    0x2c, 0x2d, 0x2e, 0x2f, 0x30, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40,
    0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e, 0x4f, 0x50, 0x51, 0x52, 0x64, 0xe0,
    0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xf0, 0x31, 0x87, 0x88, 0x89, 0x8a, 0x8b, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
    0x59, 0x5a, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60, 0x61, 0x62, 0x63, 0xfb,
];

fn order(data: &[u8]) -> Vec<u8> {
    packet(65, &[(1, data)])
}

/// On firmware 1.19.7 or later, these models become third generation.
pub fn update_generation(a: &mut Apex, io: &impl Port) {
    if !a.upgradable || drain(io).is_err() || io.write(&order(&[0x90])).is_err() {
        return;
    }
    let mut b = [0; 64];
    let n = io.read(&mut b, 100).unwrap_or(0).min(b.len());
    if version(&b[..n]).is_some_and(|v| v >= [1, 19, 7]) {
        a.generation = 3;
    }
}

fn version(reply: &[u8]) -> Option<[u32; 3]> {
    let text = String::from_utf8_lossy(reply.strip_prefix(&[0x90]).unwrap_or(reply)).replace('\0', "");
    let mut parts = text.splitn(3, '.').map(|p| {
        let p = p.trim_start();
        p[..p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len())].parse().ok()
    });
    Some([parts.next()??, parts.next()??, parts.next()??])
}

pub fn apex(a: &Apex, l: &Look) -> Vec<Step> {
    let new = a.generation >= 3;
    if l.fx.code == 0 {
        return vec![Write(order(&[if new { 0x41 } else { 0x3b }]))];
    }
    let id = match (a.generation, a.wireless) {
        (1, _) => 0x3a,
        (_, false) => 0x40,
        (_, true) => 0x61,
    };
    let mut b = vec![0, id, LEDS.len() as u8];
    for led in LEDS {
        let c = l.keys.iter().find(|(u, _)| *u == led).map_or(l.color(), |(_, c)| *c);
        b.extend([led, c[0], c[1], c[2]]);
    }
    b.resize(a.len, 0);
    let mut out = vec![Feature(b)];
    if new {
        out.insert(0, Feature(order(&[0x4b])));
    }
    out
}

pub fn apex_brightness(n: u8) -> Vec<Step> {
    vec![Write(order(&[0x23, n]))]
}

/// `status`: the reply carries a status byte. No reply means the model lacks this setting.
pub fn read_brightness(io: &impl Port, status: bool, max: u8) -> Result<Option<Value>> {
    drain(io)?;
    io.write(&order(&[0xa3]))?;
    let mut b = [0; 64];
    let n = io.read(&mut b, 100)?.min(b.len());
    let level = match (&b[..n], status) {
        ([0xa3, 0, v, ..], true) | ([0xa3, v, ..], false) => Some(*v),
        _ => None,
    };
    Ok(level.filter(|v| *v <= max).map(|v| json!(v)))
}

pub fn apex3_tkl(l: &Look) -> Vec<Step> {
    vec![Write(if l.fx.code == 1 { order(&[0x22, 0xff]) } else { order(&[&[0x21, 0xff][..], &l.color().repeat(8)].concat()) })]
}

pub fn apex3(l: &Look) -> Vec<Step> {
    vec![Write(packet(33, &[(1, &[0x0b]), (3, &l.color().repeat(10))]))]
}

pub fn apex3_brightness(n: u8) -> Vec<Step> {
    vec![Write(packet(33, &[(1, &[0x0a]), (3, &[n])]))]
}

pub fn apex_old(l: &Look) -> Vec<Step> {
    let [r, g, b] = l.color();
    vec![Write(packet(33, &[(1, &[7]), (3, &[r, g, b, l.bright(0, 8)].repeat(5))]))]
}
