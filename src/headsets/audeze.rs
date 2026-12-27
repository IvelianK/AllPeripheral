// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
use super::*;

/// The headset, through its receiver.
pub(super) const HEADSET: u8 = 0x80;
const REQUEST: u8 = 0x5a;
const RESPONSE: u8 = 0x5b;
const RESULT: u8 = 0x5d;

const WRITE_KEY: [u8; 2] = [0, 9];
const READ_KEY: [u8; 2] = [1, 9];
const WRITE_PARAMETER: [u8; 2] = [0x82, 0x2c];
const READ_PARAMETER: [u8; 2] = [0x83, 0x2c];
const LEVEL: [u8; 2] = [0xd6, 0x0c];

const PRESET: u8 = 0x00;
const VOICE: u8 = 0x20;
const MUTE: u8 = 0x22;
const NOISE: u8 = 0x24;
const LIMITER: u8 = 0x28;
const SIDETONE: u8 = 0x2c;
const SIDETONE_MAX: u8 = 0x2d;
const IDLE: u8 = 0x01;
const SIDETONE_ON: u8 = 0x07;
const MIX: u8 = 0x0b;

const PRESETS: [&str; 10] = ["Audeze", "Treble Boost", "Bass Boost", "Immersive", "Competition", "Footsteps", "Custom 1", "Custom 2", "Custom 3", "Custom 4"];

/// `first`: original Maxwell. The only one with a limiter, and its noise reduction cannot be read.
pub fn read(io: &Io, first: bool) -> Result<Vec<Setting>> {
    let mut s = vec![battery(level(io, HEADSET))?];
    let known = |max: u8, r: Result<u8>| optional(r.and_then(|v| if v > max { rejected("unknown value") } else { Ok(json!(v)) }));
    match key(io, HEADSET, MUTE) {
        Ok(m) => s.push(mic_state(m == 0)),
        Err(Error::Rejected(_)) => {}
        Err(e) => return Err(e),
    }
    match parameter(io, MIX) {
        Ok(m) => {
            let m = m.min(20) as u32;
            s.push(chatmix((m * 10).min(100), ((20 - m) * 10).min(100)));
        }
        Err(Error::Rejected(_)) => {}
        Err(e) => return Err(e),
    }
    let max = match key(io, HEADSET, SIDETONE_MAX) {
        Ok(0) | Err(Error::Rejected(_)) => 31,
        r => r?,
    };
    let on = optional(parameter(io, SIDETONE_ON).map(|v| json!(v != 0)))?;
    let tone = known(max, key(io, HEADSET, SIDETONE))?;
    s.push(with(sidetone(max as u16), if on == false { json!(0) } else if on.is_null() { on } else { tone }));
    s.push(with(choice("eq_preset", SOUND, "Equalizer", &PRESETS), optional(key(io, HEADSET, PRESET).and_then(|p| if (1..=10).contains(&p) { Ok(json!(p - 1)) } else { rejected("unknown equalizer") }))?));
    let noise = choice("mic_noise", super::MIC, "Microphone noise reduction", &["Off", "Low", "High"]);
    s.push(if first { noise } else { with(noise, known(2, key(io, HEADSET, NOISE))?) });
    if first {
        s.push(toggle("limiter", SOUND, "Volume limiter"));
    }
    s.push(toggle("voice", SOUND, "Voice prompts"));
    s.push(idle_choice(&[0, 5, 10, 15, 30, 45, 60, 90, 120, 240, 360]));
    Ok(s)
}

pub fn write(io: &Io, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match id {
        "sidetone" => {
            // The toggle goes first: writing the level also turns it on in the original model.
            if (parameter(io, SIDETONE_ON)? != 0) != (n > 0) {
                set_parameter(io, SIDETONE_ON, &[(n > 0) as u8])?;
            }
            if n > 0 { set_key(io, HEADSET, SIDETONE, n) } else { Ok(()) }
        }
        "eq_preset" => set_key(io, HEADSET, PRESET, n + 1),
        "mic_noise" => set_key(io, HEADSET, NOISE, n),
        "limiter" => set_key(io, HEADSET, LIMITER, if n > 0 { 0x88 } else { 0x8e }),
        "voice" => set_key(io, HEADSET, VOICE, n * 7),
        "idle" => {
            let [lo, hi] = (i.n * 60).to_le_bytes();
            let on = (i.n > 0) as u8;
            set_parameter(io, IDLE, &[on, 0, lo, hi, on, 0, lo, hi])
        }
        _ => invalid("unknown setting"),
    }
}

