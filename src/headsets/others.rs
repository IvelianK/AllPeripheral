// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2020-2026 Bartholomew Ho and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 Holorigg
// SPDX-FileCopyrightText: 2026 mstfemre
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-FileCopyrightText: 2026 MertBak
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Brands with a single simple protocol.

use super::*;

#[derive(Clone, Copy)]
pub enum Variant {
    Epos { dongle: bool },
    /// Headset address: 4 through a receiver, 8 over USB.
    Jabra { address: u8 },
    Poly { bt600: bool },
    Lenovo,
    Fifine,
    FifineMic(Mic),
    Atk,
    RoccatEloAir,
    RoccatEloUsb,
    Moondrop,
    CreativeG6,
    /// ASUS ROG Delta S Wireless.
    RogDelta,
    /// AW920H.
    Alienware,
    /// Sound bar; ambient light only.
    EdifierHalo,
}
use Variant::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Mic {
    Am8Pro,
    Am9,
    A9,
    Am68,
}

/// Where a setting is in the report of the microphone. The lights and the equalizer in the middle change length.
#[derive(Clone, Copy)]
enum Place {
    At(usize),
    AfterEq(usize),
    /// With its 12 lights in the report.
    AfterLeds(usize),
}
use Place::*;

const JABRA_DB: [i8; 6] = [-9, -6, -3, 0, 3, 6];
const ATK_IDLE: [(u16, u8); 5] = [(0, 0xff), (15, 1), (20, 2), (30, 4), (60, 9)];

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    Ok(match v {
        Epos { dongle } => {
            epos_connected(io, dongle)?;
            let level = epos(io, dongle, 0x12, 3, None).and_then(|n| if n > 100 { rejected("battery level out of range") } else { Ok((Some(n as u32), false)) });
            let tone = epos(io, dongle, 0x0a, 0x0c, None).and_then(|n| if n > 255 { rejected("unknown value") } else { Ok(json!(n)) });
            vec![battery(level)?, with(sidetone(255), optional(tone)?), toggle("mic_noise", MIC, "Microphone noise cancellation")]
        }
        Jabra { address } => {
            let level = jabra_get(io, address, 0x12, 2).map(|p| (Some(p[1] as u32), p[0] & 1 != 0));
            let labels = ["Muted", "-9 dB", "-6 dB", "-3 dB", "0 dB", "+3 dB", "+6 dB"];
            vec![
                battery(level)?,
                with(choice("sidetone", SOUND, "Sidetone", &labels), optional(jabra_sidetone(io, address).map(|(muted, i)| json!(if muted { 0 } else { i + 1 })))?),
                toggle("limiter", SOUND, "Hearing protection"),
                toggle("voice", SOUND, "Voice prompts"),
                idle(90, 5),
                toggle("lights", LIGHT, "Busy light"),
            ]
        }
        Poly { bt600 } => {
            poly_open(io, bt600)?;
            let r = poly_ask(io, bt600, 2, 0x20, [0x0a, 0x1a, 0], 16, |op| op == 3).and_then(|r| {
                if r[12] < 2 { rejected("unknown battery level") } else { Ok((Some(r[11] as u32 * 100 / (r[12] as u32 - 1)), r[13] != 0)) }
            });
            let limit = choice("limiter", SOUND, "Noise exposure limit", &["Off", "85 dB", "80 dB"]);
            vec![battery(r)?, choice("sidetone", SOUND, "Sidetone", &["Low", "Medium", "High"]), limit, toggle("voice", SOUND, "Alert tones"), toggle("lights", LIGHT, "Busy light")]
        }
        Lenovo => vec![
            battery(lenovo(io, 1, &[]).map(|r| (Some(r[7] as u32), false)))?,
            sidetone(5),
            choice("eq_preset", SOUND, "Equalizer", &["Music", "Movie", "Game", "Voice"]),
            choice("limiter", SOUND, "Volume limiter", &["Off", "80 dB", "85 dB"]),
            choice("voice", SOUND, "Prompts", &["Off", "Voice", "Voice, with a beep on mute"]),
            toggle("mic_rotate", MIC, "Mute when the microphone is rotated"),
            toggle("mic_light", MIC, "Mute light"),
            choice("idle", POWER, "Power off when idle after", &["Never", "1 h", "2 h", "4 h", "8 h"]),
        ],
        Fifine => {
            let r = io.ask(&[0x55, 0x65, 1, 0], 64, 4, |r| r.len() >= 4 && r[0] == 0x55 && (matches!(r[1], 0x65 | 0x0a) || r[3] == 0x1a))?;
            if r[1] == 0x0a || r[3] == 0x1a {
                return Err(Error::Offline);
            }
            vec![battery(Ok((Some(r[2] as u32), r[3] == 3)))?, idle(90, 1), effects(&[("off", "Off", 0, false), ("static", "Static", 1, false), ("breathing", "Breathing", 1, false), ("rhythm", "Music rhythm", 1, false)])]
        }
        FifineMic(m) => {
            let r = fifine_mic_state(io)?;
            let leds = [15, 11, 13, 15][m as usize];
            let end = leds + 1 + 3 * r[leds] as usize + 1 + 100;
            let at = |p| match p {
                At(i) => r.get(i),
                AfterEq(i) => r.get(end + i),
                AfterLeds(i) => r.get(if r[leds] == 0 { i - 36 } else { i }),
            };
            // Each one takes only its own kind of value.
            fifine_mic(m).into_iter().map(|(_, p, s)| {
                let v = at(p).copied();
                known(known(s, v.map(|v| v != 0)), v)
            }).collect()
        }
        Atk => {
            let r = io.ask(&[0x55, 0x65, 1], 64, 5, |r| r.len() >= 5 && r[..2] == [0x55, 0x65] && matches!(r[3], 2 | 3))?;
            let level = if r[2] > 100 { rejected("battery level out of range") } else { Ok((Some(r[2] as u32), r[3] == 3)) };
            let preset = if r[4] < 3 { json!(r[4]) } else { Value::Null };
            vec![battery(level)?, sidetone(4), with(choice("eq_preset", SOUND, "Equalizer", &["Music", "Game", "Custom"]), preset), idle_choice(&ATK_IDLE.map(|i| i.0))]
        }
        RoccatEloAir => vec![toggle("lights", LIGHT, "Lights"), idle(60, 1)],
        RoccatEloUsb => vec![toggle("lights", LIGHT, "Lights")],
        Moondrop => {
            let level = moondrop(io, 0x27, 6)?[5];
            let level = if level > 100 { rejected("battery level out of range") } else { Ok((Some(level as u32), false)) };
            let (lights, voice) = (moondrop(io, 0x28, 1)?[0] != 0, moondrop(io, 0x2b, 3)?[0] != 0);
            vec![battery(level)?, with(toggle("voice", SOUND, "Voice prompts"), json!(voice)), with(toggle("lights", LIGHT, "Lights"), json!(lights))]
        }
        RogDelta => {
            let r = io.ask(&[0, 0x12, 7], 65, 2, |r| matches!(r, [0x12, 7, _, _, _, _, ..] | [0xff, 0xaa, ..]))?;
            match r[..] {
                // It turns itself off before reaching 0, which is what it says while it connects.
                [0x12, _, _, _, _, level @ 1..=100, ..] => vec![battery(Ok((Some(level as u32), false)))?],
                _ => return Err(Error::Offline),
            }
        }
        Alienware => {
            let r = io.ask(&[6, 0xc0, 0x0a], 62, 14, |r| r.starts_with(&[7, 0xc0, 0x0a, 9, 0]) && r.len() > 13 && r[3..13].iter().fold(0, |x, b| x ^ b) == r[13])?;
            if r[5] == 0 {
                return Err(Error::Offline);
            }
            let level = if r[8] == 1 { r[11] } else { r[6] };
            vec![battery(if (1..=100).contains(&level) { Ok((Some(level as u32), r[7] == 1)) } else { rejected("battery level out of range") })?]
        }
        CreativeG6 => vec![effects(&[("off", "Off", 0, false), ("static", "Static", 1, false)])],
        EdifierHalo => vec![effects(&HALO.map(|h| h.0))],
    })
}

