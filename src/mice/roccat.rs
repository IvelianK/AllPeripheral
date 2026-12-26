// SPDX-FileCopyrightText: 2015 Red Hat, Inc.
// SPDX-FileCopyrightText: 2021 Alexandre Laurent
// SPDX-FileCopyrightText: 2022 Gustash
// SPDX-FileCopyrightText: 2022-2023 Morgan Guimard
// SPDX-FileCopyrightText: 2024 Mola19
// SPDX-FileCopyrightText: 2026 Julian
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! ROCCAT Kone, Kova and Burst. Settings from libratbag; lights from OpenRGB.
//! The mouse stores each profile in blocks, which are read whole and written back with a single field changed.

use super::*;
use crate::macros::{Event, Macro};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    KoneXtd,
    KonePure,
    KoneEmp,
    /// Lights only, stored in a block.
    Kova,
    KoneXp,
    /// Lights only, not readable.
    BurstProAir,
}
use Variant::*;

/// Where each thing lives in the settings block.
struct Layout {
    len: usize,
    sum: bool,
    x: usize,
    y: usize,
    current: usize,
    rate: usize,
    dpi: (u16, u16),
    lights: Option<Lights>,
    map_len: usize,
    buttons: usize,
}

struct Lights {
    status: usize,
    on: u8,
    off: u8,
    flow: usize,
    mode: usize,
    speed: usize,
    /// First color and spacing.
    colors: (usize, usize),
    count: usize,
    flows: &'static [&'static str],
    modes: &'static [Mode],
}

type Mode = (EffectOpt, u8);
const FIXED: Mode = (STATIC, 1);
const BLINK: Mode = (fx("blink", "Blink", 1, true, false), 2);
const BREATH: Mode = (BREATHING, 3);
const HEART: Mode = (fx("heartbeat", "Heartbeat", 1, true, false), 4);
const NONE: Mode = (OFF, 0);
const SLOTS: usize = 5;

fn layout(v: Variant) -> Layout {
    let kone = Layout { len: 43, sum: true, x: 7, y: 13, current: 12, rate: 19, dpi: (200, 8200), lights: None, map_len: 77, buttons: 24 };
    let lights = Lights {
        status: 0x14, on: 0x0f, off: 0, flow: 0x16, mode: 0x17, speed: 0x18, colors: (0x1a, 4), count: 4, flows: &["No movement", "All together", "Up", "Down", "Leftward", "Rightward"],
        modes: &[NONE, FIXED, BLINK, BREATH, HEART],
    };
    match v {
        KoneXtd => Layout { lights: Some(lights), ..kone },
        KonePure => Layout { len: 31, sum: false, dpi: (200, 5000), map_len: 59, buttons: 18, ..kone },
        KoneEmp => Layout {
            len: 41, y: 12, current: 17, rate: 18, dpi: (100, 12000), map_len: 71, buttons: 22,
            lights: Some(Lights { status: 19, on: 0xff, off: 0xf0, flow: 20, mode: 21, speed: 22, colors: (24, 4), flows: &["No movement", "Color cycle"], ..lights }),
            ..kone
        },
        _ => Layout {
            len: 28, buttons: 0,
            lights: Some(Lights { status: 14, on: 0x33, off: 0x30, flow: 15, mode: 16, speed: 17, colors: (19, 4), count: 2, flows: &["No movement", "Color cycle"], modes: &KOVA }),
            ..kone
        },
    }
}

/// One color for the wheel and another for the strip.
const KOVA: [Mode; 4] = [NONE, (fx("static", "Static", 2, false, false), 1), (fx("blink", "Blink", 2, true, false), 2), (fx("breathing", "Breathing", 2, true, false), 3)];
const KOVA_BITS: u8 = 0x03;

const RATES: [u16; 4] = [125, 250, 500, 1000];
const LEFT: u32 = 1;
const ACTIONS: [Act; 26] = [
    (LEFT, "Left click"), (2, "Right click"), (3, "Middle click"), (4, "Double click"), (7, "Back"), (8, "Forward"), (13, "Scroll up"), (14, "Scroll down"), (16, "Cycle profile"), (17, "Next profile"),
    (18, "Previous profile"), (20, "Cycle DPI"), (21, "DPI up"), (22, "DPI down"), (33, "Previous track"), (34, "Next track"), (35, "Play/pause"), (36, "Stop"), (37, "Mute"), (38, "Volume up"),
    (39, "Volume down"), (65, "Easy-Shift"), (9, "Scroll left"), (10, "Scroll right"), (26, "Windows key"), (6, "Disabled"),
];

