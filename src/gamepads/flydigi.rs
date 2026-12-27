// SPDX-FileCopyrightText: 2026 herigson
// SPDX-FileCopyrightText: 2026 Swatej Patil
// SPDX-FileCopyrightText: 2026 FlyHub contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! Flydigi Apex 5, per FlyPad (GPL-3.0), and Vader 5 Pro, per vader-linux and FlyHub (both MIT). Each profile is a block of
//! 840 bytes, and on the Apex another one of 380 with its lights.

use super::*;
use crate::mice;

const VID: u16 = 0x37d7;
const PAGE: u16 = 0xffa0;

struct Model {
    pid: u16,
    name: &'static str,
    /// The receiver is the same for other models, so the controller has to say that it is one of these.
    kinds: &'static [u8],
    report: u8,
    apex: bool,
}

const MODELS: [Model; 2] = [
    Model { pid: 0x2501, name: "Flydigi Apex 5", kinds: &[128, 129, 133, 134, 135, 136], report: 3, apex: true },
    Model { pid: 0x2401, name: "Flydigi Vader 5 Pro", kinds: &[130, 144, 145], report: 0, apex: false },
];

const INFO: u8 = 1;
const OPTIONS: u8 = 3;
const SET_OPTION: u8 = 0x13;
const SET_SLEEP: u8 = 0x17;
const SLOTS: u8 = 0xa1;
const ACTIVATE: u8 = 0xa2;
/// Reading a profile leaves it active. Then come the one that starts to write it and the one of each piece.
const READ: u8 = 0xa3;
const SAVE: u8 = 0xa6;
const READ_LIGHT: u8 = 0xa7;
/// How the buttons are, which arrives all the time.
const STATE: u8 = 0xef;
const FEEL: u8 = 0x51;
const FEEL_GRIP: u8 = 0x52;

const PIECE: usize = 20;
const BLOCK: usize = 840;
const LIGHT: usize = 380;

const KEYS: usize = 13;
const STICKS: usize = 109;
const TRIGGERS: usize = 123;
const GYRO: usize = 137;
const GRIPS: usize = 145;
const FEELS: usize = 185;
const CURVES: usize = 790;

/// One more than its code, because there is no button zero.
#[rustfmt::skip]
const ROWS: [&[(u8, &str)]; 4] = [
    &[(13, "LT"), (11, "LB"), (23, "M5"), (24, "M6"), (12, "RB"), (14, "RT")],
    &[(1, "↑"), (3, "↓"), (4, "←"), (2, "→"), (5, "A"), (6, "B"), (8, "X"), (9, "Y")],
    &[(15, "L3"), (16, "R3"), (7, "View"), (10, "Menu"), (25, "Fn"), (26, "Turbo")],
    &[(19, "M1"), (20, "M2"), (21, "M3"), (22, "M4")],
];
const VADER: [&[(u8, &str)]; 5] = [ROWS[0], ROWS[1], ROWS[2], ROWS[3], &[(17, "C"), (18, "Z"), (28, "Home")]];
const PAD: u32 = 1 << 16;
const MACRO: u8 = 32;
const KEYBOARD: u8 = 254;
const NONE: u8 = 255;
const UNKNOWN: u32 = 0xffff_ffff;

const SLEEPS: [u8; 6] = [0, 1, 5, 15, 60, 180];
const GYRO_AS: [(&str, u8); 3] = [("Off", 0), ("Left stick", 1), ("Right stick", 2)];
const GYRO_WHEN: [(&str, u8); 2] = [("While a button is held", 1), ("Each press of a button turns it on or off", 0)];
const ROUND: [(&str, &str); 2] = [("stick_left_round", "Left stick: circular range"), ("stick_right_round", "Right stick: circular range")];

const FEEL_IDS: [(&str, &str); 2] = [("trigger_left_feel", "Left trigger: feel"), ("trigger_right_feel", "Right trigger: feel")];
/// What each one starts with in the manufacturer's program.
#[rustfmt::skip]
const FEEL_MODES: [(&str, [u8; 5]); 6] = [
    ("Normal", [0, 255, 0, 0, 0]), ("Racing", [10, 30, 0, 0, 0]), ("Machine gun", [30, 50, 50, 17, 1]), ("Sniper", [50, 60, 60, 0, 1]), ("Wall", [80, 255, 1, 0, 0]), ("Vibrates with its grip", [1, 128, 1, 90, 0]),
];
const FEEL_BIND: [u8; 8] = [2, 10, 50, 1, 1, 1, 128, 0];
const FOLLOWS: u8 = 5;

const fn effect(value: &'static str, label: &'static str, colors: u8, speed: bool) -> EffectOpt {
    EffectOpt { value, label, colors, speed, direction: false, keys: false, exact: true }
}
const EFFECTS: [EffectOpt; 5] = [effect("off", "Off", 0, false), effect("static", "Static", 1, false), effect("breathing", "Breathing", 1, true), effect("wave", "Rainbow", 0, true), effect("default", "Default", 0, true)];
const EFFECT_CODES: [u8; 5] = [6, 5, 2, 1, 7];
/// Tenths of a second of each frame.
const PERIODS: [u8; 3] = [30, 15, 5];
const LEDS: usize = 12;

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    all.iter().filter(|d| find(d).is_some()).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn find(d: &DeviceInfo) -> Option<&'static Model> {
    MODELS.iter().find(|m| (d.vendor_id(), d.product_id(), d.usage_page()) == (VID, m.pid, PAGE))
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let (d, model) = all.iter().filter(|d| d.path().to_string_lossy() == key).find_map(|d| Some((d, find(d)?))).ok_or(Error::Offline)?;
    let pad = Pad { io: open_path(api, d)?, model };
    pad.info()?;
    Ok(vec![Box::new(pad)])
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, &'static str, Vec<&'static str>)> {
    MODELS.iter().map(|m| (VID, m.pid, m.name, vec!["profile battery sleep buttons vibration_left stick_left_start trigger_left_start gyro", if m.apex { "effect" } else { "gyro" }]))
}

