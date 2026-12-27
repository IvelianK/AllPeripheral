// SPDX-FileCopyrightText: 2015 Red Hat, Inc.
// SPDX-FileCopyrightText: 2021 Alexandre Laurent
// SPDX-FileCopyrightText: 2022 Gustash
// SPDX-FileCopyrightText: 2022-2023 Morgan Guimard
// SPDX-FileCopyrightText: 2024 Mola19
// SPDX-FileCopyrightText: 2024 Garrett Denham
// SPDX-FileCopyrightText: 2026 Julian
// SPDX-FileCopyrightText: 2026 Sergey Gerasimov
// SPDX-FileCopyrightText: 2026 Miguel Valencia
// SPDX-FileCopyrightText: 2026 Kone XP Configurator contributors
// SPDX-FileCopyrightText: 2026 Randolf Hellmann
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
    Aimo,
    AimoRemastered,
    /// Lights only, not readable.
    BurstProAir,
    /// Lights only, stored in a block.
    BurstCore,
    BurstPro,
    KonePro,
    Tyon,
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
    colors: (usize, isize),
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
const LAYERS: &[&str] = &["Normal", "With Easy-Shift held"];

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
            lights: Some(Lights { status: 14, on: 0x33, off: 0x30, flow: 15, mode: 16, speed: 17, colors: (23, -4), count: 2, flows: &["No movement", "Color cycle"], modes: &KOVA }),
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
    (LEFT, "Left click"), (2, "Right click"), (3, "Middle click"), (4, "Double click"), (7, "Forward"), (8, "Back"), (13, "Scroll up"), (14, "Scroll down"), (16, "Cycle profile"), (17, "Next profile"),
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

fn colors(b: &[u8], (at, gap): (usize, isize), count: usize) -> Vec<[u8; 3]> {
    (0..count).map(|i| at.wrapping_add_signed(i as isize * gap)).map(|at| [b[at], b[at + 1], b[at + 2]]).collect()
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
        let at = l.colors.0.wrapping_add_signed(n as isize * l.colors.1);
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
        BurstCore | BurstPro | KonePro => return flash::read(d, v),
        Aimo => return aimo::read(d, &aimo::FIRST),
        AimoRemastered => return aimo::read(d, &aimo::REMASTERED),
        Tyon => return tyon::read(d),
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
    let layers = if v == KoneEmp { LAYERS } else { ALONE };
    let mut names = NAMES;
    let known: &[&str] = match v {
        KoneXtd => &["Left", "Right", "Wheel", "Forward", "Back", "Scroll left", "Scroll right", "DPI up", "DPI down"],
        KonePure => &["Left", "Right", "Wheel", "Forward", "Back"],
        _ => &["Left", "Right", "Wheel"],
    };
    names[..known.len()].copy_from_slice(known);
    s.push(buttons(&names[..now[0].len()], options(v), layers, NO_COMBO, &now));
    if has_macros(v) {
        let help = "Macro 1 replaces the function of Forward, macro 2 that of Back and so on, in the order of the buttons. Saved in the mouse, unencrypted: do not record passwords. Many online games ban macros.";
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
            out.extend(Some(macro_decode((i - FIXED_BUTTONS + 1) as u8, &b)).filter(|m| macros::valid(m).is_ok()));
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
        BurstCore | BurstPro | KonePro => return flash::write(d, v, id, i),
        Aimo => return aimo::write(d, &aimo::FIRST, id, i),
        AimoRemastered => return aimo::write(d, &aimo::REMASTERED, id, i),
        Tyon => return tyon::write(d, id, i),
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
    const COLORS: (usize, isize) = (0x26, 6);

    const MAP: usize = 125;
    /// As the mouse stores them.
    const SLOTS: [&str; 15] =
        ["Left", "Right", "Wheel", "Scroll left", "Scroll right", "Scroll up", "Scroll down", "DPI up", "DPI down", "Side 1", "Side 2", "Side 3", "Side 4", "Easy-Shift button", "Profile button"];
    const LEFT: u32 = 0x0101;
    const ACTIONS: [Act; 19] = [
        (LEFT, "Left click"), (0x0201, "Right click"), (0x0301, "Middle click"), (0x0601, "Back"), (0x0501, "Forward"), (0x0701, "Scroll left"), (0x0801, "Scroll right"), (0x0901, "Scroll up"), (0x0a01, "Scroll down"), (0x0202, "DPI up"),
        (0x0302, "DPI down"), (0x0403, "Play/pause"), (0x0203, "Previous track"), (0x0303, "Next track"), (0x0703, "Volume up"), (0x0803, "Volume down"), (0x0108, "Cycle profile"), (0x010a, "Easy-Shift"), (0, "Disabled"),
    ];
    /// Keys go in the second byte; in their code, in the last.
    const KEYS: u32 = 0x0600;

    fn code(b: &[u8; 4]) -> u32 {
        match *b {
            [0, key @ usages::MODIFIERS..=0xe7, 0, 6] => KEYS << 16 | 0x100 << (key - usages::MODIFIERS),
            [0, key, 0, 6] => KEYS << 16 | key as u32,
            b => u32::from_be_bytes(b),
        }
    }

    fn raw(code: u32) -> [u8; 4] {
        match code.to_be_bytes() {
            [6, 0, 0, key] => [0, key, 0, 6],
            [6, 0, mods, 0] => [0, usages::MODIFIERS + mods.trailing_zeros() as u8, 0, 6],
            b => b,
        }
    }

    /// Here the second byte of the status is a length.
    fn done(d: &Dev) -> Result<()> {
        d.port().pause(160);
        match d.get(4, 4, 4)?[1..] {
            [1..=3, 0, 0] => Ok(()),
            _ => rejected("the mouse rejected the command"),
        }
    }

    fn map(d: &Dev, p: u8) -> Result<Vec<u8>> {
        d.set(&[4, p, 0x90, 0], 4)?;
        done(d)?;
        let b = super::block(d, 7, MAP, p, true)?;
        if b[1] == MAP as u8 { Ok(b) } else { rejected("configuration of unknown size") }
    }

    /// Stores a block and puts it into use.
    fn put(d: &Dev, b: &[u8]) -> Result<()> {
        d.set(b, b.len())?;
        done(d)?;
        d.set(&[0x0e, 6, 1, 0, 0, 0xff], 6)?;
        done(d)
    }

    fn codes(b: &[u8]) -> Vec<Vec<u32>> {
        let all: Vec<u32> = b[3..123].as_chunks::<4>().0.iter().map(code).collect();
        all.chunks(15).map(<[u32]>::to_vec).collect()
    }

    fn assign(d: &Dev, i: &Input) -> Result<()> {
        let mut b = map(d, active(d, 4)?)?;
        remap(&mut codes(&b), i, LEFT)?;
        for (layer, at, code) in &i.buttons {
            let at = 3 + 4 * (15 * layer + at);
            b[at..at + 4].copy_from_slice(&raw(*code));
        }
        let s = sum(&b);
        b[MAP - 2..].copy_from_slice(&s);
        put(d, &b)
    }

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
        let mut s = vec![profile(5, b[2] + 1), with(effect("light", "Effect", &MODES.map(|m| m.0)), v), known(brightness(255), b[0x20])];
        if let Ok(m) = map(d, b[2]) {
            let mut o = actions(&ACTIONS);
            o.extend(key_actions(KEYS as u16));
            s.push(buttons(&SLOTS, o, LAYERS, NO_COMBO, &codes(&m)));
        }
        Ok(s)
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        match id {
            "profile" => {
                d.set(&[5, 4, i.n as u8 - 1, 5], 4)?;
                return done(d);
            }
            BUTTONS => return assign(d, i),
            _ => {}
        }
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
                    let at = COLORS.0 + 6 * n;
                    b[at - 1] = 0xff;
                    b[at..at + 3].copy_from_slice(&i.color);
                }
                // The high bit says the colors come from a theme.
                b[0xa3] &= 0x7f;
            }
        }
        let s = sum(&b);
        b[LEN - 2..].copy_from_slice(&s);
        put(d, &b)
    }
}

