// SPDX-FileCopyrightText: 2026 Alexandre Frih
// SPDX-FileCopyrightText: 2026 Strikernz
// SPDX-FileCopyrightText: 2026 Brayan Spagnol
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! MCHOSE mice: the ones with a Realtek chip and the V3 generation. The G3 V2 and A7e have a YJX chip.

use super::{compx::battery, *};

#[derive(Clone, Copy)]
pub enum Variant {
    /// Whether it goes through the receiver, its rates and whether it is an L7.
    Realtek(bool, &'static [u16], bool),
    /// Whether it goes through the receiver and whether that one stops at 1000 Hz.
    V3(bool, bool),
}

pub const FAST: &[u16] = &[125, 500, 1000, 2000, 4000, 8000];
pub const SLOW: &[u16] = &[125, 500, 1000];

const SLEEP: [u8; 10] = [0, 1, 2, 3, 5, 10, 15, 20, 30, 60];
/// Id, name and bit of the sensor byte, the same in both families.
const FLAGS: [(&str, &str, u8); 3] = [("ripple", "Ripple control", 4), ("angle_snap", "Angle snapping", 8), ("motion_sync", "Motion Sync", 0x10)];

fn format<T>() -> Result<T> {
    rejected("the settings block does not have the expected format")
}

fn sleep(now: u8) -> Setting {
    let options = SLEEP.iter().map(|m| opt(*m, if *m == 0 { "Never".into() } else { format!("{m} min") })).collect();
    known(unread("sleep", "Power", "Sleep when idle after", Kind::Choice { options }, ""), now)
}

fn lod(options: &[(u8, &str)], now: u8) -> Setting {
    known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: options.iter().map(|(v, l)| opt(*v, *l)).collect() }, ""), now)
}

fn flags(sensor: u8) -> impl Iterator<Item = Setting> {
    FLAGS.into_iter().map(move |(id, label, bit)| with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), sensor & bit != 0))
}

fn put(sensor: &mut u8, bit: u8, on: bool) {
    *sensor = if on { *sensor | bit } else { *sensor & !bit };
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    match v {
        Variant::Realtek(radio, hz, l7) => read_realtek(d, radio, hz, l7),
        Variant::V3(radio, slow) => read_v3(d, radio, slow),
    }
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    match v {
        Variant::Realtek(radio, hz, l7) => write_realtek(d, radio, hz, l7, id, i),
        Variant::V3(radio, _) => write_v3(d, radio, id, i),
    }
}

// Realtek: every byte travels inverted.

const SHORT: u8 = 0x11;
const LONG: u8 = 0x12;
/// The first one is for the cable and the second one for the receiver: rate and stage.
const LINKS: usize = 1;
const TABLE: std::ops::Range<usize> = 4..16;
const COUNT: usize = 16;
const SENSOR: usize = 17;
const KEYS: usize = 20;
const ROTATION: usize = 49;
const UPRIGHT: std::ops::Range<usize> = 51..63;
/// The mouse does not let the left button change.
const SLOTS: [&str; 6] = ["", "Wheel", "Right", "Forward", "Back", "DPI button"];
const LEFT: u32 = 0x0101_0000;
const DEFAULTS: [u32; 6] = [LEFT, 0x0104_0000, 0x0102_0000, 0x0110_0000, 0x0108_0000, 0x0501_0000];
/// Type and three data bytes.
const ACTIONS: [Act; 24] = [
    (LEFT, "Left click"), (0x0102_0000, "Right click"), (0x0104_0000, "Middle click"), (0x0108_0000, "Back"), (0x0110_0000, "Forward"), (0x0100_0200, "Scroll up"), (0x0100_fe00, "Scroll down"), (0x0501_0000, "Cycle DPI"), (0x0502_0000, "DPI up"),
    (0x0503_0000, "DPI down"), (0x03cd_0000, "Play/pause"), (0x03b7_0000, "Stop"), (0x03b6_0000, "Previous track"), (0x03b5_0000, "Next track"), (0x03e9_0000, "Volume up"), (0x03ea_0000, "Volume down"), (0x03e2_0000, "Mute"),
    (0x080c_6f00, "Brightness up"), (0x080c_7000, "Brightness down"), (0x080c_9201, "Calculator"), (0x080c_9401, "My computer"), (0x080c_2302, "Browser"), (0x0a04_0000, "Cycle profile"), (0x09ff_ffff, "Disabled"),
];
/// Shortcut: modifiers and key.
const SHORTCUT: u16 = 0x0807;

