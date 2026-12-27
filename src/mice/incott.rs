// SPDX-FileCopyrightText: 2026 HeHaoren and contributors
// SPDX-FileCopyrightText: 2026 magnum-qin
// SPDX-FileCopyrightText: 2026 Mastergap
// SPDX-FileCopyrightText: 2026 Livvaa
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Incott mice and the AULA SC900 Pro, wired or through their receiver. From incott-mouse-driver, incott-mouse-tui and
//! AULA Toolkit. Macros are left out: the mouse does not return them.

use super::{compx::battery, *};

/// By their code.
const HZ: [u16; 7] = [1000, 500, 250, 125, 8000, 4000, 2000];
const SLEEPS: [u16; 18] = [10, 20, 30, 60, 120, 180, 240, 300, 360, 420, 480, 540, 600, 660, 720, 780, 840, 900];
/// Id, name and number of the sensor command.
const TOGGLES: [(&str, &str, u8); 3] = [("ripple", "Ripple control", 2), ("angle_snap", "Angle snapping", 3), ("motion_sync", "Motion Sync", 4)];

const RATE: u8 = 1;
const STAGE: u8 = 2;
const LEVEL: u8 = 3;
const SENSOR: u8 = 4;
const TIMES: u8 = 5;
const BUTTON: u8 = 6;
const RECEIVER: u8 = 8;
const STATUS: u8 = 9;
const MODEL: u8 = 0x0f;

/// What `heard` keeps for the AULA, which has the settings commands in reverse order.
const AULA: u8 = 3;

const LEFT: u32 = 0x00f0_0001;
const ACTIONS: [Act; 25] = [
    (LEFT, "Left click"), (0x00f1_0001, "Right click"), (0x00f2_0001, "Middle click"), (0x00f3_0001, "Back"), (0x00f4_0001, "Forward"), (0x0003_0007, "Cycle DPI"), (0x0001_0007, "DPI up"), (0x0002_0007, "DPI down"),
    (0x00cd_0003, "Play/pause"), (0x00b7_0003, "Stop"), (0x00b6_0003, "Previous track"), (0x00b5_0003, "Next track"), (0x00e9_0003, "Volume up"), (0x00ea_0003, "Volume down"), (0x00e2_0003, "Mute"), (0x0183_0003, "Media player"),
    (0x018a_0003, "Mail"), (0x0192_0003, "Calculator"), (0x0194_0003, "My computer"), (0x0223_0003, "Browser"), (0x0227_0003, "Browser refresh"), (0x0225_0003, "Browser forward"), (0x0224_0003, "Browser back"),
    (0x0221_0003, "Browser search"), (0, "Disabled"),
];
const SLOTS: [&str; 6] = ["Left", "Right", "Wheel", "Back", "Forward", "DPI button"];
/// Not a code of the mouse, which stores a key in one way and a key with modifiers in another.
const KEYS: u16 = 0x7000;

fn code(raw: u32) -> u32 {
    let key = (KEYS as u32) << 16;
    match raw.to_be_bytes() {
        [0, 0, k @ usages::MODIFIERS..=0xe7, 0x80] => key | 0x100 << (k - usages::MODIFIERS),
        [0, 0, k @ 1..=255, 0x80] => key | k as u32,
        [0, k @ 1..=255, mods @ 1..=255, 0] => key | (mods as u32) << 8 | k as u32,
        _ => raw,
    }
}

fn raw(code: u32) -> Result<u32> {
    match code.to_be_bytes() {
        [0x70, 0, 0, key] => Ok((key as u32) << 8 | 0x80),
        [0x70, 0, mods, 0] if mods.is_power_of_two() => Ok(((usages::MODIFIERS + mods.trailing_zeros() as u8) as u32) << 8 | 0x80),
        [0x70, 0, _, 0] => invalid("a key is required besides the modifiers"),
        [0x70, 0, mods, key] => Ok((key as u32) << 16 | (mods as u32) << 8),
        _ => Ok(code),
    }
}

fn is_aula(d: &Dev) -> bool {
    d.heard.get().0 == AULA
}

fn wire(d: &Dev, cmd: u8) -> u8 {
    if is_aula(d) && matches!(cmd, RATE..=TIMES) { 0x0e - cmd } else { cmd }
}

/// The answer repeats the command and, in those that have it, which of its values it is.
fn get(d: &Dev, cmd: u8, which: Option<u8>) -> Result<Vec<u8>> {
    let ask = [9, wire(d, cmd) | 0x80, which.unwrap_or(0)];
    d.set(&ask, 9)?;
    for _ in 0..20 {
        d.port().pause(30);
        let b = d.get(9, 9, 9)?;
        if b[1] == ask[1] && which.is_none_or(|w| b[2] == w) {
            return Ok(b);
        }
    }
    Err(Error::Offline)
}