/// Value, name, number of colors and whether it has speed.
type Fx = (&'static str, &'static str, u8, bool);
const HALO: [(Fx, u8); 7] = [
    (("off", "Off", 0, false), 0), (("static", "Static", 1, false), 3), (("breathing", "Breathing", 1, true), 1), (("rainbow", "Rainbow", 0, true), 2), (("glitter", "Color sparkle", 0, true), 4), (("flow", "Flowing light", 0, true), 5),
    (("shadows", "Shadows", 0, true), 6),
];

pub(super) fn effects(o: &[Fx]) -> Setting {
    let options = o.iter().map(|&(value, label, colors, speed)| EffectOpt { value, label, colors, speed, exact: true, ..Default::default() }).collect();
    unread("effect", LIGHT, "Effect", Kind::Effect { options, keys: vec![] }, "")
}

fn halo(io: &Io, payload: [u8; 7]) -> Result<()> {
    let mut m = [&[0x2e, 0xaa, 0xec, 0x6b, 0, 7], &payload[..]].concat();
    m.push(m[1..].iter().fold(0, |s: u8, x| s.wrapping_add(*x)));
    io.send(&m, 64)
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let on = (n > 0) as u8;
    match (v, id) {
        (Epos { dongle }, "sidetone" | "mic_noise") => {
            epos_connected(io, dongle)?;
            let command = if id == "sidetone" { 0x0b } else { 0x11 };
            if epos(io, dongle, 0x0a, command, Some(i.n))? != 0 { rejected("unsupported command") } else { Ok(()) }
        }
        (Jabra { address }, _) => {
            let (cmd, sub, payload) = match id {
                "sidetone" => {
                    let step = if n > 0 { n as usize - 1 } else { jabra_sidetone(io, address)?.1 };
                    (0x13, 0x7c, vec![(n == 0) as u8, JABRA_DB[step] as u8])
                }
                "lights" => (0x12, 8, vec![n, 0]),
                "voice" => (0x13, 0x3a, vec![n]),
                "idle" => (0x13, 0x90, vec![n / 5]),
                "limiter" => (0x13, 1, vec![n * 3]),
                _ => return invalid("unknown setting"),
            };
            match jabra(io, address, 2, cmd, sub, &payload)?[5] {
                0xff => Ok(()),
                _ => rejected("it did not confirm the change"),
            }
        }
        (Poly { bt600 }, _) => {
            let (group, item) = match id {
                "sidetone" => (4, 0x10),
                "lights" => (4, 9),
                "voice" => (4, 0x11),
                "limiter" => (0x0f, 0x0e),
                _ => return invalid("unknown setting"),
            };
            poly_open(io, bt600)?;
            poly_ask(io, bt600, 5, 0x20, [group, item, n], 0, |_| true).map(drop)
        }
        (Lenovo, _) => {
            let (cmd, value) = match id {
                "sidetone" => (0x0e, n),
                "eq_preset" => (2, n),
                "limiter" => (7, n),
                "voice" => (5, n),
                "mic_rotate" => (4, n),
                "mic_light" => (0x15, 1 - on),
                "idle" => (8, n),
                _ => return invalid("unknown setting"),
            };
            lenovo(io, cmd, &[1, value]).map(drop)
        }
        (Fifine, "idle") => io.send(&[0x55, 0x23, 1, if n == 0 { 0xff } else { n }], 64),
        (Fifine, "effect") => fifine_effect(io, i),
        (FifineMic(m), _) => {
            let Some((code, ..)) = fifine_mic(m).into_iter().find(|s| s.2.id == id) else { return invalid("unknown setting") };
            // The three levels first say which one it is.
            if let 0x0d..=0x0f = code {
                fifine_mic_set(io, 0x0c, code - 0x0d)?;
            }
            fifine_mic_set(io, code, n)?;
            if id == "mic_voice" {
                io.main.pause(100);
                fifine_mic_set(io, 5, 1)?;
            }
            Ok(())
        }
        (Atk, "sidetone") => io.send(&[0x55, 7, 1, on, n], 64),
        (Atk, "eq_preset") => io.send(&[0x55, 0x21, 1, n], 64),
        (Atk, "idle") => {
            let code = ATK_IDLE.iter().find(|c| c.0 == i.n).map_or(0xff, |c| c.1);
            io.send(&[0x55, 0x23, 1, code], 64)
        }
        (RoccatEloAir, "lights") => {
            let c = on * 0xff;
            paced(io, &[&[0xff, 2], &[0xff, 3, 0, 1, 0, 1], &[0xff, 4, 0, 0, c, c, c], &[0xff, 1]], 64, 75)
        }
        (RoccatEloAir, "idle") => {
            let [hi, lo] = (i.n * 60).to_be_bytes();
            io.ask(&[0xa1, 4, 6, 0x54, hi, lo], 64, 0, |_| true)?;
            io.main.pause(75);
            Ok(())
        }
        (RoccatEloUsb, "lights") => paced(io, &[&[0xff, 2], &[0xff, 3, 0, 1], &[0xff, 4, 0, 0, on * 0xf4], &[0xff, 1]], 16, 40),
        (CreativeG6, "effect") => {
            let ([r, g, b], bright) = if i.effect == "off" { ([0; 3], 0) } else { (i.color, 0xff) };
            io.send(&[0, 0x5a, 0x3a, 2, 6, 1], 64)?;
            io.send(&[0, 0x5a, 0x3a, 6, 4, 0, 3, 1, 0, 1], 64)?;
            io.send(&[0, 0x5a, 0x3a, 9, 0x0a, 0, 3, 1, 1, bright, b, g, r], 64)
        }
        (EdifierHalo, "effect") => {
            let mode = HALO.iter().find(|h| h.0.0 == i.effect).map_or(0, |h| h.1);
            halo(io, [0, 0, 0, 0, (mode != 0) as u8, 0xff, 0xff])?;
            if mode == 0 {
                return Ok(());
            }
            let [r, g, b] = i.color;
            halo(io, [0x13, mode, r, g, b, 0x3c, [1, 1, 5, 10][i.speed.min(3) as usize]])
        }
        (Moondrop, "lights") => moondrop_set(io, 0x28, &[on]),
        // The prompts' volume and voice travel in the same command.
        (Moondrop, "voice") => moondrop_set(io, 0x2b, &[&[on], &moondrop(io, 0x2b, 3)?[1..]].concat()),
        _ => invalid("unknown setting"),
    }
}

