// SPDX-FileCopyrightText: 2026 Livvaa
// SPDX-FileCopyrightText: 2026 Open INPHIC contributors
// SPDX-FileCopyrightText: 2026 Gabriel Gonçalves
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Mice with a BYKC chip, over the cable or the HS6219 receiver: INPHIC, Havit Houyi and AULA SC390.
//! The buttons and the color of each stage are in the flash memory, which has to be erased to change them.

use super::{compx::battery, *};

const HZ: [u16; 4] = [125, 250, 500, 1000];
/// Rate setting by cable and through the receiver, with its place in the byte.
const RATES: [(&str, &str, u8); 2] = [("rate", "Polling rate", 6), ("rate_air", "Polling rate, receiver", 4)];
/// Byte and bit.
const TOGGLES: [(&str, &str, &str, usize, u8); 5] = [
    ("low_latency", PERFORMANCE, "Low latency", 14, 0x10), ("ripple", PERFORMANCE, "Ripple control", 14, 0x40), ("angle_snap", PERFORMANCE, "Angle snapping", 15, 1), ("saver", "Power", "Low power", 14, 0x20),
    ("wake", "Power", "Wake up when moved", 14, 0x80),
];
/// Seconds, and minutes of the deep one.
const SLEEPS: [(&str, &str, u8, [u16; 7], &str); 2] = [("sleep", "Sleep when idle after", 0, [10, 30, 60, 120, 180, 300, 600], "s"), ("deep_sleep", "Deep sleep when idle after", 4, [5, 10, 15, 20, 30, 40, 60], "min")];
const STAGES_N: usize = 8;
const EMPTY: u8 = 0xff;
const INPHIC_X9: u32 = 0x0071_0106;
const HOUYI: [u32; 2] = [0x0071_0359, 0x0071_0362];
const BLINK: EffectOpt = fx("blink", "Blink", 0, true, false);
const BREATHE: EffectOpt = fx("breathing", "Breathing", 0, true, false);
const FIXED: EffectOpt = fx("static", "Static", 0, false, false);
/// From number 1.
const X9_LIGHTS: [EffectOpt; 5] = [OFF, BLINK, BREATHE, SPECTRUM, FIXED];
const HOUYI_LIGHTS: [EffectOpt; 4] = [OFF, SPECTRUM, BREATHE, FIXED];

mod op {
    /// What the receiver knows of its mouse.
    pub const LINK: u8 = 0x20;
    /// The rest, 0x40 lower over the cable.
    pub const STATE: u8 = 0x60;
    pub const MODEL: u8 = 0x61;
    pub const STEPS: u8 = 0x62;
    pub const TABLE: u8 = 0x63;
}

fn ask(d: &Dev, air: bool, op: u8, data: &[u8]) -> Result<Vec<u8>> {
    let op = if air { op } else { op - 0x40 };
    // Its answers have no number: one from before would pass for this one.
    d.io.drain(0)?;
    d.io.send(&[&[0x0e, op], data].concat(), if air { 16 } else { 32 })?;
    d.io.receive(300, |r| r.len() >= 20 && r[..2] == [0x0e, op])
}

fn query(d: &Dev, air: bool, op: u8) -> Result<Vec<u8>> {
    ask(d, air, op, &[]).or_else(|_| ask(d, air, op, &[]))
}

/// The receiver sometimes loses a change, and sometimes only its answer. The rest of the state can arrive late, so only the change is compared.
fn change(d: &Dev, air: bool, op: u8, data: &[u8], done: impl Fn(&[u8]) -> bool) -> Result<()> {
    for _ in 0..3 {
        if ask(d, air, op, data).is_ok_and(|r| done(&r)) || done(&query(d, air, op)?) {
            return Ok(());
        }
    }
    rejected("the mouse did not store the change")
}

/// What it can go to.
enum Table {
    /// First, last and step, with the code of the first and how far apart they are.
    Even { first: u16, last: u16, step: u16, code: u8, apart: u8 },
    /// DPI and code.
    Listed(Vec<(u16, u8)>),
}

impl Table {
    fn all(&self) -> Vec<(u16, u8)> {
        match self {
            Table::Even { first, last, step, code, apart } => (*first..=*last).step_by(*step as usize).scan(*code, |c, dpi| Some((dpi, std::mem::replace(c, c.wrapping_add(*apart))))).collect(),
            Table::Listed(all) => all.clone(),
        }
    }
}

