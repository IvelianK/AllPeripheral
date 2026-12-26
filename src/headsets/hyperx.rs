// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2021-2025 Matt Silva, Morgan Guimard, Logan Phillips and OpenRGB contributors
// SPDX-FileCopyrightText: 2025 SunstriderEx
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
use super::{others::effects, *};

#[derive(Clone, Copy)]
pub enum Variant {
    Cloud2,
    Cloud2Kingston,
    Cloud3,
    Cloud3S,
    CloudAlpha,
    CloudAlpha2,
    CloudAlphaS,
    CloudFlight,
    /// Microphones: lighting only.
    QuadCastS,
    QuadCast2,
    QuadCast2S,
}
use Variant::*;

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    Ok(match v {
        Cloud2 => vec![battery(cloud2_battery(|cmd| cloud2(io, cmd, 0)))?, idle(90, 1)],
        Cloud2Kingston => vec![battery(cloud2_battery(|cmd| kingston(io, cmd, 0)))?, sidetone_toggle(), idle(30, 1)],
        Cloud3 => vec![sidetone_toggle()],
        Cloud3S => vec![battery(cloud3s_battery(io))?, sidetone_toggle(), eq(octaves(), 12), idle(90, 1)],
        CloudAlpha => vec![battery(alpha_battery(io))?, sidetone(128), idle(90, 1), toggle("voice", SOUND, "Voice prompts")],
        CloudAlpha2 => {
            let mut s = vec![battery(alpha2_battery(io))?];
            match alpha2_audio(io) {
                Ok(a) => {
                    let step = (a[8] as i32 - 0x80) * 20;
                    if (-100..=100).contains(&step) {
                        s.push(chatmix((100 - step.max(0)) as u32, (100 + step.min(0)) as u32));
                    }
                    s.push(with(sidetone(20), if a[4] == 1 { a[5] } else { 0 }));
                    s.push(with(choice("eq_preset", SOUND, "Equalizer", &["Preset 1", "Preset 2", "Preset 3"]), a[11] - 1));
                }
                Err(Error::Rejected(_)) => {}
                Err(e) => return Err(e),
            }
            s
        }
        CloudAlphaS => {
            let r = alpha_s(io, 9)?;
            let side = |i| (100 + attenuation(i16::from_be_bytes([r[i], r[i + 1]])) * 100 / 8) as u32;
            vec![with(sidetone_toggle(), r[14] & 1 != 0), chatmix(side(16), side(20)), mic_state(r[14] & 2 != 0)]
        }
        CloudFlight => vec![battery(flight_battery(io))?],
        QuadCastS => vec![effects(&[("off", "Off", 0, false), ("static", "Static, top and bottom", 2, false)])],
        QuadCast2S => vec![effects(&[("off", "Off", 0, false), ("static", "Static", 1, false)])],
        QuadCast2 => vec![unread("brightness", LIGHT, "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, "")],
    })
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match (v, id) {
        (Cloud2, "idle") => match cloud2(io, 0x22, n)?[4] == n {
            true => Ok(()),
            false => rejected("it answered with a different value"),
        },
        (Cloud2Kingston, "idle") => kingston(io, 0x18, n).map(drop),
        (Cloud2Kingston, "sidetone") => kingston_send(io, 0x19, n),
        (Cloud3, "sidetone") => io.main.feature(&padded(&[0x20, 0x86, n], 62)),
        (Cloud3S, "sidetone") => cloud3s_send(io, 0x0d, &[n]),
        (Cloud3S, "idle") => {
            let seconds = if n == 0 { 0x7ac0 } else { i.n * 60 };
            cloud3s_send(io, 0x4a, &seconds.to_be_bytes())
        }
        (Cloud3S, "eq") => i.bands.iter().enumerate().try_for_each(|(b, g)| {
            let [hi, lo] = ((g * 100.0).round() as i16).to_be_bytes();
            cloud3s_send(io, 0x5f, &[b as u8, hi, lo, (b + 1 == i.bands.len()) as u8])
        }),
        (CloudAlpha, "sidetone") => {
            alpha_send(io, 0x10, (n > 0) as u8)?;
            if n > 0 { alpha_send(io, 0x11, n) } else { Ok(()) }
        }
        (CloudAlpha, "idle") => alpha_send(io, 0x12, n),
        (CloudAlpha, "voice") => alpha_send(io, 0x13, n),
        (CloudAlpha2, "sidetone" | "eq_preset") => {
            // Only accepts the whole block.
            let mut a = alpha2_audio(io)?;
            if id == "eq_preset" {
                a[11] = n + 1;
            } else {
                a[4] = (n > 0) as u8;
                if n > 0 {
                    a[5] = n;
                }
            }
            alpha2(io, &[&[0x60, 1], &a[..]].concat(), 2, |r| r.starts_with(&[0xff, 1]) && r.get(14..16) == Some(&[0x60, 1])).map(drop)
        }
        (CloudAlphaS, "sidetone") => {
            // The command only toggles the state.
            if (alpha_s(io, 9)?[14] & 1 != 0) != (n > 0) {
                alpha_s(io, 7)?;
            }
            Ok(())
        }
        (QuadCastS, "effect") => quadcast(io, i.color, i.color2),
        (QuadCast2S, "effect") => quadcast2s(io, i.color),
        (QuadCast2, "brightness") => {
            io.main.feature(&padded(&[&[0; 13][..], &[(i.n * 255 / 100) as u8]].concat(), 65))?;
            io.main.feature(&padded(&[0, 4, 0xfd], 65))
        }
        _ => invalid("unknown setting"),
    }
}

/// Stored in the microphone. With the light off, both colors arrive as black.
fn quadcast(io: &Io, top: [u8; 3], bottom: [u8; 3]) -> Result<()> {
    let send = |b: &[u8]| {
        io.main.feature(&padded(b, 65))?;
        io.main.pause(15);
        Ok(())
    };
    let order = |command, a, b| send(&[0, 4, command, 0, 0, 0, 0, 0, a, b]);
    let colors = [&[0, 0x81], &top[..], &[0x81], &bottom[..]].concat();
    let mut end = [0; 65];
    (end[1], end[0x3c], end[0x3d], end[0x3f], end[0x40]) = (8, 0x28, 1, 0xaa, 0x55);
    order(0x53, 1, 0)?;
    send(&colors)?;
    order(2, 0, 0)?;
    order(0x23, 1, 0)?;
    send(&end)?;
    order(2, 0, 0)?;
    // It keeps showing the previous one until it is told what to show now.
    send(&colors)?;
    order(0xf2, 0, 1)
}

fn quadcast2s(io: &Io, color: [u8; 3]) -> Result<()> {
    const LEDS: usize = 108;
    let send = |b: &[u8]| io.ask(b, 64, 16, |r| r.get(14..16) == Some(&b[..2])).map(drop);
    send(&[0x44, 3, 1, 6])?;
    for (n, leds) in [color; LEDS].chunks(20).enumerate() {
        send(&[&[0x44, 4, n as u8, 0], &leds.concat()[..]].concat())?;
    }
    // One frame that does not change.
    send(&[0x42, 2, 0, 0, 0, 0xe8, 3])?;
    send(&[0x40, 1, 0, 0, 0xff])
}

fn cloud2_battery(ask: impl Fn(u8) -> Result<Vec<u8>>) -> Result<Battery> {
    let level = ask(2)?[7];
    Ok((Some(level as u32), ask(3)?[4] == 1))
}

fn cloud2(io: &Io, cmd: u8, value: u8) -> Result<Vec<u8>> {
    io.ask(&[6, 0xff, 0xbb, cmd, value], 52, 20, |r| r.starts_with(&[6, 0xff, 0xbb, cmd]))
}

fn kingston_send(io: &Io, cmd: u8, value: u8) -> Result<()> {
    // Report 6 is requested before each command; failure does not matter.
    let mut b = [0; 64];
    b[0] = 6;
    let _ = io.main.input(&mut b);
    io.drain(0)?;
    io.send(&[6, 0, 2, 0, 0x9a, 0, 0, 0x68, 0x4a, 0x8e, 0x0a, 0, 0, 0, 0xbb, cmd, value], 62)
}

fn kingston(io: &Io, cmd: u8, value: u8) -> Result<Vec<u8>> {
    kingston_send(io, cmd, value)?;
    let r = io.receive(WAIT, |r| r.len() >= 4 && r[0] == 0x0b && r[2..4] == [0xbb, cmd])?;
    if r.len() < 8 { rejected("incomplete response") } else { Ok(r) }
}

fn cloud3s_send(io: &Io, op: u8, params: &[u8]) -> Result<()> {
    io.send(&[&[0x0c, 2, 3, 0, 0, op], params].concat(), 64)
}

fn cloud3s(io: &Io, op: u8, size: usize) -> Result<Vec<u8>> {
    io.ask(&[0x0c, 2, 3, 1, 0, op], 64, 0, |r| r.len() >= 6 + size && r[0] == 0x0c && r[3] == 1 && r[5] == op)
}

fn cloud3s_battery(io: &Io) -> Result<Battery> {
    if cloud3s(io, 2, 1)?[6] != 2 {
        return Err(Error::Offline);
    }
    let level = cloud3s(io, 6, 3)?[6];
    if level > 100 {
        return Err(Error::Offline);
    }
    Ok((Some(level as u32), cloud3s(io, 0x48, 1)?[6] == 1))
}

fn alpha_send(io: &Io, cmd: u8, value: u8) -> Result<()> {
    io.send(&[0x21, 0xbb, cmd, value], 31)
}

fn alpha_battery(io: &Io) -> Result<Battery> {
    let ask = |cmd| io.ask(&[0x21, 0xbb, cmd], 31, 4, |_| true).map(|r| r[3]);
    if ask(3)? == 1 {
        return Err(Error::Offline);
    }
    if ask(0x0c)? == 1 {
        return Ok((None, true));
    }
    Ok((Some(ask(0x0b)? as u32), false))
}

fn alpha2(io: &Io, data: &[u8], min: usize, accept: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
    let nack = |r: &[u8]| r.starts_with(&[0xff, 2]) && r.get(14..16) == Some(&data[..2]);
    let r = io.ask(data, 64, 2, |r| nack(r) || accept(r))?;
    if nack(&r) {
        return rejected("unsupported command");
    }
    if r.len() < min { rejected("incomplete response") } else { Ok(r) }
}

fn alpha2_get(io: &Io, cmd: u8, sub: u8, min: usize) -> Result<Vec<u8>> {
    alpha2(io, &[cmd, sub], min, |r| r.starts_with(&[cmd + 1, sub]))
}

fn alpha2_battery(io: &Io) -> Result<Battery> {
    if alpha2_get(io, 0x52, 1, 3)?[2] == 0 {
        return Err(Error::Offline);
    }
    let r = alpha2_get(io, 0x50, 2, 4)?;
    if r[2] > 100 { rejected("battery level out of range") } else { Ok((Some(r[2] as u32), r[3] == 1)) }
}

fn alpha2_audio(io: &Io) -> Result<[u8; 12]> {
    let r = alpha2_get(io, 0x60, 2, 16)?;
    let mut a = [0; 12];
    a.copy_from_slice(&r[4..16]);
    if a[4] > 1 || a[5] > 20 || !(1..=3).contains(&a[11]) { rejected("unknown sound settings") } else { Ok(a) }
}

fn alpha_s(io: &Io, param: u8) -> Result<Vec<u8>> {
    io.send(&[6, 0, 1, 0, 0x9b, 0, 0, 0x68, 0x4a, 0x8e, param], 62)?;
    io.main.pause(100);
    let mut r = vec![0; 62];
    r[0] = 6;
    let n = io.main.input(&mut r)?;
    if n < 22 || r[0] != 6 || r[4] != 0x9b || r[5] & 0x80 == 0 { rejected("unknown response") } else { Ok(r) }
}

/// Decibels (Q8.8) to attenuation steps, with the thresholds of the vendor's software.
fn attenuation(q8: i16) -> i32 {
    let limits = [-40, -30, -20, -14, -10, -6, -3, -1];
    limits.iter().position(|l| (q8 as i32) < l * 256).map_or(0, |p| p as i32 - 8)
}

fn flight_battery(io: &Io) -> Result<Battery> {
    let r = io.ask(&[0x21, 0xff, 5], 20, 5, |r| matches!(r.len(), 15 | 20))?;
    let mv = u16::from_be_bytes([r[3], r[4]]);
    if mv > 0x100b {
        return Ok((None, true));
    }
    Ok((Some(flight_level(mv as f64)), false))
}

fn flight_level(v: f64) -> u32 {
    let level = if v <= 3648.0 {
        0.00125 * v
    } else if v > 3975.0 {
        100.0
    } else {
        0.00000002547505 * v.powi(4) - 0.0003900299 * v.powi(3) + 2.238321 * v.powi(2) - 5706.256 * v + 5452299.0
    };
    level.round() as u32
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    #[test]
    fn microphones() {
        let light = |effect, color, color2| Input { effect, color, color2, ..Default::default() };
        let f = Fake::default();
        writable(&read(&f.io(), QuadCast2).unwrap(), |id, i| write(&f.io(), QuadCast2, id, i));
        f.sent();
        write(&f.io(), QuadCastS, "effect", &light("static", [1, 2, 3], [4, 5, 6])).unwrap();
        let sent = f.sent();
        assert!(sent.len() == 8 && sent.iter().all(|s| s.1 == 65));
        assert_eq!(sent[0].0, [0, 4, 0x53, 0, 0, 0, 0, 0, 1]);
        assert_eq!((&sent[1].0[..], &sent[6].0), (&[0, 0x81, 1, 2, 3, 0x81, 4, 5, 6][..], &sent[1].0));
        assert_eq!((sent[4].0[1], &sent[4].0[0x3c..]), (8, &[0x28, 1, 0, 0xaa, 0x55][..]));
        assert_eq!(sent[7].0, [0, 4, 0xf2, 0, 0, 0, 0, 0, 0, 1]);

        write(&f.io(), QuadCast2, "brightness", &n(100)).unwrap();
        assert_eq!(f.sent(), [([&[0; 13][..], &[255]].concat(), 65), (vec![0, 4, 0xfd], 65)]);

        let ack = |a, b| [&[0xff, 1][..], &[0; 12], &[a, b]].concat();
        let replies = [(0x44, 3), (0x44, 4), (0x44, 4), (0x44, 4), (0x44, 4), (0x44, 4), (0x44, 4), (0x42, 2), (0x40, 1)].map(|(a, b)| ack(a, b));
        f.0.borrow_mut().replies = replies.into();
        write(&f.io(), QuadCast2S, "effect", &light("static", [1, 2, 3], [0; 3])).unwrap();
        let sent = f.sent();
        assert_eq!((sent.len(), sent[1].0.len(), sent[6].0.len()), (9, 64, 4 + 8 * 3));
        assert_eq!(sent[6].0[..7], [0x44, 4, 5, 0, 1, 2, 3]);
        assert!(write(&f.io(), QuadCast2S, "effect", &light("off", [0; 3], [0; 3])).is_err());
    }

    #[test]
    fn cloud_2() {
        let mut level = vec![6, 0xff, 0xbb, 2, 0, 0x0f, 0xa0, 73];
        level.resize(20, 0);
        let mut charging = vec![6, 0xff, 0xbb, 3, 1];
        charging.resize(20, 0);
        let f = Fake::new([&[6, 0xff, 0xbb, 9], &level, &charging]);
        let s = read(&f.io(), Cloud2).unwrap();
        assert_eq!(text(&s, "battery"), "73 %, charging");
        writable(&s, |id, i| write(&Fake::default().io(), Cloud2, id, i));
        assert_eq!(f.sent(), [(vec![6, 0xff, 0xbb, 2], 52), (vec![6, 0xff, 0xbb, 3], 52)]);
        let mut reply = vec![6, 0xff, 0xbb, 0x22, 15];
        reply.resize(20, 0);
        let f = Fake::new([&reply, &reply]);
        write(&f.io(), Cloud2, "idle", &n(15)).unwrap();
        assert_eq!(f.sent(), [(vec![6, 0xff, 0xbb, 0x22, 15], 52)]);
        assert!(write(&f.io(), Cloud2, "idle", &n(20)).is_err());
    }

    #[test]
    fn cloud_2_kingston() {
        let head = [6, 0, 2, 0, 0x9a, 0, 0, 0x68, 0x4a, 0x8e, 0x0a, 0, 0, 0, 0xbb];
        let f = Fake::new([&[], &[0x0b, 0, 0xbb, 2, 0, 0, 0, 55], &[], &[0x0b, 0, 0xbb, 3, 0, 0, 0, 0]]);
        let s = read(&f.io(), Cloud2Kingston).unwrap();
        assert_eq!(text(&s, "battery"), "55 %");
        writable(&s, |id, i| write(&Fake::default().io(), Cloud2Kingston, id, i));
        assert_eq!(f.sent(), [([&head[..], &[2]].concat(), 62), ([&head[..], &[3]].concat(), 62)]);
        write(&f.io(), Cloud2Kingston, "sidetone", &n(1)).unwrap();
        assert_eq!(f.sent(), [([&head[..], &[0x19, 1]].concat(), 62)]);
    }

    #[test]
    fn cloud_3() {
        writable(&read(&Fake::default().io(), Cloud3).unwrap(), |id, i| write(&Fake::default().io(), Cloud3, id, i));
        let f = Fake::default();
        write(&f.io(), Cloud3, "sidetone", &n(1)).unwrap();
        assert_eq!(f.sent(), [(vec![0x20, 0x86, 1], 62)]);
    }

    #[test]
    fn cloud_3s() {
        let f = Fake::new([&[0x0c, 2, 3, 1, 0, 2, 2], &[0x0c, 2, 3, 1, 0, 6, 80, 0x0f, 0xa0], &[0x0c, 2, 3, 1, 0, 0x48, 1]]);
        let s = read(&f.io(), Cloud3S).unwrap();
        assert_eq!(text(&s, "battery"), "80 %, charging");
        writable(&s, |id, i| write(&Fake::default().io(), Cloud3S, id, i));
        assert_eq!(f.sent()[0], (vec![0x0c, 2, 3, 1, 0, 2], 64));
        let f = Fake::new([&[0x0c, 2, 3, 1, 0, 2, 1]]);
        assert_eq!(read(&f.io(), Cloud3S).unwrap_err(), Error::Offline);
        f.sent();
        write(&f.io(), Cloud3S, "idle", &n(0)).unwrap();
        write(&f.io(), Cloud3S, "idle", &n(90)).unwrap();
        assert_eq!(f.sent(), [(vec![0x0c, 2, 3, 0, 0, 0x4a, 0x7a, 0xc0], 64), (vec![0x0c, 2, 3, 0, 0, 0x4a, 0x15, 0x18], 64)]);
        let mut g = vec![0.0; 10];
        (g[0], g[9]) = (-12.0, 12.0);
        write(&f.io(), Cloud3S, "eq", &gains(g)).unwrap();
        let sent = f.sent();
        assert_eq!(sent[0], (vec![0x0c, 2, 3, 0, 0, 0x5f, 0, 0xfb, 0x50], 64));
        assert_eq!(sent[9], (vec![0x0c, 2, 3, 0, 0, 0x5f, 9, 4, 0xb0, 1], 64));
    }

    #[test]
    fn cloud_alpha() {
        let f = Fake::new([&[0x21, 0xbb, 3, 0], &[0x21, 0xbb, 0x0c, 0], &[0x21, 0xbb, 0x0b, 64]]);
        let s = read(&f.io(), CloudAlpha).unwrap();
        assert_eq!(text(&s, "battery"), "64 %");
        writable(&s, |id, i| write(&Fake::default().io(), CloudAlpha, id, i));
        assert_eq!(f.sent(), [(vec![0x21, 0xbb, 3], 31), (vec![0x21, 0xbb, 0x0c], 31), (vec![0x21, 0xbb, 0x0b], 31)]);
        write(&f.io(), CloudAlpha, "sidetone", &n(128)).unwrap();
        write(&f.io(), CloudAlpha, "sidetone", &n(0)).unwrap();
        write(&f.io(), CloudAlpha, "idle", &n(20)).unwrap();
        write(&f.io(), CloudAlpha, "voice", &n(1)).unwrap();
        let sent: Vec<_> = f.sent().into_iter().map(|(b, _)| b).collect();
        assert_eq!(sent, [vec![0x21, 0xbb, 0x10, 1], vec![0x21, 0xbb, 0x11, 128], vec![0x21, 0xbb, 0x10], vec![0x21, 0xbb, 0x12, 20], vec![0x21, 0xbb, 0x13, 1]]);
        let f = Fake::new([&[0x21, 0xbb, 3, 0], &[0x21, 0xbb, 0x0c, 1]]);
        assert_eq!(text(&read(&f.io(), CloudAlpha).unwrap(), "battery"), "Charging");
    }

    #[test]
    fn cloud_alpha_2() {
        let audio = [0x61, 2, 0, 0, 9, 8, 7, 6, 1, 10, 5, 4, 0x82, 3, 2, 1];
        let f = Fake::new([&[0x53, 1, 1], &[0x51, 2, 90, 0], &audio]);
        let s = read(&f.io(), CloudAlpha2).unwrap();
        writable(&s, |id, i| write(&Fake::default().io(), CloudAlpha2, id, i));
        assert_eq!((text(&s, "sidetone"), text(&s, "eq_preset"), text(&s, "chatmix")), (json!(10), json!(0), json!("Game 60 %, chat 100 %")));
        f.sent();
        let mut ack = [0; 64];
        (ack[0], ack[1], ack[14], ack[15]) = (0xff, 1, 0x60, 1);
        let f = Fake::new([&audio, &ack]);
        write(&f.io(), CloudAlpha2, "sidetone", &n(20)).unwrap();
        assert_eq!(f.sent(), [(vec![0x60, 2], 64), (vec![0x60, 1, 9, 8, 7, 6, 1, 20, 5, 4, 0x82, 3, 2, 1], 64)]);
        ack[1] = 2;
        let f = Fake::new([&audio, &ack]);
        assert!(matches!(write(&f.io(), CloudAlpha2, "eq_preset", &n(2)), Err(Error::Rejected(_))));
    }

    #[test]
    fn cloud_alpha_s() {
        let mut r = [0; 62];
        (r[0], r[4], r[5], r[14]) = (6, 0x9b, 0x80, 1);
        r[16..18].copy_from_slice(&(-2 * 256i16).to_be_bytes());
        let f = Fake::new([&r]);
        let s = read(&f.io(), CloudAlphaS).unwrap();
        writable(&s, |id, i| write(&Fake::default().io(), CloudAlphaS, id, i));
        assert_eq!((text(&s, "sidetone"), text(&s, "mic_state"), text(&s, "chatmix")), (json!(true), json!("Active"), json!("Game 88 %, chat 100 %")));
        f.sent();
        let f = Fake::new([&r, &r, &r]);
        write(&f.io(), CloudAlphaS, "sidetone", &n(1)).unwrap();
        assert_eq!(f.sent(), [(vec![6, 0, 1, 0, 0x9b, 0, 0, 0x68, 0x4a, 0x8e, 9], 62)]);
        write(&f.io(), CloudAlphaS, "sidetone", &n(0)).unwrap();
        assert_eq!(f.sent()[1], (vec![6, 0, 1, 0, 0x9b, 0, 0, 0x68, 0x4a, 0x8e, 7], 62));
        assert_eq!([0, -256, -257, -41 * 256].map(attenuation), [0, 0, -1, -8]);
    }

    #[test]
    fn cloud_flight() {
        let mut r = [0; 20];
        (r[3], r[4]) = (0x10, 0x0c);
        let f = Fake::new([&r]);
        assert_eq!(text(&read(&f.io(), CloudFlight).unwrap(), "battery"), "Charging");
        assert_eq!(f.sent(), [(vec![0x21, 0xff, 5], 20)]);
        assert_eq!([3648.0, 3976.0].map(flight_level), [5, 100]);
        assert!((3649..=3975).all(|v| flight_level(v as f64) <= 100));
    }
}
