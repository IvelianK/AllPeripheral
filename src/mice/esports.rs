// SPDX-FileCopyrightText: 2026 Turducken1984
// SPDX-FileCopyrightText: 2026 The odd authors
// SPDX-FileCopyrightText: 2026 xBambooz
// SPDX-FileCopyrightText: 2026 ShuiJu
// SPDX-FileCopyrightText: 2026 Ryan Lewis
// SPDX-FileCopyrightText: 2023 Ola Næss Kaldestad
// SPDX-FileCopyrightText: 2026 Filip Zverec
// SPDX-FileCopyrightText: 2026 Wachitugo
// SPDX-FileCopyrightText: 2026 yleshchuk
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Brands with a short protocol of their own: Ninjutso, Finalmouse, VAXEE, wireless Glorious, Darmoshark, AJAZZ and Zowie.

use super::{compx::battery, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// A receiver: it must be asked which mouse it has.
    NinjutsoReceiver,
    Ten,
    SoraV3,
    /// Request and response report numbers.
    Finalmouse(u8, u8),
    /// Maximum polling rate of the receiver.
    Vaxee(u16),
    Glorious,
    /// First byte of the request.
    Darmoshark(u8),
    Ajazz,
    Zowie,
}
use Variant::*;

fn toggle(id: &'static str, label: &str, on: bool) -> Setting {
    with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), on)
}

fn pick(id: &'static str, label: &str, o: &[(u8, &str)]) -> Setting {
    unread(id, PERFORMANCE, label, Kind::Choice { options: o.iter().map(|o| opt(o.0, o.1)).collect() }, "")
}

const LEVELS: [&str; 3] = ["Low", "Medium", "High"];

/// Ninjutso: each value has a command to read it and another, one lower, to change it.
mod ninja {
    use super::*;
    pub const DPI: u8 = 4;
    pub const RATE: u8 = 6;
    pub const LIFT: u8 = 8;
    pub const MOTION: u8 = 14;
    pub const PROFILE: u8 = 16;
    pub const CHARGING: u8 = 17;
    pub const LEVEL: u8 = 18;
    pub const ONLINE: u8 = 19;
    pub const ACTIVE: u8 = 28;
    pub const COUNT: u8 = 30;
    pub const PAIRED: u8 = 167;
    pub const HZ: [u16; 4] = [1000, 2000, 4000, 8000];

    fn send(d: &Dev, cmd: u8, profile: u8, data: &[u8]) -> Result<()> {
        d.set(&[&[6, cmd, 0, 0, 1, 0, data.len() as u8, profile], data].concat(), 16)
    }

    fn attempt(d: &Dev, cmd: u8, profile: u8, data: &[u8], tries: u32) -> Result<Vec<u8>> {
        for again in 0..tries {
            send(d, cmd, profile, data)?;
            d.port().pause(if again == 0 { 30 } else { 60 });
            let r = d.get(6, 16, 11)?;
            if r[1] == cmd {
                return Ok(r[8..].to_vec());
            }
        }
        Err(Error::Offline)
    }

    /// After a polling rate change it takes up to five tries to answer.
    pub fn get(d: &Dev, cmd: u8, profile: u8, data: &[u8]) -> Result<Vec<u8>> {
        attempt(d, cmd, profile, data, 12)
    }

    pub fn put(d: &Dev, get: u8, profile: u8, data: &[u8]) -> Result<()> {
        send(d, get - 1, profile, data)?;
        d.port().pause(30);
        Ok(())
    }

    /// A command with no response is one that model does not have.
    pub fn maybe(d: &Dev, cmd: u8, profile: u8) -> Option<u8> {
        attempt(d, cmd, profile, &[], 1).ok().map(|v| v[0])
    }

    /// Whether DPI steps by one, and the active profile.
    pub fn open(d: &Dev, v: Variant) -> Result<(bool, u8)> {
        let direct = match v {
            NinjutsoReceiver => {
                if maybe(d, ONLINE, 0) == Some(0) {
                    return Err(Error::Offline);
                }
                match word(&get(d, PAIRED, 0, &[])?, 0) {
                    0xe010 | 0xeb02 => true,
                    0xe020 | 0xea01 => false,
                    _ => return rejected("the receiver has an unknown mouse paired"),
                }
            }
            v => v == SoraV3,
        };
        Ok((direct, get(d, PROFILE, 0, &[])?[0].max(1)))
    }

