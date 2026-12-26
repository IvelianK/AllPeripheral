// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
use super::*;

#[derive(Clone, Copy)]
pub enum Variant {
    InzoneH5,
    InzoneH9Ii,
    InzoneBuds,
    Pulse3D,
}
use Variant::*;

const BATTERY: u8 = 0x04;
const MIX: u8 = 0x22;
const SIDETONE: u8 = 0x23;
const MIC: u8 = 0x24;
const AMBIENT: u8 = 0x41;
const BUTTON: u8 = 0x42;
const STARTUP: u8 = 0x43;
const BLUETOOTH: u8 = 0x63;
const IDLE: u8 = 0x81;
const VOICE: u8 = 0x84;
const MIC_REMOVED: u8 = 0x8f;

const NOISE: &str = "Noise";

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    match v {
        InzoneBuds => {
            let r = latest(io, |r| r.len() > 16 && r[1..3] == [0x12, 4])?;
            return Ok(vec![battery(Ok((Some(r[14].min(r[16]) as u32), false)))?]);
        }
        Pulse3D => {
            let r = latest(io, |r| r.len() >= 8 && r[0] == 0xb0)?;
            if r[4] & 8 == 0 {
                return Err(Error::Offline);
            }
            return Ok(vec![battery(match r[3] {
                0x80 => Ok((None, true)),
                level @ 0..=100 => Ok((Some(level as u32), false)),
                _ => rejected("battery level out of range"),
            })?]);
        }
        InzoneH5 | InzoneH9Ii => {}
    }
    let level = get(io, BATTERY, 2).and_then(|p| match p[1] {
        0xff => Err(Error::Offline),
        level @ 0..=100 => Ok((Some(level as u32), p[0] != 0)),
        _ => rejected("battery level out of range"),
    });
    let mut s = vec![battery(level)?];
    if let Some(b) = byte(io, MIX, 90)? {
        let chat = b as u32 * 100 / 90;
        s.push(chatmix(100 - chat, chat));
    }
    s.push(sidetone(50));
    if let InzoneH5 = v {
        s.push(range("mic_volume", super::MIC, "Microphone volume", 50));
        return Ok(s);
    }
    if let Some(removed) = byte(io, MIC_REMOVED, 1)? {
        s.push(info("mic_attached", "Microphone boom", if removed == 0 { "Attached" } else { "Removed" }));
    }
    if let Some(muted) = byte(io, MIC, 1)? {
        s.push(mic_state(muted == 1));
    }
    let button = Kind::Choice { options: vec![opt(7, "All three modes"), opt(6, "Cancellation and ambient"), opt(3, "Cancellation and off"), opt(5, "Ambient and off")] };
    s.extend([
        choice("anc", NOISE, "Noise cancellation", &["Off", "On", "Ambient sound"]),
        choice("anc_startup", NOISE, "Mode at power on", &["Off", "Noise cancellation", "Ambient sound", "Last used"]),
        unread("anc_button", NOISE, "The button switches between", button, ""),
        idle_choice(&[0, 5, 15, 30, 60, 180]),
        toggle("voice", SOUND, "Voice prompts"),
        toggle("bt_on", LINK, "Turn on Bluetooth at startup"),
    ]);
    Ok(s)
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let set = |event, payload: &[u8]| exchange(io, event, 2, payload).map(drop);
    match (v, id) {
        (InzoneH5 | InzoneH9Ii, "sidetone") => set(SIDETONE, &[n, 0xff]),
        (InzoneH5, "mic_volume") => set(MIC, &[0, n, 0xff]),
        (InzoneH9Ii, "anc") => {
            // The ambient level and voice focus are preserved.
            let p = get(io, AMBIENT, 4)?;
            set(AMBIENT, &[n, p[1], p[2], p[3]])
        }
        (InzoneH9Ii, "anc_startup") => set(STARTUP, &[n]),
        (InzoneH9Ii, "anc_button") => set(BUTTON, &[n & 1, n >> 1 & 1, n >> 2]),
        (InzoneH9Ii, "idle") => set(IDLE, &[n, n]),
        (InzoneH9Ii, "voice") => set(VOICE, &[n]),
        (InzoneH9Ii, "bt_on") => set(BLUETOOTH, &[n]),
        _ => invalid("unknown setting"),
    }
}