fn options(v: Variant) -> Vec<Action> {
    let mut o = ACTIONS.to_vec();
    match v {
        KonePure => o.retain(|a| !matches!(a.0, 9 | 10)),
        KoneEmp => {
            o.retain(|a| !matches!(a.0, 26 | 6));
            o.push((0, "Disabled"));
        }
        _ => {}
    }
    if has_macros(v) {
        o.push((MACRO, "The button's macro"));
    }
    actions(&o)
}

fn sum(b: &[u8]) -> [u8; 2] {
    b[..b.len() - 2].iter().fold(0u16, |s, x| s.wrapping_add(*x as u16)).to_le_bytes()
}

/// Waits for the previous command to finish.
fn ready(d: &Dev, len: usize, tries: usize, ms: u64) -> Result<()> {
    for _ in 0..tries {
        d.port().pause(ms);
        match d.get(4, len, 2)?[1] {
            1 => return Ok(()),
            2 => return rejected("unsupported command"),
            3 => d.port().pause(100),
            _ => {}
        }
    }
    rejected("the mouse is still busy")
}

fn active(d: &Dev, len: usize) -> Result<u8> {
    match d.get(5, len, 3)?[2] {
        p @ 0..=4 => Ok(p),
        _ => rejected("unknown profile"),
    }
}

fn select(d: &Dev, p: u8, what: u8) -> Result<()> {
    d.set(&[4, p, what], 3)?;
    ready(d, 3, 10, 10)
}

fn block(d: &Dev, id: u8, len: usize, p: u8, checked: bool) -> Result<Vec<u8>> {
    let b = d.get(id, len, len)?;
    if b[2] != p || checked && b[len - 2..] != sum(&b) {
        return rejected("the configuration did not arrive complete");
    }
    Ok(b)
}

fn settings(d: &Dev, l: &Layout, p: u8) -> Result<Vec<u8>> {
    select(d, p, 0x80)?;
    block(d, 6, l.len, p, l.sum)
}

fn mapping(d: &Dev, l: &Layout, p: u8) -> Result<Vec<u8>> {
    select(d, p, 0x90)?;
    block(d, 7, l.map_len, p, true)
}

fn store(d: &Dev, mut b: Vec<u8>, checked: bool, p: u8) -> Result<()> {
    if checked {
        let (s, n) = (sum(&b), b.len());
        b[n - 2..].copy_from_slice(&s);
    }
    select(d, p, if b[0] == 6 { 0x80 } else { 0x90 })?;
    d.set(&b, b.len())?;
    ready(d, 3, 10, 10)
}

/// DPI units: steps of 50, or steps of 100 starting at 100.
fn dpi(v: Variant, raw: u8) -> u16 {
    if v == KoneEmp { raw as u16 * 100 + 100 } else { raw as u16 * 50 }
}

fn colors(b: &[u8], (at, gap): (usize, usize), count: usize) -> Vec<[u8; 3]> {
    (0..count).map(|i| [b[at + i * gap], b[at + i * gap + 1], b[at + i * gap + 2]]).collect()
}

fn light_read(l: &Lights, b: &[u8], out: &mut Vec<Setting>) {
    let e: Vec<EffectOpt> = l.modes.iter().map(|m| m.0.clone()).collect();
    let c = colors(b, l.colors, l.count);
    let two = l.count == 2;
    let value = if b[l.status] & 0x0f == 0 || l.on == 0x33 && b[l.status] & KOVA_BITS == 0 {
        json!({"effect": "off", "colors": []})
    } else {
        match l.modes.iter().find(|m| m.1 != 0 && m.1 == b[l.mode]) {
            // Each light has its own color: a single one cannot describe it.
            Some(_) if !two && c.iter().any(|x| *x != c[0]) => Value::Null,
            Some(m) => {
                let mut v = json!({"effect": m.0.value, "colors": c.iter().take(m.0.colors as usize).map(|c| hex(c)).collect::<Vec<_>>()});
                if m.0.speed {
                    v["speed"] = json!(b[l.speed]);
                }
                v
            }
            None => Value::Null,
        }
    };
    let help = if two { "The first color is for the wheel and the second for the strip." } else { "" };
    out.push(known(Setting { help, ..effect("light", "Effect", &e) }, value));
    out.push(known(choice("light_flow", LIGHT, "Color movement", l.flows), b[l.flow]));
}