pub(super) fn level(io: &Io, to: u8) -> Result<Battery> {
    let r = request(io, to, LEVEL, &[0], 3, |m| (is(m, RESULT, LEVEL) && m.len() > 8) || (is(m, RESPONSE, LEVEL) && m.len() > 6 && m[6] != 0))?;
    if r[1] == RESULT { Ok((Some(r[8] as u32), false)) } else { rejected("battery not available") }
}

pub(super) fn key(io: &Io, to: u8, key: u8) -> Result<u8> {
    let r = request(io, to, READ_KEY, &[key, 0], 3, |m| is(m, RESPONSE, READ_KEY) && m.get(6..8) == Some(&[key, 0]))?;
    if r.len() < 10 || r[8] != 0 { rejected("unsupported setting") } else { Ok(r[9]) }
}

pub(super) fn set_key(io: &Io, to: u8, key: u8, value: u8) -> Result<()> {
    request(io, to, WRITE_KEY, &[key, 0, value], 1, |m| is(m, RESPONSE, WRITE_KEY) && m.get(6..8) == Some(&[key, 0])).map(drop)
}

fn parameter(io: &Io, p: u8) -> Result<u8> {
    let r = request(io, HEADSET, READ_PARAMETER, &[p, 0], 3, |m| is(m, RESPONSE, READ_PARAMETER) && m.get(7..9) == Some(&[p, 0]))?;
    if r.len() < 10 || r[6] != 0 { rejected("unsupported setting") } else { Ok(r[9]) }
}

fn set_parameter(io: &Io, p: u8, value: &[u8]) -> Result<()> {
    let r = request(io, HEADSET, WRITE_PARAMETER, &[&[p, 0], value].concat(), 1, |m| is(m, RESPONSE, WRITE_PARAMETER) && m.get(7..9) == Some(&[p, 0]))?;
    if r[6] != 0 { rejected("unsupported setting") } else { Ok(()) }
}

fn is(m: &[u8], kind: u8, command: [u8; 2]) -> bool {
    m.len() >= 6 && m[1] == kind && m[4..6] == command
}

/// Responses do not arrive on their own: the input report must be requested until it carries them.
pub(super) fn request(io: &Io, to: u8, command: [u8; 2], args: &[u8], attempts: u8, accept: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
    let len = (2 + args.len()) as u8;
    let message = [&[6, 4 + len, to, 5, REQUEST, len, 0], &command[..], args].concat();
    for _ in 0..attempts {
        io.send(&message, 62)?;
        let mut stream = Vec::new();
        for _ in 0..25 {
            io.main.pause(50);
            let mut b = [0; 62];
            b[0] = 7;
            let n = io.main.input(&mut b)?;
            stream.extend(b[..n].get(3..3 + b[1] as usize).unwrap_or_default());
            while let Some(m) = take(&mut stream) {
                if accept(&m) {
                    return Ok(m);
                }
            }
        }
    }
    Err(Error::Offline)
}

