// SPDX-FileCopyrightText: 2026 BoBppy
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! HECATE G3M Pro, by Edifier, through its receiver. From g3mpro-macos.

use super::{compx::battery, *};

const LEN: usize = 64;
const BEGIN: u8 = 1;
/// What saves the changes.
const END: u8 = 2;
const HEADER: u8 = 3;
const READ: u8 = 5;
const WRITE: u8 = 6;
const BATTERY: u8 = 0x1a;
const STAGE: u8 = 0x28;
const RATE: u8 = 0x29;
const ONLINE: u8 = 0xaa;

const SIZE: usize = 84;
/// From one profile to the next.
const APART: usize = 86;
const HZ: [u16; 5] = [125, 250, 500, 1000, 2000];
const TOGGLES: [(&str, &str, usize); 2] = [("angle_snap", "Angle snapping", 78), ("ripple", "Ripple control", 82)];

struct State {
    header: Vec<u8>,
    battery: u8,
    profile: u8,
    b: Vec<u8>,
}

fn ask(d: &Dev, command: u8, at: usize, len: usize, data: &[u8], ms: u64) -> Result<Vec<u8>> {
    d.io.drain(0)?;
    let mut b = padded(&[&[4, 0, 0, command, len as u8, at as u8, (at >> 8) as u8, 0], data].concat(), LEN);
    let sum: u16 = b[3..].iter().map(|x| *x as u16).sum();
    b[1..3].copy_from_slice(&sum.to_le_bytes());
    d.port().write(&b)?;
    let r = d.io.receive(ms, |r| r.len() >= 4 && r[0] == 4 && (r[3] == 0xff || r.len() >= LEN && r[3] == command))?;
    if r[3] == 0xff || r[7] >= 0xfe { rejected("the mouse does not accept the change") } else { Ok(r) }
}

/// The settings only move between these two messages.
fn session<T>(d: &Dev, f: impl FnOnce() -> Result<T>) -> Result<T> {
    if !(0..8).any(|i| {
        if i > 0 {
            d.port().pause(100);
        }
        ask(d, ONLINE, 0, 0, &[], 350).is_ok_and(|r| r[8] == 0xff)
    }) {
        return Err(Error::Offline);
    }
    ask(d, BEGIN, 0, 0, &[], 1200)?;
    let done = f();
    d.port().pause(10);
    let end = ask(d, END, 0, 0, &[], 1200);
    let done = done?;
    end.map(|_| done)
}

fn collect(d: &Dev, command: u8, from: usize, size: usize, piece: usize) -> Result<Vec<u8>> {
    let mut out = vec![];
    while out.len() < size {
        let n = piece.min(size - out.len());
        out.extend(&ask(d, command, from + out.len(), n, &[], 1200)?[8..8 + n]);
    }
    Ok(out)
}

fn piece(header: &[u8]) -> usize {
    if (1..=56).contains(&header[6]) { header[6] as usize } else { 24 }
}

fn state(d: &Dev) -> Result<State> {
    let s = session(d, || {
        let header = collect(d, HEADER, 0, 34, 24)?;
        let battery = ask(d, BATTERY, 0, 6, &[], 1200)?[8];
        let profile = collect(d, READ, 0, 1, 1)?[0];
        if profile > 7 {
            return rejected("configuration of unknown format");
        }
        let b = collect(d, READ, APART * profile as usize, SIZE, piece(&header))?;
        Ok(State { header, battery, profile, b })
    })?;
    let stages = s.header[12] as usize;
    let whole = (1..=7).contains(&stages) && (s.b[12] as usize) < stages && (s.b[11] as usize) < HZ.len() && (0..stages).all(|i| s.b[14 + 9 * i] <= 1);
    if whole { Ok(s) } else { rejected("configuration of unknown format") }
}

impl State {
    fn on(&self) -> impl Iterator<Item = usize> {
        (0..self.header[12] as usize).filter(|i| self.b[14 + 9 * i] == 1)
    }

