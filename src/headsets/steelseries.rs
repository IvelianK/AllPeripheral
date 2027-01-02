// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2022 Giacomo Furlan and Linux-Arctis-Manager contributors
// SPDX-FileCopyrightText: 2026 Tomasz Gorczyca (eldiablo123)
// SPDX-FileCopyrightText: 2026 loteran
// SPDX-FileCopyrightText: 2026 Overbuilt Works
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
use super::*;

#[derive(Clone, Copy)]
pub enum Variant {
    Arctis1,
    /// And the wired Arctis Pro, whose lights are not known. It answers nothing.
    Arctis5 { lights: bool },
    Arctis7,
    Arctis7Plus,
    Arctis9,
    ArctisPro,
    /// The base station of the Arctis Pro.
    GameDac,
    GameBuds,
    Nova3,
    Nova3P,
    Nova4,
    Nova5,
    /// `percent`: battery arrives as a percentage rather than quarters.
    Nova7 { percent: bool, mix: bool },
    Nova7Gen2 { mix: bool },
    NovaPro,
    /// The base station of the wired one: no battery, Bluetooth or noise cancellation. It must never be asked for `b0`.
    NovaProWired,
    NovaElite,
    NovaProOmni,
    Siberia350,
}
use Variant::*;

const NOVA_3P_IDLE: [u16; 10] = [0, 1, 5, 10, 15, 30, 45, 60, 75, 90];
const NOVA_PRO_IDLE: [u16; 7] = [0, 1, 5, 10, 15, 30, 60];
const PRESETS: [&str; 19] = ["Flat", "Bass Boost", "Focus", "Smiley", "Custom", "Apex Legends", "Baldur's Gate 3", "CoD MWII", "CoD Warzone 2", "Destiny 2", "Diablo IV", "Fortnite", "FPS Footsteps", "GTA V", "Minecraft", "Overwatch 2", "PUBG", "Rainbow Six Siege", "Rocket League"];
const CUSTOM: usize = 4;
const STREAM: &str = "Stream output";
/// Volumes of the stream output, by position in the command. The second one has no known use.
const MIX: [(usize, &str, &str); 3] = [(0, "stream_main", "Main volume"), (2, "stream_aux", "Auxiliary input"), (3, "stream_mic", "Microphone")];
/// Taps of the earbuds that can change, by position in the table of the `c9` command.
const TAPS: [(usize, &str, &str); 4] = [(0, "buttons_right_1", "Right earbud: one tap"), (3, "buttons_right_2", "Right earbud: two taps"), (9, "buttons_left_1", "Left earbud: one tap"), (12, "buttons_left_2", "Left earbud: two taps")];
const TABLE: usize = 14;
/// Bytes of the ten bands: frequency, filter type, gain and Q of each.
const BANDS: usize = 60;

/// What the official program sends for each level: sidetone, noise reduction and compression.
const SIDETONE_5: [[u8; 2]; 4] = [[0, 0], [0, 1], [0x80, 1], [0, 4]];
const NOISE_5: [[u8; 2]; 4] = [[0xff, 0x7f], [0xff, 0x4f], [0, 0x20], [0, 0]];
const DRC_5: [[u8; 3]; 4] = [[0, 1, 0], [0x80, 1, 0x0c], [0, 2, 6], [0, 4, 0xfa]];
/// Volumes of the stream output of the GameDAC, in the order they are sent, and where its settings start to say them.
const MIX_DAC: [(&str, &str); 4] = [("stream_game", "Game"), ("stream_chat", "Chat"), ("stream_aux", "Auxiliary input"), ("stream_mic", "Microphone")];
const MIX_DAC_AT: usize = 59;

fn light(id: &'static str, label: &str) -> Setting {
    let options = vec![EffectOpt { value: "static", label: "Static", colors: 1, exact: true, ..Default::default() }];
    unread(id, LIGHT, label, Kind::Effect { options, keys: vec![] }, "")
}

/// Commands and settings of the GameDAC, with the command first.
fn dac(io: &Io) -> Result<Vec<u8>> {
    io.ask(&[0, 0x20], 65, MIX_DAC_AT + MIX_DAC.len(), |r| r[0] == 0x20)
}

fn mic_volume(max: u16) -> Setting {
    range("mic_volume", MIC, "Microphone volume", max)
}

/// Its speeds are 3, 6 and 9 out of the 10 of the source.
fn nova_3_light(id: &'static str, label: &str) -> Setting {
    let o = |value, label, colors, speed| EffectOpt { value, label, colors, speed, ..Default::default() };
    let options = vec![o("off", "Off", 0, false), o("static", "Static", 1, false), o("breathing", "Breathing", 1, true), o("spectrum", "Spectrum", 0, true)];
    unread(id, LIGHT, label, Kind::Effect { options, keys: vec![] }, "")
}

/// The lights of one side: the effect, which side it is for and its order to apply it.
fn nova_3_lights(left: bool, i: &Input) -> Option<Vec<Vec<u8>>> {
    let [r, g, b] = i.color;
    let [slow, fast] = *[[0x2c, 0x5b], [0x1c, 0x34], [0x0c, 0x0d]].get((i.speed as usize).clamp(1, 3) - 1)?;
    let mut m = vec![0; 521];
    (m[0], m[1], m[2], m[0x0d], m[0x0e], m[0x15], m[0x17]) = (6, 0xaa, !left as u8, slow, fast, 0x55, 0x96);
    match i.effect {
        "off" => m.clear(),
        "static" => {
            (m[0x0d], m[0x0e], m[0x1d], m[0x25]) = (0x98, 0x3a, 1, 2);
            m[0x2d..0x31].copy_from_slice(&[r, g, b, 0xff]);
        }
        "breathing" => {
            m[0x25] = 3;
            m[0x29..0x2c].copy_from_slice(&[r, g, b]);
            m[0x30..0x35].copy_from_slice(&[0x7f, r, g, b, 0x7f]);
        }
        "spectrum" => {
            m[0x25] = 7;
            m[0x26..0x45].copy_from_slice(&[
                0xff, 0, 0, 0xff, 0, 0, 0, 0xff, 0xff, 0, 0x2b, 0, 0xff, 0, 0x2b, 0, 0xff, 0xff, 0x2b, 0, 0, 0xff, 0x2b, 0xff, 0, 0xff, 0x2b, 0xff, 0, 0, 0x26,
            ]);
        }
        _ => return None,
    }
    let on = if m.is_empty() { 0 } else { 0x0a };
    let side = [vec![6, 0xa5, if left { 1 } else { 2 }, on], vec![6, if left { 0xa3 } else { 9 }]].map(|r| padded(&r, 64));
    Some((!m.is_empty()).then_some(m).into_iter().chain(side).collect())
}

fn mic_light() -> Setting {
    range("mic_light", MIC, "Mute light brightness", 3)
}

fn limiter() -> Setting {
    toggle("limiter", SOUND, "Volume limiter")
}

fn mic_volume_from_1() -> Setting {
    from_1(mic_volume(10))
}

fn from_1(s: Setting) -> Setting {
    let Kind::Range { max, step, unit, .. } = s.kind else { return s };
    Setting { kind: Kind::Range { min: 1.0, max, step, unit }, ..s }
}

fn options(id: &'static str, group: &'static str, label: &str, options: &[(u8, &str)]) -> Setting {
    unread(id, group, label, Kind::Choice { options: options.iter().map(|(v, l)| opt(*v, *l)).collect() }, "")
}

fn long_range() -> Setting {
    toggle("long_range", LINK, "Longer range")
}

fn bt_on() -> Setting {
    toggle("bt_on", LINK, "Turn on Bluetooth at startup")
}

fn bt_call() -> Setting {
    choice("bt_call", LINK, "Game audio during a call", &["Unchanged", "Lower by 12 dB", "Mute"])
}

fn anc() -> Setting {
    choice("anc", SOUND, "Noise cancellation", &["Off", "Ambient sound", "On"])
}

fn anc_level() -> Setting {
    options("anc_level", SOUND, "Noise cancellation level", &[(1, "Low"), (2, "Medium"), (3, "High")])
}

fn ambient() -> Setting {
    from_1(range("anc_ambient", SOUND, "Ambient sound level", 10))
}

fn line_out() -> Setting {
    options("line_out", SOUND, "Line output", &[(1, "Speakers"), (2, "Stream")])
}

fn gain_level() -> Setting {
    options("gain", SOUND, "Headphone gain", &[(1, "Low"), (2, "High")])
}

fn screen() -> Setting {
    from_1(range("bright_screen", LIGHT, "Screen brightness", 10))
}

fn screen_idle() -> Setting {
    let Kind::Choice { options } = idle_choice(&NOVA_PRO_IDLE).kind else { unreachable!() };
    unread("bright_screen_idle", LIGHT, "Dim the screen when idle after", Kind::Choice { options }, "")
}

