// SPDX-FileCopyrightText: 2012-2013 Daniel Pavel, 2014-2024 Solaar contributors
// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2026 Andrew Hexen
// SPDX-FileCopyrightText: 2026 HeadsetLink contributors
// SPDX-FileCopyrightText: 2026 Some1sm
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Logitech headsets that do not speak HID++ 2.0 over the ff43/0202 collection; those are handled by `crate::logitech`.
use super::*;
use std::{collections::HashMap, f64::consts::PI};

#[derive(Clone, Copy)]
pub enum Variant {
    ProX2,
    ProX3,
    G522,
    G325,
    A20x { wired: bool },
    A50Gen5,
    /// Only its battery is known.
    A50X,
    A50Gen4,
    MixAmp,
    G535,
    G930,
    Zone,
}
use Variant::*;

const PARAMETRIC: [u16; 10] = [20, 50, 125, 250, 500, 1000, 2500, 5000, 10000, 20000];

fn hertz(f: impl IntoIterator<Item = u16>) -> Vec<String> {
    f.into_iter().map(|f| format!("{f} Hz")).collect()
}

fn gate(levels: &[&str]) -> Setting {
    choice("noise", MIC, "Noise reduction", levels)
}

const GATES: [&str; 3] = ["Off", "Night", "Tournament"];

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    match v {
        A50X => {
            let r = gen5(io, 6, 0x0c)?;
            Ok(vec![battery(if r[6] <= 100 { Ok((Some(r[6] as u32), r[8] != 0)) } else { rejected("battery level out of range") })?])
        }
        A50Gen5 => {
            let r = gen5(io, 6, 0x0c)?;
            let mut s = vec![battery(Ok((Some(r[6] as u32), r[8] != 0)))?];
            if let Ok(r) = gen5(io, 0x0a, 0x0c) {
                s.push(balance(r[6].min(12) as u32, 6, 6, 12));
            }
            let volume = gen5(io, 8, 0x0c).and_then(|r| if r[2] >= 6 && r[8] <= 21 { Ok(json!(r[8])) } else { rejected("volume out of range") });
            s.extend([
                with(range("volume", SOUND, "Volume", 21), optional(volume)?),
                sidetone(6),
                gate(&GATES),
                eq(hertz(PARAMETRIC), 6),
                toggle("light", LIGHT, "Light"),
            ]);
            Ok(s)
        }
        A50Gen4 => {
            if gen4_get(io, 0x54, &[])?[3] & 2 == 0 {
                return Err(Error::Offline);
            }
            let mut s = vec![battery(gen4_get(io, 0x7c, &[]).map(|r| (Some((r[3] & 0x7f) as u32), r[3] & 0x80 != 0)))?];
            if let Ok(r) = gen4_get(io, 0x72, &[]) {
                s.push(balance(r[3] as u32, 125, 130, 255));
            }
            let slider = |id| optional(gen4_get(io, 0x68, &[id]).and_then(|r| if r[3..5] == [0x68, id] && r[5] <= 100 { Ok(json!(r[5])) } else { rejected("unknown response") }));
            s.extend([with(sidetone(100), slider(5)?), with(range("mic_volume", MIC, "Microphone volume", 100), slider(4)?)]);
            for (id, stream) in GEN4_STREAM {
                s.push(with(range(stream.0, stream.1, stream.2, 100), slider(id)?));
            }
            let preset = gen4_preset(io);
            let gains = preset.clone().and_then(|p| gen4_get(io, 0x69, &[p]).map(|r| (r[3..5] == [0x69, p]).then(|| r[5..10].iter().map(|g| *g as i32 - 12).collect::<Vec<_>>())));
            let first = |cmd| gen4_get(io, cmd, &[0]).ok().map(|r| r[3]);
            let noise = gen4_get(io, 0x6a, &[]).ok().filter(|r| r[3] == 0x6a).and_then(|r| GEN4_GATES.iter().position(|g| *g == r[4]));
            s.extend([
                known(gate(&["Off", "Night", "Tournament", "Home"]), noise),
                known(choice("mic_eq", MIC, "Microphone tone", &["Bright", "Airy", "Warm"]), first(0x7b)),
                known(Setting { help: "Changes apply to the active preset.", ..eq(bands(5), 12) }, gains.ok().flatten()),
                known(range("prompts", SOUND, "Prompt volume", 100), first(0x7a)),
                known(idle_choice(&[10, 15, 20, 25, 30]), first(0x78)),
            ]);
            s.insert(0, with(choice("preset", SOUND, "Preset", &["1", "2", "3"]), optional(preset.map(|p| json!(p - 1)))?));
            Ok(s)
        }
        MixAmp => {
            let preset = mixamp_preset(io)?;
            let at = |id: u8| gen4_get(io, 0xa8, &[id]).and_then(|r| if r[3..5] == [0xa8, id] && r[5] <= 100 { Ok(r[5]) } else { rejected("unknown response") });
            let mut s = vec![with(choice("preset", SOUND, "Preset", &["1", "2", "3", "4"]), preset)];
            for (id, setting) in MIXAMP_LEVELS {
                s.push(with(range(setting.0, setting.1, setting.2, 100), at(id)?));
            }
            let r = gen4_get(io, 0xaa, &[])?;
            s.push(with(gate(&["Streaming", "Night", "Home", "Tournament"]), MIXAMP_GATES.iter().position(|g| r[3] == 0xaa && r[4..14] == *g)));
            let r = gen4_get(io, 0xa9, &[preset])?;
            if r[3..5] != [0xa9, preset] {
                return rejected("unknown response");
            }
            let gains: Vec<i32> = r[5..10].iter().map(|g| *g as i32 - 12).collect();
            s.push(with(Setting { help: "Changes apply to the active preset.", ..eq(bands(5), 7) }, gains));
            Ok(s)
        }
        G535 => Ok(vec![battery(g535(io, &[5, 0x0d]).map(|r| (Some(g535_percent(u16::from_be_bytes([r[4], r[5]]))), r[6] == 3)))?, sidetone(100), idle_choice(&[0, 1, 2, 5, 10, 15, 30])]),
        G930 => {
            io.main.feature(&padded(&[0xff, 9, 0, 0xfd, 0xf4, 0x10, 5, 0xb1, 0xbf, 0xa0, 4], 64))?;
            let mut b = [0; 64];
            let mut n = 0;
            // The third response is the good one.
            for i in 0..3 {
                if i > 0 {
                    io.main.pause(100);
                }
                b[0] = 0xff;
                n = io.main.get_feature(&mut b)?;
            }
            let level = if n > 13 { Ok((Some(percent(b[13], 44, 91)), false)) } else { rejected("incomplete response") };
            Ok(vec![battery(level)?, sidetone(128)])
        }
        Zone => Ok(vec![sidetone(10), toggle("voice", SOUND, "Voice prompts"), toggle("rotate_mute", MIC, "Mute when the boom is raised")]),
        _ => centurion(&Centurion::new(io, v)),
    }
}

/// The battery alone, asked as in `read`, with what `read` asks before it and the preset. Empty if there is nothing to save.
pub fn charge(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    Ok(match v {
        A50Gen5 => {
            let r = gen5(io, 6, 0x0c)?;
            vec![battery(Ok((Some(r[6] as u32), r[8] != 0)))?]
        }
        A50Gen4 => {
            if gen4_get(io, 0x54, &[])?[3] & 2 == 0 {
                return Err(Error::Offline);
            }
            let level = battery(gen4_get(io, 0x7c, &[]).map(|r| (Some((r[3] & 0x7f) as u32), r[3] & 0x80 != 0)))?;
            vec![with(choice("preset", SOUND, "Preset", &["1", "2", "3"]), optional(gen4_preset(io).map(|p| json!(p - 1)))?), level]
        }
        MixAmp | G535 | G930 | Zone => vec![],
        _ => vec![battery(Centurion::new(io, v).battery())?],
    })
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match (v, id) {
        (A50Gen5, "volume") => gen5_set(io, 8, 0x1b, &[0xff, n]),
        (A50Gen5, "sidetone") => gen5_set(io, 9, 0x1c, &[1, 0xff, n]),
        (A50Gen5, "noise") => gen5_set(io, 0x14, 0x2d, &[[0, 1, 4][i.n.min(2) as usize]]),
        (A50Gen5, "light") => gen5_set(io, 0x0f, 0x1c, &[if n == 0 { 0 } else { 100 }]),
        (A50Gen5, "eq") => {
            let mut p = vec![1, 3, 0];
            for (f, g) in PARAMETRIC.iter().zip(&i.bands) {
                let [a, b] = f.to_be_bytes();
                p.extend([a, b, 22, 0, twentieths(*g)]);
            }
            gen5_set(io, 0x0d, 0x2c, &p)
        }
        (A50Gen4, _) => {
            gen4_write(io, id, i)?;
            // Without this it is lost on turning it off.
            for _ in 0..3 {
                let r = gen4(io, 0x61, &[])?;
                match r[1..5] {
                    [0, ..] | [2, _, _, 0] => return Ok(()),
                    [2, _, _, 2] => io.main.pause(1500),
                    _ => break,
                }
            }
            rejected("the base station did not save the change")
        }
        (MixAmp, _) => {
            let (cmd, data) = match id {
                "noise" => (0xa4, MIXAMP_GATES[i.n.min(3) as usize].to_vec()),
                "preset" => (0xa7, vec![n]),
                "eq" => (0xa3, [mixamp_preset(io)?].into_iter().chain(i.bands.iter().map(|g| (g.round() + 12.0) as u8)).collect()),
                _ => match MIXAMP_LEVELS.iter().find(|l| l.1.0 == id) {
                    Some((level, _)) => (0xa2, vec![*level, n]),
                    None => return invalid("unknown setting"),
                },
            };
            gen4_set(io, cmd, &data, 3, cmd)?;
            // Without this it is lost on unplugging. It can take a couple of seconds.
            io.send(&[2, 0xa1], 64)?;
            match io.receive(5000, |r| r.first() == Some(&2))?.get(1) {
                Some(0 | 2) => Ok(()),
                _ => rejected("the MixAmp did not save the change"),
            }
        }
        (G535, "sidetone") => g535_set(io, [4, 0x1d, n]),
        (G535, "idle") => g535_set(io, [5, 0x2d, n]),
        (G930, "sidetone") => io.main.feature(&padded(&[0xff, 0x0a, 0, 0xff, 0xf4, 0x10, 5, 0xda, 0x8f, 0xf2, 1, n], 64)),
        (Zone, "sidetone") => io.main.feature(&padded(&[0x22, 0xf1, 4, 0, 4, 0x3d, n], 20)),
        (Zone, "voice") => io.main.feature(&padded(&[0x22, 0xf1, 4, 0, 5, 0x3d, n], 20)),
        (Zone, "rotate_mute") => io.main.feature(&padded(&[0x22, 0xf1, 4, 0, 5, 0x6d, n], 20)),
        (ProX2 | ProX3 | G522 | G325, _) => centurion_write(&Centurion::new(io, v), id, i),
        _ => invalid("unknown setting"),
    }
}