/// They only report changes: the last notification counts, even an old one.
fn latest(io: &Io, accept: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
    let mut last = Some(io.last.take()).filter(|r| accept(r));
    for _ in 0..64 {
        match io.receive(50, &accept) {
            Ok(r) => last = Some(r),
            Err(Error::Offline) => break,
            Err(e) => return Err(e),
        }
    }
    let r = last.map_or_else(|| io.receive(4000, &accept), Ok)?;
    io.last.replace(r.clone());
    Ok(r)
}

fn get(io: &Io, event: u8, min: usize) -> Result<Vec<u8>> {
    let p = exchange(io, event, 1, &[])?;
    if p.len() < min { rejected("incomplete response") } else { Ok(p) }
}

/// `None` if the value is unintelligible.
fn byte(io: &Io, event: u8, max: u8) -> Result<Option<u8>> {
    match get(io, event, 1) {
        Ok(p) => Ok(Some(p[0]).filter(|b| *b <= max)),
        Err(Error::Rejected(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn exchange(io: &Io, event: u8, kind: u8, payload: &[u8]) -> Result<Vec<u8>> {
    // 0 and 1 are not usable: the receiver uses 1 in its own notifications.
    let id = io.seq.get().wrapping_add(1).max(2);
    io.seq.set(id);
    let reply = if kind == 2 { 0x20 } else { 0x10 };
    let r = io.ask(&command(event, kind, id, payload), 64, 0, |r| parse(r).is_some_and(|(e, k, i, _)| e == event && i == id && (k == reply || k == 0xa0)))?;
    Ok(parse(&r).map(|p| p.3.to_vec()).unwrap_or_default())
}

fn command(event: u8, kind: u8, id: u16, payload: &[u8]) -> Vec<u8> {
    let (n, [lo, hi]) = (payload.len() as u8, id.to_le_bytes());
    let mut b = vec![2, 12 + n, 1, 0, 0xfc, 8 + n, 0x96, 0xc3, 0x41, event, kind, lo, hi];
    b.extend(payload);
    b.push(sum(&b[6..]));
    b
}

fn sum(b: &[u8]) -> u8 {
    b.iter().fold(0, |a, x| a.wrapping_add(*x))
}

/// Setting, type, command number and data.
fn parse(r: &[u8]) -> Option<(u8, u8, u16, &[u8])> {
    let len = *r.get(1)? as usize;
    let ok = (12..=62).contains(&len) && r.len() >= len + 2 && r[0] == 2 && r[2..4] == [4, 0xff] && r[5..8] == [0, 0x96, 0xc3] && r[8] >> 4 == 1 && sum(&r[5..=len]) == r[len + 1];
    ok.then(|| (r[9], r[10], u16::from_le_bytes([r[11], r[12]]), &r[13..=len]))
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    fn reply(event: u8, kind: u8, id: u8, payload: &[u8]) -> Vec<u8> {
        let n = payload.len() as u8;
        let mut b = vec![2, 12 + n, 4, 0xff, 9 + n, 0, 0x96, 0xc3, 0x14, event, kind, id, 0];
        b.extend(payload);
        b.push(sum(&b[5..]));
        b.resize(64, 0);
        b
    }

    #[test]
    fn inzone_h5() {
        let mut bad = reply(BATTERY, 0x10, 2, &[1, 50]);
        bad[14] = 51;
        let f = Fake::new([&reply(BATTERY, 0xa0, 1, &[0, 10]), &bad, &reply(BATTERY, 0x10, 2, &[1, 80]), &reply(MIX, 0x10, 3, &[90])]);
        let s = read(&f.io(), InzoneH5).unwrap();
        writable(&s, |id, i| write(&Fake::default().io(), InzoneH5, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "chatmix")), (json!("80 %, charging"), json!("Game 0 %, chat 100 %")));
        assert_eq!(f.sent()[0], (vec![2, 12, 1, 0, 0xfc, 8, 0x96, 0xc3, 0x41, 4, 1, 2, 0, 0xa1], 64));
        let f = Fake::new([&reply(SIDETONE, 0x20, 2, &[50, 0xff]), &reply(MIC, 0x20, 2, &[])]);
        write(&f.io(), InzoneH5, "sidetone", &n(50)).unwrap();
        assert_eq!(f.sent(), [(vec![2, 14, 1, 0, 0xfc, 10, 0x96, 0xc3, 0x41, 0x23, 2, 2, 0, 50, 0xff, 0xf2], 64)]);
        write(&f.io(), InzoneH5, "mic_volume", &n(25)).unwrap();
        assert_eq!(f.sent()[0].0[9..16], [0x24, 2, 2, 0, 0, 25, 0xff]);
        assert_eq!(read(&Fake::new([&reply(BATTERY, 0x10, 2, &[0, 0xff])]).io(), InzoneH5).unwrap_err(), Error::Offline);
    }

    #[test]
    fn inzone_h9() {
        let f = Fake::new([&reply(AMBIENT, 0x10, 2, &[1, 0x14, 0xff, 0]), &reply(AMBIENT, 0x20, 3, &[])]);
        write(&f.io(), InzoneH9Ii, "anc", &n(2)).unwrap();
        assert_eq!(f.sent()[1].0[9..16], [0x41, 2, 3, 0, 2, 0x14, 0xff]);
        for (id, value, event, payload) in [("idle", 180, IDLE, &[180, 180][..]), ("anc_startup", 3, STARTUP, &[3]), ("anc_button", 6, BUTTON, &[0, 1, 1]), ("voice", 1, VOICE, &[1]), ("bt_on", 1, BLUETOOTH, &[1])] {
            let f = Fake::new([&reply(event, 0x20, 2, &[])]);
            write(&f.io(), InzoneH9Ii, id, &n(value)).unwrap();
            assert_eq!(f.0.borrow().sent, [padded(&command(event, 2, 2, payload), 64)], "{id}");
        }
        let f = Fake::new([&reply(BATTERY, 0x10, 2, &[0, 80]), &reply(MIX, 0x10, 3, &[40]), &reply(MIC_REMOVED, 0x10, 4, &[1]), &reply(MIC, 0x10, 5, &[1, 9])]);
        let s = read(&f.io(), InzoneH9Ii).unwrap();
        writable(&s, |id, i| write(&Fake::default().io(), InzoneH9Ii, id, i));
        assert_eq!((text(&s, "mic_attached"), text(&s, "mic_state")), (json!("Removed"), json!("Muted")));
    }

    #[test]
    fn notify_only() {
        let mut r = [0; 64];
        (r[1], r[2], r[14], r[16]) = (0x12, 4, 70, 60);
        assert_eq!(text(&read(&Fake::new([&[1, 2], &r]).io(), InzoneBuds).unwrap(), "battery"), "60 %");
        let f = Fake::new([&[0xb0, 5, 0x0a, 80, 0xef, 0x11, 0x11, 0x64], &[0xb0, 5, 0, 30, 0xef, 0x15, 0x11, 0x64]]);
        let io = f.io();
        for _ in 0..2 {
            assert_eq!(text(&read(&io, Pulse3D).unwrap(), "battery"), "30 %");
        }
        assert_eq!(text(&read(&Fake::new([&[0xb0, 5, 0, 0x80, 0xed, 0x58, 0x11, 0x64]]).io(), Pulse3D).unwrap(), "battery"), "Charging");
        assert_eq!(read(&Fake::new([&[0xb0, 5, 0x14, 0x28, 0xe1, 0x5b, 0x11, 0x64]]).io(), Pulse3D).unwrap_err(), Error::Offline);
        assert!(f.sent().is_empty());
    }
}
