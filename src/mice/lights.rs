// SPDX-FileCopyrightText: 2020-2023 Adam Honse
// SPDX-FileCopyrightText: 2020-2021 B Horn
// SPDX-FileCopyrightText: 2020 Santeri Pikarinen
// SPDX-FileCopyrightText: 2021-2022 Chris M
// SPDX-FileCopyrightText: 2022-2024 Morgan Guimard
// SPDX-FileCopyrightText: 2022 Dracrius
// SPDX-FileCopyrightText: 2024 Frans Meulenbroeks
// SPDX-FileCopyrightText: 2024 Bobby Quantum
// SPDX-FileCopyrightText: 2024 Ensar S
// SPDX-FileCopyrightText: 2024 Wayne Riordan
// SPDX-FileCopyrightText: 2025 Kosta A
// SPDX-FileCopyrightText: 2025 mi4code
// SPDX-FileCopyrightText: 2026 Clari and JAO1988
// SPDX-FileCopyrightText: 2021-2022 Mola19
// SPDX-FileCopyrightText: 2026 Victor Perin
// SPDX-FileCopyrightText: 2026 A Ingram
// SPDX-FileCopyrightText: 2026 Anatoly U.
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Mice for which only the lights are known, and they cannot be read. From OpenRGB (GPL-2.0-or-later).

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    Rival3,
    Rival3Wireless,
    Rival5,
    Rival700,
    Aerox3,
    Aerox5,
    /// Whether it goes through the receiver and whether it is the Aerox 9.
    AeroxWireless(bool, bool),
    TrustGxt114,
    TrustGxt180,
    Spatha,
    StrixClaw,
    MotospeedV70,
    HoltekA070,
    AorusM2,
    N5312a,
    LenovoM300,
    Areson,
    Redragon,
    ModelI,
    MsiGm11,
    AocGm500,
    Instant,
    /// The AntEsports Instant numbers the effects differently.
    InstantGm600,
    Lexip,
    NzxtLift,
    PulsefireDart,
    /// MM530, MM720, MM730: color command.
    CoolerMaster(u8),
    Mm711,
    Mm712,
    ViperV550,
    Bloody,
    Tecknet,
    RevengerSt,
    /// The HyperX ones only keep the color while they receive it.
    Surge,
    FpsPro,
    Raid,
    Haste,
    HyperXMat,
    Mm700,
}
use Variant::*;

type Mode = (EffectOpt, u8);

pub(super) const SIDES: [Zone; 3] = [("light_front", "Front"), ("light_middle", "Middle"), ("light_rear", "Rear")];
const SIDES_CLICK: [Zone; 4] = [SIDES[0], SIDES[1], SIDES[2], ("light_click", "On click")];
const LOGO_WHEEL: [Zone; 2] = [("light_logo", "Logo"), ("light_wheel", "Wheel")];

const RANDOM: EffectOpt = fx("breathing_rgb", "Color breathing", 0, true, false);
const ARROW: EffectOpt = fx("wave", "Tide", 0, true, true);
const REACT: EffectOpt = fx("reactive", "Reactive", 1, true, false);
const FLASH: EffectOpt = fx("flash", "Flash", 1, true, false);
const RAINBOW: EffectOpt = fx("rainbow", "Rainbow", 0, true, false);
const PLAIN: [Mode; 1] = [(STATIC, 0)];
const LIVE: [Mode; 3] = [(fx("own", "Its own lights", 0, false, false), 0), (OFF, 0), (STATIC, 0)];

/// Zones, effects with their number and whether it has brightness.
fn describe(v: Variant) -> (&'static [Zone], &'static [Mode], bool) {
    match v {
        Rival3 => (WHOLE, const { &[(STATIC, 4), (BREATHING, 1), (SPECTRUM_PLAIN, 0), (fx("breathing_rgb", "Color breathing", 0, false, false), 5), (fx("disco", "Disco", 0, false, false), 6)] }, true),
        Rival3Wireless | Aerox3 | AeroxWireless(_, false) => (&SIDES, &PLAIN, true),
        Aerox5 | AeroxWireless(_, true) => (&SIDES_CLICK, &PLAIN, true),
        Rival5 => (&[("light", "Effect"), ("light_click", "On click")], const { &[(OFF, 0), (STATIC, 1), (fx("rainbow", "Rainbow", 0, false, false), 2)] }, true),
        Rival700 => (&LOGO_WHEEL, &PLAIN, false),
        TrustGxt114 => (WHOLE, const { &[(OFF, 0x28), (STATIC, 0x28), (BREATHING, 0x22), (fx("blink", "Blink", 1, true, false), 0x42)] }, true),
        Spatha => (const { &[("light_side", "Side"), LOGO_WHEEL[1], LOGO_WHEEL[0]] }, const { &[(STATIC, 1), (fx("breathing", "Breathing", 2, false, false), 0x0a), (SPECTRUM_PLAIN, 5), (fx("random", "Random colors", 0, false, false), 6), (REACTIVE_PLAIN, 0x0c), (fx("battery", "Battery level", 0, false, false), 0x0b)] }, true),
        StrixClaw => (const { &[LOGO_WHEEL[1], LOGO_WHEEL[0]] }, const { &[(OFF, 0), (fx("on", "On", 0, false, false), 1)] }, true),
        MotospeedV70 => (WHOLE, const { &[(OFF, 0), (STATIC, 1), (BREATHING, 3), (SPECTRUM, 4), (WAVE, 5)] }, true),
        TrustGxt180 => (WHOLE, const { &[(OFF, 4), (STATIC, 1), (BREATHING, 2), (SPECTRUM, 3)] }, true),
        HoltekA070 => (WHOLE, const { &[(STATIC, 1), (BREATHING, 2)] }, false),
        AorusM2 => (WHOLE, const { &[(OFF, 1), (STATIC, 1), (BREATHING, 2), (SPECTRUM, 3), (FLASH, 4), (fx("double_flash", "Double flash", 1, true, false), 5)] }, true),
        N5312a => (WHOLE, const { &[(OFF, 3), (STATIC, 2), (BREATHING, 0), (fx("breathing_once", "Single breath", 1, true, false), 1)] }, true),
        LenovoM300 => (WHOLE, const { &[(OFF, 0), (STATIC, 3), (fx("breathing", "Breathing", 2, false, false), 2), (fx("rainbow", "Rainbow", 0, false, false), 1)] }, true),
        Areson => (WHOLE, const { &[(OFF, 4), (STATIC, 2), (BREATHING, 1), (SPECTRUM, 3), (RAINBOW, 0), (fx("wave_color", "Tide, one color", 1, true, false), 5), (RANDOM, 7)] }, true),
        Redragon => (WHOLE, const { &[(STATIC, 2), (BREATHING_PLAIN, 4), (fx("breathing_rgb", "Color breathing", 0, false, false), 1), (fx("wave", "Tide", 0, false, false), 0), (fx("rainbow", "Rainbow", 0, false, false), 8), (fx("flash", "Flash", 1, false, false), 0x10)] }, false),
        ModelI => (WHOLE, const { &[(OFF, 0), (STATIC, 1), (fx("flash", "Flash", 0, true, false), 2), (BREATHING, 4), (SPECTRUM, 6), (fx("wave", "Tide", 0, true, false), 0x10), (fx("chase", "Chase", 0, true, false), 0x11), (fx("wave_2", "Soft tide", 0, true, false), 0x14), (RANDOM, 0x15)] }, true),
        MsiGm11 => (WHOLE, const { &[(OFF, 0), (STATIC, 2), (BREATHING, 3), (REACT, 7), (ARROW, 1), (fx("radar", "Radar", 0, true, true), 4), (fx("horizon", "Horizon", 0, true, true), 5), (fx("ripple", "Ripple", 0, true, true), 6)] }, true),
        AocGm500 => (WHOLE, const { &[(STATIC, 0), (BREATHING, 1), (fx("blink", "Blink", 1, true, false), 2), (SPECTRUM, 0x80), (ARROW, 3), (fx("rainbow", "Rainbow", 0, true, true), 0x83), (fx("dpi", "By DPI", 0, false, false), 4)] }, true),
        Instant => (WHOLE, const { &[(OFF, 0), (STATIC, 0x0a), (BREATHING, 8), (SPECTRUM, 6), (ARROW, 7), (fx("fill", "Fill", 0, true, true), 3), (fx("loop", "Loop", 0, true, true), 4)] }, true),
        InstantGm600 => (
            WHOLE,
            const { &[(OFF, 0), (STATIC, 0x0a), (BREATHING, 9), (SPECTRUM, 6), (ARROW, 7), (fx("fill", "Fill", 0, true, true), 3), (fx("loop", "Loop", 0, true, true), 4), (fx("flicker", "Flicker", 0, true, false), 0xb8), (fx("ripple", "Ripple", 0, true, false), 0xba)] },
            true,
        ),
        Lexip => (WHOLE, &PLAIN, false),
        NzxtLift => (WHOLE, &PLAIN, false),
        PulsefireDart => (&LOGO_WHEEL, const { &[(STATIC, 0), (SPECTRUM, 0x12), (BREATHING, 0x20), (REACT, 0x30)] }, true),
        CoolerMaster(_) => (WHOLE, const { &[(OFF, 0xfe), (STATIC, 0), (BREATHING, 1), (SPECTRUM, 2), (fx("stars", "Starlight", 2, true, false), 3), (fx("indicator", "Indicator", 1, false, false), 4)] }, true),
        Mm711 => (WHOLE, const { &[(OFF, 0xfe), (STATIC, 0), (BREATHING, 1), (SPECTRUM, 2), (fx("indicator", "Indicator", 1, false, false), 4)] }, true),
        Mm712 => (WHOLE, const { &[(OFF, 3), (STATIC, 0), (BREATHING, 1), (SPECTRUM, 2)] }, true),
        ViperV550 | Bloody => (WHOLE, &PLAIN, false),
        Tecknet => (WHOLE, const { &[(OFF, 0), (STATIC, 0), (BREATHING, 1)] }, true),
        Surge => (&[("light_strip", "Light strip"), LOGO_WHEEL[0]], &LIVE, true),
        Raid => (const { &[LOGO_WHEEL[1], LOGO_WHEEL[0]] }, &LIVE, true),
        FpsPro | Haste | HyperXMat => (WHOLE, &LIVE, true),
        Mm700 => (&[("light_left", "Left"), ("light_right", "Right"), LOGO_WHEEL[0]], &LIVE, true),
        RevengerSt => (&[("light_base", "Bottom"), LOGO_WHEEL[1], LOGO_WHEEL[0]], const { &[(OFF, 0), (STATIC, 1)] }, true),
    }
}

