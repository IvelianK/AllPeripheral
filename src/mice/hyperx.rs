// SPDX-FileCopyrightText: 2026 Ole Kristian Mørch-Storstein
// SPDX-FileCopyrightText: 2026 Plamen Marinov
// SPDX-FileCopyrightText: 2026 haste2-control contributors
// SPDX-FileCopyrightText: 2026 meitetu
// SPDX-FileCopyrightText: 2025 Radoslav Chobanov
// SPDX-FileCopyrightText: 2026 alex
// SPDX-FileCopyrightText: 2026 HyperX Saga Control contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! HyperX Pulsefire mice. The Haste Wireless and the Dart share one protocol, the Haste 2 Wireless and the Saga Pro another.

use super::{compx::battery, lights, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    Haste,
    /// Protocol of the mice configured by NGENUITY 3.
    Haste2,
    Dart,
    /// Whether it goes through the receiver.
    SagaPro(bool),
}
use Variant::*;

const NAMES6: [&str; 6] = ["Left", "Right", "Wheel", "Back", "Forward", "DPI button"];
const HASTE_HZ: [u16; 4] = [125, 250, 500, 1000];
/// The last two, only the receiver of the Saga Pro.
const HASTE2_HZ: [(u16, u8); 6] = [(125, 0x40), (250, 0x20), (500, 0x10), (1000, 8), (2000, 4), (4000, 2)];

/// Type and code.
const HASTE_ACTIONS: [Act; 14] = [
    (0x1_0001, "Left click"), (0x1_0002, "Right click"), (0x1_0003, "Middle click"), (0x1_0004, "Back"), (0x1_0005, "Forward"), (0x7_0008, "Cycle DPI"), (0x3_0000, "Play/pause"), (0x3_0001, "Stop"), (0x3_0002, "Previous track"),
    (0x3_0003, "Next track"), (0x3_0004, "Mute"), (0x3_0005, "Volume down"), (0x3_0006, "Volume up"), (0, "Disabled"),
];
/// Type and two data bytes, the first one low.
const HASTE2_ACTIONS: [Act; 21] = [
    (0x1_0101, "Left click"), (0x1_0102, "Right click"), (0x1_0104, "Middle click"), (0x1_0108, "Back"), (0x1_0110, "Forward"), (0x1_0120, "DPI button"), (0x4_0001, "DPI up"), (0x4_0002, "DPI down"), (0x4_0003, "Cycle DPI"), (0x4_0005, "DPI shift"),
    (0x3_00cd, "Play/pause"), (0x3_00b5, "Next track"), (0x3_00b6, "Previous track"), (0x3_00b7, "Stop"), (0x3_00e2, "Mute"), (0x3_00e9, "Volume up"), (0x3_00ea, "Volume down"), (0x3_0192, "Calculator"), (0x3_018a, "Mail"), (0x3_0221, "Search"),
    (0x4_0000, "Disabled"),
];

/// With what they do from the factory.
const DART_SLOTS: [(&str, u32); 6] = [("Left", 0x1_0001), ("Right", 0x1_0002), ("Wheel", 0x1_0003), ("Forward", 0x1_0005), ("Back", 0x1_0004), ("DPI button", 0x7_0008)];

fn functions(v: Variant, now: &[u32; 6]) -> Setting {
    let mut o = actions(if v == Haste2 { &HASTE2_ACTIONS } else { &HASTE_ACTIONS });
    o.extend(usages::all().into_iter().map(|u| Action { group: u.group, label: u.label, value: text(0x2_0000 | u.key as u32) }));
    buttons(&if v == Dart { DART_SLOTS.map(|s| s.0) } else { NAMES6 }, o, ALONE, NO_COMBO, &[now.to_vec()])
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    match v {
        Haste => haste(d),
        Haste2 => haste2(d),
        Dart => dart(d),
        SagaPro(radio) => saga(d, radio),
    }
}

/// The battery alone, asked as in `read`, after what says there that the mouse is awake. Empty if there is nothing to save.
pub(super) fn charge(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    if let Haste | Dart = v {
        awake(d)?;
        let p = ask(d, if v == Haste { &[0x51] } else { &[0x51, 0, 0] })?;
        return Ok(vec![battery(p[4], p[5] == 1)]);
    }
    if !matches!(v, SagaPro(false)) && query(d, &[0x52, 1])?[2] != 1 {
        return Err(Error::Offline);
    }
    let p = query(d, &[0x50, 2])?;
    Ok(vec![battery(p[2], p[3] == 1)])
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    match v {
        Haste => set_haste(d, id, i),
        Haste2 => set_haste2(d, id, i),
        Dart => set_dart(d, id, i),
        SagaPro(_) => set_saga(d, id, i),
    }
}

fn stages(s: &mut Vec<Setting>, mask: u8, active: u8, max: u16, step: u16, stage_at: impl Fn(usize) -> (u32, Option<[u8; 3]>)) {
    let n = 8 - (mask & 31).leading_zeros() as u8;
    // Only consecutive stages from the first one.
    if n > 0 && mask & 31 == (31 >> (5 - n)) {
        s.push(known(span("stages", STAGES, "Number of stages", 1, 5, 1, ""), n));
    }
    s.push(known(nth("dpi_stage", STAGES, "Active stage", n), active.saturating_add(1)));
    for i in (0..5).filter(|i| mask >> i & 1 != 0) {
        let (dpi, color) = stage_at(i);
        s.push(known(stage(i, 200, max, step), dpi));
        let shown = stage_color(i, color.unwrap_or_default());
        s.push(if color.is_some() { shown } else { Setting { value: Value::Null, ..shown } });
    }
}

/// Unnumbered 64-byte reports.
fn ask(d: &Dev, data: &[u8]) -> Result<Vec<u8>> {
    let r = d.io.ask(&[&[0], data].concat(), 65, 64, |r| r.starts_with(&data[..data.len().min(3)]))?;
    if data[0] < 0xd0 && r[3..6] == [2, 0xec, 0xac] { rejected("the mouse has no data for that command") } else { Ok(r) }
}

fn dpi_block(d: &Dev) -> Result<Vec<u8>> {
    let r = ask(d, &[0x53, 0, 0])?;
    if r[3] == 0x21 && r[4] < 5 && r[5] & 31 != 0 { Ok(r) } else { rejected("the settings block does not have the expected format") }
}

