// SPDX-FileCopyrightText: 2026 Aka Duy
// SPDX-FileCopyrightText: 2026 Beast Hub contributors
// SPDX-FileCopyrightText: 2026 joaquimoiio
// SPDX-FileCopyrightText: 2026 The Hubless contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! WLmouse, and the Lamzu mice configured with Aurora.

use super::{compx::battery, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// The sensor says what it supports. With the maximum rate of the connection.
    Lamzu(u16),
    /// Maximum DPI, whether it lifts off at 0.7 mm, and maximum rate.
    Wlmouse(u16, bool, u16),
    /// Receiver to be asked which mouse it has, with its maximum rate.
    WlReceiver(u16),
}
use Variant::*;

struct Body {
    max: u16,
    step: u16,
    lifts: &'static [(u8, &'static str)],
    hz: Vec<u16>,
    stages: u8,
}

const LIFTS: [(u8, &str); 5] = [(0x87, "0.7 mm"), (1, "1 mm"), (0x13, "1.3 mm"), (0x15, "1.5 mm"), (0x17, "1.7 mm")];
const LOW: [(u8, &str); 3] = [(0x87, "0.7 mm"), (1, "1 mm"), (2, "2 mm")];
const RATES: [(u16, u8); 7] = [(125, 8), (250, 4), (500, 2), (1000, 1), (2000, 0x20), (4000, 0x40), (8000, 0x80)];

/// Who answers: the radio of the receiver, or the mouse.
const RADIO: u8 = 1;
const MOUSE: u8 = 2;

/// Class and command to write; the one to read has the high bit set.
type Cmd = (u8, u8);
const FIRMWARE: Cmd = (0, 1);
const LEVEL: Cmd = (0, 3);
const PROFILE_NOW: Cmd = (0, 5);
const SLEEP: Cmd = (0, 7);
const DEBOUNCE: Cmd = (0, 8);
const PAIRED: Cmd = (0, 0x0b);
const HOP: Cmd = (0, 0x19);
const FAST: Cmd = (0, 0x1a);
const RATE: Cmd = (1, 0);
const TABLE: Cmd = (1, 1);
const ACTIVE: Cmd = (1, 2);
const LOD: Cmd = (1, 8);
const HIGH_SPEED: Cmd = (1, 0x0b);
const SENSOR: Cmd = (1, 0x0f);
const TURBO: Cmd = (1, 0x13);
const ANGLE: Cmd = (1, 0x14);
const LIGHT_NOW: Cmd = (2, 0);
const STAGE_COLORS: Cmd = (2, 1);
const LIGHT_LEVEL: Cmd = (2, 2);
const BUTTON: Cmd = (3, 0);

const TOGGLES: [(&str, &str, &str, Cmd); 5] = [
    ("angle_snap", "Angle snapping", "", (1, 4)),
    ("motion_sync", "Motion Sync", "", (1, 9)),
    ("ripple", "Ripple control", "", (1, 0x0a)),
    ("high_speed", "High-speed mode", "", HIGH_SPEED),
    ("turbo", "Turbo mode", "The sensor takes 20,000 readings per second. It turns on high-speed mode too.", TURBO),
];

const SLOTS: [&str; 6] = ["Left", "Right", "Wheel", "Back", "Forward", "DPI button"];
const NUMBERS: [u8; 6] = [1, 2, 3, 4, 5, 0x14];
const LEFT_CLICK: u32 = 0x0001_0100;
const COMBO: &str = "0004";
/// Marks a button whose function cannot be described.
const OTHER: u32 = 0xff00_0000;
/// Kind and its data.
const ACTIONS: [Act; 20] = [
    (LEFT_CLICK, "Left click"), (0x0001_0200, "Right click"), (0x0001_0300, "Middle click"), (0x0001_0400, "Back"), (0x0001_0500, "Forward"), (0x0001_1000, "Scroll up"), (0x0001_1100, "Scroll down"),
    (0x0007_0600, "Cycle DPI"), (0x0007_0100, "DPI up"), (0x0007_0200, "DPI down"), (0x000d_0300, "Cycle polling rate"), (0x0005_00cd, "Play/pause"), (0x0005_00b5, "Next track"), (0x0005_00b6, "Previous track"),
    (0x0005_00b7, "Stop"), (0x0005_00e2, "Mute"), (0x0005_00e9, "Volume up"), (0x0005_00ea, "Volume down"), (0x0005_0192, "Calculator"), (0, "Disabled"),
];