fn light_write(l: &Lights, b: &mut [u8], id: &str, i: &Input) -> Result<()> {
    if id == "light_flow" {
        b[l.flow] = i.n as u8;
        return Ok(());
    }
    let Some(m) = l.modes.iter().find(|m| m.0.value == i.effect) else { return invalid("unknown effect") };
    // On the Kova the same byte holds other settings.
    b[l.status] = match (l.on == 0x33, m.1 == 0) {
        (true, off) => b[l.status] & !KOVA_BITS | if off { l.off } else { l.on },
        (false, true) => l.off,
        (false, false) => l.on,
    };
    if m.1 == 0 {
        return Ok(());
    }
    if l.status == 0x14 {
        // Custom colors rather than the palette ones.
        b[0x15] = 1;
    }
    b[l.mode] = m.1;
    if m.0.speed {
        b[l.speed] = i.speed;
    }
    for n in 0..l.count {
        let at = l.colors.0 + n * l.colors.1;
        b[at - 1] = if l.status == 19 { 0x1e } else { 0 };
        b[at..at + 3].copy_from_slice(if l.count == 2 && n == 1 { &i.color2 } else { &i.color });
    }
    Ok(())
}

fn kova(d: &Dev, l: &Layout) -> Result<Vec<u8>> {
    d.set(&[4, 0, 0x80], 3)?;
    let b = d.get(6, l.len, l.len)?;
    if b[l.len - 2..] == sum(&b) { Ok(b) } else { rejected("the configuration did not arrive complete") }
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let l = layout(v);
    match v {
        BurstProAir => return Ok(light_settings(WHOLE, &AIR.map(|m| m.0), true)),
        KoneXp => return xp::read(d),
        Kova => {
            let mut s = Vec::new();
            light_read(l.lights.as_ref().unwrap(), &kova(d, &l)?, &mut s);
            return Ok(s);
        }
        _ => {}
    }
    let p = active(d, 3)?;
    let b = settings(d, &l, p)?;
    let m = mapping(d, &l, p)?;
    let mut s = vec![profile(5, p + 1), known(rate(&RATES), RATES.get(b[l.rate] as usize).copied().unwrap_or(0))];
    if (b[l.current] as usize) < SLOTS {
        s.push(info("dpi_stage", "Active DPI stage", (b[l.current] + 1).to_string()));
    }
    let step = if v == KoneEmp { 100 } else { 50 };
    s.extend((0..SLOTS).filter(|i| b[6] & (1 << i) != 0).map(|i| known(stage(i, l.dpi.0, l.dpi.1, step), dpi(v, b[l.x + i]))));
    if let Some(l) = &l.lights {
        light_read(l, &b, &mut s);
    }
    let now = codes(v, &m, l.buttons);
    let layers = if v == KoneEmp { &["Normal", "With Easy-Shift held"] } else { ALONE };
    s.push(buttons(&NAMES[..now[0].len()], options(v), layers, NO_COMBO, &now));
    if has_macros(v) {
        let help = "Macro 1 goes on button 4, macro 2 on button 5 and so on: saving it replaces that button's function. Macros are stored unencrypted in the mouse. Do not record passwords. Many online games ban macros.";
        let kind = Kind::Macros { keys: usages::all(), max: (l.buttons - FIXED_BUTTONS) as u8, repeat: false, taken: vec![] };
        s.push(with(unread("macros", "Macros", "Profile macros", kind, help), json!(macros_of(d, p, &now[0])?)));
    }
    Ok(s)
}

/// After the buttons, the EMP stores what they do with Easy-Shift.
fn codes(v: Variant, m: &[u8], n: usize) -> Vec<Vec<u32>> {
    let all: Vec<u32> = (0..n).map(|i| m[3 + 3 * i] as u32).collect();
    all.chunks(if v == KoneEmp { 11 } else { n }).map(<[u32]>::to_vec).collect()
}

const MACRO: u32 = 48;
const MACRO_LEN: usize = 2082;
const MACRO_KEYS: usize = 500;
/// The three clicks take no macro.
const FIXED_BUTTONS: usize = 3;

fn has_macros(v: Variant) -> bool {
    matches!(v, KoneXtd | KonePure)
}