fn put(d: &Dev, which: Option<u8>, data: &[u8]) -> Result<()> {
    d.set(&[&[9, wire(d, data[0])], &data[1..]].concat(), 9)?;
    d.port().pause(100);
    if get(d, data[0], which)?[2..].starts_with(&data[1..]) { Ok(()) } else { rejected("the mouse did not store the change") }
}

/// Whether it reaches 8000 Hz and whether the sensor is the PAW3950.
fn model(d: &Dev, air: bool) -> Result<(bool, bool)> {
    let b = get(d, MODEL, None)?;
    d.heard.set((b[2], false));
    match b[2] {
        AULA => Ok((air && b[4] == 2, b[5..7].contains(&0xf1))),
        1 => Ok((air && b[4] == 2, b[if air { 6 } else { 5 }] == 0xf1)),
        _ => rejected("unknown mouse model"),
    }
}

fn stages(d: &Dev) -> Result<(u8, u8)> {
    let b = get(d, LEVEL, None)?;
    if (1..=6).contains(&b[2]) && b[3] < b[2] { Ok((b[2], b[3])) } else { rejected("the DPI stages do not have the expected format") }
}

fn level(d: &Dev, n: u8, active: u8) -> Result<()> {
    // The AULA also keeps the effect of the DPI light there.
    let rest = if is_aula(d) { get(d, LEVEL, None)?[4..7].to_vec() } else { vec![] };
    put(d, None, &[&[LEVEL, n, active], &rest[..]].concat())
}

fn codes(d: &Dev) -> Result<Vec<u32>> {
    (0..SLOTS.len() as u8).map(|i| get(d, BUTTON, Some(i)).map(|b| code(u32::from_le_bytes([b[3], b[4], b[5], b[6]])))).collect()
}

pub(super) fn read(d: &Dev, air: bool) -> Result<Vec<Setting>> {
    let (fast, new) = model(d, air)?;
    let mut hz: Vec<u16> = HZ.into_iter().filter(|h| fast || *h <= 1000).collect();
    hz.sort_unstable();
    let now = get(d, RATE, None)?[2] as usize;
    let mut s = vec![known(rate(&hz), HZ.get(now).copied().unwrap_or(0))];
    let aula = is_aula(d);
    let (n, active) = stages(d)?;
    s.push(known(span("stages", STAGES, "Number of stages", 1, 6, 1, ""), n));
    s.push(known(nth("dpi_stage", STAGES, "Active stage", n), active + 1));
    for i in 0..n {
        let dpi = (word(&get(d, STAGE, Some(i))?, 3) as u32 + 1) * 50;
        s.push(known(stage(i as usize, 50, if aula { 30000 } else if new { 45000 } else { 32000 }, 50), dpi));
    }
    let lods = if new || aula { [(2, "0.7 mm"), (0, "1 mm"), (1, "2 mm")] } else { [(0, "0.7 mm"), (1, "1 mm"), (2, "2 mm")] };
    let modes = if aula { [(0, "Low power"), (1, "Corded"), (2, "High performance")] } else { [(1, "Low power"), (2, "Standard"), (3, "Competitive")] };
    for (id, label, which, o) in [("lod", "Lift-off distance", 1, lods), ("sensor", "Sensor mode", 5, modes)] {
        let pick = Kind::Choice { options: o.map(|o| opt(o.0, o.1)).into() };
        s.push(known(unread(id, PERFORMANCE, label, pick, ""), get(d, SENSOR, Some(which))?[3]));
    }
    for (id, label, which) in TOGGLES {
        s.push(with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), get(d, SENSOR, Some(which))?[3] != 0));
    }
    s.push(known(span("debounce", PERFORMANCE, "Debounce time", 0, 30, 1, " ms"), get(d, TIMES, Some(1))?[3]));
    s.push(known(doze(&SLEEPS), word(&get(d, TIMES, Some(3))?, 3)));
    let mut o = actions(&ACTIONS);
    o.extend(key_actions(KEYS));
    s.push(buttons(&SLOTS, o, ALONE, "7000", &[codes(d)?]));
    if aula {
        // It says its battery level only on its own, and nothing about the receiver light.
        return Ok(s);
    }
    if fast {
        s.push(known(choice("dongle_light", LIGHT, "Receiver light", &["Connection", "Battery level", "Low battery only"]), get(d, RECEIVER, None)?[2]));
    }
    // Many receivers always answer 0 here, and only say it on their own from time to time.
    let level = get(d, STATUS, None)?[2];
    if level != 0 {
        s.push(battery(level & 0x7f, level > 0x7f));
    }
    Ok(s)
}