fn table(kind: u8, r: &[u8]) -> Option<Table> {
    let table = match kind {
        1 => Table::Listed(r[2..].as_chunks::<3>().0.iter().map(|b| (word(b, 0), b[2])).take_while(|t| t.0 != 0).filter(|t| t.1 != EMPTY).collect()),
        2 => {
            let (step, count, first, code, apart) = (word(r, 2), word(r, 4), word(r, 6), r[8], r[9]);
            // The code of an unused stage is not a value.
            let count = if code.wrapping_add(apart.wrapping_mul((count as u8).wrapping_sub(1))) == EMPTY { count.checked_sub(1)? } else { count };
            if step == 0 || first == 0 || !(1..=256).contains(&count) {
                return None;
            }
            Table::Even { first, last: first.checked_add(step.checked_mul(count - 1)?)?, step, code, apart }
        }
        _ => return None,
    };
    let mut codes: Vec<u8> = table.all().iter().map(|t| t.1).collect();
    codes.sort_unstable();
    (!codes.is_empty() && !codes.contains(&EMPTY) && codes.windows(2).all(|w| w[0] != w[1])).then_some(table)
}

/// Codes of the stages, how many are in use and what they can be. The AULA SC390 is not known to answer this.
fn steps(d: &Dev, air: bool) -> Result<Option<(Vec<u8>, usize, Table)>> {
    let r = match query(d, air, op::STEPS) {
        Err(Error::Offline) if !air => return Ok(None),
        r => r?,
    };
    if !matches!(r[11], 1 | 2) {
        return Ok(None);
    }
    let codes = r[3..3 + STAGES_N].to_vec();
    let used = codes.iter().position(|c| *c == EMPTY).unwrap_or(STAGES_N);
    let table = table(r[11], &query(d, air, op::TABLE)?);
    Ok(table.filter(|_| used > 0).map(|t| (codes, used, t)))
}

fn lights(d: &Dev, air: bool) -> Result<&'static [EffectOpt]> {
    let r = match query(d, air, op::MODEL) {
        Err(Error::Offline) if !air => return Ok(&[]),
        r => r?,
    };
    Ok(match u32::from_be_bytes([r[14], r[15], r[16], r[17]]) {
        INPHIC_X9 => &X9_LIGHTS,
        m if HOUYI.contains(&m) => &HOUYI_LIGHTS,
        _ => &[],
    })
}

/// What the receiver knows of the mouse, and the state of the mouse.
fn state(d: &Dev, air: bool) -> Result<(Option<Vec<u8>>, Vec<u8>)> {
    let link = if air { Some(query(d, air, op::LINK)?) } else { None };
    if link.as_ref().is_some_and(|r| r[9] & 0x80 == 0) {
        return Err(Error::Offline);
    }
    let b = query(d, air, op::STATE)?;
    if [0, EMPTY].iter().any(|e| b[4..16].iter().all(|v| v == e)) {
        return rejected("the settings block does not have the expected format");
    }
    Ok((link, b))
}

/// Of the profile in use.
fn active(b: &[u8]) -> usize {
    4 + (b[2] & 3) as usize
}

pub(super) fn read(d: &Dev, air: bool) -> Result<Vec<Setting>> {
    let (link, b) = state(d, air)?;
    let now = b[active(&b)];
    let mut s = vec![profile(4, (b[2] & 3) + 1)];
    s.extend(RATES.iter().map(|(id, label, at)| with(Setting { id, label: (*label).into(), ..rate(&HZ) }, HZ[(now >> at & 3) as usize])));
    if let Some((codes, used, table)) = steps(d, air)? {
        s.push(with(span("stages", STAGES, "Number of stages", 1, STAGES_N as u16, 1, ""), used));
        s.push(known(nth("dpi_stage", STAGES, "Active stage", used as u8), (now & 7) + 1));
        let all = table.all();
        for (i, code) in codes[..used].iter().enumerate() {
            let setting = match table {
                Table::Even { first, last, step, .. } => stage(i, first, last, step),
                Table::Listed(_) => Setting { kind: Kind::Choice { options: all.iter().map(|t| opt(t.0, t.0.to_string())).collect() }, ..stage(i, 0, 0, 1) },
            };
            s.push(match all.iter().find(|t| t.1 == *code) {
                Some(t) => with(setting, t.0),
                None => setting,
            });
        }
    }
    let lights = lights(d, air)?;
    if !lights.is_empty() {
        let light = lights.get(((b[8] & 0x1f) as usize).wrapping_sub(1));
        // Zero is the fastest.
        let speed = [3, 2, 2, 1][(b[10] >> 4 & 3) as usize];
        let value = light.map(|l| if l.speed { json!({ "effect": l.value, "speed": speed }) } else { json!({ "effect": l.value }) });
        s.push(with(effect("light", "Effect", lights), json!(value)));
        s.push(known(brightness(3), b[10] & 7));
    }
    s.push(with(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: (0..4).map(|n| opt(n, format!("{} mm", n + 1))).collect() }, ""), b[14] & 3));
    s.extend(TOGGLES.iter().map(|(id, group, label, at, bit)| with(unread(id, group, label, Kind::Toggle, ""), b[*at] & bit != 0)));
    for (id, label, at, times, unit) in SLEEPS {
        let kind = Kind::Choice { options: times.iter().map(|t| opt(*t, if unit == "s" && *t >= 60 { format!("{} min", t / 60) } else { format!("{t} {unit}") })).collect() };
        s.push(match times.get((b[12] >> at & 7) as usize) {
            Some(t) if air => with(unread(id, "Power", label, kind, ""), *t),
            _ if air => unread(id, "Power", label, kind, ""),
            _ => continue,
        });
    }
    if let Some(r) = link {
        s.push(battery(r[8] & 0x7f, r[8] & 0x80 != 0));
    }
    Ok(s)
}