fn haste_buttons(d: &Dev) -> Result<[u32; 6]> {
    let r = ask(d, &[0x54, 0, 0])?;
    Ok(std::array::from_fn(|i| (r[4 + 3 * i] as u32) << 16 | r[5 + 3 * i] as u32))
}

const FRAMES: usize = 120;
/// Number of frames of each speed. An odd one makes the middle frame of breathing the plain color.
const BREATH: [u8; 3] = [119, 65, 11];
const CYCLE: [u8; 3] = [120, 100, 80];
const WHEEL: [[u8; 3]; 6] = [[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]];
const HASTE_EFFECTS: [EffectOpt; 4] = [OFF, STATIC, BREATHING, SPECTRUM];

/// The mouse plays a table of colors, one per frame, which has to be calculated here.
fn frames(e: &str, color: [u8; 3], speed: usize) -> Vec<[u8; 3]> {
    match e {
        "static" => vec![color],
        "breathing" => {
            let n = BREATH[speed] as usize;
            (0..n).map(|i| color.map(|c| if 2 * i == n - 1 { c } else { (c as f64 * (std::f64::consts::PI * i as f64 / (n - 1) as f64).sin()) as u8 })).collect()
        }
        "spectrum" => {
            let n = CYCLE[speed] as usize;
            (0..n)
                .map(|i| {
                    let (seg, part) = (i * 6 / (n - 1), (i * 6 % (n - 1)) as i32);
                    std::array::from_fn(|c| {
                        let (a, b) = (WHEEL[seg % 6][c] as i32, WHEEL[(seg + 1) % 6][c] as i32);
                        (a + (b - a) * part / (n as i32 - 1)) as u8
                    })
                })
                .collect()
        }
        _ => vec![[0; 3]],
    }
}

fn haste_light(d: &Dev) -> Result<Setting> {
    let s = effect("light", "Effect", &HASTE_EFFECTS);
    let n = ask(d, &[0x59, 0, 0])?[5] as usize;
    if !(1..=FRAMES).contains(&n) {
        return Ok(s);
    }
    let mut now = vec![];
    for at in 0..n.div_ceil(20) {
        let r = ask(d, &[0x5a, n as u8, at as u8, 60])?;
        now.extend(r[4..64].chunks(3).map(|c| [c[0], c[1], c[2]]));
    }
    now.truncate(n);
    let place = |t: [u8; 3]| t.iter().position(|x| *x as usize == n);
    let (e, speed, color) = match (n, place(BREATH), place(CYCLE)) {
        (1, ..) if now[0] == [0; 3] => ("off", 0, vec![]),
        (1, ..) => ("static", 0, vec![now[0]]),
        (_, Some(p), _) => ("breathing", p, vec![now[n / 2]]),
        (_, _, Some(p)) => ("spectrum", p, vec![]),
        _ => return Ok(s),
    };
    // Any other table comes from another program.
    if now != frames(e, color.first().copied().unwrap_or_default(), speed) {
        return Ok(s);
    }
    Ok(with(s, json!({"effect": e, "colors": color.iter().map(|c| hex(c)).collect::<Vec<_>>(), "speed": speed + 1})))
}

fn haste(d: &Dev) -> Result<Vec<Setting>> {
    // The receiver answers on its own and drops everything else while the mouse sleeps.
    if ask(d, &[0x46])?[3..5] == [1, 0] {
        return Err(Error::Offline);
    }
    let b = dpi_block(d)?;
    let all = ask(d, &[0x50, 3])?;
    let mut s = vec![];
    if all[3] == 0x31 {
        s.push(HASTE_HZ.get(all[53] as usize).map_or(rate(&HASTE_HZ), |h| known(rate(&HASTE_HZ), *h)));
    }
    stages(&mut s, b[5], b[4], 16000, 100, |i| (word(&b, 12 + 2 * i) as u32 * 100, Some([b[22 + 3 * i], b[23 + 3 * i], b[24 + 3 * i]])));
    s.push(known(lift(), b[37]));
    s.push(haste_light(d)?);
    s.push(functions(Haste, &haste_buttons(d)?));
    let p = ask(d, &[0x51])?;
    s.push(known(span("low_battery", "Power", "Low battery warning at", 5, 25, 1, "%"), p[6]));
    s.push(battery(p[4], p[5] == 1));
    Ok(s)
}

fn lift() -> Setting {
    unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: vec![opt(1, "1 mm"), opt(2, "2 mm")] }, "")
}

fn set_haste(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let put = |x: &[u8]| ask(d, x).map(|_| ());
    if let Some(at) = place(&DPI[..5], id) {
        let [lo, hi] = (i.n / 100).to_le_bytes();
        put(&[0xd3, 2, at as u8, 2, lo, hi])?;
    } else if let Some(at) = place(&COLORS[..5], id) {
        put(&[0xd3, 3, at as u8, 3, i.color[0], i.color[1], i.color[2]])?;
    } else {
        match id {
            "rate" => {
                let Some(r) = HASTE_HZ.iter().position(|h| *h == i.n) else { return invalid("unknown rate") };
                put(&[0xd0, 0, 0, 1, r as u8])?;
            }
            "low_battery" => put(&[0xd1, 0, 0, 1, n])?,
            "dpi_stage" => put(&[0xd3, 0, 0, 1, n - 1])?,
            "stages" => {
                let b = dpi_block(d)?;
                let (used, raw) = (8 - (b[5] & 31).leading_zeros() as usize, |i: &usize| word(&b, 12 + 2 * i));
                let good = |i: &usize| (1..=160).contains(&raw(i));
                // One that was never written takes the last good one.
                if let Some(last) = (0..used).rev().find(good) {
                    let [lo, hi] = raw(&last).to_le_bytes();
                    for new in (used..n as usize).filter(|i| !good(i)) {
                        put(&[0xd3, 2, new as u8, 2, lo, hi])?;
                    }
                }
                if b[4] >= n {
                    put(&[0xd3, 0, 0, 1, 0])?;
                }
                put(&[0xd3, 1, 0, 1, 31 >> (5 - n)])?;
            }
            "lod" => put(&[0xd3, 5, 0, 1, n, n])?,
            BUTTONS => {
                let order = remap(&mut [haste_buttons(d)?.to_vec()], i, HASTE_ACTIONS[0].0)?;
                for (_, at, code) in &order {
                    put(&[0xd4, *at as u8, (code >> 16) as u8, 2, *code as u8, 0])?;
                }
            }
            "light" => {
                let t = frames(i.effect, i.color, i.speed.clamp(1, 3) as usize - 1);
                let count = t.len() as u8;
                put(&[0xd2, 0, 0x40, 8, 255, 255, 255, 0, 0, 0, 100, 0])?;
                for at in 0..FRAMES / 20 {
                    let part: Vec<u8> = t.iter().skip(20 * at).take(20).flatten().copied().collect();
                    put(&[&[0xda, count, at as u8, 60], &part[..]].concat())?;
                }
                put(&[0xd9, 0, 0, 3, 0x55, count, 0x23])?;
                put(&[0xdb, 0x55])?;
            }
            _ => return invalid("unknown setting"),
        }
    }
    // Until now it was only in RAM.
    put(&[0xde, 0xff])
}

