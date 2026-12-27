// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2026 stepan-anton and OpenInzone contributors
// SPDX-FileCopyrightText: 2026 teerryn
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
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
const VOLUME: u8 = 0x21;
const MIX: u8 = 0x22;
const SIDETONE: u8 = 0x23;
const MIC: u8 = 0x24;
const AMBIENT: u8 = 0x41;
const BUTTON: u8 = 0x42;
const STARTUP: u8 = 0x43;
const BLUETOOTH: u8 = 0x63;
const IDLE: u8 = 0x81;
const LANGUAGE: u8 = 0x83;
const VOICE: u8 = 0x84;
const MIC_REMOVED: u8 = 0x8f;

const NOISE: &str = "Noise";

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    match v {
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
        InzoneBuds | InzoneH9Ii => return full(io, v),
        InzoneH5 => {}
    }
    let mut s = vec![battery(headset(io))?];
    if let Some(b) = byte(io, MIX, 90)? {
        let chat = b as u32 * 100 / 90;
        s.push(chatmix(100 - chat, chat));
    }
    s.push(sidetone(50));
    s.push(range("mic_volume", super::MIC, "Microphone volume", 50));
    Ok(s)
}

/// H9 II and Buds, which tell everything they have.
fn full(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    let buds = matches!(v, InzoneBuds);
    let mut s = Vec::new();
    if buds {
        // Status and level of the left one, the right one and the case. 0xff: that part does not say.
        let p = get(io, BATTERY, 6)?;
        let level = |l: u8| Ok((Some(l as u32).filter(|l| *l <= 100), false));
        if p[1] > 100 && p[3] > 100 {
            return Err(Error::Offline);
        }
        s.push(battery(level(p[1].min(p[3])))?);
        let parts = [("battery_left", "Left battery", p[1]), ("battery_right", "Right battery", p[3]), ("battery_case", "Case battery", p[5])];
        s.extend(parts.into_iter().filter(|p| p.2 <= 100).map(|(id, label, l)| info(id, label, format!("{l} %"))));
    } else {
        s.push(battery(headset(io))?);
    }
    let ask = |event, len| exchange(io, event, 1, &[]).ok().filter(|p| p.len() >= len);
    let first = |event| ask(event, 1).map(|p| p[0]);
    s.push(known(range("chat_mix", SOUND, "Chat share in the game/chat mix", 100), first(MIX)));
    s.push(known(range("volume", SOUND, "Volume", 30), ask(VOLUME, 3).map(|p| p[1])));
    s.push(known(sidetone(10), first(SIDETONE)));
    let muted = first(MIC).filter(|m| *m <= 1).map(|m| m == 1);
    if buds {
        s.push(with(toggle("mic_mute", super::MIC, "Microphone muted"), muted));
    } else {
        s.extend(muted.map(mic_state));
        if let Some(removed) = first(MIC_REMOVED).filter(|r| *r <= 1) {
            s.push(info("mic_attached", "Microphone boom", if removed == 0 { "Attached" } else { "Removed" }));
        }
    }
    let ambient = ask(AMBIENT, 4);
    let at = |i: usize| ambient.as_ref().map(|p| p[i]);
    s.push(known(choice("anc", NOISE, "Noise cancellation", &["Off", "On", "Ambient sound"]), at(0)));
    s.push(known(unread("anc_ambient", NOISE, "Ambient sound level", Kind::Range { min: 1.0, max: 20.0, step: 1.0, unit: "" }, ""), at(1)));
    s.push(with(toggle("anc_voice", NOISE, "Let voices through in ambient sound"), at(3).filter(|v| *v <= 1).map(|v| v == 1)));
    if !buds {
        let button = Kind::Choice { options: vec![opt(7, "All three modes"), opt(6, "Cancellation and ambient"), opt(3, "Cancellation and off"), opt(5, "Ambient and off")] };
        s.push(known(choice("anc_startup", NOISE, "Mode at power on", &["Off", "Noise cancellation", "Ambient sound", "Last used"]), first(STARTUP)));
        s.push(known(unread("anc_button", NOISE, "The button switches between", button, ""), ask(BUTTON, 3).filter(|p| p.iter().all(|b| *b <= 1)).map(|p| p[0] | p[1] << 1 | p[2] << 2)));
    }
    s.push(known(idle_choice(if buds { &[0, 15] } else { &[0, 5, 10, 15, 30, 60, 180] }), first(IDLE)));
    s.push(with(toggle("voice", SOUND, "Voice prompts"), first(VOICE).filter(|v| *v <= 1).map(|v| v == 1)));
    s.push(known(choice("voice_language", SOUND, "Voice prompt language", &["English", "Japanese", "Chinese"]), first(LANGUAGE)));
    if !buds {
        // 2 is the state it had, which is not offered.
        s.push(with(toggle("bt_on", LINK, "Turn on Bluetooth at startup"), first(BLUETOOTH).filter(|v| *v <= 1).map(|v| v == 1)));
    }
    Ok(s)
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let set = |event, payload: &[u8]| exchange(io, event, 2, payload).map(drop);
    match (v, id) {
        (InzoneH5 | InzoneH9Ii | InzoneBuds, "sidetone") => set(SIDETONE, &[n, 0xff]),
        (InzoneH5, "mic_volume") => set(MIC, &[0, n, 0xff]),
        (InzoneH9Ii | InzoneBuds, "anc" | "anc_ambient" | "anc_voice") => {
            let mut p = get(io, AMBIENT, 4)?;
            p[match id {
                "anc" => 0,
                "anc_ambient" => 1,
                _ => 3,
            }] = n;
            set(AMBIENT, &p[..4])
        }
        (InzoneH9Ii | InzoneBuds, "volume") => {
            let p = get(io, VOLUME, 3)?;
            set(VOLUME, &[p[0], n, p[2]])
        }
        (InzoneBuds, "mic_mute") => {
            let p = get(io, MIC, 3)?;
            set(MIC, &[n, p[1], p[2]])
        }
        (InzoneH9Ii | InzoneBuds, "chat_mix") => set(MIX, &[n]),
        (InzoneH9Ii | InzoneBuds, "voice_language") => set(LANGUAGE, &[n]),
        (InzoneBuds, "idle") => set(IDLE, &[n]),
        (InzoneH9Ii, "anc_startup") => set(STARTUP, &[n]),
        (InzoneH9Ii, "anc_button") => set(BUTTON, &[n & 1, n >> 1 & 1, n >> 2]),
        (InzoneH9Ii, "idle") => set(IDLE, &[n, n]),
        (InzoneH9Ii | InzoneBuds, "voice") => set(VOICE, &[n]),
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

fn headset(io: &Io) -> Result<Battery> {
    let p = get(io, BATTERY, 2)?;
    match p[1] {
        0xff => Err(Error::Offline),
        level @ 0..=100 => Ok((Some(level as u32), p[0] != 0)),
        _ => rejected("battery level out of range"),
    }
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
        let s = read_all(&f, |io| read(io, InzoneH5));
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
        // What a real one answered.
        let f = answers(&[(BATTERY, &[0, 0x24]), (MIX, &[0x14]), (VOLUME, &[0, 0x14, 0xff]), (SIDETONE, &[4, 0xff]), (MIC, &[0, 0xff, 0xff]), (MIC_REMOVED, &[0]), (AMBIENT, &[2, 0x14, 0xff, 0]), (STARTUP, &[0]), (BUTTON, &[1, 1, 1]), (IDLE, &[5, 5]), (VOICE, &[1]), (LANGUAGE, &[0]), (BLUETOOTH, &[2])]);
        let s = read_all(&f, |io| read(io, InzoneH9Ii));
        writable(&s, |id, i| write(&Fake::default().io(), InzoneH9Ii, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "mic_attached"), text(&s, "mic_state")), (json!("36 %"), json!("Attached"), json!("Active")));
        let values = ["chat_mix", "volume", "sidetone", "anc", "anc_ambient", "anc_startup", "anc_button", "idle", "voice_language"].map(|id| text(&s, id));
        assert_eq!(values, [20, 20, 4, 2, 20, 0, 7, 5, 0].map(|n| json!(n)));
        assert_eq!((text(&s, "anc_voice"), text(&s, "voice"), text(&s, "bt_on")), (json!(false), json!(true), json!(null)));
    }

    fn answers(all: &[(u8, &[u8])]) -> Fake {
        let f = Fake::default();
        f.0.borrow_mut().replies = all.iter().enumerate().map(|(i, (event, p))| reply(*event, 0x10, i as u8 + 2, p)).collect();
        f
    }

    #[test]
    fn inzone_buds() {
        let f = answers(&[(BATTERY, &[0, 0x44, 0, 0x43, 0xff, 0x61]), (MIX, &[0x32]), (VOLUME, &[0, 0x15, 0xff]), (SIDETONE, &[0, 0xff]), (MIC, &[0, 0xff, 0xff]), (AMBIENT, &[2, 0x14, 0xff, 1]), (IDLE, &[0x0f]), (VOICE, &[1]), (LANGUAGE, &[1])]);
        let s = read_all(&f, |io| read(io, InzoneBuds));
        writable(&s, |id, i| write(&Fake::default().io(), InzoneBuds, id, i));
        assert_eq!(["battery", "battery_left", "battery_right", "battery_case"].map(|id| text(&s, id)), ["67 %", "68 %", "67 %", "97 %"]);
        assert_eq!(["chat_mix", "volume", "sidetone", "idle", "voice_language"].map(|id| text(&s, id)), [50, 21, 0, 15, 1].map(|n| json!(n)));
        assert_eq!((text(&s, "mic_mute"), text(&s, "anc_voice")), (json!(false), json!(true)));
        let f = Fake::new([&reply(MIC, 0x10, 2, &[0, 0xff, 0xff]), &reply(MIC, 0x20, 3, &[1, 0xff, 0xff])]);
        write(&f.io(), InzoneBuds, "mic_mute", &n(1)).unwrap();
        assert_eq!(f.sent()[1].0[9..16], [0x24, 2, 3, 0, 1, 0xff, 0xff]);
        let one = answers(&[(BATTERY, &[0, 0x2f, 0, 0xff, 0xff, 0x22])]);
        let s = read_all(&one, |io| read(io, InzoneBuds));
        assert_eq!(text(&s, "battery"), "47 %");
        assert!(s.iter().all(|s| s.id != "battery_right"));
        assert_eq!(read(&answers(&[(BATTERY, &[0, 0xff, 0, 0xff, 0xff, 0xff])]).io(), InzoneBuds).err(), Some(Error::Offline));
    }

    #[test]
    fn notify_only() {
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