pub(super) fn read(v: Variant) -> Vec<Setting> {
    let (zones, modes, bright) = describe(v);
    let help = if beat(v).is_some() { crate::keyboards::LIVE_HELP } else { "" };
    let effects = |z: &Zone| modes.iter().filter(|m| z.0 != "light_click" || v != Rival5 || m.0.colors == 1 || m.1 == 0).map(|m| m.0.clone()).collect::<Vec<_>>();
    let mut s: Vec<Setting> = zones.iter().map(|z| Setting { help, ..effect(z.0, z.1, &effects(z)) }).collect();
    if bright {
        s.push(brightness(100));
    }
    s
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let (zones, modes, _) = describe(v);
    if beat(v).is_some() {
        return live(d, v, zones, id, i);
    }
    d.light(zones, id, i, |zone, i, bright| match modes.iter().find(|m| m.0.value == i.effect) {
        Some(m) => paint(d, v, zone as u8, m.1, i, bright),
        None => invalid("unknown effect"),
    })
}

/// How often the colors have to be sent, in milliseconds, for those that drop them.
fn beat(v: Variant) -> Option<u64> {
    match v {
        Surge | FpsPro | Haste | HyperXMat => Some(50),
        Raid => Some(1000),
        // Left alone, it goes back to its lights after a while.
        Mm700 => Some(10_000),
        _ => None,
    }
}

/// All the zones go together, so the whole is sent with the new part and only then is it kept.
fn live(d: &Dev, v: Variant, zones: &[Zone], id: &str, i: &Input) -> Result<()> {
    let mut lit = d.lit.borrow().clone();
    if id == "brightness" {
        if lit.effects.is_empty() {
            return invalid("choose a light effect first");
        }
        lit.bright = Some(i.n as u8);
    } else {
        let Some(at) = zones.iter().position(|z| z.0 == id) else { return invalid("unknown setting") };
        lit.effects.retain(|(z, _)| *z != at);
        lit.effects.push((at, i.clone()));
    }
    if !stream(d, v, &lit)? && v == Mm700 {
        d.io.send(&[0, 8, 1, 3, 0, 1], 65)?;
    }
    d.lit.replace(lit);
    Ok(())
}

/// Sends once more what the mouse drops. A part left to its own lights is dark while another has a color.
pub(super) fn again(d: &Dev, v: Variant) -> Option<std::time::Duration> {
    let beat = beat(v)?;
    match stream(d, v, &d.lit.borrow()) {
        Ok(false) => None,
        // Something that does not answer is tried less often.
        r => Some(std::time::Duration::from_millis(if r.is_ok() { beat } else { 1000 })),
    }
}