/// Burst Core, Burst Pro and Kone Pro: a single block with the lights.
mod flash {
    use super::*;

    const SPEEDS: [u8; 3] = [1, 6, 11];

    struct Block {
        len: usize,
        leds: usize,
        /// First color and spacing.
        colors: (usize, isize),
        help: &'static str,
    }

    fn block(v: Variant) -> Block {
        match v {
            BurstCore => Block { len: 63, leds: 1, colors: (38, 10), help: "" },
            BurstPro => Block { len: 63, leds: 2, colors: (38, 10), help: "The first color is for the wheel and the second for the logo." },
            _ => Block { len: 69, leds: 2, colors: (38, 5), help: "The first color is for the left button and the second for the right one." },
        }
    }

    fn modes(m: &Block) -> [Mode; 5] {
        let n = m.leds as u8;
        [
            (fx("static", "Static", n, false, false), 1), (fx("blink", "Blink", n, true, false), 2), (fx("breathing", "Breathing", n, true, false), 3), (fx("heartbeat", "Heartbeat", n, true, false), 4),
            (WAVE, 0x0a),
        ]
    }

    fn get(d: &Dev, m: &Block) -> Result<Vec<u8>> {
        let b = d.get(6, m.len, m.len)?;
        if b[1] as usize == m.len && b[m.len - 2..] == sum(&b) { Ok(b) } else { rejected("configuration of unknown size") }
    }

