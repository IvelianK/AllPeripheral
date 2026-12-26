// SPDX-FileCopyrightText: 2026 open-rk-mg5-web contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Royal Kludge MG5 and M30. From open-rk-mg5-web, which has only tried the MG5.

use super::{compx::battery, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// Whether it goes through the receiver.
    Mg5(bool),
    M30,
}
use Variant::*;

/// Where each thing lives in the settings block, the same in both but for the place.
struct Layout {
    /// By their code.
    hz: &'static [u16],
    rate: usize,
    level: usize,
    lod: usize,
    debounce: usize,
    max_debounce: u16,
    /// Id, name, byte and bit.
    toggles: &'static [(&'static str, &'static str, usize, u8)],
    sleep: usize,
    /// Seconds of each unit of the sleep byte.
    unit: u16,
    sleeps: &'static [u16],
    dpi: usize,
    step: u16,
    max: u16,
    colors: usize,
    slots: [&'static str; 6],
}

const MG5: Layout = Layout {
    hz: &[1000, 500, 250, 125, 8000, 4000, 2000], rate: 1, level: 2, lod: 3, debounce: 4, max_debounce: 20,
    toggles: &[("angle_snap", "Angle snapping", 5, 1), ("glass", "Work on glass", 5, 2), ("ripple", "Ripple control", 5, 0x10), ("motion_sync", "Motion Sync", 5, 0x20)],
    sleep: 8, unit: 30, sleeps: &[0, 30, 60, 120, 180, 300, 600, 900, 1800, 3600], dpi: 11, step: 50, max: 42000, colors: 27,
    slots: ["Left", "Right", "Wheel", "Forward", "Back", "DPI button"],
};
const SMALL: Layout = Layout {
    hz: &[0, 125, 250, 500, 1000], rate: 2, level: 3, lod: 4, debounce: 5, max_debounce: 15,
    toggles: &[("angle_snap", "Angle snapping", 6, 1), ("ripple", "Ripple control", 6, 0x80), ("motion_sync", "Motion Sync", 5, 0x80)],
    sleep: 74, unit: 60, sleeps: &[0, 60, 120, 180, 300, 600, 900, 1800, 3600], dpi: 7, step: 100, max: 24000, colors: 47,
    slots: ["Left", "Right", "Wheel", "Back", "Forward", "DPI button"],
};

const LEFT: u32 = 0x0101_0100;
const ACTIONS: [Act; 17] = [
    (LEFT, "Left click"), (0x0102_0100, "Right click"), (0x0103_0100, "Middle click"), (0x0104_0100, "Back"), (0x0105_0100, "Forward"), (0x0108_0100, "Scroll up"), (0x0109_0100, "Scroll down"), (0x0504_0000, "Cycle DPI"),
    (0x0501_0000, "DPI up"), (0x0502_0000, "DPI down"), (0x0200_00e9, "Volume up"), (0x0200_00ea, "Volume down"), (0x0200_00e2, "Mute"), (0x0200_00cd, "Play/pause"), (0x0200_00b5, "Next track"), (0x0200_00b6, "Previous track"),
    (0, "Disabled"),
];
const M30_BUTTONS: [u32; 6] = [LEFT, 0x0102_0100, 0x0103_0100, 0x0104_0100, 0x0105_0100, 0x0504_0000];
/// Not a code of the mouse: it separates the modifiers from the key.
const KEYS: u16 = 0x7000;

fn code(raw: u32) -> u32 {
    match raw.to_be_bytes() {
        [0, mods, 0, key @ 1..=255] => u32::from_be_bytes([0x70, 0, mods, key]),
        _ => raw,
    }
}

fn raw(code: u32) -> Result<u32> {
    match code.to_be_bytes() {
        [0x70, 0, _, 0] => invalid("a key is required besides the modifiers"),
        [0x70, 0, mods, key] => Ok(u32::from_be_bytes([0, mods, 0, key])),
        _ => Ok(code),
    }
}

fn layout(v: Variant) -> &'static Layout {
    if v == M30 { &SMALL } else { &MG5 }
}

const PAGE: u8 = 0x4f;
const KEY: u8 = 0x30;
const CONFIG: u8 = 0x35;
const ACTIVE: u8 = 0x3a;
const ONLINE: u8 = 0x47;

