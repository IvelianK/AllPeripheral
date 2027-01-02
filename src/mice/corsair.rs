// SPDX-FileCopyrightText: 2023-2026 Nikola Jurkovic
// SPDX-FileCopyrightText: 2026 Emlynix s.r.o.
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Corsair "Bragi" mice: each setting is a property read and written on its own. The mouse stays in hardware mode, so it keeps its buttons and lights.

use super::{compx::battery, *};
use std::hash::{BuildHasher, Hasher, RandomState};

#[derive(Clone, Copy)]
pub struct Variant {
    /// `None`: shared receiver, the paired mouse decides.
    pub spec: Option<Spec>,
    /// 8 the device itself, 9 the mouse behind the receiver; 0 and 1 in the `newer` ones.
    pub to: u8,
    /// Two more bytes in front, and a login before anything else.
    pub newer: bool,
    /// Bytes of each packet.
    pub size: usize,
}

#[derive(Clone, Copy)]
pub struct Spec {
    pub max: u16,
    pub hz: u16,
    /// The two axes are separate properties.
    pub xy: bool,
    pub lift: Lift,
}

pub type Lift = &'static [(u8, &'static str)];
pub const LIFT: Lift = &[(2, "Low"), (3, "Medium"), (4, "High"), (6, "Calibrated")];
pub const LIFT_PLAIN: Lift = &[(2, "Low"), (3, "Medium"), (4, "High")];
pub const LIFT_LOW: Lift = &[(7, "Very low"), (2, "Low"), (3, "Medium"), (4, "High"), (6, "Calibrated")];

const SET: u8 = 1;
const GET: u8 = 2;
const RATE: u8 = 1;
const BRIGHTNESS: u8 = 2;
const LIFT_HEIGHT: u8 = 6;
const ANGLE: u8 = 7;
const LOGIN: u8 = 0x1b;
const BATTERY: u8 = 0x0f;
const CHARGING: u8 = 0x10;
const PID: u8 = 0x12;
const DPI_BOTH: u8 = 0x20;
const DPI_X: u8 = 0x21;
const DPI_Y: u8 = 0x22;
const RESPONSE: u8 = 0xb0;
const FLAGS: [(&str, &str, u8); 2] = [("angle_snap", "Angle snapping", ANGLE), ("button_response", "Fast button response", RESPONSE)];
/// The code is the position, from 1.
const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];

/// Position of the command, and the packet up to it.
fn head(v: Variant, to: u8) -> (usize, Vec<u8>) {
    if v.newer { (3, vec![0, to, 1, 1]) } else { (1, vec![0, to]) }
}

/// `None` if the mouse does not have that property.
fn call(d: &Dev, v: Variant, cmd: u8, prop: u8, value: u16) -> Result<Option<u32>> {
    let [a, b] = value.to_le_bytes();
    let (at, head) = head(v, v.to);
    let r = d.io.ask(&[&head[..], &[cmd, prop, 0, a, b]].concat(), v.size + 1, at + 2, |r| r.get(at) == Some(&cmd))?;
    match (r[at + 1], r.get(at + 2..at + 6)) {
        (0, Some(v)) => Ok(Some(u32::from_le_bytes([v[0], v[1], v[2], v[3]]))),
        (0, None) => rejected("incomplete response"),
        _ => Ok(None),
    }
}

fn get(d: &Dev, v: Variant, prop: u8) -> Result<Option<u32>> {
    call(d, v, GET, prop, 0)
}

fn put(d: &Dev, v: Variant, prop: u8, value: u16) -> Result<()> {
    match call(d, v, SET, prop, value)? {
        Some(_) => Ok(()),
        None => rejected("the mouse does not support the change"),
    }
}

fn spec(d: &Dev, v: Variant) -> Result<Spec> {
    if v.newer {
        // The receiver first, with any number.
        for to in 0..=v.to {
            let token = RandomState::new().build_hasher().finish().to_le_bytes();
            d.io.ask(&[&head(v, to).1, &[LOGIN, 1][..], &token[..4]].concat(), v.size + 1, 1, |_| true)?;
        }
    }
    if let Some(s) = v.spec {
        return Ok(s);
    }
    // The receiver also pairs with keyboards.
    let pid = get(d, v, PID)?.ok_or(Error::Offline)?;
    let paired = MODELS.iter().find(|m| (m.vid as u32, m.pid as u32) == (0x1b1c, pid));
    match paired.map(|m| m.proto) {
        Some(Proto::Corsair(Variant { spec: Some(s), .. })) => Ok(s),
        _ => rejected("the receiver has no known mouse paired"),
    }
}