    /// What zero is, and how much each unit adds. One of the sensors counts in another way.
    fn scale(&self) -> Option<(u16, u16)> {
        let (sensor, step) = (word(&self.header, 9), self.header[11] as u16);
        match sensor {
            _ if step == 0 => None,
            0x3325 => None,
            0x3389 | 0x3395 => Some((word(&self.header, 14), step)),
            _ => Some((0, step)),
        }
    }
}

pub(super) fn read(d: &Dev) -> Result<Vec<Setting>> {
    let s = state(d)?;
    let active = s.b[12] + 1;
    let mut out = vec![
        battery(s.battery, false),
        known(rate(&HZ), HZ[s.b[11] as usize]),
        known(unread("dpi_stage", STAGES, "Active stage", Kind::Choice { options: s.on().map(|i| opt(i + 1, (i + 1).to_string())).collect() }, ""), active),
    ];
    if let Some((zero, step)) = s.scale().filter(|s| s.0 < 10000) {
        let min = zero + 50u16.saturating_sub(zero).div_ceil(step) * step;
        let max = zero + (26000 - zero) / step * step;
        out.extend(s.on().map(|i| known(stage(i, min, max, step), zero as u32 + word(&s.b, 16 + 9 * i) as u32 * step as u32)));
    }
    out.extend(TOGGLES.map(|(id, name, at)| with(unread(id, PERFORMANCE, name, Kind::Toggle, ""), s.b[at] != 0)));
    let list = |of: std::ops::Range<u16>, f: fn(u16) -> u16, unit: &str| Kind::Choice { options: of.map(|i| opt(f(i), format!("{} {unit}", f(i)))).collect() };
    out.push(known(unread("debounce", PERFORMANCE, "Debounce time", list(0..5, |i| 4 + 2 * i, "ms"), ""), 4 + 2 * s.b[79] as u16));
    out.push(known(unread("lod", PERFORMANCE, "Lift-off distance", list(0..3, |i| i + 1, "mm"), ""), s.b[80] as u16 + 1));
    Ok(out)
}

