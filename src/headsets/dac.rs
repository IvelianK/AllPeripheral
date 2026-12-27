// SPDX-FileCopyrightText: 2024 Jerome O'Flaherty
// SPDX-FileCopyrightText: 2026 Bukutsu
// SPDX-FileCopyrightText: 2026 Chronosaur
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND Apache-2.0
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! USB adapters and cables for wired headphones, with a parametric equalizer in their memory.

use super::*;
use std::f64::consts::PI;

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// Number of bands and gain limits in dB.
    Walkplay(Chip, u8, i8, i8),
    DawnPro2,
    Fiio(Fiio),
}
use Variant::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Chip {
    /// It calculates each filter from its frequency, gain and Q.
    Plain,
    /// It plays the filter coefficients it is sent.
    Coefficients,
    BlackPearl,
    Keyx,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Fiio {
    Ka15,
    K13,
    RetroNano,
}

const FREQ: [&str; 10] = ["eq_freq_1", "eq_freq_2", "eq_freq_3", "eq_freq_4", "eq_freq_5", "eq_freq_6", "eq_freq_7", "eq_freq_8", "eq_freq_9", "eq_freq_10"];
const Q: [&str; 10] = ["eq_q_1", "eq_q_2", "eq_q_3", "eq_q_4", "eq_q_5", "eq_q_6", "eq_q_7", "eq_q_8", "eq_q_9", "eq_q_10"];
const TYPE: [&str; 10] = ["eq_type_1", "eq_type_2", "eq_type_3", "eq_type_4", "eq_type_5", "eq_type_6", "eq_type_7", "eq_type_8", "eq_type_9", "eq_type_10"];
const TYPES: [&str; 3] = ["Peak", "Low shelf", "High shelf"];
const VOICES: [(u8, &str); 10] = [(0, "Jazz"), (1, "Pop"), (2, "Rock"), (3, "Dance"), (4, "R&B"), (5, "Classic"), (6, "Hip-hop"), (8, "Retro"), (9, "sDamp-1"), (10, "sDamp-2")];

#[derive(Clone, Debug)]
struct Band {
    freq: u16,
    gain: f64,
    q: f64,
    /// Position in `TYPES`; none if it is a filter not offered here, which is left as it is.
    kind: Option<usize>,
    /// As it travels.
    raw: Vec<u8>,
    changed: bool,
}

struct State {
    bands: Vec<Band>,
    /// In dB.
    preamp: f64,
    /// Preset in use, or second gain of the Dawn Pro 2.
    extra: [u8; 2],
}

impl Variant {
    /// Gain in dB and Q in hundredths.
    fn limits(self) -> (i8, i8, u16, u16) {
        match self {
            Walkplay(_, _, min, max) => (min, max, 10, 1000),
            DawnPro2 => (-18, 12, 10, 1000),
            Fiio(Fiio::K13) => (-24, 12, 10, 1000),
            Fiio(Fiio::Ka15) => (-12, 12, 10, 1000),
            Fiio(Fiio::RetroNano) => (-12, 12, 25, 800),
        }
    }

    fn preamp(self) -> (f64, f64, f64) {
        match self {
            Walkplay(Chip::Keyx, ..) => (-30.0, 0.0, 2.0),
            Fiio(_) => (-12.0, 12.0, 1.0),
            _ => (-30.0, 0.0, 1.0),
        }
    }

    /// Number of each type offered.
    fn types(self) -> &'static [u8] {
        match self {
            // Its high shelf is a low one upside down plus a preamp.
            Walkplay(Chip::Coefficients, ..) => &[2, 1],
            Fiio(_) => &[0, 1, 2],
            _ => &[2, 1, 3],
        }
    }
}

impl Fiio {
    /// Length of its reports, pause after each command and after saving.
    fn pace(self) -> (usize, u64, u64) {
        match self {
            Fiio::Ka15 => (64, 100, 2000),
            Fiio::K13 => (33, 300, 800),
            Fiio::RetroNano => (66, 150, 800),
        }
    }

    fn users(self) -> std::ops::RangeInclusive<u8> {
        match self {
            Fiio::Ka15 => 7..=9,
            Fiio::K13 => 160..=169,
            Fiio::RetroNano => 160..=162,
        }
    }