pub(super) fn write(d: &Dev, air: bool, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let (_, mut b) = state(d, air)?;
    let at = active(&b);
    if id == "profile" {
        return change(d, air, op::STATE, &[0x20 | (n - 1), 0], |r| r[2] & 3 == n - 1);
    }
    if let Some((.., shift)) = RATES.iter().find(|r| r.0 == id) {
        let Some(hz) = HZ.iter().position(|h| *h == i.n) else { return invalid("unknown rate") };
        b[at] = b[at] & !(3 << shift) | (hz as u8) << shift;
        let new = [b[4] & 0xf0, b[5] & 0xf0, b[6] & 0xf0, b[7] & 0xf0];
        return change(d, air, op::STATE, &[&[0, 0xf0], &new[..]].concat(), |r| r[at] & 0xf0 == b[at] & 0xf0);
    }
    if id == "dpi_stage" {
        b[at] = n - 1;
        return levels(d, air, &b);
    }
    if id == "stages" || place(&DPI[..STAGES_N], id).is_some() {
        let Some((mut codes, used, table)) = steps(d, air)? else { return invalid("unknown setting") };
        if let Some(stage) = place(&DPI[..STAGES_N], id) {
            let Some((_, code)) = table.all().into_iter().find(|t| t.0 == i.n) else { return invalid("the sensor does not support that DPI") };
            codes[stage] = code;
        } else {
            let n = n as usize;
            fill(&mut codes, 1, used, n, |c| c[0] == EMPTY);
            codes[n..].fill(EMPTY);
            for level in &mut b[4..8] {
                *level = *level & 0xf0 | (*level & 7).min(n as u8 - 1);
            }
        }
        change(d, air, op::STEPS, &[&[0x80], &codes[..]].concat(), |r| r[3..3 + STAGES_N] == codes[..])?;
        return levels(d, air, &b);
    }
    if matches!(id, "light" | "brightness") {
        if id == "brightness" {
            b[10] = b[10] & !7 | n;
        } else {
            let Some(at) = lights(d, air)?.iter().position(|l| l.value == i.effect) else { return invalid("unknown effect") };
            b[8] = b[8] & 0x20 | (at as u8 + 1);
            if lights(d, air)?[at].speed {
                b[10] = b[10] & 7 | pace(i, [3, 1, 0]) << 4;
            }
        }
        let new = [0xc0 | b[8] & 0x3f, 0, 0x88 | b[10] & 0x77, 8 | b[11] & 7];
        return change(d, air, op::STATE, &[&[0; 6], &new[..]].concat(), |r| r[8] & 0x3f == b[8] & 0x3f && r[10] & 0x77 == b[10] & 0x77);
    }
    if let Some((.., at, bit)) = TOGGLES.iter().find(|t| t.0 == id) {
        b[*at] = b[*at] & !bit | if i.n == 1 { *bit } else { 0 };
    } else if let Some((_, _, shift, times, _)) = SLEEPS.iter().find(|s| s.0 == id) {
        let Some(code) = times.iter().position(|t| *t == i.n) else { return invalid("unknown time") };
        b[12] = b[12] & !(7 << shift) | (code as u8) << shift;
    } else if id == "lod" {
        b[14] = b[14] & !3 | n;
    } else {
        return invalid("unknown setting");
    }
    let new = [b[12], b[13], b[14], b[15] & 1];
    change(d, air, op::STATE, &[&[0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0], &new[..]].concat(), |r| r[12] == new[0] && r[14] == new[2] && r[15] & 1 == new[3])
}