/// Effect in two halves, speed, brightness and two colors, for each light.
fn dart_lamps(d: &Dev) -> Result<[[u8; 10]; 2]> {
    let r = ask(d, &[0x52, 0, 0])?;
    Ok(std::array::from_fn(|z| std::array::from_fn(|i| r[4 + 10 * z + i])))
}

fn dart_buttons(d: &Dev) -> Result<[u32; 6]> {
    let r = ask(d, &[0x54, 0, 0])?;
    // Until it is assigned, a button shows this and does its factory function.
    Ok(std::array::from_fn(|i| if r[4 + 3 * i..7 + 3 * i] == [1, 1, 1] { DART_SLOTS[i].1 } else { (r[4 + 3 * i] as u32) << 16 | r[5 + 3 * i] as u32 }))
}

/// The receiver answers on its own while the mouse sleeps.
fn awake(d: &Dev) -> Result<()> {
    if ask(d, &[0x46])?[3..5] == [1, 0] { Err(Error::Offline) } else { Ok(()) }
}

fn dart(d: &Dev) -> Result<Vec<Setting>> {
    awake(d)?;
    let b = dpi_block(d)?;
    let mut s = vec![rate(&HASTE_HZ)];
    stages(&mut s, b[5], b[4], 16000, 50, |i| (word(&b, 12 + 2 * i) as u32 * 50, None));
    let lamps = dart_lamps(d)?;
    let mut lights = lights::read(lights::Variant::PulsefireDart);
    for (z, s) in lamps.iter().zip(&mut lights) {
        let speed = match z[2] {
            0..=0x19 => 3,
            0x1a..=0x4b => 2,
            _ => 1,
        };
        let effect = match z[0] << 4 | z[1] {
            0 => "static",
            0x12 => "spectrum",
            0x20 => "breathing",
            0x30 => "reactive",
            _ => continue,
        };
        let colors = if effect == "spectrum" { vec![] } else { vec![hex(&z[4..7])] };
        *s = known(s.clone(), json!({"effect": effect, "colors": colors, "speed": speed}));
    }
    s.extend(lights.into_iter().map(|s| if s.id == "brightness" { known(s, lamps[0][3]) } else { s }));
    s.push(functions(Dart, &dart_buttons(d)?));
    let p = ask(d, &[0x51, 0, 0])?;
    s.push(battery(p[4], p[5] == 1));
    Ok(s)
}

fn set_dart(d: &Dev, id: &str, i: &Input) -> Result<()> {
    awake(d)?;
    let n = i.n as u8;
    let put = |x: &[u8]| {
        d.io.send(&[&[0], x].concat(), 65)?;
        d.port().pause(2);
        Ok(())
    };
    let color = |at: usize, c: [u8; 3]| put(&[0xd3, 3, at as u8, 3, c[0], c[1], c[2]]);
    let dpi = |at: usize, raw: u16| put(&[0xd3, 2, at as u8, 2, raw as u8, (raw >> 8) as u8]);
    if let Some(at) = place(&DPI[..5], id) {
        dpi(at, i.n / 50)?;
    } else if let Some(at) = place(&COLORS[..5], id) {
        color(at, i.color)?;
    } else {
        match id {
            "rate" => {
                let Some(r) = HASTE_HZ.iter().position(|h| *h == i.n) else { return invalid("unknown rate") };
                put(&[0xd0, 0, 0, 1, r as u8])?;
            }
            "dpi_stage" => put(&[0xd3, 0, 0, 1, n - 1])?,
            "stages" => {
                let b = dpi_block(d)?;
                let used = 8 - (b[5] & 31).leading_zeros() as usize;
                if b[4] >= n {
                    put(&[0xd3, 0, 0, 1, 0])?;
                }
                put(&[0xd3, 1, 0, 1, 31 >> (5 - n)])?;
                // It only takes the value of an enabled stage, and an empty one gets the last good one.
                let now = dpi_block(d)?;
                let raw = |b: &[u8], i: usize| word(b, 12 + 2 * i);
                let good = |raw: u16| (4..=320).contains(&raw);
                if let Some(last) = (0..used).rev().map(|i| raw(&b, i)).find(|r| good(*r)) {
                    for new in (used..n as usize).filter(|i| !good(raw(&now, *i))) {
                        dpi(new, last)?;
                    }
                }
            }
            BUTTONS => {
                let order = remap(&mut [dart_buttons(d)?.to_vec()], i, DART_SLOTS[0].1)?;
                for (_, at, code) in &order {
                    put(&[0xd4, *at as u8, (code >> 16) as u8, 2, *code as u8, 4])?;
                }
            }
            "brightness" => {
                for (z, now) in dart_lamps(d)?.iter().enumerate() {
                    put(&[&[0xd2, 0x10 * z as u8, now[0] << 4 | now[1], 8], &now[4..], &[n, now[2]]].concat())?;
                }
            }
            _ => {
                let bright = dart_lamps(d)?[0][3].min(100);
                return lights::dart(d, id, i, bright);
            }
        }
    }
    put(&[0xde, 0xff])
}