pub(super) fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let sensor = |which| put(d, Some(which), &[SENSOR, which, n]);
    if let Some(t) = TOGGLES.iter().find(|t| t.0 == id) {
        return sensor(t.2);
    }
    match id {
        "rate" => put(d, None, &[RATE, HZ.iter().position(|h| *h == i.n).unwrap_or(0) as u8]),
        "stages" => level(d, n, stages(d)?.1.min(n - 1)),
        "dpi_stage" => level(d, stages(d)?.0, n - 1),
        "lod" => sensor(1),
        "sensor" => {
            if n == 3 && !matches!(get(d, RATE, None)?[2], 0..=3) {
                return invalid("this mode needs a polling rate of 1000 Hz or less");
            }
            sensor(5)
        }
        "debounce" => put(d, Some(1), &[TIMES, 1, n]),
        "sleep" => put(d, Some(3), &[&[TIMES, 3], &i.n.to_le_bytes()[..]].concat()),
        "dongle_light" => put(d, None, &[RECEIVER, n]),
        BUTTONS => {
            let mut now = [codes(d)?];
            let order = remap(&mut now, i, LEFT)?;
            let list = order.iter().map(|o| Ok((o.1 as u8, raw(o.2)?))).collect::<Result<Vec<_>>>()?;
            for (at, code) in list {
                put(d, Some(at), &[&[BUTTON, at], &code.to_le_bytes()[..]].concat())?;
            }
            Ok(())
        }
        _ => {
            let Some(at) = place(&DPI, id).filter(|at| *at < 6) else { return invalid("unknown setting") };
            if is_aula(d) {
                return put(d, Some(at as u8), &[&[STAGE, at as u8], &(i.n / 50 - 1).to_le_bytes()[..]].concat());
            }
            let mut b = get(d, STAGE, Some(at as u8))?;
            b[1] = STAGE;
            b[3..5].copy_from_slice(&(i.n / 50 - 1).to_le_bytes());
            // Both axes; what follows the DPI is a color that no light uses.
            b[8] = 0;
            put(d, Some(at as u8), &b[1..8])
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
        regs: BTreeMap<(u8, u8), Vec<u8>>,
        keeps: bool,
        asleep: bool,
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 9 && b[0] == 9);
        let which = if matches!(b[1] & 0x7f, 2 | 4 | 5 | 6 | 9 | 0x0a | 0x0c) && !(b[1] & 0x7f == 9 && m.regs.contains_key(&(9, 0))) { b[2] } else { 0 };
        let at = (b[1] & 0x7f, which);
        if b[1] < 0x80 {
            if m.keeps {
                m.regs.insert(at, b[2..].to_vec());
            }
            return vec![];
        }
        if m.asleep {
            return vec![vec![9, 0, 0, 0, 0, 0, 0, 0, 0]; 10];
        }
        // The first one arrives while it is still busy.
        vec![vec![9, 0, 0, 0, 0, 0, 0, 0, 0], padded(&[&[9, b[1]], &m.regs[&at][..]].concat(), 9)]
    }

    fn mouse(air: bool) -> SimMouse<Mem> {
        let mut regs = BTreeMap::from([
            ((1, 0), vec![0]), ((3, 0), vec![6, 2]), ((4, 1), vec![1, 1]), ((4, 2), vec![2, 0]), ((4, 3), vec![3, 0]), ((4, 4), vec![4, 1]), ((4, 5), vec![5, 2]), ((5, 1), vec![1, 8]), ((5, 3), vec![3, 0x3c]), ((8, 0), vec![1]),
        ]);
        // Real answers of a G24 Pro, through its receiver and wired.
        regs.insert((0x0f, 0), if air { vec![1, 3, 2, 0xf0, 0xf1, 0, 0] } else { vec![1, 3, 0, 0xf1, 0, 0, 0] });
        regs.insert((9, 0), if air { vec![0, 0, 0, 0, 0, 0, 0x5a] } else { vec![0x61, 2, 0, 2, 0, 0, 0x5a] });
        for (i, hw) in [7u16, 15, 31, 47, 63, 127].into_iter().enumerate() {
            regs.insert((2, i as u8), [&[i as u8], &hw.to_le_bytes()[..], &[1, 2, 3, 0]].concat());
        }
        for (i, code) in [LEFT, 0x00f1_0001, 0x00f2_0001, 0x00f3_0001, 0x0480, 0x0003_0007].into_iter().enumerate() {
            regs.insert((6, i as u8), [&[i as u8], &code.to_le_bytes()[..], &[0, 0]].concat());
        }
        Sim::new(Mem { regs, keeps: true, asleep: false }, answer).mouse(Proto::Incott(air))
    }

    #[test]
    fn incott() {
        mouse(false).round(&[]);
        let mut m = mouse(true);
        assert_eq!((m.val("dpi_3"), m.val("lod"), m.val("sleep"), m.val("dongle_light")), (json!(1600), json!(1), json!(60), json!(1)));
        assert!(!m.has("battery") && !mouse(false).has("dongle_light") && mouse(false).set("rate", json!(8000)).is_err());
        assert_eq!(mouse(false).val("battery"), "97 %");
        let sent = |s: Vec<Vec<u8>>| s.into_iter().filter(|b| b[1] < 0x80).collect::<Vec<_>>();
        assert_eq!(sent(m.set("dpi_2", json!(45000)).unwrap()), [[9, 2, 1, 0x83, 3, 1, 2, 3, 0]]);
        assert_eq!(sent(m.set("stages", json!(2)).unwrap()), [[9, 3, 2, 1, 0, 0, 0, 0, 0]]);
        assert_eq!(sent(m.set("sleep", json!(600)).unwrap()), [[9, 5, 3, 0x58, 2, 0, 0, 0, 0]]);
        assert_eq!(m.val(BUTTONS)["5"]["n"], "70000004");
        assert_eq!(sent(m.set(BUTTONS, json!({"5": {"n": "70000104"}})).unwrap()), [[9, 6, 4, 0, 1, 4, 0, 0, 0]]);
        assert_eq!(m.val(BUTTONS)["5"]["n"], "70000104");
        assert_eq!(sent(m.set(BUTTONS, json!({"5": {"n": "70000200"}})).unwrap()), [[9, 6, 4, 0x80, 0xe1, 0, 0, 0, 0]]);
        assert!(m.set(BUTTONS, json!({"1": {"n": "00000000"}})).is_err() && m.set(BUTTONS, json!({"2": {"n": "70000300"}})).is_err());
        assert_eq!(sent(m.set("rate", json!(8000)).unwrap()), [[9, 1, 4, 0, 0, 0, 0, 0, 0]]);
        assert_eq!(sent(m.set("dongle_light", json!(2)).unwrap()), [[9, 8, 2, 0, 0, 0, 0, 0, 0]]);
        assert!(m.set("sensor", json!(3)).is_err() && m.set("sensor", json!(1)).is_ok());
        // Real identity of an SC900 Pro. Rate, stages, sensor and times go in 0x0d, 0x0b, 0x0a and 9.
        let mut a = mouse(true);
        a.sim.edit(|s| {
            s.regs = s.regs.iter().map(|(at, v)| ((if at.0 < 6 { 0x0e - at.0 } else { at.0 }, at.1), v.clone())).filter(|(at, _)| at.0 != 8 && *at != (9, 0)).collect();
            s.regs.insert((0x0f, 0), vec![3, 0x0c, 2, 0xf0, 0xf0]);
            s.regs.insert((0x0b, 0), vec![6, 2, 1, 1, 2]);
        });
        a.round(&[]);
        assert_eq!((a.val("rate"), a.val("dpi_3"), a.val("sleep"), a.has("battery"), a.has("dongle_light")), (json!(8000), json!(30000), json!(900), false, false));
        assert_eq!(sent(a.set("rate", json!(1000)).unwrap()), [[9, 0x0d, 0, 0, 0, 0, 0, 0, 0]]);
        assert_eq!(sent(a.set("dpi_2", json!(1600)).unwrap()), [[9, 0x0c, 1, 31, 0, 0, 0, 0, 0]]);
        assert_eq!(sent(a.set("dpi_stage", json!(2)).unwrap()), [[9, 0x0b, 6, 1, 1, 1, 2, 0, 0]]);
        assert_eq!(sent(a.set("debounce", json!(4)).unwrap()), [[9, 9, 1, 4, 0, 0, 0, 0, 0]]);
        assert!(a.set("sensor", json!(3)).is_err());
        // Some ignore 0.7 mm without saying so.
        m.sim.edit(|s| s.keeps = false);
        assert!(m.set("lod", json!(2)).is_err());
        m.sim.edit(|s| s.asleep = true);
        assert!(m.fails());
    }
}
