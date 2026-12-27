// SPDX-FileCopyrightText: 2026 Lorenzo
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Darmoshark M3, also sold as Attack Shark M3, through its receiver: over the cable it does not say what it keeps. From darmoshark-m3-configurator.

use super::*;

const LEN: usize = 21;
const HZ: [u16; 3] = [125, 500, 1000];
const LINKED: u8 = 3;
const ALL: u8 = 7;
const STAGE: u8 = 0x40;
const RATE: u8 = 0x41;
const SENSOR: u8 = 0x42;
const DEBOUNCE: u8 = 0x43;
/// Id, name, bit in what it keeps and place in the message.
const TOGGLES: [(&str, &str, u8, usize); 3] = [("ripple", "Ripple control", 2, 3), ("angle_snap", "Angle snapping", 3, 4), ("motion_sync", "Motion Sync", 4, 5)];

/// The answer stays where the previous one was, so what was asked before has to be something else.
fn ask(d: &Dev, what: u8) -> Result<Vec<u8>> {
    d.io.drain(0)?;
    d.set(&[0x51, what], LEN)?;
    for _ in 0..150 {
        // It does not answer until it has something to say.
        if let Ok(r) = d.get(0x51, LEN, 20) && r[1] == what {
            return Ok(r);
        }
        let mut b = [0; 32];
        let n = d.port().read(&mut b, 10)?;
        if n > 2 && b[..3] == [0x54, 0xe4, 2] {
            return Err(Error::Offline);
        }
    }
    Err(Error::Offline)
}

fn all(d: &Dev) -> Result<Vec<u8>> {
    if ask(d, LINKED)?[3..7] != [0x8a, 0x24, 0x12, 0xff] {
        return rejected("the mouse of that receiver is another model");
    }
    let r = ask(d, ALL)?;
    if !(1..=5).contains(&r[17]) || r[4] & 15 >= r[17] { rejected("configuration of unknown format") } else { Ok(r) }
}

pub(super) fn read(d: &Dev) -> Result<Vec<Setting>> {
    let r = all(d)?;
    let n = r[17];
    let mut s = vec![
        known(rate(&HZ), HZ.get((r[4] >> 4) as usize).copied().unwrap_or(0)),
        known(span("stages", STAGES, "Number of stages", 1, 5, 1, ""), n),
        known(nth("dpi_stage", STAGES, "Active stage", n), (r[4] & 15) + 1),
    ];
    s.extend((0..n as usize).map(|i| known(stage(i, 50, 26000, 50), word(&r, 6 + 2 * i))));
    s.push(known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: vec![opt(1, "Low"), opt(2, "High")] }, ""), r[16] & 3));
    s.extend(TOGGLES.map(|(id, name, bit, _)| with(unread(id, PERFORMANCE, name, Kind::Toggle, ""), r[16] >> bit & 1 == 1)));
    s.push(known(span("debounce", PERFORMANCE, "Debounce time", 0, 20, 1, "ms"), r[18]));
    Ok(s)
}