fn macro_encode(p: u8, button: u8, m: &Macro) -> Result<Vec<u8>> {
    let mut b = vec![0; MACRO_LEN];
    b[..6].copy_from_slice(&[8, 0x22, 8, p, button, 1]);
    b[30..32].copy_from_slice(b"g0");
    if m.name.len() > 23 {
        return invalid("the name does not fit in the mouse: 23 letters, and accented ones count double");
    }
    b[54..54 + m.name.len()].copy_from_slice(m.name.as_bytes());
    let mut n = 0;
    for e in &m.events {
        let (key, flag) = match *e {
            Event::Down { key } => (key, 1),
            Event::Up { key } => (key, 2),
            // The delay is stored in the previous key event.
            Event::Wait { ms } => {
                if n == 0 || b[78 + 4 * n..80 + 4 * n] != [0, 0] || ms > u16::MAX as u32 {
                    return invalid("a delay must follow a key event and last less than 65 seconds");
                }
                b[78 + 4 * n..80 + 4 * n].copy_from_slice(&(ms as u16).to_le_bytes());
                continue;
            }
            _ => return invalid("this mouse's macros only support keys"),
        };
        if n == MACRO_KEYS {
            return invalid("the macro does not fit in the mouse");
        }
        b[80 + 4 * n..82 + 4 * n].copy_from_slice(&[key, flag]);
        n += 1;
    }
    b[78..80].copy_from_slice(&(n as u16).to_le_bytes());
    let s = sum(&b);
    b[MACRO_LEN - 2..].copy_from_slice(&s);
    Ok(b)
}

fn macro_decode(id: u8, b: &[u8]) -> Macro {
    let name = b[54..78].split(|c| *c == 0).next().unwrap_or_default();
    let name = String::from_utf8_lossy(name).trim().to_string();
    let mut events = Vec::new();
    for k in b[80..].as_chunks::<4>().0.iter().take((word(b, 78) as usize).min(MACRO_KEYS)) {
        events.push(if k[1] & 1 != 0 { Event::Down { key: k[0] } } else { Event::Up { key: k[0] } });
        if k[2..] != [0, 0] {
            events.push(Event::Wait { ms: word(k, 2) as u32 });
        }
    }
    Macro { id, name: if name.is_empty() { format!("Macro {id}") } else { name }, repeat: Default::default(), events }
}

/// Macros of the buttons that trigger them. One that does not read correctly is not listed, nor touched.
fn macros_of(d: &Dev, p: u8, now: &[u32]) -> Result<Vec<Macro>> {
    let mut out = Vec::new();
    for i in (FIXED_BUTTONS..now.len()).filter(|i| now[*i] == MACRO) {
        select(d, p, 0)?;
        select(d, p, i as u8)?;
        let b = d.get(8, MACRO_LEN, 0)?;
        d.port().pause(10);
        if b.len() == MACRO_LEN && b[3..5] == [p, i as u8] && b[MACRO_LEN - 2..] == sum(&b) {
            out.push(macro_decode((i - FIXED_BUTTONS + 1) as u8, &b));
        }
    }
    Ok(out)
}