fn value(now: Option<u32>) -> Value {
    now.map_or(Value::Null, Value::from)
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let spec = spec(d, v)?;
    let mut s = vec![];
    if let Some(now) = get(d, v, if spec.xy { DPI_X } else { DPI_BOTH })? {
        s.push(Setting { help: "Applies to the active stage.", ..known(span("dpi", PERFORMANCE, "DPI", 100, spec.max, 50, ""), now) });
    }
    if let Some(code) = get(d, v, RATE)? {
        let hz: Vec<u16> = RATES.into_iter().filter(|r| *r <= spec.hz).collect();
        s.push(known(rate(&hz), value(hz.get((code as usize).wrapping_sub(1)).map(|r| *r as u32))));
    }
    for (id, label, prop) in FLAGS {
        if let Some(now) = get(d, v, prop)? {
            s.push(known(unread(id, PERFORMANCE, label, Kind::Toggle, ""), match now { 0 => json!(false), 1 => json!(true), _ => Value::Null }));
        }
    }
    if !spec.lift.is_empty() && let Some(now) = get(d, v, LIFT_HEIGHT)? {
        s.push(known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: spec.lift.iter().map(|o| opt(o.0, o.1)).collect() }, ""), now));
    }
    if let Some(now @ 0..=1000) = get(d, v, BRIGHTNESS)? {
        s.push(with(brightness(100), (now + 5) / 10));
    }
    if let Some(level) = get(d, v, BATTERY)? {
        s.push(battery(if level > 1000 { 255 } else { ((level + 5) / 10) as u8 }, get(d, v, CHARGING)? == Some(1)));
    }
    if s.is_empty() { rejected("the mouse does not answer any known property") } else { Ok(s) }
}