fn moondrop_ask(io: &Io, cmd: u8, len: usize) -> Result<Vec<u8>> {
    let r = io.ask(&[0x4b, 0x80, cmd, 0], 64, 4 + len, |r| r.len() >= 4 && r[..3] == [0x4b, 0x80, cmd])?;
    io.main.pause(50);
    if r[3] as usize == len { Ok(r[4..4 + len].to_vec()) } else { rejected("incomplete response") }
}

fn moondrop(io: &Io, cmd: u8, len: usize) -> Result<Vec<u8>> {
    if moondrop_ask(io, 0x31, 1)?[0] == 0 { Err(Error::Offline) } else { moondrop_ask(io, cmd, len) }
}

fn moondrop_set(io: &Io, cmd: u8, data: &[u8]) -> Result<()> {
    moondrop(io, cmd, data.len())?;
    io.send(&[&[0x4b, 1, cmd, data.len() as u8], data].concat(), 64)?;
    io.main.pause(50);
    if moondrop(io, cmd, data.len())? == data { Ok(()) } else { rejected("it did not store the change") }
}

/// They do not accept back-to-back commands.
fn paced(io: &Io, reports: &[&[u8]], len: usize, ms: u64) -> Result<()> {
    reports.iter().try_for_each(|r| {
        io.send(r, len)?;
        io.main.pause(ms);
        Ok(())
    })
}

