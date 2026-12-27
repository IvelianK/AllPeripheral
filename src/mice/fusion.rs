// SPDX-FileCopyrightText: 2026 Packerlschupfer
// SPDX-FileCopyrightText: 2026 D3m0nZOnFire
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Pulsar X2, X2H, X2A, X3, Xlite and Xlite v4, the ones used by the Fusion 2 app, wired or through their receiver.

use super::{compx::battery, *};

pub struct Body {
    pid: u16,
    max: u16,
    step: u16,
    profiles: u8,
    /// Lift-off distance is in tenths of a millimeter; otherwise in levels.
    tenths: bool,
    /// Reports the battery and has a sleep timer.
    pub power: bool,
    buttons: &'static [(u8, &'static str)],
}

#[derive(Clone, Copy)]
pub enum Variant {
    Wired(&'static Body),
    /// Receiver with its maximum polling rate. It must be asked which mouse it has.
    Receiver(u16),
}

const RIGHT_HANDED: &[(u8, &str)] = &[(1, "Left"), (2, "Right"), (3, "Wheel"), (4, "Back"), (5, "Forward"), (0x0b, "DPI button")];
const BOTH_HANDS: &[(u8, &str)] =
    &[(1, "Left"), (2, "Right"), (3, "Wheel"), (4, "Left rear"), (5, "Left front"), (6, "Right rear"), (7, "Right front"), (0x0b, "DPI button")];
pub const X3: Body = Body { pid: 0x3409, max: 32000, step: 10, profiles: 6, tenths: true, power: true, buttons: RIGHT_HANDED };
pub const X3_LHD: Body = Body { pid: 0x3410, ..X3 };
pub const XLITE_V4: Body = Body { pid: 0x3401, power: false, ..X3 };
pub const X2A: Body = Body { pid: 0x1404, max: 26000, step: 100, profiles: 5, tenths: false, power: false, buttons: BOTH_HANDS };
/// Also the X2H, 1403.
pub const X2: Body = Body { pid: 0x1402, buttons: RIGHT_HANDED, ..X2A };
pub const XLITE: Body = Body { pid: 0x1401, step: 50, ..X2 };

const HZ: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
const LEFT: u32 = 0x0001_0100;
const COMBO: &str = "0002";
/// Type and two values.
const ACTIONS: [Act; 22] = [
    (LEFT, "Left click"), (0x0001_0200, "Right click"), (0x0001_0300, "Middle click"), (0x0001_0400, "Back"), (0x0001_0500, "Forward"), (0x000e_0100, "Double click"), (0x0003_0100, "Scroll up"), (0x0003_ff00, "Scroll down"),
    (0x0009_0300, "Cycle DPI"), (0x0009_0100, "DPI up"), (0x0009_0200, "DPI down"), (0x0008_0300, "Next profile"), (0x0008_0400, "Previous profile"), (0x000d_cd00, "Play/pause"), (0x000d_b500, "Next track"),
    (0x000d_b600, "Previous track"), (0x000d_b700, "Stop"), (0x000d_e200, "Mute"), (0x000d_e900, "Volume up"), (0x000d_ea00, "Volume down"), (0x000d_9201, "Calculator"), (0, "Disabled"),
];

/// Group, register and length of each value.
type Reg = [u8; 3];
const RATE: Reg = [1, 9, 2];
const PAIRED: Reg = [1, 4, 4];
const PROFILES: Reg = [2, 6, 1];
const BUTTON: Reg = [4, 1, 6];
const STAGES_READ: Reg = [5, 4, 0x15];
const STAGES_WRITE: Reg = [5, 4, 0x21];
const LOD: Reg = [7, 2, 3];
const LEVEL: Reg = [8, 1, 1];
const CHARGING: Reg = [8, 3, 1];
const SLEEP: Reg = [8, 5, 3];
const TOGGLES: [(&str, &str, Reg); 3] = [("motion_sync", "Motion Sync", [7, 5, 2]), ("angle_snap", "Angle snapping", [7, 4, 2]), ("ripple", "Ripple control", [7, 3, 2])];
const DEBOUNCE: Reg = [4, 3, 3];

/// Their registers have no profile.
pub(super) fn common(id: &str) -> bool {
    matches!(id, "rate" | "debounce" | "sleep") || TOGGLES.iter().any(|t| t.0 == id)
}

fn frame(r: Reg, profile: u8, data: &[u8]) -> Vec<u8> {
    let mut b = padded(&[&[0, 0, r[0], r[1], r[2], 0, 0, profile], data].concat(), 65);
    let sum = b.iter().map(|x| *x as u16).sum::<u16>();
    b[63..].copy_from_slice(&sum.to_le_bytes());
    b
}

/// The receiver answers over the radio: meanwhile it returns the request prefixed with a 2.
/// A lost request leaves another response visible, and only then is it repeated.
fn call(d: &Dev, r: Reg, profile: u8, data: &[u8]) -> Result<Vec<u8>> {
    let b = frame(r, profile, data);
    d.set(&b, 65)?;
    let mut lost = 0;
    for _ in 0..100 {
        d.port().pause(12);
        let r = d.get(0, 65, 12)?;
        let indexed = b[2..4] == [BUTTON[0], BUTTON[1] | 0x80];
        // The 8K receiver answers this one with the header of the previous request.
        let paired = b[2..4] == [PAIRED[0], PAIRED[1] | 0x80] && r[1] == 1 && word(&r, 7) == 0x3710;
        let echo = r[2..4] == b[2..4] && (profile == 0 || r[7] == profile) && (!indexed || r[8] == b[8]);
        match r[1] {
            1 if echo || paired => return Ok(r[1..].to_vec()),
            3 if echo => return rejected("the mouse rejected the command"),
            5 if echo => return Err(Error::Offline),
            2 if echo => lost = 0,
            _ => lost += 1,
        }
        if lost == 8 {
            lost = 0;
            d.set(&b, 65)?;
        }
    }
    Err(Error::Offline)
}

fn get(d: &Dev, r: Reg, profile: u8, data: &[u8]) -> Result<Vec<u8>> {
    call(d, [r[0], r[1] | 0x80, r[2]], profile, data)
}

fn put(d: &Dev, r: Reg, profile: u8, data: &[u8]) -> Result<()> {
    call(d, r, profile, data)?;
    d.port().pause(30);
    Ok(())
}

fn body(d: &Dev, v: Variant) -> Result<&'static Body> {
    match v {
        Variant::Wired(b) => Ok(b),
        Variant::Receiver(_) => {
            let r = get(d, PAIRED, 0, &[])?;
            let pid = word(&r, 8);
            let found = [&X3, &X3_LHD, &XLITE_V4, &X2A].into_iter().find(|b| word(&r, 6) == 0x3710 && b.pid == pid);
            found.map_or_else(|| rejected("the receiver has an unknown mouse paired"), Ok)
        }
    }
}