/// Whether there was something to send.
fn stream(d: &Dev, v: Variant, lit: &Lit) -> Result<bool> {
    if lit.effects.iter().all(|(_, i)| i.effect == "own") {
        return Ok(false);
    }
    let color = |zone| lit.effects.iter().find(|(z, i)| *z == zone && i.effect == "static").map_or([0; 3], |(_, i)| i.color.map(|c| scale(lit.bright.unwrap_or(100), c)));
    let [r, g, b] = color(0);
    let second = color(1);
    match v {
        Surge => {
            let mut m = padded(&[7, 0x14, 0, 0xa0], 264);
            for (at, c) in [(0x08, r), (0x28, g), (0x48, b)] {
                m[at..at + 32].fill(c);
            }
            m[0x6c..0x6f].copy_from_slice(&second);
            d.set(&m, 264)?;
        }
        FpsPro => d.set(&[7, 0x0a, r, g, b, 0, 0, 0, 0xa0], 264)?,
        Raid => d.set(&[7, 0x0a, r, g, b, second[0], second[1], second[2], 0xa0], 264)?,
        Haste => {
            d.set(&[0, 4, 0xf2, 0, 0, 0, 0, 0, 2], 65)?;
            d.set(&[0, 0x81, r, g, b, 0, 0, 0, 2], 65)?;
        }
        HyperXMat => {
            d.set(&[0, 4, 0xf2, 0, 0, 0, 0, 0, 0, 2], 65)?;
            let m = [&[0][..], &[0x81, r, g, b].repeat(16)].concat();
            d.set(&m, 65)?;
            d.set(&m, 65)?;
        }
        Mm700 => {
            let logo = color(2);
            d.io.drain(0)?;
            d.io.send(&[0, 8, 1, 3, 0, 2], 65)?;
            d.io.send(&[0, 8, 0x0d, 0, 1], 65)?;
            d.io.send(&[0, 8, 6, 0, 9, 0, 0, 0, r, second[0], logo[0], g, second[1], logo[1], b, second[2], logo[2]], 65)?;
        }
        _ => {}
    }
    Ok(true)
}

fn bright_byte(percent: u8) -> u8 {
    scale(percent, 0xff)
}

/// An order of the Motospeed V70 and what it answers, after the report number.
fn v70_ask(d: &Dev, [order, a, b]: [u8; 3]) -> Result<Vec<u8>> {
    let sum = 0xff_u8.wrapping_sub(order.wrapping_add(a).wrapping_add(b));
    d.set(&[0, order, a, b, 0, 0, 0, 0, sum], 9)?;
    d.port().pause(20);
    d.get(0, 9, 9)
}

/// Reads a profile, changes it and writes it if it is another.
fn v70_change(d: &Dev, profile: u8, change: impl FnOnce(&mut [u8])) -> Result<()> {
    d.io.drain(0)?;
    v70_ask(d, [0x8c, profile, 0])?;
    let mut old = vec![];
    for _ in 0..2 {
        let part = d.io.receive(500, |_| true)?;
        if part.len() != 64 {
            return rejected("incomplete response");
        }
        old.extend(part);
    }
    if old.iter().all(|b| *b == old[0]) && matches!(old[0], 0 | 0xff) {
        return rejected("incomplete response");
    }
    let mut new = old.clone();
    change(&mut new);
    if new == old {
        return Ok(());
    }
    v70_ask(d, [0x0c, profile, 128])?;
    for part in new.chunks(64) {
        d.io.send(&[&[0], part].concat(), 65)?;
        d.port().pause(20);
    }
    Ok(())
}

/// Of the Pulsefire Dart, which does tell its brightness.
pub(super) fn dart(d: &Dev, id: &str, i: &Input, bright: u8) -> Result<()> {
    let (zones, modes, _) = describe(PulsefireDart);
    match (zones.iter().position(|z| z.0 == id), modes.iter().find(|m| m.0.value == i.effect)) {
        (Some(zone), Some(m)) => paint(d, PulsefireDart, zone as u8, m.1, i, bright),
        _ => invalid("unknown setting"),
    }
}

/// Sum of the first bytes.
fn sum(b: &[u8]) -> u8 {
    b.iter().fold(0, |s, x| s.wrapping_add(*x))
}