/// With the byte the device answered, if it is one of the values it describes.
fn field(s: Setting, v: Option<&u8>) -> Setting {
    let Some(v) = v else { return s };
    let on_off = matches!(&s.kind, Kind::Choice { options } if options[0].value.is_boolean());
    let v = if on_off && *v < 2 { json!(*v == 1) } else { json!(v) };
    known(s, v)
}

fn minutes(steps: &[u16], v: Option<&u8>) -> Setting {
    let v = v.and_then(|v| steps.get(*v as usize));
    known(idle_choice(steps), json!(v))
}

fn muted(v: Option<&u8>) -> Option<Setting> {
    v.filter(|v| **v < 2).map(|v| mic_state(*v == 1))
}

/// What else it says about itself. Empty if it does not understand the question.
fn more(io: &Io, request: &[u8], len: usize, min: usize) -> Result<Vec<u8>> {
    let head = &request[(request[0] == 0) as usize..];
    match io.ask(request, len, min, |r| r.starts_with(head)) {
        Err(Error::Offline | Error::Rejected(_)) => Ok(Vec::new()),
        r => r,
    }
}

/// In decibels. The Nova 5 counts half decibels from -10, the others tenths.
fn gain(v: Variant, b: u8) -> f64 {
    if matches!(v, Nova5) { b as f64 / 2.0 - 10.0 } else { b as i8 as f64 / 10.0 }
}

fn top(v: Variant) -> i8 {
    if matches!(v, Nova5) { 10 } else { 12 }
}

/// The ten bands the headset keeps, if they are what they should be.
fn stored(io: &Io, v: Variant) -> Result<Option<Vec<u8>>> {
    let (r, at) = match v {
        Nova7Gen2 { .. } => (more(io, &[0, 0x32, 0], 64, 2 + BANDS)?, 2),
        _ => (more(io, &[0, 0x20], 64, 1 + BANDS)?, 1),
    };
    Ok(curve(v, r.get(at..)))
}

fn curve(v: Variant, r: Option<&[u8]>) -> Option<Vec<u8>> {
    let r = r?.get(..BANDS)?;
    let fine = |b: &[u8]| (20..=20000).contains(&u16::from_le_bytes([b[0], b[1]])) && (1..=6).contains(&b[2]) && gain(v, b[3]).abs() <= top(v) as f64;
    r.chunks(6).all(fine).then(|| r.to_vec())
}

fn eq_stored(v: Variant, curve: Option<Vec<u8>>) -> Setting {
    let Some(c) = curve else { return eq(octaves(), top(v)) };
    let hz = c.chunks(6).map(|b| format!("{} Hz", u16::from_le_bytes([b[0], b[1]]))).collect();
    with(eq(hz, top(v)), c.chunks(6).map(|b| gain(v, b[3])).collect::<Vec<_>>())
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
            let mut s = vec![status(&r, (2, 1), (2, 0xff), r[3] as u32)?, sidetone(18), idle(90, 1), mic_volume(100)];
            s.extend(muted(r.get(4)));
            s
        }
        Arctis5 { lights } => {
            let steps = ["Off", "Low", "Medium", "High"];
            let mut s = vec![choice("sidetone", SOUND, "Sidetone", &steps), choice("mic_noise", MIC, "Microphone noise reduction", &steps), choice("drc", SOUND, "Dynamic range compression", &steps)];
            if lights {
                s.extend([light("light_left", "Left side effect"), light("light_right", "Right side effect")]);
            }
            s
        }
        Siberia350 => vec![light("effect", "Effect")],
        GameDac => {
            let r = dac(io)?;
            if r[1..].iter().all(|b| *b == 0) {
                return rejected("an empty settings block");
            }
            let mut s = vec![
                field(choice("sidetone", SOUND, "Sidetone", &["Off", "Low", "Medium", "High"]), r.get(52)),
                field(gain_level(), r.get(3)),
                field(toggle("mic_agc", MIC, "Automatic gain"), r.get(53)),
                field(toggle("mic_gate", MIC, "Noise gate"), r.get(54)),
                field(line_out(), r.get(56)),
            ];
            s.extend(MIX_DAC.iter().zip(&r[MIX_DAC_AT..]).map(|((id, label), v)| field(range(id, STREAM, label, 20), Some(v))));
            io.main.pause(50);
            let bright = more(io, &[0, 0x80], 65, 8)?.get(5).filter(|b| **b % 24 == 0).map(|b| b / 24);
            s.push(field(screen(), bright.as_ref()));
            s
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
            s.extend([sidetone(18), idle(90, 1), toggle("lights", LIGHT, "Lights"), mic_volume(100)]);
            s
        }
        Arctis7Plus | Nova4 => {
            let r = nova_status(io, 6)?;
            if matches!(v, Nova4) && r[1] != 3 {
                return Err(Error::Offline);
            }
            let level = percent(r[2], 0, 4);
            let mut s = vec![status(&r, (1, 1), (3, 1), level)?, chatmix(percent(r[4], 0, 100), percent(r[5], 0, 100)), sidetone(3), eq(bands(10), 12), idle(90, 1)];
            s.extend([if matches!(v, Nova4) { mic_volume(7) } else { from_1(mic_volume(7)) }, mic_light()]);
            s.extend(matches!(v, Nova4).then(limiter));
            s
        }
        Arctis9 => {
            let r = io.ask(&[0, 0x20], 2, 11, |_| true)?;
            if r[1] != 1 {
                return Err(Error::Offline);
            }
            let level = percent(r[3], 0x64, 0x9a);
            // Steps each side is lowered by: chat first, both 0 with the dial in the middle.
            let side = |v| 100 - percent(v, 0, 19);
            vec![battery(Ok((Some(level), r[4] == 1)))?, chatmix(side(r[10]), side(r[9])), sidetone(61), idle(90, 1)]
        }
        ArctisPro => {
            if io.ask(&[0, 0x41, 0xaa], 32, 1, |_| true)?[0] == 2 {
                return Err(Error::Offline);
            }
            let level = io.ask(&[0, 0x40, 0xaa], 32, 1, |_| true)?[0];
            vec![battery(Ok((Some(percent(level, 0, 4)), false)))?, sidetone(9), idle(90, 10)]
        }
        GameBuds => {
            let r = nova_status(io, 7)?;
            let active = [(r[3], r[5]), (r[4], r[6])].into_iter().filter(|b| b.0 == 3).map(|b| b.1).min();
            let mut s = vec![battery(Ok((Some(active.ok_or(Error::Offline)? as u32), false)))?];
            for (on, level, id, label) in [(r[3], r[5], "battery_left", "Left battery"), (r[4], r[6], "battery_right", "Right battery")] {
                s.extend((on == 3).then(|| info(id, label, format!("{} %", level.min(100)))));
            }
            s.extend([
                field(anc(), r.get(9)),
                field(anc_level(), r.get(8)),
                field(ambient(), r.get(7)),
                eq(octaves(), 12),
                limiter(),
                options("sidetone", SOUND, "Sidetone", &[(0, "Off"), (3, "Low"), (6, "Medium"), (10, "High")]),
                mic_volume_from_1(),
                field(toggle("in_ear", SOUND, "In-ear detection"), r.get(12)),
                known(idle_choice(&NOVA_3P_IDLE), json!(r.get(11))),
            ]);
            if let Some(t) = taps(&r) {
                s.extend(TAPS.iter().filter_map(|(at, id, label)| tapped(t, *at, id, label)));
            }
            s
        }
        Nova3 => vec![sidetone(3), eq(bands(6), 6), mic_volume(10), mic_light(), nova_3_light("light_left", "Left side effect"), nova_3_light("light_right", "Right side effect")],
        Nova3P => {
            let r = nova_status(io, 5)?;
            let mut s = vec![status(&r, (1, 2), (4, 1), r[3] as u32)?];
            let r = more(io, &[0, 0x20], 64, 64)?;
            s.extend([field(sidetone(10), r.get(62)), eq_stored(v, curve(v, r.get(1..))), field(mic_volume(15), r.get(61)), field(limiter(), r.get(63))]);
            s.push(known(idle_choice(&NOVA_3P_IDLE), json!(more(io, &[0, 0xa0], 64, 2)?.get(1))));
            s.push(field(long_range(), more(io, &[0, 0x36], 64, 2)?.get(1)));
            s
        }
        Nova5 => {
            let r = nova_status(io, 16)?;
            let mut s = vec![status(&r, (1, 2), (4, 1), r[3] as u32)?, chatmix(r[5].min(100) as u32, r[6].min(100) as u32)];
            let light = options("mic_light", MIC, "Mute light brightness", &[(0, "Off"), (1, "Low"), (4, "Medium"), (10, "High")]);
            let r = more(io, &[0, 0x20], 64, 63)?;
            let power = more(io, &[0, 0xa0], 64, 3)?;
            s.extend([field(sidetone(10), r.get(62)), eq_stored(v, curve(v, r.get(1..))), field(limiter(), r.get(63)), field(mic_volume(15), r.get(61))]);
            s.extend([field(light, power.get(2)), field(idle(90, 1), power.get(1))]);
            s.push(field(long_range(), more(io, &[0, 0x36], 64, 2)?.get(1).filter(|v| **v < 2).map(|v| 1 - v).as_ref()));
            s
        }
        Nova7 { percent: hundredths, mix } => {
            let r = nova_status(io, 6)?;
            if r[3] == 0 {
                return Err(Error::Offline);
            }
            let level = if hundredths { r[2] as u32 } else { percent(r[2], 0, 4) };
            let mut s = vec![battery(Ok((Some(level), matches!(r[3], 1 | 2))))?];
            if mix {
                s.extend([chatmix(r[4].min(100) as u32, r[5].min(100) as u32), sidetone(3)]);
            }
            s.extend([eq(bands(10), 10), limiter(), mic_volume(7), mic_light(), idle(90, 1), bt_on(), bt_call()]);
            s
        }
        Nova7Gen2 { mix } => {
            let r = nova_status(io, 6)?;
            // Off, it still answers with its last battery level.
            if r[1] != 3 {
                return Err(Error::Offline);
            }
            let mut s = vec![battery(Ok((Some(r[2] as u32), matches!(r[3], 1 | 2))))?];
            let audio = more(io, &[0, 0x20], 64, 4)?;
            let power = more(io, &[0, 0xa0], 64, 3)?;
            if mix {
                s.extend([chatmix(r[4].min(100) as u32, r[5].min(100) as u32), field(sidetone(3), audio.get(2))]);
            }
            s.extend([
                eq_stored(v, stored(io, v)?),
                field(limiter(), audio.get(3)),
                field(mic_volume(7), audio.get(1)),
                field(mic_light(), power.get(2)),
                field(idle(90, 1), power.get(1)),
                field(bt_on(), r.get(7)),
                field(bt_call(), r.get(8)),
            ]);
            s.extend(muted(r.get(9)));
            s
        }
        NovaPro => {
            let r = io.ask(&[6, 0xb0], 31, 16, |r| r.starts_with(&[6, 0xb0]))?;
            let mut s = vec![status(&r, (15, 1), (15, 2), percent(r[6], 0, 8))?];
            s.extend((1..=8).contains(&r[7]).then(|| info("battery_spare", "Spare battery", format!("{} %", percent(r[7], 0, 8)))));
            let light = match r[11] {
                1 => json!(false),
                2..=10 => json!(true),
                _ => Value::Null,
            };
            s.extend([field(anc(), r.get(10)), field(ambient(), r.get(8)), minutes(&NOVA_PRO_IDLE, r.get(12))]);
            // Both are the same value: off goes last, so the level from before does not turn it on again.
            s.extend([field(from_1(Setting { kind: range("", "", "", 10).kind, ..mic_light() }), r.get(11)), with(toggle("lights", LIGHT, "Lights"), light)]);
            s.extend([field(long_range(), r.get(13)), field(bt_on(), r.get(2)), field(bt_call(), r.get(3))]);
            s.extend(muted(r.get(9)));
            s.extend(station(io)?);
            s
        }
        NovaProWired => {
            // Volume 0 is the loudest, so an empty answer must not pass for its settings.
            let r = io.ask(&[6, 0x20], 31, 26, |r| r.starts_with(&[6, 0x20]))?;
            if blank(&r) {
                return rejected("an empty settings block");
            }
            station_settings(io, &r)?
        }
        NovaElite | NovaProOmni => {
            let r = io.ask(&[1, 0xb0], 64, 16, |r| r.starts_with(&[1, 0xb0]))?;
            let mut s = vec![status(&r, (15, 1), (15, 2), r[6] as u32)?];
            s.extend((1..=100).contains(&r[7]).then(|| info("battery_spare", "Spare battery", format!("{} %", r[7]))));
            s.push(sidetone(10));
            if matches!(v, NovaElite) {
                s.push(range("sidetone_ear", SOUND, "Sidetone without the boom", 10));
            }
            s.extend([field(anc(), r.get(10)), field(anc_level(), r.get(16)), field(ambient(), r.get(8)), eq(octaves(), 12), limiter(), line_out(), mic_volume_from_1()]);
            if matches!(v, NovaProOmni) {
                s.push(choice("mic_noise", MIC, "Microphone noise reduction", &["Off", "Low", "Medium", "High"]));
            }
            s.extend([field(Setting { kind: range("", "", "", 10).kind, ..mic_light() }, r.get(11)), minutes(&NOVA_PRO_IDLE, r.get(12)), field(bt_on(), r.get(2)), field(bt_call(), r.get(3))]);
            s.push(field(screen(), more(io, &[1, 0x80], 64, 4)?.get(3)));
            s.extend(muted(r.get(9)));
            s
        }
    })
}

