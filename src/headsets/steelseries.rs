// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
use super::*;

#[derive(Clone, Copy)]
pub enum Variant {
    Arctis1,
    Arctis7,
    Arctis7Plus,
    Arctis9,
    ArctisPro,
    GameBuds,
    Nova3,
    Nova3P,
    Nova5,
    /// `percent`: battery arrives as a percentage rather than quarters.
    Nova7 { percent: bool, mix: bool },
    Nova7Gen2,
    NovaPro,
    NovaProOmni,
}
use Variant::*;

const NOVA_3P_IDLE: [u16; 10] = [0, 1, 5, 10, 15, 30, 45, 60, 75, 90];
const NOVA_PRO_IDLE: [u16; 7] = [0, 1, 5, 10, 15, 30, 60];

fn mic_volume(max: u16) -> Setting {
    range("mic_volume", MIC, "Microphone volume", max)
}

fn mic_light() -> Setting {
    range("mic_light", MIC, "Mute light brightness", 3)
}

fn limiter() -> Setting {
    toggle("limiter", SOUND, "Volume limiter")
}

/// `offline` and `charging` are position and value.
fn status(r: &[u8], offline: (usize, u8), charging: (usize, u8), level: u32) -> Result<Setting> {
    if r[offline.0] == offline.1 {
        return Err(Error::Offline);
    }
    battery(Ok((Some(level), r[charging.0] == charging.1)))
}

fn nova_status(io: &Io, min: usize) -> Result<Vec<u8>> {
    io.ask(&[0, 0xb0], 2, min, |_| true)
}

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    Ok(match v {
        Arctis1 => {
            let r = io.ask(&[6, 0x12], 2, 4, |_| true)?;
            vec![status(&r, (2, 1), (2, 0xff), r[3] as u32)?, sidetone(18), idle(90, 1)]
        }
        Arctis7 => {
            let level = io.ask(&[6, 0x18], 2, 3, |_| true)?[2];
            let mut s = vec![battery(Ok((Some(level as u32), false)))?];
            match io.ask(&[6, 0x24], 2, 4, |_| true) {
                Ok(r) => {
                    let side = |v| if v == 0 { 100 } else { percent(v, 191, 255) };
                    s.push(chatmix(side(r[2]), side(r[3])));
                }
                Err(Error::Offline | Error::Rejected(_)) => {}
                Err(e) => return Err(e),
            }
            s.extend([sidetone(18), idle(90, 1), toggle("lights", LIGHT, "Lights")]);
            s
        }
        Arctis7Plus => {
            let r = nova_status(io, 6)?;
            let level = percent(r[2], 0, 4);
            vec![status(&r, (1, 1), (3, 1), level)?, chatmix(percent(r[4], 0, 100), percent(r[5], 0, 100)), sidetone(3), eq(bands(10), 12), idle(90, 1)]
        }
        Arctis9 => {
            let r = io.ask(&[0, 0x20], 2, 11, |_| true)?;
            let level = percent(r[3], 0x64, 0x9a);
            vec![battery(Ok((Some(level), r[4] == 1)))?, chatmix(percent(r[9], 0, 19), percent(r[10], 0, 19)), sidetone(61), idle(90, 1)]
        }
        ArctisPro => {
            if io.ask(&[0x41, 0xaa], 31, 1, |_| true)?[0] == 2 {
                return Err(Error::Offline);
            }
            let level = io.ask(&[0x40, 0xaa], 31, 1, |_| true)?[0];
            vec![battery(Ok((Some(percent(level, 0, 4)), false)))?, sidetone(9), idle(90, 10)]
        }
        GameBuds => {
            let r = nova_status(io, 7)?;
            let active = [(r[3], r[5]), (r[4], r[6])].into_iter().filter(|b| b.0 == 3).map(|b| b.1).min();
            vec![battery(Ok((Some(active.ok_or(Error::Offline)? as u32), false)))?]
        }
        Nova3 => vec![sidetone(3), eq(bands(6), 6), mic_volume(10), mic_light()],
        Nova3P => {
            let r = nova_status(io, 5)?;
            vec![status(&r, (1, 2), (4, 1), r[3] as u32)?, sidetone(10), eq(octaves(), 12), mic_volume(15), idle_choice(&NOVA_3P_IDLE)]
        }
        Nova5 => {
            let r = nova_status(io, 16)?;
            let mut s = vec![status(&r, (1, 2), (4, 1), r[3] as u32)?, chatmix(r[5].min(100) as u32, r[6].min(100) as u32)];
            s.push(with(sidetone(10), stored_sidetone(io, 62, 10)?));
            let light = Kind::Choice { options: vec![opt(0, "Off"), opt(1, "Low"), opt(4, "Medium"), opt(10, "High")] };
            s.extend([eq(octaves(), 10), limiter(), mic_volume(15), Setting { kind: light, ..mic_light() }, idle(90, 1)]);
            s
        }
        Nova7 { .. } | Nova7Gen2 => {
            let r = nova_status(io, 6)?;
            if r[3] == 0 {
                return Err(Error::Offline);
            }
            let level = if matches!(v, Nova7 { percent: false, .. }) { percent(r[2], 0, 4) } else { r[2] as u32 };
            let mut s = vec![battery(Ok((Some(level), matches!(r[3], 1 | 2))))?];
            if !matches!(v, Nova7 { mix: false, .. }) {
                s.push(chatmix(r[4].min(100) as u32, r[5].min(100) as u32));
                s.push(match v {
                    Nova7Gen2 => with(sidetone(3), stored_sidetone(io, 2, 3)?),
                    _ => sidetone(3),
                });
            }
            s.extend([
                eq(bands(10), 10),
                limiter(),
                mic_volume(7),
                mic_light(),
                idle(90, 1),
                toggle("bt_on", LINK, "Turn on Bluetooth at startup"),
                choice("bt_call", LINK, "Game audio during a call", &["Unchanged", "Lower by 12 dB", "Mute"]),
            ]);
            s
        }
        NovaPro => {
            let r = io.ask(&[6, 0xb0], 31, 16, |_| true)?;
            vec![status(&r, (15, 1), (15, 2), percent(r[6], 0, 8))?, sidetone(3), eq(bands(10), 10), idle_choice(&NOVA_PRO_IDLE), toggle("lights", LIGHT, "Lights")]
        }
        NovaProOmni => {
            let r = io.ask(&[1, 0xb0], 64, 16, |r| r.starts_with(&[1, 0xb0]))?;
            vec![status(&r, (15, 1), (15, 2), r[6] as u32)?, sidetone(10)]
        }
    })
}