pub(super) fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let s = state(d)?;
    // A piece says nothing of its place: a late one would pass for the next, and be stored there.
    let again = state(d)?;
    if (&again.header, again.profile, &again.b) != (&s.header, s.profile, &s.b) {
        return rejected("response to another command");
    }
    let mut b = s.b.clone();
    let mut now = None;
    match (id, place(&DPI, id)) {
        ("rate", _) => {
            b[11] = HZ.iter().position(|h| *h == i.n).unwrap_or(0) as u8;
            now = Some((RATE, b[11]));
        }
        ("dpi_stage", _) => {
            if !s.on().any(|n| n + 1 == i.n as usize) {
                return rejected("that stage is no longer in use");
            }
            b[12] = i.n as u8 - 1;
            now = Some((STAGE, b[12]));
        }
        ("debounce", _) => b[79] = (i.n / 2 - 2) as u8,
        ("lod", _) => b[80] = i.n as u8 - 1,
        (_, Some(n)) => {
            let Some((zero, step)) = s.scale().filter(|_| s.on().any(|o| o == n)) else { return rejected("that stage is no longer in use") };
            b[16 + 9 * n..18 + 9 * n].copy_from_slice(&(i.n.saturating_sub(zero) / step).to_le_bytes());
        }
        _ => match TOGGLES.iter().find(|t| t.0 == id) {
            Some(t) => b[t.2] = i.n as u8,
            None => return invalid("unknown setting"),
        },
    }
    if let Some((command, n)) = now {
        session(d, || ask(d, command, 0, 1, &[n], 1200))?;
    }
    session(d, || {
        let piece = piece(&s.header);
        b.chunks(piece).enumerate().try_for_each(|(n, part)| ask(d, WRITE, APART * s.profile as usize + n * piece, part.len(), part, 1200).map(drop))
    })?;
    let after = state(d)?;
    if after.profile == s.profile && after.b == b { Ok(()) } else { rejected("the mouse did not store the change") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    #[derive(Clone)]
    struct Mem {
        header: [u8; 34],
        mem: Vec<u8>,
        open: bool,
        asleep: bool,
        stuck: bool,
    }

    fn mouse() -> SimMouse<Mem> {
        let mut header = [0; 34];
        (header[6], header[12]) = (24, 7);
        header[9..12].copy_from_slice(&[0x95, 0x33, 50]);
        header[14] = 50;
        let mut mem = vec![0xa5; 8 * APART];
        mem[0] = 1;
        let p = &mut mem[APART..];
        p[11..13].copy_from_slice(&[3, 1]);
        for i in 0..7 {
            p[14 + 9 * i..23 + 9 * i].copy_from_slice(&[(i < 5) as u8, 9, 15 + 16 * i as u8, 0, 9, 9, 255, 0, i as u8]);
        }
        p[78..83].copy_from_slice(&[0, 2, 1, 7, 1]);
        Sim::new(Mem { header, mem, open: false, asleep: false, stuck: false }, |m, b| {
            assert!(b.len() == LEN && b[0] == 4 && b[7] == 0);
            assert_eq!(word(b, 1), b[3..].iter().map(|x| *x as u16).sum::<u16>());
            let (len, at) = (b[4] as usize, word(b, 5) as usize);
            let mut r = padded(&[4, 0, 0, b[3]], LEN);
            assert!(m.open || matches!(b[3], ONLINE | BEGIN));
            match b[3] {
                ONLINE => r[8] = if m.asleep { 0 } else { 0xff },
                BEGIN => m.open = true,
                END => m.open = false,
                HEADER => r[8..8 + len].copy_from_slice(&m.header[at..at + len]),
                BATTERY => r[8] = 76,
                READ => r[8..8 + len].copy_from_slice(&m.mem[at..at + len]),
                WRITE if m.stuck => r[7] = 0xfe,
                WRITE => m.mem[at..at + len].copy_from_slice(&b[8..8 + len]),
                STAGE | RATE => assert_eq!(len, 1),
                _ => unreachable!(),
            }
            vec![vec![1, 0, 0, 0], r]
        })
        .mouse(Proto::G3m)
    }

    #[test]
    fn g3m_pro() {
        mouse().round(&[]);
        let mut m = mouse();
        let want = [("battery", json!("76 %")), ("rate", json!(1000)), ("dpi_stage", json!(2)), ("dpi_1", json!(800)), ("dpi_5", json!(4000)), ("angle_snap", json!(false)), ("ripple", json!(true)), ("debounce", json!(8)), ("lod", json!(2))];
        for (id, v) in want {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert!(!m.has("dpi_6"));
        let sent = m.set("rate", json!(2000)).unwrap();
        assert!(sent.contains(&padded(&[4, 0x2e, 0, RATE, 1, 0, 0, 0, 4], LEN)));
        let parts: Vec<_> = sent.iter().filter(|b| b[3] == WRITE).map(|b| (b[4], word(b, 5))).collect();
        assert_eq!(parts, [(24, 86), (24, 110), (24, 134), (12, 158)]);
        m.set("dpi_2", json!(26000)).unwrap();
        // Everything else stays as it was, in this profile and in the others.
        m.sim.edit(|m| {
            assert_eq!(m.mem[APART + 23..APART + 32], [1, 9, 7, 2, 9, 9, 255, 0, 1]);
            assert!(m.mem[1..APART].iter().chain(&m.mem[2 * APART - 2..]).all(|b| *b == 0xa5) && !m.open);
            (m.header[9], m.header[14]) = (0x11, 0);
        });
        assert_eq!(m.val("dpi_1"), 750);
        m.sim.edit(|m| m.header[9] = 0x25);
        assert!(!m.has("dpi_1") && m.val("rate") == 2000);
        m.sim.edit(|m| m.stuck = true);
        assert!(m.set("lod", json!(1)).is_err());
        m.sim.edit(|m| assert!(!m.open));
        m.sim.edit(|m| m.asleep = true);
        assert!(m.fails());
    }
}