/// What the base station of the Nova Pro keeps, with or without wires.
fn station(io: &Io) -> Result<Vec<Setting>> {
    let r = more(io, &[6, 0x20], 31, 26)?;
    station_settings(io, if blank(&r) { &[] } else { &r })
}

fn blank(r: &[u8]) -> bool {
    r.iter().skip(2).all(|b| *b == 0)
}

fn station_settings(io: &Io, r: &[u8]) -> Result<Vec<Setting>> {
    let gains = r.get(7..17).filter(|g| g.iter().all(|b| *b <= 40)).map(|g| g.iter().map(|b| (*b as f64 - 20.0) / 2.0).collect::<Vec<_>>());
    let mut s = vec![
        field(sidetone(3), r.get(18)),
        // Writing it selects the custom preset, so the preset goes after.
        with(Setting { help: "Changing it selects the custom preset.", ..eq(bands(10), 10) }, json!(gains)),
        field(choice("eq_preset", SOUND, "Preset", &PRESETS), r.get(6)),
        field(gain_level(), r.get(4)),
        field(mic_volume_from_1(), r.get(17)),
        field(line_out(), r.get(19)),
    ];
    if let Some(m) = mix(r) {
        s.extend(MIX.iter().map(|(at, id, label)| with(range(id, STREAM, label, 100), m[*at])));
    }
    s.extend(r.get(20..22).filter(|m| m.iter().all(|v| *v <= 100)).map(|m| chatmix(m[0] as u32, m[1] as u32)));
    let r = more(io, &[6, 0x80], 31, 4)?;
    s.extend([field(screen(), r.get(3)), Setting { id: "bright_screen_idle", ..known(screen_idle(), json!(r.get(2).and_then(|v| NOVA_PRO_IDLE.get(*v as usize)))) }]);
    Ok(s)
}

fn mix(r: &[u8]) -> Option<&[u8]> {
    r.get(22..26).filter(|m| !blank(r) && m.iter().all(|v| *v <= 100))
}

/// What each tap does. All zeros with the earbuds in the case, and writing that back would leave them without any.
fn taps(r: &[u8]) -> Option<&[u8]> {
    r.get(TABLE..TABLE + 26).filter(|t| r[0] == 0xb0 && t[..6].iter().any(|b| *b != 0))
}

fn tap(id: &'static str, label: &str) -> Setting {
    let functions = [(0xcd, "Play/pause"), (0xe9, "Volume up"), (0xea, "Volume down"), (0xb5, "Next track"), (0xb6, "Previous track"), (0x51, "Voice assistant"), (0x49, "Noise cancellation"), (0xe2, "Mute microphone"), (0x53, "Switch between receiver and Bluetooth"), (0, "None")];
    options(id, "Buttons", label, &functions)
}

/// Nothing if it could not be put back: unknown, or not the same over the receiver and over Bluetooth.
fn tapped(t: &[u8], at: usize, id: &'static str, label: &str) -> Option<Setting> {
    Some(field(tap(id, label), t.get(at))).filter(|s| !s.value.is_null() && t[at] == t[at + 1])
}