fn send(d: &Dev, report: u8, body: &[u8]) -> Result<()> {
    let mut b = padded(body, if report == SHORT { 20 } else { 64 });
    b.iter_mut().for_each(|b| *b = !*b);
    b.insert(0, report);
    d.port().feature(&b)?;
    // Faster than this, it stops answering.
    d.port().pause(25);
    Ok(())
}

fn ask(d: &Dev, report: u8, cmd: u8, min: usize) -> Result<Vec<u8>> {
    let len = if report == SHORT { 21 } else { 65 };
    for i in 0..6 {
        send(d, report, &[cmd])?;
        let r = d.get(report, len, 2)?;
        d.port().pause(25);
        // Zeros on the wire are a silent mouse.
        if r[1] == !cmd && r[2..].iter().any(|b| *b != 0) {
            return if r.len() < 2 + min { rejected("incomplete response") } else { Ok(r[2..].iter().map(|b| !b).collect()) };
        }
        d.port().pause(30 * (i + 1));
    }
    Err(Error::Offline)
}

fn block(d: &Dev) -> Result<Vec<u8>> {
    for i in 0..4 {
        let r = ask(d, LONG, 0x67, 63)?;
        // Sometimes it goes empty for a while.
        if r.iter().any(|b| *b != 0) {
            return if (1..=6).contains(&r[COUNT]) { Ok(r) } else { format() };
        }
        d.port().pause(150 * (i + 1));
    }
    format()
}

/// Repeats until the block says so: the mouse takes its time to store and may miss the order.
fn settle(d: &Dev, report: u8, body: &[u8], done: impl Fn(&[u8]) -> bool) -> Result<()> {
    for _ in 0..2 {
        send(d, report, body)?;
        for i in 1..=4 {
            d.port().pause(80 * i);
            if done(&block(d)?) {
                return Ok(());
            }
        }
    }
    rejected("the mouse did not store the change")
}

/// One key is stored in another way than a shortcut.
fn code(at: usize, b: &[u8]) -> u32 {
    match (b[0] & 15, b[2]) {
        (0, _) => DEFAULTS[at],
        (2, k @ 0xe0..=0xe7) => (SHORTCUT as u32) << 16 | 0x100 << (k - usages::MODIFIERS),
        (2, k) => (SHORTCUT as u32) << 16 | k as u32,
        (kind, _) => u32::from_be_bytes([kind, b[1], b[2], b[3]]),
    }
}

fn field(at: usize, code: u32) -> [u8; 4] {
    if code == DEFAULTS[at] {
        return [0; 4];
    }
    match code.to_be_bytes() {
        [8, 7, 0, key] => [2, 0, key, 0],
        [8, 7, mods, 0] if mods.is_power_of_two() => [2, 0, usages::MODIFIERS + mods.trailing_zeros() as u8, 0],
        b => b,
    }
}

fn codes(b: &[u8]) -> Vec<u32> {
    b[KEYS..KEYS + 24].chunks(4).enumerate().map(|(at, b)| code(at, b)).collect()
}