    pub fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
        let m = block(v);
        let b = get(d, &m)?;
        let modes = modes(&m);
        let now = modes.iter().find(|e| e.1 == b[0x1e]).map_or(Value::Null, |(e, _)| {
            let mut v = json!({"effect": e.value, "colors": colors(&b, (m.colors.0, m.colors.1), e.colors as usize).iter().map(|c| hex(c)).collect::<Vec<_>>()});
            if e.speed {
                v["speed"] = json!(match b[0x1f] {
                    0..=3 => 1,
                    4..=8 => 2,
                    _ => 3,
                });
            }
            v
        });
        let light = Setting { help: m.help, ..effect("light", "Effect", &modes.map(|e| e.0)) };
        Ok(vec![known(light, now), known(brightness(255), b[0x20])])
    }

    pub fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
        let m = block(v);
        let mut b = get(d, &m)?;
        b[3..6].copy_from_slice(&[6, 6, 0x1f]);
        if id == "brightness" {
            b[0x20] = i.n as u8;
        } else {
            let Some((e, mode)) = modes(&m).into_iter().find(|e| e.0.value == i.effect) else { return invalid("unknown effect") };
            b[0x1e] = mode;
            b[0x1f] = if e.speed { pace(i, SPEEDS) } else { 0xff };
            for (led, color) in [i.color, i.color2].iter().enumerate().take(m.leds) {
                let at = m.colors.0.wrapping_add_signed(led as isize * m.colors.1);
                if v == KonePro {
                    b[at - 2..at].copy_from_slice(&[0x14, if e.colors == 0 { 0 } else { 0xff }]);
                } else if e.colors != 0 {
                    b[36..38].copy_from_slice(&[0x14, 0xff]);
                }
                let color = if e.colors != 0 { *color } else if v == KonePro { [0; 3] } else { [0xf4, 0, 0] };
                b[at..at + 3].copy_from_slice(&color);
            }
        }
        if v == KonePro {
            b[0x2e..0x30].copy_from_slice(&[0x14, 0xff]);
        } else {
            b[34] = 0xff;
        }
        let s = sum(&b);
        b[m.len - 2..].copy_from_slice(&s);
        d.set(&b, m.len)?;
        d.port().pause(10);
        // Leaves the control of a program, so that it shows what it has stored.
        d.set(&[0x0e, 6, 1, 0, 0, 0xff], 6)
    }
}

/// Per RoccatMouse. Its buttons have the same code as those of the first AIMO.
mod tyon {
    use super::{aimo::{COMBO, FIRST, LEFT}, *};

    const LEN: usize = 30;
    const MAP: usize = 99;
    const NAMES: [&str; 16] = [
        "Left", "Right", "Wheel", "Back", "Forward", "Thumb pedal", "Paddle up", "Paddle down", "Back, left side", "Forward, left side", "Back, right side", "Forward, right side", "Fin right", "Fin left", "Scroll up", "Scroll down",
    ];
    mod at {
        pub const ON: usize = 6;
        pub const DPI: usize = 7;
        pub const STAGE: usize = 12;
        pub const RATE: usize = 13;
        pub const LIT: usize = 14;
        pub const FLOW: usize = 15;
        pub const EFFECT: usize = 16;
        pub const SPEED: usize = 17;
        /// After the number of each light.
        pub const COLORS: [usize; 2] = [19, 24];
    }
    /// The wheel and the bottom.
    const BOTH: u8 = 3;
    /// Instead of the ones of a palette.
    const OWN_COLORS: u8 = 0x10;
    const FLOWS: [&str; 4] = ["No movement", "All together", "Up", "Down"];
    const MODES: [Mode; 5] = {
        let [off, fixed, blink, breathing] = KOVA;
        [off, fixed, blink, breathing, (fx("heartbeat", "Heartbeat", 2, true, false), 4)]
    };

    fn done(d: &Dev) -> Result<()> {
        ready(d, 3, 10, 100)
    }

    fn get(d: &Dev, id: u8) -> Result<Vec<u8>> {
        let p = active(d, 3)?;
        d.set(&[4, p, if id == 6 { 0x80 } else { 0x90 }], 3)?;
        done(d)?;
        let len = if id == 6 { LEN } else { MAP };
        let b = block(d, id, len, p, id == 6)?;
        if b[1] == len as u8 { Ok(b) } else { rejected("configuration of unknown size") }
    }

    fn put(d: &Dev, mut b: Vec<u8>) -> Result<()> {
        if b[0] == 6 {
            let s = sum(&b);
            b[LEN - 2..].copy_from_slice(&s);
        }
        d.set(&b, b.len())?;
        done(d)
    }

    fn codes(b: &[u8]) -> Vec<Vec<u32>> {
        let all: Vec<u32> = b[3..].as_chunks::<3>().0.iter().map(|b| FIRST.code(b)).collect();
        all.chunks(NAMES.len()).map(<[u32]>::to_vec).collect()
    }

