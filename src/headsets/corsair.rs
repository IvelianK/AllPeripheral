// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
use super::*;

#[derive(Clone, Copy)]
pub enum Variant {
    Void { hs70: bool },
    /// Void V2, Virtuoso Max and HS80 Max.
    V2,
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
        V2 => {
            wake(io)?;
            let level = v2_battery(io)?;
            let mic = ask_headset(io, 0xa6)?;
            let mut s = vec![battery(level.map(|l| (Some(l), v2_charging(io))))?];
            if let Some(m) = mic.get(4) {
                s.push(mic_state(*m == 1));
            }
            s.push(Setting { help: "Raising it above 0 turns noise cancellation off, and setting it to 0 turns it on.", ..sidetone(100) });
            s.push(idle(90, 1));
            s
        }
        Virtuoso { wired, sidetone: has } => {
            let (target, level) = target(io, wired)?;
            let level = if level > 1000 { rejected("battery level out of range") } else { Ok((Some(level / 10), get(io, target, 0x10, WAIT) == Ok(1))) };
            let mut s = vec![battery(level)?, toggle("lights", LIGHT, "Lights"), idle(90, 1)];
            if has {
                s.push(sidetone(100));
            }
            s
        }
    })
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
        (V2, "sidetone") => {
            init(io)?;
            let off = (n == 0) as u8;
            io.send(&[0, 2, 9, 1, 0xd1, 0, off], 65)?;
            io.send(&[0, 2, 9, 1, 0x46, 0, off], 65)?;
            let [lo, hi] = (n * 10).to_le_bytes();
            io.send(&[0, 2, 9, 1, 0x47, 0, lo, hi], 65)
        }
        (V2, "idle") => {
            init(io)?;
            io.send(&[0, 2, 9, 1, 0x0d, 0, (n > 0) as u8], 65)?;
            if n == 0 {
                return Ok(());
            }
            io.send(&[&[0, 2, 9, 1, 0x0e, 0], &ms.to_le_bytes()[..]].concat(), 65)
        }
        (Virtuoso { wired, .. }, "sidetone" | "lights" | "idle") => {
            let (target, _) = target(io, wired)?;
            let steps = match id {
                "lights" => vec![(2, n as u32 * 1000)],
                "sidetone" => vec![(0x46, (n > 0) as u32), (0x47, n as u32 * 10)],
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
        let s = read(&f.io(), v).unwrap();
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
        let f = Fake::new([&[1], &[1, 1, 2, 0, 1, 0], &[1, 1, 2, 0, 0x52, 3], &[1, 1, 2, 0, 0, 0], &[1, 1, 2, 0, 1, 0]]);
        let s = read(&f.io(), V2).unwrap();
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
    fn virtuoso() {
        let v = Virtuoso { wired: false, sidetone: true };
        let f = Fake::new([&[1, 1, 2, 0, 0x20, 3, 0, 0], &[1, 1, 2, 0, 1, 0, 0, 0]]);
        let s = read(&f.io(), v).unwrap();
        assert_eq!(text(&s, "battery"), "80 %, charging");
        writable(&s, |id, i| write(&Fake::default().io(), v, id, i));
        assert_eq!(f.sent(), [(vec![2, 9, 2, 0x0f], 64), (vec![2, 9, 2, 0x10], 64)]);
        let ok = [1, 1, 1, 0];
        let f = Fake::new([&[1, 1, 2, 0, 0x20, 3, 0, 0], &ok, &ok, &ok, &ok]);
        write(&f.io(), v, "sidetone", &n(50)).unwrap();
        let sent: Vec<_> = f.sent().into_iter().skip(1).map(|(b, _)| b).collect();
        assert_eq!(sent, [vec![2, 9, 1, 3, 0, 2], vec![2, 9, 1, 0x46, 0, 1], vec![2, 9, 1, 0x47, 0, 0xf4, 1], vec![2, 9, 1, 3, 0, 1]]);
        // Even on failure, it goes back to hardware mode.
        let f = Fake::new([&[1, 1, 2, 0, 0x20, 3, 0, 0], &ok, &[1, 1, 1, 9], &ok]);
        assert!(write(&f.io(), v, "lights", &n(1)).is_err());
        assert_eq!(f.sent().last().unwrap().0, [2, 9, 1, 3, 0, 1]);
        // The wired model answers for itself.
        let f = Fake::new([&[1, 0, 2, 0, 0xe8, 3, 0, 0], &[1, 0, 2, 5]]);
        assert_eq!(text(&read(&f.io(), Virtuoso { wired: true, sidetone: true }).unwrap(), "battery"), "100 %");
        assert_eq!(f.sent()[0].0, [2, 8, 2, 0x0f]);
    }
}