pub(super) fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let mut r = all(d)?;
    let m = match id {
        "rate" => {
            let at = HZ.iter().position(|h| *h == i.n).unwrap_or(0) as u8;
            r[4] = r[4] & 15 | at << 4;
            vec![0x51, RATE, at, at]
        }
        "debounce" => {
            r[18] = n;
            vec![0x51, DEBOUNCE, n]
        }
        _ if id == "lod" || TOGGLES.iter().any(|t| t.0 == id) => {
            match TOGGLES.iter().find(|t| t.0 == id) {
                Some(t) => r[16] = r[16] & !(1 << t.2) | n << t.2,
                None => r[16] = r[16] & !3 | n,
            }
            if !matches!(r[16] & 3, 1 | 2) {
                return invalid("that comes from another program and could not be restored");
            }
            let mut m = vec![0x51, SENSOR, r[16] & 3, 0, 0, 0, 0, 1 + (r[16] >> 6 & 1), 1 + (r[16] >> 7)];
            // These count the other way around.
            for (_, _, bit, at) in TOGGLES {
                m[at] = 2 - (r[16] >> bit & 1);
            }
            m
        }
        _ => {
            match (id, place(&DPI, id)) {
                ("stages", _) => (r[17], r[4]) = (n, r[4] & 0xf0 | (r[4] & 15).min(n - 1)),
                ("dpi_stage", _) => r[4] = r[4] & 0xf0 | (n - 1),
                (_, Some(at)) if at < 5 => r[6 + 2 * at..8 + 2 * at].copy_from_slice(&i.n.to_le_bytes()),
                _ => return invalid("unknown setting"),
            }
            [&[0x51, STAGE], &[r[4] & 15; 3][..], &r[6..16], &[r[17]]].concat()
        }
    };
    d.set(&m, LEN)?;
    // It takes a while to reach the mouse.
    for _ in 0..10 {
        if all(d)?[4..19] == r[4..19] {
            return Ok(());
        }
    }
    rejected("the mouse did not store the change")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    /// What an M3 with firmware 2.0.9r keeps.
    const SNAPSHOT: [u8; LEN] = [0x51, 7, 0, 0x13, 0x13, 3, 0x90, 1, 0x20, 3, 0x40, 6, 0x80, 0x0c, 0xc0, 0x12, 0x35, 5, 8, 0, 0];

    #[derive(Clone)]
    struct Mem {
        now: [u8; LEN],
        pid: u8,
        asleep: bool,
    }

    fn mouse() -> SimMouse<Mem> {
        Sim::new(Mem { now: SNAPSHOT, pid: 0x12, asleep: false }, |m, b| {
            assert!(b.len() == LEN && b[0] == 0x51);
            if m.asleep {
                return vec![vec![0x54, 0xe4, 2, 0]; 2];
            }
            let r = &mut m.now;
            match b[1] {
                3 => return vec![padded(&[0x51, 3, 0, 0x8a, 0x24, m.pid, 0xff, 1], LEN)],
                7 => return vec![vec![0x51, 3], vec![0x54, 0xe4, 1, 0], r.to_vec()],
                0x40 => {
                    r[4] = r[4] & 0xf0 | b[2];
                    r[6..16].copy_from_slice(&b[5..15]);
                    r[17] = b[15];
                }
                0x41 => r[4] = r[4] & 15 | b[2] << 4,
                0x42 => r[16] = 0x20 | b[2] | (2 - b[3]) << 2 | (2 - b[4]) << 3 | (2 - b[5]) << 4 | (b[7] - 1) << 6 | (b[8] - 1) << 7,
                0x43 => r[18] = b[2],
                _ => unreachable!(),
            }
            vec![]
        })
        .mouse(Proto::M3)
    }

    #[test]
    fn m3() {
        mouse().round(&[]);
        let mut m = mouse();
        let want = [("rate", json!(500)), ("dpi_stage", json!(4)), ("stages", json!(5)), ("dpi_5", json!(4800)), ("debounce", json!(8)), ("lod", json!(1)), ("ripple", json!(true)), ("angle_snap", json!(false)), ("motion_sync", json!(true))];
        for (id, v) in want {
            assert_eq!(m.val(id), v, "{id}");
        }
        let mut sent = |id, v| m.set(id, v).unwrap().into_iter().find(|b| b[1] > 7).unwrap();
        // The frames of the documentation and the tests of the source.
        assert_eq!(sent("dpi_stage", json!(3)), padded(&[0x51, 0x40, 2, 2, 2, 0x90, 1, 0x20, 3, 0x40, 6, 0x80, 0x0c, 0xc0, 0x12, 5], LEN));
        assert_eq!(sent("rate", json!(1000)), padded(&[0x51, 65, 2, 2], LEN));
        assert_eq!(sent("lod", json!(2)), padded(&[0x51, 66, 2, 1, 2, 1, 0, 1, 1], LEN));
        assert_eq!(sent("debounce", json!(10)), padded(&[0x51, 67, 10], LEN));
        assert_eq!(sent("stages", json!(2))[1..5], [0x40, 1, 1, 1]);
        m.sim.edit(|m| m.now[16] = 0x34);
        assert!(m.val("lod").is_null() && m.set("ripple", json!(false)).is_err() && m.set("lod", json!(1)).is_ok());
        m.sim.edit(|m| m.asleep = true);
        assert!(m.fails());
        m.sim.edit(|m| (m.asleep, m.pid) = (false, 0x18));
        assert!(m.fails());
    }
}
