// SPDX-FileCopyrightText: 2026 S0LT4U
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Fractal Design Scape, by cable or through its receiver, which answers for the headset.
//!
//! The headset does not work out its filters: it has to be sent their coefficients at each sample rate.
use super::*;
use std::f64::consts::PI;

const HEADSET: u8 = 0xf1;
const RECEIVER: u8 = 0x11;
const STATE: u8 = 0x21;
const EQ: u8 = 0xa7;
/// Bytes of each of the five filters of a slot: on, type, frequency, gain and Q.
const BAND: usize = 12;
/// Code and frequency of each one. The maker works out those of 44.1 kHz at 44.
const RATES: [(u8, f64); 3] = [(1, 44000.0), (2, 48000.0), (4, 96000.0)];

struct State {
    muted: bool,
    slot: u8,
    light: u8,
    battery: u8,
    /// Its volume, if it is on.
    sidetone: Option<u8>,
    quiet: bool,
}

fn state(io: &Io, dongle: bool) -> Result<State> {
    if dongle && ask(io, &[RECEIVER, STATE], 5)?[4] != 1 {
        return Err(Error::Offline);
    }
    let r = ask(io, &[HEADSET, STATE], 21)?;
    Ok(State { muted: r[5] == 0, slot: r[6], light: r[7], battery: r[15], sidetone: (r[16] == 1).then_some(r[17]), quiet: r[20] == 1 })
}

pub fn read(io: &Io, dongle: bool) -> Result<Vec<Setting>> {
    let now = state(io, dongle)?;
    let level = if now.battery <= 100 { Ok((Some(now.battery as u32), false)) } else { rejected("battery level out of range") };
    let slots = (1..4).map(|n| opt(n, format!("Preset {n}"))).collect();
    let mut s = vec![
        battery(level)?,
        mic_state(now.muted),
        known(unread("eq_preset", SOUND, "Preset", Kind::Choice { options: slots }, ""), now.slot),
        with(toggle("mic_noise", MIC, "Microphone noise reduction"), now.quiet),
        with(toggle("light", LIGHT, "Lights"), now.light != 0),
    ];
    // Between off and the first step there is nothing.
    if let Some(v) = now.sidetone.filter(|v| *v == 0 || (55..=100).contains(v) && v % 5 == 0) {
        s.push(with(sidetone(10), v.saturating_sub(50) / 5));
    }
    if (1..4).contains(&now.slot) {
        let bands = bands(&slot(io, now.slot)?);
        if !bands.is_empty() && bands.iter().all(|b| b.kind < 3) {
            let labels = bands.iter().map(|b| format!("{} Hz", b.freq)).collect();
            s.push(known(eq(labels, 12), bands.iter().map(Band::shown).collect::<Vec<_>>()));
        }
    }
    Ok(s)
}

pub fn write(io: &Io, dongle: bool, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let now = state(io, dongle)?;
    match id {
        // The only one it does not answer.
        "eq_preset" => io.send(&[2, EQ, 7, n], 64)?,
        "mic_noise" => ask(io, &[HEADSET, 0x36, n], 4).map(drop)?,
        "light" => ask(io, &[0xa4, 4, n], 4).map(drop)?,
        "sidetone" => return tone(io, now.sidetone.ok_or(Error::Offline)?, n),
        "eq" => return curve(io, now.slot, &i.bands),
        _ => return invalid("unknown setting"),
    }
    io.main.pause(50);
    let new = state(io, dongle)?;
    let same = match id {
        "eq_preset" => new.slot == n,
        "mic_noise" => new.quiet == (n == 1),
        _ => new.light == n,
    };
    if same { Ok(()) } else { rejected("the headset does not confirm the change") }
}

/// It can only be raised or lowered, 50 at a time at most.
fn tone(io: &Io, now: u8, n: u8) -> Result<()> {
    let target = if n == 0 { 0 } else { 50 + 5 * n };
    let mut now = now;
    for _ in 0..4 {
        if now == target {
            return Ok(());
        }
        let (way, steps) = if n == 0 { (3, 50) } else if target > now { (2, target - now) } else { (3, now - target) };
        now = ask(io, &[HEADSET, 0x34, way, steps.min(50)], 6)?[5];
    }
    if now == target { Ok(()) } else { rejected("the headset does not confirm the change") }
}

struct Band {
    at: usize,
    kind: u8,
    freq: u16,
    gain: f32,
    q: f32,
}

impl Band {
    fn shown(&self) -> f64 {
        (self.gain as f64 * 10.0).round() / 10.0
    }
}

/// The five filters as they are kept.
fn slot(io: &Io, n: u8) -> Result<Vec<u8>> {
    Ok(ask(io, &[EQ, 4, n, 0], 64)?[4..64].to_vec())
}