/// The answer comes in the next report number. Rejections come in the acknowledgement.
fn query(d: &Dev, data: &[u8]) -> Result<Vec<u8>> {
    let r = d.io.ask(data, 64, 17, |r| r.starts_with(&[data[0] + 1, data[1]]) || ack(r, data) && r[16] != 0)?;
    if r[0] == 0xff { rejected("the mouse rejected the command") } else { Ok(r) }
}

fn ack(r: &[u8], data: &[u8]) -> bool {
    r.len() > 16 && r.starts_with(&[0xff, 1]) && r[14..16] == data[..2]
}

/// `reply`: the mouse, besides the receiver, confirms it.
fn send(d: &Dev, data: &[u8], reply: bool) -> Result<()> {
    if reply {
        query(d, data)?;
    } else if d.io.ask(data, 64, 17, |r| ack(r, data))?[16] != 0 {
        return rejected("the mouse rejected the command");
    }
    d.port().pause(10);
    Ok(())
}

/// Functions different from the factory ones: type, button and two data bytes.
fn assigned(d: &Dev, slot: u8) -> Result<Vec<[u8; 4]>> {
    let n = query(d, &[0x20, 3, slot, 1])?[2];
    if n == 0 {
        return Ok(vec![]);
    }
    let r = query(d, &[0x20, 4, slot, 0])?;
    if n > 1 || r.len() < 64 {
        return rejected("the settings block does not have the expected format");
    }
    Ok(r[4..64].chunks(4).take_while(|e| e[0] != 0).map(|e| [e[0], e[1], e[2], e[3]]).collect())
}

/// Writes all the functions. The first step goes back to the factory ones: only it removes an old one, and only after it does the mouse accept sensor settings.
fn assign(d: &Dev, slot: u8, list: &[[u8; 4]]) -> Result<()> {
    send(d, &[0x20, 5, slot, 0, slot], false)?;
    if !list.is_empty() {
        send(d, &[0x20, 1, slot, 0, 1, 1, list.len() as u8], false)?;
        send(d, &[&[0x20, 2, 0, 0], list.as_flattened()].concat(), true)?;
    }
    Ok(())
}

fn factory(at: usize) -> [u8; 4] {
    [1, 1 << at, 1 << at, 1]
}

const HASTE2_EFFECTS: [EffectOpt; 4] = HASTE_EFFECTS;
const DURATIONS: [u8; 3] = [0xff, 0x32, 0x0a];

fn haste2(d: &Dev) -> Result<Vec<Setting>> {
    if query(d, &[0x52, 1])?[2] != 1 {
        return Err(Error::Offline);
    }
    let b = table(d, 0)?;
    let mut s = sensor(&b, 4);
    let x = query(d, &[0x36, 2, 0])?;
    s.push(if matches!(x[5], 0 | 2) { with(lift(), x[5] / 2 + 1) } else { lift() });
    let x = query(d, &[0x42, 3, 0])?;
    let light = effect("light", "Effect", &HASTE2_EFFECTS);
    let speed = match x[3] {
        0..0x1e => 3,
        0x1e..0x99 => 2,
        _ => 1,
    };
    s.push(match x[2] {
        0 => with(light, json!({"effect": "off"})),
        1 | 2 if x[6] == 1 => with(light, json!({"effect": if x[2] == 1 { "static" } else { "breathing" }, "colors": [hex(&x[7..10])], "speed": speed})),
        4 => with(light, json!({"effect": "spectrum", "colors": [], "speed": speed})),
        _ => light,
    });
    s.push(known(brightness(100), (query(d, &[0x40, 2, 0])?[2] as u32 * 100 + 127) / 255));
    s.push(functions(Haste2, &codes(&assigned(d, 0)?)));
    let p = query(d, &[0x50, 2])?;
    s.push(battery(p[2], p[3] == 1));
    Ok(s)
}

/// `rates`: how many it offers.
fn sensor(b: &[u8], rates: usize) -> Vec<Setting> {
    let hz = HASTE2_HZ.map(|r| r.0);
    let hz = rate(&hz[..rates]);
    let mut s = vec![HASTE2_HZ.iter().find(|r| r.1 == b[2]).map_or(hz.clone(), |r| known(hz, r.0))];
    stages(&mut s, b[3], b[4], 26000, 50, |i| ((word(b, 5 + 5 * i) as u32 + 1) * 50, Some([b[7 + 5 * i], b[8 + 5 * i], b[9 + 5 * i]])));
    s
}

fn table(d: &Dev, slot: u8) -> Result<Vec<u8>> {
    let r = query(d, &[0x32, 2, slot])?;
    if r.len() >= 30 && r[3] & 31 != 0 && r[4] < 5 { Ok(r) } else { rejected("the settings block does not have the expected format") }
}

fn codes(list: &[[u8; 4]]) -> [u32; 6] {
    std::array::from_fn(|at| {
        let e = list.iter().rfind(|e| e[1] == 1 << at).copied().unwrap_or(factory(at));
        u32::from_be_bytes([0, e[0], e[3], e[2]])
    })
}

/// Bytes of a profile for the setting, with its buttons already changed in `keys`.
fn edit(d: &Dev, slot: u8, keys: &mut Vec<[u8; 4]>, id: &str, i: &Input) -> Result<Vec<u8>> {
    let n = i.n as u8;
    Ok(match id {
        BUTTONS => {
            let mut now = codes(keys);
            let order = remap(&mut [now.to_vec()], i, HASTE2_ACTIONS[0].0)?;
            for (_, at, code) in &order {
                now[*at] = *code;
            }
            keys.retain(|e| !(0..6).any(|at| e[1] == 1 << at));
            keys.extend(now.iter().enumerate().map(|(at, c)| [(c >> 16) as u8, 1 << at, *c as u8, (c >> 8) as u8]).filter(|e| *e != factory(e[1].trailing_zeros() as usize)));
            vec![]
        }
        "lod" => {
            let x = query(d, &[0x36, 2, slot])?;
            vec![0x36, 1, slot, 0, x[2], x[3], x[4], (n - 1) * 2, x[6]]
        }
        _ => {
            let mut b = table(d, slot)?[2..30].to_vec();
            match id {
                "rate" => {
                    let Some(r) = HASTE2_HZ.iter().find(|r| r.0 == i.n) else { return invalid("unknown rate") };
                    b[0] = r.1;
                }
                "stages" => {
                    let used = 8 - (b[1] & 31).leading_zeros() as usize;
                    fill(&mut b[3..], 5, used, n as usize, |b| word(b, 0) >= 26000 / 50);
                    b[1] = 31 >> (5 - n);
                    b[2] = b[2].min(n - 1);
                }
                "dpi_stage" => b[2] = n - 1,
                _ => {
                    if let Some(at) = place(&DPI[..5], id) {
                        b[3 + 5 * at..5 + 5 * at].copy_from_slice(&(i.n / 50 - 1).to_le_bytes());
                    } else if let Some(at) = place(&COLORS[..5], id) {
                        b[5 + 5 * at..8 + 5 * at].copy_from_slice(&i.color);
                    } else {
                        return invalid("unknown setting");
                    }
                }
            }
            [&[0x32, 1, slot, 0], &b[..]].concat()
        }
    })
}