/// Data bytes of each kind of function.
fn size(kind: u8) -> usize {
    match kind {
        0 => 0,
        4 | 5 => 2,
        _ => 1,
    }
}

/// These settings belong to the receiver.
pub(super) fn common(id: &str) -> bool {
    matches!(id, "light" | "brightness")
}

/// Sends and waits for the answer to that command, which repeats the first `echo` bytes. Returns its data.
fn call(d: &Dev, to: u8, len: u8, (class, cmd): Cmd, data: &[u8], echo: usize) -> Result<Vec<u8>> {
    let b = [&[0, 0, 0, to, len, class, cmd], data].concat();
    let reads = cmd & 0x80 != 0;
    for i in 0..100 {
        // A lost request can be read again; a change is not sent twice.
        if i == 0 || reads && i % 25 == 0 {
            d.set(&b, 65)?;
        }
        d.port().pause(if i == 0 { 40 } else { 15 });
        let r = d.get(0, 65, 40)?;
        let ours = r[3] == to && r[5..7] == b[5..7] && r[7..7 + echo] == data[..echo];
        match r[1] {
            0xa1 if ours => return Ok(r[7..].to_vec()),
            // The receiver confirms some changes with an empty header.
            0xa1 if !reads && r[3..7] == [0; 4] => return Ok(vec![]),
            0xa2 if ours => return rejected("the mouse rejected the command"),
            _ => {}
        }
    }
    Err(Error::Offline)
}

fn get(d: &Dev, len: u8, (class, cmd): Cmd, data: &[u8], echo: usize) -> Result<Vec<u8>> {
    call(d, MOUSE, len, (class, cmd | 0x80), data, echo)
}

fn put(d: &Dev, len: u8, cmd: Cmd, data: &[u8]) -> Result<()> {
    call(d, MOUSE, len, cmd, data, 1)?;
    d.port().pause(100);
    Ok(())
}

/// Not every mouse has every setting.
fn maybe<T>(r: Result<T>) -> Result<Option<T>> {
    match r {
        Err(Error::Rejected(_)) => Ok(None),
        r => r.map(Some),
    }
}

fn value(d: &Dev, cmd: Cmd, p: u8) -> Result<Option<u8>> {
    maybe(get(d, 2, cmd, &[p], 1).map(|r| r[1]))
}

