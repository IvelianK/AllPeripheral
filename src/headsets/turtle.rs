// SPDX-FileCopyrightText: 2026 Mysterion0713
// SPDX-FileCopyrightText: 2026 richard523
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Turtle Beach. The chip is the one in the Audeze Maxwell and takes the same messages.
//! Stealth 600 Gen 2 per Turtle-Audio-Hub and Stealth 700 Gen 3 per tb-heal (both MIT).
use super::{audeze::{HEADSET, key, level, set_key}, *};

#[derive(Clone, Copy)]
pub enum Variant {
    Stealth600 { wired: bool },
    /// Only tells the state of the headset, as text.
    Stealth700,
}
use Variant::*;

const PRESET: u8 = 0;
const PROMPTS: u8 = 0x20;
const SIDETONE: u8 = 0x21;

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    let Stealth600 { wired } = v else { return Ok(vec![battery(status(io))?]) };
    let to = if wired { 0 } else { HEADSET };
    let known = |k, min: u8, max: u8| optional(key(io, to, k).and_then(|n| if (min..=max).contains(&n) { Ok(json!(n - min)) } else { rejected("unknown value") }));
    Ok(vec![
        battery(level(io, to))?,
        with(sidetone(31), known(SIDETONE, 0, 31)?),
        with(range("prompts", SOUND, "Prompt volume", 15), known(PROMPTS, 0, 15)?),
        with(choice("eq_preset", SOUND, "Equalizer", &["Signature Sound", "Bass Boost", "Bass and treble", "Vocal Boost"]), known(PRESET, 1, 4)?),
    ])
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let Stealth600 { wired } = v else { return invalid("unknown setting") };
    let to = if wired { 0 } else { HEADSET };
    match id {
        "sidetone" => set_key(io, to, SIDETONE, i.n as u8),
        "prompts" => set_key(io, to, PROMPTS, i.n as u8),
        "eq_preset" => set_key(io, to, PRESET, i.n as u8 + 1),
        _ => invalid("unknown setting"),
    }
}

/// Each request hands over the next piece of what is waiting.
fn piece(io: &Io) -> Result<Vec<u8>> {
    let mut b = [0; 62];
    b[0] = 7;
    let n = io.main.input(&mut b)?;
    Ok(if b[0] == 7 { b[..n].get(3..3 + b[1] as usize).unwrap_or_default().to_vec() } else { vec![] })
}

/// A CoAP query for "GSI", answered with JSON: 230 connected, 240 level and 250 charging.
fn status(io: &Io) -> Result<Battery> {
    let empty = || (0..5).try_for_each(|_| piece(io).map(drop));
    empty()?;
    // Turns the CoAP client of the receiver on.
    io.send(&[6, 6, 0, 5, 0x5a, 2, 0, 0x42, 0x99], 62)?;
    io.main.pause(100);
    empty()?;
    io.send(&[6, 14, 0, 5, 0x5a, 10, 0, 0x02, 0x99, 0x40, 1, 0, 1, 0xb3, b'G', b'S', b'I'], 62)?;
    let mut text = Vec::new();
    for _ in 0..30 {
        io.main.pause(10);
        text.extend(piece(io)?);
        let Some(at) = text.iter().position(|b| *b == b'{') else { continue };
        let Some(Ok(v)) = serde_json::Deserializer::from_slice(&text[at..]).into_iter::<Value>().next() else { continue };
        let v = &v["KVP"];
        if v["230"] != "1" {
            return Err(Error::Offline);
        }
        return match v["240"].as_str().and_then(|l| l.parse().ok()) {
            Some(l @ 0..=100) => Ok((Some(l), v["250"] == "1")),
            _ => rejected("unknown battery level"),
        };
    }
    Err(Error::Offline)
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    fn report(message: &[u8]) -> Vec<u8> {
        padded(&[&[7, message.len() as u8, 0x80], message].concat(), 62)
    }

    #[test]
    fn stealth_600() {
        let v = Stealth600 { wired: false };
        let value = |k, n| report(&[5, 0x5b, 6, 0, 1, 9, k, 0, 0, n]);
        let f = Fake::new([&report(&[5, 0x5d, 5, 0, 0xd6, 0x0c, 0, 0, 80]), &value(SIDETONE, 31), &value(PROMPTS, 7), &value(PRESET, 4)]);
        assert_eq!(alone(&f, |io| read(io, v), |io| Ok(vec![battery(level(io, HEADSET))?])), (4, 1));
        let s = read_all(&f, |io| read(io, v));
        writable(&s, |id, i| write(&Fake::default().io(), v, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "sidetone"), text(&s, "prompts"), text(&s, "eq_preset")), (json!("80 %"), json!(31), json!(7), json!(3)));
        assert_eq!(f.sent()[1], (vec![6, 8, 0x80, 5, 0x5a, 4, 0, 1, 9, 0x21], 62));
        let done = |k| report(&[5, 0x5b, 5, 0, 0, 9, k, 0, 0]);
        let f = Fake::new([&done(PRESET), &done(SIDETONE)]);
        // Preset 0 hangs the headset.
        write(&f.io(), v, "eq_preset", &n(0)).unwrap();
        write(&f.io(), Stealth600 { wired: true }, "sidetone", &n(5)).unwrap();
        let sent = f.sent();
        assert_eq!(sent[0].0, [6, 9, 0x80, 5, 0x5a, 5, 0, 0, 9, 0, 0, 1]);
        assert_eq!(sent[1].0, [6, 9, 0, 5, 0x5a, 5, 0, 0, 9, 0x21, 0, 5]);
    }

    #[test]
    fn stealth_700() {
        let ask = |body: &str| {
            let f = Fake::default();
            let mut replies = vec![vec![]; 10];
            replies.push(report(&[5, 0x5d, 9, 0, 0x02, 0x99]));
            replies.extend(body.as_bytes().chunks(20).map(report));
            f.0.borrow_mut().replies = replies.into();
            let r = read(&f.io(), Stealth700).map(|s| text(&s, "battery"));
            (r, f.sent())
        };
        let (r, sent) = ask(r#"{"KVP":{"220":"Stealth 700 {G3}","230":"1","240":"90","250":"1"}}"#);
        assert_eq!(r, Ok(json!("90 %, charging")));
        assert_eq!(sent[0], (vec![6, 6, 0, 5, 0x5a, 2, 0, 0x42, 0x99], 62));
        assert_eq!(sent[1].0[13..], *b"\xb3GSI");
        assert_eq!(ask(r#"{"KVP":{"230":"0","240":"90"}}"#).0, Err(Error::Offline));
        assert_eq!(ask("").0, Err(Error::Offline));
    }
}