type Level = (&'static str, &'static str, &'static str);
const GEN4_STREAM: [(u8, Level); 4] = [(0, MIXAMP_LEVELS[2].1), (1, MIXAMP_LEVELS[3].1), (2, MIXAMP_LEVELS[4].1), (3, MIXAMP_LEVELS[5].1)];
/// Streaming, night, tournament and home.
const GEN4_GATES: [u8; 4] = [0, 1, 3, 2];
const MIXAMP_LEVELS: [(u8, Level); 6] = [
    (9, ("sidetone", SOUND, "Sidetone")),
    (8, ("mic_volume", MIC, "Microphone volume")),
    (1, ("stream_mic", STREAM, "Microphone")),
    (3, ("stream_chat", STREAM, "Chat")),
    (5, ("stream_game", STREAM, "Game")),
    (7, ("stream_aux", STREAM, "Auxiliary input")),
];
const STREAM: &str = "Stream output";
/// The official program only offers these blocks.
const MIXAMP_GATES: [[u8; 10]; 4] = [
    [0x32, 1, 0xe4, 8, 0x90, 0x0f, 0xc6, 0, 0x2a, 0],
    [0x32, 1, 0xe4, 8, 0x90, 7, 0xc6, 0, 0x67, 0],
    [0x32, 1, 0xe4, 8, 0x90, 0x0f, 0xc6, 0, 0x0a, 0],
    [0x22, 1, 4, 9, 0x90, 0x0f, 0xc6, 0, 0xca, 0],
];

fn mixamp_preset(io: &Io) -> Result<u8> {
    match gen4_get(io, 0xac, &[])?[3..5] {
        [0xac, p @ 0..=3] => Ok(p),
        _ => rejected("unknown preset"),
    }
}

/// From all chat (0) to all game (`max`), with the center between `lo` and `hi`.
fn balance(n: u32, lo: u32, hi: u32, max: u32) -> Setting {
    chatmix(if n >= lo { 100 } else { n * 100 / lo }, if n <= hi { 100 } else { max.saturating_sub(n) * 100 / (max - hi) })
}

/// 0.05 dB steps with zero at 120.
fn twentieths(gain: f64) -> u8 {
    ((gain * 20.0).round() + 120.0) as u8
}

fn gen5_frame(cmd: u8, handle: u8, payload: &[u8]) -> Vec<u8> {
    [&[2, 0x0c, 3 + payload.len() as u8, 0, cmd, handle], payload].concat()
}

fn gen5(io: &Io, cmd: u8, handle: u8) -> Result<Vec<u8>> {
    io.ask(&gen5_frame(cmd, handle, &[]), 64, 9, |r| r.len() > 4 && r[..2] == [2, 0x0c] && r[4] == cmd && r[2] > 3)
}

fn gen5_set(io: &Io, cmd: u8, handle: u8, payload: &[u8]) -> Result<()> {
    io.send(&gen5_frame(cmd, handle, payload), 64)
}

/// The response does not say which command it answers, so the queue is drained first.
fn gen4(io: &Io, cmd: u8, payload: &[u8]) -> Result<Vec<u8>> {
    let mut f = vec![2, cmd];
    if !payload.is_empty() {
        f.push(payload.len() as u8);
        f.extend(payload);
    }
    io.drain(0)?;
    io.send(&f, 64)?;
    // Changes can take seconds, while it talks to the headset.
    let r = io.receive(6000, |r| r.first() == Some(&2) && r.len() >= 64)?;
    if r[1] > 2 || r[1] == 1 { rejected("the base station rejected the command") } else { Ok(r) }
}

fn gen4_get(io: &Io, cmd: u8, payload: &[u8]) -> Result<Vec<u8>> {
    let r = gen4(io, cmd, payload)?;
    if r[1] == 2 { Ok(r) } else { rejected("response without data") }
}

fn gen4_write(io: &Io, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match id {
        "sidetone" => gen4_set(io, 0x62, &[5, n], 4, 5),
        "mic_volume" => gen4_set(io, 0x62, &[4, n], 4, 4),
        "noise" => {
            let level = GEN4_GATES[i.n.min(3) as usize];
            gen4_set(io, 0x64, &[level], 3, level)
        }
        "mic_eq" => gen4(io, 0x71, &[n]).map(drop),
        "prompts" => gen4(io, 0x76, &[n]).map(drop),
        "idle" => gen4(io, 0x74, &[n]).map(drop),
        "preset" => {
            gen4_set(io, 0x67, &[n + 1], 4, n + 1)?;
            // The base station takes a while to apply it.
            for _ in 0..8 {
                io.main.pause(200);
                if gen4_preset(io)? == n + 1 {
                    return Ok(());
                }
            }
            rejected("the base station does not confirm the preset")
        }
        "eq" => {
            let preset = gen4_preset(io)?;
            let gains = i.bands.iter().map(|g| (g.round() + 12.0) as u8);
            gen4_set(io, 0x63, &[preset].into_iter().chain(gains).collect::<Vec<_>>(), 4, preset)
        }
        _ => match GEN4_STREAM.iter().find(|l| l.1.0 == id) {
            Some((level, _)) => gen4_set(io, 0x62, &[*level, n], 4, *level),
            None => invalid("unknown setting"),
        },
    }
}

/// If it carries data, it echoes `echo` at `at`.
fn gen4_set(io: &Io, cmd: u8, payload: &[u8], at: usize, echo: u8) -> Result<()> {
    let r = gen4(io, cmd, payload)?;
    if r[1] == 2 && r[at] != echo { rejected("the base station does not confirm the change") } else { Ok(()) }
}

fn gen4_preset(io: &Io) -> Result<u8> {
    match gen4_get(io, 0x6c, &[])?[3] {
        p @ 1..=3 => Ok(p),
        _ => rejected("unknown preset"),
    }
}

fn g535(io: &Io, cmd: &[u8]) -> Result<Vec<u8>> {
    let r = io.ask(&[&[0x11, 0xff], cmd].concat(), 20, 7, |r| r.len() > 3 && r[0] == 0x11 && (r[2] == 0xff || r[2..4] == cmd[..2]))?;
    if r[2] == 0xff { Err(Error::Offline) } else { Ok(r) }
}

fn g535_set(io: &Io, cmd: [u8; 3]) -> Result<()> {
    if g535(io, &cmd)?[4] == cmd[2] { Ok(()) } else { rejected("the headset does not confirm the change") }
}

fn g535_percent(mv: u16) -> u32 {
    const CURVE: [(u32, u32); 6] = [(3310, 0), (3664, 5), (3730, 20), (3766, 30), (3817, 50), (4175, 100)];
    let mv = (mv as u32).clamp(CURVE[0].0, CURVE[5].0);
    CURVE.windows(2).find(|w| mv <= w[1].0).map_or(100, |w| w[0].1 + (mv - w[0].0) * (w[1].1 - w[0].1) / (w[1].0 - w[0].0))
}

const BRIDGE: u16 = 0x0003;
const BATTERY: u16 = 0x0104;
const SLEEP: u16 = 0x0108;
const PARA_EQ: u16 = 0x020d;
const NOISE: u16 = 0x0602;
const SIDETONE: u16 = 0x0604;
const VOICE: u16 = 0x060b;
const LIMITER: u16 = 0x060d;
const MIC_GAIN: u16 = 0x0611;
const LIGHTING: u16 = 0x0621;
const MIC_MUTE: u16 = 0x0601;
const AI_NOISE: u16 = 0x060e;
const SAVER: u16 = 0x0618;
const QUIET: u16 = 0x0631;
const ONBOARD_EQ: u16 = 0x0636;
const BLUE_VOICE: u16 = 0x0900;
const BLUE_GATE: u16 = 0x0902;
/// The modules that treat the voice of the G522.
const MODULES: [(u16, &str, &str); 6] = [
    (0x0901, "mic_voice_noise", "Background noise reduction"),
    (BLUE_GATE, "mic_gate", "Noise gate"),
    (0x0903, "mic_compressor", "Compressor"),
    (0x0904, "mic_deesser", "De-esser"),
    (0x0905, "mic_pop", "Pop filter"),
    (0x0907, "mic_low_cut", "Low-cut filter"),
];

/// The receiver acts as a bridge: commands for the headset are wrapped in commands for it.
struct Centurion<'a> {
    io: &'a Io,
    v: Variant,
    prefix: &'static [u8],
    bridge: Cell<u8>,
    /// Index of each feature; 0 if absent.
    known: RefCell<HashMap<u16, u8>>,
}

