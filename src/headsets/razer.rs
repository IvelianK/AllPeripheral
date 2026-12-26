// SPDX-FileCopyrightText: 2015 Terri Cain and OpenRazer contributors
// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 Christoffer Hallas
// SPDX-FileCopyrightText: 2026 Nikita Miroshnichenko
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Razer Kraken and Seiren lights. Protocols from OpenRazer and OpenRGB (GPL-2.0-or-later).
use super::*;
use crate::razer as report;

#[derive(Clone, Copy)]
pub enum Variant {
    /// Memory addresses of the effect and its color. Without a color, lights only turn on and off.
    Memory { effect: u16, color: Option<u16> },
    V3 { leds: u8, breathing: bool },
    V4 { leds: u8, wireless: bool },
    /// Seiren V3 Chroma microphone.
    Seiren,
    /// Uses the 90-byte report of keyboards and mice.
    Kitty,
}
use Variant::*;

fn effect(options: &[EffectOpt]) -> Setting {
    unread("effect", LIGHT, "Effect", Kind::Effect { options: options.to_vec(), keys: vec![] }, "")
}

const NONE: EffectOpt = EffectOpt { value: "", label: "", colors: 0, speed: false, direction: false, keys: false };
const OFF: EffectOpt = EffectOpt { value: "off", label: "Off", ..NONE };
const STATIC: EffectOpt = EffectOpt { value: "static", label: "Static", colors: 1, ..NONE };
const BREATHING: EffectOpt = EffectOpt { value: "breathing", label: "Breathing", colors: 1, ..NONE };
const SPECTRUM: EffectOpt = EffectOpt { value: "spectrum", label: "Spectrum", ..NONE };
const WAVE: EffectOpt = EffectOpt { value: "wave", label: "Wave", ..NONE };

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    let brightness = range("brightness", LIGHT, "Brightness", 255);
    Ok(match v {
        Memory { effect: at, color: None } => vec![with(toggle("light", LIGHT, "Light"), peek(io, at, 1)?[0] & 1 != 0)],
        Memory { effect: at, color: Some(color) } => {
            let mode = peek(io, at, 1)?[0];
            let rgb = || peek(io, color, 4).map(|r| json!([hex(&r[..3])]));
            let now = match mode {
                m if m & 1 == 0 => json!({"effect": "off"}),
                // Two or three color breathing, not offered here.
                m if m & 0x30 != 0 => Value::Null,
                m if m & 4 != 0 => json!({"effect": "spectrum"}),
                m if m & 2 != 0 => json!({"effect": "breathing", "colors": rgb()?}),
                _ => json!({"effect": "static", "colors": rgb()?}),
            };
            vec![with(effect(&[OFF, STATIC, BREATHING, SPECTRUM]), now)]
        }
        V3 { breathing: true, .. } => vec![brightness, effect(&[STATIC, WAVE, BREATHING])],
        V4 { wireless: true, .. } => {
            let mut s = vec![brightness, effect(&[STATIC, WAVE])];
            if let Ok(level) = blackshark::level(io, blackshark::Variant { family: blackshark::Family::V2, dongle: true }) {
                s.push(battery(Ok(level))?);
            }
            s
        }
        Seiren => {
            let level = seiren(io, 0x84, &[1, 0, 0])?;
            let Some(level) = level.get(2) else { return rejected("incomplete response") };
            let two = EffectOpt { value: "breathing2", label: "Breathing, two colors", colors: 2, ..NONE };
            let muted = unread("mute_light", LIGHT, "Color while muted", Kind::Effect { options: vec![STATIC], keys: vec![] }, "");
            vec![with(brightness, *level), effect(&[OFF, STATIC, BREATHING, two, SPECTRUM, EffectOpt { direction: true, ..WAVE }]), muted]
        }
        V3 { .. } | V4 { .. } => vec![brightness, effect(&[STATIC, WAVE])],
        Kitty => vec![brightness, effect(&[OFF, STATIC, BREATHING, SPECTRUM, EffectOpt { direction: true, ..WAVE }, EffectOpt { value: "starlight", label: "Starlight", colors: 1, speed: true, ..NONE }])],
    })
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let (n, [r, g, b]) = (i.n as u8, i.color);
    match (v, id, i.effect) {
        (Memory { effect, color: None }, "light", _) => poke(io, effect, &[n]),
        (Memory { effect, color: Some(at) }, "effect", e) => {
            if matches!(e, "static" | "breathing") {
                poke(io, at, &i.color)?;
            }
            poke(io, effect, &[match e {
                "static" => 1,
                "spectrum" => 5,
                "breathing" => 0x0b,
                _ => 0,
            }])
        }
        (V3 { .. }, "brightness", _) => io.send(&[0x40, 2, 0, 0, n], 15),
        (V3 { .. }, "effect", "wave") => io.send(&[0x40, 1, 0, 0x0f, 3], 15),
        (V3 { breathing: true, .. }, "effect", "breathing") => io.send(&[0x40, 1, 1, 0, 1, 1, r, g, b], 15),
        (V3 { leds, .. }, "effect", "static") => {
            io.send(&[0x40, 1, 0, 0x0f, 8], 15)?;
            io.send(&[&[0x40, 3, 0], &i.color.repeat(leds as usize)[..]].concat(), 15)
        }
        (V4 { wireless, .. }, "brightness", _) => v4(io, wireless, 0, 0, &[0xc1, 0, 1, n, 0]),
        (V4 { wireless, .. }, "effect", "wave") => v4(io, wireless, 0, 0, &[0xc0, 0, 1, 4, 0]),
        (V4 { leds, wireless }, "effect", "static") => v4(io, wireless, 0x0f, 3, &[&[0, 0, 0, 0, leds - 1], &i.color.repeat(leds as usize)[..]].concat()),
        (Kitty, "brightness", _) => kitty(io, 4, &[1, 0, n]),
        (Kitty, "effect", e) => {
            let args: &[u8] = match e {
                "static" => &[1, 0, 1, 0, 0, 1, r, g, b],
                "breathing" => &[1, 0, 2, 1, 0, 1, r, g, b],
                "spectrum" => &[1, 0, 3, 0, 0, 0],
                "wave" => &[1, 0, 4, i.direction, 0x28, 0],
                // Here 1 is the fastest.
                "starlight" => &[1, 0, 7, 0, 4 - i.speed.clamp(1, 3), 1, r, g, b],
                _ => &[1, 0, 0, 0, 0, 0],
            };
            kitty(io, 2, args)
        }
        // Always to its memory, zone 0 or the one shown while muted.
        (Seiren, "brightness", _) => seiren(io, 4, &[1, 0, n]).map(drop),
        (Seiren, "mute_light", _) => seiren(io, 2, &[1, 0x19, 1, 0, 0, 1, r, g, b]).map(drop),
        (Seiren, "effect", e) => {
            let [r2, g2, b2] = i.color2;
            let args: &[u8] = match e {
                "static" => &[1, 0, 1, 0, 0, 1, r, g, b],
                "breathing" => &[1, 0, 2, 1, 0, 1, r, g, b],
                "breathing2" => &[1, 0, 2, 2, 0, 2, r, g, b, r2, g2, b2],
                "spectrum" => &[1, 0, 3, 0, 0, 0],
                "wave" => &[1, 0, 4, (i.direction == 2) as u8, 0x28, 0],
                _ => &[1, 0, 0, 0, 0, 0],
            };
            seiren(io, 2, args).map(drop)
        }
        _ => invalid("unknown setting"),
    }
}