/// The filters or the name of a slot, to be written back. The answer does not say which of the two it is: a late one would be stored in
/// the place of the other.
fn sure(io: &Io, n: u8, part: u8) -> Result<Vec<u8>> {
    let read = || ask(io, &[EQ, 4, n, part], 64);
    let r = read()?;
    if read()? == r { Ok(r) } else { rejected("response to another command") }
}

fn bands(slot: &[u8]) -> Vec<Band> {
    let f = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let all = slot.chunks(BAND).enumerate().filter(|(_, b)| b[0] != 0);
    let all = all.map(|(at, b)| Band { at, kind: b[1], freq: u16::from_le_bytes([b[2], b[3]]), gain: f(&b[4..]), q: f(&b[8..]) });
    // A flat slot has one out of what can be heard.
    all.filter(|b| (1..=20000).contains(&b.freq) && b.gain.is_finite() && b.q.is_finite() && b.q > 0.0).collect()
}

fn curve(io: &Io, n: u8, gains: &[f64]) -> Result<()> {
    if !(1..4).contains(&n) {
        return rejected("unknown response");
    }
    let mut raw = sure(io, n, 0)?[4..64].to_vec();
    let mut all = bands(&raw);
    if all.len() != gains.len() || all.iter().any(|b| b.kind > 2) {
        return rejected("the device changed profile meanwhile");
    }
    let r = sure(io, n, 1)?;
    // Name of what the slot has, which is written with it.
    let Some(name) = r.get(4..5 + r[4] as usize).filter(|n| n.len() < 56) else { return rejected("unknown response") };
    for (b, g) in all.iter_mut().zip(gains) {
        if (b.shown() - g).abs() > 1e-6 {
            b.gain = *g as f32;
            raw[b.at * BAND + 4..][..4].copy_from_slice(&b.gain.to_le_bytes());
        }
    }
    ask(io, &[&[EQ, 1, n << 4 | 7], &raw[..]].concat(), 4)?;
    for b in &all {
        for (code, rate) in RATES {
            ask(io, &[&[EQ, 2, n, code, b.at as u8], &filter(b, rate)[..]].concat(), 4)?;
        }
    }
    // Saves it.
    ask(io, &[&[EQ, 3, n, 2, 0, 0, 0, 0], name].concat(), 4)?;
    if slot(io, n)? == raw { Ok(()) } else { rejected("the headset does not confirm the change") }
}

/// Coefficients of a peak or a shelf (Audio EQ Cookbook).
fn filter(b: &Band, rate: f64) -> Vec<u8> {
    let w = 2.0 * PI * b.freq as f64 / rate;
    let (cos, x, a) = (w.cos(), w.sin() / (2.0 * b.q as f64), 10f64.powf(b.gain as f64 / 40.0));
    let (n, d) = if b.kind == 0 {
        ([1.0 + x * a, -2.0 * cos, 1.0 - x * a], [1.0 + x / a, -2.0 * cos, 1.0 - x / a])
    } else {
        let s = if b.kind == 1 { 1.0 } else { -1.0 };
        let (k, x, up, down) = (s * cos, 2.0 * a.sqrt() * x, a + 1.0, a - 1.0);
        ([a * (up - down * k + x), 2.0 * a * s * (down - up * k), a * (up - down * k - x)], [up + down * k + x, -2.0 * s * (down + up * k), up + down * k - x])
    };
    [n[0], n[1], n[2], d[1], d[2]].iter().flat_map(|c| ((c / d[0]) as f32).to_le_bytes()).collect()
}