    pub fn read(d: &Dev) -> Result<Vec<Setting>> {
        let b = get(d, 6)?;
        let on: Vec<usize> = (0..super::SLOTS).filter(|i| b[at::ON] & (1 << i) != 0).collect();
        let mut s = vec![profile(5, b[2] + 1), known(rate(&RATES), RATES.get((b[at::RATE] & 0x0f) as usize).copied().unwrap_or(0))];
        s.push(known(unread("dpi_stage", STAGES, "Active stage", Kind::Choice { options: on.iter().map(|i| opt(i + 1, (i + 1).to_string())).collect() }, ""), b[at::STAGE] as u16 + 1));
        s.extend(on.into_iter().map(|i| known(stage(i, 200, 8200, 50), b[at::DPI + i] as u16 * 50)));
        let light = Setting { help: "The first color is for the wheel and the second for the strip.", ..effect("light", "Effect", &MODES.map(|m| m.0)) };
        s.push(match MODES.iter().find(|m| m.1 == b[at::EFFECT]) {
            _ if b[at::LIT] & BOTH == 0 => with(light, json!({"effect": "off", "colors": []})),
            Some((e, n)) if *n == 0 || b[at::LIT] & (BOTH | OWN_COLORS) == BOTH | OWN_COLORS => {
                let mut v = json!({"effect": e.value, "colors": at::COLORS.iter().take(e.colors as usize).map(|at| hex(&b[*at..at + 3])).collect::<Vec<_>>()});
                if e.speed {
                    v["speed"] = json!(b[at::SPEED]);
                }
                known(light, v)
            }
            _ => light,
        });
        s.push(known(choice("light_flow", LIGHT, "Color movement", &FLOWS), b[at::FLOW]));
        let map = get(d, 7)?;
        let mut o = actions(&ACTIONS.map(|a| (a.0 << 24, a.1)));
        o.extend(actions(&[(0, "Nothing")]));
        o.extend(FIRST.keys());
        s.push(buttons(&NAMES, o, LAYERS, COMBO, &codes(&map)));
        Ok(s)
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        if id == "profile" {
            d.set(&[5, 3, i.n as u8 - 1], 3)?;
            return done(d);
        }
        if id == BUTTONS {
            let mut b = get(d, 7)?;
            remap(&mut codes(&b), i, LEFT)?;
            for (layer, at, code) in &i.buttons {
                let to = 3 + 3 * (NAMES.len() * layer + at);
                b[to..to + 3].copy_from_slice(&FIRST.raw(*code)?);
            }
            return put(d, b);
        }
        let mut b = get(d, 6)?;
        if let Some(n) = place(&DPI[..super::SLOTS], id) {
            b[at::DPI + n] = (i.n / 50) as u8;
            return put(d, b);
        }
        match id {
            "rate" => {
                let Some(n) = RATES.iter().position(|r| *r == i.n) else { return invalid("unknown rate") };
                b[at::RATE] = b[at::RATE] & 0xf0 | n as u8;
            }
            "dpi_stage" => b[at::STAGE] = i.n as u8 - 1,
            "light_flow" => b[at::FLOW] = i.n as u8,
            "light" => {
                let Some((e, n)) = MODES.iter().find(|m| m.0.value == i.effect) else { return invalid("unknown effect") };
                b[at::EFFECT] = *n;
                if *n == 0 {
                    b[at::LIT] &= !BOTH;
                    return put(d, b);
                }
                b[at::LIT] |= BOTH | OWN_COLORS;
                if e.speed {
                    b[at::SPEED] = i.speed;
                }
                for (n, (to, c)) in at::COLORS.into_iter().zip([i.color, i.color2]).enumerate() {
                    b[to - 1..to + 4].copy_from_slice(&[n as u8, c[0], c[1], c[2], 0]);
                }
            }
            _ => return invalid("unknown setting"),
        }
        put(d, b)
    }
}

mod aimo {
    use super::*;

    const MAP: usize = 75;
    const LEDS: usize = 11;
    const NAMES: [&str; 12] = ["Left", "Right", "Wheel", "Scroll left", "Scroll right", "Scroll up", "Scroll down", "Forward", "Back", "Easy-Shift button", "DPI up", "DPI down"];
    pub const LEFT: u32 = 0x0100_0000;
    /// Function, nothing, modifiers and key.
    pub const COMBO: &str = "0500";
    const KEY: u8 = 5;

    pub struct Map {
        len: usize,
        stage: usize,
        dpi: usize,
        max: u16,
        effect: usize,
        bright: usize,
        leds: usize,
        modes: &'static [Mode],
    }
    const AIMO: EffectOpt = fx("aimo", "AIMO", 0, false, false);
    pub const FIRST: Map = Map {
        len: 105, stage: 10, dpi: 5, max: 12000, effect: 18, bright: 20, leds: 46,
        modes: &[FIXED, (fx("blink", "Blink", 1, false, false), 2), (fx("breathing", "Breathing", 1, false, false), 3), (AIMO, 9)],
    };
    pub const REMASTERED: Map = Map { len: 126, stage: 5, dpi: 6, max: 16000, effect: 33, bright: 35, leds: 61, modes: &[NONE, FIXED, BLINK, BREATH, HEART, (WAVE, 7)] };
    const RATE: usize = 26;
    const SNAP: usize = 27;
    const SPEED: usize = 34;
    const THEME: usize = 116;

    impl Map {
        fn remastered(&self) -> bool {
            self.len == REMASTERED.len
        }

        fn dpi(&self, b: &[u8], i: usize) -> u16 {
            if self.remastered() { word(b, self.dpi + 2 * i).saturating_mul(50) } else { b[self.dpi + i] as u16 * 50 }
        }

        /// The first one always returns the profile in use.
        fn get(&self, d: &Dev, id: u8) -> Result<Vec<u8>> {
            let p = active(d, if self.remastered() { 3 } else { 4 })?;
            if self.remastered() {
                select(d, p, if id == 6 { 0x80 } else { 0x90 })?;
            }
            let len = if id == 6 { self.len } else { MAP };
            let b = block(d, id, len, p, id == 6)?;
            if b[1] == len as u8 { Ok(b) } else { rejected("configuration of unknown size") }
        }

        fn put(&self, d: &Dev, mut b: Vec<u8>) -> Result<()> {
            let (id, len) = (b[0], b.len());
            if id == 6 {
                let s = sum(&b);
                b[len - 2..].copy_from_slice(&s);
            }
            if self.remastered() {
                select(d, b[2], if id == 6 { 0x80 } else { 0x90 })?;
            }
            d.set(&b, len)?;
            ready(d, 3, 40, 50)?;
            if self.remastered() {
                // Puts what was written into use.
                d.set(&[0x0e, id, 1, 0, 0, 0xff], 6)?;
                ready(d, 3, 40, 50)?;
            }
            Ok(())
        }