fn read_realtek(d: &Dev, radio: bool, hz: &'static [u16], l7: bool) -> Result<Vec<Setting>> {
    let mut who = vec![0; 11];
    // After a pause the first answer comes empty.
    for _ in 0..4 {
        who = ask(d, SHORT, 6, 11)?;
        if word(&who, 0) != 0 {
            break;
        }
        d.port().pause(120);
    }
    if word(&who, 0) == 0 || radio && who[8] & 8 == 0 {
        return Err(Error::Offline);
    }
    let b = block(d)?;
    let (n, link) = (b[COUNT], b[LINKS + radio as usize]);
    let mut s = vec![];
    if l7 {
        s.push(profile(3, b[0].saturating_add(1)));
    }
    s.push(hz.get((link >> 4) as usize).map_or(rate(hz), |h| known(rate(hz), *h)));
    s.push(with(span("stages", STAGES, "Number of stages", 1, 6, 1, ""), n));
    s.push(known(nth("dpi_stage", STAGES, "Active stage", n), (link & 15) + 1));
    s.extend((0..n as usize).map(|i| known(stage(i, if l7 { 50 } else { 200 }, 26000, 50), word(&b, TABLE.start + 2 * i))));
    if l7 {
        s.push(lod(&[(1, "1 mm"), (2, "2 mm")], b[SENSOR] & 3));
        let modes = [(0, "Performance"), (2, "Gaming"), (3, "Extreme")].map(|(v, l)| opt(v, l)).into();
        s.push(known(unread("sensor", PERFORMANCE, "Sensor mode", Kind::Choice { options: modes }, ""), b[SENSOR] >> 6));
        let kind = Kind::Range { min: -30.0, max: 30.0, step: 1.0, unit: "°" };
        s.push(known(unread("rotation", PERFORMANCE, "Sensor rotation", kind, "Makes up for holding the mouse at an angle."), b[ROTATION] as i8));
    }
    s.extend(flags(b[SENSOR]));
    s.push(known(span("debounce", PERFORMANCE, "Debounce time", 0, 30, 1, "ms"), b[18]));
    s.push(sleep(b[19]));
    let mut o = actions(&ACTIONS);
    o.extend(key_actions(SHORTCUT));
    // The source of the others does not know their DPI button.
    s.push(buttons(&SLOTS[..if l7 { 6 } else { 5 }], o, ALONE, "0807", &[codes(&b)]));
    s.push(battery(who[9], who[10] != 0));
    Ok(s)
}

fn write_realtek(d: &Dev, radio: bool, hz: &[u16], l7: bool, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let old = block(d)?;
    let mut b = old.clone();
    let link = LINKS + radio as usize;
    match (id, place(&DPI[..6], id)) {
        ("profile", _) => return settle(d, SHORT, &[0x58, n - 1], |b| b[0] == n - 1),
        ("rate", _) => {
            let Some(h) = hz.iter().position(|h| *h == i.n) else { return invalid("unknown rate") };
            b[link] = (h as u8) << 4 | b[link] & 15;
            return settle(d, SHORT, &[0x41, b[LINKS] >> 4, b[LINKS + 1] >> 4], |r| r[link] >> 4 == h as u8);
        }
        (BUTTONS, _) => {
            let order = remap(&mut [codes(&b)], i, LEFT)?;
            for (_, at, c) in &order {
                let f = field(*at, *c);
                settle(d, LONG, &[&[0x52, *at as u8, 0], &f[..]].concat(), |b| code(*at, &b[KEYS + 4 * at..]) == *c)?;
            }
            return Ok(());
        }
        ("lod", _) => b[SENSOR] = b[SENSOR] & !3 | n,
        ("sensor", _) => {
            b[SENSOR] = b[SENSOR] & 0x3f | n << 6;
            // The passing game mode would cover it.
            send(d, SHORT, &[2, 0])?;
        }
        ("rotation", _) => b[ROTATION] = n,
        ("debounce", _) => b[18] = n,
        ("sleep", _) => b[19] = n,
        ("stages", _) => {
            for table in [TABLE, UPRIGHT] {
                fill(&mut b[table], 2, old[COUNT] as usize, n as usize, |b| matches!(word(b, 0), 0 | 0xffff));
            }
            b[COUNT] = n;
            for link in [LINKS, LINKS + 1] {
                b[link] = b[link] & 0xf0 | (b[link] & 15).min(n - 1);
            }
        }
        ("dpi_stage", _) => {
            for link in [LINKS, LINKS + 1] {
                b[link] = b[link] & 0xf0 | (n - 1);
            }
        }
        (_, Some(at)) => {
            let (x, y) = (TABLE.start + 2 * at, UPRIGHT.start + 2 * at);
            let up = vertical(word(&b, x), word(&b, y), i.n);
            b[x..x + 2].copy_from_slice(&i.n.to_le_bytes());
            b[y..y + 2].copy_from_slice(&up.to_le_bytes());
        }
        _ => match FLAGS.iter().find(|f| f.0 == id) {
            Some(f) => put(&mut b[SENSOR], f.2, n != 0),
            None => return invalid("unknown setting"),
        },
    }
    if b[LINKS..LINKS + 2] != old[LINKS..LINKS + 2] || b[TABLE.start..=COUNT] != old[TABLE.start..=COUNT] {
        // The active stage does not travel with the block.
        let body = [&[0x40, b[LINKS] & 15, b[LINKS + 1] & 15, 0], &b[TABLE.start..=COUNT], &[0xff], &b[UPRIGHT]].concat();
        return settle(d, LONG, &body, |r| r[LINKS..LINKS + 2] == b[LINKS..LINKS + 2] && r[TABLE.start..=COUNT] == b[TABLE.start..=COUNT]);
    }
    if l7 {
        b[50] = 0xff;
    }
    // The mouse sets the lowest bit of the sensor by itself.
    settle(d, LONG, &[&[0x57], &b[..63]].concat(), |r| r[SENSOR] | 1 == b[SENSOR] | 1 && r[18..KEYS] == b[18..KEYS] && r[ROTATION] == b[ROTATION])
}

