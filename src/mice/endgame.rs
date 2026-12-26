// SPDX-FileCopyrightText: 2026 Tailless contributors
// SPDX-FileCopyrightText: 2026 Inho Kim
// SPDX-FileCopyrightText: 2026 Janlhin
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT AND Apache-2.0
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Endgame Gear OP1 and XM2 4K and 8K mice. All settings live in a 1024-byte block that is read whole before changing anything.

use super::{compx::battery, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// Receiver of the wireless models: it must be asked which mouse it has.
    Receiver,
    Wireless(Gen),
    Wired(Gen),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Gen {
    V1,
    V2,
}
use {Gen::*, Variant::*};

const HEAD: usize = 16;
const BLOCK: usize = 1024;

/// Positions in the block.
const ANGLE_TUNE: usize = 1;
const DEEP: usize = 3;
const SAVING: usize = 4;
const RATE: usize = 5;
const FLAGS: usize = 6;
const LIFT_LED: usize = 8;
const LOD: usize = 9;
const SNAP: usize = 0x0a;
const RIPPLE: usize = 0x0b;
const MOTION: usize = 0x0c;
const ACTIVE: usize = 0x0d;
const COUNT: usize = 0x0e;
const STAGE: usize = 0x23;
const KEYS: usize = 0x37;
const GLASS: usize = 0x6f;
const WIRED_FPS: usize = 0x71;
/// Bits of `FLAGS`.
const SLAM: u8 = 1;
const FPS: u8 = 0x40;

const LEFT: u32 = 0x100;
const COMBO: &str = "0002";
/// Type, value and second value.
const ACTIONS: [Act; 15] = [
    (LEFT, "Left click"), (0x200, "Right click"), (0x400, "Middle click"), (0x800, "Back"), (0x1000, "Forward"), (0x0001_0100, "Scroll up"), (0x0001_ff00, "Scroll down"), (0x0009_f100, "Cycle DPI"),
    (0x0020_cd00, "Play/pause"), (0x0020_b500, "Next track"), (0x0020_b600, "Previous track"), (0x0020_e200, "Mute"), (0x0020_e900, "Volume up"), (0x0020_ea00, "Volume down"), (0x00ff_0000, "Disabled"),
];
/// Marks a function that cannot be described.
const OTHER: u32 = 0xff00_0000;
const CORDLESS: [&str; 6] = ["Left", "Right", "Wheel", "Back", "Forward", "DPI button"];
const CORDED: [&str; 5] = ["Left", "Right", "Wheel", "Forward", "Back"];

struct Link<'a> {
    d: &'a Dev,
    kind: Variant,
    receiver: bool,
}