    /// Something else is asked between stages: a late response does not say which stage it belongs to.
    pub fn dpi(d: &Dev, profile: u8, i: usize) -> Result<[u8; 3]> {
        get(d, ACTIVE, profile, &[])?;
        get(d, DPI, profile, &[i as u8]).map(|v| [v[0], v[1], v[2]])
    }

    pub fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
        let (direct, p) = open(d, v)?;
        let count = maybe(d, COUNT, p).unwrap_or(1).clamp(1, 4);
        // Outside its table it means 1000 Hz.
        let hz = HZ.get((get(d, RATE, p, &[])?[0] as usize).wrapping_sub(1)).unwrap_or(&HZ[0]);
        let mut s = vec![known(rate(&HZ), *hz), known(nth("dpi_stage", STAGES, "Active stage", count), get(d, ACTIVE, p, &[])?[0] as u16 + 1)];
        for i in 0..count as usize {
            let raw = dpi(d, p, i)?;
            let n = word(&raw, 0) as u32;
            let (n, s2) = if direct { (n, stage(i, 1, 45000, 1)) } else { ((n + 1) * 50, stage(i, 50, 30000, 50)) };
            s.push(known(s2, n));
        }
        if let Some(l) = maybe(d, LIFT, p) {
            s.push(known(pick("lod", "Lift-off distance", &[(0, LEVELS[0]), (1, LEVELS[1]), (2, LEVELS[2])]), l));
        }
        if let Some(m) = maybe(d, MOTION, p) {
            s.push(toggle("motion_sync", "Motion Sync", m != 0));
        }
        if let Some(l) = maybe(d, LEVEL, 0) {
            s.push(battery(l, maybe(d, CHARGING, 0).is_some_and(|c| c != 0)));
        }
        Ok(s)
    }

    pub fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
        let (direct, p) = open(d, v)?;
        match id {
            "rate" => put(d, RATE, p, &[HZ.iter().position(|h| *h == i.n).unwrap_or(0) as u8 + 1]),
            "dpi_stage" => put(d, ACTIVE, p, &[i.n as u8 - 1]),
            "lod" => put(d, LIFT, p, &[i.n as u8]),
            "motion_sync" => put(d, MOTION, p, &[i.n as u8]),
            _ => {
                let Some(at) = place(&super::super::DPI, id).filter(|at| *at < 4) else { return invalid("unknown setting") };
                let [lo, hi] = if direct { i.n } else { i.n / 50 - 1 }.to_le_bytes();
                put(d, DPI, p, &[at as u8, lo, hi, 0])
            }
        }
    }
}

/// Finalmouse ULX.
mod finalmouse {
    use super::*;
    const TOGGLE: u8 = 18;
    const LED: u8 = 20;
    const LOD: u8 = 21;

    fn send(d: &Dev, out: u8, cmd: u8, data: &[u8]) -> Result<()> {
        d.io.send(&[&[out, 2 + data.len() as u8, 0x80 | cmd, data.len() as u8], data].concat(), 64)
    }

    /// The receiver asks the mouse over the radio.
    fn get(d: &Dev, (out, back): (u8, u8), cmd: u8, len: usize) -> Result<Vec<u8>> {
        d.io.drain(0)?;
        send(d, out, cmd, &[])?;
        let r = d.io.receive(if out == 4 { 3000 } else { 1500 }, |r| r.len() >= 4 && r[0] == back && r[2] & 0x7f == cmd)?;
        if (r[3] as usize) < len || r.len() < 4 + len { rejected("incomplete response") } else { Ok(r[4..].to_vec()) }
    }

    const CURVE: [(u32, u32); 7] = [(3000, 0), (3620, 5), (3660, 10), (3740, 25), (3880, 50), (4170, 75), (4380, 100)];

    pub fn percent(mv: u16) -> u8 {
        let mv = mv as u32;
        let to = CURVE.iter().position(|c| mv <= c.0);
        match to {
            Some(0) => 0,
            Some(i) => {
                let ((v0, p0), (v1, p1)) = (CURVE[i - 1], CURVE[i]);
                (p0 + ((mv - v0) * (p1 - p0) + (v1 - v0) / 2) / (v1 - v0)) as u8
            }
            None => 100,
        }
    }