impl<'a> Centurion<'a> {
    fn new(io: &'a Io, v: Variant) -> Self {
        Centurion { io, v, prefix: if let ProX2 = v { &[0x51] } else { &[0x50, 0x23] }, bridge: Cell::new(0), known: RefCell::default() }
    }

    fn frame(&self, flags: u8, payload: &[u8]) -> Vec<u8> {
        [self.prefix, &[payload.len() as u8 + 1, flags], payload].concat()
    }

    fn payload<'r>(&self, r: &'r [u8]) -> Option<&'r [u8]> {
        let r = r.strip_prefix(self.prefix)?;
        r.get(2..1 + *r.first()? as usize).filter(|p| p.len() >= 2)
    }

    /// Command to the receiver, or to the headset if wired.
    fn direct(&self, index: u8, func: u8, params: &[u8], exact: bool) -> Result<Vec<u8>> {
        self.io.drain(0)?;
        self.io.send(&self.frame(0, &[&[index, func << 4 | 1], params].concat()), 64)?;
        let r = self.io.receive(WAIT, |r| self.payload(r).is_some_and(|p| p[0] == index && (!exact || p[1] == func << 4 | 1)))?;
        Ok(self.payload(&r).unwrap_or_default()[2..].to_vec())
    }

    /// Command to the headset through the receiver.
    fn relay(&self, index: u8, func: u8, params: &[u8]) -> Result<Vec<u8>> {
        let bridge = self.bridge.get();
        let sub = [&[0, index, func << 4 | 1], params].concat();
        if sub.len() > 0xfff {
            return invalid("command too long");
        }
        self.io.drain(0)?;
        let first = [&[bridge, 0x11, (sub.len() >> 8) as u8, sub.len() as u8], &sub[..sub.len().min(56)]].concat();
        let rest = sub.get(56..).unwrap_or_default().chunks(60).map(<[u8]>::to_vec);
        let parts: Vec<Vec<u8>> = std::iter::once(first).chain(rest).collect();
        for (i, p) in parts.iter().enumerate() {
            self.io.send(&self.frame((i as u8) << 1 | (i + 1 < parts.len()) as u8, p), 64)?;
        }
        let mut accepted = false;
        for _ in 0..8 + parts.len() {
            let r = match self.io.receive(WAIT, |r| self.payload(r).is_some()) {
                Err(Error::Offline) if accepted => return Err(self.why()),
                r => r?,
            };
            match self.payload(&r).unwrap_or_default() {
                [0xff, b, 0x11, _, ..] if *b == bridge => return Err(self.why()),
                [b, 0, _, on, ..] if *b == bridge && *on == 0 => return Err(Error::Offline),
                [b, 0x11, ..] if *b == bridge => accepted = true,
                [b, 0x10, _, _, 0, 0xff, i, ..] if *b == bridge && *i == index => return rejected("the headset rejected the command"),
                [b, 0x10, _, _, 0, i, _, data @ ..] if *b == bridge && *i == index => return Ok(data.to_vec()),
                _ => {}
            }
        }
        rejected("the headset does not answer the command")
    }

    /// After a failure, ask the receiver whether the headset is connected.
    fn why(&self) -> Error {
        match self.direct(self.bridge.get(), 0, &[], true) {
            Ok(p) if p.get(2..4).is_some_and(|s| s != [0, 0]) => Error::Rejected("the headset rejected the command".into()),
            Ok(p) if p.len() < 4 => Error::Rejected("incomplete response".into()),
            Ok(_) => Error::Offline,
            Err(e) => e,
        }
    }

    fn wired(&self) -> bool {
        matches!(self.v, A20x { wired: true })
    }

    fn send(&self, index: u8, func: u8, params: &[u8]) -> Result<Vec<u8>> {
        if self.wired() { self.direct(index, func, params, true) } else { self.relay(index, func, params) }
    }

    fn index(&self, f: u16) -> Result<u8> {
        if let Some(i) = self.known.borrow().get(&f) {
            return Ok(*i);
        }
        if !self.wired() && self.bridge.get() == 0 {
            match self.direct(0, 0, &BRIDGE.to_be_bytes(), false)?.first() {
                Some(i) if *i != 0 => self.bridge.set(*i),
                _ => return rejected("the receiver gives no access to the headset"),
            }
        }
        let i = self.send(0, 0, &f.to_be_bytes())?.first().copied().unwrap_or(0);
        self.known.borrow_mut().insert(f, i);
        Ok(i)
    }

    fn call(&self, f: u16, func: u8, params: &[u8]) -> Result<Vec<u8>> {
        match self.index(f)? {
            0 => rejected("the headset does not have this feature"),
            i => self.send(i, func, params),
        }
    }

    /// Adds the setting if the headset has the feature. A rejection does not hide the others.
    fn add(&self, out: &mut Vec<Setting>, f: u16, s: impl FnOnce() -> Result<Setting>) -> Result<()> {
        match self.index(f).and_then(|i| if i == 0 { rejected("") } else { s() }) {
            Ok(s) => out.push(s),
            Err(Error::Rejected(_)) => {}
            Err(e) => return Err(e),
        }
        Ok(())
    }

    /// Byte read, if not above `max`.
    fn byte(&self, f: u16, func: u8, max: u8) -> Result<Value> {
        optional(self.call(f, func, &[]).and_then(|r| match r.first() {
            Some(n) if *n <= max => Ok(json!(n)),
            _ => rejected("unknown response"),
        }))
    }

    fn battery(&self) -> Result<Battery> {
        if matches!(self.v, ProX2) && self.index(BATTERY)? == 0 {
            return self.old_battery();
        }
        let r = self.call(BATTERY, 0, &[])?;
        match r.first() {
            Some(n) if *n <= 100 => Ok((Some(*n as u32), matches!(r.get(2), Some(1 | 2)))),
            _ => rejected("battery level out of range"),
        }
    }

    /// PRO X 2 with the old firmware.
    fn old_battery(&self) -> Result<Battery> {
        let r = self.io.ask(&[0x51, 8, 0, 3, 0x1a, 0, 3, 0, 4, 0x0a], 64, 7, |r| r.len() > 12 && r[0] == 0x51 && (r[1] == 5 && r[6] == 0 || r[1] == 0x0b && r[8] == 4))?;
        match (r[1], r[10]) {
            (5, _) => Err(Error::Offline),
            (_, n @ 0..=100) => Ok((Some(n as u32), r[12] == 2)),
            _ => rejected("battery level out of range"),
        }
    }
}