    fn presets(self) -> Vec<(u8, String)> {
        let (voices, off) = match self {
            Fiio::Ka15 => (7, 10),
            Fiio::K13 => (8, 240),
            Fiio::RetroNano => (10, 11),
        };
        let own = self.users().zip(1..).map(|(n, i)| (n, format!("User {i}")));
        own.chain(VOICES[..voices].iter().map(|(n, l)| (*n, l.to_string()))).chain([(off, "Off".into())]).collect()
    }
}

/// Coefficients of the filter (Audio EQ Cookbook), as signed 2.30 numbers.
fn biquad(kind: usize, freq: u16, gain: f64, q: f64, chip: bool) -> Result<[u8; 20]> {
    let w = 2.0 * PI * freq as f64 / if chip { 93750.0 } else { 96000.0 };
    let (sin, cos, a) = (w.sin(), w.cos(), 10f64.powf(gain / 40.0));
    let slope = (a + 1.0 / a) * (1.0 / q - 1.0) + 2.0;
    let (b, d) = if kind == 0 {
        let x = sin / (2.0 * q);
        ([1.0 + x * a, -2.0 * cos, 1.0 - x * a], [1.0 + x / a, -2.0 * cos, 1.0 - x / a])
    } else {
        let k = if kind == 1 { cos } else { -cos };
        let s = if kind == 1 { 1.0 } else { -1.0 };
        let x = a.sqrt() * sin * slope.max(0.0).sqrt();
        let (up, down) = (a + 1.0, a - 1.0);
        ([a * (up - down * k + x), 2.0 * a * s * (down - up * k), a * (up - down * k - x)], [up + down * k + x, -2.0 * s * (down + up * k), up + down * k - x])
    };
    let mut out = [0; 20];
    for (o, c) in out.as_chunks_mut::<4>().0.iter_mut().zip([b[0], b[1], b[2], -d[1], -d[2]]) {
        let n = (c / d[0] * (1u32 << 30) as f64).round();
        // The others ignore them, and their own makers let them wrap.
        if chip && (n.abs() > i32::MAX as f64 || (kind != 0 && slope < 0.0)) {
            return invalid("too much gain or Q at that frequency for this device");
        }
        *o = (n as i64 as i32).to_le_bytes();
    }
    Ok(out)
}

impl Band {
    /// From what follows the 8 bytes of the header.
    fn wide(v: Variant, r: &[u8]) -> Self {
        let n = |i| u16::from_le_bytes([r[i], r[i + 1]]);
        let raw = r.to_vec();
        if [0, 0xffff].contains(&n(20)) || [0, 0xffff].contains(&n(22)) || [0, 0xff].contains(&r[26]) {
            return Band { freq: 1000, gain: 0.0, q: 1.0, kind: Some(0), raw, changed: true };
        }
        Band { freq: n(20), gain: n(24) as i16 as f64 / 256.0, q: n(22) as f64 / 256.0, kind: v.types().iter().position(|t| *t == r[26]), raw, changed: false }
    }

    fn fiio(v: Variant, r: &[u8]) -> Self {
        let n = |i| u16::from_be_bytes([r[i], r[i + 1]]);
        Band { freq: n(2), gain: n(0) as i16 as f64 / 10.0, q: n(4) as f64 / 100.0, kind: v.types().iter().position(|t| *t == r[6]), raw: r.to_vec(), changed: false }
    }

    fn encode(&mut self, v: Variant) -> Result<()> {
        let (true, Some(kind)) = (self.changed, self.kind) else { return Ok(()) };
        let code = v.types()[kind];
        if let Fiio(_) = v {
            let tenths = self.gain * 10.0;
            if (tenths - tenths.round()).abs() > 1e-6 {
                return invalid("expected a multiple of 0.1");
            }
            self.raw = [(tenths.round() as i16).to_be_bytes(), self.freq.to_be_bytes(), ((self.q * 100.0).round() as u16).to_be_bytes()].concat();
            self.raw.push(code);
        } else {
            self.raw[..20].copy_from_slice(&biquad(kind, self.freq, self.gain, self.q, matches!(v, Walkplay(Chip::Coefficients, ..)))?);
            self.raw[20..22].copy_from_slice(&self.freq.to_le_bytes());
            self.raw[22..24].copy_from_slice(&((self.q * 256.0).round() as u16).to_le_bytes());
            self.raw[24..26].copy_from_slice(&((self.gain * 256.0).round() as i16).to_le_bytes());
            self.raw[26] = code;
        }
        Ok(())
    }

