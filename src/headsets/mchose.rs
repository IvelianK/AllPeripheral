// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2026 Brayan Spagnol
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! MCHOSE headsets and the charging dock of the V9 Turbo+.

use super::{others::effects, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// Whether its lights are known.
    Plain { lights: bool },
    Turbo,
    /// V9 Pro 2 and R9.
    Framed,
    Dock,
}
use Variant::*;

const MODES: [&str; 3] = ["Game 1", "Game 2", "Music"];
/// Code and minutes.
const TURBO_IDLE: [(u8, u16); 3] = [(1, 15), (4, 30), (0, 45)];
const BANDS: [u16; 10] = [20, 60, 100, 250, 500, 1000, 2000, 4000, 8000, 20000];
const PALETTE: [[u8; 3]; 7] = [[0xfe, 3, 3], [0xff, 0xa0, 3], [0xfe, 0xf6, 5], [3, 0xff, 4], [4, 0x66, 0xd9], [4, 0xc1, 0xff], [0xfd, 0x3b, 0xe8]];
/// Effect and its number.
const DOCK: [(&str, &str, u8, bool, u8); 5] = [("static", "Static", 1, false, 0), ("breathing", "Breathing", 1, true, 1), ("starlight", "Starlight", 1, true, 2), ("spectrum", "Color cycle", 0, true, 3), ("wave", "Tide", 0, false, 4)];

const REQUEST: u8 = 1;
const SET: u8 = 2;
const NOTIFY: u8 = 4;

fn ask(io: &Io, data: &[u8]) -> Result<Vec<u8>> {
    io.ask(&[&[0x55], data].concat(), 64, 4, |r| r.len() > 1 && r[..2] == [0x55, data[0]])
}

fn send(io: &Io, data: &[u8]) -> Result<()> {
    io.send(&[&[0x55], data].concat(), 64)
}

/// Body of a frame, if it is a valid one of that kind. Its check is optional.
fn body(r: &[u8], kind: u8, cmd: u8) -> Option<&[u8]> {
    let [0x55, 0xaa, 1, checked, len, 0, k, c, ..] = *r else { return None };
    let end = 7 + len as usize;
    if len == 0 || (k, c) != (kind, cmd) || r.len() <= end || checked == 1 && r[3..end].iter().fold(0, |a, b| a ^ b) != r[end] {
        return None;
    }
    Some(&r[8..end])
}

fn frame(kind: u8, cmd: u8, data: &[u8]) -> Vec<u8> {
    [&[0xaa, 1, 0, data.len() as u8 + 1, 0, kind, cmd], data].concat()
}

/// Sends an order and waits for the answer of that kind, which repeats the first bytes of the order.
fn framed(io: &Io, kind: u8, reply: u8, cmd: u8, data: &[u8], min: usize) -> Result<Vec<u8>> {
    let r = io.ask(&[&[0x55], &frame(kind, cmd, data)[..]].concat(), 64, 0, |r| body(r, reply, cmd).is_some_and(|b| b.starts_with(data)))?;
    let b = body(&r, reply, cmd).unwrap_or_default();
    if b.len() < min { rejected("incomplete response") } else { Ok(b.to_vec()) }
}

fn get(io: &Io, cmd: u8, data: &[u8], min: usize) -> Result<Vec<u8>> {
    framed(io, REQUEST, REQUEST, cmd, data, min)
}

fn gains(io: &Io, mode: u8) -> Result<Vec<f64>> {
    let b = get(io, 4, &[mode, 0xfd], 3)?;
    // Some answers have one byte more before the gains.
    let at = if b.len() >= 24 { 4 } else { 3 };
    if b[2] != 10 || b.len() < at + 20 {
        return rejected("unknown bands");
    }
    Ok(b[at..at + 20].chunks(2).map(|g| i16::from_be_bytes([g[0], g[1]]) as f64 / 10.0).collect())
}

fn prompt() -> Setting {
    unread("prompts", SOUND, "Prompt volume", Kind::Range { min: 1.0, max: 16.0, step: 1.0, unit: "" }, "")
}

/// What the device says, if the setting offers it.
fn known(s: Setting, v: impl Into<Value>) -> Setting {
    let v = v.into();
    if check(&s.kind, &v).is_ok() { with(s, v) } else { s }
}

