// SPDX-FileCopyrightText: 2026 Mysterion0713
// SPDX-FileCopyrightText: 2026 richard523
// SPDX-FileCopyrightText: 2026 Ronll
// SPDX-FileCopyrightText: 2026 The swarm2linux contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Turtle Beach. The chip is the one in the Audeze Maxwell and takes the same messages.
//! Stealth 600 Gen 2 per Turtle-Audio-Hub, Stealth 700 Gen 3 per tb-heal and Stealth Pro II per stealthbar and swarm2linux (all MIT).
use super::{audeze::{HEADSET, key, level, request, set_key}, *};

#[derive(Clone, Copy)]
pub enum Variant {
    Stealth600 { wired: bool },
    /// Only tells the state of the headset, as text.
    Stealth700,
    /// Settings with a number of their own, in JSON.
    StealthPro2,
}
use Variant::*;

const PRESET: u8 = 0;
const PROMPTS: u8 = 0x20;
const SIDETONE: u8 = 0x21;

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    let wired = match v {
        Stealth600 { wired } => wired,
        Stealth700 => return Ok(vec![battery(status(io))?]),
        StealthPro2 => return pro2(io),
    };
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
    let wired = match v {
        Stealth600 { wired } => wired,
        Stealth700 => return invalid("unknown setting"),
        StealthPro2 => return set_pro2(io, id, i),
    };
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

/// The command that carries the JSON messages.
const RECORDS: [u8; 2] = [0x02, 0x99];
/// Records with settings, the headset itself first.
const SETTINGS: &str = "GSI Mic SAF Enc Btn AQG AQM";
const IDLE: [u16; 5] = [0, 5, 10, 20, 30];
/// Jobs of the left wheel. The second is left out: a computer gets a single sound, with nothing to mix.
const JOBS: [u8; 4] = [1, 3, 4, 5];
/// Tenths of a decibel, 0x10 apart.
const GAME: u16 = 0x1220;
const VOICE: u16 = 0x1320;

fn preset(id: &'static str, group: &'static str, label: &str, own: [&str; 4]) -> Setting {
    let custom = (1..=5).map(|n| opt(15 + n, format!("Custom {n}")));
    let options = own.iter().zip(1..).map(|(l, n)| opt(n, *l)).chain(custom).collect();
    unread(id, group, label, Kind::Choice { options }, "")
}

fn tones(id: &'static str, group: &'static str, label: &str, hz: [u16; 10]) -> Setting {
    let labels = hz.iter().map(|f| format!("{f} Hz")).collect();
    unread(id, group, label, Kind::Bands { labels, min: -9, max: 9 }, "In steps of 0.5 dB. Changing it leaves the preset, which keeps its own.")
}

/// Asks the headset, which does not answer if the two numbers in the middle are those of a recent request.
fn message(io: &Io, op: u8, body: &[u8], accept: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros();
    let args = [&[0x48, op, (now >> 8) as u8, now as u8, 1, 0, 0, 0, 0, 0, 0, 0], body].concat();
    request(io, 0, RECORDS, &args, 1, |m| m.get(1) == Some(&0x5b) && m.get(4..6) == Some(&RECORDS[..]) && accept(m))
}

/// The header can hold a brace too.
fn json_in(m: &[u8]) -> Option<Value> {
    let starts = m.iter().enumerate().filter(|(_, b)| **b == b'{');
    starts.filter_map(|(at, _)| serde_json::Deserializer::from_slice(&m[at..]).into_iter::<Value>().next()?.ok()).find(|v| v["KVP"].is_object())
}

fn record(io: &Io, name: &str) -> Result<Value> {
    let body = [b"\x61\0S", name.as_bytes()].concat();
    let ask = || message(io, 1, &body, |m| json_in(m).is_some_and(|v| v["OR"] == name));
    // The base loses a response now and then.
    let m = ask().or_else(|e| if e == Error::Offline { ask() } else { Err(e) })?;
    Ok(json_in(&m).unwrap_or_default()["KVP"].take())
}