impl Link<'_> {
    /// Sends and waits for the mouse to finish. With `long`, the response carries the block.
    fn call(&self, data: &[u8], len: usize, wait: u64, long: bool) -> Result<Vec<u8>> {
        self.d.set(data, len)?;
        self.d.port().pause(wait);
        for again in 1..=4 {
            let r = if long { self.d.get(0xa0, HEAD + BLOCK + 1, 2)? } else { self.d.get(0xa1, 64, 2)? };
            match r[1] {
                1 if r.len() < if long { HEAD + BLOCK } else { HEAD + 8 } => return rejected("incomplete response"),
                1 => return Ok(r[HEAD..].to_vec()),
                3 => self.d.port().pause(200 * again),
                0x11 => return Err(Error::Offline),
                _ => return rejected("the mouse rejected the command"),
            }
        }
        rejected("the mouse is busy")
    }

    fn ask(&self, cmd: u8, target: u8) -> Result<Vec<u8>> {
        self.call(&[0xa1, cmd, target], 64, 150, false)
    }

    /// Through the receiver, without this commands fail after an error.
    fn check(&self) -> Result<()> {
        if self.receiver && self.ask(0x0f, 1).is_err() { self.ask(0x0f, 0x0f).map(drop) } else { Ok(()) }
    }

    fn block(&self) -> Result<Vec<u8>> {
        self.check()?;
        let mut b = self.call(&[0xa1, 0x12], 64, 400, true)?;
        b.truncate(BLOCK);
        if (1..=4).contains(&b[COUNT]) && b[ACTIVE] < b[COUNT] && b[KEYS..KEYS + 56] != [0; 56] { Ok(b) } else { rejected("the settings block does not have the expected format") }
    }

    fn part(&self, cmd: u8, part: u8, data: &[u8], len: u8, wait: u64) -> Result<()> {
        self.call(&[&[0xa1, cmd, 0x0f, len, 0, 0, part, 0, 0, 0, 0, 0, 0, 0, 0, 0], data].concat(), 64, wait, false).map(drop)
    }

    /// `b` is the block that was read, with the change applied.
    fn store(&self, id: &str, b: &[u8]) -> Result<()> {
        self.check()?;
        match self.kind {
            Wired(_) => {
                self.d.set(&[&[0xa0, 0x11][..], &[0; 14], b].concat(), HEAD + BLOCK + 1)?;
                self.d.port().pause(300);
                self.d.get(0xa1, 64, 2)?;
            }
            Wireless(v) => match id {
                "rate" | "motion_sync" | "slamclick" | "max_fps" => {
                    let filters = [0, 1, 2, 3, 4].map(|n| b[KEYS + 7 * n + 6]);
                    let glass = &b[GLASS..GLASS + (v == V2) as usize];
                    self.part(0x15, 0, &[&[b[MOTION], b[RATE], b[FLAGS], b[SAVING]], &filters[..], &[b[DEEP]], glass].concat(), 0x0a, 150)?;
                }
                BUTTONS => {
                    self.part(0x16, 1, &b[KEYS..KEYS + 28], 0x1c, 880)?;
                    self.part(0x16, 2, &b[KEYS + 28..KEYS + 56], 0x1c, 880)?;
                }
                _ => {
                    let head = [0, b[LIFT_LED], b[LOD], b[SNAP], b[RIPPLE], b[ANGLE_TUNE], b[COUNT], b[ACTIVE]];
                    self.part(0x14, 0, &[&head, &b[STAGE..STAGE + 20]].concat(), 0x1c, 880)?;
                }
            },
            Receiver => return rejected("unknown mouse"),
        }
        let now = self.block()?;
        // The active stage may have changed with the mouse button.
        let same = |i: &usize| now[*i] == b[*i] || (*i == ACTIVE && id != "dpi_stage");
        if (0..=WIRED_FPS).all(|i| same(&i)) { Ok(()) } else { rejected("the mouse did not store the change") }
    }

    fn names(&self) -> &'static [&'static str] {
        match self.kind {
            Wireless(_) => &CORDLESS,
            Wired(V2) => &CORDED,
            _ => &[],
        }
    }

    fn rates(&self) -> &'static [(u8, &'static str)] {
        match self.kind {
            Wireless(V2) => &[(0x40, "125 Hz"), (8, "1000 Hz"), (0x80, "1000 Hz, power saving"), (4, "2000 Hz"), (2, "4000 Hz")],
            Wireless(V1) => &[(8, "1000 Hz"), (4, "2000 Hz"), (2, "4000 Hz")],
            _ => &[(8, "1000 Hz"), (4, "2000 Hz"), (2, "4000 Hz"), (1, "8000 Hz")],
        }
    }

    fn fps(&self) -> Option<(usize, u8)> {
        match self.kind {
            Wireless(V2) => Some((FLAGS, FPS)),
            Wired(V2) => Some((WIRED_FPS, 1)),
            _ => None,
        }
    }

    /// Toggles: position and bit.
    fn flags(&self) -> Vec<(&'static str, &'static str, usize, u8)> {
        let mut f = vec![("motion_sync", "Motion Sync", MOTION, 1), ("angle_snap", "Angle snapping", SNAP, 1), ("slamclick", "Ignore clicks when setting the mouse down", FLAGS, SLAM)];
        if let Wireless(_) = self.kind {
            f.push(("ripple", "Ripple control", RIPPLE, 1));
        }
        f.extend(self.fps().map(|(at, bit)| ("max_fps", "Sensor always at maximum frame rate", at, bit)));
        f
    }
}

