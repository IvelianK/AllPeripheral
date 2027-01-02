// SPDX-FileCopyrightText: 2015 Terri Cain and OpenRazer contributors
// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 Christoffer Hallas
// SPDX-FileCopyrightText: 2026 Nikita Miroshnichenko
// SPDX-FileCopyrightText: 2026 edisonthedev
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
    /// Its light and the transaction.
    Kitty { led: u8, tid: u8 },
    /// BlackShark V2 Pro of 2020.
    V2Pro,
}
use Variant::*;

pub(super) fn effect(options: &[EffectOpt]) -> Setting {
    unread("effect", LIGHT, "Effect", Kind::Effect { options: options.to_vec(), keys: vec![] }, "")
}

const NONE: EffectOpt = EffectOpt { value: "", label: "", colors: 0, speed: false, direction: false, keys: false, exact: false };
pub(super) const OFF: EffectOpt = EffectOpt { value: "off", label: "Off", ..NONE };
pub(super) const STATIC: EffectOpt = EffectOpt { value: "static", label: "Static", colors: 1, ..NONE };
pub(super) const BREATHING: EffectOpt = EffectOpt { value: "breathing", label: "Breathing", colors: 1, ..NONE };
const SPECTRUM: EffectOpt = EffectOpt { value: "spectrum", label: "Spectrum", ..NONE };
const WAVE: EffectOpt = EffectOpt { value: "wave", label: "Wave", ..NONE };