fn centurion(c: &Centurion) -> Result<Vec<Setting>> {
    let mut s = vec![battery(c.battery())?];
    if let A20x { .. } = c.v {
        return Ok(s);
    }
    let max = if let ProX2 = c.v { 100 } else { 9 };
    c.add(&mut s, SIDETONE, || {
        // Version 1 has no third byte.
        let level = c.call(SIDETONE, 0, &[]).and_then(|r| match (c.v, &r[..]) {
            (_, [_, _, _, n, ..]) | (ProX2, [_, _, n]) if *n <= max => Ok(json!(n)),
            _ => rejected("unknown response"),
        });
        Ok(with(sidetone(max as u16), optional(level)?))
    })?;
    let limit = if let ProX2 = c.v { 255 } else { 90 };
    c.add(&mut s, SLEEP, || Ok(with(idle(limit as u16, 1), c.byte(SLEEP, 0, limit)?)))?;
    if let ProX2 = c.v {
        c.add(&mut s, ONBOARD_EQ, || {
            let b = onboard(c)?;
            Ok(with(eq(hertz(b.iter().map(|b| b.freq)), 12), b.iter().map(|b| b.gain).collect::<Vec<_>>()))
        })?;
        return common(c, s);
    }
    if let G522 = c.v {
        if let Ok([_, dim, off, ..]) = c.call(SLEEP, 0, &[]).as_deref() {
            for (id, label, now) in [("light_dim", "Dim the lights when idle after", dim), ("light_sleep", "Turn off the lights when idle after", off)] {
                s.push(with(Setting { id, label: label.into(), group: LIGHT, help: "", ..idle(255, 1) }, *now));
            }
        }
        c.add(&mut s, PARA_EQ, || {
            let b = para_eq(c)?;
            let gains: Vec<f64> = b.iter().map(|b| (b.2 as f64 - 120.0) / 20.0).collect();
            Ok(known(eq(hertz(b.iter().map(|b| b.0)), 6), gains))
        })?;
        for (f, id, label) in MODULES {
            c.add(&mut s, f, || Ok(with(toggle(id, MIC, label), c.byte(f, 1, 1)?.as_u64().map(|n| n == 1))))?;
        }
    } else {
        c.add(&mut s, PARA_EQ, || Ok(eq(hertz(PARAMETRIC), 6)))?;
    }
    c.add(&mut s, VOICE, || Ok(toggle("voice", SOUND, "Voice prompts")))?;
    match c.v {
        G522 => c.add(&mut s, LIGHTING, || lighting(c))?,
        G325 => {
            c.add(&mut s, NOISE, || Ok(with(gate(&["Off", "On"]), c.byte(NOISE, 0, 1)?)))?;
            c.add(&mut s, LIMITER, || Ok(toggle("volume_limit", SOUND, "Limit volume")))?;
        }
        _ => {
            c.add(&mut s, BLUE_GATE, || Ok(with(gate(&["Off", "On"]), c.byte(BLUE_GATE, 1, 1)?)))?;
        }
    }
    common(c, s)
}

/// What Solaar reads and writes in the same way on every model that has it.
fn common(c: &Centurion, mut s: Vec<Setting>) -> Result<Vec<Setting>> {
    let on = |f| c.byte(f, 0, 1).map(|v| v.as_u64().map(|n| n == 1));
    c.add(&mut s, MIC_MUTE, || match c.call(MIC_MUTE, 1, &[])?.first() {
        Some(n @ 0..=1) => Ok(mic_state(*n == 1)),
        _ => rejected("unknown response"),
    })?;
    c.add(&mut s, MIC_GAIN, || {
        let (min, max) = mic_gain(c)?;
        let gains: Vec<String> = (min..=max).map(|g| format!("{g} dB")).collect();
        let now = c.call(MIC_GAIN, 1, &[])?.first().map(|g| *g as i8).filter(|g| (min..=max).contains(g));
        Ok(with(choice("mic_gain", MIC, "Microphone gain", &gains.iter().map(String::as_str).collect::<Vec<_>>()), now.map(|g| g as i16 - min as i16)))
    })?;
    if !matches!(c.v, G325) {
        c.add(&mut s, NOISE, || Ok(with(toggle("mic_noise", MIC, "Microphone noise reduction"), on(NOISE)?)))?;
    }
    c.add(&mut s, AI_NOISE, || Ok(with(toggle("mic_ai", MIC, "AI noise reduction"), on(AI_NOISE)?)))?;
    c.add(&mut s, AI_NOISE, || Ok(with(choice("mic_ai_level", MIC, "AI noise reduction level", &["Off", "Low", "Medium", "High"]), c.byte(AI_NOISE, 2, 3)?)))?;
    c.add(&mut s, SAVER, || Ok(with(toggle("saver", POWER, "Battery saver"), on(SAVER)?)))?;
    c.add(&mut s, QUIET, || Ok(with(toggle("quiet", SOUND, "Mute notification sounds"), on(QUIET)?)))?;
    Ok(s)
}

/// Limits in dB, as the headset gives them.
fn mic_gain(c: &Centurion) -> Result<(i8, i8)> {
    match c.call(MIC_GAIN, 0, &[])?[..] {
        [a, b, ..] if (a as i8) < b as i8 && (b as i8) as i16 - (a as i8) as i16 <= 60 => Ok((a as i8, b as i8)),
        _ => rejected("unknown response"),
    }
}

/// Number, name, color count, speed and direction. The number is its position.
const LAMPS: [EffectOpt; 5] = [
    EffectOpt { value: "static", label: "Static", colors: 1, speed: false, direction: false, keys: false, exact: false },
    EffectOpt { value: "spectrum", label: "Color cycle", colors: 0, speed: true, direction: false, keys: false, exact: false },
    EffectOpt { value: "wave", label: "Color wave", colors: 0, speed: true, direction: true, keys: false, exact: false },
    EffectOpt { value: "breathing", label: "Breathing", colors: 1, speed: true, direction: false, keys: false, exact: false },
    EffectOpt { value: "dual", label: "Two colors", colors: 2, speed: false, direction: false, keys: false, exact: true },
];
/// Milliseconds per cycle, from slowest to fastest.
const PERIODS: [u16; 3] = [10000, 5000, 2000];

fn lighting(c: &Centurion) -> Result<Setting> {
    let have = c.call(LIGHTING, 1, &[0])?;
    let listed: Vec<u16> = have.get(1..).unwrap_or_default().as_chunks::<4>().0.iter().take(have.first().copied().unwrap_or(0) as usize).map(|e| u16::from_be_bytes([e[0], e[1]])).collect();
    let options: Vec<EffectOpt> = [EffectOpt { value: "off", label: "Off", ..Default::default() }].into_iter().chain((0..).zip(LAMPS).filter(|(n, _)| listed.contains(n)).map(|(_, e)| e)).collect();
    if options.len() == 1 {
        return rejected("unknown response");
    }
    let r = c.call(LIGHTING, 2, &[0]).unwrap_or_default();
    let value = r.get(1..10).and_then(|r| lamp_value(r.try_into().unwrap_or_default())).filter(|v| options.iter().any(|o| v["effect"] == o.value));
    Ok(with(unread("effect", LIGHT, "Effect", Kind::Effect { options, keys: vec![] }, ""), value.unwrap_or(Value::Null)))
}

/// Effect in two bytes and seven of data; off is static black.
fn lamp_value(r: [u8; 9]) -> Option<Value> {
    let near = |hi, lo| {
        let ms = u16::from_be_bytes([hi, lo]);
        1 + (0..3).min_by_key(|i| PERIODS[*i].abs_diff(ms)).unwrap_or(1)
    };
    Some(match r {
        [0, 0, 0, 0, 0, ..] => json!({ "effect": "off" }),
        [0, 0, ..] => json!({ "effect": "static", "colors": [hex(&r[2..5])] }),
        [0, 1, _, a, b, ..] => json!({ "effect": "spectrum", "speed": near(a, b) }),
        [0, 2, _, a, b, _, d, ..] => json!({ "effect": "wave", "speed": near(a, b), "direction": if d == 2 { 2 } else { 1 } }),
        [0, 3, _, _, _, _, a, b, _] => json!({ "effect": "breathing", "colors": [hex(&r[2..5])], "speed": near(a, b) }),
        [0, 4, ..] => json!({ "effect": "dual", "colors": [hex(&r[2..5]), hex(&r[5..8])] }),
        _ => return None,
    })
}

fn lamp(i: &Input) -> Vec<u8> {
    let [a, b] = PERIODS[(i.speed.clamp(1, 3) - 1) as usize].to_be_bytes();
    let ([r, g, l], [r2, g2, l2]) = (i.color, i.color2);
    let data = match i.effect {
        "static" => [0, r, g, l, 0, 0, 0, 0],
        "spectrum" => [1, 100, a, b, 255, 0, 0, 0],
        "wave" => [2, 100, a, b, 255, if i.direction == 2 { 2 } else { 0 }, 0, 0],
        "breathing" => [3, r, g, l, 100, a, b, 0],
        "dual" => [4, r, g, l, r2, g2, l2, 100],
        _ => [0; 8],
    };
    [&[0, 0][..], &data].concat()
}