fn stored_sidetone(io: &Io, at: usize, max: u8) -> Result<Value> {
    optional(io.ask(&[0, 0x20], 64, at + 1, |r| r[0] == 0x20).and_then(|r| if r[at] > max { rejected("unknown value") } else { Ok(json!(r[at])) }))
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let Some(reports) = reports(v, id, i) else { return invalid("unknown setting") };
    let len = if matches!(v, Arctis1 | Arctis7 | Arctis9 | ArctisPro | NovaPro) { 31 } else { 64 };
    reports.iter().try_for_each(|r| if matches!(v, Nova3) { io.main.feature(&padded(r, len)) } else { io.send(r, len) })
}

fn reports(v: Variant, id: &str, i: &Input) -> Option<Vec<Vec<u8>>> {
    let n = i.n as u8;
    let half_db = |base: f64| i.bands.iter().map(move |g| (base + 2.0 * g) as u8);
    let save: &[&[u8]] = match v {
        Arctis9 => &[&[0x90, 0]],
        ArctisPro => &[&[0x90, 0xaa]],
        Nova5 => &[&[0, 9], &[0, 0x35, 1]],
        Arctis7Plus | Nova3P | Nova7Gen2 => &[&[0, 9]],
        _ => &[&[6, 9]],
    };
    let (r, keep): (Vec<u8>, bool) = match (v, id) {
        (Arctis1 | Arctis7, "sidetone") => (if n > 0 { vec![6, 0x35, 1, 0, n] } else { vec![6, 0x35] }, true),
        (Arctis1, "idle") => (vec![6, 0x53, n], true),
        (Arctis7, "idle") => (vec![6, 0x51, n], true),
        (Arctis7, "lights") => (vec![6, 0x55, 1, n * 2], true),
        (Arctis9, "sidetone") => (vec![6, 0, 0xc0 + n], true),
        (Arctis9, "idle") => ([&[4, 0], &(i.n * 60).to_be_bytes()[..]].concat(), true),
        (ArctisPro, "sidetone") => (vec![0x39, 0xaa, n], true),
        (ArctisPro, "idle") => (vec![0x3c, 0xaa, n / 10], true),
        (Nova3, "sidetone") => (vec![6, 0x39, n], true),
        (Nova3, "mic_volume") => (vec![6, 0x37, n], true),
        (Nova3, "mic_light") => (vec![6, 0xae, n], true),
        (Nova3, "eq") => ([6, 0x33].into_iter().chain(half_db(20.0)).collect(), false),
        (NovaPro, "sidetone") => (vec![6, 0x39, n], true),
        (NovaPro, "lights") => (vec![6, 0xbf, if n > 0 { 10 } else { 1 }], true),
        (NovaPro, "idle") => (vec![6, 0xc1, NOVA_PRO_IDLE.iter().position(|m| *m == i.n)? as u8], true),
        (NovaPro, "eq") => return Some(vec![vec![6, 0x2e, 4], [6, 0x33].into_iter().chain(half_db(20.0)).collect()]),
        (NovaProOmni, "sidetone") => (vec![1, 0x38, (n > 0) as u8, n], false),
        (Arctis7Plus | Nova3P | Nova5 | Nova7Gen2, "sidetone") => (vec![0, 0x39, n], true),
        (Nova7 { .. }, "sidetone") => (vec![0, 0x39, n], false),
        (Arctis7Plus | Nova3P, "idle") => (vec![0, 0xa3, n], true),
        (Nova5 | Nova7 { .. } | Nova7Gen2, "idle") => (vec![0, 0xa3, n], false),
        (Arctis7Plus, "eq") => ([0, 0x33].into_iter().chain(half_db(24.0)).collect(), true),
        (Nova3P, "eq") => (peaks(i, |_, g| (1, (g * 10.0).round() as i8 as u8)), true),
        (Nova5, "eq") => (peaks(i, |b, g| (if g == 0.0 { 1 } else { [4, 1, 5][(b > 0) as usize + (b == 9) as usize] }, (20.0 + 2.0 * g) as u8)), true),
        (Nova7 { .. } | Nova7Gen2, "eq") => ([0, 0x33].into_iter().chain(i.bands.iter().map(|g| (20.0 + g) as u8)).collect(), false),
        (Nova3P | Nova5, "mic_volume") => (vec![0, 0x37, n], true),
        (Nova7 { .. } | Nova7Gen2, "mic_volume") => (vec![0, 0x37, n], false),
        (Nova5, "mic_light") => (vec![0, 0xae, n], true),
        (Nova7 { .. } | Nova7Gen2, "mic_light") => (vec![0, 0xae, n], false),
        (Nova5, "limiter") => (vec![0, 0x27, n], true),
        (Nova7 { .. } | Nova7Gen2, "limiter") => (vec![0, 0x3a, n], false),
        (Nova7 { .. } | Nova7Gen2, "bt_on") => return Some(vec![vec![0, 0xb2, n], vec![6, 9]]),
        (Nova7 { .. } | Nova7Gen2, "bt_call") => (vec![0, 0xb3, n], false),
        _ => return None,
    };
    let save = if keep { save } else { &[] };
    Some(std::iter::once(r).chain(save.iter().map(|s| s.to_vec())).collect())
}