fn write_macros(d: &Dev, l: &Layout, p: u8, want: &[Macro]) -> Result<()> {
    let mut m = mapping(d, l, p)?;
    let now = macros_of(d, p, &(0..l.buttons).map(|i| m[3 + 3 * i] as u32).collect::<Vec<_>>())?;
    let at = |id: u8| id as usize - 1 + FIXED_BUTTONS;
    let new: Vec<(usize, Vec<u8>)> = want.iter().filter(|w| !now.contains(w)).map(|w| Ok((at(w.id), macro_encode(p, at(w.id) as u8, w)?))).collect::<Result<_>>()?;
    for (i, b) in &new {
        if m[3 + 3 * i] as u32 == MACRO && !now.iter().any(|n| at(n.id) == *i) {
            return invalid("that button has a macro that does not read correctly and could not be restored");
        }
        d.set(b, MACRO_LEN)?;
        ready(d, 3, 10, 10)?;
        m[3 + 3 * i] = MACRO as u8;
    }
    for gone in now.iter().filter(|n| want.iter().all(|w| w.id != n.id)) {
        m[3 + 3 * at(gone.id)] = 6;
    }
    store(d, m, true, p)
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let l = layout(v);
    match v {
        BurstProAir => return air(d, id, i),
        KoneXp => return xp::write(d, id, i),
        Kova => {
            let mut b = kova(d, &l)?;
            light_write(l.lights.as_ref().unwrap(), &mut b, id, i)?;
            let s = sum(&b);
            b[l.len - 2..].copy_from_slice(&s);
            return d.set(&b, l.len);
        }
        _ => {}
    }
    if id == "profile" {
        d.set(&[5, 3, i.n as u8 - 1], 3)?;
        return ready(d, 3, 10, 10);
    }
    let p = active(d, 3)?;
    if id == BUTTONS {
        let mut m = mapping(d, &l, p)?;
        let mut now = codes(v, &m, l.buttons);
        remap(&mut now, i, LEFT)?;
        for (n, code) in now.concat().into_iter().enumerate() {
            m[3 + 3 * n] = code as u8;
        }
        return store(d, m, true, p);
    }
    if id == "macros" {
        return write_macros(d, &l, p, &i.macros);
    }
    let mut b = settings(d, &l, p)?;
    if let Some(at) = place(&DPI[..SLOTS], id) {
        let raw = if v == KoneEmp { i.n / 100 - 1 } else { i.n / 50 } as u8;
        (b[l.x + at], b[l.y + at]) = (raw, raw);
    } else if id == "rate" {
        b[l.rate] = RATES.iter().position(|r| *r == i.n).unwrap_or(3) as u8;
    } else {
        match &l.lights {
            Some(l) => light_write(l, &mut b, id, i)?,
            None => return invalid("unknown setting"),
        }
    }
    store(d, b, l.sum, p)
}

const AIR: [Mode; 4] = [FIXED, BLINK, BREATH, (WAVE, 4)];

fn air(d: &Dev, id: &str, i: &Input) -> Result<()> {
    d.light(WHOLE, id, i, |_, i, bright| {
        let mode = AIR.iter().find(|m| m.0.value == i.effect).map_or(1, |m| m.1);
        d.set(&[6, 1, 0x4c, 6, 6, mode, pace(i, [0, 5, 0x0b]), scale(bright, 255), 0x0f], 30)?;
        let [r, g, b] = i.color;
        let mut c = vec![6, 1, 0x4c, 6, 0x14];
        c.extend((1..=4).flat_map(|n| [n, 0xff, r, g, b]));
        d.set(&c, 30)
    })
}

mod xp {
    use super::*;

    const LEN: usize = 0xae;
    const MODES: [Mode; 7] = [NONE, FIXED, BLINK, BREATH, HEART, (fx("photon", "Photon", 0, true, false), 5), (WAVE, 0x0a)];
    const SPEED: [u8; 3] = [0x0b, 6, 1];
    const COLORS: (usize, usize) = (0x26, 6);

    fn block(d: &Dev) -> Result<Vec<u8>> {
        let p = active(d, 4)?;
        d.set(&[4, p, 0x80, 0xff], 4)?;
        ready(d, 4, 10, 200)?;
        let b = super::block(d, 6, LEN, p, true)?;
        if b[1] == LEN as u8 { Ok(b) } else { rejected("configuration of unknown size") }
    }