/// The battery alone, asked as in `read`, with what `read` asks before it. Empty if there is nothing to save.
pub fn charge(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    Ok(match v {
        Arctis7 => vec![battery(Ok((Some(io.ask(&[6, 0x18], 2, 3, |_| true)?[2] as u32), false)))?],
        Nova3P | Nova5 => {
            let r = nova_status(io, if matches!(v, Nova5) { 16 } else { 5 })?;
            vec![status(&r, (1, 2), (4, 1), r[3] as u32)?]
        }
        Nova7Gen2 { .. } => {
            let r = nova_status(io, 6)?;
            if r[1] != 3 {
                return Err(Error::Offline);
            }
            vec![battery(Ok((Some(r[2] as u32), matches!(r[3], 1 | 2))))?]
        }
        NovaPro => {
            let r = io.ask(&[6, 0xb0], 31, 16, |r| r.starts_with(&[6, 0xb0]))?;
            let mut s = vec![status(&r, (15, 1), (15, 2), percent(r[6], 0, 8))?];
            s.extend((1..=8).contains(&r[7]).then(|| info("battery_spare", "Spare battery", format!("{} %", percent(r[7], 0, 8)))));
            s
        }
        NovaElite | NovaProOmni => {
            let r = io.ask(&[1, 0xb0], 64, 16, |r| r.starts_with(&[1, 0xb0]))?;
            let mut s = vec![status(&r, (15, 1), (15, 2), r[6] as u32)?];
            s.extend((1..=100).contains(&r[7]).then(|| info("battery_spare", "Spare battery", format!("{} %", r[7]))));
            s
        }
        _ => vec![],
    })
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    if let (GameDac, Some(at)) = (v, MIX_DAC.iter().position(|m| m.0 == id)) {
        let r = dac(io)?;
        let mut levels = r[MIX_DAC_AT..][..MIX_DAC.len()].to_vec();
        if levels.iter().any(|l| *l > 20) {
            return rejected("unknown value");
        }
        levels[at] = n;
        io.main.pause(50);
        return io.send(&[&[0, 0x47], &levels[..]].concat(), 65);
    }
    if let Some((at, ..)) = MIX.iter().find(|m| m.1 == id) {
        let r = io.ask(&[6, 0x20], 31, 26, |r| r.starts_with(&[6, 0x20]))?;
        let Some(m) = mix(&r) else { return rejected("unknown value") };
        let mut out = [&[6, 0x47], m].concat();
        out[2 + at] = n;
        io.send(&out, 31)?;
        return io.send(&[6, 9], 31);
    }
    if let Some((at, id, label)) = TAPS.iter().find(|t| t.1 == id) {
        let r = io.ask(&[0, 0xb0], 2, TABLE + 26, |r| r[0] == 0xb0)?;
        let Some(t) = taps(&r) else { return Err(Error::Offline) };
        if tapped(t, *at, id, label).is_none() {
            return rejected("unknown value");
        }
        let mut out = [&[0, 0xc9], t].concat();
        // Over the receiver and over Bluetooth. During a call it does something else, which stays.
        out[2 + at..4 + at].fill(n);
        io.send(&out, 64)?;
        return io.send(&[0, 9], 64);
    }
    if let (Nova3, "light_left" | "light_right") = (v, id) {
        let Some(all) = nova_3_lights(id == "light_left", i) else { return invalid("unknown effect") };
        return all.iter().try_for_each(|r| io.send(r, r.len()));
    }
    let Some(mut reports) = reports(v, id, i) else { return invalid("unknown setting") };
    if id == "eq" && matches!(v, Nova3P | Nova5 | Nova7Gen2 { .. }) {
        // Only the gains change: the frequency, type and width of each band stay.
        let Some(mut kept) = stored(io, v)? else { return rejected("unknown value") };
        if let Some(r) = reports.iter_mut().find(|r| r[1] == 0x33) {
            let at = r.len() - BANDS;
            for b in (3..BANDS).step_by(6) {
                kept[b] = r[at + b];
            }
            r.splice(at.., kept);
        }
        if matches!(v, Nova7Gen2 { .. }) {
            let name = more(io, &[0, 0xa6, 0], 64, 4)?;
            if name.get(2) == Some(&1) && name[3] != 0 {
                reports[0].splice(4.., name[3..name.len().min(35)].iter().copied());
            }
        }
    }
    let len = match v {
        Arctis5 { .. } => 39,
        GameDac => 65,
        Siberia350 => 16,
        // These two do not number their reports, which Windows wants said with a zero.
        Arctis9 | ArctisPro => 32,
        Arctis1 | Arctis7 | NovaPro | NovaProWired => 31,
        _ => 64,
    };
    for r in &reports {
        match (v, &r[..2]) {
            (Nova3, _) => io.main.feature(&padded(r, len))?,
            (Arctis5 { .. }, [6, 0x81 | 0x8a]) => io.send(r, 37)?,
            (Arctis5 { .. }, _) => {
                io.send(r, len)?;
                io.main.pause(15);
            }
            (NovaElite | NovaProOmni, [1, 0x1b]) => io.main.feature(&padded(r, 1036))?,
            (NovaProOmni, [1, 9]) => {
                io.main.pause(500);
                io.send(r, len)?;
            }
            (GameBuds, [0, 0x33]) => {
                io.main.pause(600);
                io.send(r, len)?;
            }
            (Nova7Gen2 { .. }, _) => {
                io.send(r, len)?;
                // It ignores everything for a while after saving.
                io.main.pause(if r[1] == 9 { 1500 } else { 30 });
            }
            _ => io.send(r, len)?,
        }
    }
    Ok(())
}