fn active(d: &Dev, m: &Body) -> Result<u8> {
    match get(d, PROFILES, 0, &[])?[6] {
        p if (1..=m.profiles).contains(&p) => Ok(p),
        _ => rejected("unknown profile"),
    }
}

/// Active stage, how many there are and, for each, its number and both axes.
fn stages(d: &Dev, profile: u8) -> Result<Vec<u8>> {
    let r = get(d, STAGES_READ, profile, &[])?;
    let (now, n) = (r[7], r[8] as usize);
    if r.len() < 9 + 6 * 5 || !(1..=6).contains(&n) || !(1..=n as u8).contains(&now) || (0..n).any(|i| r[9 + 5 * i] != i as u8 + 1) {
        return rejected("the DPI stages do not have the expected format");
    }
    Ok(r[7..9 + 5 * n].to_vec())
}

fn codes(d: &Dev, m: &Body, profile: u8) -> Result<Vec<u32>> {
    m.buttons.iter().map(|(id, _)| get(d, BUTTON, profile, &[*id, 0xff]).map(|r| u32::from_be_bytes([0, r[8], r[9], r[10]]))).collect()
}

fn lod(m: &Body) -> Setting {
    let o: &[(u8, &str)] = if m.tenths { &[(7, "0.7 mm"), (10, "1 mm"), (20, "2 mm")] } else { &[(0, "1 mm"), (1, "2 mm")] };
    unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: o.iter().map(|o| opt(o.0, o.1)).collect() }, "")
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let m = body(d, v)?;
    let p = active(d, m)?;
    let max = if let Variant::Receiver(hz) = v { hz } else { 1000 };
    let hz: Vec<u16> = HZ.into_iter().filter(|h| *h <= max).collect();
    let mut s = vec![profile(m.profiles, p)];
    let now = get(d, RATE, 0, &[])?[7];
    s.push(match HZ.iter().position(|_| now.is_power_of_two()).and_then(|_| HZ.get(now.trailing_zeros() as usize)) {
        Some(h) => known(rate(&hz), *h),
        None => rate(&hz),
    });
    let b = stages(d, p)?;
    s.push(known(nth("dpi_stage", STAGES, "Active stage", b[1]), b[0]));
    s.extend((0..b[1] as usize).map(|i| known(stage(i, 100, m.max, m.step), word(&b, 3 + 5 * i))));
    let r = get(d, LOD, p, &[])?;
    s.push(match (m.tenths, r[7]) {
        (true, 2) => known(lod(m), r[8]),
        (true, _) => lod(m),
        (false, level) => known(lod(m), level),
    });
    for (id, label, reg) in TOGGLES {
        s.push(with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), get(d, reg, 0, &[])?[7] != 0));
    }
    s.push(known(span("debounce", PERFORMANCE, "Debounce time", 0, 20, 1, " ms"), get(d, DEBOUNCE, 0, &[])?[7]));
    if m.power {
        s.push(known(span("sleep", "Power", "Sleep", 30, 900, 30, " s"), word(&get(d, SLEEP, 0, &[])?, 7)));
    }
    let names: Vec<_> = m.buttons.iter().map(|b| b.1).collect();
    let mut o = actions(&ACTIONS);
    o.extend(key_actions(2).filter(|a| !a.value.ends_with("00")));
    s.push(buttons(&names, o, ALONE, COMBO, &[codes(d, m, p)?]));
    if m.power {
        s.push(battery(get(d, LEVEL, 0, &[])?[6], get(d, CHARGING, 0, &[])?[6] != 0));
    }
    Ok(s)
}

