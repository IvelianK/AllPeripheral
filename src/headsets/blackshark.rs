// SPDX-FileCopyrightText: 2026 Burak Beşli and Synapse for Linux contributors
// SPDX-FileCopyrightText: 2026 LousySniper
// SPDX-FileCopyrightText: 2026 Gabriel
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Razer BlackShark V2 HyperSpeed, V3 and V3 Pro, and Barracuda X Chroma.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Family {
    V2,
    /// Its equalizer can only be written over a factory preset, so it is not offered.
    V3,
    V3Pro,
    /// Barracuda X Chroma. Answers only when asked for the feature report.
    Chroma,
}
use Family::*;

#[derive(Clone, Copy)]
pub struct Variant {
    pub family: Family,
    pub dongle: bool,
}

const LOCAL: u8 = 0;
const RADIO: u8 = 0x80;
/// Added to a register to write it.
const SET: u8 = 0x80;

const ANC: u8 = 0x12;
const PRESET: u8 = 0x13;
const EQ: u8 = 0x15;
const SIDETONE: u8 = 0x18;
const SIDETONE_LEVEL: u8 = 0x19;
const ENHANCEMENT: u8 = 0x1d;
const EQ_ON: u8 = 0x1e;
const BATTERY: u8 = 0x21;
const CALLS: u8 = 0x27;
const CHARGING: u8 = 0x2a;
const IDLE: u8 = 0x2c;
const MUTE: u8 = 0x55;
const LED: u8 = 0x66;
const LIGHTS: u8 = 0x40;
const COLOR: u8 = 0x0f;

const CUSTOM: u8 = 0xff;
const PRESETS: [(u8, &str); 5] = [(0, "Flat"), (7, "Game"), (8, "Music"), (9, "Movie"), (CUSTOM, "Custom")];
const AMBIENT: u8 = 0x50;
/// The V3 Pro's own equalizer slot; the ones before it are factory presets.
const SLOT: u8 = 5;

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    if matches!(v.family, V3 | V3Pro) {
        // Without this the firmware ignores every request.
        for (to, cmd) in [(LOCAL, 2), (LOCAL, CHARGING), (RADIO, CHARGING)] {
            send(io, to, cmd, 0, &[])?;
            io.main.pause(3);
        }
        io.main.pause(40);
    }
    let one = |reg| get(io, v, reg);
    let mut s = vec![battery(level(io, v))?];
    if v.family == Chroma {
        let tone = if one(SIDETONE)? != 0 { one(SIDETONE_LEVEL)? } else { 0 };
        s.push(known(sidetone(15), tone));
        let options = PRESETS[1..].iter().map(|(n, l)| opt(*n, *l)).collect();
        s.push(known(unread("eq_preset", SOUND, "Preset", Kind::Choice { options }, ""), one(PRESET)?));
        let now = if one(LIGHTS)? == 0 { json!({"effect": "off"}) } else { Value::Null };
        s.push(with(razer::effect(&[razer::OFF, razer::STATIC]), now));
        return Ok(s);
    }
    if let Ok(m) = one(MUTE) {
        s.push(mic_state(m != 0));
    }
    let on = v.family != V2 || one(SIDETONE)? != 0;
    s.push(with(sidetone(15), if on { json!(one(SIDETONE_LEVEL)?) } else { json!(0) }));
    let minutes: &[u16] = match v.family {
        V2 => &[0, 10, 15, 30, 45, 60],
        V3 => &[15, 30, 45, 60],
        _ => &[0, 15, 30, 45, 60],
    };
    s.push(with(idle_choice(minutes), one(IDLE)?));
    match v.family {
        V2 => {
            let options = PRESETS.iter().map(|(n, l)| opt(*n, *l)).collect();
            let raw = ask(io, v, target(v), EQ, 0, &[])?;
            if raw.len() < 10 {
                return rejected("incomplete response");
            }
            let gains: Vec<i8> = raw[..10].iter().map(|b| *b as i8).collect();
            let kind = Kind::Bands { labels: octaves(), min: -9, max: 6 };
            // Before the preset: a profile is applied in this order, and the curve selects the custom one.
            s.push(with(unread("eq", SOUND, "Equalizer", kind, "Changing it selects the custom preset."), gains));
            s.push(with(unread("eq_preset", SOUND, "Preset", Kind::Choice { options }, ""), one(PRESET)?));
            s.push(with(toggle("enhancement", SOUND, "Audio enhancement"), one(ENHANCEMENT)? != 0));
            s.push(with(toggle("bt_block", LINK, "Block Bluetooth calls while using the receiver"), one(CALLS)? != 0));
            if v.dongle {
                let led = choice("dongle_light", LIGHT, "Receiver light", &["Off", "Connection", "Battery level", "Low battery only"]);
                s.push(with(led, ask(io, v, LOCAL, LED, 0, &[])?[0]));
            }
        }
        V3 | Chroma => {}
        V3Pro => {
            let mode = [0, 1, AMBIENT].iter().position(|m| Ok(*m) == one(ANC));
            s.push(with(choice("anc", SOUND, "Noise cancellation", &["Off", "On", "Ambient sound"]), mode));
            let raw = ask(io, v, target(v), EQ, 1, &[SLOT])?;
            if raw.len() < 11 || raw[0] != SLOT {
                return rejected("incomplete response");
            }
            let gains: Vec<i8> = raw[1..11].iter().map(|b| if b & 0x80 != 0 { -((b & 0x7f) as i8) } else { *b as i8 }).collect();
            s.push(with(eq(octaves(), 6), gains));
        }
    }
    Ok(s)
}