fn dock(io: &Io) -> Result<Vec<u8>> {
    let r = io.ask(&[0, 0xaa, 7], 64, 36, |r| r.starts_with(&[0xaa, 7]))?;
    if r[5] < 14 || r[7] > 4 || r[9] > 4 || r[10] > 4 { rejected("the settings block does not have the expected format") } else { Ok(r[6..].to_vec()) }
}

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    let mut s = Vec::new();
    match v {
        Plain { .. } | Turbo => {
            let r = io.ask(&[0x55, 0x65, 1], 64, 4, |r| r.len() >= 4 && r[..2] == [0x55, 0x65] && matches!(r[3], 2..=4 | 0x1a))?;
            if r[3] == 0x1a {
                return Err(Error::Offline);
            }
            s.push(battery(Ok((Some(r[2] as u32), r[3] == 3)))?);
            s.push(known(choice("eq_preset", SOUND, "Equalizer", &MODES), ask(io, &[0x11])?[2]));
        }
        Framed => {
            let b = get(io, 0x0b, &[], 2)?;
            if b[0] == 0 {
                return Err(Error::Offline);
            }
            s.push(battery(Ok((Some(b[1] as u32 & 0x7f), b[1] & 0x80 != 0)))?);
            let mode = get(io, 0x0c, &[], 1)?[0];
            s.push(known(choice("eq_preset", SOUND, "Equalizer", &["Preset 1", "Preset 2", "Preset 3"]), mode));
            if mode < 3 {
                let labels = BANDS.iter().map(|f| format!("{f} Hz")).collect();
                let g = optional(gains(io, mode).map(|g| json!(g)))?;
                s.push(Setting { help: "Changes apply to the active preset.", ..with(eq(labels, 12), g) });
            }
            s.push(known(idle_choice(&[0, 15, 30, 45]), get(io, 0x0e, &[], 2).map(|b| u16::from_be_bytes([b[0], b[1]]))?));
            s.push(known(prompt(), get(io, 0x0d, &[], 1)?[0]));
        }
        Dock => {
            let r = dock(io)?;
            let options: Vec<_> = [("off", "Off", 0, false)].into_iter().chain(DOCK.map(|(v, l, c, s, _)| (v, l, c, s))).collect();
            let name = if r[0] != 1 { "off" } else { DOCK.iter().find(|e| e.4 == r[1]).map_or("off", |e| e.0) };
            let color = hex(&[r[6], r[7], r[8]]);
            let speed = [3, 3, 2, 1, 1][r[3] as usize];
            s.push(with(effects(&options), json!({"effect": name, "colors": [color], "speed": speed})));
            s.push(with(unread("brightness", LIGHT, "Brightness", Kind::Range { min: 1.0, max: 5.0, step: 1.0, unit: "" }, ""), r[4] + 1));
        }
    }
    if v == Turbo {
        let code = ask(io, &[0x22, 2])?[3];
        let minutes = TURBO_IDLE.iter().find(|i| i.0 == code).map_or(Value::Null, |i| json!(i.1));
        s.push(with(idle_choice(&TURBO_IDLE.map(|i| i.1)), minutes));
        s.push(known(prompt(), ask(io, &[0x22, 4])?[3]));
    }
    if v == (Plain { lights: true }) {
        s.push(effects(&[("off", "Off", 0, false), ("static", "Static", 1, false), ("spectrum", "Color cycle", 0, true), ("breathing", "Breathing", 1, true), ("rhythm", "Music rhythm", 1, false)]));
    }
    Ok(s)
}

/// From one color to another, both included.
fn fade(a: [u8; 3], b: [u8; 3], steps: i32) -> impl Iterator<Item = [u8; 3]> {
    (0..steps).map(move |i| [0, 1, 2].map(|c| (a[c] as f64 + (i * (b[c] as i32 - a[c] as i32)) as f64 / (steps - 1) as f64).round() as u8))
}