fn fifine_mic(m: Mic) -> Vec<(u8, Place, Setting)> {
    let mute = (1, At(5), toggle("mic_mute", MIC, "Microphone muted"));
    let levels = [
        (0x0d, At(12), range("mic_volume", MIC, "Microphone volume", 27)),
        (0x0e, At(13), range("volume", SOUND, "Volume", 27)),
        (0x0f, At(14), range("mic_mix", MIC, "Monitor mix", 24)),
    ];
    if m == Mic::Am68 {
        let noise = choice("mic_noise", MIC, "Microphone noise reduction", &["Off", "Low", "Medium", "High"]);
        return [mute, (0x12, AfterLeds(154), noise)].into_iter().chain(levels).chain([(0, At(4), toggle("lights", LIGHT, "Lights"))]).collect();
    }
    let voices = [(0, "Off"), (2, "Old man"), (3, "Monster"), (4, "Robot"), (5, "Megaphone"), (6, "Child"), (7, "Female"), (8, "Male")];
    let voice = Kind::Choice { options: voices.map(|(v, l)| opt(v, l)).to_vec() };
    let patterns = Kind::Choice { options: (1..=[15, 12, 11][m as usize]).map(|p| opt(p, p.to_string())).collect() };
    let mut s = vec![
        mute,
        (2, At(8), toggle("mic_noise", MIC, "Microphone noise reduction")),
        (4, At(if m == Mic::A9 { 10 } else { 9 }), unread("mic_voice", MIC, "Voice effect", voice, "")),
        (0x11, AfterEq(0), toggle("lights", LIGHT, "Lights")),
        (0, At(4), unread("light_effect", LIGHT, "Effect", patterns, "")),
    ];
    if m == Mic::Am8Pro {
        s.extend(levels);
    }
    if m == Mic::A9 {
        let pickup = ["Cardioid", "Bidirectional", "Stereo", "Omnidirectional"];
        let pickup = Kind::Choice { options: (1..).zip(pickup).map(|(v, l)| opt(v, l)).collect() };
        s.push((0x12, AfterEq(1), unread("mic_pattern", MIC, "Pickup pattern", pickup, "")));
    }
    s
}

fn fifine_mic_state(io: &Io) -> Result<Vec<u8>> {
    let state = |r: &[u8]| {
        let r = r.strip_prefix(&[0]).unwrap_or(r);
        (r.len() >= 118 && r.starts_with(&[0xa5, 0x5a, 0xfe])).then(|| r.to_vec())
    };
    io.drain(0)?;
    io.send(&[0, 0xa5, 0x5a, 0xfe, 0, 0x16], 257)?;
    let mut b = [0; 257];
    if let Some(r) = io.main.input(&mut b).ok().and_then(|n| state(&b[..n])) {
        return Ok(r);
    }
    // Some send it on their own instead.
    let r = io.receive(500, |r| state(r).is_some())?;
    state(&r).ok_or(Error::Offline)
}

fn fifine_mic_set(io: &Io, code: u8, value: u8) -> Result<()> {
    io.send(&[0, 0xa5, 0x5a, 0xfe, 2, code, value, 0x16], 257)
}

fn fifine_effect(io: &Io, i: &Input) -> Result<()> {
    let (mode, count) = match i.effect {
        "off" => return io.send(&[0x55, 0x0c, 0], 64),
        "breathing" => (2, 0x80),
        "rhythm" => (3, 0x80),
        _ => (0, 8),
    };
    let mut reports = vec![vec![0x55, 0x0c, 1], vec![0x55, 2, 0], vec![0x55, 3, mode, count, 0, 0x0a, 0]];
    for base in (0..count).step_by(4) {
        let colors = (base..base + 4).flat_map(|e| i.color.map(|c| (c as f64 * (1.0 - e as f64 / 128.0)) as u8));
        reports.push([0x55, 4, base, 0].into_iter().chain(colors).collect());
    }
    reports.extend([vec![0x55, 5, 0], vec![0x55, 1, 0]]);
    paced(io, &reports.iter().map(Vec::as_slice).collect::<Vec<_>>(), 64, 10)
}

fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0xff, |crc, b| (0..8).fold(crc ^ b, |c, _| if c & 0x80 != 0 { (c << 1) ^ 7 } else { c << 1 }))
}

fn epos_connected(io: &Io, dongle: bool) -> Result<()> {
    if dongle && epos_send(io, 1, 1, 9, None)? == 0 { Err(Error::Offline) } else { Ok(()) }
}

fn epos(io: &Io, dongle: bool, group: u8, command: u8, value: Option<u16>) -> Result<u16> {
    epos_send(io, if dongle { 5 } else { 1 }, group, command, value)
}

fn epos_send(io: &Io, target: u8, group: u8, command: u8, value: Option<u16>) -> Result<u16> {
    let mut body = vec![group, 0, command, 0];
    body.extend(value.into_iter().flat_map(u16::to_le_bytes));
    let report = [&[1, 0xeb, 0xfe, 1, 0, 4, 0, target, 0, body.len() as u8, 0, crc8(&body), 0], &body[..]].concat();
    // If the receiver answers instead of the headset, the headset is not there.
    let from = |r: &[u8]| u16::from_le_bytes([r[7], r[8]]);
    let r = io.ask(&report, 107, 0, |r| {
        epos_body(r).is_some_and(|b| b[..4] == [group, 0, command, 0]) && (from(r) == target as u16 - 1 || (target == 5 && from(r) == 1))
    })?;
    if from(&r) != target as u16 - 1 {
        return Err(Error::Offline);
    }
    match epos_body(&r) {
        Some([_, _, _, _, lo, hi]) => Ok(u16::from_le_bytes([*lo, *hi])),
        _ => rejected("unknown response"),
    }
}

fn epos_body(r: &[u8]) -> Option<&[u8]> {
    if !r.starts_with(&[1, 0xeb, 0xfe]) {
        return None;
    }
    let len = u16::from_le_bytes([*r.get(9)?, *r.get(10)?]) as usize;
    let crc = u16::from_le_bytes([*r.get(11)?, *r.get(12)?]);
    let body = r.get(13..13 + len)?;
    (len >= 4 && len.is_multiple_of(2) && crc == crc8(body) as u16).then_some(body)
}