/// Frequency, filter type, gain and Q (1.414) of each band.
fn peaks(i: &Input, band: impl Fn(usize, f64) -> (u8, u8)) -> Vec<u8> {
    let mut r = vec![0, 0x33];
    for (b, (freq, gain)) in OCTAVES.iter().zip(&i.bands).enumerate() {
        let (filter, gain) = band(b, *gain);
        r.extend(freq.to_le_bytes());
        r.extend([filter, gain, 0x86, 5]);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    const NOVA7: Variant = Nova7 { percent: false, mix: true };

    #[track_caller]
    fn sends(v: Variant, id: &str, i: Input, want: &[&[u8]], len: usize) {
        let f = Fake::default();
        write(&f.io(), v, id, &i).unwrap();
        let want: Vec<_> = want.iter().map(|w| (padded(w, len), len)).collect();
        let sent: Vec<_> = f.0.borrow().sent.iter().map(|b| (b.clone(), b.len())).collect();
        assert_eq!(sent, want, "{id}");
    }

    #[track_caller]
    fn level(v: Variant, reply: &[u8], want: &str) {
        let s = read(&Fake::new([reply]).io(), v).unwrap();
        writable(&s, |id, i| write(&Fake::default().io(), v, id, i));
        assert_eq!(text(&s, "battery"), want);
    }

    #[track_caller]
    fn offline(v: Variant, reply: &[u8]) {
        assert_eq!(read(&Fake::new([reply]).io(), v).unwrap_err(), Error::Offline);
    }

    fn status16(set: &[(usize, u8)]) -> Vec<u8> {
        let mut r = vec![0xb0; 16];
        set.iter().for_each(|(i, v)| r[*i] = *v);
        r
    }

    #[test]
    fn arctis() {
        sends(Arctis1, "sidetone", n(18), &[&[6, 0x35, 1, 0, 0x12], &[6, 9]], 31);
        sends(Arctis1, "sidetone", n(0), &[&[6, 0x35], &[6, 9]], 31);
        sends(Arctis1, "idle", n(90), &[&[6, 0x53, 0x5a], &[6, 9]], 31);
        sends(Arctis7, "idle", n(30), &[&[6, 0x51, 30], &[6, 9]], 31);
        sends(Arctis7, "lights", n(1), &[&[6, 0x55, 1, 2], &[6, 9]], 31);
        sends(Arctis9, "sidetone", n(61), &[&[6, 0, 0xfd], &[0x90, 0]], 31);
        sends(Arctis9, "idle", n(90), &[&[4, 0, 0x15, 0x18], &[0x90, 0]], 31);
        sends(ArctisPro, "sidetone", n(9), &[&[0x39, 0xaa, 9], &[0x90, 0xaa]], 31);
        sends(ArctisPro, "idle", n(30), &[&[0x3c, 0xaa, 3], &[0x90, 0xaa]], 31);
        level(Arctis1, &[6, 0x12, 3, 64, 0, 0, 0, 0], "64 %");
        offline(Arctis1, &[6, 0x12, 1, 64, 0, 0, 0, 0]);
        level(Arctis9, &[0, 0, 0, 0x9a, 1, 0, 0, 0, 0, 19, 0, 0], "100 %, charging");
        let f = Fake::new([&[6, 0x18, 50], &[6, 0x24, 0, 223]]);
        let s = read(&f.io(), Arctis7).unwrap();
        writable(&s, |id, i| write(&Fake::default().io(), Arctis7, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "chatmix")), (json!("50 %"), json!("Game 100 %, chat 50 %")));
        assert_eq!(f.sent(), [(vec![6, 0x18], 2), (vec![6, 0x24], 2)]);
        let s = read(&Fake::new([&[4], &[3]]).io(), ArctisPro).unwrap();
        assert_eq!(text(&s, "battery"), "75 %");
        writable(&s, |id, i| write(&Fake::default().io(), ArctisPro, id, i));
        offline(ArctisPro, &[2]);
    }

    #[test]
    fn arctis_7_plus() {
        sends(Arctis7Plus, "sidetone", n(3), &[&[0, 0x39, 3], &[0, 9]], 64);
        sends(Arctis7Plus, "idle", n(5), &[&[0, 0xa3, 5], &[0, 9]], 64);
        let mut g = vec![0.0; 10];
        (g[0], g[9]) = (-12.0, 12.0);
        sends(Arctis7Plus, "eq", gains(g), &[&[0, 0x33, 0, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x30], &[0, 9]], 64);
        level(Arctis7Plus, &[0xb0, 3, 2, 1, 100, 50], "50 %, charging");
        offline(Arctis7Plus, &[0xb0, 1, 2, 1, 100, 50]);
    }

    #[test]
    fn nova_3() {
        writable(&read(&Fake::default().io(), Nova3).unwrap(), |id, i| write(&Fake::default().io(), Nova3, id, i));
        sends(Nova3, "sidetone", n(3), &[&[6, 0x39, 3], &[6, 9]], 64);
        sends(Nova3, "mic_volume", n(10), &[&[6, 0x37, 10], &[6, 9]], 64);
        sends(Nova3, "mic_light", n(2), &[&[6, 0xae, 2], &[6, 9]], 64);
        sends(Nova3, "eq", gains(vec![-6.0, 0.0, 0.0, 0.0, 0.0, 6.0]), &[&[6, 0x33, 8, 0x14, 0x14, 0x14, 0x14, 0x20]], 64);
        sends(Nova3P, "idle", n(75), &[&[0, 0xa3, 75], &[0, 9]], 64);
        sends(Nova3P, "mic_volume", n(15), &[&[0, 0x37, 15], &[0, 9]], 64);
        let r = reports(Nova3P, "eq", &gains([-12.0].into_iter().chain([0.0; 8]).chain([12.0]).collect())).unwrap();
        assert_eq!((&r[0][..8], &r[0][56..], &r[1][..]), (&[0, 0x33, 32, 0, 1, 0x88, 0x86, 5][..], &[0x80, 0x3e, 1, 120, 0x86, 5][..], &[0, 9][..]));
        level(Nova3P, &[0xb0, 0, 0, 77, 1], "77 %, charging");
        offline(Nova3P, &[0xb0, 2, 0, 77, 1]);
    }

    #[test]
    fn nova_5() {
        let save: [&[u8]; 2] = [&[0, 9], &[0, 0x35, 1]];
        sends(Nova5, "sidetone", n(10), &[&[0, 0x39, 10], save[0], save[1]], 64);
        sends(Nova5, "limiter", n(1), &[&[0, 0x27, 1], save[0], save[1]], 64);
        sends(Nova5, "mic_light", n(4), &[&[0, 0xae, 4], save[0], save[1]], 64);
        sends(Nova5, "idle", n(30), &[&[0, 0xa3, 30]], 64);
        let r = reports(Nova5, "eq", &gains(vec![-10.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0])).unwrap();
        assert_eq!(r[0][..14], [0, 0x33, 32, 0, 4, 0, 0x86, 5, 64, 0, 1, 22, 0x86, 5]);
        assert_eq!(r[0][56..], [0x80, 0x3e, 5, 40, 0x86, 5]);
        assert_eq!(reports(Nova5, "eq", &gains(vec![0.0; 10])).unwrap()[0][4], 1);
        let status = status16(&[(1, 0), (3, 90), (4, 0), (5, 100), (6, 30)]);
        let mut audio = [0; 64];
        (audio[0], audio[62]) = (0x20, 7);
        let f = Fake::new([&status, &[0xb0], &audio]);
        let s = read(&f.io(), Nova5).unwrap();
        writable(&s, |id, i| write(&Fake::default().io(), Nova5, id, i));
        assert_eq!((text(&s, "sidetone"), text(&s, "chatmix")), (json!(7), json!("Game 100 %, chat 30 %")));
        assert_eq!(f.sent(), [(vec![0, 0xb0], 2), (vec![0, 0x20], 64)]);
        audio[62] = 11;
        let s = read(&Fake::new([&status, &audio]).io(), Nova5).unwrap();
        assert_eq!(text(&s, "sidetone"), json!(null));
        offline(Nova5, &status16(&[(1, 2)]));
    }

    #[test]
    fn nova_7() {
        sends(NOVA7, "sidetone", n(3), &[&[0, 0x39, 3]], 64);
        sends(Nova7Gen2, "sidetone", n(3), &[&[0, 0x39, 3], &[0, 9]], 64);
        sends(NOVA7, "bt_on", n(1), &[&[0, 0xb2, 1], &[6, 9]], 64);
        sends(NOVA7, "bt_call", n(2), &[&[0, 0xb3, 2]], 64);
        sends(NOVA7, "limiter", n(1), &[&[0, 0x3a, 1]], 64);
        sends(NOVA7, "mic_volume", n(7), &[&[0, 0x37, 7]], 64);
        sends(NOVA7, "idle", n(90), &[&[0, 0xa3, 90]], 64);
        sends(NOVA7, "eq", gains(vec![-10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0]), &[&[0, 0x33, 10, 20, 20, 20, 20, 20, 20, 20, 20, 30]], 64);
        level(NOVA7, &[0xb0, 0, 3, 1, 100, 100], "75 %, charging");
        level(Nova7 { percent: true, mix: false }, &[0xb0, 0, 83, 3, 100, 100], "83 %");
        offline(NOVA7, &[0xb0, 0, 3, 0, 100, 100]);
        let s = read(&Fake::new([&[0xb0, 0, 83, 3, 100, 100], &[0x20, 7, 2, 1]]).io(), Nova7Gen2).unwrap();
        writable(&s, |id, i| write(&Fake::default().io(), Nova7Gen2, id, i));
        assert_eq!(text(&s, "sidetone"), 2);
    }

    #[test]
    fn nova_pro() {
        sends(NovaPro, "sidetone", n(2), &[&[6, 0x39, 2], &[6, 9]], 31);
        sends(NovaPro, "lights", n(0), &[&[6, 0xbf, 1], &[6, 9]], 31);
        sends(NovaPro, "idle", n(60), &[&[6, 0xc1, 6], &[6, 9]], 31);
        sends(NovaPro, "eq", gains(vec![-10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0]), &[&[6, 0x2e, 4], &[6, 0x33, 0, 20, 20, 20, 20, 20, 20, 20, 20, 40]], 31);
        level(NovaPro, &status16(&[(6, 4), (15, 2)]), "50 %, charging");
        offline(NovaPro, &status16(&[(15, 1)]));
        sends(NovaProOmni, "sidetone", n(10), &[&[1, 0x38, 1, 10]], 64);
        level(NovaProOmni, &status16(&[(0, 1), (6, 60), (15, 8)]), "60 %");
        offline(NovaProOmni, &status16(&[(0, 1), (15, 1)]));
        level(GameBuds, &[0xb0, 0, 0, 3, 3, 80, 60], "60 %");
        level(GameBuds, &[0xb0, 0, 0, 2, 3, 10, 60], "60 %");
        offline(GameBuds, &[0xb0, 0, 0, 2, 2, 80, 60]);
    }
}