        /// The first one has its own order of modifiers.
        pub fn code(&self, b: &[u8; 3]) -> u32 {
            let mods = match (b[0], self.remastered()) {
                (KEY, true) => b[1],
                (KEY, false) if b[1] & !0x1e == 0 => b[1] & 2 | (b[1] & 4) >> 2 | (b[1] & 0x18) >> 1,
                (KEY, false) => return u32::from_be_bytes([KEY, 0xff, b[1], b[2]]),
                _ => return (b[0] as u32) << 24,
            };
            u32::from_be_bytes([KEY, 0, mods, b[2]])
        }

        /// Those that `raw` takes.
        pub fn keys(&self) -> impl Iterator<Item = Action> {
            let all = self.remastered();
            key_actions(0x0500).filter(move |a| all || !matches!(a.value.as_bytes(), [_, _, _, _, b'1'..=b'9', b'0', ..]))
        }

        pub fn raw(&self, code: u32) -> Result<[u8; 3]> {
            match (code.to_be_bytes(), self.remastered()) {
                ([_, _, mods, _], false) if mods > 0x0f => invalid("this mouse only stores the modifiers of the left side"),
                ([KEY, _, mods, key], false) => Ok([KEY, mods & 2 | (mods & 1) << 2 | (mods & 0x0c) << 1, key]),
                ([f, _, mods, key], _) => Ok([f, mods, key]),
            }
        }

        fn codes(&self, b: &[u8]) -> Vec<Vec<u32>> {
            let all: Vec<u32> = b[3..].as_chunks::<3>().0.iter().map(|b| self.code(b)).collect();
            all.chunks(NAMES.len()).map(<[u32]>::to_vec).collect()
        }
    }

    pub fn read(d: &Dev, m: &Map) -> Result<Vec<Setting>> {
        let b = m.get(d, 6)?;
        let mut s = vec![];
        if m.remastered() {
            s.push(profile(5, b[2] + 1));
            s.push(known(rate(&RATES), RATES.get(b[RATE] as usize).copied().unwrap_or(0)));
            s.push(with(unread("angle_snap", PERFORMANCE, "Angle snapping", Kind::Toggle, "Straightens nearly straight strokes."), b[SNAP] != 0));
        } else {
            s.push(info("profile", "Active profile", (b[2] + 1).to_string()));
        }
        let on: Vec<usize> = (0..super::SLOTS).filter(|i| b[4] & (1 << i) != 0).collect();
        s.push(known(unread("dpi_stage", STAGES, "Active stage", Kind::Choice { options: on.iter().map(|i| opt(i + 1, (i + 1).to_string())).collect() }, ""), b[m.stage] as u16 + 1));
        s.extend(on.into_iter().map(|i| known(stage(i, 100, m.max, 50), m.dpi(&b, i))));
        let c = colors(&b, (m.leds + 1, 5), LEDS);
        let light = effect("light", "Effect", &m.modes.iter().map(|m| m.0.clone()).collect::<Vec<_>>());
        s.push(match m.modes.iter().find(|e| e.1 == b[m.effect]) {
            Some((e, _)) if e.colors == 0 || c.iter().all(|x| *x == c[0]) => {
                let mut v = json!({"effect": e.value, "colors": c.iter().take(e.colors as usize).map(|c| hex(c)).collect::<Vec<_>>()});
                if e.speed {
                    v["speed"] = json!(b[SPEED]);
                }
                known(light, v)
            }
            // Each light has its own color: a single one cannot describe it.
            _ => light,
        });
        s.push(known(brightness(255), b[m.bright]));
        let map = m.get(d, 7)?;
        let mut o = actions(&ACTIONS.iter().filter(|a| !matches!(a.0, 6 | 26)).map(|a| (a.0 << 24, a.1)).chain([(0, "Disabled")]).collect::<Vec<_>>());
        o.extend(m.keys());
        s.push(buttons(&NAMES, o, LAYERS, COMBO, &m.codes(&map)));
        Ok(s)
    }