    pub fn read(d: &Dev, ids: (u8, u8)) -> Result<Vec<Setting>> {
        let dpi = word(&get(d, ids, 3, 2)?, 0);
        let hz: &[u16] = if ids.0 == 4 { &[500, 1000, 2000, 4000, 8000] } else { &[500, 1000] };
        let mut s = vec![known(span("dpi", PERFORMANCE, "DPI", 50, 26000, 1, ""), dpi), known(rate(hz), word(&get(d, ids, 4, 2)?, 0))];
        s.push(toggle("motion_sync", "Motion Sync", get(d, ids, TOGGLE, 1)?[0] != 0));
        s.push(known(pick("lod", "Lift-off distance", &[(1, LEVELS[0]), (2, LEVELS[1]), (3, LEVELS[2])]), get(d, ids, LOD, 1)?[0]));
        if ids.0 == 4 {
            s.push(known(pick("led", "Indicator light", &[(0, "Off"), (1, "Battery level"), (2, "Custom color")]), get(d, ids, LED, 1)?[0]));
        }
        let mv = word(&get(d, ids, 5, 2)?, 0);
        s.push(battery(percent(mv), get(d, ids, 37, 1)?[0] != 0));
        Ok(s)
    }

    pub fn write(d: &Dev, out: u8, id: &str, i: &Input) -> Result<()> {
        let n = [i.n as u8];
        match id {
            "dpi" => send(d, out, 16, &i.n.to_le_bytes()),
            "rate" => send(d, out, 17, &i.n.to_le_bytes()),
            "motion_sync" => send(d, out, TOGGLE, &n),
            "lod" => send(d, out, LOD, &n),
            "led" => send(d, out, LED, &n),
            _ => invalid("unknown setting"),
        }
    }
}

mod vaxee {
    use super::*;
    const RATE: u8 = 7;
    const MODE: u8 = 8;
    const HZ: [u16; 5] = [500, 1000, 2000, 4000, 8000];

    /// `kind` is 1 to read and 2 to write. The response carries the length and the value.
    fn call(d: &Dev, cmd: u8, kind: u8, data: &[u8]) -> Result<Vec<u8>> {
        for _ in 0..3 {
            d.set(&[&[0x0e, 0xa5, cmd, kind, 1], data].concat(), 64)?;
            d.port().pause(100);
            let r = d.get(0x0e, 64, 6)?;
            if r[1..3] == [0xa5, cmd] {
                return Ok(r[3..].to_vec());
            }
        }
        Err(Error::Offline)
    }

    pub fn read(d: &Dev, max: u16) -> Result<Vec<Setting>> {
        let (rate_now, mode) = (call(d, RATE, 1, &[])?, call(d, MODE, 1, &[])?);
        // Standard modes do not exceed 1000 Hz.
        let standard = if mode[1] == 2 { mode[2] == 0 } else { matches!(mode[2], 2 | 4) };
        let hz: Vec<u16> = HZ.into_iter().filter(|h| *h <= if standard { 1000 } else { max }).collect();
        let mut s = vec![match HZ.get((rate_now[2] as usize).wrapping_sub(1)) {
            Some(h) => known(rate(&hz), *h),
            None => rate(&hz),
        }];
        if mode[1] == 1 {
            s.push(known(pick("mode", "Sensor mode", &[(1, "Competition"), (2, "Standard"), (3, "Competition with Motion Sync"), (4, "Standard with Motion Sync")]), mode[2]));
        }
        let (level, charging) = (call(d, 0x0b, 1, &[])?, call(d, 0x10, 1, &[])?);
        s.push(battery(level[2].saturating_mul(5).min(100), charging[2] != 0));
        Ok(s)
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        let (cmd, n) = match id {
            "rate" => (RATE, HZ.iter().position(|h| *h == i.n).unwrap_or(1) as u8 + 1),
            "mode" => (MODE, i.n as u8),
            _ => return invalid("unknown setting"),
        };
        let r = call(d, cmd, 2, &[n])?;
        // It does not answer while renegotiating the link.
        d.port().pause(300);
        if r[0] == 3 && r[2] == 1 { Ok(()) } else { rejected("the mouse rejected the command") }
    }
}

const GLORIOUS_HZ: [u16; 4] = [1000, 500, 250, 125];