fn be(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

const WL: u16 = 0x36a7;

fn body(d: &Dev, v: Variant) -> Result<Body> {
    let up_to = |from: u16, hz: u16| RATES.iter().map(|r| r.0).filter(|r| (from..=hz).contains(r)).collect();
    let wl = |max, low, hz| Body { max, step: 50, lifts: if low { &LOW } else { &LOW[1..] }, hz: up_to(125, hz), stages: 6 };
    Ok(match v {
        Wlmouse(max, low, hz) => wl(max, low, hz),
        WlReceiver(hz) => {
            let r = maybe(call(d, RADIO, 6, (PAIRED.0, PAIRED.1 | 0x80), &[2], 0))?;
            // Some give the maker and the mouse in the other order.
            let pid = r.map(|r| if be(&r, 4) == WL { be(&r, 2) } else { be(&r, 4) });
            let model = pid.and_then(|p| find(WL, p)).map(|m| m.proto);
            if let Some(Proto::Aurora(Wlmouse(max, low, _))) = model { wl(max, low, hz) } else { wl(26000, false, hz) }
        }
        Lamzu(hz) => {
            let thorn = be(&get(d, 16, FIRMWARE, &[], 0)?, 4) == 0x40;
            let sensor = maybe(get(d, 1, SENSOR, &[], 0))?.map_or(0, |r| r[0]);
            let (max, step, lifts): (_, _, &[_]) = match sensor {
                1 => (26000, 50, &LOW[1..]),
                2 => (30000, 50, &LOW),
                4 => (40000, 1, &LIFTS),
                _ => (26000, 50, &LOW),
            };
            let hz = if thorn || hz > 1000 { up_to(500, 8000) } else { up_to(125, hz) };
            Body { max: if thorn { 50000 } else { max }, step, lifts, hz, stages: 5 }
        }
    })
}

fn active(d: &Dev) -> Result<u8> {
    match get(d, 1, PROFILE_NOW, &[], 0)?[0] {
        p @ 1..=3 => Ok(p),
        _ => rejected("unknown profile"),
    }
}

/// Both axes of each stage.
fn table(d: &Dev, p: u8) -> Result<Vec<u8>> {
    let r = get(d, 10, TABLE, &[p, 6], 1)?;
    match r[1] as usize {
        n @ 1..=6 => Ok(r[2..2 + 4 * n].to_vec()),
        _ => rejected("the DPI stages do not have the expected format"),
    }
}

fn put_table(d: &Dev, p: u8, t: &[u8]) -> Result<()> {
    put(d, 26, TABLE, &[&[p, t.len() as u8 / 4], t].concat())
}

fn colors(d: &Dev, p: u8) -> Result<Vec<u8>> {
    get(d, 19, STAGE_COLORS, &[p], 1).map(|r| r[1..19].to_vec())
}

/// `None` in a mouse without that button.
fn codes(d: &Dev, p: u8) -> Result<Vec<Option<u32>>> {
    let one = |b: &u8| {
        let r = maybe(get(d, 15, BUTTON, &[p, *b, 0, 0xff, 10], 2))?;
        Ok(r.map(|r| {
            let (kind, n) = (r[3], r[4] as usize);
            let known = n >= size(kind) && r[5 + size(kind)..5 + n.clamp(size(kind), 10)].iter().all(|x| *x == 0);
            let data = |i: usize| if i < size(kind) { r[5 + i] } else { 0 };
            u32::from_be_bytes([if known { 0 } else { 0xff }, kind, data(0), data(1)])
        }))
    };
    NUMBERS.iter().map(one).collect()
}

const HOPS: [(u8, &str); 3] = [(0, "Off"), (2, "Scroll up"), (3, "Scroll down")];

fn pick(id: &'static str, group: &'static str, label: &str, o: &[(u8, &str)]) -> Setting {
    unread(id, group, label, Kind::Choice { options: o.iter().map(|o| opt(o.0, o.1)).collect() }, "")
}

/// Never, or minutes.
fn idle(seconds: u16) -> Option<u16> {
    match seconds {
        0 | 0xff00 | 0xffff => Some(0),
        s if s % 60 == 0 => Some(s / 60),
        _ => None,
    }
}

fn radio(d: &Dev, len: u8, cmd: Cmd, data: &[u8]) -> Result<Vec<u8>> {
    call(d, RADIO, len, cmd, data, 1)
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let level = get(d, 2, LEVEL, &[], 0)?;
    let m = body(d, v)?;
    let p = active(d)?;
    let mut s = vec![profile(3, p)];
    let now = get(d, 2, RATE, &[p], 1)?[1];
    let hz = RATES.iter().find(|r| r.1 == if now == 0x10 { 1 } else { now }).map_or(0, |r| r.0);
    // A receiver faster than its table says already uses that rate.
    let offered: Vec<_> = m.hz.iter().copied().chain((m.hz.iter().all(|h| *h < hz)).then_some(hz)).collect();
    s.push(known(rate(&offered), hz));
    let t = table(d, p)?;
    let n = t.len() as u8 / 4;
    s.push(with(span("stages", STAGES, "Number of stages", 1, m.stages.max(n) as u16, 1, ""), n));
    s.push(known(nth("dpi_stage", STAGES, "Active stage", n), get(d, 2, ACTIVE, &[p], 1)?[1]));
    let rgb = maybe(colors(d, p))?;
    for i in 0..n as usize {
        s.push(known(stage(i, 50, m.max, m.step), be(&t, 4 * i)));
        if let Some(c) = &rgb {
            s.push(stage_color(i, [c[3 * i], c[3 * i + 1], c[3 * i + 2]]));
        }
    }
    s.push(known(pick("lod", PERFORMANCE, "Lift-off distance", m.lifts), get(d, 3, LOD, &[p], 1)?[1]));
    for (id, label, help, cmd) in TOGGLES {
        if let Some(on @ 0..=1) = value(d, cmd, p)? {
            s.push(with(unread(id, PERFORMANCE, label, Kind::Toggle, help), on == 1));
        }
    }
    if let Some(a) = value(d, ANGLE, p)? {
        let kind = Kind::Range { min: -30.0, max: 30.0, step: 1.0, unit: "°" };
        s.push(known(unread("rotation", PERFORMANCE, "Sensor rotation", kind, "Makes up for holding the mouse at an angle."), a as i8));
    }
    s.push(known(span("debounce", PERFORMANCE, "Debounce time", 0, 15, 1, "ms"), get(d, 2, DEBOUNCE, &[p], 1)?[1]));
    if let Some(r) = maybe(get(d, 3, FAST, &[p], 1))? {
        for (at, id, label) in [(1, "fast_left", "Fast actuation, left click"), (2, "fast_right", "Fast actuation, right click")] {
            s.push(with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), r[at] == 1));
        }
    }
    if let Some(r) = maybe(get(d, 4, HOP, &[p], 1))? {
        s.push(known(pick("bhop", PERFORMANCE, "Bunny hop with the wheel", &HOPS), r[1]));
        s.push(known(span("bhop_time", PERFORMANCE, "Bunny hop time", 200, 1000, 200, "ms"), be(&r, 2)));
    }
    // Lamzu mice are never set to stay awake.
    let least = matches!(v, Lamzu(_)) as u16;
    let help = if least == 0 { "With 0 it never sleeps." } else { "" };
    let sleep = Setting { help, ..span("sleep", "Power", "Sleep when idle after", least, 30, 1, "min") };
    s.push(match idle(be(&get(d, 3, SLEEP, &[p], 1)?, 1)) {
        Some(n) => known(sleep, n),
        None => sleep,
    });
    let codes = codes(d, p)?;
    let names: Vec<_> = SLOTS.iter().zip(&codes).map(|(n, c)| if c.is_some() { *n } else { "" }).collect();
    let mut o = actions(&ACTIONS);
    o.extend(key_actions(4));
    s.push(buttons(&names, o, ALONE, COMBO, &[codes.into_iter().map(|c| c.unwrap_or(OTHER)).collect()]));
    if let WlReceiver(_) = v
        && let (Some(l), Some(b)) = (maybe(radio(d, 26, (LIGHT_NOW.0, LIGHT_NOW.1 | 0x80), &[1, 0]))?, maybe(radio(d, 3, (LIGHT_LEVEL.0, LIGHT_LEVEL.1 | 0x80), &[1, 0]))?)
    {
        let light = effect("light", "Receiver light", &[OFF, STATIC, BREATHING]);
        let speed = PACES.iter().position(|x| *x == l[4]).map_or(2, |i| i + 1);
        s.push(match l[2] {
            0 => with(light, json!({"effect": "off", "colors": []})),
            4 => with(light, json!({"effect": "static", "colors": [hex(&l[5..8])]})),
            5 => with(light, json!({"effect": "breathing", "colors": [hex(&l[5..8])], "speed": speed})),
            _ => light,
        });
        s.push(with(brightness(100), (b[2] as u16 * 100 + 127) / 255));
    }
    s.push(battery(level[1], level[0] == 1));
    Ok(s)
}