fn call(d: &Dev, cmd: u8, serial: u8, at: u8, data: &[u8]) -> Result<Vec<u8>> {
    let mut b = padded(&[&[3, 0, 0x50, data.len() as u8, serial, cmd, at], data].concat(), 64);
    b[1] = b[2..63].iter().fold(0, |a: u8, x| a.wrapping_add(*x));
    d.set(&b, 64)?;
    for _ in 0..25 {
        d.port().pause(20);
        // With nothing to say it gives a shorter one.
        let r = d.get(3, 64, 5)?;
        if r.len() >= 16 && r[1] == 0x50 && r[4] == serial {
            return if r[2] == 0 { Ok(r) } else { rejected("the mouse rejected the command") };
        }
    }
    Err(Error::Offline)
}

/// It gives its memory ten bytes at a time.
fn pages(d: &Dev, area: u8, pages: std::ops::Range<u8>) -> Result<Vec<u8>> {
    let mut out = vec![];
    for p in pages {
        let r = call(d, PAGE, 2, area | p, &[])?;
        if r[5] & 0x7f != p {
            return rejected("unknown response");
        }
        out.extend(&r[6..16]);
    }
    Ok(out)
}

fn awake(d: &Dev, air: bool) -> Result<()> {
    if !air || call(d, ONLINE, 1, 0, &[])?[6] == 1 { Ok(()) } else { Err(Error::Offline) }
}

const M30_LEN: usize = 520;
const M30_BLOCK: usize = 400;

fn m30(d: &Dev, cmd: u8, para: u8, data: &[u8]) -> Result<Vec<u8>> {
    let mut b = padded(&[&[9, 0, cmd, para, 1, 0], &(data.len() as u16).to_le_bytes()[..], data].concat(), M30_LEN);
    b[1] = check_sum(&b);
    d.set(&b, M30_LEN)?;
    for _ in 0..8 {
        d.port().pause(50);
        let r = d.get(9, M30_LEN, 3)?;
        if r[2] == cmd {
            return Ok(r);
        }
    }
    Err(Error::Offline)
}

/// The last byte does not count.
fn check_sum(b: &[u8]) -> u8 {
    b[2..M30_LEN - 1].iter().fold(0, |a: u8, x| a.wrapping_add(*x))
}

fn block(d: &Dev, v: Variant) -> Result<Vec<u8>> {
    let l = layout(v);
    let b = match v {
        Mg5(air) => {
            awake(d, air)?;
            let b = pages(d, 0x80, 3..10)?;
            // Other brands and models share the receiver's number.
            if b[54..56] != [0xa5, 0x5a] {
                return rejected("the settings block does not have the expected format");
            }
            b
        }
        M30 => {
            let r = m30(d, 0x44, 0, &[0; M30_BLOCK])?;
            if r.len() != M30_LEN || r[1] != check_sum(&r) {
                return rejected("the settings block does not have the expected format");
            }
            r[8..8 + M30_BLOCK].to_vec()
        }
    };
    let (now, n) = (b[l.level] >> 4, b[l.level] & 0x0f);
    if (1..=6).contains(&n) && (1..=n).contains(&now) { Ok(b) } else { rejected("the DPI stages do not have the expected format") }
}

fn dpi(l: &Layout, raw: u16) -> u32 {
    if raw as u32 >= 30000 / l.step as u32 && l.step == 50 { raw as u32 } else { (raw as u32 + 1) * l.step as u32 }
}