fn store(io: &Io, key: u16, value: i32) -> Result<()> {
    let body = [b"\xb7set_kvp\xff", format!(r#"{{"0x{key:x}":"{value}"}}"#).as_bytes()].concat();
    let m = message(io, 3, &body, |m| m.len() > 7 && m[6] == 0x68 && matches!(m[7], 0x43 | 0x80))?;
    if m[7] == 0x43 { Ok(()) } else { rejected("the headset does not accept the change") }
}

fn number_at(r: &Value, key: u16) -> Option<i32> {
    r[format!("{key:x}")].as_str()?.trim().parse().ok()
}

fn tenths(r: &Value, first: u16) -> Option<Vec<i32>> {
    (0..10).map(|i| number_at(r, first + i * 0x10).filter(|t| (-90..=90).contains(t))).collect()
}

fn pro2(io: &Io) -> Result<Vec<Setting>> {
    // Changes made on the headset wait here until someone asks.
    for _ in 0..64 {
        if piece(io)?.is_empty() {
            break;
        }
    }
    let mut all = Vec::new();
    for name in SETTINGS.split(' ') {
        all.push(record(io, name)?);
    }
    let [general, mic, sound, wheels, buttons, game, voice] = &all[..] else { return Err(Error::Offline) };
    let number = |s, r, key| known(s, json!(number_at(r, key)));
    let switch = |s, r, key| known(s, json!(number_at(r, key).and_then(|n| match n { 0 => Some(false), 1 => Some(true), _ => None })));
    let place = |s, i: Option<usize>| known(s, json!(i));
    let bands = |s, r, first| known(s, json!(tenths(r, first).map(|t| t.iter().map(|n| *n as f64 / 10.0).collect::<Vec<_>>())));
    // The arm mutes its own microphone; without it, a button mutes the ones inside.
    let muted = number_at(mic, if number_at(mic, 0x640) == Some(2) { 0x650 } else { 0x600 });
    let mut s = vec![battery(Ok((number_at(general, 0x240).filter(|l| (0..=100).contains(l)).map(|l| l as u32), number_at(general, 0x250) == Some(1))))?];
    if let Some(m @ 0..=1) = muted {
        s.push(mic_state(m == 1));
    }
    s.extend([
        number(preset("eq_preset", SOUND, "Equalizer", ["Signature Sound", "Bass Boost", "Bass and treble", "Vocal Boost"]), game, 0x1210),
        bands(tones("eq", SOUND, "Custom equalizer", [32, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]), game, GAME),
        Setting { help: "Choosing an equalizer preset turns it off.", ..switch(toggle("hearing", SOUND, "Superhuman Hearing"), sound, 0x720) },
        place(choice("hearing_mode", SOUND, "Superhuman Hearing: mode", &["Classic", "Footsteps", "Gunshots"]), number_at(sound, 0x730).and_then(|n| n.try_into().ok())),
        number(range("hearing_level", SOUND, "Superhuman Hearing: level", 100), sound, 0x740),
        switch(toggle("anc", SOUND, "Noise cancellation"), sound, 0x750),
        Setting { help: "At 0 the sound around you comes in; at 100 it is canceled the most.", ..number(range("anc_level", SOUND, "Noise cancellation level", 100), sound, 0x760) },
        number(sidetone(100), mic, 0x620),
        number(range("prompts", SOUND, "Prompt volume", 100), general, 0x2d0),
        switch(toggle("mic_gate", super::MIC, "Noise gate"), sound, 0x700),
        number(range("mic_gate_level", super::MIC, "Noise gate level", 100), sound, 0x710),
        switch(toggle("mic_ai", super::MIC, "AI noise reduction"), mic, 0x630),
        number(preset("mic_preset", super::MIC, "Microphone equalizer", ["Signature Sound", "Full sound", "Clear voice", "Smooth"]), voice, 0x1310),
        bands(tones("mic_eq", super::MIC, "Microphone custom equalizer", [100, 160, 250, 400, 630, 1000, 1600, 2500, 4000, 6300]), voice, VOICE),
        place(choice("buttons_wheel", "Buttons", "Left wheel", &["Sidetone", "Bass", "Treble", "Noise gate"]), number_at(wheels, 0xa20).and_then(|n| JOBS.iter().position(|j| *j as i32 == n))),
        number(choice("buttons_mode", "Buttons", "Button of the left earcup", &["Noise cancellation", "Next equalizer preset", "Noise gate"]), buttons, 0xb20),
        known(idle_choice(&IDLE), json!(number_at(general, 0x280).and_then(|n| IDLE.get(usize::try_from(n).ok()?)))),
        switch(toggle("wake_motion", POWER, "Wake up when moved"), general, 0x2e0),
    ]);
    Ok(s)
}

fn set_pro2(io: &Io, id: &str, i: &Input) -> Result<()> {
    let n = i.n as i32;
    let bands = |name, first: u16| {
        let now = tenths(&record(io, name)?, first).ok_or(Error::Rejected("unknown equalizer".into()))?;
        for ((k, now), db) in (first..).step_by(0x10).zip(now).zip(&i.bands) {
            // Some presets hold values between two steps.
            let new = (db * 10.0).round() as i32;
            if new != now {
                store(io, k, (new as f64 / 5.0).round() as i32 * 5)?;
            }
        }
        Ok(())
    };
    let key = match id {
        "eq" => return bands("AQG", GAME),
        "mic_eq" => return bands("AQM", VOICE),
        "buttons_wheel" => return store(io, 0xa20, *JOBS.get(i.n as usize).ok_or(Error::Invalid("unknown option".into()))? as i32),
        "idle" => return store(io, 0x280, IDLE.iter().position(|m| *m == i.n).ok_or(Error::Invalid("unknown option".into()))? as i32),
        // After a restart it can be on while it says off, and then only turning it on first turns it off.
        "mic_ai" if n == 0 => return store(io, 0x630, 1).and_then(|()| store(io, 0x630, 0)),
        "mic_ai" => 0x630,
        "eq_preset" => 0x1210,
        "mic_preset" => 0x1310,
        "hearing" => 0x720,
        "hearing_mode" => 0x730,
        "hearing_level" => 0x740,
        "anc" => 0x750,
        "anc_level" => 0x760,
        "sidetone" => 0x620,
        "prompts" => 0x2d0,
        "mic_gate" => 0x700,
        "mic_gate_level" => 0x710,
        "buttons_mode" => 0xb20,
        "wake_motion" => 0x2e0,
        _ => return invalid("unknown setting"),
    };
    store(io, key, n)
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
    fn everything_comes_back() {
        use std::collections::BTreeMap;
        for m in models::MODELS.iter() {
            let sim: Box<dyn Port> = match m.proto {
                Proto::Turtle(Stealth600 { .. }) => crate::fuzz::Kept::new(BTreeMap::from([(SIDETONE, 31), (PROMPTS, 7), (PRESET, 4)]), |all: &mut BTreeMap<u8, u8>, d| match d[7..9] {
                    [1, 9] => vec![report(&[5, 0x5b, 6, 0, 1, 9, d[9], 0, 0, all[&d[9]]])],
                    [0, 9] => {
                        // Preset 0 hangs the headset.
                        assert!(d[9] != PRESET || d[11] > 0);
                        all.insert(d[9], d[11]);
                        vec![report(&[5, 0x5b, 5, 0, 0, 9, d[9], 0, 0])]
                    }
                    _ => vec![report(&[5, 0x5d, 5, 0, 0xd6, 0x0c, 0, 0, 80])],
                }),
                Proto::Turtle(StealthPro2) => {
                    let bands = |first: u16| (first..).step_by(0x10).take(10).map(|k| (format!("{k:x}"), "35".to_string())).collect::<Vec<_>>();
                    let own = |v: &[(&str, &str)]| v.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
                    let all = [
                        ("GSI", own(&[("240", "65"), ("250", "0"), ("280", "4"), ("2d0", "78"), ("2e0", "0")])), ("Mic", own(&[("600", "0"), ("620", "70"), ("630", "0"), ("640", "1"), ("650", "1")])),
                        ("SAF", own(&[("700", "0"), ("710", "100"), ("720", "1"), ("730", "1"), ("740", "60"), ("750", "1"), ("760", "100")])), ("Enc", own(&[("a20", "3")])), ("Btn", own(&[("b20", "1")])),
                        ("AQG", [own(&[("1210", "2")]), bands(GAME)].concat()), ("AQM", [own(&[("1310", "2")]), bands(VOICE)].concat()),
                    ];
                    crate::fuzz::Kept::new(all, |all, d| {
                        let body = &d[21..d[1] as usize + 3];
                        if d[10] == 1 {
                            let name = std::str::from_utf8(&body[3..]).unwrap();
                            let r = &all.iter().find(|r| r.0 == name).unwrap().1;
                            return answer(name, &r.iter().map(|(k, v)| (&k[..], &v[..])).collect::<Vec<_>>());
                        }
                        let new: BTreeMap<String, String> = serde_json::from_slice(&body[9..]).unwrap();
                        for (k, v) in new {
                            all.iter_mut().flat_map(|r| &mut r.1).find(|r| k[2..] == r.0).unwrap().1 = v;
                        }
                        vec![done(0x43)]
                    })
                }
                _ => continue,
            };
            crate::fuzz::contract(&mut Headset::new(m, Io::new(sim, None)), &[]);
        }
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

    /// A response as the headset sends it, in as many reports as it takes.
    fn answer(name: &str, values: &[(&str, &str)]) -> Vec<Vec<u8>> {
        let kvp: serde_json::Map<_, _> = values.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        let body = json!({ "OR": name, "KVP": kvp }).to_string();
        // The brace in the header made every response unreadable in stealthbar once.
        let head = [0x02, 0x99, 0x68, 0x45, 0x5a, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0x61, 7, 0x62, 0x32, 0x7b, 0x21, 1, 0xff];
        let len = (head.len() + body.len()) as u16;
        [&[5, 0x5b], &len.to_le_bytes()[..], &head, body.as_bytes()].concat().chunks(59).map(report).collect()
    }

    fn done(op: u8) -> Vec<u8> {
        report(&[5, 0x5b, 14, 0, 0x02, 0x99, 0x68, op, 0x5a, 0, 1, 0, 0, 0, 0, 0, 0, 0])
    }

    fn with_replies(replies: Vec<Vec<u8>>) -> Fake {
        let f = Fake::default();
        f.0.borrow_mut().replies = replies.into();
        f
    }

    #[test]
    fn stealth_pro_2() {
        let bands = |first: u16, v: [&'static str; 10]| (first..).step_by(0x10).map(|k| format!("{k:x}")).zip(v).collect::<Vec<_>>();
        let eq = |name, preset: (&'static str, &'static str), bands: &[(String, &'static str)]| {
            answer(name, &[&[preset][..], &bands.iter().map(|(k, v)| (k.as_str(), *v)).collect::<Vec<_>>()].concat())
        };
        let game = eq("AQG", ("1210", "2"), &bands(GAME, ["50", "50", "35", "0", "0", "0", "0", "0", "0", "0"]));
        let voice = eq("AQM", ("1310", "2"), &bands(VOICE, ["-30", "50", "50", "30", "0", "-11", "0", "0", "0", "0"]));
        let mut replies = vec![report(&[5, 0x5d, 3, 0, 0xb1, 0x2c, 0]), vec![]];
        replies.extend(answer("GSI", &[("240", "65"), ("250", "0"), ("280", "4"), ("2d0", "78"), ("2e0", "0")]));
        replies.extend(answer("Mic", &[("600", "0"), ("620", "70"), ("630", "0"), ("640", "1"), ("650", "1")]));
        replies.extend(answer("SAF", &[("700", "0"), ("710", "100"), ("720", "1"), ("730", "1"), ("740", "60"), ("750", "1"), ("760", "100")]));
        replies.extend(answer("Enc", &[("a20", "3")]));
        replies.extend(answer("Btn", &[("b20", "1")]));
        replies.extend(game.clone());
        replies.extend(voice);
        let f = with_replies(replies);
        let s = read(&f.io(), StealthPro2).unwrap();
        let want = [
            ("battery", json!("65 %")), ("mic_state", json!("Active")), ("eq_preset", json!(2)), ("eq", json!([5.0, 5.0, 3.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])),
            ("hearing", json!(true)), ("hearing_mode", json!(1)), ("hearing_level", json!(60)), ("anc", json!(true)), ("anc_level", json!(100)), ("sidetone", json!(70)),
            ("prompts", json!(78)), ("mic_gate", json!(false)), ("mic_gate_level", json!(100)), ("mic_ai", json!(false)), ("mic_preset", json!(2)),
            ("buttons_wheel", json!(1)), ("buttons_mode", json!(1)), ("idle", json!(30)), ("wake_motion", json!(false)),
        ];
        for (id, v) in want {
            assert_eq!(text(&s, id), v, "{id}");
        }
        assert_eq!(text(&s, "mic_eq")[5], json!(-1.1));
        let sent = f.sent();
        assert_eq!(sent[0].0[..9], [6, 0x18, 0, 5, 0x5a, 0x14, 0, 0x02, 0x99]);
        assert_eq!((&sent[0].0[9..11], &sent[0].0[13..]), (&[0x48, 1][..], &b"\x01\0\0\0\0\0\0\0\x61\0SGSI"[..]));

        let writes = |id, i: Input, replies: Vec<Vec<u8>>| {
            let f = with_replies(replies);
            let r = write(&f.io(), StealthPro2, id, &i);
            // The clock in the header can be a brace.
            let text = |m: &[u8]| m.windows(2).position(|b| b == b"{\"").map(|at| String::from_utf8_lossy(&m[at..]).into_owned());
            (r, f.sent().iter().filter_map(|m| text(&m.0)).collect::<Vec<_>>())
        };
        assert_eq!(writes("buttons_wheel", n(3), vec![done(0x43)]), (Ok(()), vec![r#"{"0xa20":"5"}"#.into()]));
        assert_eq!(writes("idle", n(20), vec![done(0x43)]), (Ok(()), vec![r#"{"0x280":"3"}"#.into()]));
        assert_eq!(writes("mic_ai", n(0), vec![done(0x43), done(0x43)]).1, [r#"{"0x630":"1"}"#, r#"{"0x630":"0"}"#]);
        // An empty slot.
        assert!(matches!(writes("eq_preset", n(17), vec![done(0x80)]).0, Err(Error::Rejected(_))));
        // Only what changes.
        let bands = Input { bands: vec![5.0, 5.0, 3.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -2.4], ..Input::default() };
        assert_eq!(writes("eq", bands, [game, vec![done(0x43)]].concat()), (Ok(()), vec![r#"{"0x12b0":"-25"}"#.into()]));
        assert_eq!(read(&Fake::default().io(), StealthPro2).unwrap_err(), Error::Offline);
        // A short report is not an answer.
        assert_eq!(writes("idle", n(20), vec![vec![7, 2, 0x80, 5, 0x5b], done(0x43)]).0, Ok(()));
    }
}