#[cfg(test)]
pub const COUNT: usize = MODELS.len();

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Pad { io: port, model: &MODELS[i] })
}

struct Pad<P: Port> {
    io: P,
    model: &'static Model,
}

/// A byte with sign: from 128 on, 127 less it, or in two's complement if it is one of the last ones.
fn signed(b: u8) -> i16 {
    match b {
        0..=127 => b as i16,
        128..=227 => 127 - b as i16,
        _ => b as i8 as i16,
    }
}

fn unsigned(v: i16) -> u8 {
    if v < 0 { (127 - v) as u8 } else { v as u8 }
}

/// Works out the nine points of the curve, which are what the controller uses, and says whether it is one of its own curves.
fn curve(main: &mut [u8], extra: &mut [u8]) {
    let (center, edge) = (signed(main[1]) as f64, signed(extra[11]) as f64);
    let (from, to) = ((center.max(0.0), (-center).max(0.0)), (100.0 - edge.max(0.0), 100.0 + edge.min(0.0)));
    let place = |x: u8, y: u8| {
        let at = |a: f64, b: f64, v: u8| (a + (b - a) * v.min(127) as f64 / 127.0).round();
        (at(from.0, to.0, x), at(from.1, to.1, y))
    };
    let line = [from, place(main[2], main[3]), place(main[4], main[5]), to];
    for (i, p) in extra[1..10].iter_mut().enumerate() {
        let x = 12.5 * i as f64;
        let y = if x >= to.0 {
            to.1
        } else {
            // Before the start the first stretch goes on downwards.
            let first = (line[1].1 == 0.0) as usize;
            let s = (first..3).find(|s| x < line[s + 1].0).unwrap_or(2);
            let (a, b) = (line[s], line[s + 1]);
            if b.0 <= a.0 { a.1 } else { a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0) }
        };
        *p = (y.round().clamp(-50.0, 100.0) + 50.0) as u8;
    }
    let known = [[63, 63, 127, 127], [64, 96, 127, 127], [64, 32, 127, 127]].iter().position(|k| main[2..6] == *k);
    main[0] = known.filter(|_| center == 0.0 && edge == 0.0).unwrap_or(3) as u8;
    extra[0] = main[0];
}

fn function(b: u8, r: &[u8]) -> u32 {
    match r[0] {
        MACRO | KEYBOARD => UNKNOWN,
        t if t > MACRO || t == b => 0,
        t => PAD | (t as u32 + 1),
    }
}

/// The ten frames of twelve lights: a rainbow of thirty colors that moves three in each one.
fn rainbow(frame: usize, led: usize) -> [u8; 3] {
    const FADE: [(u8, u8); 10] = [(255, 0), (212, 42), (182, 73), (159, 96), (142, 113), (128, 128), (113, 142), (96, 159), (73, 182), (43, 212)];
    let at = (45 + led.saturating_sub(2) - 3 * frame) % 30;
    let (out, into) = FADE[at % 10];
    [[out, into, 0], [0, out, into], [into, 0, out]][at / 10]
}

fn frames(id: &str, color: [u8; 3]) -> Vec<u8> {
    let led = |frame: usize, led: usize| match id {
        "wave" => rainbow(frame, led),
        "default" if frame == 0 => [255, if led == 7 { 90 } else { 69 }, 0],
        "static" | "breathing" if frame == 0 => color,
        _ => [0; 3],
    };
    (0..10).flat_map(|f| (0..LEDS).flat_map(move |l| led(f, l))).collect()
}

/// What the lights do, if it is one of the offered ones.
fn light(l: &[u8]) -> Option<Value> {
    let e = &EFFECTS[EFFECT_CODES.iter().position(|c| *c == l[8])?];
    let color = [l[20], l[21], l[22]];
    if e.value == "off" {
        return Some(json!({ "effect": "off" }));
    }
    // One with more colors, or drawn by hand.
    let last = match e.value {
        "breathing" => 1,
        "wave" => 12,
        _ => 0,
    };
    let used = if e.value == "wave" { 360 } else { 36 * (last + 1) };
    if l[4] as usize != last || l[20..20 + used] != frames(e.value, color)[..used] {
        return None;
    }
    let mut out = json!({ "effect": e.value });
    if e.colors > 0 {
        out["colors"] = json!([hex(&color)]);
    }
    if e.speed {
        out["speed"] = json!(1 + PERIODS.iter().enumerate().min_by_key(|p| p.1.abs_diff(l[5])).map_or(1, |p| p.0));
    }
    Some(out)
}

fn feel(f: &[u8]) -> Option<u8> {
    let (_, p) = FEEL_MODES.get(f[0] as usize)?;
    let own = match f[0] {
        // Never touched, it has zeros.
        0 => f[10..15] == *p || f[10..15] == [0; 5],
        FOLLOWS => f[10..15] == *p && f[1..9] == FEEL_BIND,
        _ => f[10..15] == *p,
    };
    own.then_some(f[0])
}

fn choice(id: &'static str, group: &'static str, label: &str, options: Vec<Opt>, now: Option<u8>) -> Setting {
    let now = now.map(|n| json!(n)).filter(|n| options.iter().any(|o| o.value == *n)).unwrap_or(Value::Null);
    setting(id, group, label, Kind::Choice { options }, now)
}

fn chosen(v: &Value, options: impl IntoIterator<Item = u8>) -> Result<u8> {
    options.into_iter().find(|o| *v == json!(o)).map_or_else(|| invalid("unknown value"), Ok)
}