fn centurion_write(c: &Centurion, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match (c.v, id) {
        (ProX2, "sidetone") if c.call(SIDETONE, 0, &[])?.len() < 4 => c.call(SIDETONE, 1, &[1, n]),
        (v, "sidetone") => c.call(SIDETONE, 1, &[!matches!(v, G325) as u8, 0xff, n]),
        (ProX2 | G325, "idle") => c.call(SLEEP, 1, &[n]),
        (_, "idle") => match c.call(SLEEP, 0, &[])?[..] {
            [_, a, b, ..] => c.call(SLEEP, 1, &[n, a, b]),
            _ => rejected("incomplete response"),
        },
        (G522, "light_dim" | "light_sleep") => match c.call(SLEEP, 0, &[])?[..] {
            [sleep, dim, off, ..] => match if id == "light_dim" { (n, off) } else { (dim, n) } {
                (0, 0) => return invalid("the headset needs one of the two times"),
                (dim, off) => c.call(SLEEP, 1, &[sleep, dim, off]),
            },
            _ => rejected("incomplete response"),
        },
        (G522, "eq") => {
            let b = para_eq(c)?;
            if b.len() != i.bands.len() {
                return rejected("the number of bands changed");
            }
            let mut p = vec![0; 3];
            for ((f, q, _), g) in b.iter().zip(&i.bands) {
                let [a, b] = f.to_be_bytes();
                p.extend([a, b, *q, 0, twentieths(*g)]);
            }
            c.call(PARA_EQ, 2, &p)
        }
        (ProX2, "eq") => {
            let mut b = onboard(c)?;
            if b.len() != i.bands.len() {
                return rejected("the number of bands changed");
            }
            b.iter_mut().zip(&i.bands).for_each(|(b, g)| b.gain = g.round() as i8);
            c.call(ONBOARD_EQ, 2, &onboard_payload(0, &b))?;
            // Copy that outlasts turning it off; it is not essential for hearing the change.
            match c.call(ONBOARD_EQ, 2, &onboard_payload(0x80, &b)) {
                Err(Error::Rejected(_)) => return Ok(()),
                r => r,
            }
        }
        (_, "eq") => {
            let mut p = vec![0; 3];
            for (f, g) in PARAMETRIC.iter().zip(&i.bands) {
                let [a, b] = f.to_be_bytes();
                p.extend([a, b, 22, 0, twentieths(*g)]);
            }
            c.call(PARA_EQ, 2, &p)
        }
        (_, "voice") => c.call(VOICE, 5, &[0, n]),
        (G522, "effect") => c.call(LIGHTING, 3, &lamp(i)),
        (G325, "noise") => c.call(NOISE, 1, &[n]),
        (G325, "volume_limit") => c.call(LIMITER, 1, &[n]),
        (ProX3, "noise") => {
            if n == 1 {
                c.call(BLUE_VOICE, 1, &[1])?;
            }
            c.call(BLUE_GATE, 0, &[n])
        }
        (_, "mic_gain") => {
            let (min, max) = mic_gain(c)?;
            let gain = min as i16 + n as i16;
            if gain > max as i16 {
                return invalid("unknown option");
            }
            c.call(MIC_GAIN, 2, &[gain as i8 as u8])
        }
        (_, "mic_noise") => c.call(NOISE, 1, &[n]),
        (_, "mic_ai") => c.call(AI_NOISE, 1, &[n]),
        (_, "mic_ai_level") => c.call(AI_NOISE, 3, &[n]),
        // It rejects being set to what it already has.
        (_, "saver") if c.call(SAVER, 0, &[])?.first() == Some(&n) => return Ok(()),
        (_, "saver") => c.call(SAVER, 1, &[n]),
        (_, "quiet") => c.call(QUIET, 1, &[n]),
        (G522, _) => match MODULES.iter().find(|m| m.1 == id) {
            Some((f, ..)) => c.call(*f, 0, &[n]),
            None => return invalid("unknown setting"),
        },
        _ => return invalid("unknown setting"),
    }
    .map(drop)
}

/// Frequency, Q and gain of each band.
fn para_eq(c: &Centurion) -> Result<Vec<(u16, u8, u16)>> {
    let r = c.call(PARA_EQ, 1, &[0, 0])?;
    let bands = r.get(1..).unwrap_or_default().as_chunks::<5>().0.iter().map(|b| (u16::from_be_bytes([b[0], b[1]]), b[2], u16::from_be_bytes([b[3], b[4]])));
    match bands.take_while(|b| b.0 != 0).collect::<Vec<_>>() {
        b if (1..=10).contains(&b.len()) => Ok(b),
        _ => rejected("unknown bands"),
    }
}

#[derive(Debug, PartialEq)]
struct Band {
    freq: u16,
    gain: i8,
    q: u8,
}

fn onboard(c: &Centurion) -> Result<Vec<Band>> {
    if c.call(ONBOARD_EQ, 0, &[])?.len() < 5 {
        return rejected("incomplete response");
    }
    let r = c.call(ONBOARD_EQ, 1, &[0])?;
    match r.get(1).map(|n| (*n as usize, r.get(2..2 + *n as usize * 4))) {
        Some((1.., Some(b))) => Ok(b.as_chunks::<4>().0.iter().map(|b| Band { freq: u16::from_be_bytes([b[0], b[1]]), gain: b[2] as i8, q: b[3] }).collect()),
        _ => rejected("unknown bands"),
    }
}

/// The bands and, computed here, the filters for playback and for the microphone.
fn onboard_payload(slot: u8, bands: &[Band]) -> Vec<u8> {
    let mut p = vec![slot, bands.len() as u8];
    for b in bands {
        let [hi, lo] = b.freq.to_be_bytes();
        p.extend([hi, lo, b.gain as u8, b.q]);
    }
    p.extend([5, 0x5a, 0xe3, 0, 3, 0x0e, 0, 2, 0, 0, 0]);
    p.extend(filters(bands, 48000.0, 1));
    p.extend(filters(bands, 16000.0, 2));
    p
}

/// Peaking filter for each band, all scaled down to avoid clipping.
fn filters(bands: &[Band], rate: f64, kind: u8) -> Vec<u8> {
    let biquads: Vec<[f64; 5]> = bands
        .iter()
        .map(|b| {
            let a = 10f64.powf(b.gain as f64 / 40.0);
            let w = 2.0 * PI * b.freq as f64 / rate;
            let alpha = w.sin() / (2.0 * (b.q as f64).max(0.1));
            let mid = -2.0 * w.cos();
            [1.0 + alpha * a, mid, 1.0 - alpha * a, mid, 1.0 - alpha / a].map(|c| c / (1.0 + alpha / a))
        })
        .collect();
    let scale = biquads.iter().fold(1.0, |m: f64, b| m.max(b[0].abs())) * 1.19;
    let count = bands.len() as u16;
    let mut out = vec![kind, 0];
    out.extend((count * 10 + 3).to_le_bytes());
    out.extend(count.to_le_bytes());
    // High half first, each half little endian.
    let mut push = |v: f64| {
        let [a, b, c, _] = (v.round() as i32).to_be_bytes();
        out.extend([b, a, 0, c]);
    };
    for [b0, b1, b2, a1, a2] in biquads {
        push(b0 / scale * 2f64.powi(31));
        push(b1 / scale * 2f64.powi(30));
        push(b2 / scale * 2f64.powi(31));
        push(a1 * 2f64.powi(30));
        push(a2 * 2f64.powi(31));
    }
    push(scale * 2f64.powi(26));
    out
}

#[cfg(test)]
mod tests {
    use super::{fake::*, *};

    /// Headset response through the receiver, with the bridge at index 5.
    fn reply(prefix: &[u8], index: u8, data: &[u8]) -> Vec<u8> {
        let p = [&[5, 0x10, 0, 0, 0, index, 1], data].concat();
        let mut f = [prefix, &[p.len() as u8 + 1, 0], &p].concat();
        f.resize(64, 0);
        f
    }

    fn bridge(prefix: &[u8]) -> Vec<u8> {
        padded(&[prefix, &[4, 0, 0, 1, 5]].concat(), 64)
    }

    fn play(replies: Vec<Vec<u8>>) -> Fake {
        let f = Fake::default();
        f.0.borrow_mut().replies = replies.into();
        f
    }

    const P: &[u8] = &[0x50, 0x23];