fn reports(v: Variant, id: &str, i: &Input) -> Option<Vec<Vec<u8>>> {
    let n = i.n as u8;
    let half_db = |base: f64| i.bands.iter().map(move |g| (base + 2.0 * g) as u8);
    let tenths = || peaks(i, |_, g| (1, (g * 10.0).round() as i8 as u8));
    let level = i.n as usize;
    let save: &[&[u8]] = match v {
        // The official program follows each of these with the first one.
        Arctis5 { .. } => &[&[4, 0x40, 1, 0x11, 0x54, 0x9b], &[6, 9]],
        Arctis9 => &[&[0, 0x90, 0]],
        ArctisPro => &[&[0, 0x90, 0xaa]],
        Arctis7Plus | Nova3P | Nova4 | Nova5 | Nova7 { .. } | Nova7Gen2 { .. } | GameBuds => &[&[0, 9]],
        NovaProOmni => &[&[1, 9]],
        // It has no command to save.
        NovaElite => &[],
        _ => &[&[6, 9]],
    };
    let (r, keep): (Vec<u8>, bool) = match (v, id) {
        (Arctis5 { .. }, "sidetone") => ([&[4, 0x40, 2, 0x12, 0xc6], &SIDETONE_5.get(level)?[..]].concat(), true),
        (Arctis5 { .. }, "mic_noise") => ([&[4, 0x40, 6, 0x10, 0xf6, 0x60, 9, 0x2c, 1], &NOISE_5.get(level)?[..]].concat(), true),
        (Arctis5 { .. }, "drc") => {
            let [a, b, c] = *DRC_5.get(level)?;
            (vec![4, 0x40, 0x0c, 0x10, 0xc7, a, b, 0, 0x12, 0, c, 0x32, 0, 0, 8], true)
        }
        (Arctis5 { lights: true }, "light_left" | "light_right") => {
            let ([red, green, blue], zone) = (i.color, (id == "light_right") as u8);
            return Some(vec![
                vec![6, 0x81, 0x43, 1, 0x22],
                vec![6, 0x81, 0x43, 1, 0x23],
                vec![6, 0x8a, 0x42, 0, 0x20, 0x41, 0, red, green, blue, 0xff, 0x32, 0xc8, 0xc8],
                vec![6, 0x8a, 0x42, 0, 0x20, 0x41, 8, zone, 1],
                vec![6, 0x8a, 0x42, 0, 0x20, 0x60, zone],
                vec![6, 0x8a, 0x42, 0, 0x20, 5],
            ]);
        }
        (Siberia350, "effect") => {
            let [red, green, blue] = i.color;
            return Some(vec![vec![1, 0, 0x95, 2, 0x80, 0xbf], vec![1, 0, 0x80, 2, 0x52, 0x20], vec![1, 0, 0x83, 3, red, green, blue], vec![1, 0, 0x93, 2, 3, 0x80]]);
        }
        (GameDac, "sidetone") => (vec![0, 0x39, n], false),
        (GameDac, "gain") => (vec![0, 0x27, n], false),
        (GameDac, "mic_agc") => (vec![0, 0x3a, n], false),
        (GameDac, "mic_gate") => (vec![0, 0x3c, n], false),
        (GameDac, "line_out") => (vec![0, 0x43, n], false),
        (GameDac, "bright_screen") => (vec![0, 0x85, n * 24], false),
        (Arctis1 | Arctis7, "sidetone") => (if n > 0 { vec![6, 0x35, 1, 0, n] } else { vec![6, 0x35] }, true),
        (Arctis1, "idle") => (vec![6, 0x53, n], true),
        (Arctis7, "idle") => (vec![6, 0x51, n], true),
        (Arctis7, "lights") => (vec![6, 0x55, 1, n * 2], true),
        (Arctis9, "sidetone") => (vec![0, 6, 0, 0xc0 + n], true),
        (Arctis9, "idle") => ([&[0, 4, 0], &(i.n * 60).to_be_bytes()[..]].concat(), true),
        (ArctisPro, "sidetone") => (vec![0, 0x39, 0xaa, n], true),
        (ArctisPro, "idle") => (vec![0, 0x3c, 0xaa, n / 10], true),
        (Nova3, "sidetone") => (vec![6, 0x39, n], true),
        (Nova3, "mic_volume") => (vec![6, 0x37, n], true),
        (Nova3, "mic_light") => (vec![6, 0xae, n], true),
        (Nova3, "eq") => ([6, 0x33].into_iter().chain(half_db(20.0)).collect(), false),
        (Arctis1 | Arctis7, "mic_volume") => (vec![6, 0x33, 0, n], true),
        (NovaPro, "lights") => (vec![6, 0xbf, if n > 0 { 10 } else { 1 }], true),
        (NovaPro, "mic_light") => (vec![6, 0xbf, n], true),
        (NovaPro, "long_range") => (vec![6, 0xc3, n], true),
        (NovaPro | NovaProWired, "eq") => return Some(vec![vec![6, 0x2e, CUSTOM as u8], [6, 0x33].into_iter().chain(half_db(20.0)).collect()]),
        (NovaPro | NovaProWired, "sidetone") => (vec![6, 0x39, n], true),
        (NovaPro | NovaProWired, "eq_preset") => (vec![6, 0x2e, n], true),
        (NovaPro | NovaProWired, "gain") => (vec![6, 0x27, n], true),
        (NovaElite | NovaProOmni, "sidetone") => (vec![1, 0x38, (n > 0) as u8, n], true),
        (NovaElite, "sidetone_ear") => (vec![1, 0x39, (n > 0) as u8, n], true),
        (NovaProOmni, "mic_noise") => (vec![1, 0x3c, (n > 0) as u8, n.max(1)], true),
        (NovaElite | NovaProOmni, "limiter") => (vec![1, 0x27, n], true),
        (NovaElite | NovaProOmni, "mic_light") => (vec![1, 0xbf, n], true),
        (NovaElite | NovaProOmni, "eq") => ([&[1, 0x1b, CUSTOM as u8][..], b"CUSTOM", &padded(b"Custom", 61)[..], &tenths()].concat(), true),
        (NovaPro | NovaProWired | NovaElite | NovaProOmni, _) => {
            let steps = || NOVA_PRO_IDLE.iter().position(|m| *m == i.n).map(|p| p as u8);
            let (command, value) = match id {
                "anc" => (0xbd, n),
                "anc_level" => (0xb8, n),
                "anc_ambient" => (0xb9, n),
                "idle" => (0xc1, steps()?),
                "bt_on" => (0xb2, n),
                "bt_call" => (0xb3, n),
                "mic_volume" => (0x37, n),
                "line_out" => (0x43, n),
                "bright_screen" => (0x85, n),
                "bright_screen_idle" => (0x83, steps()?),
                _ => return None,
            };
            (vec![if matches!(v, NovaPro | NovaProWired) { 6 } else { 1 }, command, value], true)
        }
        (GameBuds, "eq") => return Some(vec![[&[0, 0x19, 0, 1], &b"Custom"[..]].concat(), [&[0, 0x33], &tenths()[..]].concat(), vec![0, 9]]),
        (GameBuds, "idle") => (vec![0, 0xc1, n], true),
        (GameBuds, "anc") => (vec![0, 0xbd, n], true),
        (GameBuds, "anc_level") => (vec![0, 0xb8, n], true),
        (GameBuds, "anc_ambient") => (vec![0, 0xb9, n], true),
        (GameBuds, "in_ear") => (vec![0, 0xc5, n], true),
        (Nova7 { .. }, "sidetone") => (vec![0, 0x39, n], false),
        (Arctis7Plus | Nova3P | Nova4 | Nova5 | Nova7Gen2 { .. } | GameBuds, "sidetone") => (vec![0, 0x39, n], true),
        (Arctis7Plus | Nova3P | Nova4 | Nova7Gen2 { .. }, "idle") => (vec![0, 0xa3, n], true),
        (Nova5 | Nova7 { .. }, "idle") => (vec![0, 0xa3, n], false),
        (Arctis7Plus | Nova4, "eq") => ([0, 0x33].into_iter().chain(half_db(24.0)).collect(), true),
        (Nova3P, "eq") => ([&[0, 0x33], &tenths()[..]].concat(), true),
        (Nova5, "eq") => ([&[0, 0x33], &peaks(i, |b, g| (if g == 0.0 { 1 } else { [4, 1, 5][(b > 0) as usize + (b == 9) as usize] }, (20.0 + 2.0 * g) as u8))[..]].concat(), true),
        (Nova7 { .. }, "eq") => ([0, 0x33].into_iter().chain(half_db(20.0)).collect(), false),
        (Nova7Gen2 { .. }, "eq") => return Some(vec![[&[0, 0xa7, 0, 1], &b"Custom"[..]].concat(), [&[0, 0x33, 0], &tenths()[..]].concat(), vec![0, 0x27], vec![0, 9]]),
        (Nova7 { .. }, "mic_volume") => (vec![0, 0x37, n], false),
        (Arctis7Plus | Nova3P | Nova4 | Nova5 | Nova7Gen2 { .. } | GameBuds, "mic_volume") => (vec![0, 0x37, n], true),
        // The last two are the light of the receiver, which it needs to know too.
        (Nova4, "mic_light") => (vec![0, 0xae, n, 1, 0x14], true),
        (Nova7 { .. }, "mic_light") => (vec![0, 0xae, n], false),
        (Arctis7Plus | Nova5 | Nova7Gen2 { .. }, "mic_light") => (vec![0, 0xae, n], true),
        (Nova3P | Nova5 | GameBuds, "limiter") => (vec![0, 0x27, n], true),
        (Nova7 { .. }, "limiter") => (vec![0, 0x3a, n], false),
        (Nova4 | Nova7Gen2 { .. }, "limiter") => (vec![0, 0x3a, n], true),
        (Nova3P, "long_range") => (vec![0, 0x35, n], true),
        (Nova5, "long_range") => (vec![0, 0x35, (n == 0) as u8], true),
        (Nova7 { .. } | Nova7Gen2 { .. }, "bt_on") => (vec![0, 0xb2, n], true),
        (Nova7 { .. }, "bt_call") => (vec![0, 0xb3, n], false),
        (Nova7Gen2 { .. }, "bt_call") => (vec![0, 0xb3, n], true),
        _ => return None,
    };
    let save = if keep { save } else { &[] };
    Some(std::iter::once(r).chain(save.iter().map(|s| s.to_vec())).collect())
}