fn jabra(io: &Io, address: u8, kind: u8, cmd: u8, sub: u8, payload: &[u8]) -> Result<Vec<u8>> {
    let seq = io.seq.get() as u8;
    io.seq.set(seq.wrapping_add(1) as u16);
    let request = [&[5, address, 0, seq, kind << 6 | (6 + payload.len() as u8), cmd, sub], payload].concat();
    let r = io.ask(&request, 64, 7, |r| r.len() >= 5 && r[0] == 5 && r[4] >> 6 == 3 && r[3] == seq)?;
    match (r[5], r[6]) {
        (0xfe, 0xf3..=0xf5) => Err(Error::Offline),
        (0xfe, 0xf6 | 0xff) => rejected("the headset does not have that setting"),
        (0xfe, _) => rejected("unsupported command"),
        _ => Ok(r),
    }
}

/// Every read carries at least two data bytes.
fn jabra_get(io: &Io, address: u8, cmd: u8, sub: u8) -> Result<[u8; 2]> {
    let r = jabra(io, address, 1, cmd, sub, &[])?;
    if r[4] & 0x3f < 8 || r.len() < 9 { rejected("incomplete response") } else { Ok([r[7], r[8]]) }
}

/// Whether it is muted and its position in `JABRA_DB`.
fn jabra_sidetone(io: &Io, address: u8) -> Result<(bool, usize)> {
    let [muted, db] = jabra_get(io, address, 0x13, 0x7c)?;
    JABRA_DB.iter().position(|d| *d == db as i8).map_or_else(|| rejected("unknown value"), |i| Ok((muted == 1, i)))
}

fn poly_open(io: &Io, bt600: bool) -> Result<()> {
    if bt600 {
        // Wakes a freshly powered headset. On Windows that report may belong to another collection and fail.
        let _ = io.send(&[6, 1], 2);
    }
    for address in [0, 0x20] {
        poly_ask(io, bt600, 1, address, [1, 2, 0], 0, |op| op == 8)?;
    }
    Ok(())
}

fn poly_ask(io: &Io, bt600: bool, op: u8, address: u8, [group, item, value]: [u8; 3], min: usize, accept: impl Fn(u8) -> bool) -> Result<Vec<u8>> {
    let request = [7, 1, 1, 0x10, if op == 2 { 6 } else { 7 }, address, 0, 0, op, group, item, value];
    io.ask(&request, if bt600 { 64 } else { 504 }, min, |r| r.len() > 10 && r[..4] == [7, 1, 1, 0x10] && r[5] == address >> 4 && r[9..11] == [group, item] && accept(r[8]))
}