    fn shown(&self) -> f64 {
        (self.gain * 1000.0).round() / 1000.0
    }
}

fn wide(io: &Io, cmd: u8, len: u8, n: u8, min: usize) -> Result<Vec<u8>> {
    io.ask(&[0x4b, 0x80, cmd, len, 0, n], 64, min, |r| r[..3] == [0x4b, 0x80, cmd] && (cmd != 9 || r[5] == n))
}

fn fiio(io: &Io, f: Fiio, cmd: u8, n: Option<u8>, len: u8) -> Result<Vec<u8>> {
    let ask = match n {
        Some(n) => vec![7, 0xbb, 0x0b, 0, 0, cmd, 1, n, 0, 0xee],
        None => vec![7, 0xbb, 0x0b, 0, 0, cmd, 0, 0, 0xee],
    };
    let r = io.ask(&ask, f.pace().0, 7 + len as usize, |r| r[..3] == [7, 0xbb, 0x0b] && r[5..7] == [cmd, len] && n.is_none_or(|n| r[7] == n))?;
    Ok(r[7..].to_vec())
}

fn state(io: &Io, v: Variant) -> Result<State> {
    let word = |r: &[u8]| i16::from_le_bytes([r[4], r[5]]) as f64 / 256.0;
    match v {
        Walkplay(chip, n, ..) => {
            let bands = (0..n).map(|i| Ok(Band::wide(v, &wide(io, 9, 0, i, 37)?[8..37]))).collect::<Result<_>>()?;
            let preamp = wide(io, 3, 0, 0, 6)?[5] as i8 as f64;
            Ok(State { bands, preamp: if chip == Chip::Keyx { preamp * 2.0 } else { preamp }, extra: [0; 2] })
        }
        DawnPro2 => {
            if ![7, 9].contains(&wide(io, 0x0f, 0, 0, 5)?[4]) {
                return rejected("choose its custom equalizer in the maker's app first");
            }
            let bands = (0..8).map(|i| Ok(Band::wide(v, &wide(io, 9, 0x18, i, 37)?[8..37]))).collect::<Result<_>>()?;
            let preamp = word(&wide(io, 0x23, 0, 0, 6)?);
            let gain = wide(io, 3, 0, 0, 6)?;
            Ok(State { bands, preamp, extra: [gain[4], gain[5]] })
        }
        Fiio(f) => {
            let slot = fiio(io, f, 0x16, None, 1)?[0];
            let mut s = State { bands: Vec::new(), preamp: 0.0, extra: [slot, 0] };
            // Only its own are changed, and without equalizer it does not answer the rest.
            if f.users().contains(&slot) {
                let r = fiio(io, f, 0x17, None, 2)?;
                s.preamp = i16::from_be_bytes([r[0], r[1]]) as f64 / 10.0;
                s.bands = (0..10).map(|i| Ok(Band::fiio(v, &fiio(io, f, 0x15, Some(i), 8)?[1..8]))).collect::<Result<_>>()?;
            }
            Ok(s)
        }
    }
}

pub(super) fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    let s = state(io, v)?;
    let mut out = Vec::new();
    if let Fiio(f) = v {
        let options = f.presets().into_iter().map(|(n, l)| opt(n, l)).collect();
        out.push(known(unread("preset", SOUND, "Preset", Kind::Choice { options }, "The equalizer can be changed in the user ones."), s.extra[0]));
    }
    if s.bands.is_empty() {
        return Ok(out);
    }
    let (min, max, low, high) = v.limits();
    let range = |id, label: &str, (min, max, step), unit, value: f64| known(unread(id, SOUND, label, Kind::Range { min, max, step, unit }, ""), value);
    let labels = s.bands.iter().map(|b| format!("{} Hz", b.freq)).collect();
    let gains: Vec<_> = s.bands.iter().map(Band::shown).collect();
    let mut all = vec![
        known(unread("eq", SOUND, "Equalizer", Kind::Bands { labels, min, max }, "Each change is saved in the memory of the device."), gains),
        range("eq_preamp", "Preamp", v.preamp(), "dB", s.preamp),
    ];
    for (i, b) in s.bands.iter().enumerate() {
        let Some(kind) = b.kind else { continue };
        all.push(range(FREQ[i], &format!("Band {}, frequency", i + 1), (20.0, 20000.0, 1.0), "Hz", b.freq as f64));
        all.push(range(Q[i], &format!("Band {}, Q in hundredths", i + 1), (low as f64, high as f64, 1.0), "", (b.q * 100.0).round()));
        all.push(with(choice(TYPE[i], SOUND, &format!("Band {}, type", i + 1), &TYPES[..v.types().len()]), kind));
    }
    // What could not be put back is not offered.
    all.retain(|s| !s.value.is_null());
    out.extend(all);
    Ok(out)
}