/// Lighting command; returns the data of the response.
fn seiren(io: &Io, id: u8, args: &[u8]) -> Result<Vec<u8>> {
    let mut f = padded(&[&[7, 0, 0x52, 0, 0, 0, args.len() as u8, 0x0f, id], args].concat(), 64);
    f[63] = f[1..63].iter().fold(0, |a, b| a ^ b);
    io.main.feature(&f)?;
    for _ in 0..50 {
        io.main.pause(20);
        let mut r = [0; 64];
        r[0] = 7;
        if io.main.get_feature(&mut r).unwrap_or(0) < 64 || r[7..9] != [0x0f, id] || r[1] < 2 {
            continue;
        }
        let n = r[6] as usize;
        return if r[1] != 2 || n > 53 || r[62] != r[2..62].iter().fold(0, |a, b| a ^ b) { rejected("the microphone rejected the command") } else { Ok(r[9..9 + n].to_vec()) };
    }
    Err(Error::Offline)
}

fn memory(dest: u8, at: u16, len: u8) -> Vec<u8> {
    let [hi, lo] = at.to_be_bytes();
    vec![4, dest, len, hi, lo]
}

fn peek(io: &Io, at: u16, len: u8) -> Result<Vec<u8>> {
    let r = io.ask(&memory(0, at, len), 37, 1 + len as usize, |r| r.first() == Some(&5))?;
    Ok(r[1..].to_vec())
}