impl<P: Port> Pad<P> {
    fn frame(&self, command: u8, data: &[u8]) -> Vec<u8> {
        let body = [&[command, data.len() as u8 + 2], data].concat();
        let sum = body.iter().fold(0, |n: u8, b| n.wrapping_add(*b));
        let mut b = [&[self.model.report, 0x5a, 0xa5], &body[..], &[sum]].concat();
        b.resize(if self.model.report == 0 { 33 } else { 32 }, 0);
        b
    }

    /// The next answer to that command, without the number of its report.
    fn next(&self, command: u8, ms: i32) -> Result<Option<[u8; 64]>> {
        for _ in 0..2000 {
            let mut r = [0; 65];
            let n = self.io.read(&mut r, ms)?;
            if n == 0 {
                return Ok(None);
            }
            let at = (r[0] != 0x5a) as usize;
            // Of a piece cut short, the rest would be zeros.
            if matches!(command, READ | READ_LIGHT) && n < at + 6 + PIECE {
                continue;
            }
            if r[at..at + 2] == [0x5a, 0xa5] && r[at + 2] == command && command != STATE {
                return Ok(Some(r[at..at + 64].try_into().unwrap()));
            }
        }
        Ok(None)
    }

    fn ask(&self, command: u8, data: &[u8]) -> Result<[u8; 64]> {
        for _ in 0..3 {
            drain(&self.io)?;
            self.io.write(&self.frame(command, data))?;
            // It takes a while to save.
            if let Some(r) = self.next(command, if command == SAVE { 5000 } else { 500 })? {
                return Ok(r);
            }
        }
        Err(Error::Offline)
    }

    /// The battery. It fails if the controller is not one of this model.
    fn info(&self) -> Result<u8> {
        let r = self.ask(INFO, &[])?;
        let at = if r[4] < r[3] { 5 } else { 4 };
        if self.model.kinds.contains(&r[at]) { Ok(r[at + 6]) } else { Err(Error::Rejected("the controller of that receiver is another model".into())) }
    }

    /// Active profile, from zero, and the number of its last save.
    fn slot(&self) -> Result<(u8, u16)> {
        let r = self.ask(SLOTS, &[])?;
        // The other four are the same ones in its mode for the Switch.
        let p = r[5] % 4;
        if r[5] > 7 {
            return Err(Error::Rejected("unknown response".into()));
        }
        Ok((p, u16::from_le_bytes([r[6 + 2 * p as usize], r[7 + 2 * p as usize]])))
    }

    fn collect(&self, command: u8, p: u8, size: usize) -> Result<Vec<u8>> {
        let total = size / PIECE;
        for _ in 0..3 {
            // Pieces of one before would get mixed in.
            drain(&self.io)?;
            self.io.write(&self.frame(command, &[p, PIECE as u8]))?;
            let mut parts = vec![None; total];
            while parts.iter().any(Option::is_none) {
                let Some(r) = self.next(command, 500)? else { break };
                if r[3] as usize != total {
                    return Err(Error::Rejected("unknown response".into()));
                }
                if r[5] == p && (r[4] as usize) < total {
                    parts[r[4] as usize] = Some(r[6..6 + PIECE].to_vec());
                } else {
                    break;
                }
            }
            if let Some(all) = parts.into_iter().collect::<Option<Vec<_>>>() {
                return Ok(all.concat());
            }
        }
        Err(Error::Offline)
    }

    /// The profile, and its lights after it.
    fn block(&self, p: u8) -> Result<Vec<u8>> {
        let mut b = self.collect(READ, p, BLOCK)?;
        // The curves are where they are since version 3.1.
        if b[1] != 3 || b[0] == 0 {
            return Err(Error::Rejected("unknown response".into()));
        }
        if self.model.apex {
            b.extend(self.collect(READ_LIGHT, p, LIGHT)?);
        }
        Ok(b)
    }

    /// Only the pieces that change.
    fn send(&self, p: u8, old: &[u8], new: &[u8]) -> Result<()> {
        for (command, from, to) in [(READ + 1, 0, BLOCK), (READ_LIGHT + 1, BLOCK, new.len())] {
            let (old, new) = (&old[from..to], &new[from..to]);
            let changed: Vec<usize> = (0..new.len() / PIECE).filter(|i| old[i * PIECE..][..PIECE] != new[i * PIECE..][..PIECE]).collect();
            for run in changed.chunk_by(|a, b| a + 1 == *b) {
                self.ask(command, &[p, run[0] as u8, run.len() as u8, PIECE as u8])?;
                for (i, piece) in run.iter().enumerate() {
                    self.ask(command + 1, &[&[i as u8], &new[piece * PIECE..][..PIECE]].concat())?;
                }
            }
        }
        Ok(())
    }

    /// Reading or saving a profile leaves the triggers without their feel until they are told again.
    fn feels(&self, b: &[u8]) -> Result<()> {
        if !self.model.apex {
            return Ok(());
        }
        for side in 0..2 {
            let f = &b[FEELS + 20 * side..][..20];
            let who = side as u8 + 1;
            let mut out = vec![self.model.report, 0x5a, 0xa5];
            match f[0] {
                FOLLOWS => out.extend([FEEL_GRIP, 11, who, 2, f[2], f[3], f[4], 1, 1, f[7]]),
                m @ 1..FOLLOWS => out.extend([FEEL, 10, 0, who, m, f[10], f[11], f[12], f[13], f[14]]),
                _ => out.extend([FEEL, 10, 0, who, 0]),
            }
            out.resize(32, 0);
            self.io.write(&out)?;
            // Two together sometimes get lost.
            self.io.pause(100);
        }
        Ok(())
    }