fn lights(io: &Io, i: &Input) -> Result<()> {
    let black = [0; 3];
    let pace = [0, 100, 60, 10][i.speed.min(3) as usize];
    let (mode, count, pace, table): (u8, u8, u8, Vec<[u8; 3]>) = match i.effect {
        "off" => (0, 1, 0, vec![black; 128]),
        "static" => (0, 1, 0, vec![i.color, black, black, black, [255, 0, 0], black, black, black]),
        "spectrum" => (1, 126, pace, (0..7).flat_map(|c| fade(PALETTE[c], PALETTE[(c + 1) % 7], 18)).collect()),
        "breathing" => (2, 128, pace, fade(i.color, black, 128).collect()),
        _ => (3, 128, 0, fade(i.color, black, 128).collect()),
    };
    io.send(&[0xff, 2], 16)?;
    io.send(&[0xff, 3, mode, count, 0, pace, 0], 16)?;
    for (at, colors) in table.chunks(4).enumerate() {
        io.send(&[&[0xff, 4, 4 * at as u8, 0], colors.as_flattened()].concat(), 16)?;
    }
    io.send(&[0xff, 5], 16)?;
    io.send(&[0xff, 1], 16)
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match (v, id) {
        (Plain { .. } | Turbo, "eq_preset") => send(io, &[0x21, 1, n]),
        (Plain { .. }, "effect") => lights(io, i),
        (Turbo, "idle") => match TURBO_IDLE.iter().find(|t| t.1 == i.n) {
            Some(t) => send(io, &[0x22, 0, t.0]),
            None => invalid("unknown option"),
        },
        (Turbo, "prompts") => send(io, &[0x22, 3, n]),
        (Framed, "eq_preset") => send(io, &frame(SET, 1, &[n])),
        (Framed, "eq") => {
            let mode = get(io, 0x0c, &[], 1)?[0];
            if mode > 2 {
                return rejected("unknown preset");
            }
            let gains = i.bands.iter().flat_map(|g| ((g * 10.0).round() as i16).to_be_bytes());
            send(io, &frame(SET, 0x12, &[mode, 10].into_iter().chain(gains).collect::<Vec<_>>()))
        }
        (Framed, "idle") => framed(io, SET, NOTIFY, 0x1a, &i.n.to_be_bytes(), 2).map(drop),
        (Framed, "prompts") => send(io, &frame(SET, 0x21, &[n])),
        (Dock, _) => {
            let r = dock(io)?;
            let mut p = [r[0], r[1], 5, r[3], r[4], 0, r[6], r[7], r[8], (r[29] == 1) as u8];
            match (id, i.effect) {
                ("brightness", _) => p[4] = n - 1,
                (_, "off") => p[0] = 0,
                (_, name) => {
                    let Some(e) = DOCK.iter().find(|e| e.0 == name) else { return invalid("unknown effect") };
                    (p[0], p[1]) = (1, e.4);
                    // The program of the maker does not let the last one change its speed.
                    match e.4 {
                        4 => p[3] = 1,
                        _ if e.3 => p[3] = [0, 4, 2, 0][i.speed.min(3) as usize],
                        _ => {}
                    }
                    if e.2 > 0 {
                        p[6..9].copy_from_slice(&i.color);
                    }
                }
            }
            io.send(&[&[0, 0xaa, 0x27, 0, 0, 0, 10], &p[..]].concat(), 64)
        }
        _ => invalid("unknown setting"),
    }
}

#[cfg(test)]
mod tests {
    use super::{fake::*, *};

    #[test]
    fn plain() {
        let f = Fake::new([&[0x55, 0x65, 9, 7], &[0x55, 0x65, 70, 3], &[0x55, 0x11, 2, 0]]);
        let v = Plain { lights: true };
        let s = read(&f.io(), v).unwrap();
        assert_eq!((text(&s, "battery"), text(&s, "eq_preset")), (json!("70 %, charging"), json!(2)));
        assert_eq!(f.sent(), [(vec![0x55, 0x65, 1], 64), (vec![0x55, 0x11], 64)]);
        writable(&s, |id, i| write(&Fake::default().io(), v, id, i));
        assert_eq!(read(&Fake::new([&[0x55, 0x65, 0, 0x1a]]).io(), v).unwrap_err(), Error::Offline);
        write(&f.io(), v, "eq_preset", &n(1)).unwrap();
        assert_eq!(f.sent(), [(vec![0x55, 0x21, 1, 1], 64)]);
        let light = |effect, speed| Input { effect, color: [255, 128, 1], speed, ..Default::default() };
        write(&f.io(), v, "effect", &light("static", 0)).unwrap();
        let sent: Vec<_> = f.sent().into_iter().map(|(b, len)| (b, len == 16)).collect();
        assert_eq!(sent, [vec![0xff, 2], vec![0xff, 3, 0, 1], vec![0xff, 4, 0, 0, 255, 128, 1], vec![0xff, 4, 4, 0, 255], vec![0xff, 5], vec![0xff, 1]].map(|b| (b, true)));
        write(&f.io(), v, "effect", &light("spectrum", 3)).unwrap();
        let sent = f.sent();
        assert_eq!((sent.len(), &sent[1].0[..], &sent[2].0[4..10]), (36, &[0xff, 3, 1, 126, 0, 10][..], &[0xfe, 3, 3, 0xfe, 0x0c, 3][..]));
        write(&f.io(), v, "effect", &light("breathing", 1)).unwrap();
        let sent = f.sent();
        assert_eq!((sent.len(), &sent[1].0[..], &sent[33].0[..]), (36, &[0xff, 3, 2, 128, 0, 100][..], &[0xff, 4, 124, 0, 6, 3, 0, 4, 2, 0, 2, 1][..]));
    }