/// The stage in use of the four profiles.
fn levels(d: &Dev, air: bool, b: &[u8]) -> Result<()> {
    let new = [b[4] & 7, b[5] & 7, b[6] & 7, b[7] & 7];
    change(d, air, op::STATE, &[&[0, 0x0f], &new[..]].concat(), |r| r[4..8].iter().zip(new).all(|(r, n)| r & 7 == n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;

    /// State, steps, table and model.
    type Mem = [Vec<u8>; 4];

    /// Captured from an INPHIC X9 PRO by its source.
    fn mem() -> Mem {
        [
            packet(&[0x0e, 0x60, 0, 0x83, 0xc1, 0xf2, 0xf2, 0xf2, 0x41, 0, 0x13, 7, 0x12, 0x12, 1, 0]),
            packet(&[0x0e, 0x62, 0x10, 0x0e, 0x1e, 0x2e, 0x3e, 0x5e, 0xfe, 0xff, 0xff, 2]),
            packet(&[0x0e, 0x63, 0x32, 0, 0xff, 0, 0x64, 0, 0, 1]),
            packet(&[0x0e, 0x61, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x71, 1, 6, 0xeb, 2]),
        ]
    }

    fn packet(b: &[u8]) -> Vec<u8> {
        padded(b, 32)
    }

    fn chip(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        let s = &mut m[0];
        match (b[1], b[2], b[3]) {
            (0x60, 0, 0) if b[8] == 0 => assert_eq!(b[4..], [0; 12]),
            (0x60, 0, 0) => {
                assert_eq!((b[8] & 0xc0, b[10] & 0x88, b[11] & 0xf8), (0xc0, 0x88, 8));
                (s[8], s[10], s[11]) = (0x40 | b[8] & 0x3f, b[10] & 0x77, b[11] & 7);
            }
            (0x60, 0, 0x0f) => (4..8).for_each(|i| s[i] = s[i] & 0xf0 | b[i]),
            (0x60, 0, 0xf0) => (4..8).for_each(|i| s[i] = s[i] & 0x0f | b[i]),
            (0x60, 0x40, 0) => s[12..16].copy_from_slice(&b[12..16]),
            (0x60, mode @ 0x20..=0x23, 0) => s[2] = mode & 3,
            (0x62, 0x80, _) => m[1][3..11].copy_from_slice(&b[3..11]),
            (0x61..=0x63, 0, 0) => {}
            _ => panic!("{b:02x?}"),
        }
        vec![vec![1; 8], m[[0, 3, 1, 2][(b[1] - 0x60) as usize]].clone()]
    }

    fn radio(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!((b.len(), b[0]), (16, 0x0e));
        if b[1] == 0x20 { vec![packet(&[0x0e, 0x20, 0, 0, 0, 0, 0, 0, 0x64, m[3][31] ^ 0x8c])] } else { chip(m, b) }
    }

    fn cable(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!((b.len(), b[0]), (32, 0x0e));
        let mut r = chip(m, &[&[0x0e, b[1] + 0x40], &b[2..16]].concat());
        r[1][1] = b[1];
        r
    }

    #[test]
    fn inphic() {
        let mut m = Sim::new(mem(), radio).mouse(Proto::Bykc(true));
        for (id, v) in [("profile", 1), ("rate", 1000), ("rate_air", 125), ("stages", 6), ("dpi_stage", 2), ("dpi_1", 800), ("dpi_3", 2400), ("dpi_6", 12800), ("brightness", 3), ("sleep", 60), ("deep_sleep", 10), ("lod", 1)] {
            assert_eq!(m.val(id), json!(v), "{id}");
        }
        assert_eq!((m.val("light"), m.val("battery")), (json!({ "effect": "off" }), json!("100 %")));
        let mut sent = |id: &str, v: Value| m.set(id, v).unwrap().into_iter().filter(|b| b[2..] != [0; 14]).collect::<Vec<_>>();
        // The two requests of the source for 2450 DPI, and those of the light, the rate and the profile.
        assert_eq!(sent("dpi_3", json!(2450)), [[0x0e, 0x62, 0x80, 0x0e, 0x1e, 0x2f, 0x3e, 0x5e, 0xfe, 0xff, 0xff, 0, 0, 0, 0, 0], [0x0e, 0x60, 0, 0x0f, 1, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0]]);
        assert_eq!(sent("light", json!({ "effect": "static" })), [[0x0e, 0x60, 0, 0, 0, 0, 0, 0, 0xc5, 0, 0x9b, 0x0f, 0, 0, 0, 0]]);
        assert_eq!(sent("rate", json!(500)), [[0x0e, 0x60, 0, 0xf0, 0x80, 0xf0, 0xf0, 0xf0, 0, 0, 0, 0, 0, 0, 0, 0]]);
        assert_eq!(sent("sleep", json!(10)), [[0x0e, 0x60, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10, 0x12, 1, 0]]);
        assert_eq!(sent("profile", json!(3)), [[0x0e, 0x60, 0x22, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]]);
        m.round(&["light"]);
        m.sim.edit(|s| *s = mem());
        m.set("stages", json!(8)).unwrap();
        assert_eq!((m.val("dpi_8"), m.val("stages")), (json!(12800), json!(8)));
        m.sim.edit(|s| s[0][4] = 0xc7);
        m.set("stages", json!(2)).unwrap();
        m.sim.edit(|s| assert_eq!((&s[1][3..11], s[0][4]), (&[0x0e, 0x1e, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff][..], 0xc1)));
        // Asleep, or with nothing in its memory: neither read nor written.
        let edits: [fn(&mut Mem); 3] = [|s| s[3][31] = 0x80, |s| s[0][2..].fill(0), |s| s[0][2..].fill(0xff)];
        for e in edits {
            m.sim.edit(|s| {
                *s = mem();
                e(s)
            });
            assert!(m.fails());
            m.sim.sent();
            assert!(write(&m.sim.dev(), true, "lod", &Input { n: 1, ..Input::default() }).is_err());
            assert!(m.sim.sent().iter().all(|b| b[2..] == [0; 14]));
        }
    }

    #[test]
    fn listed_and_unknown() {
        let mut s = mem();
        // The list of the test of linux-havit-mouse-software: 400, 800 and 2400 DPI.
        s[1] = packet(&[0x0e, 0x62, 0x10, 8, 0x30, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 1]);
        s[2] = packet(&[0x0e, 0x63, 0x90, 1, 8, 0x20, 3, 0x10, 0x60, 9, 0x30]);
        s[3][16..18].copy_from_slice(&[3, 0x62]);
        s[0][8] = 0x44;
        s[0][4] = 0xc1;
        let mut m = Sim::new(s, radio).mouse(Proto::Bykc(true));
        assert_eq!((m.val("dpi_1"), m.val("dpi_2"), m.val("light")), (json!(400), json!(2400), json!({ "effect": "static" })));
        m.round(&["light"]);
        assert!(m.set("dpi_1", json!(1000)).is_err());
        // Another model: its lights are not known.
        m.sim.edit(|s| (s[3][17], s[1][11]) = (1, 3));
        assert!(!m.has("light") && !m.has("dpi_1") && m.has("rate"));
        for t in [[0, 0, 1, 0, 1, 0, 0, 1], [1, 0, 0, 0, 1, 0, 0, 1], [1, 0, 5, 0, 1, 0, 0, 0], [0xff, 0xff, 9, 0, 1, 0, 0, 1], [1, 0, 9, 0, 1, 0, 0xfb, 1]] {
            assert!(table(2, &packet(&[&[0x0e, 0x63], &t[..]].concat())).is_none(), "{t:?}");
        }
    }

    #[test]
    fn by_cable() {
        let mut m = Sim::new(mem(), cable).mouse(Proto::Bykc(false));
        assert!(!m.has("battery") && m.val("dpi_3") == json!(2400));
        m.round(&["light"]);
        // Only this much is known of the AULA SC390.
        let mut m = Sim::new(mem(), |m, b| if b[1] == 0x20 { cable(m, b) } else { vec![] }).mouse(Proto::Bykc(false));
        m.sim.edit(|s| (s[0][4], s[0][12], s[0][13], s[0][14]) = (0xe2, 7, 9, 0x4d));
        assert_eq!(["rate", "rate_air", "lod", "ripple", "wake"].map(|id| m.val(id)), [json!(1000), json!(500), json!(1), json!(true), json!(false)]);
        assert!(!m.has("dpi_1") && !m.has("light"));
        assert_eq!(m.set("rate", json!(250)).unwrap()[1][..9], [0x0e, 0x20, 0, 0xf0, 0x60, 0xf0, 0xf0, 0xf0, 0]);
        assert_eq!(m.set("wake", json!(true)).unwrap()[1][..16], [0x0e, 0x20, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 9, 0xcd, 0]);
        m.round(&["light"]);
    }
}