/// Slowest to fastest.
const PACES: [u8; 3] = [6, 4, 1];

/// The battery alone, asked as in `read`, after what says there that the mouse is awake.
pub(super) fn charge(d: &Dev) -> Result<Vec<Setting>> {
    let level = get(d, 2, LEVEL, &[], 0)?;
    Ok(vec![profile(3, active(d)?), battery(level[1], level[0] == 1)])
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match id {
        "profile" => return put(d, 1, PROFILE_NOW, &[n]),
        "brightness" => return radio(d, 3, LIGHT_LEVEL, &[1, 0, scale(n, 255)]).map(drop),
        "light" => {
            let kind = match i.effect {
                "off" => 0,
                "static" => 4,
                _ => 5,
            };
            // With no light there is no color to set: the one it had stays.
            let l = radio(d, 26, (LIGHT_NOW.0, LIGHT_NOW.1 | 0x80), &[1, 0])?;
            let [r, g, b] = if kind == 0 { [l[5], l[6], l[7]] } else { i.color };
            let speed = if kind == 5 { pace(i, PACES) } else { l[4] };
            return radio(d, 8, LIGHT_NOW, &[1, 0, kind, 0, speed, r, g, b]).map(drop);
        }
        _ => {}
    }
    let p = active(d)?;
    let one = |cmd: Cmd, n: u8| put(d, 2, cmd, &[p, n]);
    if let Some(t) = TOGGLES.iter().find(|t| t.0 == id) {
        if t.3 == TURBO && n == 1 {
            one(HIGH_SPEED, 1)?;
        }
        one(t.3, n)?;
        // Turbo does not exist without it.
        return if t.3 == HIGH_SPEED && n == 0 && value(d, TURBO, p)? == Some(1) { one(TURBO, 0) } else { Ok(()) };
    }
    match id {
        "rate" => one(RATE, RATES.iter().find(|r| r.0 == i.n).map_or(1, |r| r.1)),
        "debounce" => one(DEBOUNCE, n),
        "rotation" => one(ANGLE, n),
        "dpi_stage" => one(ACTIVE, n),
        "lod" => if let Lamzu(_) = v { one(LOD, n) } else { put(d, 3, LOD, &[p, n, 0]) },
        "sleep" => {
            let [high, low] = if i.n == 0 { 0xffff } else { i.n * 60 }.to_be_bytes();
            put(d, 3, SLEEP, &[p, high, low])
        }
        "fast_left" | "fast_right" => {
            let mut r = get(d, 3, FAST, &[p], 1)?[1..3].to_vec();
            r[(id == "fast_right") as usize] = n;
            put(d, 3, FAST, &[p, r[0], r[1]])
        }
        "bhop" | "bhop_time" => {
            let r = get(d, 4, HOP, &[p], 1)?;
            let (mode, time) = if id == "bhop" { (n, be(&r, 2)) } else { (r[1], i.n) };
            let [high, low] = time.to_be_bytes();
            put(d, 4, HOP, &[p, mode, high, low])
        }
        "stages" => {
            let mut t = table(d, p)?;
            let used = (t.len() / 4).min(n as usize);
            t.resize(4 * n as usize, 0);
            fill(&mut t, 4, used, n as usize, |s| s[..2] == [0, 0]);
            // The active one must still exist.
            if get(d, 2, ACTIVE, &[p], 1)?[1] > n {
                one(ACTIVE, n)?;
            }
            put_table(d, p, &t)
        }
        BUTTONS => {
            let mut now = [codes(d, p)?.into_iter().map(|c| c.unwrap_or(OTHER)).collect()];
            let order = remap(&mut now, i, LEFT_CLICK)?;
            for (_, at, code) in &order {
                let [_, kind, a, b] = code.to_be_bytes();
                let len = size(kind);
                put(d, 5 + len as u8, BUTTON, &[&[p, NUMBERS[*at], 0, kind, len as u8], &[a, b][..len]].concat())?;
            }
            Ok(())
        }
        _ => {
            if let Some(at) = place(&COLORS, id).filter(|at| *at < 6) {
                let mut c = colors(d, p)?;
                c[3 * at..3 * at + 3].copy_from_slice(&i.color);
                return put(d, 19, STAGE_COLORS, &[&[p], &c[..]].concat());
            }
            let mut t = table(d, p)?;
            let Some(at) = place(&DPI, id).map(|at| 4 * at).filter(|at| *at < t.len()) else { return invalid("unknown setting") };
            let y = vertical(be(&t, at), be(&t, at + 2), i.n);
            t[at..at + 2].copy_from_slice(&i.n.to_be_bytes());
            t[at + 2..at + 4].copy_from_slice(&y.to_be_bytes());
            put_table(d, p, &t)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};
    use std::collections::BTreeMap;

    #[derive(Clone)]
    struct Mem {
        /// By target, class, command and button.
        regs: BTreeMap<(u8, u8, u8, u8), Vec<u8>>,
        asleep: bool,
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 65 && b[..3] == [0; 3]);
        let reply = |status: u8, data: &[u8]| padded(&[&[0, status, 0, b[3], b[4], b[5], b[6]], data].concat(), 65);
        if m.asleep {
            return vec![reply(0xa0, &[]); 30];
        }
        let button = if (b[5], b[6] & 0x7f) == BUTTON { b[8] } else { 0 };
        let key = (b[3], b[5], b[6] & 0x7f, button);
        let old = padded(&[0, 0xa1, 0, 2, 2, 0, 0x9c, 1, 1], 65);
        if b[6] & 0x80 != 0 {
            // Every profile holds the same here.
            if b[3] == MOUSE && b[7] != 0 && let Some(v) = m.regs.get_mut(&key) {
                v[0] = b[7];
            }
            return vec![old, reply(0xa0, &[]), m.regs.get(&key).map_or(reply(0xa2, &b[7..9]), |v| reply(0xa1, v))];
        }
        assert!(m.regs.contains_key(&key), "{key:x?}");
        m.regs.insert(key, b[7..40].to_vec());
        vec![reply(0xa0, &[]), if (b[3], b[5]) == (1, 2) { padded(&[0, 0xa1], 65) } else { reply(0xa1, &b[7..12]) }]
    }

    /// Answers of a Beast X Max and its 8K receiver, from BeastHub and wlmouse, plus factory values.
    fn mouse(v: Variant) -> SimMouse<Mem> {
        let mut regs = BTreeMap::new();
        let mut set = |c: Cmd, b: &[u8]| drop(regs.insert((MOUSE, c.0, c.1, 0), b.to_vec()));
        set(FIRMWARE, &[1, 0, 2, 7, 0xa8, 0x81]);
        set(LEVEL, &[0, 0x37]);
        set(PROFILE_NOW, &[1]);
        set(RATE, &[1, 0x10]);
        set(ACTIVE, &[1, 2]);
        set(TABLE, &[1, 6, 1, 0x90, 1, 0x90, 3, 0x20, 3, 0x20, 4, 0xb0, 4, 0xb0, 6, 0x40, 6, 0x40, 0x19, 0, 0x19, 0, 0x75, 0x30, 0x75, 0x30]);
        set(SLEEP, &[1, 0, 0x3c]);
        set(LOD, &[1, 2]);
        set(STAGE_COLORS, &[1, 255, 0, 0, 0, 0, 255, 0, 255, 0, 255, 0, 255, 255, 255, 0, 255, 255, 255]);
        for c in [(1, 4), (1, 9), (1, 0x0a), HIGH_SPEED, TURBO, ANGLE, DEBOUNCE] {
            set(c, &[1, 0]);
        }
        if let Lamzu(_) = v {
            set(SENSOR, &[4]);
            set(FAST, &[1, 0, 1]);
            set(HOP, &[1, 0, 0, 200]);
        }
        regs.insert((RADIO, 0, PAIRED.1, 0), vec![2, 1, 0x36, 0xa7, 0xa8, 0x81]);
        regs.insert((RADIO, 2, 0, 0), vec![1, 0, 4, 0, 4, 1, 2, 3]);
        regs.insert((RADIO, 2, 2, 0), vec![1, 0, 255]);
        for (b, f) in [(1, &[1, 1, 1][..]), (2, &[1, 1, 2]), (3, &[1, 1, 3]), (4, &[4, 2, 1, 6]), (5, &[7, 5, 3, 0x20, 3, 0x20])] {
            regs.insert((MOUSE, 3, 0, b), [&[1, b, 0], f].concat());
        }
        Sim::new(Mem { regs, asleep: false }, answer).mouse(Proto::Aurora(v))
    }

    #[track_caller]
    fn sends(m: &mut SimMouse<Mem>, id: &str, v: Value, want: &[&[u8]]) {
        let sent = m.set(id, v).unwrap();
        let got: Vec<_> = sent.iter().filter(|b| b[6] & 0x80 == 0).map(|b| b[3..].to_vec()).collect();
        assert_eq!(got, want.iter().map(|w| padded(w, 62)).collect::<Vec<_>>(), "{id}");
    }

    #[test]
    fn wlmouse() {
        let mut m = mouse(WlReceiver(8000));
        assert_eq!(m.alone(), (26, 2));
        for (id, v) in [("rate", json!(1000)), ("dpi_stage", json!(2)), ("dpi_6", json!(30000)), ("sleep", json!(1)), ("lod", json!(2)), ("battery", json!("55 %")), ("brightness", json!(100))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        // As in the captures of BeastHub.
        sends(&mut m, "dpi_2", json!(850), &[&[2, 0x1a, 1, 1, 1, 6, 1, 0x90, 1, 0x90, 3, 0x52, 3, 0x52, 4, 0xb0, 4, 0xb0, 6, 0x40, 6, 0x40, 0x19, 0, 0x19, 0, 0x75, 0x30, 0x75, 0x30]]);
        sends(&mut m, "rate", json!(2000), &[&[2, 2, 1, 0, 1, 0x20]]);
        sends(&mut m, "lod", json!(0x87), &[&[2, 3, 1, 8, 1, 0x87, 0]]);
        sends(&mut m, "sleep", json!(0), &[&[2, 3, 0, 7, 1, 0xff, 0xff]]);
        sends(&mut m, "rotation", json!(-30), &[&[2, 2, 1, 0x14, 1, 0xe2]]);
        assert_eq!(m.val("rotation"), -30);
        sends(&mut m, "stages", json!(1), &[&[2, 2, 1, 2, 1, 1], &[2, 0x1a, 1, 1, 1, 1, 1, 0x90, 1, 0x90]]);
        sends(&mut m, "stages", json!(2), &[&[2, 0x1a, 1, 1, 1, 2, 1, 0x90, 1, 0x90, 1, 0x90, 1, 0x90]]);
        sends(&mut m, "turbo", json!(true), &[&[2, 2, 1, 0x0b, 1, 1], &[2, 2, 1, 0x13, 1, 1]]);
        sends(&mut m, "high_speed", json!(false), &[&[2, 2, 1, 0x0b, 1, 0], &[2, 2, 1, 0x13, 1, 0]]);
        sends(&mut m, "light", json!({"effect": "breathing", "colors": ["#0a0b0c"], "speed": 3}), &[&[1, 8, 2, 0, 1, 0, 5, 0, 1, 10, 11, 12]]);
        assert_eq!(m.val("light"), json!({"effect": "breathing", "colors": ["#0a0b0c"], "speed": 3}));
        assert!(!m.has("fast_left") && !m.has("bhop"));
        m.round(&["light", "dpi_color_1", "dpi_color_2"]);
        // Another mouse on the same receiver.
        m.sim.edit(|m| drop(m.regs.insert((RADIO, 0, PAIRED.1, 0), vec![2, 1, 0xa8, 0x86, 0x36, 0xa7])));
        assert!(m.set("dpi_1", json!(26050)).is_err() && m.set("lod", json!(0x87)).is_err());
    }

    #[test]
    fn lamzu() {
        let mut m = mouse(Lamzu(1000));
        assert!(!m.has("light") && m.set("sleep", json!(0)).is_err() && m.set("rate", json!(2000)).is_err());
        sends(&mut m, "dpi_1", json!(39999), &[&[2, 0x1a, 1, 1, 1, 6, 0x9c, 0x3f, 0x9c, 0x3f, 3, 0x20, 3, 0x20, 4, 0xb0, 4, 0xb0, 6, 0x40, 6, 0x40, 0x19, 0, 0x19, 0, 0x75, 0x30, 0x75, 0x30]]);
        sends(&mut m, "lod", json!(0x13), &[&[2, 2, 1, 8, 1, 0x13]]);
        sends(&mut m, "fast_left", json!(true), &[&[2, 3, 0, 0x1a, 1, 1, 1]]);
        sends(&mut m, "bhop", json!(2), &[&[2, 4, 0, 0x19, 1, 2, 0, 200]]);
        sends(&mut m, "bhop_time", json!(1000), &[&[2, 4, 0, 0x19, 1, 2, 3, 0xe8]]);
        m.set("stages", json!(5)).unwrap();
        m.round(&["dpi_color_1", "dpi_color_2", "dpi_color_3", "dpi_color_4", "dpi_color_5"]);
        // The Thorn V2 reaches 50000 and 8000 Hz.
        m.sim.edit(|m| drop(m.regs.insert((MOUSE, 0, 1, 0), vec![1, 0, 0, 0, 0, 0x40])));
        assert!(m.set("dpi_1", json!(50000)).is_ok() && m.set("rate", json!(8000)).is_ok() && m.set("rate", json!(125)).is_err());
    }

    #[test]
    fn assignments() {
        let mut m = mouse(Wlmouse(30000, true, 1000));
        let now = m.val(BUTTONS);
        assert_eq!((&now["4"]["n"], now.get("6")), (&json!("00040106"), None));
        sends(&mut m, BUTTONS, json!({"4": {"n": "00050192"}}), &[&[2, 7, 3, 0, 1, 4, 0, 5, 2, 1, 0x92]]);
        sends(&mut m, BUTTONS, json!({"4": {"n": "00000000"}}), &[&[2, 5, 3, 0, 1, 4, 0, 0, 0]]);
        // The only left click, and a function that could not be put back.
        for v in [json!({"1": {"n": "00000000"}}), json!({"5": {"n": "00010500"}})] {
            assert!(m.set(BUTTONS, v).is_err());
        }
        m.sim.edit(|m| m.asleep = true);
        assert!(m.fails());
    }
}