    #[test]
    fn g522() {
        let r = |i, d: &[u8]| reply(P, i, d);
        let ack = padded(&[0x50, 0x23, 3, 0, 5, 0x11], 64);
        let f = play(vec![
            bridge(P), ack.clone(), r(0, &[8, 0, 1]), ack, r(8, &[77, 0, 1]),
            r(0, &[9, 0, 1]), r(9, &[1, 1, 0xff, 4]),
            r(0, &[10, 0, 1]), r(10, &[30, 5, 6]), r(10, &[30, 5, 6]),
            r(0, &[11, 0, 1]), r(11, &[0, 0x03, 0xe8, 0x16, 0, 0xb4, 0x04, 0xb0, 0x20, 0, 0x78, 0, 0]),
            r(0, &[20, 0, 1]), r(20, &[1]), r(0, &[21, 0, 1]), r(21, &[0]), r(0, &[0]), r(0, &[0]), r(0, &[0]), r(0, &[0]),
            r(0, &[12, 0, 1]),
            r(0, &[13, 0, 1]), r(13, &[2, 0, 0, 0, 0, 0, 3, 0, 0]), r(13, &[0, 0, 3, 1, 2, 3, 100, 0x13, 0x88, 0]),
            r(0, &[14, 0, 1]), r(14, &[1]),
            r(0, &[15, 0, 1]), r(15, &[0xfa, 6]), r(15, &[0xfb]),
            r(0, &[16, 0, 1]), r(16, &[1]),
            r(0, &[17, 0, 1]), r(17, &[0]), r(17, &[2]),
            r(0, &[18, 0, 1]), r(18, &[1]),
            r(0, &[0]),
        ]);
        assert_eq!(alone(&f, |io| read(io, G522), |io| charge(io, G522)), (35, 3));
        let s = read_all(&f, |io| read(io, G522));
        assert_eq!(s.iter().map(|s| s.id).collect::<Vec<_>>(), ["battery", "sidetone", "idle", "light_dim", "light_sleep", "eq", "mic_voice_noise", "mic_gate", "voice", "effect", "mic_state", "mic_gain", "mic_noise", "mic_ai", "mic_ai_level", "saver"]);
        assert_eq!(text(&s, "effect"), json!({"effect": "breathing", "colors": ["#010203"], "speed": 2}));
        assert_eq!((text(&s, "mic_state"), text(&s, "mic_gain"), text(&s, "mic_noise")), (json!("Muted"), json!(1), json!(true)));
        assert_eq!((text(&s, "mic_ai"), text(&s, "mic_ai_level"), text(&s, "saver")), (json!(false), json!(2), json!(true)));
        assert_eq!((text(&s, "battery"), text(&s, "sidetone"), text(&s, "idle")), (json!("77 %, charging"), json!(4), json!(30)));
        assert_eq!(["light_dim", "light_sleep", "eq", "mic_voice_noise", "mic_gate"].map(|id| text(&s, id)), [json!(5), json!(6), json!([3.0, 0.0]), json!(true), json!(false)]);
        let sent = f.sent();
        assert_eq!(sent[0], (vec![0x50, 0x23, 5, 0, 0, 1, 0, 3], 64));
        assert_eq!(sent[1], (vec![0x50, 0x23, 10, 0, 5, 0x11, 0, 5, 0, 0, 1, 1, 4], 64));
        assert_eq!(sent[2], (vec![0x50, 0x23, 8, 0, 5, 0x11, 0, 3, 0, 8, 1], 64));

        // The other two power-off bytes are preserved.
        let f = play(vec![bridge(P), r(0, &[10, 0, 1]), r(10, &[30, 5, 6]), r(10, &[])]);
        write(&f.io(), G522, "idle", &n(15)).unwrap();
        assert_eq!(f.sent()[3].0, [0x50, 0x23, 11, 0, 5, 0x11, 0, 6, 0, 10, 0x11, 15, 5, 6]);

        let f = play(vec![bridge(P), r(0, &[12, 0, 1]), r(12, &[])]);
        write(&f.io(), G522, "effect", &Input { effect: "dual", color: [0, 0xb8, 0xfc], color2: [0xff, 0, 0xab], ..Default::default() }).unwrap();
        assert_eq!(f.sent()[2].0, [0x50, 0x23, 18, 0, 5, 0x11, 0, 13, 0, 12, 0x31, 0, 0, 4, 0, 0xb8, 0xfc, 0xff, 0, 0xab, 0x64]);

        let f = play(vec![bridge(P), r(0, &[10, 0, 1]), r(10, &[30, 1, 0])]);
        assert!(matches!(write(&f.io(), G522, "light_dim", &n(0)), Err(Error::Invalid(_))));
        let f = play(vec![bridge(P), r(0, &[10, 0, 1]), r(10, &[30, 1, 16]), r(10, &[])]);
        write(&f.io(), G522, "light_sleep", &n(20)).unwrap();
        assert_eq!(f.sent()[3].0[8..], [0, 10, 0x11, 30, 1, 20]);
        let f = play(vec![bridge(P), r(0, &[7]), r(7, &[])]);
        write(&f.io(), G522, "mic_compressor", &n(1)).unwrap();
        let sent = f.sent();
        assert_eq!((&sent[1].0[8..], &sent[2].0[8..]), (&[0, 0, 1, 9, 3][..], &[0, 7, 1, 1][..]));

        // The frequency and width of each band are preserved.
        let f = play(vec![bridge(P), r(0, &[11, 0, 1]), r(11, &[0, 0x04, 0xb0, 0x20, 0, 0x78]), r(11, &[])]);
        write(&f.io(), G522, "eq", &gains(vec![-3.0])).unwrap();
        let sent = f.sent();
        assert_eq!(sent[2].0[8..], [0, 11, 0x11]);
        assert_eq!(sent[3].0[8..], [0, 11, 0x21, 0, 0, 0, 0x04, 0xb0, 0x20, 0, 0x3c]);

        let f = play(vec![bridge(P), r(0, &[11, 0, 1]), r(11, &[])]);
        let mut g = vec![0.0; 10];
        (g[0], g[9]) = (-6.0, 6.0);
        write(&f.io(), ProX3, "eq", &gains(g)).unwrap();
        let eq = &f.sent()[2].0;
        assert_eq!(eq.len(), 64, "fits in a single send");
        assert_eq!(eq[..19], [0x50, 0x23, 61, 0, 5, 0x11, 0, 56, 0, 11, 0x21, 0, 0, 0, 0, 20, 22, 0, 0]);
        assert_eq!(eq[59..], [0x4e, 0x20, 22, 0, 240]);
    }

    #[test]
    fn g522_extras() {
        let r = |i, d: &[u8]| reply(P, i, d);
        // What it already has is not sent again: the headset would reject it.
        let f = play(vec![bridge(P), r(0, &[7]), r(7, &[1])]);
        write(&f.io(), G522, "saver", &n(1)).unwrap();
        assert_eq!(f.sent().len(), 3);
        let f = play(vec![bridge(P), r(0, &[7]), r(7, &[0]), r(7, &[])]);
        write(&f.io(), G522, "saver", &n(1)).unwrap();
        assert_eq!(f.sent()[3].0[8..], [0, 7, 0x11, 1]);

        for (id, i, func) in [("mic_noise", 1, 0x11), ("mic_ai", 1, 0x11), ("mic_ai_level", 3, 0x31), ("quiet", 1, 0x11)] {
            let f = play(vec![bridge(P), r(0, &[7]), r(7, &[])]);
            write(&f.io(), G522, id, &n(i)).unwrap();
            assert_eq!(f.sent()[2].0[8..], [0, 7, func, i as u8], "{id}");
        }
        // The value counts from the minimum the headset gives.
        let f = play(vec![bridge(P), r(0, &[7]), r(7, &[0xfa, 6]), r(7, &[0xfa, 6])]);
        write(&f.io(), G522, "mic_gain", &n(1)).unwrap();
        assert_eq!(f.sent()[3].0[8..], [0, 7, 0x21, 0xfb]);
        let f = play(vec![bridge(P), r(0, &[7]), r(7, &[0xfa, 6])]);
        assert!(matches!(write(&f.io(), G522, "mic_gain", &n(13)), Err(Error::Invalid(_))));
    }

    #[test]
    fn lamp_round_trip() {
        for e in LAMPS {
            for (speed, direction) in [(1, 1), (2, 2), (3, 1)] {
                let mut v = json!({ "effect": e.value });
                if e.colors > 0 {
                    v["colors"] = json!(["#010203", "#040506"][..e.colors as usize]);
                }
                if e.speed {
                    v["speed"] = json!(speed);
                }
                if e.direction {
                    v["direction"] = json!(direction);
                }
                let i = check(&Kind::Effect { options: LAMPS.to_vec(), keys: vec![] }, &v).unwrap();
                assert_eq!(lamp_value(lamp(&i)[1..].try_into().unwrap()), Some(v));
            }
        }
        assert_eq!(lamp(&Input { effect: "off", ..Default::default() }), [0; 10]);
        assert_eq!(lamp_value([0; 9]), Some(json!({ "effect": "off" })));
        assert_eq!(lamp_value([0, 5, 0, 0, 0, 0, 0, 0, 0]), None);
    }

    #[test]
    fn powered_off() {
        // The receiver reports there is no headset.
        let f = play(vec![bridge(P), padded(&[0x50, 0x23, 5, 0, 5, 0, 0, 0], 64)]);
        assert_eq!(read(&f.io(), G325).err(), Some(Error::Offline));
        // Rejects the command and, when asked, says it is not there.
        let f = play(vec![bridge(P), padded(&[0x50, 0x23, 5, 0, 0xff, 5, 0x11, 1], 64), padded(&[0x50, 0x23, 7, 0, 5, 1, 1, 1, 0, 0], 64)]);
        assert_eq!(read(&f.io(), G325).err(), Some(Error::Offline));
        assert_eq!(f.sent()[2].0, [0x50, 0x23, 3, 0, 5, 1]);
    }