fn edit(v: Variant, s: &mut State, id: &str, i: &Input) -> Result<()> {
    if id == "eq_preamp" {
        s.preamp = i.n as i16 as f64;
        return Ok(());
    }
    for (n, b) in s.bands.iter_mut().enumerate() {
        match id {
            "eq" => {
                let Some(gain) = i.bands.get(n) else { return rejected("the device changed profile meanwhile") };
                if (gain - b.shown()).abs() < 1e-9 {
                    continue;
                }
                b.gain = *gain;
            }
            _ if id == FREQ[n] => b.freq = i.n,
            _ if id == Q[n] => b.q = i.n as f64 / 100.0,
            _ if id == TYPE[n] => b.kind = b.kind.map(|_| i.n as usize),
            _ => continue,
        }
        if b.kind.is_none() {
            return invalid("that band has a filter that cannot be changed here");
        }
        b.changed = true;
    }
    s.bands.iter_mut().try_for_each(|b| b.encode(v))
}

pub(super) fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let send = |data: &[u8], ms| io.send(data, 64).map(|()| io.main.pause(ms));
    if let (Fiio(f), "preset") = (v, id) {
        return io.send(&[7, 0xaa, 0x0a, 0, 0, 0x16, 1, i.n as u8, 0, 0xee], f.pace().0).map(|()| io.main.pause(300));
    }
    let mut s = state(io, v)?;
    if s.bands.is_empty() {
        return rejected("the device changed profile meanwhile");
    }
    edit(v, &mut s, id, i)?;
    let band = |n: usize, raw: &[u8], len, ms| send(&[&[0x4b, 1, 9, len, 0, n as u8, 0, 0], raw].concat(), ms);
    let latch = |ms| send(&[0x4b, 1, 0x0a, 4, 0, 0, 0xff, 0xff], ms);
    let preamp = |db: f64| send(&[0x4b, 1, 3, 2, 0, db as i8 as u8], 50);
    match v {
        Walkplay(Chip::Keyx, ..) => {
            // Muted meanwhile. The preamp enters with a first band that differs from the last one it had.
            preamp(-40.0)?;
            let first = s.bands[0].raw.clone();
            let freq = [2000u16, 1000, 500].into_iter().find(|f| f.to_le_bytes() != first[20..22] && *f != s.bands[0].freq).unwrap_or(4000);
            let mut other = Band { freq, gain: 0.0, q: 1.0, kind: Some(0), raw: first.clone(), changed: true };
            other.encode(v)?;
            let bands = band(0, &other.raw, 0x18, 20).and_then(|()| s.bands.iter().enumerate().skip(1).try_for_each(|(n, b)| band(n, &b.raw, 0x18, 20)));
            // Even if a band failed, or it would stay almost silent.
            preamp(s.preamp / 2.0)?;
            bands?;
            band(0, &first, 0x18, 20)?;
            latch(50)?;
            send(&[0x4b, 1, 1, 1], 200)
        }
        Walkplay(chip, ..) => {
            let pearl = chip == Chip::BlackPearl;
            for (n, b) in s.bands.iter().enumerate() {
                band(n, &b.raw, if pearl { 0x21 } else { 0x18 }, 25)?;
            }
            io.main.pause(100);
            if pearl {
                latch(50)?;
                preamp(s.preamp)?;
                send(&[0x4b, 1, 1], 200)?;
                return send(&[0x4b, 1, 4], 200);
            }
            preamp(s.preamp)?;
            latch(50)?;
            send(&[0x4b, 1, 1, 1], 200)
        }
        DawnPro2 => {
            send(&[0x4b, 1, 0x0f, 1, 7], 160)?;
            for (n, b) in s.bands.iter().enumerate() {
                let mut raw = b.raw.clone();
                raw[28] = 7;
                band(n, &raw, 0x21, 35)?;
            }
            latch(60)?;
            let [lo, hi] = ((s.preamp * 256.0).round() as i16).to_le_bytes();
            send(&[0x4b, 1, 0x23, 2, lo, hi], 65)?;
            send(&[0x4b, 1, 3, 2, s.extra[0], s.extra[1]], 65)?;
            send(&[0x4b, 1, 1], 200)
        }
        Fiio(f) => {
            let (len, pace, settle) = f.pace();
            let set = |cmd: u8, data: &[u8], ms| io.send(&[&[7, 0xaa, 0x0a, 0, 0, cmd, data.len() as u8], data, &[0, 0xee]].concat(), len).map(|()| io.main.pause(ms));
            if id == "eq_preamp" {
                set(0x17, &((s.preamp * 10.0).round() as i16).to_be_bytes(), pace)?;
            }
            for (n, b) in s.bands.iter().enumerate().filter(|(_, b)| b.changed) {
                set(0x15, &[&[n as u8], &b.raw[..]].concat(), pace)?;
            }
            set(0x19, &s.extra[..1], settle)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// Bands as contour's `plans.lock` files write them, in a reply.
    const PEAK: &str = "6dfeb44003bfb183448add3bfd404e7c4f776dc3e80300010003020000";
    const FLAT: &str = "00000040df9151840a5ef23b216eae7bf6a10dc4e80300010000020000";
    const LOW: &str = "916e0c40ffd4cb80efdc283fac48347f2bd2cac07800b6000002010000";

    fn dac(replies: Vec<Vec<u8>>) -> Fake {
        let f = Fake::default();
        f.0.borrow_mut().replies = replies.into();
        f
    }

    fn walk(n: u8, len: u8, first: &str, preamp: i8) -> Vec<Vec<u8>> {
        let band = |i: u8| padded(&[vec![0x4b, 0x80, 9, len, 0, i, 0, 0], hex(if i == 0 { first } else { FLAT })].concat(), 64);
        (0..n).map(band).chain([padded(&[0x4b, 0x80, 3, 2, 0, preamp as u8], 64)]).collect()
    }

    fn sent(f: &Fake) -> Vec<String> {
        f.sent().into_iter().map(|(b, _)| b.iter().map(|x| format!("{x:02x}")).collect()).collect()
    }

    #[test]
    fn filters() {
        let at = |kind, freq, gain, q, chip| biquad(kind, freq, gain, q, chip).unwrap().to_vec();
        assert_eq!(at(0, 1000, 3.0, 1.0, false), hex(PEAK)[..20]);
        assert_eq!(at(0, 1000, 0.0, 1.0, false), hex(FLAT)[..20]);
        assert_eq!(at(1, 120, 2.0, 0.71, false), hex(LOW)[..20]);
        assert_eq!(at(2, 6000, -2.0, 0.71, false), hex("9a21a134699911b81533fc19d2db6b5b1636e5dd"));
        assert_eq!(at(0, 1000, 3.0, 1.0, true), hex("6136b940b177c983a7dec43b4f88367cf8ea81c3"));
        assert_eq!(at(1, 120, 2.0, 0.71, true), hex("d3ba0c40beb7d080e6bb233f5d672f7f61a8cfc0"));
        assert!(matches!(biquad(0, 20000, 10.0, 0.1, true), Err(Error::Invalid(_))));
        assert!(matches!(biquad(1, 1000, 10.0, 10.0, true), Err(Error::Invalid(_))));
        for kind in 0..3 {
            for freq in [20, 1000, 20000] {
                for (gain, q) in [(-24.0, 0.1), (12.0, 10.0), (0.0, 10.0)] {
                    assert!(biquad(kind, freq, gain, q, false).is_ok());
                }
            }
        }
    }

    #[test]
    fn walkplay() {
        let v = Walkplay(Chip::Plain, 10, -12, 12);
        let f = dac(walk(10, 0, LOW, -3));
        let s = read_all(&f, |io| read(io, v));
        assert_eq!(sent(&f)[..2], ["4b8009", "4b8009000001"]);
        assert_eq!((text(&s, "eq")[0].clone(), text(&s, "eq_preamp"), text(&s, "eq_freq_1"), text(&s, "eq_q_1"), text(&s, "eq_type_1")), (json!(2.0), json!(-3.0), json!(120.0), json!(71.0), json!(1)));
        assert_eq!(s.len(), 32);

        let f = dac(walk(10, 0, FLAT, -3));
        write(&f.io(), v, "eq", &gains([vec![3.0], vec![0.0; 9]].concat())).unwrap();
        let out = sent(&f).split_off(11);
        assert_eq!(out[0], format!("4b01091800000000{}", &PEAK[..PEAK.len() - 4]));
        assert_eq!(out[1], format!("4b01091800010000{}", &FLAT[..FLAT.len() - 4]));
        assert_eq!(out[10..], ["4b01030200fd", "4b010a040000ffff", "4b010101"]);

        let f = dac(walk(10, 0, PEAK, -3));
        write(&f.io(), Walkplay(Chip::BlackPearl, 10, -12, 10), "eq_preamp", &n(-5i16 as u16)).unwrap();
        let out = sent(&f).split_off(11);
        assert!(out[0].starts_with("4b010921000000006dfeb440"));
        assert_eq!(out[10..], ["4b010a040000ffff", "4b01030200fb", "4b0101", "4b0104"]);
    }

    #[test]
    fn keyx() {
        let v = Walkplay(Chip::Keyx, 8, -18, 12);
        let f = dac(walk(8, 0, FLAT, -3));
        write(&f.io(), v, "eq", &gains([vec![3.0], vec![0.0; 7]].concat())).unwrap();
        let out = sent(&f).split_off(9);
        assert_eq!(out[..2], ["4b01030200d8", "4b01091800000000000000401eafde88e1792838e25021771f86d7c7d0070001000002"]);
        assert_eq!(out[9..], ["4b01030200fd".into(), format!("4b01091800000000{}", &PEAK[..PEAK.len() - 4]), "4b010a040000ffff".into(), "4b010101".into()]);
        assert_eq!(text(&read(&dac(walk(8, 0, FLAT, -3)).io(), v).unwrap(), "eq_preamp"), json!(-6.0));
    }

    #[test]
    fn dawn_pro_2() {
        let replies = || {
            let mut r = walk(8, 0x18, FLAT, 0);
            r.insert(0, padded(&[0x4b, 0x80, 0x0f, 0, 9], 64));
            r.insert(9, padded(&[0x4b, 0x80, 0x23, 2, 0, 0xfd], 64));
            r
        };
        let f = dac(replies());
        assert_eq!(text(&read(&f.io(), DawnPro2).unwrap(), "eq_preamp"), json!(-3.0));
        assert_eq!(sent(&f)[..3], ["4b800f", "4b800918", "4b8009180001"]);
        let f = dac(replies());
        write(&f.io(), DawnPro2, "eq", &gains([vec![3.0], vec![0.0; 7]].concat())).unwrap();
        let out = sent(&f).split_off(11);
        assert_eq!(out[..2], ["4b010f0107", "4b010921000000006dfeb44003bfb183448add3bfd404e7c4f776dc3e80300010003020007"]);
        assert_eq!(out[9..], ["4b010a040000ffff", "4b01230200fd", "4b010302", "4b0101"]);
        assert!(matches!(read(&dac(vec![padded(&[0x4b, 0x80, 0x0f, 0, 2], 64)]).io(), DawnPro2), Err(Error::Rejected(_))));
    }

    /// Erased bands are flat, and other filters or values travel back as they came.
    #[test]
    fn odd_bands() {
        let v = Walkplay(Chip::Plain, 10, -12, 12);
        let erased = "ff".repeat(29);
        let s = read(&dac(walk(10, 0, &erased, 0)).io(), v).unwrap();
        assert_eq!((text(&s, "eq")[0].clone(), text(&s, "eq_freq_1")), (json!(0.0), json!(1000.0)));

        let pass = LOW.replace("7800b60000020100", "7800b60000000400");
        assert_ne!(pass, LOW);
        let f = dac([walk(10, 0, &pass, 0), walk(10, 0, &pass, 0)].concat());
        let s = read_all(&f, |io| read(io, v));
        assert!(!s.iter().any(|s| ["eq_freq_1", "eq_q_1", "eq_type_1"].contains(&s.id)) && s.iter().any(|s| s.id == "eq_freq_2"));
        f.sent();
        assert!(matches!(write(&f.io(), v, "eq", &gains(vec![1.0; 10])), Err(Error::Invalid(_))));
        assert_eq!(f.sent().len(), 11, "only questions");
        let f = dac(walk(10, 0, &pass, 0));
        write(&f.io(), v, "eq_freq_2", &n(2000)).unwrap();
        assert!(sent(&f)[11].ends_with(pass.trim_end_matches('0')));

        let loud = LOW.replace("7800b6000002", "7800b600001e");
        let s = read(&dac(walk(10, 0, &loud, 6)).io(), v).unwrap();
        assert!(!s.iter().any(|s| ["eq", "eq_preamp"].contains(&s.id)), "30 dB and +6 dB could not be put back");
    }

    fn own(f: Fiio, slot: u8) -> Vec<Vec<u8>> {
        let r = |cmd: u8, data: &[u8]| padded(&[&[7, 0xbb, 0x0b, 0, 0, cmd, data.len() as u8], data, &[0, 0xee]].concat(), f.pace().0);
        let bands = (0..10).map(|i| r(0x15, &if i == 1 { hex("01ffc403e8011b00") } else { vec![i, 0, 0, 0, 0x64, 0, 0x64, 0] }));
        [r(0x16, &[slot]), r(0x17, &[0xff, 0xe2])].into_iter().chain(bands).collect()
    }

    #[test]
    fn fiio_family() {
        let v = Fiio(Fiio::K13);
        let f = dac(own(Fiio::K13, 160));
        let s = read_all(&f, |io| read(io, v));
        assert_eq!(sent(&f)[..3], ["07bb0b0000160000ee", "07bb0b0000170000ee", "07bb0b000015010000ee"]);
        assert_eq!((text(&s, "preset"), text(&s, "eq")[1].clone(), text(&s, "eq_preamp"), text(&s, "eq_freq_2"), text(&s, "eq_q_2"), text(&s, "eq_type_2")), (json!(160), json!(-6.0), json!(-3.0), json!(1000.0), json!(283.0), json!(0)));

        let f = dac(own(Fiio::K13, 160));
        let mut curve = vec![0.0; 10];
        (curve[0], curve[1]) = (3.0, -6.0);
        write(&f.io(), v, "eq", &gains(curve)).unwrap();
        assert_eq!(f.sent().split_off(12), [(hex("07aa0a0000150800001e006400640000ee"), 33), (hex("07aa0a00001901a000ee"), 33)]);

        let v = Fiio(Fiio::RetroNano);
        let f = dac(own(Fiio::RetroNano, 161));
        write(&f.io(), v, "eq_type_2", &n(2)).unwrap();
        assert_eq!(f.sent().split_off(12), [(hex("07aa0a0000150801ffc403e8011b0200ee"), 66), (hex("07aa0a00001901a100ee"), 66)]);
        let f = dac(own(Fiio::RetroNano, 160));
        write(&f.io(), v, "eq_preamp", &n(3)).unwrap();
        assert_eq!(sent(&f)[12], "07aa0a00001702001e00ee");
        write(&f.io(), v, "preset", &n(160)).unwrap();
        assert_eq!(sent(&f), ["07aa0a00001601a000ee"]);

        // On one of the maker's there is only the choice of preset.
        let s = read(&dac(own(Fiio::Ka15, 10)).io(), Fiio(Fiio::Ka15)).unwrap();
        assert!(s.len() == 1 && text(&s, "preset") == json!(10));
        assert!(matches!(write(&dac(own(Fiio::Ka15, 10)).io(), Fiio(Fiio::Ka15), "eq_preamp", &n(0)), Err(Error::Rejected(_))));
        assert!(matches!(write(&dac(own(Fiio::Ka15, 7)).io(), Fiio(Fiio::Ka15), "eq", &gains(vec![0.25; 10])), Err(Error::Invalid(_))));
    }
}