// V3: frames with a check.

const INFO: u16 = 0x0900;
const COMMON: u16 = 2;
const STEPS: u16 = 3;
const LIFT: u16 = 9;
/// Added to the commands that write.
const PUT: u16 = 0x100;
const SWITCH: u16 = 0x0906;
/// Codes of the rates. The maker skips 250 Hz.
const CODES: [u8; 6] = [0, 2, 3, 4, 5, 6];

/// Answer to a command, without its header.
fn frame(d: &Dev, cmd: u16, data: &[u8], min: usize) -> Result<Vec<u8>> {
    let [lo, hi] = cmd.to_le_bytes();
    let mut b = [&[0x4d, 1, 1, data.len() as u8, lo, hi, 0, 0], data].concat();
    b.push(b[2..].iter().fold(0, |a, b| a ^ b));
    for _ in 0..5 {
        let r = d.io.ask(&b, 64, 8 + min, |r| r.len() > 8 && r[0] == 0x4d && r[4..6] == [lo, hi])?;
        // A busy mouse.
        if min == 0 || r[8] != 0xff {
            return Ok(r[8..].to_vec());
        }
        d.port().pause(30);
    }
    Err(Error::Offline)
}

struct Spec {
    dpi: u16,
    hz: &'static [u16],
    /// Lift-off distances, and whether they have a command of their own.
    lifts: &'static [(u8, &'static str)],
    fine: bool,
}

fn spec(pid: u16, slow: bool) -> Spec {
    let (dpi, lifts, fine): (_, &[_], _) = match pid {
        0x4028 | 0x4033 | 0x4034 | 0x4036 | 0x4038 => (50000, &[(0, "0.7 mm"), (1, "0.9 mm"), (2, "1.2 mm"), (3, "1.4 mm"), (4, "1.7 mm")], true),
        0x4026 | 0x4027 | 0x4031 | 0x4032 => (42000, &[(0, "0.7 mm"), (1, "1 mm"), (2, "2 mm")], false),
        0x4029 => (12000, &[(1, "1 mm"), (2, "2 mm")], false),
        _ => (26000, &[(1, "1 mm"), (2, "2 mm")], false),
    };
    Spec { dpi, hz: if slow || matches!(pid, 0x4029 | 0x402a) { SLOW } else { FAST }, lifts, fine }
}