fn poke(io: &Io, at: u16, data: &[u8]) -> Result<()> {
    io.send(&[&memory(0x40, at, data.len() as u8), data].concat(), 37)?;
    io.main.pause(data.len() as u64 * 15);
    Ok(())
}

/// Like OpenRGB, the checksum is left blank.
fn v4(io: &Io, wireless: bool, class: u8, id: u8, args: &[u8]) -> Result<()> {
    io.send(&[&[2, 0, 0x60, 0, 0, 0, args.len() as u8, class, id, if wireless { 0x80 } else { 0 }], args].concat(), 64)
}

fn kitty(io: &Io, id: u8, args: &[u8]) -> Result<()> {
    let hid = |e: Error| report::Error::Hid(format!("{e:?}"));
    let wait = |b: &mut [u8]| {
        io.main.pause(1);
        io.main.get_feature(b).map_err(hid)
    };
    report::exchange(|b| io.main.feature(b).map_err(hid), wait, 0x1f, 0x0f, id, args.len() as u8, args)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{fake::*, *};

    fn paint(effect: &'static str) -> Input {
        Input { effect, color: [1, 2, 3], ..Default::default() }
    }

    #[test]
    fn memory() {
        let v = Memory { effect: 0x172d, color: Some(0x1741) };
        let f = Fake::new([&[5, 1], &[5, 1, 2, 3, 255]]);
        assert_eq!(text(&read(&f.io(), v).unwrap(), "effect"), json!({"effect": "static", "colors": ["#010203"]}));
        assert_eq!(f.sent(), [(vec![4, 0, 1, 0x17, 0x2d], 37), (vec![4, 0, 4, 0x17, 0x41], 37)]);
        for (mode, want) in [(0, json!({"effect": "off"})), (5, json!({"effect": "spectrum"})), (0x19, Value::Null)] {
            assert_eq!(text(&read(&Fake::new([&[5, mode]]).io(), v).unwrap(), "effect"), want);
        }
        write(&f.io(), v, "effect", &paint("breathing")).unwrap();
        write(&f.io(), v, "effect", &paint("off")).unwrap();
        assert_eq!(f.sent(), [(vec![4, 0x40, 3, 0x17, 0x41, 1, 2, 3], 37), (vec![4, 0x40, 1, 0x17, 0x2d, 0x0b], 37), (vec![4, 0x40, 1, 0x17, 0x2d], 37)]);

        let v = Memory { effect: 0x1008, color: None };
        assert_eq!(text(&read(&Fake::new([&[5, 1]]).io(), v).unwrap(), "light"), json!(true));
        write(&f.io(), v, "light", &n(1)).unwrap();
        assert_eq!(f.sent(), [(vec![4, 0x40, 1, 0x10, 8, 1], 37)]);
    }

    #[test]
    fn kraken_v3() {
        let (f, v) = (Fake::default(), V3 { leds: 1, breathing: true });
        writable(&read(&f.io(), v).unwrap(), |id, i| write(&f.io(), v, id, i));
        write(&f.io(), v, "effect", &paint("wave")).unwrap();
        write(&f.io(), v, "effect", &paint("breathing")).unwrap();
        write(&f.io(), V3 { leds: 4, breathing: false }, "effect", &paint("static")).unwrap();
        assert_eq!(f.sent(), [
            (vec![0x40, 2, 0, 0, 255], 15),
            (vec![0x40, 1, 0, 0x0f, 8], 15),
            (vec![0x40, 3, 0, 1, 2, 3], 15),
            (vec![0x40, 1, 0, 0x0f, 3], 15),
            (vec![0x40, 1, 1, 0, 1, 1, 1, 2, 3], 15),
            (vec![0x40, 1, 0, 0x0f, 8], 15),
            (vec![0x40, 3, 0, 1, 2, 3, 1, 2, 3, 1, 2, 3, 1, 2, 3], 15),
        ]);
    }

    #[test]
    fn kraken_v4() {
        let (f, v) = (Fake::default(), V4 { leds: 9, wireless: true });
        write(&f.io(), v, "brightness", &n(200)).unwrap();
        write(&f.io(), v, "effect", &paint("wave")).unwrap();
        write(&f.io(), V4 { leds: 9, wireless: false }, "effect", &paint("static")).unwrap();
        let fixed = [&[2, 0, 0x60, 0, 0, 0, 32, 0x0f, 3, 0, 0, 0, 0, 0, 8], &[1, 2, 3].repeat(9)[..]].concat();
        assert_eq!(f.sent(), [(vec![2, 0, 0x60, 0, 0, 0, 5, 0, 0, 0x80, 0xc1, 0, 1, 200], 64), (vec![2, 0, 0x60, 0, 0, 0, 5, 0, 0, 0x80, 0xc0, 0, 1, 4], 64), (fixed, 64)]);
    }

    #[test]
    fn seiren_v3() {
        // Captured from a microphone.
        let mut ok = padded(&[7, 2, 0x52, 0, 0, 0, 3, 0x0f, 0x84, 1, 0, 0x66], 64);
        ok[62] = 0xbd;
        let mut busy = ok.clone();
        busy[1] = 1;
        let f = Fake::new([&busy, &ok]);
        assert_eq!(text(&read(&f.io(), Seiren).unwrap(), "brightness"), 0x66);
        ok[11] = 0x67;
        assert!(matches!(read(&Fake::new([&ok]).io(), Seiren), Err(Error::Rejected(_))));
        ok = padded(&[7, 2, 0x52, 0, 0, 0, 0, 0x0f, 2], 64);
        ok[62] = 0x52 ^ 0x0f ^ 2;
        let f = Fake::new([&ok]);
        write(&f.io(), Seiren, "mute_light", &paint("static")).unwrap();
        let mut want = padded(&[7, 0, 0x52, 0, 0, 0, 9, 0x0f, 2, 1, 0x19, 1, 0, 0, 1, 1, 2, 3], 64);
        want[63] = want[1..63].iter().fold(0, |a, b| a ^ b);
        assert_eq!(f.0.borrow().sent, [want]);
    }

    #[test]
    fn kitty_edition() {
        let want = [0u8, 0, 0x1f, 0, 0, 0, 9, 0x0f, 2, 1, 0, 1, 0, 0, 1, 1, 2, 3];
        let mut b = [0; 91];
        b[..want.len()].copy_from_slice(&want);
        b[89] = b[3..89].iter().fold(0, |a, x| a ^ x);
        let mut ok = b;
        ok[1] = 2;
        let f = Fake::new([&ok]);
        write(&f.io(), Kitty, "effect", &paint("static")).unwrap();
        assert_eq!(f.0.borrow().sent, [b.to_vec()]);
        ok[1] = 5;
        assert!(matches!(write(&Fake::new([&ok]).io(), Kitty, "effect", &paint("static")), Err(Error::Rejected(_))));
    }
}