    #[test]
    fn turbo() {
        let f = Fake::new([&[0x55, 0x65, 70, 2], &[0x55, 0x11, 0, 0], &[0x55, 0x22, 2, 4], &[0x55, 0x22, 4, 16]]);
        let s = read(&f.io(), Turbo).unwrap();
        assert_eq!((text(&s, "idle"), text(&s, "prompts")), (json!(30), json!(16)));
        writable(&s, |id, i| write(&Fake::default().io(), Turbo, id, i));
        f.sent();
        write(&f.io(), Turbo, "idle", &n(45)).unwrap();
        write(&f.io(), Turbo, "idle", &n(15)).unwrap();
        write(&f.io(), Turbo, "prompts", &n(3)).unwrap();
        assert_eq!(f.sent().into_iter().map(|b| b.0).collect::<Vec<_>>(), [vec![0x55, 0x22], vec![0x55, 0x22, 0, 1], vec![0x55, 0x22, 3, 3]]);
    }

    fn says(kind: u8, cmd: u8, data: &[u8]) -> Vec<u8> {
        padded(&[&[0x55], &frame(kind, cmd, data)[..]].concat(), 64)
    }

    #[test]
    fn framed_headsets() {
        let mut g = vec![1, 0xfd, 10, 0];
        (0..10).for_each(|i| g.extend((i * 10 - 45i16).to_be_bytes()));
        let mut checked = says(1, 0x0b, &[1, 0x80 | 55]);
        checked[3] = 1;
        checked[10] = 1 ^ 3 ^ 1 ^ 0x0b ^ 1 ^ (0x80 | 55);
        let replies = [&says(NOTIFY, 1, &[0])[..], &checked, &says(1, 0x0c, &[1]), &says(1, 4, &g), &says(1, 0x0e, &[0, 30]), &says(1, 0x0d, &[7])];
        let f = Fake::new(replies);
        let s = read(&f.io(), Framed).unwrap();
        assert_eq!((text(&s, "battery"), text(&s, "eq_preset"), text(&s, "idle"), text(&s, "prompts")), (json!("55 %, charging"), json!(1), json!(30), json!(7)));
        assert_eq!(text(&s, "eq").as_array().unwrap()[..2], [json!(-4.5), json!(-3.5)]);
        assert_eq!(f.sent()[2].0, [0x55, 0xaa, 1, 0, 3, 0, 1, 4, 1, 0xfd]);
        // A wrong check is another device's noise.
        checked[10] ^= 1;
        assert_eq!(read(&Fake::new([&checked]).io(), Framed).unwrap_err(), Error::Offline);
        assert_eq!(read(&Fake::new([&says(1, 0x0b, &[0, 0])]).io(), Framed).unwrap_err(), Error::Offline);
        let f = Fake::new([&says(1, 0x0c, &[2])]);
        writable(&s, |id, i| write(&Fake::new([&says(1, 0x0c, &[2])]).io(), Framed, id, i));
        write(&f.io(), Framed, "eq", &Input { bands: vec![-12.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 12.0], ..Default::default() }).unwrap();
        let sent = f.sent().pop().unwrap().0;
        assert_eq!((&sent[..14], &sent[28..]), (&[0x55, 0xaa, 1, 0, 23, 0, 2, 0x12, 2, 10, 0xff, 0x88, 0, 5][..], &[0, 120][..]));
        // The change is only good if it is confirmed.
        write(&Fake::new([&says(NOTIFY, 0x1a, &[0, 45])]).io(), Framed, "idle", &n(45)).unwrap();
        assert!(write(&Fake::new([&says(NOTIFY, 0x1a, &[0, 15])]).io(), Framed, "idle", &n(45)).is_err());
    }

    #[test]
    fn charging_dock() {
        let mut r = padded(&[0xaa, 7, 0, 0, 0, 30, 1, 1, 5, 4, 2, 0, 1, 2, 3], 63);
        r[35] = 1;
        let f = Fake::new([&r]);
        let s = read(&f.io(), Dock).unwrap();
        assert_eq!((text(&s, "effect"), text(&s, "brightness")), (json!({"effect": "breathing", "colors": ["#010203"], "speed": 1}), json!(3)));
        writable(&s, |id, i| write(&Fake::new([&r]).io(), Dock, id, i));
        f.sent();
        for (id, i, want) in [
            ("brightness", n(5), [1, 1, 5, 4, 4, 0, 1, 2, 3, 1]),
            ("effect", Input { effect: "off", ..Default::default() }, [0, 1, 5, 4, 2, 0, 1, 2, 3, 1]),
            ("effect", Input { effect: "starlight", color: [9, 8, 7], speed: 3, ..Default::default() }, [1, 2, 5, 0, 2, 0, 9, 8, 7, 1]),
            ("effect", Input { effect: "wave", ..Default::default() }, [1, 4, 5, 1, 2, 0, 1, 2, 3, 1]),
        ] {
            let f = Fake::new([&r]);
            write(&f.io(), Dock, id, &i).unwrap();
            assert_eq!(f.sent()[1], ([&[0, 0xaa, 0x27, 0, 0, 0, 10][..], &want].concat(), 64), "{id}");
        }
        r[7] = 5;
        assert!(read(&Fake::new([&r]).io(), Dock).is_err());
    }
}