fn paint(d: &Dev, v: Variant, zone: u8, mode: u8, i: &Input, bright: u8) -> Result<()> {
    let [r, g, b] = i.color;
    let [r2, g2, b2] = i.color2;
    let off = i.effect == "off";
    // Effects without speed arrive with 0, which `pace` takes as the slowest.
    let speed = |v: [u8; 3]| if i.speed == 0 { 0 } else { pace(i, v) };
    let out = |b: &[u8], len: usize| d.io.send(b, len);
    let pause = |ms: u64| d.port().pause(ms);
    match v {
        Rival3 => {
            for z in 1..=4 {
                out(&[0, 5, 0, z, r, g, b, bright], 8)?;
            }
            out(&[0, 6, 0, if mode == 1 { pace(i, [3, 2, 1]) } else { mode }], 4)?;
            out(&[0, 9], 10)
        }
        Rival700 => d.set(&[0, 5, zone, r, g, b, 0, 0, 0, 0, 0, 0, zone, 1], 579),
        Rival5 => {
            if zone == 1 {
                d.set(&[0, 0x26, !off as u8, 0, r, g, b], 64)?;
            } else if mode == 2 {
                d.set(&[0, 0x22, 0xff, 3], 64)?;
            } else {
                let mut m = vec![0, 0x21, 0xff, 3];
                m.extend([r, g, b].repeat(10));
                d.set(&m, 64)?;
            }
            let level = match bright {
                88.. => 0x64,
                63.. => 0x32,
                38.. => 0x19,
                13.. => 0x0c,
                _ => 0,
            };
            d.set(&[0, 0x23, level], 64)
        }
        Aerox3 | Aerox5 => {
            d.set(&[0, 0x2d], 65)?;
            let mut m = vec![0, 0x21, 1 << zone];
            if zone == 3 {
                (m[1], m[2]) = (0x26, 1);
                m.push(0);
            } else {
                m.resize(3 + 3 * zone as usize, 0);
            }
            m.extend([r, g, b]);
            for m in [&m[..], &[0, 0x23, bright], &[0, 0x11]] {
                out(m, 65)?;
                pause(2);
            }
            Ok(())
        }
        Rival3Wireless | AeroxWireless(..) => {
            d.set(&[0, 0x2d], 64)?;
            let radio = matches!(v, AeroxWireless(true, _));
            let send = |m: &[u8]| -> Result<()> {
                let mut m = m.to_vec();
                m[1] |= if radio { 0x40 } else { 0 };
                out(&m, 64)?;
                if radio {
                    // The receiver answers once it has forwarded the command; otherwise there is no telling whether it arrived.
                    d.io.receive(250, |_| true)?;
                }
                Ok(())
            };
            match (v, zone) {
                (Rival3Wireless, _) => send(&[0, 0x13, zone, r, g, b])?,
                (_, 3) => send(&[0, 0x26, 1, 0, r, g, b])?,
                _ => send(&[0, 0x21, 1, zone, r, g, b])?,
            }
            send(&[0, 0x23, bright / 10])?;
            if v == Rival3Wireless { Ok(()) } else { send(&[0, 0x11, 0]) }
        }
        TrustGxt114 => {
            let level = if i.speed == 0 { 0x12 + scale(bright, 0x90) } else { pace(i, [0x12, 0x3a, 0x62]) };
            let mut m = padded(&[4], 154);
            m[8] = 0x4c;
            m[71..79].copy_from_slice(&[0x11, 0xb0, 0, 0x89, 0x0e, 0x9d, 0xa7, 0xb7]);
            m[79..90].fill(0x80);
            m[93..97].copy_from_slice(&[mode, 0, 0, level]);
            for at in [101, 108, 109, 113, 114, 115, 117, 118, 119, 124, 127, 128, 131, 134, 135, 138, 139, 141, 142, 143, 144] {
                m[at] = 0xff;
            }
            m[103..106].copy_from_slice(&[r, g, b]);
            m[148..].copy_from_slice(&[0x58, 0x30, 0x31, 0x30, 0x31, 0x30]);
            d.set(&m, 154)
        }
        Spatha => {
            let mut all = vec![mode, scale(bright, 15) * 0x11];
            match i.effect {
                "static" | "reactive" => all.extend(i.color),
                "breathing" => all.extend([i.color, i.color2].concat()),
                // It takes twelve colors: once around the wheel.
                "spectrum" => all.extend((0..12).flat_map(|n| [0, 8, 4].map(|first| match (n + first) % 12 { 0..=2 | 10.. => 0xff, 3 | 9 => 0x80, _ => 0 }))),
                _ => {}
            }
            for (at, value) in (0x11 + 38 * zone..).zip(all) {
                d.set(&[0x0c, 0xc4, 0x0f, 0, at, value], 9)?;
                d.get(0x0c, 9, 0)?;
                pause(15);
            }
            Ok(())
        }
        StrixClaw if zone == 0 => d.set(&[7, 7, 1, mode], 9),
        StrixClaw => d.set(&[7, 0x0a, 1, 0, if off { 0 } else { bright_byte(bright) }], 9),
        MotospeedV70 => {
            let speed = speed([10, 5, 1]);
            let bright = if matches!(i.effect, "static" | "spectrum") { bright_byte(bright) } else { 0xff };
            let now = v70_ask(d, [0x82, 0, 0])?[2];
            let put = |m: &mut [u8]| m[0x47..0x4a].copy_from_slice(&[mode, bright, speed]);
            // The eight colors of the palette are in the first profile, whichever is in use.
            if matches!(i.effect, "static" | "breathing") {
                v70_change(d, 0, |m| {
                    m[0x18..0x30].copy_from_slice(&i.color.repeat(8));
                    if now == 0 {
                        put(m);
                    }
                })?;
                if now == 0 {
                    return Ok(());
                }
            }
            v70_change(d, now, put)
        }
        TrustGxt180 => d.set(&[3, 6, 0xbb, 0xaa, 0x2a, 0, 0x0a, 0, r, g, b, mode, 0, scale(bright, 5), speed([0x0a, 5, 0])], 64),
        HoltekA070 => {
            d.set(&[7, 0x0a, 0, r, g, b], 8)?;
            d.set(&[7, 0x0b, 1, if mode == 2 { pace(i, [2, 3, 4]) } else { mode }], 8)
        }
        AorusM2 => d.set(&[0xcc, mode, if off { 0 } else { bright }, r, g, b, speed([0x16, 0x0b, 0])], 8),
        N5312a => {
            d.set(&[7, 0xa0], 8)?;
            d.set(&[7, 0x0b, 1, r, g, b], 8)?;
            d.set(&[7, 0x0a, mode, 1, 1, 1, speed([1, 5, 0x0a]).max(1), scale(bright, 0x64).max(0x0a)], 8)
        }
        LenovoM300 => {
            let mut m = vec![0; 65];
            m[..6].copy_from_slice(&[0, 0x25, 0, 1, 1, 0x0c]);
            m[6] = mode;
            // How far the checksum reaches.
            let end = match i.effect {
                "rainbow" => {
                    (m[7], m[9]) = (0x64, 0x0a);
                    0x0a
                }
                "breathing" => {
                    (m[7], m[9], m[0x0a]) = (0x64, 2, 3);
                    m[0x0c..0x12].copy_from_slice(&[r, g, b, r2, g2, b2]);
                    0x12
                }
                "off" => {
                    m[6] = 3;
                    7
                }
                _ => {
                    m[7] = bright.max(1);
                    m[9..12].copy_from_slice(&[r, g, b]);
                    0x0c
                }
            };
            m[0x40] = sum(&m[..end]);
            out(&m, 65)
        }
        Areson => {
            const BRIGHT: [u8; 10] = [0x19, 0x32, 0x4b, 0x64, 0x7d, 0x96, 0xaf, 0xc8, 0xe1, 0xff];
            let level = if off || bright == 0 { 0 } else { BRIGHT[(bright as usize * 10).div_ceil(100) - 1] };
            let speed = if mode == 0 { pace(i, [0x2d, 0x19, 3]) } else { speed([0xff, 0xaa, 0x28]) };
            let mut m = vec![8, 7, 0, 0, 0xa0, 7, mode, r, g, b, speed, level];
            m.push(0x55u8.wrapping_sub(sum(&m[6..])));
            m.extend([0, 0, 0, 0x4a]);
            d.set(&m, 17)
        }
        Redragon => {
            // The command writes to the mouse memory, in the color area of profile 1.
            let store = |at: u16, data: &[u8]| {
                let [lo, hi] = at.to_le_bytes();
                let mut m = vec![2, 0xf3, lo, hi, data.len() as u8, 0, 0, 0];
                m.extend_from_slice(data);
                d.set(&m, 16)?;
                d.set(&[2, 0xf1, 2, 4], 16)
            };
            store(0x002c, &[0])?;
            store(0x0449, &[r, g, b, 1, 0, mode])
        }
        ModelI => {
            const PALETTE: [[u8; 3]; 7] = [[0xff, 0, 0], [0xff, 0xa5, 0], [0xff, 0xff, 0], [0, 0xff, 0], [0, 0x7f, 0xff], [0, 0, 0xff], [0x8b, 0, 0xff]];
            let mut m = vec![0; 64];
            m[..6].copy_from_slice(&[0xa1, 0x0c, 0, 0, 0, 0]);
            m[5] = 1;
            m[16] = mode;
            if matches!(i.effect, "static" | "breathing") {
                m[17..20].copy_from_slice(&i.color);
            } else if !off {
                m[17..38].copy_from_slice(PALETTE.as_flattened());
            }
            (m[56], m[58]) = (scale(bright, 64), speed([1, 32, 64]));
            d.set(&m, 64)
        }
        MsiGm11 => {
            let send = |b: &[u8]| -> Result<()> {
                let mut m = vec![0];
                m.extend(padded(b, 7));
                m.push(0xff - sum(&m[1..]));
                d.set(&m, 9)?;
                pause(5);
                Ok(())
            };
            send(&[3, 3, 0x0f, 0xf2, 0x40])?;
            if off {
                return send(&[5]);
            }
            send(&[0x85, mode])?;
            send(&[5, mode, 0, scale(bright, 0xff)])?;
            if mode == 2 {
                // Fixed eight-color palette, with the chosen one in the last slot.
                send(&[0x10, 0, 0x18])?;
                let mut p = vec![0, 0xff, 0, 0, 0xff, 0xff, 0, 0, 0xff, 0, 0, 0xff, 0xff, 0, 0, 0xff, 0xff, 0, 0xff, 0xff, 0xff, 0xff, r, g, b];
                p.resize(32, 0);
                p.push(0xd0);
                out(&p, 33)?;
                pause(5);
                return send(&[5, 2, 8, 7]);
            }
            let low = if i.direction == 0 { index(i.color) + 1 } else { i.direction - 1 };
            send(&[5, mode, 8, i.speed.max(1) << 4 | low])
        }
        AocGm500 => {
            let mut m = vec![0x20, 3, 1, mode, speed([3, 2, 1]), scale(bright, 3), i.direction.saturating_sub(1), 1, 2, 0xff, 0, 0, 0, 1, 3, 0xff, 0x7f, 0, 0, 1, 4, 0, 0, 0xff, 0, 1, 5, 0, 0xff, 0, 0, 1, 6, 0xff, 0, 0xff, 0, 1, 7, 0xff, 0xff, 0, 0, 0, 0x0a, 0x0a, 0, 0, 0x14, 8, 0];
            m.extend([r, g, b, r, g, b]);
            m.resize(58, 0);
            m.extend([0x32, 0x32]);
            d.set(&m, 60)
        }
        Instant | InstantGm600 => {
            let tone = |i: u8, [r, g, b]: [u8; 3]| d.set(&[7, 0x14, i << 4 | (15 - g / 16), (15 - r / 16) << 4 | (15 - b / 16)], 8);
            let shades = |c| (0..6).try_for_each(|i| tone(2 * i, c));
            if off {
                d.set(&[7, 0x13, 0xff, 0xa0], 8)?;
                return shades([0; 3]);
            }
            let send = || d.set(&[7, 0x13, 0xff, mode << 4 | speed([0, 2, 5]), i.direction.saturating_sub(1) << 4 | 0x0b, 0x0f - scale(bright, 7), mode & 0xf0], 8);
            send()?;
            if matches!(i.effect, "static" | "breathing") { shades(i.color) } else { Ok(()) }
        }
        Lexip => out(&[0, 0x24, 1, r, g, b, 0, 0x64, 0x80], 64),
        NzxtLift => {
            let mut m = vec![0x43, 0xae, 0, 0x10, 2, 0x3f];
            m.resize(24, 0);
            m.push(6);
            m.extend([r, g, b, 0].repeat(6));
            out(&m, 64)
        }
        PulsefireDart => {
            let led = if zone == 0 { 0 } else { 0x10 };
            out(&[0, 0xd2, led, mode, 8, r, g, b, r, g, b, bright, speed([0x64, 0x32, 0])], 65)?;
            pause(2);
            out(&[0, 0xde, 0xff], 65)?;
            pause(2);
            Ok(())
        }
        CoolerMaster(_) | Mm711 => {
            let send = |m: &[u8]| -> Result<()> {
                out(m, 65)?;
                // It answers every command; the content is not needed.
                d.port().read(&mut [0; 65], 250).map(drop)
            };
            let speeds = if v == Mm711 { [0x5f, 0x38, 0x20] } else { [0x3c, 0x31, 0x26] };
            let bright = match i.effect {
                "spectrum" => scale(bright, 0x7f),
                _ => scale(bright, 0xff),
            };
            send(&[0, 0x41, 0x80])?;
            let apply = [0, 0x51, 0x28, 0, 0, mode];
            let mut m = match v {
                CoolerMaster(cmd) => {
                    send(&apply)?;
                    let flag = if matches!(i.effect, "breathing" | "indicator") { 0x20 } else { 0 };
                    let mut m = vec![0, 0x51, cmd, 0, 0, mode, speed(speeds), flag, 0xff, 0xff, bright, r, g, b, 0, 0, 0];
                    if i.effect == "stars" {
                        (m[7], m[8], m[9]) = (0, 0x21, 0xff);
                        m[14..17].copy_from_slice(&i.color2);
                    }
                    m.resize(65, 0xff);
                    m
                }
                _ => vec![0, 0x51, 0x2b, 0, 0, mode, speed(speeds), 0x20, 0xff, 0xff, bright, r, g, b],
            };
            if !off {
                send(&std::mem::take(&mut m))?;
            }
            if v == Mm711 {
                send(&apply)?;
            }
            send(&[0, 0x50, 0x55])
        }
        Mm712 => {
            out(&[0, 0x44, 0x81, 2], 65)?;
            let max = if mode == 2 { 0x7f } else { 0xff };
            out(&[0, 0x4c, 0x81, 4, mode, 0xff, scale(bright, max), speed([0, 2, 4]), r, g, b, 0xff], 65)?;
            out(&[0, 0x4c, 0x81, 8, mode], 65)
        }
        ViperV550 => {
            const START: [u8; 64] = [
                1, 0, 0x12, 0x12, 0, 0, 0, 0, 0x70, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x50, 0xde, 0x8d, 0x77, 9, 0xdf, 0x8d, 0x77, 0, 0, 0, 0, 0, 0, 0, 0, 0x30, 0x58, 0x7c, 0x77, 0x78, 0x81, 0x43, 0, 0x30, 0x58, 0x7c, 0x77, 0x8c, 0x5d,
                0x9b, 0x77, 0, 0, 0x3d, 0, 0x98, 0xf5, 0x19, 8, 0, 0, 0, 0xee,
            ];
            d.set(&START, 64)?;
            (0..7).try_for_each(|led| {
                let mut m = padded(&[1, 0x13, led, 0xff, r, g, b], 64);
                m[63] = m.iter().fold(1, |s, x| s ^ x);
                d.set(&m, 64)
            })
        }
        Bloody => {
            d.set(&[7, 3, 6, 1], 64)?;
            d.set(&[7, 3, 6, 0, 0, 0, 0, 0, 1], 64)?;
            d.set(&[&[7, 3, 6, 2, 0, 0, 0, 0], &[r, g, b].repeat(15)[..]].concat(), 64)
        }
        Surge | FpsPro | Raid | Haste | HyperXMat | Mm700 => stream(d, v, &d.lit.borrow()).map(drop),
        // Colors are inverted.
        Tecknet => d.set(&[2, 4, !r, !g, !b, if off { 0 } else { scale(bright, 3) }, if mode == 1 { pace(i, [6, 3, 1]) } else { 0 }], 16),
        RevengerSt => {
            let page = (zone == 0) as u8;
            let at = [0x77, 0x55, 0xe6][zone as usize];
            let set = |at: u8, x: u8| d.set(&[0, 0xc4, 0x0f, 0, at, page, x], 9);
            set(at, mode)?;
            if off {
                return Ok(());
            }
            for (k, x) in [r, g, b].into_iter().enumerate() {
                set(at + 2 + k as u8, x)?;
            }
            set(at + 1, scale(bright, 0xff))
        }
    }
}