/// The battery alone, asked as in `read`, with what `read` asks before it. Empty if there is nothing to save.
pub fn charge(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    // The V3 wants to be told three things before every request.
    if matches!(v.family, V3 | V3Pro) { Ok(vec![]) } else { Ok(vec![battery(level(io, v))?]) }
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let one = |reg, value| set(io, v, target(v), reg, 1, &[value]);
    match (id, v.family) {
        ("sidetone", V2 | Chroma) => {
            one(SIDETONE, (n > 0) as u8)?;
            if n > 0 { one(SIDETONE_LEVEL, n) } else { Ok(()) }
        }
        ("sidetone", _) => {
            one(SIDETONE, 1)?;
            one(SIDETONE_LEVEL, n)
        }
        ("eq_preset", Chroma) => one(PRESET, n),
        ("effect", Chroma) if i.effect == "off" => one(LIGHTS, 0),
        ("effect", Chroma) => {
            one(LIGHTS, 0x0c)?;
            let [r, g, b] = i.color;
            set(io, v, target(v), COLOR, 9, &[1, 1, 1, 1, 0, 0, r, g, b])
        }
        ("idle", V2 | V3 | V3Pro) => one(IDLE, n),
        ("eq_preset", V2) => {
            one(PRESET, n)?;
            one(EQ_ON, 1)
        }
        ("eq", V2) => {
            one(EQ_ON, 1)?;
            one(PRESET, CUSTOM)?;
            // It stores 5 less than what it receives.
            let wire: Vec<u8> = i.bands.iter().map(|g| (g.round() as i8 + 5) as u8).collect();
            set(io, v, target(v), EQ, 10, &wire)?;
            io.main.pause(40);
            // Selecting it again is what applies it.
            one(PRESET, CUSTOM)
        }
        ("eq", V3Pro) => {
            let wire = i.bands.iter().map(|g| g.round().abs() as u8 | if *g <= -0.5 { 0x80 } else { 0 });
            let bands: Vec<u8> = [SLOT].into_iter().chain(wire).collect();
            for (reg, args) in [(0x61, &[1][..]), (EQ, &bands), (0x60, &[SLOT, 0, 1, 1, 0, 0]), (0x61, &[2]), (0x6b, &[SLOT, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0])] {
                set(io, v, target(v), reg, args.len() as u8, args)?;
            }
            Ok(())
        }
        ("anc", V3Pro) => {
            let level = ask(io, v, target(v), ANC, 0, &[])?.get(1).copied().filter(|l| (1..=4).contains(l)).unwrap_or(4);
            // The only write of the V3 Pro without an extra byte.
            match ask(io, v, target(v), ANC | SET, 2, &[[0, 1, AMBIENT][i.n.min(2) as usize], level]) {
                Err(Error::Offline) => Ok(()),
                r => r.map(drop),
            }
        }
        ("enhancement", V2) => one(ENHANCEMENT, n),
        ("bt_block", V2) => one(CALLS, n),
        ("dongle_light", V2) => set(io, v, LOCAL, LED, 1, &[n]),
        _ => invalid("unknown setting"),
    }
}