/// The battery alone, asked as in `read`, after what says there that the mouse is awake. Empty if it has none.
pub(super) fn charge(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let m = body(d, v)?;
    if !m.power {
        return Ok(vec![]);
    }
    Ok(vec![profile(m.profiles, active(d, m)?), battery(get(d, LEVEL, 0, &[])?[6], get(d, CHARGING, 0, &[])?[6] != 0)])
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    if let Some(t) = TOGGLES.iter().find(|t| t.0 == id) {
        return put(d, t.2, 0, &[n]);
    }
    let m = body(d, v)?;
    match id {
        "profile" => return put(d, PROFILES, n, &[]),
        "rate" => return put(d, RATE, 0, &[1 << HZ.iter().position(|h| *h == i.n).unwrap_or(3)]),
        "debounce" => return put(d, DEBOUNCE, 0, &[n]),
        "sleep" => return put(d, SLEEP, 0, &i.n.to_le_bytes()),
        _ => {}
    }
    let p = active(d, m)?;
    match id {
        "lod" => put(d, LOD, p, &if m.tenths { [2, n] } else { [n, n] }),
        BUTTONS => {
            let mut now = [codes(d, m, p)?];
            let order = remap(&mut now, i, LEFT)?;
            if i.buttons.iter().any(|b| b.2 >> 16 == 2 && b.2 & 0xff == 0) {
                return invalid("a key is required besides the modifiers");
            }
            for (_, at, code) in &order {
                let [_, kind, a, c] = code.to_be_bytes();
                put(d, BUTTON, p, &[m.buttons[*at].0, kind, a, c])?;
            }
            Ok(())
        }
        _ => {
            let mut b = stages(d, p)?;
            match place(&DPI, id).filter(|at| *at < b[1] as usize) {
                Some(at) => {
                    let at = 3 + 5 * at;
                    let split = b[at..at + 2] != b[at + 2..at + 4];
                    b[at..at + 2].copy_from_slice(&i.n.to_le_bytes());
                    if !split {
                        b[at + 2..at + 4].copy_from_slice(&i.n.to_le_bytes());
                    }
                }
                None if id == "dpi_stage" && n <= b[1] => b[0] = n,
                None => return invalid("unknown setting"),
            }
            put(d, STAGES_WRITE, p, &b)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};
    use std::collections::BTreeMap;

    #[derive(Clone)]
    struct Pulsar {
        regs: BTreeMap<(u8, u8, u8, u8), Vec<u8>>,
        profile: u8,
        paired: u16,
        lose: usize,
        asleep: bool,
    }

    fn answer(m: &mut Pulsar, b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!((b.len(), word(b, 63)), (65, b[..63].iter().map(|x| *x as u16).sum()));
        let reply = |status: u8, data: &[u8]| padded(&[&[0, status, b[2], b[3], b[4], 0, 0], data].concat(), 65);
        let same = &b[7..60];
        if m.asleep {
            return vec![reply(5, same)];
        }
        if m.lose > 0 {
            m.lose -= 1;
            return vec![vec![0, 1, 9, 9, 9, 0, 0, 0, 0, 0, 0, 0, 0]; 8];
        }
        let (group, reg, p) = (b[2], b[3] & 0x7f, b[7]);
        let index = if (group, reg) == (4, 1) { b[8] } else { 0 };
        if b[3] < 0x80 {
            match (group, reg) {
                (2, 6) => m.profile = p,
                (4, 1) => drop(m.regs.insert((4, 1, p, index), b[8..12].to_vec())),
                _ => drop(m.regs.insert((group, reg, p, 0), b[8..40].to_vec())),
            }
            return vec![reply(2, same), reply(1, same)];
        }
        let data = match (group, reg) {
            (1, 4) => [&[0x10, 0x37], &m.paired.to_le_bytes()[..]].concat(),
            (2, 6) => vec![m.profile],
            (8, 1) => vec![73],
            (8, 3) => vec![1],
            _ => [&[p][..], m.regs.get(&(group, reg, p, index)).unwrap_or_else(|| panic!("{group:02x} {reg:02x} {p}"))].concat(),
        };
        // The 8K one answers 01/84 with another header.
        if (group, reg) == (1, 4) { vec![padded(&[&[0, 1, 1, 0x87, 4, 0, 0], &data[..]].concat(), 65)] } else { vec![reply(2, same), reply(1, &data)] }
    }

    fn mouse(v: Variant) -> SimMouse<Pulsar> {
        let mut regs = BTreeMap::from([((1, 9, 0, 0), vec![8]), ((4, 3, 0, 0), vec![3]), ((8, 5, 0, 0), vec![0x2c, 1])]);
        for r in [3, 4, 5] {
            regs.insert((7, r, 0, 0), vec![0]);
        }
        for p in 1..=6 {
            regs.insert((5, 4, p, 0), padded(&[2, 3, 1, 0x90, 1, 0x90, 1, 2, 0x20, 3, 0x20, 3, 3, 0x40, 6, 0x80, 12], 40));
            regs.insert((7, 2, p, 0), if matches!(v, Variant::Wired(b) if !b.tenths) { vec![0, 0] } else { vec![2, 10] });
            for (id, code) in [(1, [1, 1, 0]), (2, [1, 2, 0]), (3, [1, 3, 0]), (4, [1, 4, 0]), (5, [1, 5, 0]), (6, [1, 4, 0]), (7, [1, 5, 0]), (0x0b, [9, 3, 0])] {
                regs.insert((4, 1, p, id), [&[id], &code[..]].concat());
            }
        }
        Sim::new(Pulsar { regs, profile: 1, paired: 0x3409, lose: 0, asleep: false }, answer).mouse(Proto::Fusion(v))
    }

    #[test]
    fn all_variants() {
        for v in [Variant::Wired(&X3), Variant::Wired(&XLITE_V4), Variant::Wired(&X2A), Variant::Wired(&X2), Variant::Wired(&XLITE), Variant::Receiver(1000), Variant::Receiver(8000)] {
            mouse(v).round(&[]);
        }
        let mut m = mouse(Variant::Receiver(8000));
        assert_eq!((m.val("battery"), m.val("rate"), m.val("sleep"), m.val("dpi_3")), (json!("73 %, charging"), json!(1000), json!(300), json!(1600)));
        assert!(!m.has("dpi_4") && !mouse(Variant::Wired(&X2A)).has("battery"));
        assert!(mouse(Variant::Wired(&XLITE)).set("dpi_1", json!(1650)).is_ok() && mouse(Variant::Wired(&X2)).set("dpi_1", json!(1650)).is_err());
        let last = |s: Vec<Vec<u8>>| s.into_iter().rev().find(|b| b[3] < 0x80).unwrap();
        assert_eq!(last(m.set("rate", json!(8000)).unwrap())[1..9], [0, 1, 9, 2, 0, 0, 0, 0x40]);
        // Only the existing stages, without touching a different vertical axis.
        let b = last(m.set("dpi_3", json!(3200)).unwrap());
        assert_eq!(b[1..25], [0, 5, 4, 0x21, 0, 0, 1, 2, 3, 1, 0x90, 1, 0x90, 1, 2, 0x20, 3, 0x20, 3, 3, 0x80, 12, 0x80, 12]);
        assert_eq!(last(m.set("lod", json!(7)).unwrap())[1..10], [0, 7, 2, 3, 0, 0, 1, 2, 7]);
        assert_eq!(last(m.set(BUTTONS, json!({"4": {"n": "00020104"}})).unwrap())[1..12], [0, 4, 1, 6, 0, 0, 1, 4, 2, 1, 4]);
        assert_eq!(last(m.set("profile", json!(3)).unwrap())[1..9], [0, 2, 6, 1, 0, 0, 3, 0]);
        assert_eq!(m.val("profile"), 3);
        for v in [json!({"1": {"n": "00000000"}}), json!({"4": {"n": "00020100"}}), json!({"4": {"n": "00070000"}})] {
            assert!(m.set(BUTTONS, v).is_err());
        }
    }

    #[test]
    fn doubtful_data() {
        let v = Variant::Receiver(1000);
        let m = mouse(v);
        m.sim.edit(|p| p.lose = 3);
        assert!(read(&m.sim.dev(), v).is_ok());
        for f in [|p: &mut Pulsar| p.lose = 99, |p: &mut Pulsar| p.asleep = true, |p: &mut Pulsar| p.paired = 0x1234, |p: &mut Pulsar| p.profile = 9, |p: &mut Pulsar| p.regs.get_mut(&(5, 4, 1, 0)).unwrap()[1] = 7] {
            let m = mouse(v);
            m.sim.edit(f);
            assert!(read(&m.sim.dev(), v).is_err());
        }
    }
}