/// The closest of the eight fixed GM11 colors.
fn index([r, g, b]: [u8; 3]) -> u8 {
    let m = r.max(g).max(b);
    if m == 0 {
        return 0;
    }
    [[[0, 4], [2, 3]], [[0, 5], [1, 6]]][(r == m) as usize][(g == m) as usize][(b == m) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, Test, ok, trimmed};

    #[test]
    fn messages() {
        let fixed = json!({"effect": "static", "colors": ["#010203"]});
        let check = |v: Variant, id: &str, value: &Value, want: &[(&[u8], usize)]| {
            let t = Test::new(Proto::Light(v), []);
            t.replies([&[1; 64]; 8]);
            ok(&t, id, value.clone(), want);
        };
        check(Rival3, "light", &fixed, &[(&[0, 5, 0, 1, 1, 2, 3, 100], 8), (&[0, 5, 0, 2, 1, 2, 3, 100], 8), (&[0, 5, 0, 3, 1, 2, 3, 100], 8), (&[0, 5, 0, 4, 1, 2, 3, 100], 8), (&[0, 6, 0, 4], 4), (&[0, 9], 10)]);
        check(Rival700, "light_wheel", &fixed, &[(&[0, 5, 1, 1, 2, 3, 0, 0, 0, 0, 0, 0, 1, 1], 579)]);
        check(Aerox3, "light_rear", &fixed, &[(&[0, 0x2d], 65), (&[0, 0x21, 4, 0, 0, 0, 0, 0, 0, 1, 2, 3], 65), (&[0, 0x23, 100], 65), (&[0, 0x11], 65)]);
        check(Aerox5, "light_click", &fixed, &[(&[0, 0x2d], 65), (&[0, 0x26, 1, 0, 1, 2, 3], 65), (&[0, 0x23, 100], 65), (&[0, 0x11], 65)]);
        check(AeroxWireless(true, false), "light_middle", &fixed, &[(&[0, 0x2d], 64), (&[0, 0x61, 1, 1, 1, 2, 3], 64), (&[0, 0x63, 10], 64), (&[0, 0x51], 64)]);
        check(Rival3Wireless, "light_front", &fixed, &[(&[0, 0x2d], 64), (&[0, 0x13, 0, 1, 2, 3], 64), (&[0, 0x23, 10], 64)]);
        check(TrustGxt180, "light", &fixed, &[(&[3, 6, 0xbb, 0xaa, 0x2a, 0, 0x0a, 0, 1, 2, 3, 1, 0, 5], 64)]);
        let trust = |mode, level, c: [u8; 3]| {
            let mut m = [&[4, 0, 0, 0, 0, 0, 0, 0, 0x4c][..], &[0; 62], &[0x11, 0xb0, 0, 0x89, 0x0e, 0x9d, 0xa7, 0xb7], &[0x80; 11], &[0, 0, 0, mode, 0, 0, level], &[0; 51], &[0x58, 0x30, 0x31, 0x30, 0x31, 0x30]].concat();
            m[103..106].copy_from_slice(&c);
            for at in [101, 108, 109, 113, 114, 115, 117, 118, 119, 124, 127, 128, 131, 134, 135, 138, 139, 141, 142, 143, 144] {
                m[at] = 0xff;
            }
            m
        };
        check(TrustGxt114, "light", &fixed, &[(&trust(0x28, 0xa2, [1, 2, 3]), 154)]);
        check(TrustGxt114, "light", &json!({"effect": "blink", "colors": ["#010203"], "speed": 3}), &[(&trust(0x42, 0x62, [1, 2, 3]), 154)]);
        check(TrustGxt114, "light", &json!({"effect": "off"}), &[(&trust(0x28, 0xa2, [0; 3]), 154)]);
        check(StrixClaw, "light_wheel", &json!({"effect": "on"}), &[(&[7, 7, 1, 1], 9)]);
        check(StrixClaw, "light_logo", &json!({"effect": "on"}), &[(&[7, 0x0a, 1, 0, 0xff], 9)]);
        check(StrixClaw, "light_logo", &json!({"effect": "off"}), &[(&[7, 0x0a, 1], 9)]);
        let spatha: Vec<[u8; 6]> = [1, 0xff, 1, 2, 3].into_iter().zip(0x37..).map(|(v, at)| [0x0c, 0xc4, 0x0f, 0, at, v]).collect();
        check(Spatha, "light_wheel", &fixed, &spatha.iter().map(|m| (&m[..], 9)).collect::<Vec<_>>());
        check(HoltekA070, "light", &json!({"effect": "breathing", "colors": ["#010203"], "speed": 3}), &[(&[7, 0x0a, 0, 1, 2, 3], 8), (&[7, 0x0b, 1, 4], 8)]);
        check(AorusM2, "light", &json!({"effect": "off", "colors": []}), &[(&[0xcc, 1], 8)]);
        check(N5312a, "light", &fixed, &[(&[7, 0xa0], 8), (&[7, 0x0b, 1, 1, 2, 3], 8), (&[7, 0x0a, 2, 1, 1, 1, 1, 0x64], 8)]);
        // The checksum goes in the last byte.
        let mut m = vec![0, 0x25, 0, 1, 1, 0x0c, 3, 100, 0, 1, 2, 3];
        m.resize(64, 0);
        m.push(0x25 + 2 + 0x0c + 3 + 100 + 6);
        check(LenovoM300, "light", &fixed, &[(&m, 65)]);
        check(Areson, "light", &fixed, &[(&[8, 7, 0, 0, 0xa0, 7, 2, 1, 2, 3, 0, 0xff, 0x4e, 0, 0, 0, 0x4a], 17)]);
        check(Redragon, "light", &fixed, &[(&[2, 0xf3, 0x2c, 0, 1], 16), (&[2, 0xf1, 2, 4], 16), (&[2, 0xf3, 0x49, 4, 6, 0, 0, 0, 1, 2, 3, 1, 0, 2], 16), (&[2, 0xf1, 2, 4], 16)]);
        let mut m = vec![0xa1, 0x0c, 0, 0, 0, 1];
        m.resize(16, 0);
        m.extend([1, 1, 2, 3]);
        m.resize(56, 0);
        m.push(64);
        check(ModelI, "light", &fixed, &[(&m, 64)]);
        check(MsiGm11, "light", &json!({"effect": "breathing", "colors": ["#ff0000"], "speed": 2}), &[(&[0, 3, 3, 0x0f, 0xf2, 0x40, 0, 0, 0xb8], 9), (&[0, 0x85, 3, 0, 0, 0, 0, 0, 0x77], 9), (&[0, 5, 3, 0, 0xff, 0, 0, 0, 0xf8], 9), (&[0, 5, 3, 8, 0x21, 0, 0, 0, 0xce], 9)]);
        check(Instant, "light", &json!({"effect": "wave", "colors": [], "speed": 3, "direction": 2}), &[(&[7, 0x13, 0xff, 0x75, 0x1b, 8], 8)]);
        check(Lexip, "light", &fixed, &[(&[0, 0x24, 1, 1, 2, 3, 0, 0x64, 0x80], 64)]);
        check(PulsefireDart, "light_wheel", &fixed, &[(&[0, 0xd2, 0x10, 0, 8, 1, 2, 3, 1, 2, 3, 100], 65), (&[0, 0xde, 0xff], 65)]);
        check(Mm711, "light", &fixed, &[(&[0, 0x41, 0x80], 65), (&[0, 0x51, 0x2b, 0, 0, 0, 0, 0x20, 0xff, 0xff, 0xff, 1, 2, 3], 65), (&[0, 0x51, 0x28], 65), (&[0, 0x50, 0x55], 65)]);
        let mut m = vec![0, 0x51, 0x2c, 0, 0, 1, 0x31, 0x20, 0xff, 0xff, 0xff, 1, 2, 3, 0, 0, 0];
        m.resize(65, 0xff);
        check(CoolerMaster(0x2c), "light", &json!({"effect": "breathing", "colors": ["#010203"]}), &[(&[0, 0x41, 0x80], 65), (&[0, 0x51, 0x28, 0, 0, 1], 65), (&m, 65), (&[0, 0x50, 0x55], 65)]);
        // The source's checksum for the first LED with a zero color is 0xec, and 1 ^ 2 ^ 3 does not change it.
        let v550: Vec<Vec<u8>> = (0..7).map(|led| [&[1, 0x13, led, 0xff, 1, 2, 3][..], &[0; 56], &[0xec ^ led]].concat()).collect();
        let start = [&[1, 0, 0x12, 0x12, 0, 0, 0, 0, 0x70, 0, 0, 0][..], &[0xff; 8], &[0x50, 0xde, 0x8d, 0x77, 9, 0xdf, 0x8d, 0x77], &[0; 8], &[0x30, 0x58, 0x7c, 0x77, 0x78, 0x81, 0x43, 0, 0x30, 0x58, 0x7c, 0x77, 0x8c, 0x5d, 0x9b, 0x77, 0, 0, 0x3d, 0, 0x98, 0xf5, 0x19, 8, 0, 0, 0, 0xee]].concat();
        let want: Vec<(&[u8], usize)> = std::iter::once(&start).chain(&v550).map(|b| (&b[..], 64)).collect();
        check(ViperV550, "light", &fixed, &want);
        check(Bloody, "light", &fixed, &[(&[7, 3, 6, 1], 64), (&[7, 3, 6, 0, 0, 0, 0, 0, 1], 64), (&[&[7, 3, 6, 2, 0, 0, 0, 0], &[1, 2, 3].repeat(15)[..]].concat(), 64)]);
        check(Tecknet, "light", &json!({"effect": "breathing", "colors": ["#010203"], "speed": 3}), &[(&[2, 4, 254, 253, 252, 3, 1], 16)]);
        check(RevengerSt, "light_base", &fixed, &[(&[0, 0xc4, 0x0f, 0, 0x77, 1, 1], 9), (&[0, 0xc4, 0x0f, 0, 0x79, 1, 1], 9), (&[0, 0xc4, 0x0f, 0, 0x7a, 1, 2], 9), (&[0, 0xc4, 0x0f, 0, 0x7b, 1, 3], 9), (&[0, 0xc4, 0x0f, 0, 0x78, 1, 0xff], 9)]);
        check(RevengerSt, "light_logo", &json!({"effect": "off", "colors": []}), &[(&[0, 0xc4, 0x0f, 0, 0xe6], 9)]);
        m[5] = 4;
        m[6] = 0;
        check(CoolerMaster(0x2c), "light", &json!({"effect": "indicator", "colors": ["#010203"]}), &[(&[0, 0x41, 0x80], 65), (&[0, 0x51, 0x28, 0, 0, 4], 65), (&m, 65), (&[0, 0x50, 0x55], 65)]);
        check(Mm712, "light", &json!({"effect": "spectrum", "colors": [], "speed": 2}), &[(&[0, 0x44, 0x81, 2], 65), (&[0, 0x4c, 0x81, 4, 2, 0xff, 0x7f, 2, 0, 0, 0, 0xff], 65), (&[0, 0x4c, 0x81, 8, 2], 65)]);
        let shades: Vec<[u8; 4]> = (0..6).map(|i| [7, 0x14, i << 5 | 0x0d, 0xec]).collect();
        let want: Vec<(&[u8], usize)> = std::iter::once((&[7, 0x13, 0xff, 0xa0, 0x0b, 8][..], 8)).chain(shades.iter().map(|b| (&b[..], 8))).collect();
        check(Instant, "light", &json!({"effect": "static", "colors": ["#112233"]}), &want);
        check(Mm712, "light", &fixed, &[(&[0, 0x44, 0x81, 2], 65), (&[0, 0x4c, 0x81, 4, 0, 0xff, 0xff, 0, 1, 2, 3, 0xff], 65), (&[0, 0x4c, 0x81, 8], 65)]);
    }

    #[test]
    fn motospeed_v70_keeps_the_rest_of_the_profile() {
        #[derive(Clone)]
        struct V70 { now: u8, all: [Vec<u8>; 2], left: usize, to: usize }
        let all = [1_u8, 2].map(|n| (0..128).map(|i| i ^ n).collect::<Vec<u8>>());
        let sim = Sim::new(V70 { now: 1, all, left: 0, to: 0 }, |s, m| {
            if m.len() == 65 {
                let at = 128 - 64 * s.left;
                s.all[s.to][at..at + 64].copy_from_slice(&m[1..]);
                s.left -= 1;
                return vec![];
            }
            assert_eq!((m.len(), m[1..].iter().fold(0_u8, |a, b| a.wrapping_add(*b))), (9, 0xff));
            let answer = vec![0, m[1], s.now, 0, 0, 0, 0, 0, 0];
            match m[1] {
                0x8c => [vec![answer], s.all[m[2] as usize].chunks(64).map(Vec::from).collect()].concat(),
                0x0c => {
                    (s.to, s.left) = (m[2] as usize, 2);
                    vec![answer]
                }
                _ => vec![answer],
            }
        });
        let mut t = sim.mouse(Proto::Light(MotospeedV70));
        let mut want = [1_u8, 2].map(|n| (0..128).map(|i| i ^ n).collect::<Vec<u8>>());
        let same = |want: &[Vec<u8>; 2]| sim.edit(|s| assert_eq!(s.all, *want));
        t.set("light", json!({"effect": "breathing", "colors": ["#0a1420"], "speed": 1})).unwrap();
        want[0][0x18..0x30].copy_from_slice(&[10, 20, 32].repeat(8));
        want[1][0x47..0x4a].copy_from_slice(&[3, 0xff, 10]);
        same(&want);
        // Nothing to change: nothing is written.
        assert!(t.set("light", json!({"effect": "breathing", "colors": ["#0a1420"], "speed": 1})).unwrap().iter().all(|m| m.len() == 9 && m[1] != 0x0c));
        // With the first profile in use, all of it goes there.
        sim.edit(|s| s.now = 0);
        t.set("light", json!({"effect": "static", "colors": ["#010203"]})).unwrap();
        want[0][0x18..0x30].copy_from_slice(&[1, 2, 3].repeat(8));
        want[0][0x47..0x4a].copy_from_slice(&[1, 0xff, 0]);
        same(&want);
        t.set("light", json!({"effect": "off"})).unwrap();
        want[0][0x47] = 0;
        same(&want);
        // An empty profile is not one.
        sim.edit(|s| s.all[0].fill(0xff));
        assert!(t.set("light", json!({"effect": "spectrum", "speed": 1})).is_err());
        sim.edit(|s| assert_eq!(s.all[0], [0xff; 128]));
    }

    /// Each one takes all that it offers, goes dark if it can, and comes back to what it had.
    #[test]
    fn what_is_offered_and_only_that() {
        for m in MODELS {
            let (Proto::Light(v) | Proto::Mat(mats::Variant::Same(v))) = m.proto else { continue };
            let mut t = Sim::new((), |_, b| vec![vec![1; 64]; if b.len() == 9 && b[1] == 0x8c { 3 } else { 1 }]).mouse(m.proto);
            crate::fuzz::contract(t.driver(), &[]);
            let (zones, modes, bright) = describe(v);
            let value = |e: &EffectOpt| json!({"effect": e.value, "colors": vec!["#fe8001"; e.colors as usize], "speed": 3, "direction": 2});
            let dark = |t: &mut crate::mice::tests::SimMouse<()>, id| {
                if modes.iter().any(|m| m.0.value == "off") { t.set(id, json!({"effect": "off"})) } else { t.set("brightness", json!(0)) }.unwrap()
            };
            for (id, _) in zones {
                for (e, _) in modes.iter().filter(|m| !matches!(m.0.value, "off" | "own")) {
                    if t.set(id, value(e)).is_err() {
                        continue;
                    }
                    if bright {
                        t.set("brightness", json!(100)).unwrap();
                    }
                    let lit = t.set(id, value(e)).unwrap();
                    if bright || modes.iter().any(|m| m.0.value == "off") {
                        assert_ne!(dark(&mut t, id), lit, "{} {}", m.name, e.value);
                    }
                    if bright {
                        t.set("brightness", json!(100)).unwrap();
                    }
                    assert_eq!(t.set(id, value(e)).unwrap(), lit, "{} {}", m.name, e.value);
                }
            }
        }
    }

    #[test]
    fn sent_nonstop() {
        let fixed = json!({"effect": "static", "colors": ["#020406"]});
        let mat = [&[0][..], &[0x81, 2, 4, 6].repeat(16)].concat();
        let surge = [&[7, 0x14, 0, 0xa0, 0, 0, 0, 0][..], &[2; 32], &[4; 32], &[6; 32]].concat();
        type Sent<'a> = &'a [(&'a [u8], usize)];
        let all: [(Variant, &str, u64, Sent<'_>); 5] = [
            (Surge, "light_strip", 50, &[(&surge, 264)]),
            (FpsPro, "light", 50, &[(&[7, 0x0a, 2, 4, 6, 0, 0, 0, 0xa0], 264)]),
            (Raid, "light_logo", 1000, &[(&[7, 0x0a, 0, 0, 0, 2, 4, 6, 0xa0], 264)]),
            (Haste, "light", 50, &[(&[0, 4, 0xf2, 0, 0, 0, 0, 0, 2], 65), (&[0, 0x81, 2, 4, 6, 0, 0, 0, 2], 65)]),
            (HyperXMat, "light", 50, &[(&[0, 4, 0xf2, 0, 0, 0, 0, 0, 0, 2], 65), (&mat, 65), (&mat, 65)]),
        ];
        for (v, id, ms, want) in all {
            let t = Test::new(Proto::Light(v), []);
            assert_eq!(t.beat(), (None, vec![]));
            ok(&t, id, fixed.clone(), want);
            assert_eq!(t.beat(), (Some(std::time::Duration::from_millis(ms)), trimmed(want)));
            t.refuses(id, json!({"effect": "spectrum"}), want[0].1);
            ok(&t, id, json!({"effect": "own"}), &[]);
            assert_eq!(t.beat(), (None, vec![]));
        }
        let t = Test::new(Proto::Light(Raid), []);
        ok(&t, "light_wheel", fixed.clone(), &[(&[7, 0x0a, 2, 4, 6, 0, 0, 0, 0xa0], 264)]);
        ok(&t, "light_logo", json!({"effect": "own"}), &[(&[7, 0x0a, 2, 4, 6, 0, 0, 0, 0xa0], 264)]);
        ok(&t, "brightness", json!(50), &[(&[7, 0x0a, 1, 2, 3, 0, 0, 0, 0xa0], 264)]);
        let t = Test::new(Proto::Light(Mm700), []);
        let want: &[(&[u8], usize)] = &[(&[0, 8, 1, 3, 0, 2], 65), (&[0, 8, 0x0d, 0, 1], 65), (&[0, 8, 6, 0, 9, 0, 0, 0, 0, 2, 0, 0, 4, 0, 0, 6], 65)];
        ok(&t, "light_right", fixed.clone(), want);
        assert_eq!(t.beat(), (Some(std::time::Duration::from_secs(10)), trimmed(want)));
        ok(&t, "light_right", json!({"effect": "own"}), &[(&[0, 8, 1, 3, 0, 1], 65)]);
        assert_eq!(t.beat(), (None, vec![]));
    }

    #[test]
    fn long_messages() {
        let fixed = json!({"effect": "static", "colors": ["#010203"]});
        let t = Test::new(Proto::Light(AocGm500), []);
        let mut m = vec![0; 60];
        for (at, x) in [(0, 0x20), (1, 3), (2, 1), (5, 3), (7, 1), (8, 2), (9, 0xff), (0x0d, 1), (0x0e, 3), (0x0f, 0xff), (0x10, 0x7f), (0x13, 1), (0x14, 4), (0x17, 0xff), (0x19, 1), (0x1a, 5), (0x1c, 0xff), (0x1f, 1), (0x20, 6), (0x21, 0xff), (0x23, 0xff), (0x25, 1), (0x26, 7), (0x27, 0xff), (0x28, 0xff), (0x2c, 0x0a), (0x2d, 0x0a), (0x30, 0x14), (0x31, 8), (0x33, 1), (0x34, 2), (0x35, 3), (0x36, 1), (0x37, 2), (0x38, 3), (0x3a, 0x32), (0x3b, 0x32)] {
            m[at] = x;
        }
        ok(&t, "light", fixed.clone(), &[(&m, 60)]);
        let t = Test::new(Proto::Light(NzxtLift), []);
        let mut m = vec![0x43, 0xae, 0, 0x10, 2, 0x3f];
        m.resize(24, 0);
        m.push(6);
        m.extend([1, 2, 3, 0].repeat(6));
        ok(&t, "light", fixed.clone(), &[(&m, 64)]);
        let t = Test::new(Proto::Light(Rival5), []);
        let mut m = vec![0, 0x21, 0xff, 3];
        m.extend([1, 2, 3].repeat(10));
        ok(&t, "light", fixed.clone(), &[(&m, 64), (&[0, 0x23, 0x64], 64)]);
        // Brightness resends the last effect, and without an effect it sends nothing.
        ok(&t, "brightness", json!(50), &[(&m, 64), (&[0, 0x23, 0x19], 64)]);
        Test::new(Proto::Light(Rival5), []).refuses("brightness", json!(50), 64);
        let t = Test::new(Proto::Light(MsiGm11), []);
        let mut p = vec![0, 0xff, 0, 0, 0xff, 0xff, 0, 0, 0xff, 0, 0, 0xff, 0xff, 0, 0, 0xff, 0xff, 0, 0xff, 0xff, 0xff, 0xff, 1, 2, 3];
        p.resize(32, 0);
        p.push(0xd0);
        ok(&t, "light", fixed, &[(&[0, 3, 3, 0x0f, 0xf2, 0x40, 0, 0, 0xb8], 9), (&[0, 0x85, 2, 0, 0, 0, 0, 0, 0x78], 9), (&[0, 5, 2, 0, 0xff, 0, 0, 0, 0xf9], 9), (&[0, 0x10, 0, 0x18, 0, 0, 0, 0, 0xd7], 9), (&p, 33), (&[0, 5, 2, 8, 7, 0, 0, 0, 0xe9], 9)]);
    }
}