/// Takes the first complete message: 05, type, length and body.
fn take(stream: &mut Vec<u8>) -> Option<Vec<u8>> {
    loop {
        let start = stream.iter().position(|b| *b == 5).unwrap_or(stream.len());
        stream.drain(..start);
        let size = 4 + u16::from_le_bytes([*stream.get(2)?, *stream.get(3)?]) as usize;
        if size > 1024 {
            stream.remove(0);
        } else if stream.len() < size {
            return None;
        } else {
            return Some(stream.drain(..size).collect());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    fn report(message: &[u8]) -> Vec<u8> {
        padded(&[&[7, message.len() as u8, 0x80], message].concat(), 62)
    }

    fn value(command: [u8; 2], id: u8, v: u8) -> Vec<u8> {
        let [a, b] = command;
        report(&if command == READ_KEY { [5, RESPONSE, 6, 0, a, b, id, 0, 0, v] } else { [5, RESPONSE, 6, 0, a, b, 0, id, 0, v] })
    }

    #[test]
    fn reading() {
        let replies = [
            report(&[5, RESPONSE, 3, 0, 0xd6, 0x0c, 0]),
            // Split across two reports.
            report(&[5, RESULT, 5, 0, 0xd6]),
            report(&[0x0c, 0, 0, 90]),
            value(READ_KEY, MUTE, 0xff),
            value(READ_PARAMETER, MIX, 5),
            value(READ_KEY, SIDETONE_MAX, 15),
            value(READ_PARAMETER, SIDETONE_ON, 1),
            value(READ_KEY, SIDETONE, 12),
            value(READ_KEY, PRESET, 3),
            value(READ_KEY, NOISE, 2),
        ];
        let f = Fake::default();
        f.0.borrow_mut().replies = replies.clone().into();
        writable(&read(&f.io(), true).unwrap(), |id, i| write(&Fake::default().io(), id, i));
        f.sent();
        f.0.borrow_mut().replies = replies.into();
        assert_eq!(alone(&f, |io| read(io, false), |io| Ok(vec![battery(level(io, HEADSET))?])), (8, 1));
        let s = read_all(&f, |io| read(io, false));
        let want = [("battery", json!("90 %")), ("mic_state", json!("Active")), ("chatmix", json!("Game 50 %, chat 100 %")), ("sidetone", json!(12)), ("eq_preset", json!(2)), ("mic_noise", json!(2))];
        for (id, v) in want {
            assert_eq!(text(&s, id), v, "{id}");
        }
        let sent = f.sent();
        assert_eq!(sent[0], (vec![6, 7, 0x80, 5, 0x5a, 3, 0, 0xd6, 0x0c], 62));
        assert_eq!(sent[1], (vec![6, 8, 0x80, 5, 0x5a, 4, 0, 1, 9, 0x22], 62));
        assert_eq!(sent[2], (vec![6, 8, 0x80, 5, 0x5a, 4, 0, 0x83, 0x2c, 0x0b], 62));
        assert_eq!(read(&Fake::default().io(), false).unwrap_err(), Error::Offline);
    }

    #[test]
    fn writing() {
        let key = |k| report(&[5, RESPONSE, 5, 0, 0, 9, k, 0, 0]);
        let parameter = |p| report(&[5, RESPONSE, 5, 0, 0x82, 0x2c, 0, p, 0]);
        let f = Fake::new([&value(READ_PARAMETER, SIDETONE_ON, 0), &parameter(SIDETONE_ON), &key(SIDETONE)]);
        write(&f.io(), "sidetone", &n(20)).unwrap();
        let sent = f.sent();
        assert_eq!(sent[1].0, [6, 9, 0x80, 5, 0x5a, 5, 0, 0x82, 0x2c, 7, 0, 1]);
        assert_eq!(sent[2].0, [6, 9, 0x80, 5, 0x5a, 5, 0, 0, 9, 0x2c, 0, 20]);
        let f = Fake::new([&parameter(IDLE), &key(LIMITER), &key(PRESET)]);
        write(&f.io(), "idle", &n(360)).unwrap();
        write(&f.io(), "limiter", &n(1)).unwrap();
        write(&f.io(), "eq_preset", &n(9)).unwrap();
        let sent = f.sent();
        assert_eq!(sent[0].0, [6, 16, 0x80, 5, 0x5a, 12, 0, 0x82, 0x2c, 1, 0, 1, 0, 0x60, 0x54, 1, 0, 0x60, 0x54]);
        assert_eq!(sent[1].0[9..], [0x28, 0, 0x88]);
        assert_eq!(sent[2].0[9..], [0, 0, 10]);
        let refused = report(&[5, RESPONSE, 5, 0, 0x82, 0x2c, 1, IDLE, 0]);
        assert!(matches!(write(&Fake::new([&refused]).io(), "idle", &n(5)), Err(Error::Rejected(_))));
    }
}