fn lenovo(io: &Io, cmd: u8, payload: &[u8]) -> Result<Vec<u8>> {
    io.drain(0)?;
    io.main.feature(&padded(&[&[0x24, cmd], payload].concat(), 61))?;
    let r = io.receive(WAIT, |r| r.len() == 61 && r[..2] == [0x27, cmd])?;
    if r[2] != 0 { Err(Error::Offline) } else { Ok(r) }
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    #[test]
    fn rog_delta() {
        let f = Fake::new([&[0x12, 7, 0, 0, 9, 64], &[0xff, 0xaa, 0, 0, 0, 0], &[0x12, 7, 0, 0, 9, 0xfe]]);
        assert_eq!(text(&read(&f.io(), RogDelta).unwrap(), "battery"), "64 %");
        assert_eq!(f.sent(), [(vec![0, 0x12, 7], 65)]);
        assert_eq!([(); 2].map(|()| read(&f.io(), RogDelta).unwrap_err()), [Error::Offline, Error::Offline]);
    }

    #[test]
    fn alienware() {
        let reply = |b: [u8; 9]| [&[7, 0xc0, 0x0a, 9, 0][..], &b[..8], &[b[..8].iter().fold(9, |x, b| x ^ b) ^ b[8]]].concat();
        let f = Fake::new([&reply([1, 90, 0, 0, 0, 0, 0, 0, 1]), &reply([1, 77, 0, 0, 0, 0, 0, 0, 0]), &reply([1, 77, 1, 1, 0, 0, 40, 0, 0]), &reply([0, 77, 0, 0, 0, 0, 0, 0, 0])]);
        assert_eq!(text(&read(&f.io(), Alienware).unwrap(), "battery"), "77 %");
        assert_eq!(f.sent(), [(vec![6, 0xc0, 0x0a], 62)]);
        assert_eq!(text(&read(&f.io(), Alienware).unwrap(), "battery"), "40 %, charging");
        assert_eq!(read(&f.io(), Alienware).err(), Some(Error::Offline));
    }

    #[test]
    fn epos_h3pro() {
        let v = Epos { dongle: true };
        let request = [1, 0xeb, 0xfe, 1, 0, 4, 0, 1, 0, 4, 0, 0x7a, 0, 1, 0, 9];
        let connected = [1, 0xeb, 0xfe, 1, 0, 4, 0, 0, 0, 6, 0, 0x35, 0, 1, 0, 9, 0, 1, 0];
        let disconnected = [1, 0xeb, 0xfe, 1, 0, 4, 0, 0, 0, 6, 0, 0x20, 0, 1, 0, 9, 0, 0, 0];
        let battery40 = |from| [1, 0xeb, 0xfe, 1, 0, 4, 0, from, 0, 6, 0, 0x5f, 0, 0x12, 0, 3, 0, 0x28, 0];
        let tone = |from| [1, 0xeb, 0xfe, 1, 0, 4, 0, from, 0, 6, 0, 0xab, 0, 0x0a, 0, 0x0c, 0, 0xad, 0];
        let f = Fake::new([&connected, &battery40(4), &tone(4)]);
        let s = read_all(&f, |io| read(io, v));
        writable(&s, |id, i| write(&Fake::default().io(), v, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "sidetone")), (json!("40 %"), json!(0xad)));
        let sent = f.sent();
        assert_eq!(sent[0], (request.to_vec(), 107));
        assert_eq!(sent[1].0[7], 5);
        assert_eq!(read(&Fake::new([&disconnected]).io(), v).unwrap_err(), Error::Offline);
        assert_eq!(read(&Fake::new([&connected, &battery40(1)]).io(), v).unwrap_err(), Error::Offline);
        let cable = Epos { dongle: false };
        let f = Fake::default();
        assert!(write(&f.io(), cable, "sidetone", &n(255)).is_err());
        assert_eq!(f.sent(), [(vec![1, 0xeb, 0xfe, 1, 0, 4, 0, 1, 0, 6, 0, 0xef, 0, 0x0a, 0, 0x0b, 0, 0xff], 107)]);
        assert_eq!(text(&read(&Fake::new([&battery40(0), &tone(0)]).io(), cable).unwrap(), "battery"), "40 %");
    }

    #[test]
    fn jabra_link() {
        let v = Jabra { address: 4 };
        let f = Fake::new([&[5, 0, 4, 9, 0xc8, 0x12, 2, 0, 1], &[5, 0, 4, 0, 0xc8, 0x12, 2, 1, 80], &[5, 0, 4, 1, 0xc8, 0x13, 0x7c, 0, 0xfd]]);
        let s = read_all(&f, |io| read(io, v));
        writable(&s, |id, i| write(&Fake::default().io(), v, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "sidetone")), (json!("80 %, charging"), json!(3)));
        assert_eq!(f.sent(), [(vec![5, 4, 0, 0, 0x46, 0x12, 2], 64), (vec![5, 4, 0, 1, 0x46, 0x13, 0x7c], 64)]);
        let ack = |seq| [5, 0, 4, seq, 0xc6, 0xff, 0];
        let f = Fake::new([&[5, 0, 4, 0, 0xc8, 0x13, 0x7c, 0, 6], &ack(1)]);
        write(&f.io(), v, "sidetone", &n(0)).unwrap();
        assert_eq!(f.sent()[1].0, [5, 4, 0, 1, 0x88, 0x13, 0x7c, 1, 6]);
        for (id, value, want) in [("idle", 30, [0x87, 0x13, 0x90, 6]), ("limiter", 1, [0x87, 0x13, 1, 3]), ("voice", 1, [0x87, 0x13, 0x3a, 1]), ("lights", 1, [0x88, 0x12, 8, 1]), ("sidetone", 1, [0x88, 0x13, 0x7c, 0])] {
            let f = Fake::new([&ack(0)]);
            write(&f.io(), v, id, &n(value)).unwrap();
            assert_eq!(f.0.borrow().sent[0][..8], [&[5, 4, 0, 0], &want[..]].concat(), "{id}");
        }
        assert_eq!(read(&Fake::new([&[5, 0, 4, 0, 0xc6, 0xfe, 0xf4]]).io(), v).unwrap_err(), Error::Offline);
        assert!(matches!(write(&Fake::new([&[5, 0, 4, 0, 0xc6, 0xfe, 0xff]]).io(), v, "voice", &n(1)), Err(Error::Rejected(_))));
    }

    #[test]
    fn poly() {
        let hello = |from| [7, 1, 1, 0x10, 7, from, 0, 0, 8, 1, 2];
        let level = [7, 1, 1, 0x10, 0x0c, 2, 0, 0, 3, 0x0a, 0x1a, 5, 11, 1, 1, 0x2c];
        let f = Fake::new([&hello(0), &[0x9b, 1], &hello(2), &level]);
        let s = read_all(&f, |io| read(io, Poly { bt600: true }));
        assert_eq!(text(&s, "battery"), "50 %, charging");
        writable(&s, |id, i| write(&Fake::default().io(), Poly { bt600: true }, id, i));
        let sent = f.sent();
        assert_eq!(sent[0], (vec![6, 1], 2));
        assert_eq!(sent[1], (vec![7, 1, 1, 0x10, 7, 0, 0, 0, 1, 1, 2], 64));
        assert_eq!(sent[2], (vec![7, 1, 1, 0x10, 7, 0x20, 0, 0, 1, 1, 2], 64));
        assert_eq!(sent[3], (vec![7, 1, 1, 0x10, 6, 0x20, 0, 0, 2, 0x0a, 0x1a], 64));
        let f = Fake::new([&hello(0), &hello(2), &[7, 1, 1, 0x10, 7, 2, 0, 0, 0x0a, 4, 0x10, 2]]);
        write(&f.io(), Poly { bt600: false }, "sidetone", &n(2)).unwrap();
        let sent = f.sent();
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[2], (vec![7, 1, 1, 0x10, 7, 0x20, 0, 0, 5, 4, 0x10, 2], 504));
    }

    #[test]
    fn lenovo_voip() {
        let mut r = [0; 61];
        (r[0], r[1], r[7]) = (0x27, 1, 66);
        let f = Fake::new([&r]);
        let s = read_all(&f, |io| read(io, Lenovo));
        assert_eq!(text(&s, "battery"), "66 %");
        writable(&s, |id, i| write(&Fake::default().io(), Lenovo, id, i));
        assert_eq!(f.sent(), [(vec![0x24, 1], 61)]);
        r[2] = 1;
        assert_eq!(read(&Fake::new([&r]).io(), Lenovo).unwrap_err(), Error::Offline);
        for (id, value, cmd, want) in [("sidetone", 5, 0x0e, 5), ("limiter", 2, 7, 2), ("mic_light", 1, 0x15, 0), ("idle", 4, 8, 4), ("eq_preset", 3, 2, 3), ("voice", 1, 5, 1), ("mic_rotate", 1, 4, 1)] {
            let mut r = [0; 61];
            (r[0], r[1]) = (0x27, cmd);
            let f = Fake::new([&r]);
            write(&f.io(), Lenovo, id, &n(value)).unwrap();
            assert_eq!(f.0.borrow().sent[0][..4], [0x24, cmd, 1, want], "{id}");
        }
    }

    #[test]
    fn report_55() {
        let f = Fake::new([&[0x55, 0x10, 0, 0, 0], &[0x55, 0x65, 88, 3, 1]]);
        let s = read_all(&f, |io| read(io, Atk));
        writable(&s, |id, i| write(&Fake::default().io(), Atk, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "eq_preset")), (json!("88 %, charging"), json!(1)));
        assert_eq!(f.sent(), [(vec![0x55, 0x65, 1], 64)]);
        write(&f.io(), Atk, "sidetone", &n(4)).unwrap();
        write(&f.io(), Atk, "sidetone", &n(0)).unwrap();
        write(&f.io(), Atk, "eq_preset", &n(2)).unwrap();
        write(&f.io(), Atk, "idle", &n(60)).unwrap();
        write(&f.io(), Atk, "idle", &n(0)).unwrap();
        let sent: Vec<_> = f.sent().into_iter().map(|(b, _)| b).collect();
        assert_eq!(sent, [vec![0x55, 7, 1, 1, 4], vec![0x55, 7, 1], vec![0x55, 0x21, 1, 2], vec![0x55, 0x23, 1, 9], vec![0x55, 0x23, 1, 0xff]]);
    }

    #[test]
    fn openrgb_lights() {
        let light = |effect, speed| Input { effect, color: [1, 2, 3], speed, ..Default::default() };
        let f = Fake::default();
        write(&f.io(), CreativeG6, "effect", &light("static", 0)).unwrap();
        assert_eq!(f.sent(), [(vec![0, 0x5a, 0x3a, 2, 6, 1], 64), (vec![0, 0x5a, 0x3a, 6, 4, 0, 3, 1, 0, 1], 64), (vec![0, 0x5a, 0x3a, 9, 0x0a, 0, 3, 1, 1, 0xff, 3, 2, 1], 64)]);
        let f = Fake::default();
        write(&f.io(), EdifierHalo, "effect", &light("breathing", 3)).unwrap();
        write(&f.io(), EdifierHalo, "effect", &light("off", 0)).unwrap();
        // Sum of bytes 1 to 12, without the report number.
        let on = vec![0x2e, 0xaa, 0xec, 0x6b, 0, 7, 0, 0, 0, 0, 1, 0xff, 0xff, 7];
        let off = vec![0x2e, 0xaa, 0xec, 0x6b, 0, 7, 0, 0, 0, 0, 0, 0xff, 0xff, 6];
        assert_eq!(f.sent(), [(on, 64), (vec![0x2e, 0xaa, 0xec, 0x6b, 0, 7, 0x13, 1, 1, 2, 3, 0x3c, 10, 0x68], 64), (off, 64)]);
        for v in [CreativeG6, EdifierHalo] {
            writable(&read(&Fake::default().io(), v).unwrap(), |id, i| write(&Fake::default().io(), v, id, i));
        }
    }

    #[test]
    fn moondrop_gm01() {
        let link = [0x4b, 0x80, 0x31, 1, 1];
        let light = |on| [0x4b, 0x80, 0x28, 1, on];
        let voice = |on| [0x4b, 0x80, 0x2b, 3, on, 7, 2];
        let level = [0x4b, 0x80, 0x27, 6, 0, 0, 0, 0, 0, 64];
        let f = Fake::new([&link[..], &level, &link, &light(1), &link, &voice(0)]);
        let s = read_all(&f, |io| read(io, Moondrop));
        assert_eq!((text(&s, "battery"), text(&s, "lights"), text(&s, "voice")), (json!("64 %"), json!(true), json!(false)));
        assert_eq!(f.sent()[..2], [(vec![0x4b, 0x80, 0x31], 64), (vec![0x4b, 0x80, 0x27], 64)]);
        let f = Fake::new([&link[..], &voice(0), &link, &voice(0), &link, &voice(1)]);
        write(&f.io(), Moondrop, "voice", &n(1)).unwrap();
        assert!(f.sent().contains(&(vec![0x4b, 1, 0x2b, 3, 1, 7, 2], 64)));
        let f = Fake::new([&link[..], &light(1), &link, &light(1)]);
        assert!(matches!(write(&f.io(), Moondrop, "lights", &n(0)), Err(Error::Rejected(_))));
        assert_eq!(read(&Fake::new([&[0x4b, 0x80, 0x31, 1, 0]]).io(), Moondrop).unwrap_err(), Error::Offline);
        assert!(read(&Fake::new([&link[..], &[0x4b, 0x80, 0x27, 9, 0, 0, 0, 0, 0, 0]]).io(), Moondrop).is_err());
    }

    #[test]
    fn fifine_microphones() {
        // The report and offsets of the source.
        let state = |m, bytes: &[(usize, u8)]| {
            let mut r = vec![0; 257];
            r[1..5].copy_from_slice(&[0xa5, 0x5a, 0xfe, 0x96]);
            bytes.iter().for_each(|(i, b)| r[i + 1] = *b);
            read(&Fake::new([&r]).io(), FifineMic(m)).unwrap()
        };
        let s = state(Mic::Am8Pro, &[(4, 5), (5, 1), (12, 27), (14, 12), (15, 12), (52, 1), (153, 1)]);
        assert_eq!(["light_effect", "mic_mute", "mic_volume", "mic_mix", "lights", "mic_voice"].map(|id| text(&s, id)), [json!(5), json!(true), json!(27), json!(12), json!(true), json!(0)]);
        writable(&s, |id, i| write(&Fake::default().io(), FifineMic(Mic::Am8Pro), id, i));
        assert_eq!(text(&state(Mic::Am8Pro, &[(15, 2), (123, 1)]), "lights"), json!(true));
        let s = state(Mic::A9, &[(13, 9), (10, 3), (142, 1), (143, 4)]);
        assert_eq!(["mic_voice", "lights", "mic_pattern"].map(|id| text(&s, id)), [json!(3), json!(true), json!(4)]);
        writable(&s, |id, i| write(&Fake::default().io(), FifineMic(Mic::A9), id, i));
        assert_eq!(text(&state(Mic::Am68, &[(15, 12), (154, 2)]), "mic_noise"), json!(2));
        assert_eq!(text(&state(Mic::Am68, &[(118, 3)]), "mic_noise"), json!(3));
        // A color sent by the computer, and more lights than fit.
        let s = state(Mic::Am8Pro, &[(4, 16), (15, 255)]);
        assert_eq!(["light_effect", "lights"].map(|id| text(&s, id)), [Value::Null, Value::Null]);
        assert_eq!(read(&Fake::new([&[0, 0xa5, 0x5a, 0xfe]]).io(), FifineMic(Mic::Am9)).unwrap_err(), Error::Offline);

        let f = Fake::default();
        write(&f.io(), FifineMic(Mic::Am8Pro), "mic_noise", &n(1)).unwrap();
        write(&f.io(), FifineMic(Mic::Am8Pro), "volume", &n(9)).unwrap();
        write(&f.io(), FifineMic(Mic::Am9), "mic_voice", &n(4)).unwrap();
        let command = |code, v| (vec![0, 0xa5, 0x5a, 0xfe, 2, code, v, 0x16], 257);
        assert_eq!(f.sent(), [command(2, 1), command(0x0c, 1), command(0x0e, 9), command(4, 4), command(5, 1)]);
    }

    #[test]
    fn fifine() {
        let f = Fake::new([&[0x55, 0x65, 60, 3]]);
        let s = read_all(&f, |io| read(io, Fifine));
        assert_eq!(text(&s, "battery"), "60 %, charging");
        writable(&s, |id, i| write(&Fake::default().io(), Fifine, id, i));
        for off in [[0x55, 0x0a, 0, 0], [0x55, 0x65, 0, 0x1a]] {
            assert_eq!(read(&Fake::new([&off]).io(), Fifine).unwrap_err(), Error::Offline);
        }
        f.sent();
        write(&f.io(), Fifine, "idle", &n(0)).unwrap();
        write(&f.io(), Fifine, "effect", &Input { effect: "off", ..Default::default() }).unwrap();
        assert_eq!(f.sent(), [(vec![0x55, 0x23, 1, 0xff], 64), (vec![0x55, 0x0c], 64)]);
        write(&f.io(), Fifine, "effect", &Input { effect: "static", color: [255, 128, 0], ..Default::default() }).unwrap();
        let sent: Vec<_> = f.sent().into_iter().map(|(b, _)| b).collect();
        assert_eq!(sent[..3], [vec![0x55, 0x0c, 1], vec![0x55, 2], vec![0x55, 3, 0, 8, 0, 0x0a]]);
        assert_eq!(sent[3], [0x55, 4, 0, 0, 255, 128, 0, 253, 127, 0, 251, 126, 0, 249, 125]);
        assert_eq!(sent[4][..5], [0x55, 4, 4, 0, 247]);
        assert_eq!(sent[5..], [vec![0x55, 5], vec![0x55, 1]]);
        write(&f.io(), Fifine, "effect", &Input { effect: "breathing", color: [255; 3], ..Default::default() }).unwrap();
        assert_eq!(f.sent().len(), 3 + 32 + 2);
    }

    #[test]
    fn roccat() {
        for v in [RoccatEloAir, RoccatEloUsb] {
            writable(&read(&Fake::default().io(), v).unwrap(), |id, i| write(&Fake::default().io(), v, id, i));
        }
        let f = Fake::new([&[0xa1]]);
        write(&f.io(), RoccatEloAir, "lights", &n(1)).unwrap();
        assert_eq!(f.sent(), [(vec![0xff, 2], 64), (vec![0xff, 3, 0, 1, 0, 1], 64), (vec![0xff, 4, 0, 0, 0xff, 0xff, 0xff], 64), (vec![0xff, 1], 64)]);
        write(&f.io(), RoccatEloAir, "idle", &n(60)).unwrap();
        assert_eq!(f.sent(), [(vec![0xa1, 4, 6, 0x54, 0x0e, 0x10], 64)]);
        write(&f.io(), RoccatEloUsb, "lights", &n(0)).unwrap();
        write(&f.io(), RoccatEloUsb, "lights", &n(1)).unwrap();
        let sent = f.sent();
        assert_eq!((sent[2].clone(), sent[6].clone()), ((vec![0xff, 4], 16), (vec![0xff, 4, 0, 0, 0xf4], 16)));
    }
}