fn codes(d: &Dev) -> Result<Vec<u32>> {
    Ok(pages(d, 0, 0..3)?.as_chunks::<4>().0[..6].iter().map(|b| code(u32::from_be_bytes(*b))).collect())
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let l = layout(v);
    let b = block(d, v)?;
    let mut hz: Vec<u16> = l.hz.iter().copied().filter(|h| *h != 0).collect();
    hz.sort_unstable();
    let mask = if v == M30 { 0x0f } else { 7 };
    let mut s = vec![known(rate(&hz), l.hz.get((b[l.rate] & mask) as usize).copied().unwrap_or(0))];
    let n = b[l.level] & 0x0f;
    s.push(known(span("stages", STAGES, "Number of stages", 1, 6, 1, ""), n));
    s.push(known(nth("dpi_stage", STAGES, "Active stage", n), b[l.level] >> 4));
    for i in 0..n as usize {
        s.push(known(stage(i, l.step, l.max, l.step), dpi(l, word(&b, l.dpi + 2 * i))));
        let at = l.colors + 3 * i;
        s.push(stage_color(i, [b[at], b[at + 1], b[at + 2]]));
    }
    let lod = Kind::Choice { options: [(1, "0.7 mm"), (2, "1 mm"), (3, "2 mm")].map(|o| opt(o.0, o.1)).into() };
    s.push(known(unread("lod", PERFORMANCE, "Lift-off distance", lod, ""), b[l.lod] & 0x0f));
    s.push(known(span("debounce", PERFORMANCE, "Debounce time", 1, l.max_debounce, 1, " ms"), b[l.debounce] & if v == M30 { 0x0f } else { 0xff }));
    for (id, label, at, bit) in l.toggles {
        s.push(with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), b[*at] & bit != 0));
    }
    s.push(known(doze(l.sleeps), b[l.sleep] as u32 * l.unit as u32));
    let mut o = actions(&ACTIONS);
    o.extend(key_actions(KEYS).filter(|a| !a.value.ends_with("00")));
    match v {
        M30 => s.push(Setting { value: Value::Null, help: steel_buttons::UNREAD, ..buttons(&l.slots, o, ALONE, "7000", &[M30_BUTTONS.to_vec()]) }),
        Mg5(_) => {
            s.push(known(choice("sensor", PERFORMANCE, "Sensor mode", &["Office", "High performance", "Competitive"]), b[5] >> 6));
            s.push(buttons(&l.slots, o, ALONE, "7000", &[codes(d)?]));
            let level = pages(d, 0x80, 1..2)?[0];
            s.push(battery(level & 0x7f, level > 0x7f));
        }
    }
    Ok(s)
}

