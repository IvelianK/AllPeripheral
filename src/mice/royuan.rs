// SPDX-FileCopyrightText: 2026 Fhrrrzy
// SPDX-FileCopyrightText: 2026 Daniel
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Fantech Yari E and VGN Dragonfly, with a RongYuan chip. The author of vgn-tools could not try these VGN on a real one.

use super::{compx::battery, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Brand {
    Yari,
    /// Maximum DPI.
    Vgn(u16),
}
use Brand::*;

#[derive(Clone, Copy)]
pub struct Variant {
    pub radio: bool,
    pub model: Brand,
}

const HZ: [(u16, u8); 7] = [(125, 8), (250, 4), (500, 2), (1000, 1), (2000, 0x84), (4000, 0x82), (8000, 0x81)];
const VGN_DEBOUNCES: [u8; 7] = [1, 2, 3, 4, 8, 15, 20];
const VGN_SLEEPS: [u16; 6] = [10, 30, 60, 120, 300, 600];
const SLOTS: [&str; 6] = ["Left", "Right", "Wheel", "Forward", "Back", "DPI button"];
const LEFT: u32 = 0x0100_f000;
const ACTIONS: [Act; 16] = [
    (LEFT, "Left click"), (0x0100_f100, "Right click"), (0x0100_f200, "Middle click"), (0x0100_f300, "Back"), (0x0100_f400, "Forward"), (0x1400_0000, "Cycle DPI"), (0x1400_0100, "DPI up"), (0x1400_0200, "DPI down"), (0x0300_cd00, "Play/pause"),
    (0x0300_b500, "Next track"), (0x0300_b600, "Previous track"), (0x0300_e900, "Volume up"), (0x0300_ea00, "Volume down"), (0x0300_e200, "Mute"), (0x0300_9201, "Calculator"), (0, "Disabled"),
];
const OTHER: u32 = 0xffff_ffff;
/// Id, name, position in the block and command that changes it.
const SIMPLE: [(&str, &str, usize, u8); 6] = [
    ("debounce", "Debounce time", 9, 4), ("wheel_debounce", "Wheel debounce time", 10, 5), ("lod", "Lift-off distance", 16, 0x11), ("angle_snap", "Angle snapping", 17, 0x12), ("ripple", "Ripple control", 18, 0x13), ("motion_sync", "Motion Sync", 19, 0x14),
];
/// Id, name, position and command.
const SLEEPS: [(&str, &str, usize, u8); 2] = [("sleep", "Sleep when idle after", 11, 6), ("sleep_bt", "Sleep over Bluetooth after", 13, 7)];

/// Their commands do not name a profile, unlike those of the stages and buttons.
pub(super) fn common(id: &str) -> bool {
    id == "rate" || SIMPLE.iter().any(|s| s.0 == id) || SLEEPS.iter().any(|s| s.0 == id)
}

fn send(d: &Dev, v: Variant, data: &[u8]) -> Result<()> {
    let mut b = padded(&[&[0], data].concat(), 65);
    if v.model != Yari && data[0] == 0x9f {
        // The only one with its sum right after four bytes.
        b[5] = 0x60;
        return d.set(&b, 65);
    }
    b[8] = 255 - b[1..8].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    d.set(&b, 65)
}

fn reply(d: &Dev) -> Result<Vec<u8>> {
    let r = d.get(0, 65, 65)?;
    Ok(r[1..].to_vec())
}

/// For the receiver.
fn order(d: &Dev, v: Variant, data: &[u8]) -> Result<()> {
    if v.model == Yari { d.set(&[&[0], data].concat(), 65) } else { send(d, v, data) }
}

/// Waits until the receiver has a flag of its state on, and returns that state.
fn state(d: &Dev, v: Variant, flag: usize) -> Result<Vec<u8>> {
    for _ in 0..12 {
        order(d, v, &[0xf7])?;
        d.port().pause(20);
        let r = reply(d)?;
        if r[4] != 0 {
            return Err(Error::Offline);
        }
        if r[flag] == 1 || v.model != Yari && r[flag] != 0 {
            return Ok(r);
        }
        d.port().pause(30);
    }
    Err(Error::Offline)
}

const CAN_READ: usize = 0;
const CAN_SEND: usize = 5;

fn put(d: &Dev, v: Variant, data: &[u8]) -> Result<()> {
    if v.radio {
        // The receiver can also carry a keyboard.
        order(d, v, &[0xf6, 5])?;
        d.port().pause(25);
        state(d, v, CAN_SEND)?;
    }
    send(d, v, data)?;
    d.port().pause(60);
    Ok(())
}

fn ask(d: &Dev, v: Variant, data: &[u8]) -> Result<Vec<u8>> {
    put(d, v, data)?;
    if v.radio {
        state(d, v, CAN_READ)?;
        order(d, v, &[0xfc])?;
        d.port().pause(20);
    }
    reply(d)
}

fn block(d: &Dev, v: Variant, data: &[u8]) -> Result<Vec<u8>> {
    let r = ask(d, v, data)?;
    if r[0] == data[0] { Ok(r) } else { rejected("the settings block does not have the expected format") }
}

fn all(d: &Dev, v: Variant) -> Result<Vec<u8>> {
    // Other mice share this chip and its numbers.
    let r = block(d, v, &[0x8f])?;
    if v.model == Yari && r[1..5] != [0x4d, 0x0c, 0, 0] {
        return rejected("unknown mouse model");
    }
    let r = block(d, v, &[0x9f])?;
    if r[8] < 4 { Ok(r) } else { rejected("the settings block does not have the expected format") }
}

fn steps(d: &Dev, v: Variant, profile: u8) -> Result<Vec<u8>> {
    let r = block(d, v, &[0x90, profile])?;
    if (1..=6).contains(&r[3]) && r[2] < r[3] { Ok(r) } else { rejected("the settings block does not have the expected format") }
}

/// Keys are stored as a list of up to two modifiers and one key.
fn code(b: &[u8]) -> u32 {
    if b[0] != 0 {
        return if ACTIONS.iter().any(|a| a.0.to_be_bytes() == *b) { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } else { OTHER };
    }
    let (mut mask, mut key) = (0, 0);
    for k in b.iter().filter(|k| **k != 0) {
        match k.wrapping_sub(usages::MODIFIERS) {
            m @ 0..8 => mask |= 1u32 << m,
            _ if key == 0 => key = *k,
            _ => return OTHER,
        }
    }
    mask << 8 | key as u32
}

fn field(v: Variant, code: u32) -> Result<[u8; 4]> {
    let [kind, _, mask, key] = code.to_be_bytes();
    if kind != 0 {
        return Ok(code.to_be_bytes());
    }
    let keys: Vec<u8> = (0..8).filter(|b| mask >> b & 1 != 0).map(|b| usages::MODIFIERS + b).chain((key != 0).then_some(key)).collect();
    if v.model != Yari {
        // From the first place, and with the left modifiers only.
        if keys.len() > 3 || keys.len() > 1 && mask > 0x0f || code == 0x8000 {
            return invalid("this mouse accepts one key with up to two modifiers");
        }
        return Ok([&[0], &keys[..], &[0; 3]].concat()[..4].try_into().unwrap_or_default());
    }
    Ok(match keys[..] {
        [] => [0; 4],
        [a] => [0, 0, a, 0],
        [a, b] => [0, 0, a, b],
        [a, b, c] => [0, a, b, c],
        _ => return invalid("this mouse accepts one key with up to two modifiers"),
    })
}

/// The response does not say what it answers, so the types are checked.
fn table(d: &Dev, v: Variant) -> Result<Vec<u32>> {
    let r = ask(d, v, &[0x81, 0, 1])?;
    if r[..24].chunks(4).all(|b| b[0] < 0x80) && r[..24].iter().any(|b| *b != 0) { Ok(r[..24].chunks(4).map(code).collect()) } else { rejected("the settings block does not have the expected format") }
}

/// Those of VGN say the place in the list.
fn lods(v: Variant) -> Vec<Opt> {
    match v.model {
        Yari => vec![opt(1, "1 mm"), opt(2, "2 mm")],
        Vgn(36000) => vec![opt(0, "1 mm"), opt(1, "2 mm")],
        Vgn(_) => vec![opt(0, "0.7 mm"), opt(1, "1 mm"), opt(2, "2 mm")],
    }
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let r = all(d, v)?;
    let st = steps(d, v, r[8])?;
    let (hz, max) = match v.model {
        Yari => (&HZ[..4], 12000),
        Vgn(max) => (&HZ[..], max),
    };
    let list: Vec<u16> = hz.iter().map(|h| h.0).collect();
    let mut s = vec![];
    if v.model == Yari {
        s.push(profile(4, r[8] + 1));
    }
    s.extend([
        hz.iter().find(|h| h.1 == r[15]).map_or(rate(&list), |h| known(rate(&list), h.0)),
        with(span("stages", STAGES, "Number of stages", 1, 6, 1, ""), st[3]),
        with(nth("dpi_stage", STAGES, "Active stage", st[3]), st[2] + 1),
    ]);
    for i in 0..st[3] as usize {
        s.push(known(stage(i, 50, max, 50), word(&st, 8 + 2 * i)));
        s.push(stage_color(i, [st[40 + 3 * i], st[41 + 3 * i], st[42 + 3 * i]]));
    }
    let yari = v.model == Yari;
    s.extend(SIMPLE.into_iter().filter(|f| yari || f.0 != "wheel_debounce").map(|(id, label, at, _)| match id {
        "debounce" if !yari => known(unread(id, PERFORMANCE, label, Kind::Choice { options: VGN_DEBOUNCES.map(|n| opt(n, format!("{n} ms"))).to_vec() }, ""), r[at]),
        "debounce" => known(span(id, PERFORMANCE, label, 0, 30, 1, "ms"), r[at]),
        "wheel_debounce" => known(span(id, PERFORMANCE, label, 0, 20, 1, "ms"), r[at]),
        "lod" => known(unread(id, PERFORMANCE, label, Kind::Choice { options: lods(v) }, ""), r[at]),
        _ => with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), r[at] == 1),
    }));
    if yari {
        s.extend(SLEEPS.map(|(id, label, at, _)| known(span(id, "Power", label, 10, 3600, 10, "s"), word(&r, at))));
    } else {
        let name = |n: u16| if n < 60 { format!("{n} s") } else { format!("{} min", n / 60) };
        s.push(known(unread("sleep", "Power", SLEEPS[0].1, Kind::Choice { options: VGN_SLEEPS.map(|n| opt(n, name(n))).to_vec() }, ""), word(&r, 11)));
        s.push(with(unread("performance", PERFORMANCE, "Performance mode", Kind::Toggle, ""), block(d, v, &[0x95])?[1] != 0));
        // The first version of the Dragonfly 3 Pro Max cannot turn its sensor.
        if max > 36000 || word(&block(d, v, &[0x8f])?, 5) >= 0x0812 {
            let kind = Kind::Range { min: -90.0, max: 90.0, step: 1.0, unit: "°" };
            s.push(known(unread("rotation", PERFORMANCE, "Sensor rotation", kind, "Makes up for holding the mouse at an angle."), block(d, v, &[0x98])?[1] as i8));
        }
    }
    // The source does not say how to change the buttons of the other profiles.
    if r[8] == 0 {
        let mut o = actions(&ACTIONS);
        o.extend(key_actions(0));
        // The right Windows key.
        o.retain(|a| yari || a.value != "00008000");
        s.push(buttons(&SLOTS, o, ALONE, "0000", &[table(d, v)?]));
    }
    if v.radio || !yari {
        let level = if v.radio { state(d, v, CAN_SEND)?[2] } else { block(d, v, &[0x8a])?[1] };
        s.push(battery(if level == 0 { 255 } else { level }, false));
    }
    Ok(s)
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let now = all(d, v)?[8];
    if let Some(s) = SIMPLE.iter().find(|s| s.0 == id) {
        return put(d, v, &[s.3, n]);
    }
    if let Some(s) = SLEEPS.iter().find(|s| s.0 == id) {
        let [lo, hi] = i.n.to_le_bytes();
        put(d, v, &[s.3, lo, hi])?;
        // The program of VGN always changes both.
        return if v.model == Yari { Ok(()) } else { put(d, v, &[SLEEPS[1].3, lo, hi]) };
    }
    match id {
        "profile" => {
            put(d, v, &[2, n - 1])?;
            d.port().pause(60);
            Ok(())
        }
        "performance" => put(d, v, &[0x15, n]),
        "rotation" => put(d, v, &[0x18, n]),
        "rate" => {
            let Some(r) = HZ.iter().find(|h| h.0 == i.n) else { return invalid("unknown rate") };
            put(d, v, &[8, r.1])
        }
        BUTTONS if now == 0 => {
            let order = remap(&mut [table(d, v)?], i, LEFT)?;
            let new = order.iter().map(|(_, at, c)| Ok((*at as u8, field(v, *c)?))).collect::<Result<Vec<_>>>()?;
            for (at, f) in new {
                put(d, v, &[&[0, at, 0, 0, 0, 0, 0, 0], &f[..]].concat())?;
            }
            Ok(())
        }
        _ => {
            let mut b = steps(d, v, now)?;
            match (id, place(&DPI[..6], id), place(&COLORS[..6], id)) {
                ("stages", ..) => {
                    // A stage that was never used can hold no DPI.
                    let last = b[3] as usize - 1;
                    for new in last + 1..n as usize {
                        if word(&b, 8 + 2 * new) < 50 || word(&b, 24 + 2 * new) < 50 {
                            for axis in [8, 24] {
                                b.copy_within(axis + 2 * last..axis + 2 * last + 2, axis + 2 * new);
                            }
                        }
                    }
                    (b[2], b[3]) = (b[2].min(n - 1), n);
                }
                ("dpi_stage", ..) => b[2] = n - 1,
                (_, Some(at), _) => {
                    let (x, y) = (8 + 2 * at, 24 + 2 * at);
                    let split = vertical(word(&b, x), word(&b, y), i.n);
                    b[x..x + 2].copy_from_slice(&i.n.to_le_bytes());
                    b[y..y + 2].copy_from_slice(&split.to_le_bytes());
                }
                (.., Some(at)) => b[40 + 3 * at..43 + 3 * at].copy_from_slice(&i.color),
                _ => return invalid("unknown setting"),
            }
            (b[0], b[1], b[7]) = (0x10, now, 0);
            put(d, v, &b)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;

    #[derive(Clone)]
    struct Mem {
        id: Vec<u8>,
        all: Vec<u8>,
        dpi: Vec<u8>,
        keys: Vec<u8>,
        asleep: u8,
        out: Vec<u8>,
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 65 && b[0] == 0);
        let b = &b[1..];
        let r = match b[0] {
            0xf6 => return vec![],
            0xf7 => vec![1, 0, 77, 0, m.asleep, 1],
            0xfc => m.out.clone(),
            c => {
                assert_eq!(b[7], 255 - b[..7].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
                m.out = match c {
                    0x8f => m.id.clone(),
                    0x9f => m.all.clone(),
                    0x90 => m.dpi.clone(),
                    0x81 => m.keys.clone(),
                    _ => {
                        match c {
                            0 => m.keys[4 * b[1] as usize..4 * b[1] as usize + 4].copy_from_slice(&b[8..12]),
                            2 => m.all[8] = b[1],
                            6 | 7 => m.all[2 * c as usize - 1..2 * c as usize + 1].copy_from_slice(&b[1..3]),
                            8 => m.all[15] = b[1],
                            0x10 => m.dpi[1..].copy_from_slice(&b[1..]),
                            _ => m.all[SIMPLE.iter().find(|s| s.3 == c).unwrap().2] = b[1],
                        }
                        return vec![];
                    }
                };
                m.out.clone()
            }
        };
        vec![padded(&[&[0], &r[..]].concat(), 65)]
    }

    fn mem() -> Mem {
        // Captured from a real mouse.
        let axis = [0x90, 1, 0x20, 3, 0xb0, 4, 0x40, 6, 0x80, 0x0c, 0, 0, 0, 0, 0, 0];
        let colors = [0xff, 0, 0, 0, 0xff, 0, 0, 0, 0xff, 0xff, 0xff, 0, 0, 0xff, 0xff];
        Mem {
            id: padded(&[0x8f, 0x4d, 0x0c, 0, 0, 2, 1, 6], 64),
            all: padded(&[0x9f, 0, 0, 0, 0, 0, 0, 0x60, 0, 3, 3, 0x58, 2, 0x58, 2, 4, 1, 1, 1, 1, 4, 1, 1, 1], 64),
            dpi: padded(&[&[0x90, 0, 1, 5, 0, 0, 0, 0x6f], &axis[..], &axis, &colors].concat(), 64),
            keys: padded(&[1, 0, 0xf0, 0, 1, 0, 0xf1, 0, 1, 0, 0xf2, 0, 1, 0, 0xf4, 0, 1, 0, 0xf3, 0, 0x14, 0, 0, 0], 64),
            asleep: 0,
            out: vec![],
        }
    }

    /// The receiver only returns a response when it is asked for.
    fn radio(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        let r = answer(m, b);
        if matches!(b[1], 0xf7 | 0xfc) { r } else { vec![] }
    }

    #[test]
    fn reads_and_writes() {
        for (on, answer) in [(false, answer as fn(&mut Mem, &[u8]) -> Vec<Vec<u8>>), (true, radio)] {
            let mut m = Sim::new(mem(), answer).mouse(Proto::Royuan(Variant { radio: on, model: Yari }));
            for (id, v) in [("profile", json!(1)), ("rate", json!(250)), ("stages", json!(5)), ("dpi_stage", json!(2)), ("dpi_5", json!(3200)), ("debounce", json!(3)), ("lod", json!(1)), ("sleep", json!(600)), ("motion_sync", json!(true))] {
                assert_eq!(m.val(id), v, "{id}");
            }
            assert_eq!(m.val("dpi_color_2")["colors"], json!(["#00ff00"]));
            assert_eq!(m.has("battery"), on);
            m.set(BUTTONS, json!({"4": {"n": "00000106"}, "5": {"n": "00000317"}, "6": {"n": "00000046"}})).unwrap();
            m.sim.edit(|s| assert_eq!(s.keys[12..24], [0, 0, 224, 6, 0, 224, 225, 0x17, 0, 0, 0x46, 0]));
            assert_eq!(m.val(BUTTONS)["5"]["n"], json!("00000317"));
            assert!(m.set(BUTTONS, json!({"4": {"n": "00000706"}})).is_err() && m.set(BUTTONS, json!({"1": {"n": "00000000"}})).is_err());
            m.round(&COLORS);
            // The last profile written has no known way to change its buttons.
            assert!(m.val("profile") == json!(4) && !m.has(BUTTONS));
            m.sim.edit(|s| *s = mem());
            m.set("stages", json!(6)).unwrap();
            assert_eq!(m.val("dpi_6"), json!(3200));
            m.sim.edit(|s| s.dpi[24] = 0x58);
            m.set("dpi_1", json!(1000)).unwrap();
            m.sim.edit(|s| assert_eq!((word(&s.dpi, 8), word(&s.dpi, 24)), (1000, 0x158)));
        }
    }

    /// What vgn-tools reads and sends.
    fn vgn(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        if b[1] == 0x9f {
            assert_eq!(b[1..9], [0x9f, 0, 0, 0, 0x60, 0, 0, 0]);
            m.out = m.all.clone();
            return vec![[&[0], &m.out[..]].concat()];
        }
        assert_eq!(b[8], 255 - b[1..8].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
        let r = match b[1] {
            0xf6 => return vec![],
            0xf7 => vec![9, 0, 77, 0, m.asleep, 4],
            0xfc => m.out.clone(),
            0x8a | 0x95 | 0x98 => {
                m.out = padded(&[b[1], m.id[b[1] as usize & 31]], 64);
                m.out.clone()
            }
            c @ (0x15 | 0x18) => {
                m.id[c as usize] = b[2];
                return vec![];
            }
            _ => return answer(m, b),
        };
        vec![padded(&[&[0], &r[..]].concat(), 65)]
    }

    fn vgn_radio(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        let r = vgn(m, b);
        if matches!(b[1], 0xf7 | 0xfc) { r } else { vec![] }
    }

    #[test]
    fn vgn_mice() {
        for (radio, max) in [(false, 36000), (true, 42000)] {
            let mut s = mem();
            (s.id[5], s.id[6], s.id[10], s.id[0x15], s.id[0x18]) = (0x12, 8, 64, 1, 0xfd);
            (s.all[15], s.all[16]) = (0x81, 1);
            let mut m = Sim::new(s, if radio { vgn_radio } else { vgn }).mouse(Proto::Royuan(Variant { radio, model: Vgn(max) }));
            for (id, v) in [("rate", json!(8000)), ("lod", json!(1)), ("sleep", json!(600)), ("performance", json!(true)), ("rotation", json!(-3)), ("battery", json!(if radio { "77 %" } else { "64 %" }))] {
                assert_eq!(m.val(id), v, "{id}");
            }
            assert!(!m.has("profile") && !m.has("sleep_bt") && !m.has("wheel_debounce"));
            // Ctrl + Alt + A.
            m.set(BUTTONS, json!({"4": {"n": "00000504"}, "5": {"n": "00000046"}})).unwrap();
            m.set("sleep", json!(300)).unwrap();
            m.sim.edit(|s| assert_eq!((&s.keys[12..20], &s.all[11..15]), (&[0, 224, 226, 4, 0, 0x46, 0, 0][..], &[0x2c, 1, 0x2c, 1][..])));
            assert!(m.set(BUTTONS, json!({"4": {"n": "00001004"}})).is_err());
            m.round(&COLORS);
            m.sim.edit(|s| s.id[6] = 7);
            assert_eq!(m.has("rotation"), max == 42000);
        }
    }

    #[test]
    fn refuses() {
        let edits: [fn(&mut Mem); 5] = [|s| s.id[1] = 0, |s| s.all[8] = 4, |s| s.dpi[3] = 0, |s| s.dpi[2] = 5, |s| s.keys[0] = 0x9f];
        for e in edits {
            let mut m = Sim::new(mem(), answer).mouse(Proto::Royuan(Variant { radio: false, model: Yari }));
            m.sim.edit(e);
            assert!(m.fails());
        }
        let mut m = Sim::new(Mem { asleep: 1, ..mem() }, radio).mouse(Proto::Royuan(Variant { radio: true, model: Yari }));
        assert!(m.fails());
    }
}