/// Frequency, filter type, gain and Q (1.414) of each band.
fn peaks(i: &Input, band: impl Fn(usize, f64) -> (u8, u8)) -> Vec<u8> {
    let mut r = Vec::with_capacity(BANDS);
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
        sends(Arctis1, "mic_volume", n(100), &[&[6, 0x33, 0, 100], &[6, 9]], 31);
        sends(Arctis1, "idle", n(90), &[&[6, 0x53, 0x5a], &[6, 9]], 31);
        sends(Arctis7, "idle", n(30), &[&[6, 0x51, 30], &[6, 9]], 31);
        sends(Arctis7, "lights", n(1), &[&[6, 0x55, 1, 2], &[6, 9]], 31);
        sends(Arctis9, "sidetone", n(61), &[&[0, 6, 0, 0xfd], &[0, 0x90, 0]], 32);
        sends(Arctis9, "idle", n(90), &[&[0, 4, 0, 0x15, 0x18], &[0, 0x90, 0]], 32);
        sends(ArctisPro, "sidetone", n(9), &[&[0, 0x39, 0xaa, 9], &[0, 0x90, 0xaa]], 32);
        sends(ArctisPro, "idle", n(30), &[&[0, 0x3c, 0xaa, 3], &[0, 0x90, 0xaa]], 32);
        level(Arctis1, &[6, 0x12, 3, 64, 0, 0, 0, 0], "64 %");
        offline(Arctis1, &[6, 0x12, 1, 64, 0, 0, 0, 0]);
        level(Arctis9, &[0xaa, 1, 1, 0x9a, 1, 0, 0, 0, 0, 19, 0, 0], "100 %, charging");
        for (chat, game, want) in [(0, 0, "Game 100 %, chat 100 %"), (19, 0, "Game 100 %, chat 0 %"), (0, 19, "Game 0 %, chat 100 %")] {
            assert_eq!(text(&read(&Fake::new([&[0xaa, 1, 1, 0x9a, 0, 0, 0, 0, 0, chat, game, 0]]).io(), Arctis9).unwrap(), "chatmix"), want);
        }
        // What one that is off left behind.
        offline(Arctis9, &[0xaa, 3, 1, 0x9c, 0, 0, 0, 1, 0xe8, 0, 0, 0]);
        let f = Fake::new([&[6, 0x18, 50], &[6, 0x24, 0, 223]]);
        assert_eq!(alone(&f, |io| read(io, Arctis7), |io| charge(io, Arctis7)), (2, 1));
        let s = read_all(&f, |io| read(io, Arctis7));
        writable(&s, |id, i| write(&Fake::default().io(), Arctis7, id, i));
        assert_eq!((text(&s, "battery"), text(&s, "chatmix")), (json!("50 %"), json!("Game 100 %, chat 50 %")));
        assert_eq!(f.sent(), [(vec![6, 0x18], 2), (vec![6, 0x24], 2)]);
        let f = Fake::new([&[4], &[3]]);
        let s = read(&f.io(), ArctisPro).unwrap();
        assert_eq!(f.sent(), [(vec![0, 0x41, 0xaa], 32), (vec![0, 0x40, 0xaa], 32)]);
        assert_eq!(text(&s, "battery"), "75 %");
        writable(&s, |id, i| write(&Fake::default().io(), ArctisPro, id, i));
        offline(ArctisPro, &[2]);
    }

    #[test]
    fn arctis_5() {
        const V: Variant = Arctis5 { lights: true };
        let (commit, save): (&[u8], &[u8]) = (&[4, 0x40, 1, 0x11, 0x54, 0x9b], &[6, 9]);
        sends(V, "sidetone", n(2), &[&[4, 0x40, 2, 0x12, 0xc6, 0x80, 1], commit, save], 39);
        sends(V, "mic_noise", n(0), &[&[4, 0x40, 6, 0x10, 0xf6, 0x60, 9, 0x2c, 1, 0xff, 0x7f], commit, save], 39);
        sends(V, "mic_noise", n(3), &[&[4, 0x40, 6, 0x10, 0xf6, 0x60, 9, 0x2c, 1, 0, 0], commit, save], 39);
        sends(V, "drc", n(3), &[&[4, 0x40, 0x0c, 0x10, 0xc7, 0, 4, 0, 0x12, 0, 0xfa, 0x32, 0, 0, 8], commit, save], 39);
        let red = Input { color: [1, 2, 3], ..Default::default() };
        sends(V, "light_right", red.clone(), &[
            &[6, 0x81, 0x43, 1, 0x22], &[6, 0x81, 0x43, 1, 0x23], &[6, 0x8a, 0x42, 0, 0x20, 0x41, 0, 1, 2, 3, 0xff, 0x32, 0xc8, 0xc8],
            &[6, 0x8a, 0x42, 0, 0x20, 0x41, 8, 1, 1], &[6, 0x8a, 0x42, 0, 0x20, 0x60, 1], &[6, 0x8a, 0x42, 0, 0x20, 5],
        ], 37);
        sends(Siberia350, "effect", red, &[&[1, 0, 0x95, 2, 0x80, 0xbf], &[1, 0, 0x80, 2, 0x52, 0x20], &[1, 0, 0x83, 3, 1, 2, 3], &[1, 0, 0x93, 2, 3, 0x80]], 16);
        for v in [V, Arctis5 { lights: false }, Siberia350] {
            let f = Fake::default();
            writable(&read(&f.io(), v).unwrap(), |id, i| write(&Fake::default().io(), v, id, i));
            assert!(f.sent().is_empty());
        }
        assert!(write(&Fake::default().io(), Arctis5 { lights: false }, "light_left", &n(0)).is_err());
    }

    #[test]
    fn game_dac() {
        let mut r = [0; 64];
        r[..4].copy_from_slice(&[0x20, 1, 50, 2]);
        r[52..57].copy_from_slice(&[3, 1, 0, 1, 2]);
        r[59..63].copy_from_slice(&[20, 10, 5, 0]);
        let f = Fake::new([&r, &[0x80, 0, 0, 0, 0, 240, 24, 0]]);
        let s = read(&f.io(), GameDac).unwrap();
        assert_eq!(f.sent(), [(vec![0, 0x20], 65), (vec![0, 0x80], 65)]);
        for (id, want) in [("sidetone", json!(3)), ("gain", json!(2)), ("mic_agc", json!(true)), ("mic_gate", json!(false)), ("line_out", json!(2)), ("stream_game", json!(20)), ("stream_mic", json!(0)), ("bright_screen", json!(10))] {
            assert_eq!(text(&s, id), want, "{id}");
        }
        writable(&s, |id, i| write(&Fake::new([&r]).io(), GameDac, id, i));
        sends(GameDac, "bright_screen", n(10), &[&[0, 0x85, 240]], 65);
        sends(GameDac, "sidetone", n(1), &[&[0, 0x39, 1]], 65);
        let f = Fake::new([&r]);
        write(&f.io(), GameDac, "stream_aux", &n(20)).unwrap();
        assert_eq!(f.sent()[1], (vec![0, 0x47, 20, 10, 20], 65));
        r[60] = 21;
        assert!(write(&Fake::new([&r]).io(), GameDac, "stream_aux", &n(20)).is_err());
        offline(GameDac, &[]);
        assert!(read(&Fake::new([&[&[0x20][..], &[0; 63]].concat()]).io(), GameDac).is_err());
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
        let f = Fake::default();
        let lit = |id, effect, speed| {
            write(&f.io(), Nova3, id, &Input { effect, speed, color: [1, 2, 3], ..Default::default() }).unwrap();
            f.sent()
        };
        assert_eq!(lit("light_left", "off", 2), [(vec![6, 0xa5, 1], 64), (vec![6, 0xa3], 64)]);
        let mut want = vec![0; 0x31];
        for (at, b) in [(0, 6), (1, 0xaa), (2, 1), (0x0d, 0x98), (0x0e, 0x3a), (0x15, 0x55), (0x17, 0x96), (0x1d, 1), (0x25, 2), (0x2d, 1), (0x2e, 2), (0x2f, 3), (0x30, 0xff)] {
            want[at] = b;
        }
        assert_eq!(lit("light_right", "static", 2), [(want, 521), (vec![6, 0xa5, 2, 0x0a], 64), (vec![6, 9], 64)]);
        let m = lit("light_left", "breathing", 3).remove(0).0;
        assert_eq!((m[2], &m[0x0d..0x0f], &m[0x25..]), (0, &[0x0c, 0x0d][..], &[3, 0, 0, 0, 1, 2, 3, 0, 0, 0, 0, 0x7f, 1, 2, 3, 0x7f][..]));
        let m = lit("light_left", "spectrum", 1).remove(0).0;
        assert_eq!((&m[0x0d..0x0f], &m[0x25..0x2a], m[0x44], m.len()), (&[0x2c, 0x5b][..], &[7, 0xff, 0, 0, 0xff][..], 0x26, 0x45));
        sends(Nova3P, "idle", n(75), &[&[0, 0xa3, 75], &[0, 9]], 64);
        sends(Nova3P, "mic_volume", n(15), &[&[0, 0x37, 15], &[0, 9]], 64);
        let r = reports(Nova3P, "eq", &gains([-12.0].into_iter().chain([0.0; 8]).chain([12.0]).collect())).unwrap();
        assert_eq!((&r[0][..8], &r[0][56..], &r[1][..]), (&[0, 0x33, 32, 0, 1, 0x88, 0x86, 5][..], &[0x80, 0x3e, 1, 120, 0x86, 5][..], &[0, 9][..]));
        level(Nova3P, &[0xb0, 0, 0, 77, 1], "77 %, charging");
        offline(Nova3P, &[0xb0, 2, 0, 77, 1]);
    }

    /// The answer of a real Arctis Nova 7P Gen 2, as Arctis Sound Manager keeps it, with other gains.
    fn curve_of(gains: [u8; 10]) -> Vec<u8> {
        OCTAVES.iter().zip(gains).flat_map(|(f, g)| [f.to_le_bytes()[0], f.to_le_bytes()[1], 1, g, 0x86, 5]).collect()
    }

    fn bytes(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    #[test]
    fn nova_5() {
        let save: &[u8] = &[0, 9];
        sends(Nova5, "sidetone", n(10), &[&[0, 0x39, 10], save], 64);
        sends(Nova5, "limiter", n(1), &[&[0, 0x27, 1], save], 64);
        sends(Nova5, "mic_light", n(4), &[&[0, 0xae, 4], save], 64);
        sends(Nova5, "idle", n(30), &[&[0, 0xa3, 30]], 64);
        sends(Nova5, "long_range", n(1), &[&[0, 0x35, 0], save], 64);
        let r = reports(Nova5, "eq", &gains(vec![-10.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0])).unwrap();
        assert_eq!(r[0][..14], [0, 0x33, 32, 0, 4, 0, 0x86, 5, 64, 0, 1, 22, 0x86, 5]);
        assert_eq!(r[0][56..], [0x80, 0x3e, 5, 40, 0x86, 5]);
        assert_eq!(reports(Nova5, "eq", &gains(vec![0.0; 10])).unwrap()[0][4], 1);
        let status = status16(&[(1, 0), (3, 90), (4, 0), (5, 100), (6, 30)]);
        let mut audio = bytes(&[&[0x20], &curve_of([0, 40, 21, 20, 20, 20, 20, 20, 20, 20]), &[14, 7, 1]]);
        (audio[1], audio[3], audio[5]) = (100, 3, 0xe8);
        let f = Fake::new([&status, &[0xb0], &audio, &[0xa0, 30, 4], &[0x36, 1]]);
        assert_eq!(alone(&f, |io| read(io, Nova5), |io| charge(io, Nova5)), (4, 1));
        let s = read_all(&f, |io| read(io, Nova5));
        writable(&s, |id, i| write(&Fake::default().io(), Nova5, id, i));
        assert_eq!((text(&s, "sidetone"), text(&s, "chatmix"), text(&s, "mic_volume"), text(&s, "limiter")), (json!(7), json!("Game 100 %, chat 30 %"), json!(14), json!(true)));
        assert_eq!((text(&s, "idle"), text(&s, "mic_light"), text(&s, "long_range")), (json!(30), json!(4), json!(false)));
        let shown = s.iter().find(|s| s.id == "eq").unwrap();
        assert_eq!(shown.value, json!([-10.0, 10.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
        assert!(matches!(&shown.kind, Kind::Bands { labels, .. } if labels[..2] == ["100 Hz", "64 Hz"]));
        assert_eq!(f.sent(), [(vec![0, 0xb0], 2), (vec![0, 0x20], 64), (vec![0, 0xa0], 64), (vec![0, 0x36], 64)]);
        // The frequency, the type and the width of the first band are the user's.
        let f = Fake::new([&audio]);
        write(&f.io(), Nova5, "eq", &gains(vec![2.0; 10])).unwrap();
        let sent = f.sent();
        assert_eq!((&sent[1].0[..14], &sent[2].0[..]), (&[0, 0x33, 100, 0, 3, 24, 0xe8, 5, 64, 0, 1, 24, 0x86, 5][..], save));
        // Without them, writing would leave those of the factory.
        let f = Fake::default();
        assert!(matches!(write(&f.io(), Nova5, "eq", &gains(vec![2.0; 10])), Err(Error::Rejected(_))));
        assert_eq!(f.sent().len(), 1);
        audio[62] = 11;
        let s = read(&Fake::new([&status, &audio]).io(), Nova5).unwrap();
        assert_eq!(text(&s, "sidetone"), json!(null));
        offline(Nova5, &status16(&[(1, 2)]));
    }

    #[test]
    fn nova_4() {
        sends(Nova4, "mic_light", n(2), &[&[0, 0xae, 2, 1, 0x14], &[0, 9]], 64);
        sends(Nova4, "limiter", n(1), &[&[0, 0x3a, 1], &[0, 9]], 64);
        sends(Nova4, "eq", gains([-12.0].into_iter().chain([0.0; 8]).chain([12.0]).collect()), &[&[0, 0x33, 0, 24, 24, 24, 24, 24, 24, 24, 24, 48], &[0, 9]], 64);
        level(Nova4, &[0xb0, 3, 3, 1, 100, 100], "75 %, charging");
        offline(Nova4, &[0xb0, 2, 3, 0, 100, 100]);
        sends(Arctis7Plus, "mic_light", n(3), &[&[0, 0xae, 3], &[0, 9]], 64);
    }

    #[test]
    fn nova_7() {
        sends(NOVA7, "sidetone", n(3), &[&[0, 0x39, 3]], 64);
        sends(NOVA7, "bt_on", n(1), &[&[0, 0xb2, 1], &[0, 9]], 64);
        sends(NOVA7, "bt_call", n(2), &[&[0, 0xb3, 2]], 64);
        sends(NOVA7, "limiter", n(1), &[&[0, 0x3a, 1]], 64);
        sends(NOVA7, "mic_volume", n(7), &[&[0, 0x37, 7]], 64);
        sends(NOVA7, "idle", n(90), &[&[0, 0xa3, 90]], 64);
        sends(NOVA7, "eq", gains(vec![-10.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0]), &[&[0, 0x33, 0, 21, 20, 20, 20, 20, 20, 20, 20, 40]], 64);
        level(NOVA7, &[0xb0, 0, 3, 1, 100, 100], "75 %, charging");
        level(Nova7 { percent: true, mix: true }, &[0xb0, 0, 83, 3, 100, 100], "83 %");
        offline(NOVA7, &[0xb0, 0, 3, 0, 100, 100]);
    }

    #[test]
    fn nova_7_gen_2() {
        const V: Variant = Nova7Gen2 { mix: true };
        sends(V, "sidetone", n(3), &[&[0, 0x39, 3], &[0, 9]], 64);
        let kept = bytes(&[&[0x32, 0], &curve_of([0, 0xf1, 120, 0, 0, 0, 0, 0, 0, 0]), &[0, 0]]);
        let f = Fake::new([&[0xb0, 3, 83, 3, 100, 100, 0, 1, 2, 1], &[0x20, 7, 2, 1], &[0xa0, 30, 3], &kept]);
        assert_eq!(alone(&f, |io| read(io, V), |io| charge(io, V)), (4, 1));
        let s = read_all(&f, |io| read(io, V));
        writable(&s, |id, i| write(&Fake::default().io(), V, id, i));
        assert_eq!(f.sent(), [(vec![0, 0xb0], 2), (vec![0, 0x20], 64), (vec![0, 0xa0], 64), (vec![0, 0x32], 64)]);
        assert_eq!((text(&s, "sidetone"), text(&s, "mic_volume"), text(&s, "limiter"), text(&s, "idle"), text(&s, "mic_light")), (json!(2), json!(7), json!(true), json!(30), json!(3)));
        assert_eq!((text(&s, "bt_on"), text(&s, "bt_call"), text(&s, "mic_state")), (json!(true), json!(2), json!("Muted")));
        assert_eq!(text(&s, "eq"), json!([0.0, -1.5, 12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
        let f = Fake::new([&kept, &bytes(&[&[0xa6, 0, 1], b"Mine", &[0; 57]])]);
        write(&f.io(), V, "eq", &gains([-12.0].into_iter().chain([0.0; 9]).collect())).unwrap();
        let sent: Vec<_> = f.sent().into_iter().skip(2).map(|s| s.0).collect();
        assert_eq!(sent[0], bytes(&[&[0, 0xa7, 0, 1], b"Mine"]));
        assert_eq!(sent[1], bytes(&[&[0, 0x33, 0], &curve_of([0x88, 0, 0, 0, 0, 0, 0, 0, 0, 0])]));
        assert_eq!(sent[2..], [vec![0, 0x27], vec![0, 9]]);
        // A headset that is off repeats its last battery level.
        offline(V, &[0xb0, 2, 83, 3, 100, 100]);
        let s = read(&Fake::new([&[0xb0, 3, 83, 1, 0, 0]]).io(), Nova7Gen2 { mix: false }).unwrap();
        assert!(s.iter().all(|s| !["sidetone", "chatmix"].contains(&s.id)));
    }

    #[test]
    fn nova_3_wireless() {
        let audio = bytes(&[&[0x20], &curve_of([0, 0x88, 120, 0, 0, 0, 0, 0, 0, 0]), &[15, 10, 0]]);
        let s = read(&Fake::new([&[0xb0, 3, 0, 77, 3], &audio, &[0xa0, 75], &[0x36, 1]]).io(), Nova3P).unwrap();
        assert_eq!((text(&s, "mic_volume"), text(&s, "sidetone"), text(&s, "limiter"), text(&s, "idle"), text(&s, "long_range")), (json!(15), json!(10), json!(false), json!(75), json!(true)));
        assert_eq!(text(&s, "eq")[1], -12.0);
        sends(Nova3P, "long_range", n(1), &[&[0, 0x35, 1], &[0, 9]], 64);
    }

    const STATION: [u8; 26] = [6, 0x20, 1, 20, 2, 0, 4, 0, 20, 20, 20, 20, 20, 20, 20, 21, 40, 10, 3, 2, 100, 80, 70, 5, 60, 50];

    #[test]
    fn nova_pro() {
        sends(NovaPro, "sidetone", n(2), &[&[6, 0x39, 2], &[6, 9]], 31);
        sends(NovaPro, "lights", n(0), &[&[6, 0xbf, 1], &[6, 9]], 31);
        sends(NovaPro, "idle", n(60), &[&[6, 0xc1, 6], &[6, 9]], 31);
        sends(NovaPro, "anc", n(2), &[&[6, 0xbd, 2], &[6, 9]], 31);
        sends(NovaPro, "anc_ambient", n(10), &[&[6, 0xb9, 10], &[6, 9]], 31);
        sends(NovaPro, "eq_preset", n(18), &[&[6, 0x2e, 18], &[6, 9]], 31);
        sends(NovaPro, "eq", gains(vec![-10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0]), &[&[6, 0x2e, 4], &[6, 0x33, 0, 20, 20, 20, 20, 20, 20, 20, 20, 40]], 31);
        level(NovaPro, &status16(&[(0, 6), (6, 4), (15, 2)]), "50 %, charging");
        offline(NovaPro, &status16(&[(0, 6), (15, 1)]));
        let wireless = [6, 0xb0, 1, 2, 0, 0, 8, 4, 7, 1, 2, 10, 5, 1, 8, 8];
        let f = Fake::new([&wireless, &[7, 0x45, 1, 1], &STATION, &[6, 0x80, 3, 9, 1, 0, 0, 0]]);
        assert_eq!(alone(&f, |io| read(io, NovaPro), |io| charge(io, NovaPro)), (3, 1));
        let s = read_all(&f, |io| read(io, NovaPro));
        writable(&s, |id, i| write(&Fake::default().io(), NovaPro, id, i));
        assert_eq!(f.sent(), [(vec![6, 0xb0], 31), (vec![6, 0x20], 31), (vec![6, 0x80], 31)]);
        for (id, want) in [
            ("battery", json!("100 %")), ("battery_spare", json!("50 %")), ("anc", json!(2)), ("anc_ambient", json!(7)), ("mic_state", json!("Muted")), ("lights", json!(true)), ("mic_light", json!(10)),
            ("idle", json!(30)), ("long_range", json!(true)), ("bt_on", json!(true)), ("bt_call", json!(2)), ("sidetone", json!(3)), ("eq_preset", json!(4)), ("gain", json!(2)), ("mic_volume", json!(10)),
            ("line_out", json!(2)), ("chatmix", json!("Game 100 %, chat 80 %")), ("stream_main", json!(70)), ("stream_aux", json!(60)), ("stream_mic", json!(50)), ("bright_screen", json!(9)), ("bright_screen_idle", json!(10)),
        ] {
            assert_eq!(text(&s, id), want, "{id}");
        }
        assert_eq!(text(&s, "eq"), json!([-10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 10.0]));
        let f = Fake::new([&STATION]);
        write(&f.io(), NovaPro, "stream_aux", &n(0)).unwrap();
        assert_eq!(f.sent()[1..], [(vec![6, 0x47, 70, 5, 0, 50], 31), (vec![6, 9], 31)]);
        let mut odd = STATION;
        odd[22] = 200;
        assert!(matches!(write(&Fake::new([&odd]).io(), NovaPro, "stream_aux", &n(0)), Err(Error::Rejected(_))));
        // Zeros are what it answers when it has nothing to say.
        let mut empty = [0; 31];
        empty[..2].copy_from_slice(&[6, 0x20]);
        let f = Fake::new([&empty]);
        assert!(matches!(write(&f.io(), NovaPro, "stream_aux", &n(9)), Err(Error::Rejected(_))));
        assert_eq!(f.sent().len(), 1);
        let dim = [6, 0xb0, 1, 2, 0, 0, 8, 4, 7, 1, 2, 5, 5, 1, 8, 8];
        let s = read(&Fake::new([&dim, &empty]).io(), NovaPro).unwrap();
        assert_eq!((text(&s, "sidetone"), text(&s, "eq"), text(&s, "lights"), text(&s, "mic_light")), (json!(null), json!(null), json!(true), json!(5)));
        assert!(s.iter().position(|s| s.id == "mic_light") < s.iter().position(|s| s.id == "lights"));
    }

    #[test]
    fn nova_pro_wired() {
        let f = Fake::new([&STATION, &[6, 0x80, 0, 10]]);
        let s = read_all(&f, |io| read(io, NovaProWired));
        writable(&s, |id, i| write(&Fake::default().io(), NovaProWired, id, i));
        assert_eq!((text(&s, "gain"), text(&s, "bright_screen_idle")), (json!(2), json!(0)));
        assert!(s.iter().all(|s| !["battery", "anc", "bt_on", "idle"].contains(&s.id)));
        // Asking this one for its wireless status turns its volume all the way up.
        assert_eq!(f.sent(), [(vec![6, 0x20], 31), (vec![6, 0x80], 31)]);
        let mut empty = [0; 64];
        empty[..2].copy_from_slice(&[6, 0x20]);
        assert!(matches!(read(&Fake::new([&empty]).io(), NovaProWired), Err(Error::Rejected(_))));
    }

    #[test]
    fn nova_elite_and_omni() {
        let save: &[u8] = &[1, 9];
        sends(NovaProOmni, "sidetone", n(10), &[&[1, 0x38, 1, 10], save], 64);
        sends(NovaProOmni, "mic_noise", n(0), &[&[1, 0x3c, 0, 1], save], 64);
        sends(NovaProOmni, "mic_noise", n(3), &[&[1, 0x3c, 1, 3], save], 64);
        sends(NovaElite, "sidetone_ear", n(4), &[&[1, 0x39, 1, 4]], 64);
        sends(NovaElite, "anc_level", n(3), &[&[1, 0xb8, 3]], 64);
        level(NovaProOmni, &status16(&[(0, 1), (6, 60), (15, 8)]), "60 %");
        offline(NovaProOmni, &status16(&[(0, 1), (15, 1)]));
        let f = Fake::new([&[1, 0xb0, 1, 1, 4, 1, 90, 100, 3, 0, 1, 0, 6, 0, 8, 8, 2], &[1, 0x80, 2, 5]]);
        assert_eq!(alone(&f, |io| read(io, NovaElite), |io| charge(io, NovaElite)), (2, 1));
        let s = read(&f.io(), NovaElite).unwrap();
        assert_eq!((text(&s, "battery_spare"), text(&s, "anc"), text(&s, "anc_level"), text(&s, "anc_ambient"), text(&s, "mic_light"), text(&s, "idle")), (json!("100 %"), json!(1), json!(2), json!(3), json!(0), json!(60)));
        assert_eq!((text(&s, "bt_on"), text(&s, "bt_call"), text(&s, "bright_screen"), text(&s, "mic_state")), (json!(true), json!(1), json!(5), json!("Active")));
        let f = Fake::default();
        write(&f.io(), NovaElite, "eq", &gains([-12.0].into_iter().chain([0.0; 9]).collect())).unwrap();
        let sent = &f.0.borrow().sent[0];
        assert_eq!((sent.len(), &sent[..15], &sent[70..82]), (1036, &b"\x01\x1b\x04CUSTOMCustom"[..], &[32, 0, 1, 0x88, 0x86, 5, 64, 0, 1, 0, 0x86, 5][..]));
    }

    #[test]
    fn gamebuds() {
        level(GameBuds, &[0xb0, 0, 0, 3, 3, 80, 60], "60 %");
        level(GameBuds, &[0xb0, 0, 0, 2, 3, 10, 60], "60 %");
        offline(GameBuds, &[0xb0, 0, 0, 2, 2, 80, 60]);
        let taps: [u8; 26] = [0xcd, 0xcd, 0x50, 0xb5, 0xb5, 0x52, 1, 1, 2, 0x49, 0x49, 0x50, 0x77, 0x77, 0x52, 3, 3, 4, 5, 5, 6, 7, 7, 8, 1, 1];
        let r = bytes(&[&[0xb0, 0, 0, 3, 3, 80, 60, 10, 2, 1, 4, 30, 1, 0], &taps]);
        let s = read(&Fake::new([&r]).io(), GameBuds).unwrap();
        writable(&s, |id, i| write(&Fake::default().io(), GameBuds, id, i));
        assert_eq!((text(&s, "battery_left"), text(&s, "anc"), text(&s, "anc_level"), text(&s, "anc_ambient"), text(&s, "idle"), text(&s, "in_ear")), (json!("80 %"), json!(1), json!(2), json!(10), json!(30), json!(true)));
        assert_eq!((text(&s, "buttons_right_1"), text(&s, "buttons_left_1")), (json!(0xcd), json!(0x49)));
        // An unknown function could not be put back.
        assert!(s.iter().all(|s| s.id != "buttons_left_2"));
        let f = Fake::new([&r]);
        write(&f.io(), GameBuds, "buttons_right_2", &n(0xe9)).unwrap();
        let mut want = taps;
        (want[3], want[4]) = (0xe9, 0xe9);
        assert_eq!(f.sent()[1..], [(bytes(&[&[0, 0xc9], &want]), 64), (vec![0, 9], 64)]);
        // Another report comes first, and what it could not put back is not touched.
        let other = padded(&[7, 0x45, 1], 64);
        let f = Fake::new([&other, &r]);
        write(&f.io(), GameBuds, "buttons_right_2", &n(0xe9)).unwrap();
        assert_eq!(f.sent()[1].0, bytes(&[&[0, 0xc9], &want]));
        let mut uneven = r.clone();
        uneven[TABLE + 4] = 0xb6;
        for (r, id) in [(&uneven, "buttons_right_2"), (&r, "buttons_left_2")] {
            let f = Fake::new([r]);
            assert!(matches!(write(&f.io(), GameBuds, id, &n(0xe9)), Err(Error::Rejected(_))));
            assert_eq!(f.sent().len(), 1);
        }
        assert!(read(&Fake::new([&uneven]).io(), GameBuds).unwrap().iter().all(|s| s.id != "buttons_right_2"));
        // In the case the table is empty.
        let r = padded(&r[..14], 64);
        assert!(read(&Fake::new([&r]).io(), GameBuds).unwrap().iter().all(|s| !s.id.starts_with("buttons")));
        assert_eq!(write(&Fake::new([&r]).io(), GameBuds, "buttons_right_2", &n(0xe9)), Err(Error::Offline));
        sends(GameBuds, "sidetone", n(6), &[&[0, 0x39, 6], &[0, 9]], 64);
        sends(GameBuds, "limiter", n(1), &[&[0, 0x27, 1], &[0, 9]], 64);
        sends(GameBuds, "in_ear", n(0), &[&[0, 0xc5, 0], &[0, 9]], 64);
        let r = reports(GameBuds, "eq", &gains(vec![1.0; 10])).unwrap();
        assert_eq!((&r[0][..], &r[1][..8]), (&b"\0\x19\0\x01Custom"[..], &[0, 0x33, 32, 0, 1, 10, 0x86, 5][..]));
    }
}