    pub fn write(d: &Dev, m: &Map, id: &str, i: &Input) -> Result<()> {
        if id == "profile" {
            d.set(&[5, 3, i.n as u8 - 1], 3)?;
            return ready(d, 3, 40, 50);
        }
        if id == BUTTONS {
            let mut b = m.get(d, 7)?;
            remap(&mut m.codes(&b), i, LEFT)?;
            for (layer, at, code) in &i.buttons {
                if m.remastered() && (3..7).contains(at) && *code == 0 {
                    return invalid("the wheel stops working if it is disabled");
                }
                let to = 3 + 3 * (NAMES.len() * layer + at);
                b[to..to + 3].copy_from_slice(&m.raw(*code)?);
            }
            return m.put(d, b);
        }
        let mut b = m.get(d, 6)?;
        match id {
            "rate" => b[RATE] = RATES.iter().position(|r| *r == i.n).unwrap_or(3) as u8,
            "angle_snap" => b[SNAP] = i.n as u8,
            "dpi_stage" => b[m.stage] = i.n as u8 - 1,
            "brightness" => b[m.bright] = i.n as u8,
            "light" => {
                let Some((e, code)) = m.modes.iter().find(|e| e.0.value == i.effect) else { return invalid("unknown effect") };
                b[m.effect] = *code;
                if e.speed {
                    b[SPEED] = i.speed;
                }
                if e.colors == 1 {
                    for led in b[m.leds..m.leds + 5 * LEDS].as_chunks_mut::<5>().0 {
                        led[1..4].copy_from_slice(&i.color);
                        if m.remastered() {
                            (led[0], led[4]) = (0xff, 0);
                        }
                    }
                    if m.remastered() {
                        // Its own colors rather than those of a theme.
                        b[THEME] &= 0x7f;
                    }
                }
            }
            _ => match place(&DPI[..super::SLOTS], id) {
                Some(at) if m.remastered() => {
                    let (x, y) = (m.dpi + 2 * at, m.dpi + 10 + 2 * at);
                    let new = i.n / 50;
                    let across = vertical(word(&b, x), word(&b, y), new);
                    b[x..x + 2].copy_from_slice(&new.to_le_bytes());
                    b[y..y + 2].copy_from_slice(&across.to_le_bytes());
                }
                Some(at) => b[m.dpi + at] = (i.n / 50) as u8,
                None => return invalid("unknown setting"),
            },
        }
        m.put(d, b)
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
        // One that leaves a key pressed could not be written back.
        let mut stuck = blob.clone();
        stuck[78] = 1;
        let stuck = sealed(stuck);
        assert_eq!(val(&Test::new(Proto::Roccat(KoneXtd), [P2, OK, &b, OK, &want, OK, OK, &stuck]), "macros"), json!([]));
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
        want[23..26].copy_from_slice(&[1, 2, 3]);
        want[19..22].copy_from_slice(&[4, 5, 6]);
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
        t.replies([&[5, 4, 1, 0], ready, &b, ready, ready]);
        ok(&t, "light", json!({"effect": "static", "colors": ["#010203"]}), &[(&[4, 1, 0x80, 0xff], 4), (&want, 0xae), (&[0x0e, 6, 1, 0, 0, 0xff], 6)]);

        let t = Test::new(Proto::Roccat(BurstProAir), []);
        ok(&t, "light", json!({"effect": "static", "colors": ["#010203"]}), &[
            (&[6, 1, 0x4c, 6, 6, 1, 0, 0xff, 0x0f], 30),
            (&[6, 1, 0x4c, 6, 0x14, 1, 0xff, 1, 2, 3, 2, 0xff, 1, 2, 3, 3, 0xff, 1, 2, 3, 4, 0xff, 1, 2, 3], 30),
        ]);
    }

    #[test]
    fn stored_lights() {
        let own: &[u8] = &[0x0e, 6, 1, 0, 0, 0xff];
        for (v, len, at) in [(BurstPro, 63, [36, 48]), (KonePro, 69, [36, 43])] {
            let mut b = vec![0; len];
            (b[0], b[1], b[2], b[0x1e], b[0x1f], b[0x20]) = (6, len as u8, 2, 3, 11, 200);
            b[38..41].copy_from_slice(&[7, 8, 9]);
            let b = sealed(b);
            let t = Test::new(Proto::Roccat(v), [&b]);
            assert_eq!((val(&t, "light"), val(&t, "brightness")), (json!({"effect": "breathing", "colors": ["#070809", "#000000"], "speed": 3}), json!(200)));
            let mut want = b.clone();
            want[3..6].copy_from_slice(&[6, 6, 0x1f]);
            (want[0x1e], want[0x1f]) = (1, 0xff);
            want[at[0]..at[0] + 5].copy_from_slice(&[0x14, 0xff, 1, 2, 3]);
            if v == KonePro {
                want[41..46].copy_from_slice(&[0x14, 0xff, 4, 5, 6]);
                want[46..48].copy_from_slice(&[0x14, 0xff]);
            } else {
                want[34] = 0xff;
                want[48..51].copy_from_slice(&[4, 5, 6]);
            }
            assert_eq!(want[at[1]..at[1] + 3], [4, 5, 6]);
            t.replies([&b]);
            ok(&t, "light", json!({"effect": "static", "colors": ["#010203", "#040506"]}), &[(&sealed(want), len), (own, 6)]);
            let mut bad = b.clone();
            bad[50] ^= 1;
            t.replies([&bad]);
            t.refuses("brightness", json!(1), len);
        }
    }

    #[test]
    fn kone_xp_buttons() {
        let mut light = vec![0; 0xae];
        (light[0], light[1], light[2], light[0x1e]) = (6, 0xae, 1, 0x0a);
        let light = sealed(light);
        let mut b = vec![0; 125];
        (b[0], b[1], b[2]) = (7, 125, 1);
        b[3..7].copy_from_slice(&[0, 0, 1, 1]);
        b[3 + 4 * 9..7 + 4 * 9].copy_from_slice(&[0, 0x3a, 0, 6]);
        b[3 + 4 * 15..7 + 4 * 15].copy_from_slice(&[0, 0, 7, 3]);
        let b = sealed(b);
        let (p, one, three): (&[u8], &[u8], &[u8]) = (&[5, 4, 1, 5], &[4, 1, 0, 0], &[4, 3, 0, 0]);
        let t = Test::new(Proto::Roccat(KoneXp), [p, one, &light, one, &b]);
        let now = val(&t, BUTTONS);
        assert_eq!([&now["1"]["n"], &now["10"]["n"], &now["1"]["f"]], ["00000101", "0600003a", "00000703"]);
        let mut want = b.clone();
        want[7..11].copy_from_slice(&[0, 0xe1, 0, 6]);
        want[3 + 4 * 28..7 + 4 * 28].copy_from_slice(&[0, 0, 2, 2]);
        let want = sealed(want);
        t.replies([p, one, &b, three, one]);
        ok(&t, BUTTONS, json!({"2": {"n": "06000200"}, "14": {"f": "00000202"}}), &[(&[4, 1, 0x90, 0], 4), (&want, 125), (&[0x0e, 6, 1, 0, 0, 0xff], 6)]);
        t.replies([p, &[4, 1, 1, 0]]);
        t.refuses(BUTTONS, json!({"2": {"n": "00000101"}}), 125);
        t.replies([one]);
        ok(&t, "profile", json!(3), &[(&[5, 4, 2, 5], 4)]);
    }