fn set_haste2(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    // First the profile saved in the mouse and then the one in use.
    const SLOTS: [u8; 2] = [1, 0];
    match id {
        "light" => {
            let mut x = [0x42, 2, 0, 0, 0, pace(i, DURATIONS), 0, 0, 1, i.color[0], i.color[1], i.color[2]];
            x[4] = match i.effect {
                "static" => 1,
                "breathing" => 2,
                "spectrum" => 4,
                _ => 0,
            };
            if x[4] == 4 {
                x[8..].copy_from_slice(&[0xfe, 0, 0, 0]);
            }
            for slot in SLOTS {
                x[2] = slot;
                send(d, &x, true)?;
            }
            return Ok(());
        }
        // The mouse only accepts it for the profile in use.
        "brightness" => return send(d, &[0x40, 1, 0, 0, scale(n, 255)], false),
        _ => {}
    }
    // Both are read before writing anything.
    let mut plan = vec![];
    for slot in SLOTS {
        let mut keys = assigned(d, slot)?;
        plan.push((slot, edit(d, slot, &mut keys, id, i)?, keys));
    }
    for (slot, packet, keys) in plan {
        if !packet.is_empty() {
            send(d, &packet, false)?;
            // Until it gets the reset of `assign` it ignores them without saying so. A cut there would leave the factory buttons, so it is only for when it is needed.
            if query(d, &[packet[0], 2, slot])?[2..].starts_with(&packet[4..]) {
                continue;
            }
        }
        assign(d, slot, &keys)?;
        if !packet.is_empty() {
            send(d, &packet, false)?;
        }
    }
    Ok(())
}

/// Speeds of the lights of the Saga Pro.
const PACES: [u8; 3] = [20, 50, 80];

fn saga(d: &Dev, radio: bool) -> Result<Vec<Setting>> {
    if radio && query(d, &[0x52, 1])?[2] != 1 {
        return Err(Error::Offline);
    }
    let mut s = sensor(&table(d, 0)?, if radio { 6 } else { 4 });
    // Unlike the Haste 2, it answers with the number of the brightness.
    let x = d.io.ask(&[0x42, 3, 0], 64, 17, |r| matches!(r[..2], [0x41 | 0x43, 3]))?;
    let speed = match x[3] {
        0..35 => 1,
        35..65 => 2,
        _ => 3,
    };
    let light = effect("light", "Effect", &HASTE_EFFECTS);
    s.push(match x[2] {
        0 => with(light, json!({"effect": "off"})),
        4 => with(light, json!({"effect": "spectrum", "colors": [], "speed": speed})),
        // It does not return the colors it was given.
        _ => light,
    });
    s.push(known(brightness(100), (query(d, &[0x40, 2, 0])?[2] as u32 * 100 + 127) / 255));
    let p = query(d, &[0x50, 2])?;
    s.push(battery(p[2], p[3] == 1));
    Ok(s)
}

/// In the saved profile, the confirmation of a light names an earlier command.
fn lit(d: &Dev, data: &[u8]) -> Result<()> {
    let r = d.io.ask(data, 64, 17, |r| [[0x40, 1], [0x42, 2], [0x44, 3], [0x44, 4]].iter().any(|c| ack(r, c)))?;
    if r[16] == 0 { Ok(()) } else { rejected("the mouse rejected the command") }
}

/// Now and then the mouse does not say that it took a color. Then the receiver has the last word.
fn frame(d: &Dev, at: u8, c: [u8; 3]) -> Result<()> {
    lit(d, &[0x44, 4, at, 0, c[0], c[1], c[2]])?;
    match d.io.receive(120, |r| r.starts_with(&[0x45, 4, at, 0])) {
        Ok(_) | Err(Error::Offline) => Ok(()),
        Err(e) => Err(e),
    }
}