/// The battery alone, asked as in `read`, after what says there that the mouse is awake. Empty if there is nothing to save.
pub(super) fn charge(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    spec(d, v)?;
    let Some(level) = get(d, v, BATTERY)? else { return Ok(vec![]) };
    Ok(vec![battery(if level > 1000 { 255 } else { ((level + 5) / 10) as u8 }, get(d, v, CHARGING)? == Some(1))])
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let spec = spec(d, v)?;
    if let Some(f) = FLAGS.iter().find(|f| f.0 == id) {
        return put(d, v, f.2, i.n);
    }
    match id {
        "dpi" if spec.xy => {
            put(d, v, DPI_X, i.n)?;
            put(d, v, DPI_Y, i.n)
        }
        "dpi" => put(d, v, DPI_BOTH, i.n),
        "rate" => match RATES.iter().position(|r| *r == i.n) {
            Some(at) => put(d, v, RATE, at as u16 + 1),
            None => invalid("unknown rate"),
        },
        "brightness" => put(d, v, BRIGHTNESS, i.n * 10),
        "lod" => put(d, v, LIFT_HEIGHT, i.n),
        _ => invalid("unknown setting"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};
    use std::collections::BTreeMap;

    type Props = BTreeMap<u8, u32>;

    fn old_answer(m: &mut Props, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 65 && b[0] == 0 && matches!(b[1], 8 | 9) && b[4] == 0);
        let r = |status: u8, v: u32| padded(&[&[0, b[2], status], &v.to_le_bytes()[..]].concat(), 64);
        vec![vec![1, 0], match (b[2], m.get_mut(&b[3])) {
            (_, None) => r(5, 0),
            (GET, Some(v)) => r(0, *v),
            (SET, Some(v)) => {
                *v = u16::from_le_bytes([b[5], b[6]]) as u32;
                r(0, 0)
            }
            _ => panic!("command {:02x}", b[2]),
        }]
    }

    fn mouse(v: Variant, props: &[(u8, u32)]) -> SimMouse<Props> {
        Sim::new(props.iter().copied().collect(), old_answer).mouse(Proto::Corsair(v))
    }

    #[test]
    fn wired() {
        let spec = Spec { max: 26000, hz: 8000, xy: true, lift: LIFT };
        let mut m = mouse(Variant { spec: Some(spec), to: 8, newer: false, size: 64 }, &[(1, 4), (2, 1000), (6, 3), (7, 0), (0xb0, 1), (0x21, 800), (0x22, 800), (0x0f, 850), (0x10, 1)]);
        for (id, v) in [("dpi", json!(800)), ("rate", json!(1000)), ("lod", json!(3)), ("brightness", json!(100)), ("angle_snap", json!(false)), ("button_response", json!(true)), ("battery", json!("85 %, charging"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        m.round(&[]);
        let head = |s: Vec<Vec<u8>>| s.into_iter().map(|b| b[..7].to_vec()).collect::<Vec<_>>();
        assert_eq!(head(m.set("dpi", json!(800)).unwrap()), [[0, 8, 1, 0x21, 0, 0x20, 3], [0, 8, 1, 0x22, 0, 0x20, 3]]);
        assert_eq!(head(m.set("rate", json!(8000)).unwrap()), [[0, 8, 1, 1, 0, 7, 0]]);
        assert_eq!(head(m.set("brightness", json!(40)).unwrap()), [[0, 8, 1, 2, 0, 0x90, 1]]);
        // What the mouse lacks is not shown, and a foreign value stays unknown.
        let mut m = mouse(Variant { spec: Some(Spec { hz: 1000, xy: false, lift: &[], ..spec }), to: 8, newer: false, size: 64 }, &[(1, 7), (6, 3), (0x20, 5), (0x0f, 5000)]);
        assert_eq!(m.all().iter().map(|s| s.id).collect::<Vec<_>>(), ["dpi", "rate", "battery"]);
        assert_eq!((m.val("dpi"), m.val("rate"), m.val("battery")), (Value::Null, Value::Null, json!("Unknown")));
        m.round(&[]);
        assert!(read(&mouse(Variant { spec: Some(spec), to: 8, newer: false, size: 64 }, &[]).sim.dev(), Variant { spec: Some(spec), to: 8, newer: false, size: 64 }).is_err());
    }

    #[test]
    fn receiver() {
        let shared = Variant { spec: None, to: 9, newer: false, size: 64 };
        let mut m = mouse(shared, &[(0x12, 0x1b80), (1, 4), (0x21, 1600), (0x22, 1600)]);
        assert_eq!(m.val("dpi"), json!(1600));
        assert_eq!(m.set("dpi", json!(18000)).unwrap()[1][..7], [0, 9, 1, 0x21, 0, 0x50, 0x46]);
        let mut m = mouse(shared, &[(0x12, 0x2b32), (1, 4), (0x21, 1600), (0x22, 1600)]);
        assert_eq!(m.set("dpi", json!(26000)).unwrap()[1][..7], [0, 9, 1, 0x21, 0, 0x90, 0x65]);
        // A keyboard, another receiver or a number that does not fit.
        for pid in [0x1b62, 0x1b65, 0x1_1b80] {
            assert!(read(&mouse(shared, &[(0x12, pid), (0x21, 1600)]).sim.dev(), shared).is_err(), "{pid:x}");
        }
    }

    /// Per OpenLinkHub: two more bytes in front, and the login first.
    #[test]
    fn newer_ones() {
        fn answer(m: &mut Props, b: &[u8]) -> Vec<Vec<u8>> {
            assert_eq!(b[2..4], [1, 1]);
            let old = [&[0, 8], &b[4..], &[0, 0]].concat();
            let r = if b[4] == LOGIN { vec![0; 64] } else { old_answer(m, &old[..65]).remove(1) };
            vec![[&[b[1], 1, 1], &r[1..]].concat()]
        }
        for (pid, size, logins) in [(0x2b43, 65, vec![0]), (0x2b1c, 513, vec![0]), (0x2b42, 65, vec![0, 1])] {
            let proto = MODELS.iter().find(|m| (m.vid, m.pid) == (0x1b1c, pid)).unwrap().proto;
            let mut m = Sim::new([(1, 4), (6, 3), (0x20, 800), (0x0f, 850), (0x10, 0)].into(), answer).mouse(proto);
            assert_eq!((m.val("dpi"), m.val("lod"), m.val("battery")), (json!(800), json!(3), json!("85 %")));
            let sent = m.set("dpi", json!(1600)).unwrap();
            assert!(sent.iter().all(|b| b.len() == size));
            let (login, rest) = sent.split_at(logins.len());
            assert_eq!(login.iter().map(|b| (b[1], [b[4], b[5]])).collect::<Vec<_>>(), logins.iter().map(|to| (*to, [0x1b, 1])).collect::<Vec<_>>());
            assert_eq!(rest.iter().map(|b| &b[..9]).collect::<Vec<_>>(), [[0, *logins.last().unwrap(), 1, 1, 1, 0x20, 0, 0x40, 6]]);
        }
    }
}