fn target(v: Variant) -> u8 {
    if v.dongle { RADIO } else { LOCAL }
}

pub fn level(io: &Io, v: Variant) -> Result<Battery> {
    // The V3 Pro wants an extra byte.
    let r = ask(io, v, target(v), BATTERY, 0, if v.family == V3Pro { &[0] } else { &[] })?;
    match r[0] {
        // The receiver answers for a headset that is off.
        0xff => Err(Error::Offline),
        p @ 0..=100 => Ok((Some(p as u32), get(io, v, CHARGING) == Ok(1))),
        _ => rejected("battery level out of range"),
    }
}

fn get(io: &Io, v: Variant, reg: u8) -> Result<u8> {
    Ok(ask(io, v, target(v), reg, 0, &[])?[0])
}

fn send(io: &Io, to: u8, cmd: u8, count: u8, args: &[u8]) -> Result<()> {
    let mut f = padded(&[&[2, 0, 0x60, 0, 0, 0, 4 + args.len() as u8, 0, 0, to, cmd, 0, count], args].concat(), 64);
    f[62] = f[..62].iter().fold(0, |a, b| a ^ b);
    io.send(&f, 64)
}

/// The data of the response, never empty.
fn ask(io: &Io, v: Variant, to: u8, cmd: u8, count: u8, args: &[u8]) -> Result<Vec<u8>> {
    let ours = |r: &[u8]| r.len() > 13 && r[0] == 2 && r[10] == cmd && r[11] == 1;
    io.drain(0)?;
    send(io, to, cmd, count, args)?;
    for _ in 0..8 {
        let r = match io.receive(100, ours) {
            // Some V3 receivers only answer when asked for the report.
            Err(Error::Offline) if v.family != V2 => {
                let mut b = [0; 64];
                b[0] = 2;
                let r = if v.family == Chroma { io.main.get_feature(&mut b) } else { io.main.input(&mut b) };
                let n = r.unwrap_or(0).min(64);
                b[..n].to_vec()
            }
            Err(Error::Offline) => continue,
            r => r?,
        };
        if ours(&r) {
            let n = r[12] as usize;
            return if n == 0 || r.len() < 13 + n { rejected("incomplete response") } else { Ok(r[13..13 + n].to_vec()) };
        }
    }
    Err(Error::Offline)
}