fn set_saga(d: &Dev, id: &str, i: &Input) -> Result<()> {
    // First the one in use and then the saved one.
    const SLOTS: [u8; 2] = [0, 1];
    match id {
        "light" => {
            let speed = pace(i, PACES);
            for slot in SLOTS {
                let mode = match i.effect {
                    "static" | "breathing" => {
                        let n = if i.effect == "static" { 1 } else { 80 };
                        lit(d, &[0x44, 3, n, n, 0, slot, 0, 0])?;
                        for at in 0..n {
                            let k = if n == 1 { 1.0 } else { (std::f64::consts::PI * at as f64 / n as f64).sin().powi(2) };
                            frame(d, at, i.color.map(|c| (c as f64 * k) as u8))?;
                        }
                        6
                    }
                    "spectrum" => 4,
                    _ => 0,
                };
                lit(d, &[0x42, 2, slot, 0, mode, if mode == 0 { 0 } else { speed }])?;
            }
        }
        "brightness" => {
            for slot in SLOTS {
                lit(d, &[0x40, 1, slot, 0, scale(i.n as u8, 255)])?;
            }
        }
        _ => {
            // Both are read before writing anything.
            let plan = SLOTS.map(|slot| edit(d, slot, &mut vec![], id, i));
            for packet in plan {
                send(d, &packet?, false)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;

    #[derive(Clone)]
    struct Mem {
        awake: bool,
        dpi: Vec<u8>,
        buttons: Vec<u8>,
        rate: u8,
        warn: u8,
        frames: Vec<u8>,
        count: u8,
        saved: bool,
    }

    fn one(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!((b[0], b.len()), (0, 65));
        let b = &b[1..];
        let r = match (b[0], b[1]) {
            (0x46, _) => vec![0x46, 0, 0, 1, m.awake as u8],
            (0x50, 3) => [&[0x50, 3, 0, 0x31], &[0; 49][..], &[m.rate]].concat(),
            (0x51, _) => vec![0x51, 0, 0, 9, 0x4e, 0, m.warn, 0x1b, 0, 0x92, 0x0f, 2, 4],
            (0x53, _) => m.dpi.clone(),
            (0x54, _) => [&[0x54, 0, 0, 18], &m.buttons[..]].concat(),
            (0x59, _) => vec![0x59, 0, 0, 3, 0x55, m.count, 0x23],
            // Whoever was told another number of them asks for another number.
            (0x5a, n) if n != m.count => vec![],
            (0x5a, _) => {
                assert_eq!(b[3], 60);
                [&b[..4], &m.frames[60 * b[2] as usize..][..60]].concat()
            }
            (op, sub) => {
                let (at, x) = (b[2] as usize, &b[4..]);
                match (op, sub) {
                    (0xd0, 0) => m.rate = x[0],
                    (0xd1, 0) => m.warn = x[0],
                    (0xd3, 0) => m.dpi[4] = x[0],
                    (0xd3, 1) => m.dpi[5] = x[0],
                    (0xd3, 2) => m.dpi[12 + 2 * at..14 + 2 * at].copy_from_slice(&x[..2]),
                    (0xd3, 3) => m.dpi[22 + 3 * at..25 + 3 * at].copy_from_slice(&x[..3]),
                    (0xd3, 5) => m.dpi[37] = x[0],
                    (0xd4, n) => m.buttons[3 * n as usize..][..3].copy_from_slice(&[b[2], x[0], x[0]]),
                    (0xda, _) => m.frames[60 * at..60 * at + 60].copy_from_slice(x),
                    (0xd9, 0) => m.count = x[1],
                    (0xd2, 0) | (0xdb, 0x55) => {}
                    (0xde, 0xff) => m.saved = true,
                    c => panic!("command {c:02x?}"),
                }
                vec![op, sub, b[2], 2, 0xec, 0xac]
            }
        };
        vec![padded(&[0xff, 3], 64), padded(&r, 64)]
    }

    #[test]
    fn haste() {
        let mut dpi = padded(&[0x53, 0, 0, 0x21, 1, 31, 1, 0, 0xa0, 0, 0x10, 0, 4, 0, 8, 0, 16, 0, 32, 0, 160, 0, 255, 0, 0, 0, 255], 64);
        dpi[37] = 1;
        let mem = Mem { awake: true, dpi, buttons: vec![1, 1, 1, 1, 2, 2, 1, 3, 4, 1, 4, 8, 1, 5, 16, 7, 8, 8], rate: 3, warn: 10, frames: vec![0; 360], count: 1, saved: false };
        let mut m = Sim::new(mem, one).mouse(Proto::HyperX(Haste));
        for (id, v) in [("rate", json!(1000)), ("dpi_stage", json!(2)), ("stages", json!(5)), ("dpi_5", json!(16000)), ("dpi_color_1", json!({"effect": "static", "colors": ["#ff0000"]})), ("lod", json!(1)), ("low_battery", json!(10)), ("battery", json!("78 %")), ("light", json!({"effect": "off", "colors": [], "speed": 1}))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!(m.alone(), (7, 2));
        assert_eq!(m.val(BUTTONS)["6"]["n"], "00070008");
        let sent = m.set("dpi_2", json!(12000)).unwrap();
        assert_eq!((&sent[0][1..7], &sent[1][1..3]), (&[0xd3, 2, 1, 2, 120, 0][..], &[0xde, 0xff][..]));
        m.set(BUTTONS, json!({"4": {"n": "0002000e"}})).unwrap();
        assert_eq!(m.val(BUTTONS)["4"]["n"], "0002000e");
        for v in [json!({"effect": "static", "colors": ["#123456"], "speed": 1}), json!({"effect": "breathing", "colors": ["#12ff56"], "speed": 3}), json!({"effect": "breathing", "colors": ["#0a0b0c"], "speed": 1}), json!({"effect": "spectrum", "colors": [], "speed": 2})] {
            m.set("light", v.clone()).unwrap();
            assert_eq!(m.val("light"), v);
        }
        m.set("stages", json!(1)).unwrap();
        assert_eq!((m.val("dpi_stage"), m.has("dpi_2")), (json!(1), false));
        m.sim.edit(|m| m.dpi[14..16].fill(0xff));
        m.set("stages", json!(5)).unwrap();
        assert_eq!((m.val("dpi_2"), m.val("dpi_3")), (m.val("dpi_1"), json!(1600)));
        m.round(&["light", "dpi_color_1", "dpi_color_2", "dpi_color_3", "dpi_color_4", "dpi_color_5"]);
        m.sim.edit(|m| assert!(m.saved));
        m.sim.edit(|m| m.awake = false);
        assert!(m.fails());
    }

    #[derive(Clone)]
    struct Two {
        table: [Vec<u8>; 2],
        lod: [u8; 2],
        light: [Vec<u8>; 2],
        bright: u8,
        keys: [Vec<u8>; 2],
        open: [bool; 2],
    }

    fn two(m: &mut Two, b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!(b.len(), 64);
        let slot = b[2] as usize;
        let ack = padded(&[&[0xff, 1], &[7; 12][..], &b[..2]].concat(), 64);
        let r: Option<Vec<u8>> = match (b[0], b[1]) {
            (0x52, 1) => Some(vec![1]),
            (0x50, 2) => Some(vec![50, 0, 0x18, 0, 0x9e, 0x0e, 1]),
            (0x32, 2) => Some(m.table[slot].clone()),
            (0x36, 2) => Some(vec![0, 0, 0, m.lod[slot], 1]),
            (0x40, 2) => Some(vec![m.bright]),
            (0x42, 3) => Some(m.light[slot].clone()),
            (0x20, 3) => Some(vec![!m.keys[slot].is_empty() as u8, (m.keys[slot].len() / 4) as u8]),
            (0x20, 4) => Some([&[1, 0], &m.keys[slot][..]].concat()),
            (0x20, 5) => {
                assert_eq!(b[4], b[2]);
                m.keys[slot].clear();
                m.open[slot] = true;
                None
            }
            (0x20, 1) => {
                m.keys[slot] = vec![0; 4 * b[6] as usize];
                None
            }
            (0x20, 2) => {
                let at = m.keys.iter().position(|k| k.first() == Some(&0)).unwrap();
                let n = m.keys[at].len();
                m.keys[at].copy_from_slice(&b[4..4 + n]);
                Some(vec![])
            }
            (0x32, 1) if m.open[slot] => {
                m.table[slot] = b[4..32].to_vec();
                None
            }
            (0x36, 1) if m.open[slot] => {
                assert_eq!(b[8], 1);
                m.lod[slot] = b[7];
                None
            }
            (0x40, 1) => {
                m.bright = b[4];
                None
            }
            (0x42, 2) => {
                m.light[slot] = b[4..14].to_vec();
                Some(vec![])
            }
            // Accepted and ignored.
            (0x32 | 0x36, 1) => None,
            c => panic!("command {c:02x?}"),
        };
        let mut out = vec![ack];
        out.extend(r.map(|r| padded(&[&[b[0] + 1, b[1]], &r[..]].concat(), 64)));
        out
    }

    #[test]
    fn haste2() {
        // Table read from a mouse.
        let table = vec![8, 0x1f, 2, 7, 0, 0xff, 0, 0, 0x0f, 0, 0, 0, 0xff, 0x1f, 0, 0xff, 0xff, 0, 0x3f, 0, 0, 0xff, 0, 0x7f, 0, 0xff, 0xff, 0xff];
        let mem = Two { table: [table.clone(), table], lod: [0; 2], light: [vec![6, 0x32], vec![6, 0x32]], bright: 255, keys: [vec![1, 8, 0x10, 1], vec![]], open: [false; 2] };
        let mut m = Sim::new(mem, two).mouse(Proto::HyperX(Haste2));
        for (id, v) in [("rate", json!(1000)), ("dpi_stage", json!(3)), ("dpi_1", json!(400)), ("dpi_5", json!(6400)), ("lod", json!(1)), ("light", json!(null)), ("brightness", json!(100)), ("battery", json!("50 %"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        let b = m.val(BUTTONS);
        assert_eq!((&b["4"]["n"], &b["6"]["n"]), (&json!("00010110"), &json!("00010120")));
        // The remapped button survives a change of DPI, and the saved profile keeps everything else of its own.
        m.sim.edit(|m| {
            m.table[1][0] = 0x10;
            m.table[1][8] = 0x17;
            m.keys[1] = vec![4, 0x20, 1, 0];
        });
        m.set("dpi_1", json!(26000)).unwrap();
        assert_eq!(m.val(BUTTONS)["4"]["n"], "00010110");
        m.sim.edit(|m| assert_eq!((&m.table[1][..10], &m.keys), (&[0x10, 0x1f, 2, 7, 2, 0xff, 0, 0, 0x17, 0][..], &[vec![1, 8, 0x10, 1], vec![4, 0x20, 1, 0]])));
        // Once it accepts them, the buttons are not touched.
        assert!(m.set("dpi_1", json!(400)).unwrap().iter().all(|b| b[0] != 0x20 || b[1] > 2 && b[1] != 5));
        m.sim.edit(|m| {
            m.table[0][1] = 3;
            m.table[0][13..15].fill(0xff);
        });
        m.set("stages", json!(4)).unwrap();
        assert_eq!((m.val("dpi_3"), m.val("dpi_4")), (json!(800), json!(3200)));
        // Without the saved profile nothing is written.
        m.sim.edit(|m| m.table[1][2] += 8);
        assert!(m.set("rate", json!(500)).is_err() && m.val("rate") == json!(1000));
        m.sim.edit(|m| m.table[1][2] -= 8);
        m.set(BUTTONS, json!({"4": {"n": "00010108"}, "6": {"n": "000300cd"}})).unwrap();
        m.sim.edit(|m| assert_eq!(m.keys, [vec![3, 0x20, 0xcd, 0], vec![3, 0x20, 0xcd, 0]]));
        for v in [json!({"effect": "static", "colors": ["#123456"], "speed": 1}), json!({"effect": "breathing", "colors": ["#12ff56"], "speed": 3}), json!({"effect": "spectrum", "colors": [], "speed": 2})] {
            m.set("light", v.clone()).unwrap();
            assert_eq!(m.val("light"), v);
        }
        m.round(&["light", "dpi_color_1", "dpi_color_2", "dpi_color_3", "dpi_color_4", "dpi_color_5"]);
    }

    /// Replies documented by dartctl.
    fn three(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        let x = &b[1..];
        let at = x[2] as usize;
        let r = match (x[0], x[1]) {
            (0x46, _) => vec![0x46, 0, 0, 1, m.awake as u8],
            (0x51, _) => vec![0x51, 0, 0, 3, 0x45, 0, 0x0f],
            (0x52, _) => [&[0x52, 0, 0, 0x11], &m.frames[..]].concat(),
            (0x53, _) => {
                let mut r = m.dpi.clone();
                let mask = r[5];
                for i in (0..5).filter(|i| mask >> i & 1 == 0) {
                    r[12 + 2 * i..14 + 2 * i].fill(0);
                }
                r
            }
            (0x54, _) => [&[0x54, 0, 0, 12], &m.buttons[..]].concat(),
            (op, sub) => {
                match (op, sub) {
                    (0xd0, 0) => m.rate = x[4],
                    (0xd2, z) => m.frames[(z >> 4) as usize * 10..][..10].copy_from_slice(&[&[x[2] >> 4, x[2] & 15, x[11], x[10]], &x[4..10]].concat()),
                    (0xd3, 0) => m.dpi[4] = x[4],
                    (0xd3, 1) => m.dpi[5] = x[4],
                    (0xd3, 2) if m.dpi[5] >> at & 1 != 0 => m.dpi[12 + 2 * at..14 + 2 * at].copy_from_slice(&x[4..6]),
                    (0xd3, 2 | 3) => {}
                    (0xd4, n) => m.buttons[3 * n as usize..][..3].copy_from_slice(&[x[2], x[4], x[5]]),
                    (0xde, 0xff) => m.saved = true,
                    c => panic!("command {c:02x?}"),
                }
                return vec![];
            }
        };
        vec![padded(&[0xff, 3], 64), padded(&r, 64)]
    }

    #[test]
    fn dart() {
        let dpi = padded(&[0x53, 0, 0, 0x21, 2, 0x0f, 2, 0, 0, 0x40, 1, 0, 0x10, 0, 0x20, 0, 0x40, 0, 0x40, 1], 64);
        let lamps = vec![2, 0, 0x32, 0x1e, 0, 0, 0xff, 0, 0, 0xff, 0, 0, 0x32, 0x1e, 0, 0, 0xff, 0, 0, 0xff];
        let mem = Mem { awake: true, dpi, buttons: vec![1; 18], rate: 0, warn: 0, frames: lamps, count: 0, saved: false };
        let mut m = Sim::new(mem, three).mouse(Proto::HyperX(Dart));
        for (id, v) in [("dpi_stage", json!(3)), ("stages", json!(4)), ("dpi_1", json!(800)), ("dpi_4", json!(16000)), ("dpi_color_1", Value::Null), ("rate", Value::Null), ("brightness", json!(30)), ("light_logo", json!({"effect": "breathing", "colors": ["#0000ff"], "speed": 2})), ("battery", json!("69 %"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!((&m.val(BUTTONS)["1"]["n"], &m.val(BUTTONS)["4"]["n"]), (&json!("00010001"), &json!("00010005")));
        let sent = m.set(BUTTONS, json!({"5": {"n": "00030000"}})).unwrap();
        assert_eq!((&sent[sent.len() - 2][1..7], &sent[sent.len() - 1][1..3]), (&[0xd4, 4, 3, 2, 0, 4][..], &[0xde, 0xff][..]));
        m.set("brightness", json!(70)).unwrap();
        m.sim.edit(|m| assert_eq!(m.frames[10..], [0, 0, 0x32, 70, 0, 0, 0xff, 0, 0, 0xff]));
        // A new stage takes the last good one, once enabled.
        m.set("stages", json!(5)).unwrap();
        assert_eq!(m.val("dpi_5"), json!(16000));
        m.set("light_wheel", json!({"effect": "static", "colors": ["#010203"]})).unwrap();
        m.sim.edit(|m| assert_eq!((&m.frames[10..17], m.saved), (&[0, 0, 0, 70, 1, 2, 3][..], true)));
        m.round(&["light_logo", "light_wheel", "rate", "dpi_color_1", "dpi_color_2", "dpi_color_3", "dpi_color_4", "dpi_color_5"]);
        m.sim.edit(|m| m.awake = false);
        assert!(m.fails());
    }

    /// Slot tables, brightness, light mode, and colors received.
    type Saga = ([Vec<u8>; 2], [u8; 2], [Vec<u8>; 2], Vec<[u8; 3]>);

    fn four(m: &mut Saga, b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!(b.len(), 64);
        let slot = (b[2] & 1) as usize;
        let mut says = [b[0], b[1]];
        let r = match says {
            [0x52, 1] => vec![0x53, 1, 1],
            // Captured by pulsefire-saga-pro-control.
            [0x50, 2] => vec![0x51, 2, 0x64, 2, 0x17, 0, 0xd3, 0x10, 1, 0, 0x0a],
            [0x32, 2] => [&[0x33, 2], &m.0[slot][..]].concat(),
            [0x40, 2] => vec![0x41, 2, m.1[0]],
            [0x42, 3] => [&[0x41, 3], &m.2[0][..]].concat(),
            [0x32, 1] => {
                m.0[slot] = b[4..32].to_vec();
                vec![]
            }
            [0x40, 1] => {
                m.1[slot] = b[4];
                vec![]
            }
            [0x42, 2] => {
                m.2[slot] = b[4..6].to_vec();
                says = [0x44, 4];
                vec![]
            }
            [0x44, 3] => {
                assert_eq!(b[2..4], [b[3], b[2]]);
                m.3.clear();
                vec![]
            }
            [0x44, 4] => {
                assert_eq!(b[2] as usize, m.3.len());
                m.3.push([b[4], b[5], b[6]]);
                vec![0x45, 4, b[2], 0]
            }
            c => panic!("command {c:02x?}"),
        };
        vec![padded(&[&[0xff, 1], &[7; 12][..], &says].concat(), 64), padded(&r, 64)]
    }

    #[test]
    fn saga_pro() {
        let table = vec![8, 0x0f, 1, 7, 0, 0xff, 0, 0, 0x0f, 0, 0, 0, 0xff, 0x1f, 0, 0xff, 0xff, 0, 0x3f, 0, 0, 0xff, 0, 0x7f, 0, 0xff, 0xff, 0xff];
        let mut saved = table.clone();
        saved[3] = 0x1f;
        let mut m = Sim::new(([table, saved], [255; 2], [vec![4, 50], vec![4, 50]], vec![]), four).mouse(Proto::HyperX(SagaPro(true)));
        for (id, v) in [("rate", json!(1000)), ("stages", json!(4)), ("dpi_stage", json!(2)), ("dpi_2", json!(800)), ("dpi_color_2", json!({"effect": "static", "colors": ["#0000ff"]})), ("brightness", json!(100)), ("battery", json!("100 %")), ("light", json!({"effect": "spectrum", "colors": [], "speed": 2}))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        m.set("rate", json!(4000)).unwrap();
        // The saved profile keeps its own stages.
        m.sim.edit(|m| assert_eq!((m.0[0][0], m.0[0][3], m.0[1][0], m.0[1][3]), (2, 7, 2, 0x1f)));
        m.set("light", json!({"effect": "breathing", "colors": ["#ff8000"], "speed": 3})).unwrap();
        m.sim.edit(|m| assert_eq!((&m.2, m.3.len(), m.3[0], m.3[40]), (&[vec![6, 80], vec![6, 80]], 80, [0; 3], [255, 128, 0])));
        assert_eq!(m.val("light"), Value::Null);
        m.set("light", json!({"effect": "off", "colors": []})).unwrap();
        assert_eq!(m.val("light")["effect"], "off");
        m.round(&["light", "dpi_color_1", "dpi_color_2", "dpi_color_3", "dpi_color_4", "dpi_color_5"]);
    }
}