    fn change(&self, f: impl FnOnce(&mut [u8]) -> Result<()>) -> Result<()> {
        self.info()?;
        let (p, version) = self.slot()?;
        let old = self.block(p)?;
        let mut new = old.clone();
        let done = f(&mut new);
        if done.is_err() || new == old {
            self.feels(&old)?;
            return done;
        }
        let sent = self.send(p, &old, &new).and_then(|_| self.block(p));
        if !sent.as_ref().is_ok_and(|b| *b == new) {
            // What is there is not saved yet: it goes back to how it was.
            self.block(p).and_then(|now| self.send(p, &now, &old))?;
            self.feels(&old)?;
            return sent.and(Err(Error::Rejected("it did not save the change".into())));
        }
        // Any other number than the one it had, and not the one of a profile that was never saved.
        let next = if version >= 0xfffe { 1 } else { version + 1 };
        let saved = self.ask(SAVE, &next.to_le_bytes());
        if self.slot()? != (p, next) {
            // What it has now would be saved with the next change.
            self.block(p).and_then(|now| self.send(p, &now, &old))?;
            self.feels(&old)?;
            return saved.and(Err(Error::Rejected("it did not save the change".into())));
        }
        self.feels(&new)
    }

    fn rows(&self) -> &'static [&'static [(u8, &'static str)]] {
        if self.model.apex { &ROWS } else { &VADER }
    }

    fn assignments(&self, b: &[u8]) -> Setting {
        let mut actions = vec![action("Special", "Default", 0)];
        // The other ones are not buttons for a game.
        actions.extend(self.rows().iter().copied().flatten().filter(|b| b.0 <= 16).map(|b| action("Buttons", b.1, PAD | b.0 as u32)));
        let offered = actions.clone();
        let now = |id: u8| Some(function(id - 1, &b[KEYS + 3 * (id as usize - 1)..])).filter(|c| mice::offered(&offered, "none", &mice::text(*c)));
        assignments(self.rows(), actions, "none", now)
    }

    fn gyro_buttons(&self) -> impl Iterator<Item = (&'static str, u8)> {
        [("None", NONE)].into_iter().chain(self.rows().iter().copied().flatten().map(|b| (b.1, b.0 - 1)))
    }
}

fn options(of: impl IntoIterator<Item = (&'static str, u8)>) -> Vec<Opt> {
    of.into_iter().map(|(l, v)| opt(v, l)).collect()
}

impl<P: Port> Driver for Pad<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.model.pid)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        CATEGORY
    }
    fn stored(&self, _: &str) -> bool {
        true
    }
    fn fit(&self, id: &str, v: &Value) -> Value {
        if id == BUTTONS { itself(v) } else { v.clone() }
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }
    fn per_profile(&self, id: &str) -> bool {
        !matches!(id, "battery" | "sleep" | "profile_buttons")
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let battery = self.info()?;
        let extra = self.ask(OPTIONS, &[])?;
        let (p, _) = self.slot()?;
        let b = self.block(p)?;
        self.feels(&b)?;
        let numbers = (1..=4).map(|n| opt(n, n.to_string())).collect();
        let mut out = vec![Setting { help: mice::OF_PROFILE, ..setting(PROFILE, mice::PROFILE, "Active profile", Kind::Choice { options: numbers }, json!(p + 1)) }];
        // It counts up to five.
        let level = match battery & 15 {
            n @ 0..=5 => format!("{} %{}", 20 * n, if battery >> 4 == 1 { ", charging" } else { "" }),
            _ => "Charging".into(),
        };
        out.push(setting("battery", "Information", "Battery", Kind::Info, json!(level)));
        if extra[5] & 1 != 0 {
            out.push(setting("profile_buttons", mice::PROFILE, "Change the profile with the buttons of the controller", Kind::Toggle, json!(extra[6] & 1 != 0)));
        }
        let sleeps = SLEEPS.iter().map(|m| opt(*m, if *m == 0 { "Never".into() } else { format!("{m} min") })).collect();
        out.push(choice("sleep", "Power", "Sleep when idle after", sleeps, Some(extra[9])));
        out.push(self.assignments(&b));
        for i in 0..2 {
            let (center, edge) = (signed(b[STICKS + 7 * i + 1]), signed(b[CURVES + 12 * i + 11]));
            let (ids, labels, group) = ZONES[i];
            let of = [center.max(0), 100 - edge.max(0), (-center).max(0)];
            out.extend((0..3).map(|n| percent(ids[n], group, labels[n], json!(of[n].clamp(0, 100)))));
            out.push(setting(ROUND[i].0, group, ROUND[i].1, Kind::Toggle, json!(b[CURVES + 12 * i + 10] == 1)));
            if self.model.apex {
                let modes = options(FEEL_MODES.iter().zip(0..).map(|(m, n)| (m.0, n)));
                out.push(choice(FEEL_IDS[i].0, "Triggers", FEEL_IDS[i].1, modes, feel(&b[FEELS + 20 * i..])));
            } else {
                let (ids, labels, group) = ZONES[2 + i];
                let t = &b[TRIGGERS + 7 * i..];
                out.extend([1, 6].iter().enumerate().map(|(n, at)| setting(ids[n], group, labels[n], Kind::Range { min: 0.0, max: 255.0, step: 1.0, unit: "" }, json!(t[*at]))));
            }
            out.push(percent(MOTORS[i].0, "Vibration", MOTORS[i].1, json!(b[GRIPS + 4 + 4 * i].min(100))));
        }
        let g = &b[GYRO..];
        out.push(choice("gyro_output", "Gyroscope", "What it moves", options(GYRO_AS), Some(g[0])));
        out.push(choice("gyro", "Gyroscope", "When it works", options(GYRO_WHEN), Some(g[2])));
        out.push(choice("gyro_button", "Gyroscope", "Button that turns it on", options(self.gyro_buttons()), Some(g[1])));
        out.push(percent("gyro_sensitivity", "Gyroscope", "Sensitivity", json!(g[4].max(g[5]).min(100))));
        // Another version or another number of lights.
        if let Some(l) = b.get(BLOCK..).filter(|l| l.len() == LIGHT && l[..2] == [0, 3] && l[7] as usize == LEDS) {
            out.push(setting("effect", "Lighting", "Effect", Kind::Effect { options: EFFECTS.to_vec(), keys: vec![] }, light(l).unwrap_or(Value::Null)));
            out.push(setting("brightness", "Lighting", "Brightness", Kind::Range { min: 1.0, max: 100.0, step: 1.0, unit: "%" }, json!(l[6].clamp(1, 100))));
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if id == PROFILE {
            let n = chosen(v, 1..=4)? - 1;
            self.info()?;
            self.ask(ACTIVATE, &[n])?;
            return if self.slot()?.0 == n { Ok(()) } else { Err(Error::Rejected("it did not save the change".into())) };
        }
        if id == "sleep" || id == "profile_buttons" {
            let (command, data) = if id == "sleep" { (SET_SLEEP, vec![chosen(v, SLEEPS)?]) } else { (SET_OPTION, vec![1, toggle(v)? as u8]) };
            self.info()?;
            self.ask(command, &data)?;
            let now = self.ask(OPTIONS, &[])?;
            let done = if id == "sleep" { now[9] == data[0] } else { now[6] & 1 == data[1] };
            return if done { Ok(()) } else { Err(Error::Rejected("it did not save the change".into())) };
        }
        if let Some((zone, n)) = zone(id).filter(|(z, n)| *z < 2 || !self.model.apex && *n < 2) {
            let new = number(v, 0.0, if zone < 2 { 100.0 } else { 255.0 })?.round() as i16;
            return self.change(|b| {
                if zone > 1 {
                    let t = &mut b[TRIGGERS + 7 * (zone - 2)..][..7];
                    t[[1, 6][n]] = new as u8;
                    return if t[1] < t[6] { Ok(()) } else { invalid("the start must be below the end") };
                }
                let (main, extra) = b.split_at_mut(CURVES);
                let (main, extra) = (&mut main[STICKS + 7 * zone..][..7], &mut extra[12 * zone..][..12]);
                let (center, edge) = (signed(main[1]), signed(extra[11]));
                let (center, edge) = match n {
                    0 if center < 0 && new > 0 => return invalid("a stick has a dead zone or a least output, not both"),
                    2 if center > 0 && new > 0 => return invalid("a stick has a dead zone or a least output, not both"),
                    0 if center >= 0 => (new, edge),
                    2 if center <= 0 => (-new, edge),
                    1 if edge < 0 => return invalid(OTHERS),
                    1 => (center, 100 - new),
                    _ => return Ok(()),
                };
                if center.max(0) + edge.max(0) >= 100 {
                    return invalid("the start must be below the end");
                }
                main[1] = unsigned(center);
                extra[11] = unsigned(edge);
                curve(main, extra);
                Ok(())
            });
        }
        if let Some(i) = ROUND.iter().position(|r| r.0 == id) {
            let on = toggle(v)?;
            return self.change(|b| {
                b[CURVES + 12 * i + 10] = on as u8;
                Ok(())
            });
        }
        if let Some(i) = MOTORS.iter().position(|m| m.0 == id) {
            let new = number(v, 0.0, 100.0)?.round() as u8;
            return self.change(|b| {
                b[GRIPS + 4 + 4 * i] = new;
                Ok(())
            });
        }
        if let Some(i) = FEEL_IDS.iter().position(|f| f.0 == id).filter(|_| self.model.apex) {
            let new = chosen(v, 0..6)?;
            return self.change(|b| {
                let f = &mut b[FEELS + 20 * i..][..20];
                if feel(f).is_none() {
                    return invalid(OTHERS);
                }
                f[0] = new;
                f[1] = 0;
                if new == FOLLOWS {
                    f[1..9].copy_from_slice(&FEEL_BIND);
                }
                f[10..15].copy_from_slice(&FEEL_MODES[new as usize].1);
                Ok(())
            });
        }
        match id {
            BUTTONS => {
                let v = v.clone();
                self.change(|b| {
                    for (_, i, code) in mice::changes(&self.assignments(b), &v)? {
                        let r = &mut b[KEYS + 3 * i..][..3];
                        // Repeating, which is what the other two say, needs to know which one.
                        r[0] = match code as u8 {
                            0 if r[2] > 0 => i as u8,
                            0 => NONE,
                            n => n - 1,
                        };
                    }
                    Ok(())
                })
            }
            "gyro_output" => {
                let new = chosen(v, GYRO_AS.map(|o| o.1))?;
                self.change(|b| {
                    b[GYRO] = new;
                    if new > 0 {
                        b[GYRO + 6] = (new == 1) as u8;
                    }
                    Ok(())
                })
            }
            "gyro" => {
                let new = chosen(v, GYRO_WHEN.map(|o| o.1))?;
                self.change(|b| {
                    // There, the second button counts, and the zero it comes with is a button.
                    if new == 1 && b[GYRO + 2] != 1 && b[GYRO + 7] == 0 {
                        b[GYRO + 7] = NONE;
                    }
                    b[GYRO + 2] = new;
                    Ok(())
                })
            }
            "gyro_button" => {
                let new = chosen(v, self.gyro_buttons().map(|b| b.1))?;
                self.change(|b| {
                    b[GYRO + 1] = new;
                    Ok(())
                })
            }
            "gyro_sensitivity" => {
                let new = number(v, 0.0, 100.0)?.round() as u8;
                self.change(|b| {
                    if b[GYRO + 4].max(b[GYRO + 5]) != new {
                        b[GYRO + 4..GYRO + 6].fill(new);
                    }
                    Ok(())
                })
            }
            "effect" | "brightness" if self.model.apex => {
                let level = if id == "brightness" { Some(number(v, 1.0, 100.0)?.round() as u8) } else { None };
                let (effect, colors) = if level.is_none() { look(&EFFECTS, v)? } else { ("", vec![]) };
                let period = pace(v, PERIODS)?;
                self.change(|b| {
                    let l = &mut b[BLOCK..];
                    if l[..2] != [0, 3] || l[7] as usize != LEDS {
                        return Err(Error::Rejected("unknown response".into()));
                    }
                    if let Some(level) = level {
                        l[6] = level;
                        return Ok(());
                    }
                    if light(l).is_none() {
                        return invalid("those lights come from another program and could not be restored");
                    }
                    let i = EFFECTS.iter().position(|e| e.value == effect).unwrap_or(0);
                    let last = match effect {
                        "breathing" => 1,
                        "wave" => 12,
                        _ => 0,
                    };
                    l[2..6].copy_from_slice(&[0, 0, last, if EFFECTS[i].speed { period } else { 1 }]);
                    l[8] = EFFECT_CODES[i];
                    l[20..].copy_from_slice(&frames(effect, colors.first().copied().unwrap_or_default()));
                    Ok(())
                })
            }
            _ => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::{BTreeMap, VecDeque}};

    /// The profile an Apex 5 comes with, from the source, and its lights off.
    const START: &str = "01034d200428a00000ff0000";
    fn factory() -> Vec<u8> {
        let mut b = vec![0xff; BLOCK + LIGHT];
        for (i, s) in START.as_bytes().chunks(2).enumerate() {
            b[i] = u8::from_str_radix(std::str::from_utf8(s).unwrap(), 16).unwrap();
        }
        for i in 0..32 {
            b[KEYS + 3 * i..][..3].copy_from_slice(&[255, 0, 0]);
        }
        for i in 0..2 {
            b[STICKS + 7 * i..][..7].copy_from_slice(&[0, 0, 63, 63, 127, 127, 127]);
            b[TRIGGERS + 7 * i..][..7].copy_from_slice(&[0, 0, 0, 0, 255, 255, 255]);
            b[FEELS + 20 * i..][..20].copy_from_slice(&[0, 0, 10, 10, 100, 1, 255, 70, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            b[CURVES + 12 * i..][..12].copy_from_slice(&[0, 50, 62, 75, 87, 100, 112, 125, 137, 150, 0, 0]);
        }
        b[GYRO..GYRO + 8].copy_from_slice(&[0, 12, 0, 4, 25, 20, 0, 0]);
        b[GRIPS..GRIPS + 9].copy_from_slice(&[0, 0, 60, 255, 50, 0, 80, 255, 50]);
        b[BLOCK..].fill(0);
        b[BLOCK..BLOCK + 20].copy_from_slice(&[0, 3, 0, 0, 0, 1, 0x32, 12, 6, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255]);
        b
    }

    struct State {
        kind: u8,
        report: u8,
        slot: u8,
        versions: [u16; 4],
        blocks: BTreeMap<u8, Vec<u8>>,
        run: (usize, usize),
        options: [u8; 13],
        out: VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
        /// The pieces that it says it has, and does not.
        deaf: bool,
        asleep: bool,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), &d[..3]), (if s.report == 0 { 33 } else { 32 }, &[s.report, 0x5a, 0xa5][..]));
            if s.asleep {
                return Ok(());
            }
            let (command, len) = (d[3], d[4] as usize);
            if matches!(command, FEEL | FEEL_GRIP) {
                s.sent.push(d[3..15].to_vec());
                return Ok(());
            }
            assert_eq!(d[3 + len], d[3..3 + len].iter().fold(0, |n: u8, b| n.wrapping_add(*b)));
            let a = &d[5..3 + len];
            s.out.push_back([&[0x5a, 0xa5, STATE][..], &[0; 28]].concat());
            let mut reply = |body: &[u8]| {
                let mut r = [&[0x5a, 0xa5, command], body].concat();
                r.resize(32, 0);
                s.out.push_back(r);
            };
            match command {
                // A real one, with its address blank: 4 out of 5 and charging.
                INFO => reply(&[1, 0, s.kind, 2, 0, 0, 0, 0, 0x14, 0x45, 1, 0, 0x70, 0x45]),
                OPTIONS => reply(&{ s.options }[3..]),
                SLOTS => {
                    let v: Vec<u8> = s.versions.iter().flat_map(|v| v.to_le_bytes()).collect();
                    reply(&[&[13, 0, s.slot][..], &v].concat());
                }
                READ | READ_LIGHT => {
                    let (from, size) = if command == READ { (0, BLOCK) } else { (BLOCK, LIGHT) };
                    s.slot = a[0];
                    // They can come in any order.
                    for i in (0..size / PIECE).rev() {
                        reply(&[&[(size / PIECE) as u8, i as u8, a[0]], &s.blocks[&a[0]][from + i * PIECE..][..PIECE]].concat());
                    }
                }
                _ => {
                    s.sent.push(d[3..3 + len].to_vec());
                    match command {
                        ACTIVATE => s.slot = a[0],
                        SET_OPTION => s.options[6] = a[1],
                        SET_SLEEP => s.options[9] = a[0],
                        0xa4 | 0xa8 => s.run = (if command == 0xa4 { 0 } else { BLOCK } + a[1] as usize * PIECE, a[0] as usize),
                        0xa5 | 0xa9 if !s.deaf => {
                            let at = s.run.0 + a[0] as usize * PIECE;
                            s.blocks.get_mut(&(s.run.1 as u8)).unwrap()[at..at + PIECE].copy_from_slice(&a[1..]);
                        }
                        SAVE => {
                            s.versions[s.slot as usize] = u16::from_le_bytes([a[0], a[1]]);
                            s.blocks.get_mut(&s.slot).unwrap()[225..227].copy_from_slice(a);
                        }
                        0xa5 | 0xa9 => {}
                        _ => unreachable!(),
                    }
                    reply(&[1, 0]);
                }
            }
            Ok(())
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            Ok(self.0.borrow_mut().out.pop_front().map_or(0, |r| {
                b[..r.len()].copy_from_slice(&r);
                r.len()
            }))
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn fake(kind: u8, report: u8) -> Fake {
        let blocks = (0..4).map(|i| (i, factory())).collect();
        let options = [0, 0, 0, 11, 0, 0b1111_0011, 0b0011_0001, 3, 2, 5, 1, 2, 17];
        Fake(RefCell::new(State { kind, report, slot: 0, versions: [0xffff; 4], blocks, run: (0, 0), options, out: VecDeque::new(), sent: vec![], deaf: false, asleep: false }))
    }

    #[test]
    fn on_a_bad_day() {
        fn memory(f: &Fake) -> Vec<u8> {
            let s = f.0.borrow();
            // Without the number of times it was saved.
            let blocks = s.blocks.values().flat_map(|b| b.iter().enumerate().map(|(i, b)| if (225..227).contains(&i) { 0 } else { *b }));
            blocks.chain(s.options).collect()
        }
        fn poke(f: &Fake, at: usize, b: u8) {
            let s = &mut *f.0.borrow_mut();
            let size = BLOCK + LIGHT;
            match s.blocks.get_mut(&((at / size) as u8)) {
                Some(p) => p[at % size] = b,
                None => s.options[at - 4 * size] = b,
            }
        }
        for (m, kind, report) in [(0, 136, 3), (1, 130, 0)] {
            let make = || fake(kind, report);
            crate::fuzz::contract(&mut Pad { io: &make(), model: &MODELS[m] }, &[]);
            // These two take several orders, and it only keeps them for good with the last one.
            crate::fuzz::ordeal(make, |io| Box::new(Pad { io, model: &MODELS[m] }), memory, &["~effect", "~gyro"]);
            // The lights are changed whole, and what the gyroscope moves takes two bytes.
            crate::fuzz::strangers(make, |f| Box::new(Pad { io: f, model: &MODELS[m] }), memory, poke, |at| at >= 4 * (BLOCK + LIGHT) || (225..227).contains(&(at % (BLOCK + LIGHT))) || at % (BLOCK + LIGHT) >= BLOCK || at % (BLOCK + LIGHT) == GYRO + 6);
            crate::fuzz::erased(make, |f| Box::new(Pad { io: f, model: &MODELS[m] }), |f| f.0.borrow().blocks.values().flatten().copied().collect(), |f, b| f.0.borrow_mut().blocks.values_mut().for_each(|p| p.fill(b)), &["profile", "sleep", "rate"]);
        }
    }

    fn all(d: &mut dyn Driver) -> BTreeMap<&'static str, Value> {
        d.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect()
    }

    fn sent(f: &Fake, d: &mut dyn Driver, id: &str, v: Value) -> Vec<Vec<u8>> {
        f.0.borrow_mut().sent.clear();
        d.write(id, &v).unwrap();
        std::mem::take(&mut f.0.borrow_mut().sent)
    }

    #[test]
    fn apex_5() {
        let f = fake(136, 3);
        let d = &mut Pad { io: &f, model: &MODELS[0] };
        let now = all(d);
        for (id, v) in [
            (PROFILE, json!(1)), ("battery", json!("80 %, charging")), ("profile_buttons", json!(true)), ("sleep", json!(5)), ("stick_left_start", json!(0)), ("stick_left_end", json!(100)), ("stick_left_least", json!(0)),
            ("stick_left_round", json!(false)), ("trigger_left_feel", json!(0)), ("vibration_right", json!(50)), ("gyro_output", json!(0)), ("gyro", json!(0)), ("gyro_button", json!(12)), ("gyro_sensitivity", json!(25)),
            ("effect", json!({ "effect": "off" })), ("brightness", json!(50)),
        ] {
            assert_eq!(now[id], v, "{id}");
        }
        // M1 does what RB does, which in the source is 0B 00 00 in 67, and both triggers go back to normal.
        let r = sent(&f, d, BUTTONS, json!({ "19": { "n": "0001000c" } }));
        assert_eq!((&r[0][..], &r[1][..3], r[1][3 + 7]), (&[0xa4, 6, 0, 3, 1, 20][..], &[0xa5, 23, 0][..], 11));
        assert_eq!(r[2..], [vec![0xa6, 4, 1, 0], vec![0x51, 10, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0], vec![0x51, 10, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]]);
        assert_eq!(f.0.borrow().blocks[&0][67..70], [11, 0, 0]);
        assert_eq!(all(d)[BUTTONS]["19"]["n"], "0001000c");
        assert_eq!(sent(&f, d, PROFILE, json!(3)), [[0xa2, 3, 2]]);
        assert_eq!(sent(&f, d, "sleep", json!(60)), [[0x17, 3, 60]]);
        assert_eq!(sent(&f, d, "profile_buttons", json!(false)), [[0x13, 4, 1, 0]]);
        // Vibrates with its grip, in the memory and right away.
        let r = sent(&f, d, "trigger_right_feel", json!(5));
        assert_eq!(f.0.borrow().blocks[&2][205..220], [5, 2, 10, 50, 1, 1, 1, 128, 0, 0, 1, 128, 1, 90, 0]);
        assert_eq!(r.last().unwrap(), &[0x52, 11, 2, 2, 10, 50, 1, 1, 1, 128, 0, 0]);
        let r = sent(&f, d, "trigger_left_feel", json!(1));
        assert_eq!(r[r.len() - 2], [0x51, 10, 0, 1, 1, 10, 30, 0, 0, 0, 0, 0]);
        d.write("gyro", &json!(1)).unwrap();
        d.write("gyro_output", &json!(2)).unwrap();
        d.write("gyro_sensitivity", &json!(60)).unwrap();
        assert_eq!(f.0.borrow().blocks[&2][GYRO..GYRO + 8], [2, 12, 1, 4, 60, 60, 0, 255]);
        for v in [json!({ "effect": "static", "colors": ["#010203"] }), json!({ "effect": "breathing", "colors": ["#010203"], "speed": 3 }), json!({ "effect": "wave", "speed": 1 }), json!({ "effect": "default", "speed": 2 }), json!({ "effect": "off" })] {
            let r = sent(&f, d, "effect", v.clone());
            assert_eq!((&r[0][..3], &all(d)["effect"]), (&[0xa8, 6, 2][..], &v));
        }
        assert_eq!(f.0.borrow().blocks[&0][BLOCK + 8], 6, "the other profiles stay as they are");
        assert_eq!([rainbow(0, 0), rainbow(0, 7), rainbow(5, 2), rainbow(9, 11)], [[0, 128, 128], [0, 0, 255], [255, 0, 0], [159, 0, 96]]);
    }

    /// The points of the source for its own curves, and that a dead zone starts below zero.
    #[test]
    fn curves() {
        let at = |main: [u8; 7], edge: u8| {
            let (mut m, mut e) = (main, [0; 12]);
            e[11] = edge;
            curve(&mut m, &mut e);
            (m[0], e)
        };
        assert_eq!(at([0, 0, 63, 63, 127, 127, 127], 0), (0, [0, 50, 63, 75, 88, 100, 113, 125, 138, 150, 0, 0]));
        assert_eq!((at([0, 0, 64, 96, 127, 127, 127], 0).1[5], at([0, 0, 64, 32, 127, 127, 127], 0).1[5]), (126, 75));
        let (kind, e) = at([0, 20, 63, 63, 127, 127, 127], 0);
        assert!(kind == 3 && e[1] < 50 && e[9] == 150);
        assert_eq!(at([0, unsigned(-25), 63, 63, 127, 127, 127], 0).1[1], 75);
        for (b, v) in [(0, 0), (100, 100), (137, -10), (227, -100), (246, -10)] {
            assert_eq!(signed(b), v);
        }
    }

    #[test]
    fn vader_5_pro() {
        let f = fake(130, 0);
        let d = &mut Pad { io: &f, model: &MODELS[1] };
        let now = all(d);
        assert!(["effect", "brightness", "trigger_left_feel"].iter().all(|id| !now.contains_key(id)) && now[BUTTONS]["17"]["n"] == "00000000");
        assert_eq!((&now["trigger_left_start"], &now["trigger_right_end"]), (&json!(0), &json!(255)));
        let r = sent(&f, d, "trigger_right_end", json!(200));
        assert_eq!((&r[0][..], r[1][3 + 16], r.len()), (&[0xa4, 6, 0, 6, 1, 20][..], 200, 3));
        d.write("stick_right_start", &json!(20)).unwrap();
        d.write("stick_right_end", &json!(90)).unwrap();
        let now = all(d);
        assert_eq!((&now["stick_right_start"], &now["stick_right_end"], f.0.borrow().blocks[&0][117], f.0.borrow().blocks[&0][813]), (&json!(20), &json!(90), 20, 10));
        // The one that repeats keeps doing it.
        f.0.borrow_mut().blocks.get_mut(&0).unwrap()[KEYS + 12..KEYS + 15].copy_from_slice(&[5, 1, 12]);
        d.write(BUTTONS, &json!({ "5": { "n": "00000000" } })).unwrap();
        assert_eq!(f.0.borrow().blocks[&0][KEYS + 12..KEYS + 15], [4, 1, 12]);
    }

    #[test]
    fn what_it_refuses() {
        let f = fake(128, 3);
        let d = &mut Pad { io: &f, model: &MODELS[0] };
        f.0.borrow_mut().blocks.get_mut(&0).unwrap()[STICKS + 1] = 20;
        f.0.borrow_mut().blocks.get_mut(&0).unwrap()[STICKS + 8] = 137;
        f.0.borrow_mut().blocks.get_mut(&0).unwrap()[KEYS] = MACRO;
        f.0.borrow_mut().blocks.get_mut(&0).unwrap()[FEELS] = 9;
        let now = all(d);
        assert_eq!((&now["stick_right_least"], &now[BUTTONS]["1"], &now["trigger_left_feel"]), (&json!(10), &json!({}), &json!(null)));
        for (id, v) in [
            (PROFILE, json!(0)), ("sleep", json!(2)), ("profile_buttons", json!(1)), ("stick_left_end", json!(20)), ("stick_left_least", json!(5)), ("stick_right_start", json!(5)), ("trigger_left_start", json!(5)), ("trigger_left_feel", json!(1)),
            ("trigger_right_feel", json!(6)), ("vibration_left", json!(101)), ("gyro", json!(2)), ("gyro_output", json!(3)), ("gyro_button", json!(16)), ("effect", json!({ "effect": "static" })), ("brightness", json!(0)), ("other", json!(1)),
            (BUTTONS, json!({ "1": { "n": "00010005" } })), (BUTTONS, json!({ "2": { "n": "00010013" } })),
        ] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert!(f.0.borrow().sent.iter().all(|s| s[0] == FEEL));
        // It says yes and does not do it: nothing is saved.
        f.0.borrow_mut().deaf = true;
        assert_eq!(d.write("vibration_left", &json!(10)), Err(Error::Rejected("it did not save the change".into())));
        assert_eq!(f.0.borrow().versions, [0xffff; 4]);
        // The same receiver with another controller, and with none.
        f.0.borrow_mut().kind = 149;
        assert!(matches!(d.read(), Err(Error::Rejected(_))) && matches!(d.write("sleep", &json!(5)), Err(Error::Rejected(_))));
        f.0.borrow_mut().asleep = true;
        assert_eq!(d.read().unwrap_err(), Error::Offline);
    }
}
