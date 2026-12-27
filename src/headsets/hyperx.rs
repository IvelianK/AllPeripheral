// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2021-2025 Matt Silva, Morgan Guimard, Logan Phillips and OpenRGB contributors
// SPDX-FileCopyrightText: 2025 SunstriderEx
// SPDX-FileCopyrightText: 2026 omarafifi-1
// SPDX-FileCopyrightText: 2026 Just-Haze
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-FileCopyrightText: 2023 Lennard Kittner
// SPDX-FileCopyrightText: 2026 Battery Hub contributors
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
use super::{others::effects, *};

#[derive(Clone, Copy)]
pub enum Variant {
    Cloud2,
    Cloud2Kingston,
    Cloud2Core,
    Stinger2,
    Cloud3,
    Cloud3Wireless,
    Cloud3S,
    CloudAlpha,
    CloudAlpha2,
    CloudAlphaS,
    CloudFlight,
    CloudFlight2,
    /// Microphones: lighting only.
    QuadCastS,
    QuadCast2,
    /// The other half of the QuadCast 2, without its lighting.
    QuadCast2Mic,
    QuadCast2S,
}
use Variant::*;

const PATTERNS: [&str; 4] = ["Cardioid", "Omnidirectional", "Stereo", "Bidirectional"];

fn sidetone_level(min: i8, max: i8, unit: &'static str) -> Setting {
    unread("sidetone_level", SOUND, "Sidetone level", Kind::Range { min: min as f64, max: max as f64, step: 1.0, unit }, "")
}

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    Ok(match v {
        Cloud2 => vec![battery(cloud2_battery(|cmd| cloud2(io, cmd, 0)))?, idle(90, 1)],
        Cloud2Kingston => vec![battery(cloud2_battery(|cmd| kingston(io, cmd, 0)))?, sidetone_toggle(), known(idle(30, 1), kingston(io, 0x1a, 0).ok().map(|r| r[4]))],
        Cloud3 => vec![
            with(sidetone_toggle(), cloud3(io, 6)?.map(|v| v != 0)),
            known(sidetone_level(-60, -6, "dB"), cloud3(io, 5)?.map(|v| v as i8)),
        ],
        Stinger2 => {
            let ask = |cmd| stinger(io, cmd);
            let r = ask(2)?;
            let get = |cmd| ask(cmd).ok().map(|r| r[4]);
            // Without the millivolts there is no reading.
            let level = if r[5..7] != [0, 0] && r[7] <= 100 { Ok((Some(r[7] as u32), ask(3)?[4] == 1)) } else { rejected("battery level out of range") };
            vec![
                battery(level)?,
                with(sidetone_toggle(), get(6).filter(|v| *v < 2).map(|v| v == 1)),
                known(idle(90, 1), get(7)),
            ].into_iter().chain(get(5).filter(|v| *v < 2).map(|v| mic_state(v == 1))).collect()
        }
        Cloud2Core => {
            let ask = |cmd| core(io, cmd);
            if ask(0x82)?[2] != 1 {
                return Err(Error::Offline);
            }
            let r = ask(0x89)?;
            let get = |cmd| ask(cmd).ok().map(|r| r[2]);
            vec![
                battery(if r[2..4] != [0, 0] && r[4] <= 100 { Ok((Some(r[4] as u32), get(0x8a) == Some(1))) } else { rejected("battery level out of range") })?,
                with(sidetone_toggle(), get(0x84).filter(|v| *v < 2).map(|v| v == 1)),
                known(sidetone_level(-5, 5, ""), get(0x88).map(|v| v as i8)),
                with(toggle("mic_gate", MIC, "Noise gate"), get(0x8d).filter(|v| *v < 2).map(|v| v == 1)),
                known(idle(90, 1), get(0x85)),
            ].into_iter().chain(get(0x86).filter(|v| *v < 2).map(|v| mic_state(v == 1))).collect()
        }
        CloudFlight2 => {
            let r = io.ask(&[0x50, 2], 2, 4, |r| r.starts_with(&[0x51, 2]))?;
            vec![battery(if (1..=100).contains(&r[2]) { Ok((Some(r[2] as u32), r[3] == 1)) } else { rejected("battery level out of range") })?]
        }
        Cloud3Wireless => {
            if cloud3w(io, 0x82)?[2] != 1 {
                return Err(Error::Offline);
            }
            let level = cloud3w(io, 0x89)?[4];
            let charging = cloud3w(io, 0x8a)?[2] == 1;
            let get = |cmd| cloud3w(io, cmd).ok().map(|r| r[2]);
            // The receiver answers with what it knew and only then asks the headset.
            get(0x88);
            vec![
                battery(if level <= 100 { Ok((Some(level as u32), charging)) } else { rejected("battery level out of range") })?,
                with(sidetone_toggle(), get(0x84).map(|v| v == 1)),
                known(sidetone_level(0, 5, ""), get(0x88)),
                known(idle(90, 1), get(0x85)),
            ].into_iter().chain(get(0x86).map(|v| mic_state(v == 1))).collect()
        }
        Cloud3S => {
            let mut s = vec![battery(cloud3s_battery(io))?];
            let get = |op| cloud3s(io, op, 1).ok().map(|r| r[6]).filter(|v| *v != 0xff);
            let seconds = cloud3s(io, 0x4b, 2).ok().map(|r| u16::from_be_bytes([r[6], r[7]]));
            s.push(with(sidetone_toggle(), get(0x16).map(|v| v == 1)));
            // Here 0xff is -1 dB.
            s.push(known(sidetone_level(-6, 6, "dB"), cloud3s(io, 0x45, 1).ok().map(|r| r[6] as i8)));
            s.push(eq(octaves(), 8));
            s.push(known(idle(90, 1), seconds.map(|s| if s == NEVER { 0 } else { s / 60 })));
            s.push(with(toggle("voice", SOUND, "Voice prompts"), get(0x14).map(|v| v == 1)));
            s.extend(get(4).map(|v| mic_state(v == 1)));
            s
        }
        CloudAlpha => {
            let mut s = vec![battery(alpha_battery(io))?, sidetone(128)];
            let get = |cmd| io.ask(&[0x21, 0xbb, cmd], 31, 4, |r| r.starts_with(&[0x21, 0xbb, cmd])).ok().map(|r| r[3]);
            s.push(known(idle(90, 1), get(7)));
            s.push(with(toggle("voice", SOUND, "Voice prompts"), get(9).filter(|v| *v < 2).map(|v| v == 1)));
            s.extend(get(5).filter(|v| *v < 2).map(|v| mic_state(v == 1)));
            s
        }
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
        QuadCast2Mic => vec![
            known(choice("mic_pattern", MIC, "Pickup pattern", &PATTERNS), quadcast2(io, 0x85)?),
            with(toggle("mic_mute", MIC, "Microphone muted"), quadcast2(io, 0x86)? != 0),
            with(toggle("mic_low_cut", MIC, "Low-cut filter"), quadcast2(io, 0x87)? != 0),
            info("mic_level", "Microphone gain", format!("{} %", quadcast2(io, 0x88)?.min(100))),
        ],
        QuadCastS => vec![effects(&[("off", "Off", 0, false), ("static", "Static, top and bottom", 2, false)])],
        QuadCast2S => vec![effects(&[("off", "Off", 0, false), ("static", "Static", 1, false)])],
        QuadCast2 => vec![unread("brightness", LIGHT, "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, "")],
    })
}

/// The battery alone, asked as in `read`, with what `read` asks before it. Empty if there is nothing to save.
pub fn charge(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    Ok(vec![battery(match v {
        Cloud2Kingston => cloud2_battery(|cmd| kingston(io, cmd, 0)),
        Cloud3Wireless => {
            if cloud3w(io, 0x82)?[2] != 1 {
                return Err(Error::Offline);
            }
            let level = cloud3w(io, 0x89)?[4];
            let charging = cloud3w(io, 0x8a)?[2] == 1;
            if level <= 100 { Ok((Some(level as u32), charging)) } else { rejected("battery level out of range") }
        }
        Cloud3S => cloud3s_battery(io),
        CloudAlpha => alpha_battery(io),
        CloudAlpha2 => alpha2_battery(io),
        _ => return Ok(vec![]),
    })?])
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
        (Stinger2, "sidetone") => io.send(&[6, 0xff, 0xbb, 0x21, n], 20),
        (Stinger2, "idle") => io.send(&[6, 0xff, 0xbb, 0x22, n], 20),
        (Cloud2Core, "sidetone") => io.send(&[0x66, 1, n], 64),
        (Cloud2Core, "sidetone_level") => io.send(&[0x66, 5, n], 64),
        (Cloud2Core, "mic_gate") => io.send(&[0x66, 0x0f, n], 64),
        (Cloud2Core, "idle") => io.send(&[0x66, 2, n], 64),
        (Cloud3, "sidetone") => io.main.feature(&padded(&[0x20, 0x86, n], 62)),
        (Cloud3, "sidetone_level") => io.main.feature(&padded(&[0x20, 0x85, n], 62)),
        (Cloud3Wireless, "sidetone") => cloud3w_send(io, 1, n),
        (Cloud3Wireless, "sidetone_level") => cloud3w_send(io, 5, n),
        (Cloud3Wireless, "idle") => cloud3w_send(io, 2, n),
        (Cloud3S, "sidetone_level") => cloud3s_send(io, 0x44, &[n]),
        (Cloud3S, "voice") => cloud3s_send(io, 0x0b, &[n]),
        (Cloud3S, "sidetone") => cloud3s_send(io, 0x0d, &[n]),
        (Cloud3S, "idle") => {
            let seconds = if n == 0 { NEVER } else { i.n * 60 };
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
        (QuadCast2Mic, "mic_pattern" | "mic_mute" | "mic_low_cut") => {
            let cmd = match id {
                "mic_pattern" => 5,
                "mic_mute" => 6,
                _ => 7,
            };
            io.send(&[0x77, cmd, n], 64)?;
            io.main.pause(10);
            if quadcast2(io, cmd | 0x80)? == n { Ok(()) } else { rejected("it answered with a different value") }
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

fn quadcast2(io: &Io, cmd: u8) -> Result<u8> {
    Ok(io.ask(&[0x77, cmd], 64, 3, |r| r.starts_with(&[0x77, cmd]))?[2])
}

/// Not every version answers.
fn cloud3(io: &Io, cmd: u8) -> Result<Option<u8>> {
    io.main.feature(&padded(&[0x20, cmd], 62))?;
    io.main.pause(500);
    let mut b = [0; 62];
    b[0] = 0x20;
    Ok(io.main.get_feature(&mut b).ok().filter(|n| *n > 2 && b[..2] == [0x20, cmd]).map(|_| b[2]))
}

fn cloud3w_send(io: &Io, cmd: u8, value: u8) -> Result<()> {
    io.send(&[0x66, cmd, value], 62)
}

fn cloud3w(io: &Io, cmd: u8) -> Result<Vec<u8>> {
    io.ask(&[0x66, cmd], 62, 5, |r| r.starts_with(&[0x66, cmd]))
}

fn core(io: &Io, cmd: u8) -> Result<Vec<u8>> {
    io.ask(&[0x66, cmd], 64, 5, |r| r.starts_with(&[0x66, cmd]))
}

fn stinger(io: &Io, cmd: u8) -> Result<Vec<u8>> {
    io.ask(&[6, 0xff, 0xbb, cmd], 20, 8, |r| r.starts_with(&[6, 0xff, 0xbb, cmd]))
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

/// Seconds the vendor's software sends to never power off.
const NEVER: u16 = 0x7ac0;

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
        let s = read_all(&f, |io| read(io, Cloud2));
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
        let f = Fake::new([&[], &[0x0b, 0, 0xbb, 2, 0, 0, 0, 55], &[], &[0x0b, 0, 0xbb, 3, 0, 0, 0, 0], &[], &[0x0b, 0, 0xbb, 0x1a, 20, 0, 0, 0]]);
        assert_eq!(alone(&f, |io| read(io, Cloud2Kingston), |io| charge(io, Cloud2Kingston)), (3, 2));
        let s = read_all(&f, |io| read(io, Cloud2Kingston));
        assert_eq!((text(&s, "battery"), text(&s, "idle")), (json!("55 %"), json!(20)));
        writable(&s, |id, i| write(&Fake::default().io(), Cloud2Kingston, id, i));
        assert_eq!(f.sent(), [([&head[..], &[2]].concat(), 62), ([&head[..], &[3]].concat(), 62), ([&head[..], &[0x1a]].concat(), 62)]);
        write(&f.io(), Cloud2Kingston, "sidetone", &n(1)).unwrap();
        assert_eq!(f.sent(), [([&head[..], &[0x19, 1]].concat(), 62)]);
    }

    /// The two new ones, that say each thing with one number and are told it with another.
    #[test]
    fn everything_comes_back() {
        use std::collections::BTreeMap;
        for m in models::MODELS.iter() {
            let sim: Box<dyn Port> = match m.proto {
                Proto::HyperX(Stinger2) => crate::fuzz::Kept::new(BTreeMap::from([(2, 0), (3, 1), (5, 1), (6, 1), (7, 20)]), |all: &mut BTreeMap<u8, u8>, d| {
                    assert_eq!((d.len(), &d[..3]), (20, &[6, 0xff, 0xbb][..]));
                    if let 0x21 | 0x22 = d[3] {
                        all.insert(d[3] - 0x1b, d[4]);
                        return vec![];
                    }
                    vec![vec![6, 0xff, 0xbb, d[3], all[&d[3]], 0x0f, 0xa0, 73]]
                }),
                Proto::HyperX(Cloud2Core) => crate::fuzz::Kept::new(BTreeMap::from([(0x82, 1), (0x8a, 1), (0x84, 1), (0x88, 0xfb), (0x8d, 1), (0x85, 20), (0x86, 0)]), |all: &mut BTreeMap<u8, u8>, d| {
                    assert_eq!((d.len(), d[0]), (64, 0x66));
                    let to = match d[1] {
                        0x89 => return vec![vec![0x66, 0x89, 0x0f, 0xa0, 71]],
                        1 => 0x84,
                        2 => 0x85,
                        5 => 0x88,
                        0x0f => 0x8d,
                        ask => return vec![vec![0x66, ask, all[&ask], 0, 0]],
                    };
                    all.insert(to, d[2]);
                    vec![]
                }),
                _ => continue,
            };
            crate::fuzz::contract(&mut Headset::new(m, Io::new(sim, None)), &[]);
        }
    }

    #[test]
    fn stinger_2() {
        let r = |cmd, v, level| vec![6, 0xff, 0xbb, cmd, v, 0x0f, 0xa0, level];
        let f = Fake::new([&r(2, 0, 73)[..], &r(3, 1, 0), &r(6, 1, 0), &r(7, 20, 0), &r(5, 1, 0)]);
        let s = read(&f.io(), Stinger2).unwrap();
        assert_eq!((text(&s, "battery"), text(&s, "sidetone"), text(&s, "idle"), text(&s, "mic_state")), (json!("73 %, charging"), json!(true), json!(20), json!("Muted")));
        writable(&s, |id, i| write(&Fake::default().io(), Stinger2, id, i));
        assert_eq!(f.sent()[0], (vec![6, 0xff, 0xbb, 2], 20));
        write(&f.io(), Stinger2, "idle", &n(30)).unwrap();
        write(&f.io(), Stinger2, "sidetone", &n(1)).unwrap();
        assert_eq!(f.sent(), [(vec![6, 0xff, 0xbb, 0x22, 30], 20), (vec![6, 0xff, 0xbb, 0x21, 1], 20)]);
    }

    #[test]
    fn cloud_2_core() {
        let f = Fake::new([&[0x66, 0x82, 1, 0, 0], &[0x66, 0x89, 0x0f, 0xa0, 71], &[0x66, 0x8a, 1, 0, 0], &[0x66, 0x84, 1, 0, 0], &[0x66, 0x88, 0xfb, 0, 0], &[0x66, 0x8d, 1, 0, 0], &[0x66, 0x85, 20, 0, 0], &[0x66, 0x86, 0, 0, 0]]);
        let s = read(&f.io(), Cloud2Core).unwrap();
        assert_eq!((text(&s, "battery"), text(&s, "sidetone"), text(&s, "sidetone_level")), (json!("71 %, charging"), json!(true), json!(-5)));
        assert_eq!((text(&s, "mic_gate"), text(&s, "idle"), text(&s, "mic_state")), (json!(true), json!(20), json!("Active")));
        writable(&s, |id, i| write(&Fake::default().io(), Cloud2Core, id, i));
        f.sent();
        write(&f.io(), Cloud2Core, "sidetone_level", &n(-5i16 as u16)).unwrap();
        write(&f.io(), Cloud2Core, "mic_gate", &n(0)).unwrap();
        assert_eq!(f.sent(), [(vec![0x66, 5, 0xfb], 64), (vec![0x66, 0x0f], 64)]);
        assert_eq!(read(&Fake::new([&[0x66, 0x82, 0, 0, 0]]).io(), Cloud2Core).err(), Some(Error::Offline));
    }

    #[test]
    fn cloud_flight_2() {
        let f = Fake::new([&[0xfb, 0x0a, 0, 1], &[0x51, 2, 80, 1]]);
        assert_eq!(text(&read(&f.io(), CloudFlight2).unwrap(), "battery"), "80 %, charging");
        assert_eq!(f.sent(), [(vec![0x50, 2], 2)]);
    }

    #[test]
    fn cloud_3() {
        writable(&read(&Fake::default().io(), Cloud3).unwrap(), |id, i| write(&Fake::default().io(), Cloud3, id, i));
        let f = Fake::default();
        write(&f.io(), Cloud3, "sidetone", &n(1)).unwrap();
        write(&f.io(), Cloud3, "sidetone_level", &n(-6i16 as u16)).unwrap();
        assert_eq!(f.sent(), [(vec![0x20, 0x86, 1], 62), (vec![0x20, 0x85, 0xfa], 62)]);
        let s = read(&Fake::new([&[0x20, 6, 1], &[0x20, 5, 0xc4]]).io(), Cloud3).unwrap();
        assert_eq!((text(&s, "sidetone"), text(&s, "sidetone_level")), (json!(true), json!(-60)));
        // The answer to another question.
        let s = read(&Fake::new([&[0x20, 5, 0xc4], &[0x20, 6, 1]]).io(), Cloud3).unwrap();
        assert_eq!((text(&s, "sidetone"), text(&s, "sidetone_level")), (Value::Null, Value::Null));
    }

    #[test]
    fn cloud_3_wireless() {
        let f = Fake::new([&[0x66, 0x82, 1, 0, 0], &[0x66, 0x0d, 0, 0, 9], &[0x66, 0x89, 0, 0, 71], &[0x66, 0x8a, 2, 0, 0], &[0x66, 0x88, 0, 0, 0], &[0x66, 0x84, 1, 0, 0], &[0x66, 0x88, 4, 0, 0], &[0x66, 0x85, 20, 0, 0], &[0x66, 0x86, 1, 0, 0]]);
        assert_eq!(alone(&f, |io| read(io, Cloud3Wireless), |io| charge(io, Cloud3Wireless)), (8, 3));
        let s = read_all(&f, |io| read(io, Cloud3Wireless));
        writable(&s, |id, i| write(&Fake::default().io(), Cloud3Wireless, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "mic_state")), (json!("71 %"), json!("Muted")));
        assert_eq!((text(&s, "sidetone"), text(&s, "sidetone_level"), text(&s, "idle")), (json!(true), json!(4), json!(20)));
        f.sent();
        for (id, v) in [("sidetone", 1), ("sidetone_level", 5), ("idle", 30)] {
            write(&f.io(), Cloud3Wireless, id, &n(v)).unwrap();
        }
        assert_eq!(f.sent(), [(vec![0x66, 1, 1], 62), (vec![0x66, 5, 5], 62), (vec![0x66, 2, 30], 62)]);
        assert_eq!(read(&Fake::new([&[0x66, 0x82, 0, 0, 0]]).io(), Cloud3Wireless).unwrap_err(), Error::Offline);
    }

    #[test]
    fn quadcast_2_controls() {
        let f = Fake::new([&[0x77, 0x85, 2], &[0x77, 0x86, 0], &[0x77, 0x87, 1], &[0x77, 0x88, 28]]);
        let s = read_all(&f, |io| read(io, QuadCast2Mic));
        writable(&s, |id, i| write(&Fake::default().io(), QuadCast2Mic, id, i));
        assert_eq!((text(&s, "mic_pattern"), text(&s, "mic_mute"), text(&s, "mic_low_cut"), text(&s, "mic_level")), (json!(2), json!(false), json!(true), json!("28 %")));
        // The echo of the change comes before the answer.
        let f = Fake::new([&[0x77, 5, 3], &[0x77, 0x85, 3]]);
        write(&f.io(), QuadCast2Mic, "mic_pattern", &n(3)).unwrap();
        assert_eq!(f.sent(), [(vec![0x77, 5, 3], 64), (vec![0x77, 0x85], 64)]);
        assert!(matches!(write(&Fake::new([&[0x77, 0x86, 0]]).io(), QuadCast2Mic, "mic_mute", &n(1)), Err(Error::Rejected(_))));
    }

    #[test]
    fn cloud_3s() {
        let f = Fake::new([&[0x0c, 2, 3, 1, 0, 2, 2], &[0x0c, 2, 3, 1, 0, 6, 80, 0x0f, 0xa0], &[0x0c, 2, 3, 1, 0, 0x48, 1]]);
        assert_eq!(alone(&f, |io| read(io, Cloud3S), |io| charge(io, Cloud3S)), (8, 3));
        let s = read_all(&f, |io| read(io, Cloud3S));
        assert_eq!(text(&s, "battery"), "80 %, charging");
        writable(&s, |id, i| write(&Fake::default().io(), Cloud3S, id, i));
        assert_eq!(f.sent()[0], (vec![0x0c, 2, 3, 1, 0, 2], 64));
        write(&f.io(), Cloud3S, "sidetone_level", &n(-6i16 as u16)).unwrap();
        write(&f.io(), Cloud3S, "voice", &n(1)).unwrap();
        let sent = f.sent();
        assert_eq!(sent[sent.len() - 2..], [(vec![0x0c, 2, 3, 0, 0, 0x44, 0xfa], 64), (vec![0x0c, 2, 3, 0, 0, 0x0b, 1], 64)]);
        let r = |op, a, b| vec![0x0c, 2, 3, 1, 0, op, a, b, 0];
        f.0.borrow_mut().replies = vec![r(2, 2, 0), r(6, 80, 0x0f), r(0x48, 0, 0), r(0x4b, 4, 0xb0), r(0x16, 1, 0), r(0x45, 0xff, 0), r(0x14, 0, 0), r(4, 1, 0)].into();
        assert_eq!(alone(&f, |io| read(io, Cloud3S), |io| charge(io, Cloud3S)), (8, 3));
        let s = read_all(&f, |io| read(io, Cloud3S));
        assert_eq!((text(&s, "sidetone"), text(&s, "sidetone_level"), text(&s, "idle")), (json!(true), json!(-1), json!(20)));
        assert_eq!((text(&s, "voice"), text(&s, "mic_state")), (json!(false), json!("Muted")));
        assert!(s.iter().any(|s| matches!(s.kind, Kind::Bands { min: -8, max: 8, .. })));
        let f = Fake::new([&[0x0c, 2, 3, 1, 0, 2, 1]]);
        assert_eq!(read(&f.io(), Cloud3S).unwrap_err(), Error::Offline);
        f.sent();
        write(&f.io(), Cloud3S, "idle", &n(0)).unwrap();
        write(&f.io(), Cloud3S, "idle", &n(90)).unwrap();
        assert_eq!(f.sent(), [(vec![0x0c, 2, 3, 0, 0, 0x4a, 0x7a, 0xc0], 64), (vec![0x0c, 2, 3, 0, 0, 0x4a, 0x15, 0x18], 64)]);
        let mut g = vec![0.0; 10];
        (g[0], g[9]) = (-8.0, 8.0);
        write(&f.io(), Cloud3S, "eq", &gains(g)).unwrap();
        let sent = f.sent();
        assert_eq!(sent[0], (vec![0x0c, 2, 3, 0, 0, 0x5f, 0, 0xfc, 0xe0], 64));
        assert_eq!(sent[9], (vec![0x0c, 2, 3, 0, 0, 0x5f, 9, 3, 0x20, 1], 64));
    }

    #[test]
    fn cloud_alpha() {
        let f = Fake::new([&[0x21, 0xbb, 3, 0], &[0x21, 0xbb, 0x0c, 0], &[0x21, 0xbb, 0x0b, 64], &[0x21, 0xbb, 7, 30], &[0x21, 0xbb, 9, 1], &[0x21, 0xbb, 5, 0]]);
        assert_eq!(alone(&f, |io| read(io, CloudAlpha), |io| charge(io, CloudAlpha)), (6, 3));
        let s = read_all(&f, |io| read(io, CloudAlpha));
        assert_eq!((text(&s, "battery"), text(&s, "idle"), text(&s, "voice"), text(&s, "mic_state")), (json!("64 %"), json!(30), json!(true), json!("Active")));
        writable(&s, |id, i| write(&Fake::default().io(), CloudAlpha, id, i));
        assert_eq!(f.sent()[..3], [(vec![0x21, 0xbb, 3], 31), (vec![0x21, 0xbb, 0x0c], 31), (vec![0x21, 0xbb, 0x0b], 31)]);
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
        assert_eq!(alone(&f, |io| read(io, CloudAlpha2), |io| charge(io, CloudAlpha2)), (3, 2));
        let s = read_all(&f, |io| read(io, CloudAlpha2));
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
        let s = read_all(&f, |io| read(io, CloudAlphaS));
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