/// The response with the report number, which has to be at least `min` long.
fn ask(io: &Io, data: &[u8], min: usize) -> Result<Vec<u8>> {
    let r = io.ask(&[&[2], data].concat(), 64, min, |r| r[0] == 2 && r[1..3] == data[..2])?;
    // The slots of the equalizer answer with their number instead.
    if data[..2] != [EQ, 4] && r[3] != 0 { rejected("the headset does not accept the change") } else { Ok(r) }
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    fn state(slot: u8, light: u8, tone: u8, quiet: u8) -> Vec<u8> {
        // Captured by the source, with what each test needs.
        padded(&[2, 0xf1, 0x21, 0, 1, 1, slot, light, 0, 0, 0, 0, 0, 0, 1, 0x45, 1, tone, 0, 1, quiet, 1], 64)
    }

    /// Everyday, one of the presets of the maker.
    fn everyday(kind: u8) -> Vec<u8> {
        let band = |k: u8, f: u16, g: f32, q: f32| [&[1, k][..], &f.to_le_bytes(), &g.to_le_bytes(), &q.to_le_bytes()].concat();
        let off = [&[0, 0, 32, 0, 0, 0, 0, 0][..], &0.5f32.to_le_bytes()].concat();
        [&[2, EQ, 4, 0x17][..], &band(kind, 100, -1.0, 0.7), &band(0, 3500, -2.0, 2.0), &band(0, 6000, -2.0, 3.0), &off, &off].concat()
    }

    /// Keeps what it is told, as its source says. The coefficients of the filters cannot be read.
    #[derive(Clone)]
    struct Memory(std::rc::Rc<RefCell<Kept>>);
    struct Kept {
        state: Vec<u8>,
        slots: [Vec<u8>; 3],
        names: [Vec<u8>; 3],
        out: std::collections::VecDeque<Vec<u8>>,
        /// The answer that comes twice, counting.
        twice: Option<usize>,
    }

    impl Port for Memory {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (64, 2));
            let mut r = vec![2, d[1], d[2], 0];
            match (d[1], d[2]) {
                (RECEIVER, STATE) => r.push(1),
                (HEADSET, STATE) => r = s.state.clone(),
                (HEADSET, 0x36) => s.state[20] = d[3],
                (0xa4, 4) => s.state[7] = d[3],
                (HEADSET, 0x34) => {
                    let now = s.state[17];
                    // Between off and the first step there is nothing.
                    s.state[17] = match d[3] {
                        2 => now.max(50).saturating_add(d[4]).min(100),
                        _ if now.saturating_sub(d[4]) <= 50 => 0,
                        _ => now - d[4],
                    };
                    r.extend([1, s.state[17]]);
                }
                (EQ, 7) => {
                    s.state[6] = d[3];
                    return Ok(());
                }
                (EQ, 4) => {
                    let n = d[3] as usize - 1;
                    r[3] = d[3] << 4 | 7;
                    r.extend(if d[4] == 0 { &s.slots[n] } else { &s.names[n] });
                }
                (EQ, 1) => s.slots[(d[3] >> 4) as usize - 1] = d[4..64].to_vec(),
                (EQ, 2) => assert!((1..4).contains(&d[3]) && d[5] < 5),
                (EQ, 3) => s.names[d[3] as usize - 1] = d[9..].to_vec(),
                _ => unreachable!(),
            }
            r.resize(64, 0);
            let twice = s.twice == Some(0);
            s.twice = s.twice.and_then(|n| n.checked_sub(1));
            if twice {
                s.out.push_back(r.clone());
            }
            s.out.push_back(r);
            Ok(())
        }
        /// What comes a second time arrives after the way was cleared.
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms > 5 { self.0.borrow_mut().out.pop_front() } else { None }.unwrap_or_default();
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

    fn memory() -> (Memory, Io) {
        let slot = everyday(1)[4..].to_vec();
        let name = padded(b"\x08Everyday", 55);
        let m = Memory(std::rc::Rc::new(RefCell::new(Kept { state: state(1, 1, 60, 0), slots: [slot.clone(), slot.clone(), slot], names: [name.clone(), name.clone(), name], out: Default::default(), twice: None })));
        (m.clone(), Io::new(Box::new(m), None))
    }

    #[test]
    fn everything_comes_back() {
        for model in models::MODELS.iter().filter(|m| matches!(m.proto, Proto::Scape { .. })) {
            crate::fuzz::contract(&mut Headset::new(model, memory().1), &[]);
        }
        // An answer that comes twice passes for the next one: neither the name nor the filters are stored in the place of the other.
        for twice in 0..8 {
            let (m, io) = memory();
            m.0.borrow_mut().twice = Some(twice);
            let _ = write(&io, false, "eq", &gains(vec![-3.0, -2.0, -2.0]));
            let (s, own) = (m.0.borrow(), memory().0);
            assert_eq!((&s.names, &s.slots[1..]), (&own.0.borrow().names, &own.0.borrow().slots[1..]), "{twice}");
            let bands = bands(&s.slots[0]);
            assert!(bands.len() == 3 && bands[1..].iter().all(|b| b.gain == -2.0) && [-1.0, -3.0].contains(&bands[0].gain), "{twice}");
        }
    }

    #[test]
    fn settings() {
        let f = Fake::default();
        f.0.borrow_mut().replies = [vec![2, 0x11, 0x21, 0, 1], state(1, 0, 60, 0), everyday(1)].into();
        let s = read(&f.io(), true).unwrap();
        assert_eq!((text(&s, "battery"), text(&s, "mic_state"), text(&s, "eq_preset")), (json!("69 %"), json!("Active"), json!(1)));
        assert_eq!((text(&s, "sidetone"), text(&s, "light"), text(&s, "mic_noise"), text(&s, "eq")), (json!(2), json!(false), json!(false), json!([-1.0, -2.0, -2.0])));
        assert_eq!(f.sent(), [(vec![2, 0x11, 0x21], 64), (vec![2, 0xf1, 0x21], 64), (vec![2, 0xa7, 4, 1], 64)]);
        // A filter whose coefficients are not known is not offered.
        f.0.borrow_mut().replies = [state(1, 0, 30, 0), everyday(3)].into();
        assert!(read(&f.io(), false).unwrap().iter().all(|s| !["eq", "sidetone"].contains(&s.id)));
        f.0.borrow_mut().replies = [vec![2, 0x11, 0x21, 0, 0]].into();
        assert_eq!(read(&f.io(), true).err(), Some(Error::Offline));
    }

    #[test]
    fn changes() {
        let f = Fake::default();
        let put = |replies: Vec<Vec<u8>>, id, i: &Input| {
            f.0.borrow_mut().replies = replies.into();
            f.sent();
            let r = write(&f.io(), false, id, i);
            (r, f.sent().into_iter().skip(1).map(|s| s.0).collect::<Vec<_>>())
        };
        let (r, sent) = put(vec![state(1, 1, 0, 1), vec![2, 0xa4, 4, 0], state(1, 0, 0, 1)], "light", &n(0));
        assert_eq!((r, &sent[0]), (Ok(()), &vec![2, 0xa4, 4]));
        let (r, sent) = put(vec![state(1, 1, 0, 0), vec![2, 0xf1, 0x36, 0], state(1, 1, 0, 1)], "mic_noise", &n(1));
        assert_eq!((r, &sent[0]), (Ok(()), &vec![2, 0xf1, 0x36, 1]));
        let (r, sent) = put(vec![state(1, 1, 0, 0), state(1, 1, 0, 1)], "eq_preset", &n(3));
        assert!(matches!(r, Err(Error::Rejected(_))));
        assert_eq!(sent[0], [2, 0xa7, 7, 3]);
        let tone = |v| vec![2, 0xf1, 0x34, 0, 1, v];
        let (r, sent) = put(vec![state(1, 1, 0, 0), tone(50), tone(55)], "sidetone", &n(1));
        assert_eq!((r, sent), (Ok(()), vec![vec![2, 0xf1, 0x34, 2, 50], vec![2, 0xf1, 0x34, 2, 5]]));
        let (r, sent) = put(vec![state(1, 1, 100, 0), tone(50), tone(0)], "sidetone", &n(0));
        assert_eq!((r, sent), (Ok(()), vec![vec![2, 0xf1, 0x34, 3, 50]; 2]));
        let (r, _) = put(vec![state(1, 1, 100, 0), vec![2, 0xf1, 0x34, 1, 0, 0]], "sidetone", &n(0));
        assert!(matches!(r, Err(Error::Rejected(_))));
    }

    #[test]
    fn equalizer() {
        let f = Fake::default();
        let mut after = everyday(1);
        after[8..12].copy_from_slice(&(-3f32).to_le_bytes());
        let name = padded(b"\x02\xa7\x04\x17\x08Everyday", 64);
        let mut replies = vec![state(1, 0, 60, 0), everyday(1), everyday(1), name.clone(), name, vec![2, 0xa7, 1, 0]];
        replies.extend(vec![vec![2, 0xa7, 2, 0]; 9]);
        replies.extend([vec![2, 0xa7, 3, 0, 3], after.clone()]);
        f.0.borrow_mut().replies = replies.into();
        write(&f.io(), false, "eq", &gains(vec![-3.0, -2.0, -2.0])).unwrap();
        let sent = f.sent();
        assert_eq!((sent.len(), &sent[5].0[..4], &padded(&sent[5].0, 64)[4..]), (17, &[2, 0xa7, 1, 0x17][..], &after[4..]));
        let hex = |s: &[u8]| s.iter().map(|b| format!("{b:02x}")).collect::<String>();
        // Worked out apart with the formulas of the source.
        assert_eq!(hex(&sent[6].0), "02a702010100".to_owned() + "8c8c7f3f9628fdbfc0cf7a3f7127fdbf975e7a3f");
        assert_eq!(hex(&sent[10].0), "02a702010201".to_owned() + "52307a3f2142ccbf234d4d3f2142ccbf757d473f");
        assert_eq!(sent[15].0, b"\x02\xa7\x03\x01\x02\0\0\0\0\x08Everyday");
        // The slot has other bands by now.
        f.0.borrow_mut().replies = [state(1, 0, 60, 0), everyday(1), everyday(1)].into();
        assert!(matches!(write(&f.io(), false, "eq", &gains(vec![1.0])), Err(Error::Rejected(_))));
    }
}