fn link(d: &Dev, v: Variant) -> Result<Link<'_>> {
    let mut l = Link { d, kind: v, receiver: v == Receiver };
    if l.receiver {
        l.check()?;
        let r = l.ask(0x0e, 0)?;
        let paired = MODELS.iter().find(|m| (m.vid, m.pid) == (word(&r, 0), word(&r, 2))).map(|m| m.proto);
        l.kind = match paired {
            Some(Proto::Endgame(k @ Wireless(_))) => k,
            _ => return rejected("the receiver has an unknown mouse paired"),
        };
    }
    Ok(l)
}

fn codes(l: &Link, b: &[u8]) -> Vec<u32> {
    (0..l.names().len()).map(|i| &b[KEYS + 7 * i..]).map(|k| u32::from_be_bytes([0, k[0], k[1], k[2]]) | if k[3..6] == [0; 3] { 0 } else { OTHER }).collect()
}

pub(super) fn fit(dpi: u16) -> u16 {
    if dpi > 10000 { round(dpi, 50) } else { dpi }
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let l = link(d, v)?;
    let b = l.block()?;
    let list = |id, label, o: &[(u8, &str)], now: u8| known(unread(id, PERFORMANCE, label, Kind::Choice { options: o.iter().map(|o| opt(o.0, o.1)).collect() }, ""), now);
    let mut s = vec![Setting { help: if l.kind != v || matches!(v, Wired(_)) { "" } else { "Wired, the mouse does not exceed 1000 Hz." }, ..list("rate", "Polling rate", l.rates(), b[RATE]) }];
    let v1 = matches!(l.kind, Wireless(V1) | Wired(V1));
    if l.kind != Wireless(V1) {
        s.push(known(nth("dpi_stage", STAGES, "Active stage", b[COUNT]), b[ACTIVE] + 1));
    }
    let (min, max, step) = if v1 { (50, 26000, 50) } else { (10, 30000, 10) };
    s.extend((0..b[COUNT] as usize).map(|i| known(stage(i, min, max, step), word(&b, STAGE + 5 * i + 1))));
    // Glass mode uses another scale.
    if v1 {
        s.push(list("lod", "Lift-off distance", &[(1, "1 mm"), (2, "2 mm")], b[LOD]));
    } else if b[GLASS] == 0 {
        s.push(list("lod", "Lift-off distance", &[(0, "0.7 mm"), (1, "0.8 mm"), (2, "0.9 mm"), (3, "1 mm"), (4, "1.1 mm"), (5, "1.2 mm"), (6, "1.3 mm"), (7, "1.4 mm"), (8, "1.5 mm"), (9, "1.6 mm"), (10, "1.7 mm")], b[LOD]));
    }
    s.extend(l.flags().into_iter().map(|(id, label, at, bit)| with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), b[at] & bit != 0)));
    if !l.names().is_empty() {
        let mut o = actions(&ACTIONS);
        o.extend(key_actions(2).filter(|a| !a.value.ends_with("00")));
        s.push(buttons(l.names(), o, ALONE, COMBO, &[codes(&l, &b)]));
    }
    if l.receiver {
        s.push(l.ask(0xb4, 0).map_or_else(|_| battery(255, false), |r| battery(r[0], false)));
    }
    Ok(s)
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let l = link(d, v)?;
    let mut b = l.block()?;
    if let Some((_, _, at, bit)) = l.flags().into_iter().find(|f| f.0 == id) {
        b[at] = if i.n != 0 { b[at] | bit } else { b[at] & !bit };
        return l.store(id, &b);
    }
    match id {
        "rate" => b[RATE] = i.n as u8,
        "dpi_stage" if i.n <= b[COUNT] as u16 => b[ACTIVE] = i.n as u8 - 1,
        "lod" => b[LOD] = i.n as u8,
        BUTTONS => {
            let mut now = codes(&l, &b);
            remap(std::slice::from_mut(&mut now), i, LEFT)?;
            for (_, at, code) in &i.buttons {
                let [_, kind, a, c] = code.to_be_bytes();
                if kind == 2 && (c == 0 || a > 0x0f) {
                    return invalid("a key is required, and modifiers must be the left-hand ones");
                }
                b[KEYS + 7 * at..][..6].copy_from_slice(&[kind, a, c, 0, 0, 0]);
            }
        }
        _ => match place(&DPI, id).filter(|n| *n < b[COUNT] as usize) {
            Some(n) => {
                let at = STAGE + 5 * n;
                let dpi = fit(i.n).to_le_bytes();
                b[at + 1..at + 3].copy_from_slice(&dpi);
                // With split axes, the vertical one stays as it was.
                if b[at] == 0 {
                    b[at + 3..at + 5].copy_from_slice(&dpi);
                }
            }
            None => return invalid("unknown setting"),
        },
    }
    l.store(id, &b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    #[derive(Clone)]
    struct Egg {
        block: Vec<u8>,
        pid: u16,
        long: bool,
        status: u8,
        stuck: bool,
    }

    /// The read response is prepared with each command.
    fn answer(m: &mut Egg, b: &[u8]) -> Vec<Vec<u8>> {
        let ok = |data: &[u8], len: usize| vec![padded(&[&[0xa1, m.status][..], &[0; 14], data].concat(), len)];
        if b[0] == 0xa0 {
            assert!(b.len() == 1041 && b[1] == 0x11 && b[2..16] == [0; 14] && m.long);
            if !m.stuck { m.block = b[16..1040].to_vec(); }
            return ok(&[], 64);
        }
        assert!(b.len() == 64 && b[0] == 0xa1 && b[4..6] == [0; 2]);
        let (p, k) = (&b[16..], &mut m.block);
        match b[1] {
            0x0f => ok(&[], 64),
            0x0e => ok(&[&[0x67, 0x33], &m.pid.to_le_bytes()[..], &[0x83, 0x19, 1, 7]].concat(), 64),
            0xb4 => ok(&[0x41, 0x33, 0x0f], 64),
            0x12 => ok(k, 1041),
            _ if m.stuck => ok(&[], 64),
            0x14 => {
                for (n, at) in [LIFT_LED, LOD, SNAP, RIPPLE, ANGLE_TUNE, COUNT, ACTIVE].into_iter().enumerate() { k[at] = p[n + 1]; }
                k[STAGE..STAGE + 20].copy_from_slice(&p[8..28]);
                ok(&[], 64)
            }
            0x15 => {
                for (n, at) in [MOTION, RATE, FLAGS, SAVING].into_iter().enumerate() { k[at] = p[n]; }
                k[DEEP] = p[9];
                ok(&[], 64)
            }
            0x16 => {
                let at = KEYS + 28 * (b[6] as usize - 1);
                k[at..at + 28].copy_from_slice(&p[..28]);
                ok(&[], 64)
            }
            c => panic!("command {c:02x}"),
        }
    }

    /// Data read from an OP1 8K v2 with firmware 1.11, according to libyolk.
    fn dump() -> Vec<u8> {
        let hex = "00000000000101000103000A000001FFFF0001010000FF0102FF0000010300FF00010400400640060020032003004006400600800C800C000100000000F100020000000\
                   0F1000400000000080010000000000800080000000008\
                   09F100000000080101000000000801FF0000000008000001010000000000";
        let hex: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
        padded(&(0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<_>>(), BLOCK)
    }

    fn mouse(v: Variant, block: Vec<u8>) -> SimMouse<Egg> {
        Sim::new(Egg { block, pid: 0x1984, long: matches!(v, Wired(_)), status: 1, stuck: false }, answer).mouse(Proto::Endgame(v))
    }

    #[test]
    fn wired() {
        let mut m = mouse(Wired(V2), dump());
        for (id, v) in [("rate", json!(1)), ("dpi_1", json!(1600)), ("dpi_stage", json!(1)), ("lod", json!(3)), ("max_fps", json!(true)), ("slamclick", json!(true)), ("motion_sync", json!(false))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert!(!m.has("battery") && !m.has("dpi_2") && !m.has("ripple"));
        assert_eq!(m.val(BUTTONS)["4"]["n"], "00001000");
        m.round(&[]);
        let mut m = mouse(Wired(V2), dump());
        let sent = m.set("dpi_1", json!(800)).unwrap();
        let store = sent.iter().find(|b| b[0] == 0xa0).unwrap();
        let mut want = dump();
        want[STAGE..STAGE + 5].copy_from_slice(&[0, 0x20, 3, 0x20, 3]);
        assert_eq!((store.len(), &store[16..1040]), (1041, &want[..]));
        let mut m = mouse(Wired(V1), dump());
        assert!(!m.has(BUTTONS) && !m.has("max_fps"));
        assert_eq!(m.val("lod"), Value::Null);
        m.round(&[]);
    }

    /// Commands captured from the original application.
    #[test]
    fn wireless() {
        let mut b = dump();
        for (at, v) in [(ANGLE_TUNE, 0), (DEEP, 3), (SAVING, 1), (RATE, 8), (FLAGS, 1), (LIFT_LED, 1), (LOD, 3), (RIPPLE, 0), (COUNT, 4), (ACTIVE, 1)] {
            b[at] = v;
        }
        let mut m = mouse(Receiver, b.clone());
        assert_eq!((m.val("battery"), m.val("rate"), m.val("dpi_stage")), (json!("65 %"), json!(8), json!(2)));
        let mut last = |id: &str, v: Value, cmd: u8| m.set(id, v).unwrap().into_iter().filter(|b| b[1] == cmd).map(|b| b[..44].to_vec()).collect::<Vec<_>>();
        let s = last("rate", json!(4), 0x15);
        assert_eq!((&s[0][..16], &s[0][16..27]), (&[0xa1, 0x15, 0x0f, 0x0a, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0][..], &[0, 4, 1, 1, 0xf1, 0xf1, 8, 8, 8, 3, 0][..]));
        let s = last("lod", json!(8), 0x14);
        assert_eq!((&s[0][..4], &s[0][16..24], &s[0][24..29]), (&[0xa1, 0x14, 0x0f, 0x1c][..], &[0, 1, 8, 0, 0, 0, 4, 1][..], &[0, 0x40, 6, 0x40, 6][..]));
        let s = last(BUTTONS, json!({"4": {"n": "00020204"}, "5": {"n": "0020ea00"}}), 0x16);
        assert_eq!(s.iter().map(|b| (b[3], b[6])).collect::<Vec<_>>(), [(0x1c, 1), (0x1c, 2)]);
        assert_eq!((&s[0][37..44], &s[1][16..23]), (&[2, 2, 4, 0, 0, 0, 8][..], &[0x20, 0xea, 0, 0, 0, 0, 8][..]));
        m.round(&[]);
        for v in [json!({"1": {"n": "00ff0000"}}), json!({"4": {"n": "00020200"}}), json!({"4": {"n": "00022004"}})] {
            assert!(m.set(BUTTONS, v).is_err());
        }
        // Split axes are preserved.
        b[STAGE] = 1;
        let mut m = mouse(Receiver, b);
        m.set("dpi_1", json!(10010)).unwrap();
        m.sim.edit(|m| assert_eq!(m.block[STAGE..STAGE + 5], [1, 0x10, 0x27, 0x40, 6]));
    }

    #[test]
    fn doubtful_data() {
        let mut m = mouse(Receiver, dump());
        m.all();
        m.sim.edit(|m| m.stuck = true);
        assert!(m.set("lod", json!(5)).is_err());
        let d = m.sim.dev();
        for f in [|m: &mut Egg| m.pid = 0x1970, |m: &mut Egg| (m.pid, m.block[COUNT]) = (0x1984, 0), |m: &mut Egg| m.status = 0x11, |m: &mut Egg| m.status = 3] {
            m.sim.edit(f);
            assert!(read(&d, Receiver).is_err());
        }
    }
}