const POWER_OFF: u8 = 0x41;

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
        V2Pro => {
            let r = register(io, 5)?;
            if r[12..14] == [0, 0] {
                return Err(Error::Offline);
            }
            let level = match r[11] {
                // While charging the percentage is not reliable.
                9 => Ok((None, true)),
                _ if r[14] <= 100 => Ok((Some(r[14] as u32), false)),
                _ => rejected("battery level out of range"),
            };
            let r = register(io, POWER_OFF)?;
            let minutes = if r[9] == 1 { u16::from_le_bytes([r[10], r[11]]) / 60 } else { 0 };
            vec![battery(level)?, sidetone(100), known(idle_choice(&[0, 15, 30, 45, 60]), minutes)]
        }
        Seiren => {
            let level = seiren(io, 0x84, &[1, 0, 0])?;
            let Some(level) = level.get(2) else { return rejected("incomplete response") };
            let two = EffectOpt { value: "breathing2", label: "Breathing, two colors", colors: 2, exact: true, ..NONE };
            let muted = unread("mute_light", LIGHT, "Color while muted", Kind::Effect { options: vec![STATIC], keys: vec![] }, "");
            vec![with(brightness, *level), effect(&[OFF, STATIC, BREATHING, two, SPECTRUM, EffectOpt { direction: true, ..WAVE }]), muted]
        }
        V3 { .. } | V4 { .. } => vec![brightness, effect(&[STATIC, WAVE])],
        Kitty { .. } => vec![brightness, effect(&[OFF, STATIC, BREATHING, SPECTRUM, EffectOpt { direction: true, ..WAVE }, EffectOpt { value: "starlight", label: "Starlight", colors: 1, speed: true, ..NONE }])],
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
        (V2Pro, "sidetone", _) => v2pro(io, 0xff, 0x0e, &[1, 4, 0, 192 + ((i.n * 46 + 50) / 100) as u8]),
        (V2Pro, "idle", _) => {
            let r = register(io, POWER_OFF)?;
            // Turning it off keeps the time.
            let [lo, hi] = if n > 0 { (i.n * 60).to_le_bytes() } else { [r[10], r[11]] };
            let want = [POWER_OFF, (n > 0) as u8, lo, hi];
            v2pro(io, 0xff, 0x12, &want)?;
            io.main.pause(300);
            if register(io, POWER_OFF)?[8..12] == want { Ok(()) } else { rejected("the headset does not confirm the change") }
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
        (Kitty { led, tid }, "brightness", _) => kitty(io, tid, 4, &[1, led, n]),
        (Kitty { led, tid }, "effect", e) => {
            let args: &[u8] = match e {
                "static" => &[1, led, 1, 0, 0, 1, r, g, b],
                "breathing" => &[1, led, 2, 1, 0, 1, r, g, b],
                "spectrum" => &[1, led, 3, 0, 0, 0],
                "wave" => &[1, led, 4, i.direction, 0x28, 0],
                // Here 1 is the fastest.
                "starlight" => &[1, led, 7, 0, 4 - i.speed.clamp(1, 3), 1, r, g, b],
                _ => &[1, led, 0, 0, 0, 0],
            };
            kitty(io, tid, 2, args)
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

fn v2pro(io: &Io, kind: u8, module: u8, body: &[u8]) -> Result<()> {
    io.main.feature(&padded(&[&[0xff, 0x0a, 0, kind, 4, module, 0xf1, body.len() as u8 + 1], body].concat(), 64))
}

fn register(io: &Io, reg: u8) -> Result<[u8; 64]> {
    v2pro(io, 0xfd, 0x12, &[reg])?;
    for _ in 0..12 {
        io.main.pause(100);
        let mut r = [0; 64];
        r[0] = 0xff;
        // With a 1 it is repeating the previous one.
        if io.main.get_feature(&mut r)? == 64 && r[1] != 1 && r[3..7] == [0xfe, 0x12, 4, 0x1f] && r[8] == reg {
            return Ok(r);
        }
    }
    Err(Error::Offline)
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

fn kitty(io: &Io, tid: u8, id: u8, args: &[u8]) -> Result<()> {
    let hid = |e: Error| report::Error::Hid(format!("{e:?}"));
    let wait = |b: &mut [u8]| {
        io.main.pause(1);
        io.main.get_feature(b).map_err(hid)
    };
    report::exchange(|b| io.main.feature(b).map_err(hid), wait, tid, 0x0f, id, args.len() as u8, args)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{fake::*, *};

    fn paint(effect: &'static str) -> Input {
        Input { effect, color: [1, 2, 3], ..Default::default() }
    }

    #[test]
    fn blackshark_v2_pro() {
        let r = |fresh, reg: &[u8]| padded(&[&[0xff, fresh, 5, 0xfe, 0x12, 4, 0x1f, 0], reg].concat(), 64);
        let f = Fake::default();
        let load = |all: Vec<Vec<u8>>| f.0.borrow_mut().replies = all.into();
        load(vec![r(1, &[5, 0, 0, 1, 0x0f, 0xa0, 80]), r(9, &[5, 0, 0, 1, 0x0f, 0xa0, 64]), r(9, &[POWER_OFF, 1, 0x84, 3])]);
        let s = read_all(&f, |io| read(io, V2Pro));
        assert_eq!((text(&s, "battery"), text(&s, "idle")), (json!("64 %"), json!(15)));
        assert_eq!(f.sent()[0], (vec![0xff, 0x0a, 0, 0xfd, 4, 0x12, 0xf1, 2, 5], 64));
        write(&f.io(), V2Pro, "sidetone", &n(100)).unwrap();
        assert_eq!(f.sent(), [(vec![0xff, 0x0a, 0, 0xff, 4, 0x0e, 0xf1, 5, 1, 4, 0, 238], 64)]);
        load(vec![r(9, &[POWER_OFF, 1, 0x84, 3]), r(9, &[POWER_OFF, 0, 0x84, 3])]);
        write(&f.io(), V2Pro, "idle", &n(0)).unwrap();
        assert_eq!(f.sent()[1], (vec![0xff, 0x0a, 0, 0xff, 4, 0x12, 0xf1, 5, 0x41, 0, 0x84, 3], 64));
        load(vec![r(9, &[POWER_OFF, 0, 0x84, 3]); 2]);
        assert!(matches!(write(&f.io(), V2Pro, "idle", &n(30)), Err(Error::Rejected(_))));
        load(vec![r(9, &[5, 0, 0, 0, 0, 0, 0])]);
        assert_eq!(read(&f.io(), V2Pro).err(), Some(Error::Offline));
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

    /// Keeps what it is told, and answers what it is asked.
    struct Keeps(std::cell::RefCell<(std::collections::BTreeMap<u16, u8>, Vec<u8>)>);

    impl Port for Keeps {
        fn write(&self, b: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            let (len, at) = (b[2] as usize, u16::from_be_bytes([b[3], b[4]]));
            assert!(b.len() == 37 && b[0] == 4 && len <= 32);
            if b[1] == 0x40 {
                s.0.extend((at..).zip(b[5..5 + len].iter().copied()));
                assert!(b[5 + len..].iter().all(|b| *b == 0));
            } else {
                s.1 = [5].into_iter().chain((at..).take(len).map(|at| s.0.get(&at).copied().unwrap_or(0))).collect();
            }
            Ok(())
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            let r = std::mem::take(&mut self.0.borrow_mut().1);
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn feature(&self, b: &[u8]) -> Result<()> {
            assert_eq!((b.len(), b[89]), (91, b[3..89].iter().fold(0, |a, x| a ^ x)));
            self.0.borrow_mut().1 = b.to_vec();
            self.0.borrow_mut().1[1] = 2;
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            b.copy_from_slice(&self.0.borrow().1);
            Ok(b.len())
        }
        fn input(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    #[test]
    fn everything_comes_back() {
        let all: Vec<_> = models::MODELS.iter().filter(|m| matches!(m.proto, Proto::Razer(Memory { .. } | Kitty { .. }))).collect();
        assert!(all.iter().any(|m| m.pid == 0x0f03) && all.len() > 3);
        for m in all {
            crate::fuzz::contract(&mut Headset::new(m, Io::new(Box::new(Keeps(Default::default())), None)), &[]);
        }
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
        const KITTY: Variant = Kitty { led: 0, tid: 0x1f };
        let want = [0u8, 0, 0x1f, 0, 0, 0, 9, 0x0f, 2, 1, 0, 1, 0, 0, 1, 1, 2, 3];
        let mut b = [0; 91];
        b[..want.len()].copy_from_slice(&want);
        b[89] = b[3..89].iter().fold(0, |a, x| a ^ x);
        let mut ok = b;
        ok[1] = 2;
        let f = Fake::new([&ok]);
        write(&f.io(), KITTY, "effect", &paint("static")).unwrap();
        assert_eq!(f.0.borrow().sent, [b.to_vec()]);
        // The Tiamat only changes those two.
        const TIAMAT: Variant = Kitty { led: 5, tid: 0x3f };
        (b[2], b[10]) = (0x3f, 5);
        b[89] = b[3..89].iter().fold(0, |a, x| a ^ x);
        ok = b;
        ok[1] = 2;
        let f = Fake::new([&ok]);
        write(&f.io(), TIAMAT, "effect", &paint("static")).unwrap();
        assert_eq!(f.0.borrow().sent, [b.to_vec()]);
        ok[1] = 5;
        assert!(matches!(write(&Fake::new([&ok]).io(), TIAMAT, "effect", &paint("static")), Err(Error::Rejected(_))));
    }
}