    #[test]
    fn other_centurion() {
        let r = |i, d: &[u8]| reply(P, i, d);
        let f = play(vec![bridge(P), r(0, &[7]), r(7, &[])]);
        write(&f.io(), G325, "sidetone", &n(9)).unwrap();
        assert_eq!(f.sent()[2].0, [0x50, 0x23, 11, 0, 5, 0x11, 0, 6, 0, 7, 0x11, 0, 0xff, 9]);

        let f = play(vec![bridge(P), r(0, &[7]), r(7, &[0xf4, 15]), r(7, &[])]);
        write(&f.io(), ProX3, "mic_gain", &n(0)).unwrap();
        assert_eq!(f.sent()[3].0, [0x50, 0x23, 9, 0, 5, 0x11, 0, 4, 0, 7, 0x21, 0xf4]);
        let f = play(vec![bridge(P), r(0, &[7]), r(7, &[]), r(0, &[8]), r(8, &[])]);
        write(&f.io(), ProX3, "noise", &n(1)).unwrap();
        let sent = f.sent();
        assert_eq!((&sent[2].0[8..], &sent[4].0[8..]), (&[0, 7, 0x11, 1][..], &[0, 8, 1, 1][..]));

        let f = play(vec![padded(&[0x50, 0x23, 6, 0, 0, 1, 4, 0, 1], 64), padded(&[0x50, 0x23, 6, 0, 4, 1, 60, 0, 2], 64)]);
        assert_eq!(text(&read(&f.io(), A20x { wired: true }).unwrap(), "battery"), "60 %, charging");
        assert_eq!(f.sent(), [(vec![0x50, 0x23, 5, 0, 0, 1, 1, 4], 64), (vec![0x50, 0x23, 3, 0, 4, 1], 64)]);
    }

    #[test]
    fn pro_x_2() {
        const P: &[u8] = &[0x51];
        let r = |i, d: &[u8]| reply(P, i, d);
        let f = play(vec![bridge(P), r(0, &[0]), padded(&[0x51, 0x0b, 0, 0, 0, 0, 0, 0, 4, 0, 55, 0, 2], 64)]);
        let c = f.io();
        assert_eq!(Centurion::new(&c, ProX2).battery(), Ok((Some(55), true)));
        assert_eq!(f.sent()[2], (vec![0x51, 8, 0, 3, 0x1a, 0, 3, 0, 4, 0x0a], 64));

        let f = play(vec![bridge(P), r(0, &[6]), r(6, &[1, 1, 20]), r(6, &[])]);
        write(&f.io(), ProX2, "sidetone", &n(100)).unwrap();
        assert_eq!(f.sent()[3].0, [0x51, 10, 0, 5, 0x11, 0, 5, 0, 6, 0x11, 1, 100]);

        let bands = [0, 5, 0, 80, 4, 1, 0, 240, 0xfe, 1, 2, 0xee, 0, 1, 8, 0x98, 0, 1, 0x19, 0xc8, 0, 1];
        let f = play(vec![bridge(P), r(0, &[6]), r(6, &[0; 5]), r(6, &bands), r(6, &[]), r(6, &[])]);
        write(&f.io(), ProX2, "eq", &gains(vec![4.0, 2.0, 0.0, 0.0, 0.0])).unwrap();
        let sent = f.sent();
        // 253 data bytes and 3 header bytes, in chunks of 56 and 60.
        let head: Vec<_> = sent[4..].iter().map(|s| s.0[1..3].to_vec()).collect();
        assert_eq!(head, [[61, 1], [61, 3], [61, 5], [61, 7], [21, 8]].repeat(2));
        assert_eq!(sent[4].0[3..20], [5, 0x11, 1, 0, 0, 6, 0x21, 0, 5, 0, 80, 4, 1, 0, 240, 2, 1]);
        // The same in the stored copy, as Solaar does.
        assert_eq!(sent[9].0[3..20], [5, 0x11, 1, 0, 0, 6, 0x21, 0x80, 5, 0, 80, 4, 1, 0, 240, 2, 1]);
    }

    /// The bytes are those HeadsetControl produces for the same bands.
    #[test]
    fn filter_bytes() {
        let band = |freq, gain, q| Band { freq, gain, q };
        let p = onboard_payload(0, &[band(80, 4, 1), band(240, -2, 1), band(750, 0, 1), band(2200, 0, 1), band(6600, -12, 2)]);
        let text: String = p.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(text, "00050050040100f0fe0102ee00010898000119c8f402055ae300030e0002000000010035000500906b0022259500af276a007f89800081f07e0090eb6a00c19b960068f867001047820051917b00244d6b0096339a00da466100e39186004d0a74003a4d6b0096e8a500c59d5000f3889400452a6000a73555000d79cd00df62460015bbc3001a993900e0c5040083020035000500906b0022939600136467005ca38100b8d87c007fb1690021039b00242f610014f58600622973007fcb6a001bc2a60006b84f00db0995005c8d5f0091cb6a001bbfcd00b5f42f00f5c5c3002b7a3900de425a00a23b4800152b4f0012925600f8124b00b0cb040057");
    }

    #[test]
    fn a50_gen5() {
        let r = |b: &[u8]| padded(b, 64);
        let f = play(vec![r(&[2, 0x0c, 6, 0, 6, 0x0c, 80, 0, 1]), r(&[2, 0x0c, 4, 0, 0x0a, 0x0c, 3]), r(&[2, 0x0c, 6, 0, 8, 0x0c, 0, 0, 21])]);
        assert_eq!(alone(&f, |io| read(io, A50Gen5), |io| charge(io, A50Gen5)), (3, 1));
        let s = read_all(&f, |io| read(io, A50Gen5));
        assert_eq!((text(&s, "battery"), text(&s, "chatmix"), text(&s, "volume")), (json!("80 %, charging"), json!("Game 50 %, chat 100 %"), json!(21)));
        assert_eq!(f.sent(), [(vec![2, 0x0c, 3, 0, 6, 0x0c], 64), (vec![2, 0x0c, 3, 0, 0x0a, 0x0c], 64), (vec![2, 0x0c, 3, 0, 8, 0x0c], 64)]);
        writable(&s, |id, i| write(&f.io(), A50Gen5, id, i));
        let mut eq = vec![2, 0x0c, 56, 0, 0x0d, 0x2c, 1, 3, 0];
        PARAMETRIC.iter().for_each(|f| eq.extend([(f >> 8) as u8, *f as u8, 22, 0, 240]));
        assert_eq!(f.sent(), [
            (vec![2, 0x0c, 5, 0, 8, 0x1b, 0xff, 21], 64),
            (vec![2, 0x0c, 6, 0, 9, 0x1c, 1, 0xff, 6], 64),
            (vec![2, 0x0c, 4, 0, 0x14, 0x2d, 4], 64),
            (eq, 64),
            (vec![2, 0x0c, 4, 0, 0x0f, 0x1c], 64),
        ]);
    }

    #[test]
    fn a50_gen4() {
        let r = |b: &[u8]| padded(b, 64);
        let f = play(vec![r(&[2, 2, 1, 2]), r(&[2, 2, 1, 0x80 | 45]), r(&[2, 2, 1, 128]), r(&[2, 2, 4, 0x68, 5, 30, 30]), r(&[2, 2, 4, 0x68, 4, 70, 70]), r(&[2, 2, 4, 0x68, 0, 1, 9]), r(&[2, 2, 4, 0x68, 1, 2, 9]), r(&[2, 2, 4, 0x68, 2, 3, 9]), r(&[2, 2, 4, 0x68, 3, 4, 9]), r(&[2, 2, 1, 2]), r(&[2, 2, 12, 0x69, 2, 5, 12, 13, 12, 24, 1, 1, 1, 1, 1]), r(&[2, 2, 3, 0x6a, 3, 0]), r(&[2, 2, 1, 2]), r(&[2, 2, 1, 40]), r(&[2, 2, 1, 15])]);
        assert_eq!(alone(&f, |io| read(io, A50Gen4), |io| charge(io, A50Gen4)), (15, 3));
        let s = read_all(&f, |io| read(io, A50Gen4));
        assert_eq!((text(&s, "battery"), text(&s, "chatmix")), (json!("45 %, charging"), json!("Game 100 %, chat 100 %")));
        assert_eq!((text(&s, "sidetone"), text(&s, "mic_volume"), text(&s, "preset")), (json!(30), json!(70), json!(1)));
        assert_eq!(["stream_game", "noise", "mic_eq", "eq", "prompts", "idle"].map(|id| text(&s, id)), [json!(3), json!(2), json!(2), json!([-7, 0, 1, 0, 12]), json!(40), json!(15)]);
        assert_eq!(f.sent().iter().map(|s| s.0[1]).collect::<Vec<_>>(), [0x54, 0x7c, 0x72, 0x68, 0x68, 0x68, 0x68, 0x68, 0x68, 0x6c, 0x69, 0x6a, 0x7b, 0x7a, 0x78]);
        writable(&s, |id, i| write(&Fake::default().io(), A50Gen4, id, i));
        let saved = r(&[2, 2, 2, 0x61]);

        let f = play(vec![r(&[2, 2, 2, 0x67, 3]), r(&[2, 2, 1, 1]), r(&[2, 2, 1, 3]), r(&[2, 2, 2, 0x61, 2]), saved.clone()]);
        write(&f.io(), A50Gen4, "preset", &n(2)).unwrap();
        assert_eq!(f.sent().iter().map(|s| s.0.clone()).collect::<Vec<_>>(), [vec![2, 0x67, 1, 3], vec![2, 0x6c], vec![2, 0x6c], vec![2, 0x61], vec![2, 0x61]]);
        let f = play(vec![r(&[2, 0]), r(&[2, 2, 2, 0x61, 1])]);
        assert!(matches!(write(&f.io(), A50Gen4, "idle", &n(30)), Err(Error::Rejected(_))));
        assert_eq!(f.sent()[0], (vec![2, 0x74, 1, 30], 64));
        let f = play(vec![r(&[2, 2, 1, 2]), r(&[2, 0]), saved]);
        write(&f.io(), A50Gen4, "eq", &gains(vec![-7.0, 0.0, 1.0, 0.0, 7.0])).unwrap();
        assert_eq!(f.sent()[1], (vec![2, 0x63, 6, 2, 5, 12, 13, 12, 19], 64));
        let f = play(vec![r(&[2, 1])]);
        assert!(write(&f.io(), A50Gen4, "noise", &n(2)).is_err());
        assert_eq!(f.sent(), [(vec![2, 0x64, 1, 3], 64)]);
        assert_eq!(read(&play(vec![r(&[2, 2, 1, 0])]).io(), A50Gen4).err(), Some(Error::Offline));
    }