fn glorious_level(d: &Dev) -> Result<(u8, bool)> {
    d.set(&[0, 0, 0, 2, 2, 0, 0x83], 65)?;
    for _ in 0..4 {
        d.port().pause(80);
        let r = d.get(0, 65, 9)?;
        match (r[1], r[6]) {
            (0xa1, 0x83) => return Ok((r[8], r[7] != 0)),
            (0xa4, _) => return Err(Error::Offline),
            _ => {}
        }
    }
    Err(Error::Offline)
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    match v {
        NinjutsoReceiver | Ten | SoraV3 => ninja::read(d, v),
        Finalmouse(out, back) => finalmouse::read(d, (out, back)),
        Vaxee(max) => vaxee::read(d, max),
        Glorious => {
            let (level, charging) = glorious_level(d)?;
            Ok(vec![
                rate(&[125, 250, 500, 1000]),
                span("bright_wired", LIGHT, "Wired brightness", 0, 255, 1, ""),
                span("bright_wireless", LIGHT, "Wireless brightness", 0, 255, 1, ""),
                battery(level, charging),
            ])
        }
        Darmoshark(first) => {
            let mut b = padded(&[0, first, 0, 0x81, 1], 65);
            b[64] = b.iter().fold(0xa1, |s: u8, x| s.wrapping_sub(*x));
            let r = d.io.ask(&b, 65, 12, |r| r.len() >= 4 && r[0] & 0x3f == 1 && r[3] == 1)?;
            let level = if r[6..8] == [0x15, 0x19] { r[11] } else { r[6] };
            Ok(vec![battery(if level == 0 { 255 } else { level }, false)])
        }
        Ajazz => {
            for _ in 0..3 {
                d.set(&[0, 0xf7], 65)?;
                d.port().pause(40);
                let r = d.get(0, 65, 8)?;
                // A 0 means it does not know yet.
                if r[1..3] == [0, 0] && (1..=100).contains(&r[3]) {
                    return Ok(vec![battery(r[3], false)]);
                }
                d.port().pause(150);
            }
            Err(Error::Offline)
        }
        Zowie => {
            // Millivolts and percentage. Other commands unpair the mouse or update it.
            let r = d.io.ask(&[0, 0xa5, 3], 65, 3, |_| true)?;
            if r[..2] == [0, 0] { Err(Error::Offline) } else { Ok(vec![battery(r[2], false)]) }
        }
    }
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match (v, id) {
        (NinjutsoReceiver | Ten | SoraV3, _) => ninja::write(d, v, id, i),
        (Finalmouse(out, _), _) => finalmouse::write(d, out, id, i),
        (Vaxee(_), _) => vaxee::write(d, id, i),
        (Glorious, "rate") => d.set(&[0, 0, 0, 2, 1, 1, 0, 1 << GLORIOUS_HZ.iter().position(|h| *h == i.n).unwrap_or(0)], 65),
        (Glorious, "bright_wired") => d.set(&[0, 0, 0, 2, 2, 2, 2, 1, n], 65),
        (Glorious, "bright_wireless") => d.set(&[0, 0, 0, 2, 2, 2, 2, 0, n], 65),
        _ => invalid("unknown setting"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};
    use std::collections::BTreeMap;

    #[derive(Clone, Default)]
    struct State {
        regs: BTreeMap<(u8, u8), Vec<u8>>,
        silent: usize,
    }

    fn sim(v: Variant, regs: &[((u8, u8), &[u8])], answer: fn(&mut State, &[u8]) -> Vec<Vec<u8>>) -> SimMouse<State> {
        Sim::new(State { regs: regs.iter().map(|(k, v)| (*k, v.to_vec())).collect(), silent: 0 }, answer).mouse(Proto::Esports(v))
    }

    fn ninja(m: &mut State, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 16 && b[0] == 6 && b[2..6] == [0, 0, 1, 0]);
        let stage = |cmd: u8| if cmd == 4 { b[8] } else { 0 };
        if m.silent > 0 && b[1] != 19 {
            m.silent -= 1;
            return vec![vec![6; 16]];
        }
        if [3, 5, 7, 13, 27].contains(&b[1]) {
            let (from, len) = if b[1] == 3 { (9, 3) } else { (8, 1) };
            m.regs.insert((b[1] + 1, stage(b[1] + 1)), b[from..from + len].to_vec());
            return vec![];
        }
        vec![padded(&m.regs.get(&(b[1], stage(b[1]))).map_or(vec![6; 9], |v| [&[6, b[1], 0, 0, 1, 0, 0, b[7]], &v[..]].concat()), 16)]
    }

    const TEN: &[((u8, u8), &[u8])] = &[
        ((16, 0), &[1]), ((167, 0), &[0x20, 0xe0]), ((28, 0), &[0]), ((30, 0), &[4]), ((6, 0), &[0]), ((8, 0), &[1]), ((14, 0), &[1]), ((18, 0), &[73]), ((17, 0), &[0]), ((19, 0), &[1]), ((4, 0), &[31, 0, 0]), ((4, 1), &[31, 0, 0]),
        ((4, 2), &[31, 0, 0]), ((4, 3), &[31, 0, 0]),
    ];

    #[test]
    fn ninjutso() {
        for v in [NinjutsoReceiver, Ten, SoraV3] {
            sim(v, TEN, ninja).round(&[]);
        }
        let mut m = sim(NinjutsoReceiver, TEN, ninja);
        for (id, v) in [("dpi_4", json!(1600)), ("rate", json!(1000)), ("lod", json!(1)), ("battery", json!("73 %"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!(m.set("dpi_2", json!(800)).unwrap().last().unwrap()[..13], [6, 3, 0, 0, 1, 0, 4, 1, 1, 15, 0, 0, 0]);
        assert_eq!(m.set("rate", json!(8000)).unwrap().last().unwrap()[..9], [6, 5, 0, 0, 1, 0, 1, 1, 4]);
        m.sim.edit(|m| m.silent = 5);
        assert_eq!(m.val("rate"), 8000);
        m.sim.edit(|m| drop(m.regs.insert((167, 0), vec![0x10, 0xe0])));
        assert_eq!(m.set("dpi_1", json!(36000)).unwrap().last().unwrap()[8..12], [0, 0xa0, 0x8c, 0]);
        for (k, v) in [((167, 0), vec![1, 2]), ((19, 0), vec![0])] {
            let m = sim(NinjutsoReceiver, TEN, ninja);
            m.sim.edit(|m| drop(m.regs.insert(k, v)));
            assert!(read(&m.sim.dev(), NinjutsoReceiver).is_err());
        }
        let m = sim(Ten, TEN, ninja);
        m.sim.edit(|m| m.silent = 99);
        assert_eq!(read(&m.sim.dev(), Ten).err(), Some(Error::Offline));
    }

    fn ulx(m: &mut State, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 64 && b[2] & 0x80 != 0 && b[1] == b[3] + 2);
        let (cmd, n) = (b[2] & 0x7f, b[3] as usize);
        if n > 0 {
            m.regs.insert((match cmd { 16 => 3, 17 => 4, c => c }, 0), b[4..4 + n].to_vec());
        }
        let v = m.regs[&(match cmd { 16 => 3, 17 => 4, c => c }, 0)].clone();
        vec![vec![1, 1, 2], vec![b[0] + 1, 3, 0x8d, 1, 0xc0], padded(&[&[b[0] + 1, 2 + v.len() as u8, 0x80 | cmd, v.len() as u8], &v[..]].concat(), 64)]
    }

    #[test]
    fn finalmouse_ulx() {
        let regs: &[((u8, u8), &[u8])] = &[((3, 0), &[0x20, 3]), ((4, 0), &[0xe8, 3]), ((5, 0), &[0x28, 0x0f]), ((18, 0), &[1]), ((20, 0), &[1]), ((21, 0), &[2]), ((37, 0), &[0])];
        for v in [Finalmouse(4, 5), Finalmouse(2, 3)] {
            sim(v, regs, ulx).round(&[]);
        }
        let mut m = sim(Finalmouse(4, 5), regs, ulx);
        assert_eq!((m.val("dpi"), m.val("rate"), m.val("battery")), (json!(800), json!(1000), json!("50 %")));
        assert_eq!(m.set("rate", json!(4000)).unwrap()[0][..7], [4, 4, 0x91, 2, 0xa0, 0x0f, 0]);
        assert_eq!(m.set("dpi", json!(1600)).unwrap()[0][..7], [4, 4, 0x90, 2, 0x40, 6, 0]);
        assert_eq!([0, 3000, 3620, 4170, 4380, 5000].map(finalmouse::percent), [0, 0, 5, 75, 100, 100]);
        m.sim.edit(|m| drop(m.regs.insert((3, 0), vec![1])));
        assert!(read(&m.sim.dev(), Finalmouse(4, 5)).is_err());
    }

    fn vax(m: &mut State, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 64 && b[..2] == [0x0e, 0xa5] && b[4] == 1);
        if m.silent > 0 {
            m.silent -= 1;
            return vec![vec![0; 64]];
        }
        if b[3] == 2 {
            m.regs.insert((b[2], 0), vec![1, b[5]]);
            return vec![padded(&[0x0e, 0xa5, b[2], 3, 1, 1], 64)];
        }
        vec![padded(&[&[0x0e, 0xa5, b[2], 1], &m.regs[&(b[2], 0)][..]].concat(), 64)]
    }

    #[test]
    fn vaxee_xe() {
        // Captured from an XE-S with the 4K receiver.
        let regs: &[((u8, u8), &[u8])] = &[((7, 0), &[1, 3]), ((8, 0), &[1, 1]), ((0x0b, 0), &[1, 17]), ((0x10, 0), &[1, 0])];
        let mut m = sim(Vaxee(4000), regs, vax);
        assert_eq!((m.val("rate"), m.val("mode"), m.val("battery")), (json!(2000), json!(1), json!("85 %")));
        assert_eq!(m.set("rate", json!(4000)).unwrap()[0][..6], [0x0e, 0xa5, 7, 2, 1, 4]);
        assert!(m.set("rate", json!(8000)).is_err());
        m.sim.edit(|m| m.silent = 2);
        m.round(&[]);
        m.set("mode", json!(4)).unwrap();
        assert!(m.set("rate", json!(2000)).is_err());
        // With a two-byte mode, changing it is not offered.
        m.sim.edit(|m| drop(m.regs.insert((8, 0), vec![2, 1, 0])));
        assert!(!m.has("mode"));
        m.sim.edit(|m| m.silent = 9);
        assert!(read(&m.sim.dev(), Vaxee(4000)).is_err());
    }

    #[test]
    fn battery_only() {
        fn egg(_: &mut State, b: &[u8]) -> Vec<Vec<u8>> {
            if b[6] == 0x83 { vec![padded(&[0, 0xa0], 65), padded(&[0, 0xa1, 0, 2, 2, 0, 0x83, 1, 64], 65)] } else { vec![] }
        }
        let mut m = sim(Glorious, &[], egg);
        assert_eq!((m.val("battery"), m.val("rate")), (json!("64 %, charging"), Value::Null));
        assert_eq!(m.set("rate", json!(250)).unwrap()[0][..9], [0, 0, 0, 2, 1, 1, 0, 4, 0]);
        assert_eq!(m.set("bright_wired", json!(255)).unwrap()[0][..9], [0, 0, 0, 2, 2, 2, 2, 1, 255]);
        assert_eq!(m.set("bright_wireless", json!(9)).unwrap()[0][..9], [0, 0, 0, 2, 2, 2, 2, 0, 9]);

        fn shark(_: &mut State, b: &[u8]) -> Vec<Vec<u8>> {
            assert_eq!((b.len(), &b[..5], b[64]), (65, &[0, 0x41, 0, 0x81, 1][..], 0xde));
            vec![vec![9; 64], padded(&[1, 0, 0x81, 1, 0, 0, 0x15, 0x19, 0, 0, 0, 42], 64)]
        }
        assert_eq!(sim(Darmoshark(0x41), &[], shark).val("battery"), "42 %");

        fn ajazz(m: &mut State, b: &[u8]) -> Vec<Vec<u8>> {
            assert_eq!((b.len(), &b[..3]), (65, &[0, 0xf7, 0][..]));
            m.silent += 1;
            vec![padded(&[0, 0, 0, if m.silent > 1 { 81 } else { 0 }], 65)]
        }
        assert_eq!(sim(Ajazz, &[], ajazz).val("battery"), "81 %");

        fn zowie(m: &mut State, b: &[u8]) -> Vec<Vec<u8>> {
            assert!(b.len() == 65 && b[..3] == [0, 0xa5, 3] && b[3..].iter().all(|x| *x == 0));
            vec![padded(if m.silent > 0 { &[0, 0, 60] } else { &[0xbd, 0x0f, 81, 0xec] }, 64)]
        }
        let mut m = sim(Zowie, &[], zowie);
        assert_eq!(m.val("battery"), "81 %");
        m.sim.edit(|m| m.silent = 1);
        assert!(m.fails());
    }
}