fn set(io: &Io, v: Variant, to: u8, reg: u8, count: u8, args: &[u8]) -> Result<()> {
    let r = match v.family {
        // Its source never waits for a confirmation.
        Chroma => {
            send(io, to, reg | SET, count, args)?;
            io.main.pause(100);
            return Ok(());
        }
        V3Pro => ask(io, v, to, reg | SET, count, &[args, &[0]].concat()),
        _ => ask(io, v, to, reg | SET, count, args),
    };
    match r {
        // The V3 does not always confirm writes.
        Err(Error::Offline) if v.family != V2 => Ok(()),
        r => r.map(drop),
    }
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};
    use std::{collections::HashMap, rc::Rc};

    /// Registers, pending response and what was written.
    type State = (HashMap<u8, Vec<u8>>, Vec<u8>, Vec<Vec<u8>>);

    /// Answers like the headset; the V3 only through GET_REPORT.
    #[derive(Clone)]
    struct Regs(Rc<RefCell<State>>, Variant);

    impl Port for Regs {
        fn write(&self, f: &[u8]) -> Result<()> {
            assert_eq!((f.len(), f[62]), (64, f[..62].iter().fold(0, |a, b| a ^ b)));
            let (cmd, args) = (f[10], &f[13..13 + f[6] as usize - 4]);
            let mut m = self.0.borrow_mut();
            let mut data = m.0.get(&cmd).cloned().unwrap_or(vec![0]);
            if cmd & SET != 0 && cmd != 0xff {
                m.2.push(f[9..13 + args.len()].to_vec());
                let mut kept = args[..f[12] as usize].to_vec();
                if cmd == EQ | SET && self.1.family == V2 {
                    kept.iter_mut().for_each(|b| *b = b.wrapping_sub(5));
                }
                m.0.insert(cmd ^ SET, kept);
                data = vec![0];
            }
            m.1 = padded(&[&[2, 2, f[2], 0, 0, 0, 5, 0, 0x80, f[9], cmd, 1, data.len() as u8], &data[..]].concat(), 64);
            Ok(())
        }
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            if ms <= 5 || self.1.family != V2 { Ok(0) } else { self.input(b) }
        }
        fn input(&self, b: &mut [u8]) -> Result<usize> {
            let r = std::mem::take(&mut self.0.borrow_mut().1);
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            self.input(b)
        }
        fn pause(&self, _: u64) {}
    }

    fn open(v: Variant, eq: Vec<u8>) -> (Regs, Io) {
        let regs = [(BATTERY, vec![73]), (CHARGING, vec![1]), (SIDETONE, vec![1]), (SIDETONE_LEVEL, vec![4]), (IDLE, vec![30]), (PRESET, vec![CUSTOM]), (ANC, vec![AMBIENT, 3]), (EQ, eq)];
        let r = Regs(Rc::new(RefCell::new((HashMap::from(regs), vec![], vec![]))), v);
        (r.clone(), Io::new(Box::new(r), None))
    }

    #[test]
    fn frame() {
        // Battery query of a Kraken V4.
        let f = Fake::default();
        send(&f.io(), RADIO, BATTERY, 0, &[]).unwrap();
        let mut want = vec![2, 0, 0x60, 0, 0, 0, 4, 0, 0, 0x80, 0x21];
        want.resize(62, 0);
        want.push(0xc7);
        assert_eq!(f.sent(), [(want, 64)]);
    }

    #[test]
    fn v2() {
        let v = Variant { family: V2, dongle: true };
        // Written and read back by the source.
        let (r, io) = open(v, vec![1, 2, 3, 4, 5, 6, 0xff, 0xfe, 0xfd, 0xf7]);
        let s = read(&io, v).unwrap();
        r.0.borrow_mut().2.clear();
        assert_eq!(json!(recharged_with(&s, charge(&io, v).unwrap())), json!(s));
        assert_eq!(r.0.borrow().1.len(), 0);
        let curve = json!([1, 2, 3, 4, 5, 6, -1, -2, -3, -9]);
        assert_eq!((text(&s, "battery"), text(&s, "sidetone"), text(&s, "idle"), text(&s, "eq")), (json!("73 %, charging"), json!(4), json!(30), curve.clone()));
        assert_eq!(text(&s, "eq_preset"), 255);
        writable(&s, |id, i| write(&io, v, id, i));
        r.0.borrow_mut().2.clear();
        write(&io, v, "eq", &gains(vec![1., 2., 3., 4., 5., 6., -1., -2., -3., -9.])).unwrap();
        assert_eq!(r.0.borrow().2, [
            vec![0x80, 0x9e, 0, 1, 1],
            vec![0x80, 0x93, 0, 1, 0xff],
            vec![0x80, 0x95, 0, 10, 6, 7, 8, 9, 0x0a, 0x0b, 4, 3, 2, 0xfc],
            vec![0x80, 0x93, 0, 1, 0xff],
        ]);
        let at = |id| s.iter().position(|s| s.id == id).unwrap();
        assert!(at("eq") < at("eq_preset"));
        write(&io, v, "sidetone", &n(0)).unwrap();
        write(&io, v, "dongle_light", &n(2)).unwrap();
        let s = read(&io, v).unwrap();
        assert_eq!((text(&s, "eq"), text(&s, "sidetone"), text(&s, "dongle_light")), (curve, json!(0), json!(2)));
        assert_eq!(r.0.borrow().2.last().unwrap(), &[0, 0xe6, 0, 1, 2]);
        r.0.borrow_mut().0.insert(BATTERY, vec![255]);
        assert_eq!(read(&io, v).err(), Some(Error::Offline));
    }

    #[test]
    fn barracuda() {
        let v = Variant { family: Chroma, dongle: true };
        let (r, io) = open(v, vec![]);
        r.0.borrow_mut().0.insert(LIGHTS, vec![0]);
        let s = read(&io, v).unwrap();
        r.0.borrow_mut().2.clear();
        assert_eq!(json!(recharged_with(&s, charge(&io, v).unwrap())), json!(s));
        assert_eq!(r.0.borrow().1.len(), 0);
        writable(&s, |id, i| write(&io, v, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "sidetone"), text(&s, "eq_preset"), text(&s, "effect")), (json!("73 %, charging"), json!(4), json!(255), json!({"effect": "off"})));
        r.0.borrow_mut().2.clear();
        write(&io, v, "effect", &Input { effect: "static", color: [1, 2, 3], ..Default::default() }).unwrap();
        write(&io, v, "eq_preset", &n(8)).unwrap();
        assert_eq!(r.0.borrow().2, [vec![0x80, 0xc0, 0, 1, 0x0c], vec![0x80, 0x8f, 0, 9, 1, 1, 1, 1, 0, 0, 1, 2, 3], vec![0x80, 0x93, 0, 1, 8]]);
    }

    #[test]
    fn v3_pro() {
        let v = Variant { family: V3Pro, dongle: true };
        let (r, io) = open(v, vec![5, 0, 2, 0x82, 0, 0, 0, 0, 0, 1, 3]);
        let s = read(&io, v).unwrap();
        assert_eq!((text(&s, "anc"), text(&s, "eq")), (json!(2), json!([0, 2, -2, 0, 0, 0, 0, 0, 1, 3])));
        write(&io, v, "anc", &n(1)).unwrap();
        write(&io, v, "idle", &n(15)).unwrap();
        assert_eq!(r.0.borrow().2, [vec![0x80, 0x92, 0, 2, 1, 3], vec![0x80, 0xac, 0, 1, 15, 0]]);
        write(&io, v, "eq", &gains(vec![1., -1., 0., 0., 0., 0., 0., 0., 0., -6.])).unwrap();
        assert_eq!(r.0.borrow().2[2..], [
            vec![0x80, 0xe1, 0, 1, 1, 0],
            vec![0x80, 0x95, 0, 11, 5, 1, 0x81, 0, 0, 0, 0, 0, 0, 0, 0x86, 0],
            vec![0x80, 0xe0, 0, 6, 5, 0, 1, 1, 0, 0, 0],
            vec![0x80, 0xe1, 0, 1, 2, 0],
            vec![0x80, 0xeb, 0, 11, 5, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0],
        ]);
        let s = read(&io, v).unwrap();
        assert_eq!((text(&s, "anc"), text(&s, "eq")), (json!(1), json!([1, -1, 0, 0, 0, 0, 0, 0, 0, -6])));
        writable(&s, |id, i| write(&io, v, id, i));
    }

    #[test]
    fn what_is_offered_and_only_that() {
        for m in models::MODELS {
            if let Proto::BlackShark(v) = m.proto {
                let eq = if v.family == V3Pro { vec![5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] } else { vec![0; 10] };
                crate::fuzz::contract(&mut Headset::new(m, open(v, eq).1), &[]);
            }
        }
    }
}