    /// A MixAmp with its memory: the preset in use, the equalizer of each, its volumes and the answer.
    type State = (u8, [[u8; 5]; 4], [u8; 10], Vec<u8>);
    struct Memory(RefCell<State>);
    impl Port for Memory {
        fn write(&self, d: &[u8]) -> Result<()> {
            let (now, curves, levels, reply) = &mut *self.0.borrow_mut();
            let p = &d[3..];
            let data = match d[1] {
                0xa8 => vec![p[0], levels[p[0] as usize]],
                0xaa => MIXAMP_GATES[0].to_vec(),
                0xac => vec![*now],
                0xa9 => [&[p[0]], &curves[p[0] as usize][..]].concat(),
                0xa7 => { *now = p[0]; vec![] }
                0xa3 => { curves[p[0] as usize].copy_from_slice(&p[1..6]); vec![] }
                0xa2 => { levels[p[0] as usize] = p[1]; vec![] }
                0xa1 | 0xa4 => vec![],
                op => panic!("{op:x}"),
            };
            *reply = padded(&[&[2, 2, 0, d[1]], &data[..]].concat(), 64);
            Ok(())
        }
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms == 0 { vec![] } else { std::mem::take(&mut self.0.borrow_mut().3) };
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

    #[test]
    fn each_preset_keeps_its_equalizer() {
        use crate::service::{apply, change, undo};
        let model = |v: fn(&Variant) -> bool| MODELS.iter().find(|m| matches!(&m.proto, Proto::Logitech(x) if v(x))).unwrap();
        let mut d = Headset::new(model(|v| matches!(v, MixAmp)), Io::new(Box::new(Memory(RefCell::new((0, [[12; 5], [13; 5], [14; 5], [15; 5]], [50; 10], vec![])))), None));
        let now = d.read().unwrap();
        assert!(now[0].id == "preset" && d.reloads("preset") && d.per_profile("eq") && !d.per_profile("sidetone"));
        let mut original = serde_json::Map::from_iter([("eq".to_string(), text(&now, "eq")), ("sidetone".to_string(), text(&now, "sidetone"))]);
        let now = change(&mut d, &now, "sidetone", &json!(80)).unwrap();
        let mut now = change(&mut d, &now, "eq", &json!([1, 2, 3, 4, 5])).unwrap();
        assert_eq!(undo(&mut d, &mut now, &mut original), Ok(None));
        assert_eq!((text(&now, "eq"), text(&now, "sidetone")), (json!([0, 0, 0, 0, 0]), json!(50)));
        // Choosing the preset is not up to what gets applied, which belongs to the one in use.
        let now = change(&mut d, &now, "preset", &json!(2)).unwrap();
        let now = apply(&mut d, now, &serde_json::Map::from_iter([("preset".to_string(), json!(0))])).unwrap();
        assert_eq!((text(&now, "preset"), text(&now, "eq")), (json!(2), json!([2, 2, 2, 2, 2])));
        assert!(Headset::new(model(|v| matches!(v, A50Gen4)), Fake::default().io()).reloads("preset"));
    }

    #[test]
    fn mixamp() {
        let r = |b: &[u8]| padded(b, 64);
        let level = |id, v| r(&[2, 2, 4, 0xa8, id, v, 9]);
        let mut gate = vec![2, 2, 21, 0xaa];
        gate.extend(MIXAMP_GATES[1]);
        let f = play(vec![r(&[2, 2, 2, 0xac, 1]), level(9, 30), level(8, 70), level(1, 1), level(3, 2), level(5, 3), level(7, 4), r(&gate), r(&[2, 2, 12, 0xa9, 1, 15, 13, 12, 11, 5, 12, 12, 12, 12, 12])]);
        let s = read_all(&f, |io| read(io, MixAmp));
        assert_eq!((text(&s, "sidetone"), text(&s, "stream_aux"), text(&s, "noise"), text(&s, "preset")), (json!(30), json!(4), json!(1), json!(1)));
        assert_eq!(text(&s, "eq"), json!([3, 1, 0, -1, -7]));
        f.sent();
        let done = r(&[2, 0]);
        let f = play(vec![r(&[2, 2, 2, 0xac, 1]), done.clone(), done.clone(), done.clone(), done]);
        write(&f.io(), MixAmp, "eq", &gains(vec![3.0, 1.0, 0.0, -1.0, -7.0])).unwrap();
        write(&f.io(), MixAmp, "stream_game", &n(60)).unwrap();
        assert_eq!(f.sent(), [(vec![2, 0xac], 64), (vec![2, 0xa3, 6, 1, 15, 13, 12, 11, 5], 64), (vec![2, 0xa1], 64), (vec![2, 0xa2, 2, 5, 60], 64), (vec![2, 0xa1], 64)]);
        let f = play(vec![r(&[2, 1])]);
        assert!(write(&f.io(), MixAmp, "noise", &n(0)).is_err());
        assert_eq!(f.sent().len(), 1);
    }

    #[test]
    fn legacy() {
        assert_eq!([3000, 3310, 3664, 3766, 3996, 4200].map(g535_percent), [0, 0, 5, 30, 75, 100]);
        let r = |b: &[u8]| padded(b, 20);
        let f = play(vec![r(&[0x11, 0xff, 5, 0x0d, 0x0e, 0xe9, 3])]);
        assert_eq!(text(&read(&f.io(), G535).unwrap(), "battery"), "50 %, charging");
        assert_eq!(f.sent(), [(vec![0x11, 0xff, 5, 0x0d], 20)]);
        assert_eq!(read(&play(vec![r(&[0x11, 0xff, 0xff, 5, 0x0d, 5])]).io(), G535).err(), Some(Error::Offline));
        let f = play(vec![r(&[0x11, 0xff, 4, 0x1d, 60])]);
        write(&f.io(), G535, "sidetone", &n(60)).unwrap();
        assert_eq!(f.sent(), [(vec![0x11, 0xff, 4, 0x1d, 60], 20)]);

        let mut b = [0; 64];
        b[13] = 91;
        let f = Fake::new([&[], &[], &b]);
        assert_eq!(text(&read(&f.io(), G930).unwrap(), "battery"), "100 %");
        assert_eq!(f.sent(), [(vec![0xff, 9, 0, 0xfd, 0xf4, 0x10, 5, 0xb1, 0xbf, 0xa0, 4], 64)]);
        write(&f.io(), G930, "sidetone", &n(128)).unwrap();
        assert_eq!(f.sent(), [(vec![0xff, 0x0a, 0, 0xff, 0xf4, 0x10, 5, 0xda, 0x8f, 0xf2, 1, 128], 64)]);

        let s = read_all(&f, |io| read(io, Zone));
        writable(&s, |id, i| write(&f.io(), Zone, id, i));
        write(&f.io(), Zone, "rotate_mute", &n(1)).unwrap();
        assert_eq!(f.sent(), [(vec![0x22, 0xf1, 4, 0, 4, 0x3d, 10], 20), (vec![0x22, 0xf1, 4, 0, 5, 0x3d], 20), (vec![0x22, 0xf1, 4, 0, 5, 0x6d], 20), (vec![0x22, 0xf1, 4, 0, 5, 0x6d, 1], 20)]);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        let model = MODELS.iter().find(|m| matches!(m.proto, Proto::Logitech(MixAmp))).unwrap();
        let memory = Memory(RefCell::new((0, [[12; 5], [13; 5], [14; 5], [15; 5]], [50; 10], vec![])));
        crate::fuzz::contract(&mut Headset::new(model, Io::new(Box::new(memory), None)), &["noise"]); // The one it has is fixed.
    }

    #[test]
    fn a50_x() {
        let f = Fake::new([&[2, 0x0c, 6, 0, 6, 1, 88, 0, 1]]);
        let s = read(&f.io(), A50X).unwrap();
        assert_eq!((s.len(), text(&s, "battery")), (1, json!("88 %, charging")));
        assert_eq!(f.sent(), [(vec![2, 0x0c, 3, 0, 6, 0x0c], 64)]);
    }
}