    pub fn read(d: &Dev) -> Result<Vec<Setting>> {
        let b = block(d)?;
        let c = colors(&b, COLORS, 20);
        let v = match MODES.iter().find(|m| m.1 == b[0x1e]) {
            Some(m) if m.0.colors == 0 || c.iter().all(|x| *x == c[0]) => {
                let mut v = json!({"effect": m.0.value, "colors": c.iter().take(m.0.colors as usize).map(|c| hex(c)).collect::<Vec<_>>()});
                if m.0.speed {
                    v["speed"] = json!(match b[0x1f] {
                        0..=3 => 3,
                        4..=8 => 2,
                        _ => 1,
                    });
                }
                v
            }
            _ => Value::Null,
        };
        Ok(vec![info("profile", "Active profile", (b[2] + 1).to_string()), with(effect("light", "Effect", &MODES.map(|m| m.0)), v), known(brightness(255), b[0x20])])
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        let mut b = block(d)?;
        if id == "brightness" {
            b[0x20] = i.n as u8;
        } else {
            let Some(m) = MODES.iter().find(|m| m.0.value == i.effect) else { return invalid("unknown effect") };
            b[0x1e] = m.1;
            if m.0.speed {
                b[0x1f] = pace(i, SPEED);
            }
            if m.0.colors == 1 {
                for n in 0..20 {
                    let at = COLORS.0 + n * COLORS.1;
                    b[at - 1] = 0xff;
                    b[at..at + 3].copy_from_slice(&i.color);
                }
                // The high bit says the colors come from a theme.
                b[0xa3] &= 0x7f;
            }
        }
        let s = sum(&b);
        b[LEN - 2..].copy_from_slice(&s);
        d.set(&b, LEN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Test, ok, val};

    const OK: &[u8] = &[4, 1, 0];
    const P2: &[u8] = &[5, 3, 1];

    fn sealed(mut b: Vec<u8>) -> Vec<u8> {
        let (s, n) = (sum(&b), b.len());
        b[n - 2..].copy_from_slice(&s);
        b
    }

    fn xtd() -> Vec<u8> {
        let mut b = vec![0; 43];
        (b[0], b[1], b[2], b[6], b[12], b[19]) = (6, 0x2b, 1, 0x07, 1, 3);
        for i in 0..5 {
            (b[7 + i], b[13 + i]) = (8 + i as u8, 8 + i as u8);
        }
        (b[0x14], b[0x15], b[0x17], b[0x18]) = (0x0f, 1, 3, 2);
        for i in 0..4 {
            b[0x1a + 4 * i..0x1d + 4 * i].copy_from_slice(&[1, 2, 3]);
        }
        sealed(b)
    }

    fn map(len: usize) -> Vec<u8> {
        let mut b = vec![0; len];
        (b[0], b[1], b[2], b[3], b[6], b[9]) = (7, len as u8, 1, 1, 2, 3);
        sealed(b)
    }

    #[test]
    fn kone_xtd() {
        let (b, m) = (xtd(), map(77));
        let t = Test::new(Proto::Roccat(KoneXtd), [P2, OK, &b, OK, &m]);
        for (id, v) in [("profile", json!(2)), ("dpi_1", json!(400)), ("dpi_3", json!(500)), ("rate", json!(1000)), ("dpi_stage", json!("2")), ("light", json!({"effect": "breathing", "colors": ["#010203"], "speed": 2}))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        assert!(!t.has("dpi_4"));
        assert_eq!(val(&t, "buttons")["2"]["n"], "00000002");

        let mut want = b.clone();
        (want[8], want[14]) = (32, 32);
        let want = sealed(want);
        t.replies([P2, OK, &b, OK, OK]);
        ok(&t, "dpi_2", json!(1600), &[(&[4, 1, 0x80], 3), (&[4, 1, 0x80], 3), (&want, 43)]);

        let mut want = m.clone();
        want[6] = 65;
        let want = sealed(want);
        t.replies([P2, OK, &m, OK, OK]);
        ok(&t, "buttons", json!({"2": {"n": "00000041"}}), &[(&[4, 1, 0x90], 3), (&[4, 1, 0x90], 3), (&want, 77)]);

        // With a bad checksum nothing is written.
        let mut bad = b.clone();
        bad[7] ^= 1;
        t.replies([P2, OK, &bad, OK, OK]);
        t.refuses("dpi_2", json!(1600), 43);
        t.replies([P2, OK, &m, OK, OK]);
        t.refuses("buttons", json!({"1": {"n": "00000002"}}), 77);

        let list = json!([{"id": 1, "name": "Ñu", "events": [{"t": "down", "key": 4}, {"t": "wait", "ms": 300}, {"t": "up", "key": 4}]}]);
        let mut blob = vec![8, 0x22, 8, 1, 3, 1];
        blob.resize(30, 0);
        blob.extend(b"g0");
        blob.resize(54, 0);
        blob.extend("Ñu".as_bytes());
        blob.resize(78, 0);
        blob.extend([2, 0, 4, 1, 0x2c, 1, 4, 2, 0, 0]);
        blob.resize(MACRO_LEN, 0);
        let blob = sealed(blob);
        let mut want = m.clone();
        want[12] = 48;
        let want = sealed(want);
        t.replies([P2, OK, &m, OK, OK, OK]);
        ok(&t, "macros", list.clone(), &[(&[4, 1, 0x90], 3), (&blob, MACRO_LEN), (&[4, 1, 0x90], 3), (&want, 77)]);
        let t = Test::new(Proto::Roccat(KoneXtd), [P2, OK, &b, OK, &want, OK, OK, &blob]);
        assert_eq!(val(&t, "macros"), list);
        // Deleting it leaves the button with no function.
        let mut empty = m.clone();
        empty[12] = 6;
        let empty = sealed(empty);
        t.replies([P2, OK, &want, OK, OK, &blob, OK, OK]);
        ok(&t, "macros", json!([]), &[(&[4, 1, 0x90], 3), (&[4, 1], 3), (&[4, 1, 3], 3), (&[4, 1, 0x90], 3), (&empty, 77)]);
        for e in [json!([{"t": "wait", "ms": 5}]), json!([{"t": "press", "button": 1}, {"t": "release", "button": 1}]), json!([{"t": "down", "key": 4}, {"t": "wait", "ms": 70000}, {"t": "up", "key": 4}])] {
            t.replies([P2, OK, &m, OK, OK, OK]);
            t.refuses("macros", json!([{"id": 1, "name": "x", "events": e}]), MACRO_LEN);
        }
    }

    #[test]
    fn kone_emp() {
        let mut b = vec![0; 41];
        (b[0], b[1], b[2], b[6], b[7], b[12], b[19], b[21]) = (6, 0x29, 1, 1, 7, 7, 0xff, 1);
        let b = sealed(b);
        let t = Test::new(Proto::Roccat(KoneEmp), [P2, OK, &b, OK, &map(71)]);
        assert_eq!(val(&t, "dpi_1"), json!(800));
        let mut want = b.clone();
        (want[21], want[22]) = (4, 3);
        for i in 0..4 {
            want[23 + 4 * i..27 + 4 * i].copy_from_slice(&[0x1e, 1, 2, 3]);
        }
        let want = sealed(want);
        t.replies([P2, OK, &b, OK, OK]);
        ok(&t, "light", json!({"effect": "heartbeat", "colors": ["#010203"], "speed": 3}), &[(&[4, 1, 0x80], 3), (&[4, 1, 0x80], 3), (&want, 41)]);
    }

    #[test]
    fn lights_only() {
        let mut b = vec![0; 28];
        (b[0], b[1], b[3], b[14], b[16]) = (6, 28, 9, 0x43, 1);
        let b = sealed(b);
        let t = Test::new(Proto::Roccat(Kova), [&b]);
        assert_eq!(val(&t, "light"), json!({"effect": "static", "colors": ["#000000", "#000000"]}));
        let mut want = b.clone();
        (want[14], want[16], want[17]) = (0x73, 3, 1);
        want[19..22].copy_from_slice(&[1, 2, 3]);
        want[23..26].copy_from_slice(&[4, 5, 6]);
        let want = sealed(want);
        t.replies([&b]);
        ok(&t, "light", json!({"effect": "breathing", "colors": ["#010203", "#040506"], "speed": 1}), &[(&[4, 0, 0x80], 3), (&want, 28)]);

        let mut b = vec![0; 0xae];
        (b[0], b[1], b[2], b[0x1e], b[0x20], b[0xa3]) = (6, 0xae, 1, 0x0a, 200, 0x81);
        let b = sealed(b);
        let ready: &[u8] = &[4, 1, 0, 0];
        let t = Test::new(Proto::Roccat(KoneXp), [&[5, 4, 1, 0], ready, &b]);
        assert_eq!(val(&t, "brightness"), json!(200));
        let mut want = b.clone();
        (want[0x1e], want[0xa3]) = (1, 1);
        for i in 0..20 {
            want[0x25 + 6 * i..0x29 + 6 * i].copy_from_slice(&[0xff, 1, 2, 3]);
        }
        let want = sealed(want);
        t.replies([&[5, 4, 1, 0], ready, &b]);
        ok(&t, "light", json!({"effect": "static", "colors": ["#010203"]}), &[(&[4, 1, 0x80, 0xff], 4), (&want, 0xae)]);

        let t = Test::new(Proto::Roccat(BurstProAir), []);
        ok(&t, "light", json!({"effect": "static", "colors": ["#010203"]}), &[
            (&[6, 1, 0x4c, 6, 6, 1, 0, 0xff, 0x0f], 30),
            (&[6, 1, 0x4c, 6, 0x14, 1, 0xff, 1, 2, 3, 2, 0xff, 1, 2, 3, 3, 0xff, 1, 2, 3, 4, 0xff, 1, 2, 3], 30),
        ]);
    }
}