fn common(d: &Dev) -> Result<Vec<u8>> {
    let r = frame(d, COMMON, &[], 9)?;
    if r[0] < 3 { Ok(r[..9].to_vec()) } else { format() }
}

/// Profile, axis, number of stages, active one, whether the vertical axis is apart, and the stages.
fn steps(d: &Dev, profile: u8, axis: u8) -> Result<Vec<u8>> {
    let r = frame(d, STEPS, &[profile, axis], 17)?;
    if r[..2] == [profile, axis] && (1..=6).contains(&r[2]) && r[3] < r[2] { Ok(r[..17].to_vec()) } else { format() }
}

fn read_v3(d: &Dev, radio: bool, slow: bool) -> Result<Vec<Setting>> {
    let who = frame(d, INFO, &[], 14)?;
    if who[..4] == [0; 4] {
        return Err(Error::Offline);
    }
    let m = spec(word(&who, 2), slow);
    let c = common(d)?;
    let t = steps(d, c[0], 0)?;
    let hz = CODES.iter().position(|h| *h == c[1 + radio as usize] >> 4).and_then(|h| m.hz.get(h));
    let mut s = vec![
        profile(3, c[0] + 1),
        hz.map_or(rate(m.hz), |h| known(rate(m.hz), *h)),
        with(span("stages", STAGES, "Number of stages", 1, 6, 1, ""), t[2]),
        with(nth("dpi_stage", STAGES, "Active stage", t[2]), t[3] + 1),
    ];
    s.extend((0..t[2] as usize).map(|i| known(stage(i, 200, m.dpi, 50), word(&t, 5 + 2 * i))));
    s.push(lod(m.lifts, if m.fine { frame(d, LIFT, &[c[0]], 1)?[0] } else { c[5] >> 5 & 3 }));
    s.extend(flags(c[5]));
    let debounce = span("debounce", PERFORMANCE, "Debounce time", 0, 30, 1, "ms");
    s.push(if c[7] == c[8] { known(debounce, c[7]) } else { debounce });
    s.push(sleep(if c[4] & 1 != 0 { 0 } else { c[3] }));
    s.push(battery(who[12], who[11] != 0));
    Ok(s)
}

