// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2023-2026 Nikola Jurkovic
// SPDX-FileCopyrightText: 2026 tothestars1
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
use super::*;

#[derive(Clone, Copy)]
pub enum Variant {
    Void { hs70: bool },
    /// Void V2, Virtuoso Max and HS80 Max.
    V2 { max: bool },
    Virtuoso { wired: bool, sidetone: bool },
}
use Variant::*;

pub const VOID_SIDETONE: At = At::Usage(0xff00, 1);

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    Ok(match v {
        Void { .. } => {
            let r = io.ask(&[0xc9, 0x64], 2, 5, |r| r[0] == 0x64)?;
            let level = match r[4] {
                0 => return Err(Error::Offline),
                1 | 2 => Ok((Some(r[2] as u32 & 0x7f), false)),
                4 | 5 => Ok((Some(r[2] as u32 & 0x7f), true)),
                _ => rejected("unknown state"),
            };
            let mut s = vec![battery(level)?, mic_state(r[2] & 0x80 != 0), toggle("lights", LIGHT, "Lights")];
            if io.side.is_some() {
                s.push(sidetone(55));
            }
            s
        }
        V2 { max } => {
            wake(io)?;
            let level = v2_battery(io)?;
            let mic = ask_headset(io, 0xa6)?;
            let mut s = vec![battery(level.map(|l| (Some(l), v2_charging(io))))?];
            if let Some(m) = mic.get(4) {
                s.push(mic_state(*m == 1));
            }
            s.push(Setting { help: "Raising it above 0 turns noise cancellation off, and setting it to 0 turns it on.", ..sidetone(100) });
            s.push(idle(90, 1));
            if max {
                s.push(Setting { help: "Turning it on turns sidetone off.", ..choice("anc", SOUND, "Noise cancellation", &["Off", "On", "Ambient sound"]) });
                let wheel = |id, label| choice(id, SOUND, label, &["System volume", "Bluetooth volume"]);
                s.push(wheel("wheel_left", "Left wheel"));
                s.push(wheel("wheel_right", "Right wheel"));
                s.push(toggle("mic_light", MIC, "Microphone light"));
            }
            s
        }
        Virtuoso { wired, sidetone: has } => {
            let (target, level) = target(io, wired)?;
            let level = if level > 1000 { rejected("battery level out of range") } else { Ok((Some(level / 10), get(io, target, 0x10, WAIT) == Ok(1))) };
            let get = |prop| get(io, target, prop, WAIT).ok();
            let bright = get(2);
            let minutes = match get(0x0d) {
                Some(0) => Some(0),
                Some(_) => get(0x0e).map(|ms| ms / 60_000),
                None => None,
            };
            let mut s = vec![
                battery(level)?,
                // Both are the same value: off goes last, so the brightness from before does not turn them on again.
                known(unread("brightness", LIGHT, "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, ""), bright.map(|b| b / 10)),
                with(toggle("lights", LIGHT, "Lights"), bright.map(|b| b > 0)),
                known(idle(90, 1), minutes),
            ];
            if has {
                let muted = get(0x8e).map(|m| m != 0);
                // Muting the microphone also silences the sidetone, so then it cannot be told.
                let level = match (muted, get(0x46)) {
                    (Some(false), Some(0)) => get(0x47).map(|l| l / 10),
                    (Some(false), Some(_)) => Some(0),
                    _ => None,
                };
                s.push(known(sidetone(100), level));
                s.extend(muted.map(mic_state));
            }
            s
        }
    })
}

/// The battery alone, asked as in `read`, with what `read` asks before it. Empty if there is nothing to save.
pub fn charge(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    let Virtuoso { wired, .. } = v else { return Ok(vec![]) };
    let (target, level) = target(io, wired)?;
    let level = if level > 1000 { rejected("battery level out of range") } else { Ok((Some(level / 10), get(io, target, 0x10, WAIT) == Ok(1))) };
    Ok(vec![battery(level)?])
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let (n, ms) = (i.n, i.n as u32 * 60_000);
    match (v, id) {
        (Void { .. }, "sidetone") => match &io.side {
            Some(p) => p.feature(&padded(&[0xff, 0x0b, 0, 0xff, 4, 0x0e, 0xff, 5, 1, 4, 0, 200 + n as u8], 64)),
            None => invalid("unknown setting"),
        },
        (Void { hs70: true }, "lights") => io.send(&[0xc8, (n == 0) as u8, 0], 3),
        (Void { hs70: false }, "lights") => {
            // In hardware mode the mute button and its light keep working.
            io.drain(0)?;
            io.send(&[0xc9, 0x65], 2)?;
            match io.receive(600, |r| r[0] == 0x65) {
                Ok(r) if r.get(1) == Some(&0) => {}
                Ok(_) | Err(Error::Offline) => {
                    io.send(&[0xc8, 0, 0], 3)?;
                    io.main.pause(400);
                }
                Err(e) => return Err(e),
            }
            io.send(&[0xcb, 1, 5, if n > 0 { 0xff } else { 0x30 }], 20)
        }
        (V2 { max: true }, "anc") => {
            init(io)?;
            if n > 0 {
                io.send(&[0, 2, 9, 1, 0x46, 0, 1], 65)?;
            }
            io.send(&[0, 2, 9, 1, 0xd1, 0, n as u8], 65)
        }
        (V2 { max: true }, "wheel_left" | "wheel_right" | "mic_light") => {
            let (prop, value) = match id {
                "wheel_left" => (0xd2, n + 1),
                "wheel_right" => (0xd3, n + 1),
                _ => (0xd4, n * 2),
            };
            init(io)?;
            io.send(&[0, 2, 9, 1, prop, 0, value as u8], 65)
        }
        (V2 { .. }, "sidetone") => {
            init(io)?;
            let off = (n == 0) as u8;
            io.send(&[0, 2, 9, 1, 0xd1, 0, off], 65)?;
            io.send(&[0, 2, 9, 1, 0x46, 0, off], 65)?;
            let [lo, hi] = (n * 10).to_le_bytes();
            io.send(&[0, 2, 9, 1, 0x47, 0, lo, hi], 65)
        }
        (V2 { .. }, "idle") => {
            init(io)?;
            io.send(&[0, 2, 9, 1, 0x0d, 0, (n > 0) as u8], 65)?;
            if n == 0 {
                return Ok(());
            }
            io.send(&[&[0, 2, 9, 1, 0x0e, 0], &ms.to_le_bytes()[..]].concat(), 65)
        }
        (Virtuoso { wired, .. }, "sidetone" | "lights" | "brightness" | "idle") => {
            let (target, _) = target(io, wired)?;
            let steps = match id {
                "lights" => vec![(2, n as u32 * 1000)],
                "brightness" => vec![(2, n as u32 * 10)],
                "sidetone" => vec![(0x46, (n == 0) as u32), (0x47, n as u32 * 10)],
                _ => vec![(0x0d, (n > 0) as u32), (0x0e, ms)],
            };
            // With 0, disabling it is enough.
            let steps = if n == 0 { &steps[..1] } else { &steps[..] };
            put(io, target, 3, 2)?;
            let r = steps.iter().try_for_each(|(prop, value)| put(io, target, *prop, *value));
            // Always go back to hardware mode.
            let back = put(io, target, 3, 1);
            r.and(back)
        }
        _ => invalid("unknown setting"),
    }
}

fn wake(io: &Io) -> Result<()> {
    io.send(&[0, 2, 8, 2, 0x13], 65)?;
    io.send(&[0, 2, 8, 2, 0x12], 65)?;
    io.drain(5)?;
    io.send(&[0, 2, 9, 2, 0x12], 65)?;
    io.receive(WAIT, |_| true)?;
    io.drain(5)
}

fn init(io: &Io) -> Result<()> {
    io.send(&[0, 2, 8, 2, 0x13], 65)?;
    io.send(&[0, 2, 8, 1, 3, 0, 2], 65)?;
    io.send(&[0, 2, 8, 2, 0x12], 65)?;
    io.send(&[0, 2, 9, 1, 3, 0, 2], 65)?;
    io.drain(5)?;
    io.send(&[0, 2, 9, 2, 0x12], 65)?;
    io.receive(WAIT, |_| true).map(drop)
}

fn ask_headset(io: &Io, prop: u8) -> Result<Vec<u8>> {
    io.send(&[0, 2, 9, 2, prop], 65)?;
    io.receive(WAIT, |_| true)
}

/// The response does not say what it answers: retry until a plausible level shows up.
fn v2_battery(io: &Io) -> Result<Result<u32>> {
    for _ in 0..4 {
        let r = ask_headset(io, 0x0f)?;
        let level = r.get(4..6).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        if (10..=1000).contains(&level) {
            return Ok(Ok(level as u32 / 10));
        }
    }
    Ok(rejected("battery level out of range"))
}

/// "Microphone muted" looks the same as "charging", so it only counts if no "discharging" follows.
fn v2_charging(io: &Io) -> bool {
    let (mut charging, mut ms) = (false, 500);
    if io.drain(5).is_err() || io.send(&[0, 2, 9, 2, 0x10], 65).is_err() {
        return false;
    }
    for _ in 0..16 {
        let r = match io.receive(ms, |_| true) {
            Ok(r) => r,
            Err(e) => return charging && e == Error::Offline,
        };
        ms = 50;
        if r.len() < 6 || r[..4] != [1, 1, 2, 0] || r[5] != 0 {
            continue;
        }
        if r[4] == 2 {
            return false;
        }
        charging |= r[4] == 1;
    }
    false
}

fn bragi(io: &Io, target: u8, cmd: u8, rest: &[u8], ms: u64) -> Result<Vec<u8>> {
    io.drain(0)?;
    io.send(&[&[2, target, cmd], rest].concat(), 64)?;
    let from = (target == 9) as u8;
    let r = io.receive(ms, |r| r.len() >= 4 && r[..3] == [1, from, cmd])?;
    match r[3] {
        0 => Ok(r),
        // The receiver answers: there is no headset behind it.
        5 if cmd == 2 => Err(Error::Offline),
        e => Err(Error::Rejected(format!("error {e:#04x}"))),
    }
}

fn get(io: &Io, target: u8, prop: u8, ms: u64) -> Result<u32> {
    let r = bragi(io, target, 2, &[prop], ms)?;
    r.get(4..8).map_or_else(|| rejected("incomplete response"), |b| Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
}

fn put(io: &Io, target: u8, prop: u8, value: u32) -> Result<()> {
    bragi(io, target, 1, &[&[prop, 0], &value.to_le_bytes()[..]].concat(), WAIT).map(drop)
}

/// Who answers and its battery level, in tenths.
fn target(io: &Io, wired: bool) -> Result<(u8, u32)> {
    let mut error = Error::Offline;
    for t in if wired { [8, 9] } else { [9, 8] } {
        match get(io, t, 0x0f, 300) {
            Ok(level) => return Ok((t, level)),
            Err(Error::Offline) => {}
            Err(e @ Error::Rejected(_)) if error == Error::Offline => error = e,
            Err(Error::Rejected(_)) => {}
            Err(e) => return Err(e),
        }
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    #[test]
    fn void() {
        let v = Void { hs70: false };
        let f = Fake::new([&[0x65, 0, 0, 0, 0], &[0x64, 0, 0x80 | 77, 177, 4]]);
        let s = read_all(&f, |io| read(io, v));
        writable(&s, |id, i| write(&Fake::default().io(), v, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "mic_state")), (json!("77 %, charging"), json!("Muted")));
        assert_eq!(f.sent(), [(vec![0xc9, 0x64], 2)]);
        assert_eq!(read(&Fake::new([&[0x64, 0, 0, 177, 0]]).io(), v).unwrap_err(), Error::Offline);
        write(&f.io(), v, "sidetone", &n(55)).unwrap();
        assert_eq!(f.sent(), [(vec![0xff, 0x0b, 0, 0xff, 4, 0x0e, 0xff, 5, 1, 4, 0, 255], 64)]);
        let f = Fake::new([&[0x65, 1]]);
        write(&f.io(), v, "lights", &n(0)).unwrap();
        assert_eq!(f.sent(), [(vec![0xc9, 0x65], 2), (vec![0xc8], 3), (vec![0xcb, 1, 5, 0x30], 20)]);
        let f = Fake::new([&[0x65, 0]]);
        write(&f.io(), v, "lights", &n(1)).unwrap();
        assert_eq!(f.sent(), [(vec![0xc9, 0x65], 2), (vec![0xcb, 1, 5, 0xff], 20)]);
        write(&f.io(), Void { hs70: true }, "lights", &n(0)).unwrap();
        assert_eq!(f.sent(), [(vec![0xc8, 1], 3)]);
    }

    #[test]
    fn v2() {
        const V2: Variant = V2 { max: false };
        let f = Fake::new([&[1], &[1, 1, 2, 0, 1, 0], &[1, 1, 2, 0, 0x52, 3], &[1, 1, 2, 0, 0, 0], &[1, 1, 2, 0, 1, 0]]);
        let s = read_all(&f, |io| read(io, V2));
        writable(&s, |id, i| write(&Fake::default().io(), V2, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "mic_state")), (json!("85 %, charging"), json!("Active")));
        let sent: Vec<_> = f.sent().into_iter().map(|(b, l)| (b[2], b[4], l)).collect();
        assert_eq!(sent, [(8, 0x13, 65), (8, 0x12, 65), (9, 0x12, 65), (9, 0x0f, 65), (9, 0x0f, 65), (9, 0xa6, 65), (9, 0x10, 65)]);
        let f = Fake::new([&[1], &[1]]);
        write(&f.io(), V2, "sidetone", &n(100)).unwrap();
        let sent = f.sent();
        assert_eq!(sent[1].0, [0, 2, 8, 1, 3, 0, 2]);
        assert_eq!(sent[3].0, [0, 2, 9, 1, 3, 0, 2]);
        assert_eq!(sent[5..], [(vec![0, 2, 9, 1, 0xd1], 65), (vec![0, 2, 9, 1, 0x46], 65), (vec![0, 2, 9, 1, 0x47, 0, 0xe8, 3], 65)]);
        write(&f.io(), V2, "idle", &n(90)).unwrap();
        assert_eq!(f.sent()[5..], [(vec![0, 2, 9, 1, 0x0d, 0, 1], 65), (vec![0, 2, 9, 1, 0x0e, 0, 0xc0, 0x65, 0x52], 65)]);
    }

    #[test]
    fn virtuoso_max() {
        let max = V2 { max: true };
        let f = Fake::new([&[1], &[1, 1, 2, 0, 0x52, 3], &[1, 1, 2, 0, 0, 0]]);
        writable(&read(&f.io(), max).unwrap(), |id, i| write(&Fake::default().io(), max, id, i));
        f.sent();
        let sent = |id, v| {
            let f = Fake::new([&[1]]);
            write(&f.io(), max, id, &n(v)).unwrap();
            f.sent()[5..].iter().map(|s| s.0.clone()).collect::<Vec<_>>()
        };
        assert_eq!(sent("anc", 2), [vec![0, 2, 9, 1, 0x46, 0, 1], vec![0, 2, 9, 1, 0xd1, 0, 2]]);
        assert_eq!(sent("anc", 0), [vec![0, 2, 9, 1, 0xd1]]);
        assert_eq!((sent("wheel_left", 0), sent("wheel_right", 1)), (vec![vec![0, 2, 9, 1, 0xd2, 0, 1]], vec![vec![0, 2, 9, 1, 0xd3, 0, 2]]));
        assert_eq!(sent("mic_light", 1), [vec![0, 2, 9, 1, 0xd4, 0, 2]]);
        assert!(write(&f.io(), V2 { max: false }, "anc", &n(1)).is_err());
    }

    /// A Virtuoso with its properties.
    struct Memory(RefCell<(std::collections::BTreeMap<u8, u32>, Vec<u8>)>);
    impl Port for Memory {
        fn write(&self, d: &[u8]) -> Result<()> {
            let (props, reply) = &mut *self.0.borrow_mut();
            if d[2] == 1 {
                props.insert(d[3], u32::from_le_bytes([d[5], d[6], d[7], d[8]]));
            }
            *reply = [&[1, 1, d[2], 0], &props.get(&d[3]).copied().unwrap_or(0).to_le_bytes()[..]].concat();
            Ok(())
        }
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms == 0 { vec![] } else { std::mem::take(&mut self.0.borrow_mut().1) };
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn input(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    #[test]
    fn lights_turned_off_stay_off() {
        let model = MODELS.iter().find(|m| matches!(m.proto, Proto::Corsair(Virtuoso { wired: false, .. }))).unwrap();
        let mut d = Headset::new(model, Io::new(Box::new(Memory(RefCell::new(([(0x0f, 800), (2, 1000)].into(), vec![])))), None));
        let now = d.read().unwrap();
        // First dimmed and then turned off.
        let want = serde_json::Map::from_iter([("brightness".to_string(), json!(40)), ("lights".to_string(), json!(false))]);
        let now = crate::service::apply(&mut d, now, &want).unwrap();
        assert_eq!((text(&now, "lights"), text(&now, "brightness")), (json!(false), json!(0)));
    }

    #[test]
    fn virtuoso_reads_its_settings() {
        let v = Virtuoso { wired: false, sidetone: true };
        let r = |n: u32| [&[1, 1, 2, 0], &n.to_le_bytes()[..]].concat();
        let io = |values: &[u32]| {
            let f = Fake::default();
            f.0.borrow_mut().replies = values.iter().map(|n| r(*n)).collect();
            f
        };
        // Battery, charging, brightness, power off, its time, muted, sidetone off, its level.
        let f = io(&[800, 2, 400, 1, 900_000, 0, 0, 300]);
        assert_eq!(alone(&f, |io| read(io, v), |io| charge(io, v)), (8, 2));
        let s = read_all(&f, |io| read(io, v));
        assert_eq!((text(&s, "lights"), text(&s, "brightness"), text(&s, "idle")), (json!(true), json!(40), json!(15)));
        assert_eq!((text(&s, "sidetone"), text(&s, "mic_state")), (json!(30), json!("Active")));
        assert_eq!(f.sent().iter().map(|s| s.0[3]).collect::<Vec<_>>(), [0x0f, 0x10, 2, 0x0d, 0x0e, 0x8e, 0x46, 0x47]);
        assert!(s.iter().position(|s| s.id == "brightness") < s.iter().position(|s| s.id == "lights"));
        let s = read(&io(&[800, 2, 0, 0, 1, 1]).io(), v).unwrap();
        assert_eq!((text(&s, "lights"), text(&s, "idle"), text(&s, "sidetone"), text(&s, "mic_state")), (json!(false), json!(0), json!(null), json!("Muted")));
    }

    #[test]
    fn virtuoso() {
        let v = Virtuoso { wired: false, sidetone: true };
        let f = Fake::new([&[1, 1, 2, 0, 0x20, 3, 0, 0], &[1, 1, 2, 0, 1, 0, 0, 0]]);
        assert_eq!(alone(&f, |io| read(io, v), |io| charge(io, v)), (6, 2));
        let s = read_all(&f, |io| read(io, v));
        assert_eq!(text(&s, "battery"), "80 %, charging");
        writable(&s, |id, i| write(&Fake::default().io(), v, id, i));
        assert_eq!(f.sent()[..2], [(vec![2, 9, 2, 0x0f], 64), (vec![2, 9, 2, 0x10], 64)]);
        let ok = [1, 1, 1, 0];
        let f = Fake::new([&[1, 1, 2, 0, 0x20, 3, 0, 0], &ok, &ok, &ok, &ok]);
        write(&f.io(), v, "sidetone", &n(50)).unwrap();
        let sent: Vec<_> = f.sent().into_iter().skip(1).map(|(b, _)| b).collect();
        assert_eq!(sent, [vec![2, 9, 1, 3, 0, 2], vec![2, 9, 1, 0x46], vec![2, 9, 1, 0x47, 0, 0xf4, 1], vec![2, 9, 1, 3, 0, 1]]);
        // Even on failure, it goes back to hardware mode.
        let f = Fake::new([&[1, 1, 2, 0, 0x20, 3, 0, 0], &ok, &[1, 1, 1, 9], &ok]);
        assert!(write(&f.io(), v, "lights", &n(1)).is_err());
        assert_eq!(f.sent().last().unwrap().0, [2, 9, 1, 3, 0, 1]);
        // The wired model answers for itself.
        let f = Fake::new([&[1, 0, 2, 0, 0xe8, 3, 0, 0], &[1, 0, 2, 5]]);
        assert_eq!(text(&read(&f.io(), Virtuoso { wired: true, sidetone: true }).unwrap(), "battery"), "100 %");
        assert_eq!(f.sent()[0].0, [2, 8, 2, 0x0f]);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        let model = MODELS.iter().find(|m| matches!(m.proto, Proto::Corsair(Virtuoso { wired: false, .. }))).unwrap();
        let memory = Memory(RefCell::new(([(0x0f, 800), (2, 1000)].into(), vec![])));
        crate::fuzz::contract(&mut Headset::new(model, Io::new(Box::new(memory), None)), &[]);
    }
}