    #[test]
    fn tyon() {
        let mut b = vec![0; 30];
        // Stages in steps of 50, the first three in use, and the custom colors of the source.
        b[..19].copy_from_slice(&[6, 30, 1, 0, 0, 0, 7, 8, 16, 32, 64, 164, 1, 0x13, 0x13, 1, 3, 2, 0]);
        b[19..28].copy_from_slice(&[1, 2, 3, 0, 1, 4, 5, 6, 0]);
        let b = sealed(b);
        let mut m = vec![0; 99];
        (m[0], m[1], m[2], m[3], m[6], m[21]) = (7, 99, 1, 1, 2, 0x80);
        // Ctrl + Shift + V.
        m[18..21].copy_from_slice(&[5, 6, 0x19]);
        let t = Test::new(Proto::Roccat(Tyon), [P2, OK, &b, P2, OK, &m]);
        for (id, v) in [("profile", json!(2)), ("rate", json!(1000)), ("dpi_stage", json!(2)), ("dpi_1", json!(400)), ("dpi_3", json!(1600)), ("light_flow", json!(1)), ("light", json!({"effect": "breathing", "colors": ["#010203", "#040506"], "speed": 2}))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        let now = val(&t, BUTTONS);
        assert_eq!((&now["6"]["n"], &now["7"]["n"], t.has("dpi_4")), (&json!("05000319"), &json!("80000000"), false));
        let (light, keys): (&[u8], &[u8]) = (&[4, 1, 0x80], &[4, 1, 0x90]);
        let changed = |edit: &dyn Fn(&mut Vec<u8>)| {
            let mut want = b.clone();
            edit(&mut want);
            sealed(want)
        };
        for (id, v, want) in [
            ("dpi_2", json!(8200), changed(&|b| b[8] = 164)),
            ("rate", json!(500), changed(&|b| b[13] = 0x12)),
            ("light", json!({"effect": "static", "colors": ["#0a0b0c", "#0d0e0f"]}), changed(&|b| {
                b[16] = 1;
                b[19..22].copy_from_slice(&[10, 11, 12]);
                b[24..27].copy_from_slice(&[13, 14, 15]);
            })),
            ("light", json!({"effect": "off"}), changed(&|b| (b[14], b[16]) = (0x10, 0))),
        ] {
            t.replies([P2, OK, &b, OK]);
            ok(&t, id, v, &[(light, 3), (&want, 30)]);
        }
        let mut want = m.clone();
        want[9..12].copy_from_slice(&[0x41, 0, 0]);
        want[51..54].copy_from_slice(&[5, 4, 6]);
        t.replies([P2, OK, &m, OK]);
        ok(&t, BUTTONS, json!({"3": {"n": "41000000"}, "1": {"f": "05000106"}}), &[(keys, 3), (&want, 99)]);
        let mut bad = b.clone();
        bad[7] ^= 1;
        t.replies([P2, OK, &bad, OK]);
        t.refuses("dpi_2", json!(1600), 30);
    }

    /// A Tyon with its five profiles, which answers by the number of the report.
    struct Tyons(std::cell::RefCell<(u8, u8, Vec<Vec<u8>>)>);

    impl Port for Tyons {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn feature(&self, b: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            match *b {
                [4, p, 0x80 | 0x90] => s.1 = p,
                [5, 3, p] => s.0 = p,
                [id @ (6 | 7), len, p, ..] => {
                    assert!(b.len() == len as usize && (id == 7 || b[28..] == sum(b)));
                    s.2[2 * p as usize + id as usize - 6] = b.to_vec();
                }
                _ => panic!("{b:02x?}"),
            }
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let s = self.0.borrow();
            let r = match b[0] {
                4 => vec![4, 1, 0],
                5 => vec![5, 3, s.0],
                id => s.2[2 * s.1 as usize + id as usize - 6].clone(),
            };
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            Ok(0)
        }
        fn input(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    #[test]
    fn tyon_what_is_offered_and_only_that() {
        let mouse = |fill: Option<u8>| {
            let blocks = (0..5).flat_map(|p| {
                let mut b = vec![0; 30];
                b[..19].copy_from_slice(&[6, 30, p, 0, 0, 0, 0x1f, 8, 16, 32, 64, 164, 1, 0x13, 0x13, 1, 3, 2, 0]);
                b[23] = 1;
                let mut m = vec![0; 99];
                (m[0], m[1], m[2], m[3], m[6]) = (7, 99, p, 1, 2);
                match fill {
                    Some(n) => [vec![n; 30], vec![n; 99]],
                    None => [sealed(b), m],
                }
            });
            let io = Io::new(Box::new(Tyons(std::cell::RefCell::new((0, 0, blocks.collect())))), None);
            crate::mice::tests::Sim::new((), |_, _| vec![]).mouse_at(Proto::Roccat(Tyon), Dev::new(io, vec![8]))
        };
        crate::fuzz::contract(mouse(None).driver(), &[]);
        assert!(mouse(Some(0)).fails() && mouse(Some(0xff)).fails());
    }

    #[test]
    fn kone_aimo() {
        let mut b = vec![0; 105];
        (b[0], b[1], b[2], b[4], b[10], b[18], b[19], b[20], b[101]) = (6, 0x69, 1, 3, 1, 1, 6, 0xff, 0x80);
        b[5..10].copy_from_slice(&[8, 0x16, 24, 32, 64]);
        for led in 0..11 {
            b[46 + 5 * led..51 + 5 * led].copy_from_slice(&[0xff, 1, 2, 3, 0]);
        }
        let b = sealed(b);
        let mut m = vec![0; 75];
        (m[0], m[1], m[2], m[3]) = (7, 0x4b, 1, 1);
        // Shift and J, as documented by roccat-mouse.
        m[30..33].copy_from_slice(&[5, 2, 0x0d]);
        m[33..36].copy_from_slice(&[5, 0x1c, 0x0e]);
        let p: &[u8] = &[5, 4, 1, 0];
        let t = Test::new(Proto::Roccat(Aimo), [p, &b, p, &m]);
        for (id, v) in [("dpi_stage", json!(2)), ("dpi_2", json!(1100)), ("light", json!({"effect": "static", "colors": ["#010203"]})), ("brightness", json!(255))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        let now = val(&t, BUTTONS);
        assert_eq!([&now["1"]["n"], &now["10"]["n"], &now["11"]["n"]], ["01000000", "0500020d", "05000d0e"]);
        let mut want = m.clone();
        want[27..30].copy_from_slice(&[5, 0x1e, 0x04]);
        want[39..42].copy_from_slice(&[0x23, 0, 0]);
        t.replies([p, &m, OK]);
        ok(&t, BUTTONS, json!({"9": {"n": "05000f04"}, "1": {"f": "23000000"}}), &[(&want, 75)]);
        t.replies([p, &m, OK]);
        t.refuses(BUTTONS, json!({"9": {"n": "05001004"}}), 75);
        let mut want = b.clone();
        want[6] = 240;
        let want = sealed(want);
        t.replies([p, &b, OK]);
        ok(&t, "dpi_2", json!(12000), &[(&want, 105)]);
    }

    #[test]
    fn kone_aimo_remastered() {
        let mut b = vec![0; 126];
        (b[0], b[1], b[2], b[4], b[5], b[26], b[33], b[34], b[35], b[116]) = (6, 126, 1, 0x1f, 2, 3, 3, 2, 0xff, 0x81);
        for i in 0..5 {
            (b[6 + 2 * i], b[16 + 2 * i]) = (8 << i, 8 << i);
        }
        let b = sealed(b);
        let mut m = vec![0; 75];
        (m[0], m[1], m[2], m[3], m[18], m[24], m[27]) = (7, 75, 1, 1, 13, 7, 8);
        let t = Test::new(Proto::Roccat(AimoRemastered), [P2, OK, &b, P2, OK, &m]);
        for (id, v) in [("profile", json!(2)), ("rate", json!(1000)), ("dpi_stage", json!(3)), ("dpi_5", json!(6400)), ("angle_snap", json!(false)), ("light", json!({"effect": "breathing", "colors": ["#000000"], "speed": 2}))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        assert_eq!(val(&t, BUTTONS)["8"]["n"], "07000000");
        let mut want = b.clone();
        (want[33], want[116]) = (1, 1);
        for led in 0..11 {
            want[61 + 5 * led..66 + 5 * led].copy_from_slice(&[0xff, 1, 2, 3, 0]);
        }
        let want = sealed(want);
        t.replies([P2, OK, &b, OK, &[4, 3, 0], OK, OK]);
        ok(&t, "light", json!({"effect": "static", "colors": ["#010203"]}), &[(&[4, 1, 0x80], 3), (&[4, 1, 0x80], 3), (&want, 126), (&[0x0e, 6, 1, 0, 0, 0xff], 6)]);
        let mut want = b.clone();
        want[14..16].copy_from_slice(&[0x40, 1]);
        want[24..26].copy_from_slice(&[0x40, 1]);
        let want = sealed(want);
        t.replies([P2, OK, &b, OK, OK, OK]);
        ok(&t, "dpi_5", json!(16000), &[(&[4, 1, 0x80], 3), (&[4, 1, 0x80], 3), (&want, 126), (&[0x0e, 6, 1, 0, 0, 0xff], 6)]);
        let mut want = m.clone();
        want[30..33].copy_from_slice(&[5, 0x20, 0x04]);
        t.replies([P2, OK, &m, OK, OK, OK]);
        ok(&t, BUTTONS, json!({"10": {"n": "05002004"}}), &[(&[4, 1, 0x90], 3), (&[4, 1, 0x90], 3), (&want, 75), (&[0x0e, 7, 1, 0, 0, 0xff], 6)]);
        t.replies([P2, OK, &m]);
        t.refuses(BUTTONS, json!({"6": {"n": "00000000"}}), 75);
    }
}