fn write_v3(d: &Dev, radio: bool, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let mut c = common(d)?;
    let stored = |ok: bool| if ok { Ok(()) } else { rejected("the mouse did not store the change") };
    match (id, place(&DPI[..6], id)) {
        ("profile", _) => {
            frame(d, SWITCH, &[n - 1], 0)?;
            d.port().pause(60);
            return stored(common(d)?[0] == n - 1);
        }
        ("rate", _) => {
            let Some(h) = FAST.iter().position(|h| *h == i.n) else { return invalid("unknown rate") };
            let link = &mut c[1 + radio as usize];
            *link = CODES[h] << 4 | *link & 15;
        }
        ("lod", _) if spec(word(&frame(d, INFO, &[], 14)?, 2), false).fine => {
            frame(d, LIFT + PUT, &[c[0], n], 0)?;
            d.port().pause(60);
            return stored(frame(d, LIFT, &[c[0]], 1)?[0] == n);
        }
        ("lod", _) => c[5] = c[5] & 0x9f | n << 5,
        ("debounce", _) => c[7..9].fill(n),
        ("sleep", _) => (c[3], c[4]) = (n, c[4] & !1 | (n == 0) as u8),
        ("stages" | "dpi_stage", _) | (_, Some(_)) => {
            let x = steps(d, c[0], 0)?;
            let mut tables = vec![x.clone()];
            if x[4] == 1 {
                tables.push(steps(d, c[0], 1)?);
            }
            for t in &mut tables {
                match place(&DPI[..6], id).map(|at| 5 + 2 * at) {
                    Some(at) => {
                        let new = vertical(word(&x, at), word(t, at), i.n);
                        t[at..at + 2].copy_from_slice(&new.to_le_bytes());
                    }
                    None if id == "stages" => {
                        fill(&mut t[5..], 2, x[2] as usize, n as usize, |b| matches!(word(b, 0), 0 | 0xffff));
                        (t[2], t[3]) = (n, x[3].min(n - 1));
                    }
                    None => t[3] = n - 1,
                }
                // Written in another order than read.
                frame(d, STEPS + PUT, &[&[t[0], t[1], t[4], t[2], t[3]], &t[5..]].concat(), 0)?;
            }
            d.port().pause(60);
            stored(steps(d, c[0], 0)? == tables[0])?;
            let active = tables[0][3];
            if active == x[3] {
                return Ok(());
            }
            c[1..3].iter_mut().for_each(|l| *l = *l & 0xf0 | active);
        }
        _ => match FLAGS.iter().find(|f| f.0 == id) {
            Some(f) => put(&mut c[5], f.2, n != 0),
            None => return invalid("unknown setting"),
        },
    }
    frame(d, COMMON + PUT, &padded(&c, 19), 0)?;
    d.port().pause(60);
    stored(common(d)? == c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;

    /// Who answers, the block and whether the next orders get lost.
    type Mem = (Vec<u8>, Vec<u8>, u8);

    fn realtek(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!(b.len(), if b[0] == SHORT { 21 } else { 65 });
        let c: Vec<u8> = b[1..].iter().map(|b| !b).collect();
        let r = match (b[0], c[0]) {
            (SHORT, 6) => m.0.clone(),
            (LONG, 0x67) => m.1.clone(),
            _ if m.2 > 0 => {
                m.2 -= 1;
                return vec![];
            }
            (SHORT, 2) => return vec![],
            (SHORT, 0x58) => {
                m.1[0] = c[1];
                return vec![];
            }
            (SHORT, 0x41) => {
                for l in 1..3 {
                    m.1[l] = m.1[l] & 15 | c[l] << 4;
                }
                return vec![];
            }
            (LONG, 0x40) => {
                assert_eq!((c[3], c[17]), (0, 0xff));
                for l in 1..3 {
                    m.1[l] = m.1[l] & 0xf0 | c[l];
                }
                m.1[3] ^= 2;
                m.1[4..17].copy_from_slice(&c[4..17]);
                m.1[51..63].copy_from_slice(&c[18..30]);
                return vec![];
            }
            (LONG, 0x57) => {
                let links = (m.1[1], m.1[2], m.1[3]);
                m.1.copy_from_slice(&c[1..]);
                (m.1[1], m.1[2], m.1[3]) = links;
                return vec![];
            }
            (LONG, 0x52) => {
                let at = KEYS + 4 * c[1] as usize;
                assert_eq!(c[2], 0);
                m.1[at..at + 4].copy_from_slice(&[c[1] << 4 | c[3], c[4], c[5], c[6]]);
                return vec![];
            }
            _ => panic!("{c:02x?}"),
        };
        let mut r = padded(&[&[c[0]], &r[..]].concat(), b.len() - 1);
        r.iter_mut().for_each(|b| *b = !*b);
        r.insert(0, b[0]);
        vec![r]
    }

    fn l7() -> Mem {
        let mut b = vec![1, 0x20, 0x41, 2, 0x90, 1, 0x20, 3, 0x40, 6, 0x80, 0x0c, 0, 0x19, 0x90, 0x65, 6, 0x91, 8, 3];
        (0..6).for_each(|i| b.extend([i << 4, 0, 0, 0]));
        b.resize(63, 0);
        b.copy_within(4..16, 51);
        (vec![0x53, 0x52, 0x20, 0x10, 1, 2, 12, 5, 9, 83, 1], b, 0)
    }

    #[test]
    fn realtek_mice() {
        let mut m = Sim::new(l7(), realtek).mouse(Proto::Mchose(Variant::Realtek(true, FAST, true)));
        let all = [
            ("profile", json!(2)), ("rate", json!(4000)), ("stages", json!(6)), ("dpi_stage", json!(2)), ("dpi_3", json!(1600)), ("dpi_6", json!(26000)), ("lod", json!(1)), ("sensor", json!(2)), ("rotation", json!(0)), ("ripple", json!(false)),
            ("motion_sync", json!(true)), ("debounce", json!(8)), ("sleep", json!(3)), ("battery", json!("83 %, charging")),
        ];
        for (id, v) in all {
            assert_eq!(m.val(id), v, "{id}");
        }
        m.round(&[]);
        // The rate of the cable stays.
        m.sim.edit(|s| *s = l7());
        m.set("rate", json!(125)).unwrap();
        m.sim.edit(|s| assert_eq!(s.1[1..3], [0x20, 1]));
        // A vertical axis set apart is kept.
        m.sim.edit(|s| s.1[51..53].copy_from_slice(&[0x58, 2]));
        m.set("dpi_1", json!(500)).unwrap();
        m.set("dpi_2", json!(900)).unwrap();
        m.sim.edit(|s| assert_eq!((word(&s.1, 4), word(&s.1, 51), word(&s.1, 6), word(&s.1, 53)), (500, 600, 900, 900)));
        m.set("stages", json!(1)).unwrap();
        assert_eq!(m.val("dpi_stage"), 1);
        // A lost order is sent again, but not for ever.
        m.sim.edit(|s| s.2 = 1);
        m.set("debounce", json!(4)).unwrap();
        m.sim.edit(|s| s.2 = 2);
        assert!(m.set("debounce", json!(5)).is_err());
    }

    #[test]
    fn realtek_buttons() {
        let mut m = Sim::new(l7(), realtek).mouse(Proto::Mchose(Variant::Realtek(true, FAST, true)));
        assert_eq!(m.val(BUTTONS)["6"]["n"], json!("05010000"));
        assert!(m.val(BUTTONS).get("1").is_none());
        for (code, stored) in [("08070006", [0x32, 0, 6, 0]), ("08070100", [0x32, 0, 0xe0, 0]), ("08070106", [0x38, 7, 1, 6]), ("03e90000", [0x33, 0xe9, 0, 0]), ("01100000", [0x30, 0, 0, 0])] {
            m.set(BUTTONS, json!({"4": {"n": code}})).unwrap();
            m.sim.edit(|s| assert_eq!(s.1[KEYS + 12..KEYS + 16], stored, "{code}"));
            assert_eq!(m.val(BUTTONS)["4"]["n"], json!(code));
        }
        // A macro of the vendor app is left alone.
        m.sim.edit(|s| s.1[KEYS + 12] = 0x34);
        assert!(m.set(BUTTONS, json!({"4": {"n": "01020000"}})).is_err());
    }

    #[test]
    fn realtek_refuses() {
        let mut m = Sim::new(l7(), realtek).mouse(Proto::Mchose(Variant::Realtek(true, FAST, false)));
        assert!(!m.has("lod") && m.val(BUTTONS).get("6").is_none());
        let edits: [fn(&mut Mem); 4] = [|s| s.0[..2].fill(0), |s| s.0[8] = 1, |s| s.1[COUNT] = 7, |s| s.1.fill(0)];
        for e in edits {
            m.sim.edit(|s| {
                *s = l7();
                e(s)
            });
            assert!(m.fails());
        }
    }

    /// Who answers, common settings, both axes of the stages, and lift-off distance.
    type Mem3 = (Vec<u8>, Vec<u8>, [Vec<u8>; 2], u8);

    fn v3(m: &mut Mem3, b: &[u8]) -> Vec<Vec<u8>> {
        let n = b[3] as usize;
        assert!(b.len() == 64 && b[..3] == [0x4d, 1, 1] && b[2..=8 + n].iter().fold(0, |a, b| a ^ b) == 0);
        let c = &b[8..8 + n];
        let r = match word(b, 4) {
            INFO => m.0.clone(),
            COMMON => m.1.clone(),
            STEPS => m.2[c[1] as usize].clone(),
            LIFT => vec![m.3],
            SWITCH => {
                m.1[0] = c[0];
                m.2.iter_mut().for_each(|t| t[0] = c[0]);
                vec![]
            }
            0x0102 => {
                assert_eq!((n, &c[9..]), (19, &[0; 10][..]));
                m.1 = c[..9].to_vec();
                vec![]
            }
            0x0103 => {
                m.2[c[1] as usize] = [&[c[0], c[1], c[3], c[4], c[2]], &c[5..]].concat();
                vec![]
            }
            0x0109 => {
                assert_eq!(c[0], m.1[0]);
                m.3 = c[1];
                vec![]
            }
            id => panic!("{id:04x}"),
        };
        vec![padded(&[0x4d, 1, 0, 1, 0, 6, 0, 0, 1], 64), padded(&[&[0x4d, 1, 0, 0, b[4], b[5], 0, 0], &r[..]].concat(), 64)]
    }

    fn a7(pid: u8, apart: u8) -> Mem3 {
        let t = [0, 0, 6, 1, apart, 0x90, 1, 0x20, 3, 0x40, 6, 0x80, 0x0c, 0, 0x19, 0x90, 0x65];
        let mut y = t.to_vec();
        y[1] = 1;
        (vec![0x37, 0x38, pid, 0x40, 3, 0, 0, 0, 0, 0, 1, 0, 64, 1], vec![0, 0x31, 0x61, 5, 0, 0x34, 0, 8, 8], [t.to_vec(), y], 3)
    }

    #[test]
    fn v3_mice() {
        let mut m = Sim::new(a7(0x31, 0), v3).mouse(Proto::Mchose(Variant::V3(true, false)));
        for (id, v) in [("profile", json!(1)), ("rate", json!(8000)), ("dpi_stage", json!(2)), ("dpi_2", json!(800)), ("lod", json!(1)), ("ripple", json!(true)), ("angle_snap", json!(false)), ("motion_sync", json!(true)), ("debounce", json!(8)), ("sleep", json!(5)), ("battery", json!("64 %"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        m.round(&[]);
        m.sim.edit(|s| *s = a7(0x31, 0));
        m.set("rate", json!(500)).unwrap();
        m.set("sleep", json!(0)).unwrap();
        m.set("dpi_stage", json!(4)).unwrap();
        m.sim.edit(|s| assert_eq!((&s.1[..5], s.2[0][3], s.2[1][3]), (&[0, 0x33, 0x23, 0, 1][..], 3, 1)));
        // The vertical axis follows, unless the stage has another one.
        m.sim.edit(|s| {
            *s = a7(0x31, 1);
            s.2[1][5] = 0x91;
        });
        m.set("dpi_1", json!(500)).unwrap();
        m.set("dpi_2", json!(900)).unwrap();
        m.sim.edit(|s| assert_eq!((word(&s.2[1], 5), word(&s.2[1], 7)), (401, 900)));
        m.sim.edit(|s| *s = a7(0x33, 0));
        assert_eq!(m.val("lod"), 3);
        m.round(&[]);
        for (pid, slow, max) in [(0x33, false, 50000), (0x29, false, 12000), (0x99, true, 26000)] {
            let mut m = Sim::new(a7(pid, 0), v3).mouse(Proto::Mchose(Variant::V3(true, slow)));
            let s = m.all();
            let find = |id| &s.iter().find(|s| s.id == id).unwrap().kind;
            assert!(matches!(find("dpi_1"), Kind::Range { max: m, .. } if *m == max as f64));
            assert!(matches!(find("rate"), Kind::Choice { options } if options.len() == if max == 50000 { 6 } else { 3 }));
        }
    }

    #[test]
    fn v3_refuses() {
        let mut m = Sim::new(a7(0x31, 0), v3).mouse(Proto::Mchose(Variant::V3(true, false)));
        let edits: [fn(&mut Mem3); 5] = [|s| s.0.fill(0), |s| s.1[0] = 3, |s| s.1[0] = 0xff, |s| s.2[0][2] = 7, |s| s.2[0][0] = 1];
        for e in edits {
            m.sim.edit(|s| {
                *s = a7(0x31, 0);
                e(s)
            });
            assert!(m.fails());
        }
    }
}