/// Stores one range and checks it. On the M30 the whole block travels, and some only take it with a 1.
fn store(d: &Dev, v: Variant, b: &[u8], at: std::ops::Range<usize>) -> Result<()> {
    for para in [0, 1] {
        match v {
            Mg5(_) => drop(call(d, CONFIG, 49, at.start as u8, &b[at.clone()])?),
            M30 => {
                // Its answer says nothing known, and it may not come.
                match m30(d, 4, para, b) {
                    Ok(_) | Err(Error::Offline) => {}
                    Err(e) => return Err(e),
                }
                d.port().pause(100);
            }
        }
        if block(d, v)?[at.clone()] == b[at.clone()] {
            return Ok(());
        }
    }
    rejected("the mouse did not store the change")
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let l = layout(v);
    let mut b = block(d, v)?;
    let n = i.n as u8;
    let count = (b[l.level] & 0x0f) as usize;
    if let Some((_, _, at, bit)) = l.toggles.iter().find(|t| t.0 == id) {
        b[*at] = b[*at] & !bit | if n != 0 { *bit } else { 0 };
        return store(d, v, &b, *at..at + 1);
    }
    if id == BUTTONS {
        let mut now = [if v == M30 { M30_BUTTONS.to_vec() } else { codes(d)? }];
        let order = remap(&mut now, i, LEFT)?;
        let list = order.iter().map(|o| Ok((o.1, raw(o.2)?))).collect::<Result<Vec<_>>>()?;
        if v == M30 {
            let all = now[0].iter().map(|c| Ok(raw(*c)?.to_be_bytes())).collect::<Result<Vec<_>>>()?;
            return match m30(d, 1, 0, &padded(&all.concat(), 80)) {
                Ok(_) | Err(Error::Offline) => Ok(()),
                Err(e) => Err(e),
            };
        }
        for (at, code) in list {
            call(d, KEY, 32, 4 * at as u8, &code.to_be_bytes())?;
        }
        return if codes(d)? == now[0] { Ok(()) } else { rejected("the mouse did not store the change") };
    }
    // The active stage only changes when it is chosen again.
    let choose = |b: &[u8]| {
        let at = (b[l.level] >> 4) as usize - 1;
        let color = &b[l.colors + 3 * at..][..3];
        call(d, ACTIVE, 80, 0, &[&b[l.level..l.level + 1], &b[l.dpi + 2 * at..][..2], color].concat()).map(drop)
    };
    let at = match id {
        "rate" => {
            let code = l.hz.iter().position(|h| *h == i.n).unwrap_or(0) as u8;
            b[l.rate] = if v == M30 { b[l.rate] & 0xf0 | code } else { code << 4 | code };
            l.rate
        }
        "stages" => {
            b[l.level] = (b[l.level] >> 4).min(n) << 4 | n;
            l.level
        }
        "dpi_stage" => {
            b[l.level] = n << 4 | count as u8;
            if v != M30 {
                return choose(&b);
            }
            l.level
        }
        "lod" => {
            b[l.lod] = b[l.lod] & 0xf0 | n;
            l.lod
        }
        "debounce" => {
            b[l.debounce] = if v == M30 { b[l.debounce] & 0xf0 | n } else { n };
            l.debounce
        }
        "sensor" => {
            b[5] = b[5] & 0x3f | n << 6;
            5
        }
        "sleep" => {
            b[l.sleep] = (i.n / l.unit) as u8;
            l.sleep
        }
        _ => {
            let (stage, at, new) = match (place(&DPI, id), place(&COLORS, id)) {
                (Some(s), _) if s < count => (s, l.dpi + 2 * s, if l.step == 50 && i.n > 30000 { i.n } else { i.n / l.step - 1 }.to_le_bytes().to_vec()),
                (_, Some(s)) if s < count => (s, l.colors + 3 * s, i.color.to_vec()),
                _ => return invalid("unknown setting"),
            };
            if v == M30 && new.len() == 2 {
                let y = at + 20;
                if b[at..at + 2] == b[y..y + 2] {
                    b[y..y + 2].copy_from_slice(&new);
                }
            }
            b[at..at + new.len()].copy_from_slice(&new);
            store(d, v, &b, at..at + new.len())?;
            return if v != M30 && stage + 1 == (b[l.level] >> 4) as usize { choose(&b) } else { Ok(()) };
        }
    };
    store(d, v, &b, at..at + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;

    #[test]
    fn mg5() {
        #[derive(Clone)]
        struct Mem {
            config: Vec<u8>,
            keys: Vec<u8>,
            awake: u8,
        }
        fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
            assert!(b.len() == 64 && b[..3] == [3, b[2..63].iter().fold(0, |a: u8, x| a.wrapping_add(*x)), 0x50]);
            let (at, data) = (b[6] as usize, &b[7..7 + b[3] as usize]);
            let mut r = vec![3, 0x50, 0, 0x0b, b[4], b[6] & 0x7f, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            match b[5] {
                0x47 => r[6] = m.awake,
                0x4f if at < 0x80 => r[6..].copy_from_slice(&m.keys[10 * at..][..10]),
                0x4f if at == 0x81 => r[6] = 0x80 | 55,
                0x4f => r[6..].copy_from_slice(&m.config[10 * (at - 0x83)..][..10]),
                0x35 => m.config[at..at + data.len()].copy_from_slice(data),
                0x30 => m.keys[at..at + 4].copy_from_slice(data),
                0x3a => m.config[2] = data[0],
                c => panic!("{c:x}"),
            }
            vec![vec![3, 0, 2, 0, b[4]], r]
        }
        let mut config = vec![0; 70];
        config[..9].copy_from_slice(&[1, 0, 0x26, 2, 5, 0x50, 32, 16, 4]);
        for (i, dpi) in [7u16, 15, 31, 63, 599, 42000].into_iter().enumerate() {
            config[11 + 2 * i..13 + 2 * i].copy_from_slice(&dpi.to_le_bytes());
        }
        config[54..56].copy_from_slice(&[0xa5, 0x5a]);
        let keys = padded(&[LEFT, 0x0102_0100, 0x0103_0100, 0x0105_0100, 0x0104_0100, 0x0504_0000].map(u32::to_be_bytes).concat(), 30);
        let sim = Sim::new(Mem { config, keys, awake: 1 }, answer);
        let mut m = sim.mouse(Proto::Kludge(Mg5(true)));
        assert_eq!(["dpi_2", "dpi_5", "dpi_6", "sleep", "sensor", "lod"].map(|id| m.val(id)), [800, 30000, 42000, 120, 1, 2].map(|n| json!(n)));
        assert_eq!((m.val("battery"), m.val("ripple"), m.val("motion_sync")), (json!("55 %, charging"), json!(true), json!(false)));
        let sent = |s: Vec<Vec<u8>>| s.into_iter().filter(|b| !matches!(b[5], 0x47 | 0x4f)).map(|b| b[2..7 + b[3] as usize].to_vec()).collect::<Vec<_>>();
        assert_eq!(sent(m.set("rate", json!(8000)).unwrap()), [[0x50, 1, 49, 0x35, 1, 0x44]]);
        assert_eq!(sent(m.set("dpi_1", json!(35000)).unwrap()), [[0x50, 2, 49, 0x35, 11, 0xb8, 0x88]]);
        let color = json!({"effect": "static", "colors": ["#010203"]});
        assert_eq!(sent(m.set("dpi_color_2", color).unwrap()), [&[0x50, 3, 49, 0x35, 30, 1, 2, 3][..], &[0x50, 6, 80, 0x3a, 0, 0x26, 15, 0, 1, 2, 3]]);
        assert_eq!(sent(m.set("glass", json!(true)).unwrap()), [[0x50, 1, 49, 0x35, 5, 0x52]]);
        assert_eq!(sent(m.set(BUTTONS, json!({"4": {"n": "70000106"}})).unwrap()), [[0x50, 4, 32, 0x30, 12, 0, 1, 0, 6]]);
        assert!(m.set(BUTTONS, json!({"1": {"n": "00000000"}})).is_err() && m.set(BUTTONS, json!({"2": {"n": "70000100"}})).is_err());
        m.round(&COLORS);
        sim.edit(|s| s.awake = 0);
        assert!(m.fails());
        sim.edit(|s| (s.awake, s.config[54]) = (1, 0));
        assert!(m.fails());
    }

    #[test]
    fn m30_block() {
        #[derive(Clone)]
        struct Mem {
            block: Vec<u8>,
            para: u8,
        }
        fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
            assert!(b.len() == M30_LEN && b[..2] == [9, check_sum(b)] && b[4..6] == [1, 0]);
            let mut r = padded(&[9, 0, b[2]], M30_LEN);
            match b[2] {
                0x44 => r[8..408].copy_from_slice(&m.block),
                4 if b[3] == m.para => m.block = b[8..408].to_vec(),
                4 | 1 => {}
                c => panic!("{c:x}"),
            }
            r[1] = check_sum(&r);
            vec![r]
        }
        let mut block = vec![0; M30_BLOCK];
        block[2..7].copy_from_slice(&[4, 0x12, 2, 0x85, 0x80]);
        for at in [7, 27] {
            block[at..at + 4].copy_from_slice(&[7, 0, 15, 0]);
        }
        block[74] = 5;
        for para in [0, 1] {
            let mut m = Sim::new(Mem { block: block.clone(), para }, answer).mouse(Proto::Kludge(M30));
            assert_eq!(["rate", "dpi_2", "debounce", "sleep"].map(|id| m.val(id)), [1000, 1600, 5, 300].map(|n| json!(n)));
            m.set("debounce", json!(15)).unwrap();
            m.set("dpi_1", json!(24000)).unwrap();
            m.sim.edit(|s| assert!(s.block[5] == 0x8f && s.block[7..11] == [0xef, 0, 15, 0] && s.block[27..29] == [0xef, 0]));
            let sent = m.set(BUTTONS, json!({"2": {"n": "00000000"}})).unwrap();
            assert_eq!(sent.last().unwrap()[2..32], [&[1, 0, 1, 0, 80, 0][..], &[1, 1, 1, 0, 0, 0, 0, 0, 1, 3, 1, 0, 1, 4, 1, 0, 1, 5, 1, 0, 5, 4, 0, 0]].concat());
            m.round(&["dpi_color_1", "dpi_color_2", "dpi_color_3", "dpi_color_4", "dpi_color_5", "dpi_color_6"]);
        }
        let mut m = Sim::new(Mem { block, para: 9 }, answer).mouse(Proto::Kludge(M30));
        assert!(m.set("lod", json!(1)).is_err());
    }
}
