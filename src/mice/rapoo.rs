// SPDX-FileCopyrightText: 2026 D3m0nZOnFire
// SPDX-FileCopyrightText: 2026 zizyfuzz
// SPDX-FileCopyrightText: 2026 ShuiJu
// SPDX-FileCopyrightText: 2026 anyin233
// SPDX-FileCopyrightText: 2026 pedro3z0
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Rapoo VT3 and VT2: each memory block is read, the requested change applied and the block read again.

use super::{compx::battery, *};
use crate::macros::{Event, Macro};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// VT3 PRO, by cable or through its receiver.
    Wired,
    Receiver,
    /// VT3 of the 2nd generation.
    Gen2 { wired: bool },
    /// The other VT with its memory. The fine ones have a PAW3950U or a PAW3955U, and the others a PAW3398.
    Vt { wired: bool, fine: bool },
    Vt3s,
    Vt2Rt,
}
use Variant::*;

impl Variant {
    /// Whether it has eight profiles, with buttons and macros.
    pub fn full(self) -> bool {
        matches!(self, Gen2 { .. } | Vt { .. })
    }
}

/// Way to the mouse, at the start of every request.
fn way(v: Variant) -> u8 {
    if matches!(v, Wired | Gen2 { wired: true } | Vt { wired: true, .. }) { 0xff } else { 0xa5 }
}

const REPORT: u8 = 0xba;
const READ: u8 = 0xa4;
const WRITE: u8 = 0xa5;
const BATTERY: u8 = 0xaa;

/// Address and size of each block.
type Block = (u16, usize);
const RATE: Block = (0x880, 4);
const SENSOR: Block = (0x884, 4);
const DPI_X: Block = (0x888, 16);
const ACTIVE: Block = (0x898, 4);
const TIMING: Block = (0x8c0, 4);
const DPI_Y: Block = (0x8c8, 16);

const HZ: [(u8, u16); 7] = [(8, 125), (4, 250), (2, 500), (1, 1000), (0x84, 2000), (0x82, 4000), (0x81, 8000)];
const DEBOUNCE: [u16; 7] = [1, 2, 4, 8, 16, 24, 32];
/// Toggles: block, position, bit and whether the bit turns them off.
const TOGGLES: [(&str, &str, Block, usize, u8, bool); 3] =
    [("motion_sync", "Motion Sync", SENSOR, 1, 1, false), ("angle_snap", "Angle snapping", TIMING, 3, 1, true), ("ripple", "Ripple control", TIMING, 3, 2, true)];
const TIMES: [(&str, &str, usize); 2] = [("debounce", "Press debounce time", 0), ("debounce_up", "Release debounce time", 1)];

/// Until it picks up the request it shows the previous response: only one that arrives after seeing it busy counts.
fn call(d: &Dev, v: Variant, cmd: u8, at: u16, len: usize, data: &[u8]) -> Result<Vec<u8>> {
    let [lo, hi] = at.to_le_bytes();
    for _ in 0..4 {
        d.port().pause(50);
        d.io.send(&[&[REPORT, way(v), cmd, len as u8, lo, hi, 0, 0], data].concat(), 33)?;
        let mut busy = false;
        for again in 0..500 {
            d.port().pause(2);
            let mut b = [0; 33];
            b[0] = REPORT;
            if d.port().input(&mut b)? < 33 || b[0] != REPORT {
                return rejected("incomplete response");
            }
            match b[1] {
                1 if busy => return Ok(b[1..].to_vec()),
                1 if again > 50 => break,
                1 => {}
                _ => busy = true,
            }
        }
    }
    Err(Error::Offline)
}

/// Has a 1 or a 2 where other responses have a 0.
fn power(d: &Dev, v: Variant) -> Result<(u8, bool)> {
    for _ in 0..4 {
        let r = call(d, v, BATTERY, 0, 0, &[])?;
        if r[1] != 0 {
            return Ok((r[2], r[1] == 2));
        }
    }
    rejected("the mouse repeats an earlier response")
}

/// Sometimes it repeats the previous response; asking for the battery first reveals it.
fn get(d: &Dev, v: Variant, b: Block) -> Result<Vec<u8>> {
    for _ in 0..4 {
        power(d, v)?;
        let r = call(d, v, READ, b.0, b.1, &[])?;
        if r[1] == 0 {
            return Ok(r[4..4 + b.1].to_vec());
        }
    }
    rejected("the mouse repeats an earlier response")
}

fn put(d: &Dev, v: Variant, b: Block, data: &[u8]) -> Result<()> {
    for _ in 0..4 {
        call(d, v, WRITE, b.0, b.1, data)?;
        if get(d, v, b)? == data {
            return Ok(());
        }
    }
    rejected("the mouse did not store the change")
}

/// Wired and wireless polling rates are stored separately.
fn rate_at(v: Variant) -> usize {
    if v == Variant::Wired { 2 } else { 0 }
}

/// Which of the eight profiles is active. They all have the same layout.
const PROFILE_AT: u16 = 0x10c;
const MODES: [&str; 6] = ["Office", "Balanced", "Firepower", "Turbo", "Competitive", "Frenzy"];
/// First and last mode at each rate, which keeps its own.
const ALLOWED: [(usize, usize); 7] = [(0, 1), (0, 1), (0, 2), (1, 5), (2, 5), (3, 5), (3, 5)];
const SCAN: [u16; 4] = [1000, 2000, 4000, 8000];
const NEVER: u8 = 0xff;
/// Setting, name, place, and place of its switch.
const CLICKS: [(&str, &str, u16, u16); 6] = [
    ("click_left_point", "Left click: actuation point", 744, 0), ("click_left_rapid", "Left click: Rapid Trigger", 745, 740), ("click_left_haptic", "Left click: vibration", 756, 0),
    ("click_right_point", "Right click: actuation point", 752, 0), ("click_right_rapid", "Right click: Rapid Trigger", 753, 748), ("click_right_haptic", "Right click: vibration", 760, 0),
];
const CORRECTIONS: u16 = 707;
const SWITCHES: [(&str, &str, &str, u16, u8); 5] = [
    ("angle_snap", PERFORMANCE, "Angle snapping", CORRECTIONS, 1), ("ripple", PERFORMANCE, "Ripple control", CORRECTIONS, 2), ("glass", PERFORMANCE, "Work on glass", 709, 1), ("full_power", "Power", "Full radio power", 728, 1),
    ("low_light", LIGHT, "Low battery light", 729, 1),
];
const FINEST: u16 = 45000;
/// By place in the memory. The nameless ones are not on this mouse.
const SLOTS: [&str; 15] = ["Left", "Wheel", "Right", "DPI up", "DPI down", "Forward", "Back", "", "", "Scroll up", "Scroll down", "", "", "Bottom", ""];
const LEFT: u32 = 0x0300_0100;
const ACTIONS: [Act; 15] = [
    (LEFT, "Left click"), (0x0300_0200, "Right click"), (0x0300_0400, "Middle click"), (0x0300_0800, "Back"), (0x0300_1000, "Forward"), (0x0800_0500, "DPI up"), (0x0800_0600, "DPI down"),
    (0x0400_00cd, "Play/pause"), (0x0400_00b5, "Next track"), (0x0400_00b6, "Previous track"), (0x0400_00b7, "Stop"), (0x0400_00e2, "Mute"), (0x0400_00e9, "Volume up"), (0x0400_00ea, "Volume down"), (0x0700_0000, "Disabled"),
];
const COMBO: &str = "0002";

/// Keys go with their modifiers in front, whether the mouse stores any or not.
fn code(b: &[u8]) -> u32 {
    match *b {
        [0, 0, key, 0] => 0x0002_0000 | key as u32,
        [2, key, mods, 0] => 0x0002_0000 | (mods as u32) << 8 | key as u32,
        // Would look like one of the above.
        [0, a, b, c] => u32::from_be_bytes([0xfe, a, b, c]),
        _ => u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
    }
}

fn record(code: u32) -> [u8; 4] {
    match code.to_be_bytes() {
        [0, 2, 0, key] => [0, 0, key, 0],
        [0, 2, mods, key] => [2, key, mods, 0],
        b => b,
    }
}

/// The answer replaces the request, and on some systems also the number of the report.
fn exchange(d: &Dev, v: Variant, cmd: u8, at: u32, len: usize, data: &[u8]) -> Result<Vec<u8>> {
    d.io.send(&[&[6, way(v), cmd, len as u8], &at.to_le_bytes()[..], data].concat(), 33)?;
    for _ in 0..50 {
        d.port().pause(10);
        let mut b = [0; 33];
        let feature = v.full();
        b[0] = if feature { 8 } else { 6 };
        let id = b[0];
        let n = if feature { d.port().get_feature(&mut b)? } else { d.port().input(&mut b)? };
        let r = &b[..n.min(33)];
        let r = r.strip_prefix(&[id]).unwrap_or(r);
        if r.len() < 4 + len {
            return rejected("incomplete response");
        }
        if r[0] == 1 {
            return Ok(r.to_vec());
        }
    }
    Err(Error::Offline)
}

fn peek(d: &Dev, v: Variant, at: impl Into<u32>, len: usize) -> Result<Vec<u8>> {
    Ok(exchange(d, v, READ, at.into(), len, &[])?[4..4 + len].to_vec())
}

/// Twice, because its answers do not say what they answer: one from before must not end up written.
fn steady(d: &Dev, v: Variant, at: u16, len: usize) -> Result<Vec<u8>> {
    let b = peek(d, v, at, len)?;
    if peek(d, v, at, len)? == b { Ok(b) } else { rejected("the mouse repeats an earlier response") }
}

fn poke(d: &Dev, v: Variant, at: impl Into<u32>, data: &[u8]) -> Result<()> {
    let at = at.into();
    exchange(d, v, WRITE, at, data.len(), data)?;
    if peek(d, v, at, data.len())? == data { Ok(()) } else { rejected("the mouse did not store the change") }
}

/// Macros of the 2nd generation, shared by the eight profiles.
const MACROS: u8 = 12;
const MACRO_LEN: usize = 4096;
const PACKET: usize = 24;
/// In place of a key: buttons and wheel.
const MOUSE: u8 = 248;

fn macro_name(id: u8) -> u32 {
    64768 + 16 * (id as u32 - 1)
}

fn macro_at(id: u8) -> u32 {
    65536 + MACRO_LEN as u32 * (id as u32 - 1)
}

/// Its size and times it runs, and then the wait before each event, whether it goes down, and the key.
fn macro_encode(m: &Macro) -> Result<Vec<u8>> {
    let mut b = vec![0, 0, 1, 0];
    let mut wait = 0;
    for e in &m.events {
        let (down, key, rest): (_, _, &[u8]) = match *e {
            Event::Wait { ms } => {
                wait += ms;
                continue;
            }
            Event::Down { key } => (true, key, &[]),
            Event::Up { key } => (false, key, &[]),
            Event::Press { button } => (true, MOUSE, &[1 << (button - 1), 0, 0, 0, 0, 0, 0]),
            Event::Release { button } => (false, MOUSE, &[1 << (button - 1), 0, 0, 0, 0, 0, 0]),
            Event::Wheel { up } => (false, MOUSE, if up { &[0, 0, 0, 0, 0, 1, 0] } else { &[0, 0, 0, 0, 0, 0xff, 0] }),
        };
        if wait > 0x7fff {
            return invalid("a delay must last less than 32 seconds");
        }
        b.extend(((wait as u16) << 1 | down as u16).to_le_bytes());
        b.push(key);
        b.extend(rest);
        wait = 0;
    }
    if wait > 0 {
        return invalid("this mouse does not store a delay at the end of a macro");
    }
    if b.len() > MACRO_LEN {
        return invalid("the macro does not fit in the mouse");
    }
    let len = b.len() as u16;
    b[..2].copy_from_slice(&len.to_le_bytes());
    Ok(b)
}

/// `None` if it holds something that could not be written back.
fn macro_decode(b: &[u8]) -> Option<Vec<Event>> {
    let mut events = vec![];
    let mut rest = b.get(4..).filter(|_| b[2..4] == [1, 0])?;
    while let [lo, hi, key, more @ ..] = rest {
        let (wait, down) = (u16::from_le_bytes([*lo, *hi]) >> 1, lo & 1 != 0);
        if wait > 0 {
            events.push(Event::Wait { ms: wait as u32 });
        }
        rest = more;
        events.push(match (*key, more) {
            (MOUSE, [mask, 0, 0, 0, 0, wheel, 0, after @ ..]) => {
                rest = after;
                match (mask, wheel, down) {
                    (1 | 2 | 4 | 8 | 16, 0, true) => Event::Press { button: mask.trailing_zeros() as u8 + 1 },
                    (1 | 2 | 4 | 8 | 16, 0, false) => Event::Release { button: mask.trailing_zeros() as u8 + 1 },
                    (0, 1 | 0xff, false) => Event::Wheel { up: *wheel == 1 },
                    _ => return None,
                }
            }
            (1..=0xe7, _) if down => Event::Down { key: *key },
            (1..=0xe7, _) => Event::Up { key: *key },
            _ => return None,
        });
    }
    rest.is_empty().then_some(events)
}

fn macro_load(d: &Dev, v: Variant, id: u8, len: usize) -> Result<Vec<u8>> {
    let mut b = vec![];
    while b.len() < len {
        b.extend(peek(d, v, macro_at(id) + b.len() as u32, PACKET.min(len - b.len()))?);
    }
    Ok(b)
}

/// Those that can be shown, and the numbers of the others.
fn macros_of(d: &Dev, v: Variant) -> Result<(Vec<Macro>, Vec<u8>)> {
    let (mut shown, mut taken) = (vec![], vec![]);
    for id in 1..=MACROS {
        let len = word(&peek(d, v, macro_at(id), 8)?, 0) as usize;
        if !(5..=MACRO_LEN).contains(&len) {
            continue;
        }
        let name = peek(d, v, macro_name(id), 16)?;
        let name = name.split(|c| matches!(c, 0 | 0xff)).next().map(String::from_utf8_lossy).unwrap_or_default().trim().to_string();
        let name = if name.is_empty() { format!("Macro {id}") } else { name };
        match macro_decode(&macro_load(d, v, id, len)?).map(|events| Macro { id, name, repeat: Default::default(), events }).filter(|m| macros::valid(m).is_ok()) {
            Some(m) => shown.push(m),
            None => taken.push(id),
        }
    }
    Ok((shown, taken))
}

/// Functions of the buttons this mouse has, in all the profiles.
fn pressed(d: &Dev, v: Variant) -> Result<Vec<u32>> {
    let mut out = vec![];
    for at in (0..PROFILES).flat_map(|n| (0..60).step_by(12).map(move |at| base(n) + at)) {
        out.extend(peek(d, v, at, 12)?.as_chunks::<4>().0.iter().map(|b| code(b)));
    }
    Ok(out.chunks(SLOTS.len()).flat_map(|p| p.iter().zip(SLOTS)).filter(|(_, name)| !name.is_empty()).map(|(c, _)| *c).collect())
}

fn play(id: u8) -> u32 {
    0x0500_0000 | (id as u32 - 1) << 8
}

/// It is stored on receiving nothing one byte later.
fn macro_store(d: &Dev, v: Variant, at: u32, data: &[u8]) -> Result<()> {
    for (i, part) in data.chunks(PACKET).enumerate() {
        exchange(d, v, WRITE, at + (PACKET * i) as u32, part.len(), part)?;
    }
    exchange(d, v, WRITE, at + 1, 0, &[])?;
    d.port().pause(300);
    Ok(())
}

fn write_macros(d: &Dev, v: Variant, want: &[Macro]) -> Result<()> {
    let (now, taken) = macros_of(d, v)?;
    let gone: Vec<&Macro> = now.iter().filter(|n| want.iter().all(|w| w.id != n.id)).collect();
    if !gone.is_empty() {
        let used = pressed(d, v)?;
        if let Some(m) = gone.iter().find(|m| used.contains(&play(m.id))) {
            return invalid(&format!("\"{}\" is assigned to a button; change it before deleting the macro", m.name));
        }
    }
    let mut new = vec![];
    for id in 1..=MACROS {
        match (want.iter().find(|m| m.id == id), now.iter().find(|m| m.id == id)) {
            (Some(_), _) if taken.contains(&id) => return invalid("that number has a macro that does not read correctly and could not be restored"),
            (Some(m), old) if Some(m) != old => {
                if m.name.len() > 16 {
                    return invalid("the name does not fit in the mouse: 16 letters, and accented ones count double");
                }
                new.push((id, macro_encode(m)?, padded(m.name.as_bytes(), 16)));
            }
            (None, Some(_)) => new.push((id, vec![4, 0, 0, 0], vec![0; 16])),
            _ => {}
        }
    }
    for (id, data, name) in new {
        // The first write after a while can be lost.
        let mut tries = 0..3;
        loop {
            if tries.next().is_none() {
                return rejected("the mouse did not store the change");
            }
            macro_store(d, v, macro_at(id), &data)?;
            if macro_load(d, v, id, data.len())? == data {
                break;
            }
        }
        macro_store(d, v, macro_name(id), &name)?;
        if peek(d, v, macro_name(id), 16)? != name {
            return rejected("the mouse did not store the change");
        }
    }
    Ok(())
}

const PROFILES: u8 = 8;

fn base(n: u8) -> u16 {
    0x600 + 0x400 * n as u16
}

/// Active profile and where it starts.
fn active(d: &Dev, v: Variant) -> Result<(u8, u16)> {
    let n = steady(d, v, PROFILE_AT, 1)?[0];
    if n < PROFILES { Ok((n, base(n))) } else { rejected("unknown profile") }
}

fn read_slots(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let (now, base) = active(d, v)?;
    let get = |at: u16, len| peek(d, v, base + at, len);
    let (full, fine) = (v.full(), matches!(v, Vt { fine: true, .. }));
    let mut s = vec![];
    if full {
        s.push(profile(PROFILES, now + 1));
    }
    let (perf, timing, radio, modes) = (get(640, 8)?, get(704, 8)?, get(728, 4)?, get(732, 8)?);
    let hz = HZ.iter().position(|h| h.0 == perf[0]);
    s.push(known(rate(&HZ.map(|h| h.1)), hz.map(|h| HZ[h].1)));
    if let Some(h) = hz {
        let (first, last) = ALLOWED[h];
        s.push(known(unread("mode", PERFORMANCE, "Performance mode", Kind::Choice { options: (first..=last).map(|m| opt(m as u8, MODES[m])).collect() }, "Each polling rate has its own."), modes[h]));
    }
    let low = if fine || v == Vt2Rt { 7 } else { 10 };
    s.push(known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: (0..11).map(|i| opt(i + 1, format!("{} mm", (low + i) as f32 / 10.0))).collect() }, ""), perf[4]));
    s.push(known(unread("motion_sync", PERFORMANCE, "Motion Sync", Kind::Toggle, ""), (perf[5] < 2).then_some(perf[5] == 1)));
    let mut minutes = vec![2, 3, 5, 10, 15, 20, 30, 60, 120];
    if (2..=120).contains(&timing[2]) && !minutes.contains(&timing[2]) {
        minutes.push(timing[2]);
        minutes.sort_unstable();
    }
    minutes.push(NEVER);
    let sleep = minutes.iter().map(|m| opt(*m, if *m == NEVER { "Never".into() } else { format!("{m} min") })).collect();
    s.push(known(unread("sleep", "Power", "Sleep", Kind::Choice { options: sleep }, ""), timing[2]));
    for (id, group, label, at, bit) in SWITCHES {
        // For some sources the bits of the corrections turn them on, and for others off.
        if full && (at != CORRECTIONS || matches!(v, Gen2 { .. })) || id == "full_power" {
            let b = if at < 728 { timing[at as usize - 704] } else { radio[at as usize - 728] };
            s.push(with(unread(id, group, label, Kind::Toggle, ""), b & bit != 0));
        }
    }
    if full {
        s.push(known(unread("scan", PERFORMANCE, "Button scan rate", Kind::Choice { options: SCAN.iter().zip(3..).map(|(hz, n)| opt(n, format!("{hz} Hz"))).collect() }, ""), perf[1]));
        for (id, label, at) in TIMES {
            s.push(known(span(id, PERFORMANCE, label, 0, 32, 1, "ms"), timing[at]));
        }
        let kind = Kind::Range { min: -30.0, max: 30.0, step: 1.0, unit: "°" };
        s.push(known(unread("rotation", PERFORMANCE, "Sensor rotation", kind, "Makes up for holding the mouse at an angle."), timing[4] as i8));
        s.push(known(nth("dpi_stage", STAGES, "Active stage", 7), get(664, 1)?[0] as u16 + 1));
        let dpi = get(648, 14)?;
        let (least, most, step) = if fine { (10, FINEST, 10) } else { (50, 26000, 50) };
        s.extend((0..7).map(|i| known(stage(i, least, most, step), word(&dpi, 2 * i))));
        let mut keys = vec![];
        for at in (0..60).step_by(12) {
            keys.extend(get(at, 12)?.as_chunks::<4>().0.iter().map(|b| code(b)));
        }
        let mut o = actions(&ACTIONS);
        o.extend((1..=MACROS).map(|n| Action { group: "Macros", label: format!("Macro {n}"), value: text(play(n)) }));
        o.extend(key_actions(2));
        s.push(buttons(&SLOTS, o, ALONE, COMBO, &[keys]));
        let (list, taken) = macros_of(d, v)?;
        let help = "Assign them to a button in an onboard profile. Saved in the mouse, unencrypted: do not record passwords. Many online games ban macros.";
        s.push(with(unread("macros", "Macros", "Mouse macros", Kind::Macros { keys: usages::all(), max: MACROS, repeat: false, taken }, help), json!(list)));
    }
    if v == Vt2Rt {
        for (id, label, at, switch) in CLICKS {
            let n = get(at, 1)?[0];
            if switch > 0 {
                let options = (0..=10).map(|n| opt(n, if n == 0 { "Off".into() } else { n.to_string() })).collect();
                s.push(known(unread(id, "Actuation", label, Kind::Choice { options }, ""), if get(switch, 1)?[0] == 0 { 0 } else { n }));
            } else {
                s.push(known(span(id, "Actuation", label, id.ends_with("point") as u16, 10, 1, ""), n));
            }
        }
    }
    let (level, charging) = exchange(d, v, BATTERY, 0, 0, &[]).map_or((255, false), |r| (r[2], matches!(r[1], 2 | 3)));
    s.push(battery(level, charging));
    Ok(s)
}

fn write_slots(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    if id == "profile" {
        return poke(d, v, PROFILE_AT, &[n - 1]);
    }
    if id == "macros" {
        return write_macros(d, v, &i.macros);
    }
    let base = active(d, v)?.1;
    let put = |at: u16, n: u8| poke(d, v, base + at, &[n]);
    if let Some(s) = SWITCHES.iter().find(|s| s.0 == id) {
        let now = steady(d, v, base + s.3, 1)?[0];
        return put(s.3, if n > 0 { now | s.4 } else { now & !s.4 });
    }
    if let Some((_, _, at)) = TIMES.into_iter().find(|t| t.0 == id) {
        return put(704 + at as u16, n);
    }
    if let Some((.., at, switch)) = CLICKS.into_iter().find(|c| c.0 == id) {
        if switch == 0 || n > 0 {
            put(at, n)?;
        }
        return if switch > 0 { put(switch, (n > 0) as u8) } else { Ok(()) };
    }
    match id {
        "rate" => put(640, HZ.iter().find(|h| h.1 == i.n).map_or(1, |h| h.0)),
        "mode" => {
            let rate = steady(d, v, base + 640, 1)?[0];
            match HZ.iter().position(|h| h.0 == rate) {
                Some(h) if (ALLOWED[h].0..=ALLOWED[h].1).contains(&(n as usize)) => put(732 + h as u16, n),
                _ => invalid("the current polling rate does not have that mode"),
            }
        }
        "scan" => put(641, n),
        "lod" => put(644, n),
        "motion_sync" => put(645, n),
        "sleep" => put(706, n),
        "rotation" => put(708, n),
        "dpi_stage" => put(664, n - 1),
        BUTTONS => {
            let mut keys = vec![];
            for at in (0..60).step_by(12) {
                keys.extend(peek(d, v, base + at, 12)?.as_chunks::<4>().0.iter().map(|b| code(b)));
            }
            // Places without a button do not count as a left click.
            keys.iter_mut().zip(SLOTS).filter(|(_, name)| name.is_empty()).for_each(|(k, _)| *k = 0);
            remap(&mut [keys], i, LEFT)?.iter().try_for_each(|(_, at, code)| poke(d, v, base + 4 * *at as u16, &record(*code)))
        }
        _ => {
            let Some(at) = place(&DPI, id).filter(|at| *at < 7) else { return invalid("unknown setting") };
            let (mut x, mut y) = (steady(d, v, base + 648, 14)?, steady(d, v, base + 712, 14)?);
            let new = vertical(word(&x, 2 * at), word(&y, 2 * at), i.n);
            x[2 * at..][..2].copy_from_slice(&i.n.to_le_bytes());
            y[2 * at..][..2].copy_from_slice(&new.to_le_bytes());
            let empty = |s: &[u8]| matches!(word(s, 0), 0 | 0xffff);
            // Last of the stages in use, which only grows: how many there were is the owner's choice.
            let last = steady(d, v, base + 662, 1)?[0] as usize;
            let used = if last < 7 { last + 1 } else { (0..at).take_while(|i| !empty(&x[2 * i..])).count() };
            for axis in [&mut x, &mut y] {
                fill(axis, 2, used, at, empty);
            }
            poke(d, v, base + 648, &x)?;
            poke(d, v, base + 712, &y)?;
            if last < 7 && at < used { Ok(()) } else { put(662, at as u8) }
        }
    }
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    if !matches!(v, Wired | Receiver) {
        return read_slots(d, v);
    }
    let (rates, sensor, dpi, active, timing) = (get(d, v, RATE)?, get(d, v, SENSOR)?, get(d, v, DPI_X)?, get(d, v, ACTIVE)?, get(d, v, TIMING)?);
    // Its receiver stops at 4000.
    let hz: Vec<u16> = HZ[..6].iter().map(|h| h.1).collect();
    let mut s = vec![match HZ.iter().find(|h| h.0 == rates[rate_at(v)]) {
        Some(h) => known(rate(&hz), h.1),
        None => rate(&hz),
    }];
    s.push(known(nth("dpi_stage", STAGES, "Active stage", 7), active[0] as u16 + 1));
    s.extend((0..7).map(|i| known(stage(i, 50, 26000, 50), word(&dpi, 2 * i))));
    for (id, label, b, at, bit, off) in TOGGLES {
        let now = if b == SENSOR { &sensor } else { &timing };
        s.push(with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), (now[at] & bit != 0) != off));
    }
    for (id, label, at) in TIMES {
        s.push(known(unread(id, PERFORMANCE, label, Kind::Choice { options: DEBOUNCE.iter().map(|m| opt(*m, format!("{m} ms"))).collect() }, ""), timing[at]));
    }
    s.push(known(span("sleep", "Power", "Sleep", 1, 60, 1, " min"), timing[2]));
    let (level, charging) = power(d, v)?;
    s.push(battery(level, charging));
    Ok(s)
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    if !matches!(v, Wired | Receiver) {
        return write_slots(d, v, id, i);
    }
    let n = i.n as u8;
    let change = |b: Block, f: &dyn Fn(&mut [u8])| {
        let mut data = get(d, v, b)?;
        f(&mut data);
        put(d, v, b, &data)
    };
    if let Some((_, _, b, at, bit, off)) = TOGGLES.into_iter().find(|t| t.0 == id) {
        return change(b, &|x| x[at] = if (n != 0) != off { x[at] | bit } else { x[at] & !bit });
    }
    if let Some((_, _, at)) = TIMES.into_iter().find(|t| t.0 == id) {
        return change(TIMING, &|x| x[at] = n);
    }
    match id {
        "rate" => change(RATE, &|x| x[rate_at(v)] = HZ.iter().find(|h| h.1 == i.n).map_or(1, |h| h.0)),
        "dpi_stage" => change(ACTIVE, &|x| x[0] = n - 1),
        "sleep" => change(TIMING, &|x| x[2] = n),
        _ => {
            let Some(at) = place(&DPI, id).filter(|at| *at < 7) else { return invalid("unknown setting") };
            let (x, y) = (get(d, v, DPI_X)?, get(d, v, DPI_Y)?);
            // With split axes, the vertical one stays as it was.
            let same = word(&x, 2 * at) == word(&y, 2 * at);
            for (block, mut data) in [(DPI_X, x), (DPI_Y, y)].into_iter().take(1 + same as usize) {
                data[2 * at..2 * at + 2].copy_from_slice(&i.n.to_le_bytes());
                put(d, v, block, &data)?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mice::tests::{Sim, SimMouse}, service::tests::Bench};

    #[derive(Clone)]
    struct Rapoo {
        mem: Vec<u8>,
        last: Vec<u8>,
        drop: usize,
        stale: usize,
        stuck: bool,
    }

    fn answer(m: &mut Rapoo, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 33 && b[0] == 0xba && b[1] == 0xa5 && b[6..8] == [0, 0]);
        if m.drop > 0 {
            m.drop -= 1;
            return vec![m.last.clone(); 52];
        }
        let (len, at) = (b[3] as usize, word(b, 4) as usize);
        let mut r = vec![0xba, 1, 0, 0, 0];
        match b[2] {
            0xa4 => r.extend(&m.mem[at..at + len]),
            0xa5 if !m.stuck => m.mem[at..at + len].copy_from_slice(&b[8..8 + len]),
            0xa5 => {}
            0xaa => r[2..4].copy_from_slice(&[2, 88]),
            c => panic!("command {c:02x}"),
        }
        if m.stale > 0 && b[2] == 0xa4 {
            m.stale -= 1;
        } else {
            m.last = padded(&r, 33);
        }
        vec![vec![0xba, 1], vec![0xba, 2], m.last.clone()].into_iter().map(|r| padded(&r, 33)).collect()
    }

    fn mouse() -> SimMouse<Rapoo> {
        let mut mem = vec![0x5a; 0x900];
        mem[0x880..0x884].copy_from_slice(&[0x84, 7, 1, 9]);
        mem[0x884..0x888].copy_from_slice(&[1, 1, 6, 6]);
        for i in 0..7 {
            for at in [0x888, 0x8c8] {
                mem[at + 2 * i..at + 2 * i + 2].copy_from_slice(&(400 * (i as u16 + 1)).to_le_bytes());
            }
        }
        mem[0x8ca] = 9;
        mem[0x898] = 2;
        mem[0x8c0..0x8c4].copy_from_slice(&[4, 8, 10, 1]);
        Sim::new(Rapoo { mem, last: padded(&[0xba, 1], 33), drop: 0, stale: 0, stuck: false }, answer).mouse(Proto::Rapoo(Variant::Receiver))
    }

    #[test]
    fn vt3() {
        let mut m = mouse();
        for (id, v) in [("rate", json!(2000)), ("dpi_stage", json!(3)), ("dpi_7", json!(2800)), ("motion_sync", json!(true)), ("angle_snap", json!(false)), ("ripple", json!(true)), ("debounce", json!(4)), ("debounce_up", json!(8)), ("sleep", json!(10)), ("battery", json!("88 %, charging"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        let write = |s: Vec<Vec<u8>>| s.into_iter().filter(|b| b[2] == 0xa5).map(|b| b[..12].to_vec()).collect::<Vec<_>>();
        assert_eq!(write(m.set("rate", json!(4000)).unwrap()), [[0xba, 0xa5, 0xa5, 4, 0x80, 8, 0, 0, 0x82, 7, 1, 9]]);
        assert_eq!(write(m.set("ripple", json!(false)).unwrap()), [[0xba, 0xa5, 0xa5, 4, 0xc0, 8, 0, 0, 4, 8, 10, 3]]);
        assert_eq!(write(m.set("dpi_1", json!(26000)).unwrap()).len(), 2);
        assert_eq!(write(m.set("dpi_2", json!(50)).unwrap()).len(), 1);
        m.round(&[]);
        // Bytes with no known meaning stay the same.
        m.sim.edit(|m| assert_eq!((m.mem[0x881], m.mem[0x886], m.mem[0x896], m.mem[0x899], m.mem[0x8a0]), (7, 6, 0x5a, 0x5a, 0x5a)));
    }

    const GEN2: Variant = Gen2 { wired: false };
    /// Memory, which report the answer comes in, the way it expects, and after how many requests it answers to the one before.
    type Slots = (Vec<u8>, u8, u8, usize, Vec<u8>);

    fn slots(m: &mut Slots, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 33 && b[0] == 6 && b[1] == m.2 && b[7] == 0);
        let (len, at) = (b[3] as usize, u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize);
        let mut r = vec![1, 0, 0, 0];
        match b[2] {
            0xa4 => r.extend(&m.0[at..at + len]),
            0xa5 => {
                m.0[at..at + len].copy_from_slice(&b[8..8 + len]);
                r.extend(&b[8..8 + len]);
            }
            0xaa => r[1..3].copy_from_slice(&[3, 88]),
            c => panic!("command {c:02x}"),
        }
        let now = if m.1 == 8 { padded(&[&[8], &r[..]].concat(), 33) } else { padded(&r, 33) };
        let before = std::mem::replace(&mut m.4, now.clone());
        m.3 = m.3.saturating_sub(1);
        vec![padded(&[m.1, 2], 33), if m.3 == 0 { before } else { now }]
    }

    fn other(v: Variant) -> SimMouse<Slots> {
        let mut mem = vec![0; 0x20000];
        mem[0x10c] = 1;
        let mut put = |at: usize, b: &[u8]| mem[0xa00 + at..][..b.len()].copy_from_slice(b);
        put(640, &[0x81, 6, 0, 0, 1, 1]);
        put(704, &[8, 16, 10, 1, 0xfe, 1]);
        put(728, &[1, 1, 0, 0, 1, 1, 2, 3, 3, 4, 5, 9]);
        put(662, &[6, 0, 2]);
        for i in 0..7 {
            put(648 + 2 * i, &(400 * (i as u16 + 1)).to_le_bytes());
            put(712 + 2 * i, &(400 * (i as u16 + 1)).to_le_bytes());
        }
        for (i, b) in [[3, 0, 1, 0], [3, 0, 4, 0], [3, 0, 2, 0], [8, 0, 5, 0], [8, 0, 6, 0], [2, 6, 1, 0], [0, 0, 0x3e, 0], [1, 0, 0, 0], [0, 7, 7, 7], [11, 0, 1, 0], [11, 0, 2, 0], [0xff; 4], [0xff; 4], [5, 0, 3, 0], [0xff; 4]].iter().enumerate() {
            put(4 * i, b);
        }
        for (at, n) in [(740, 1), (744, 3), (745, 4), (748, 0), (752, 5), (753, 6), (756, 7), (760, 8)] {
            put(at, &[n]);
        }
        Sim::new((mem, if v.full() { 8 } else { 6 }, way(v), usize::MAX, vec![]), slots).mouse(Proto::Rapoo(v))
    }

    #[test]
    fn profiles() {
        let mut m = other(GEN2);
        for (id, v) in [("profile", json!(2)), ("rate", json!(8000)), ("mode", json!(5)), ("lod", json!(1)), ("scan", json!(6)), ("sleep", json!(10)), ("debounce_up", json!(16)), ("rotation", json!(-2)), ("angle_snap", json!(true)), ("ripple", json!(false)), ("glass", json!(true)), ("full_power", json!(true)), ("dpi_stage", json!(3)), ("dpi_7", json!(2800)), ("battery", json!("88 %, charging"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        m.round(&["mode"]);
        let mut m = other(GEN2);
        assert_eq!((&m.val(BUTTONS)["6"]["n"], &m.val(BUTTONS)["7"]["n"]), (&json!("00020106"), &json!("0002003e")));
        let write = |s: Vec<Vec<u8>>| s.into_iter().filter(|b| b[2] == 0xa5).map(|b| (b[3], word(&b, 4), b[8..12].to_vec())).collect::<Vec<_>>();
        assert_eq!(write(m.set("mode", json!(3)).unwrap()), [(1, 0xa00 + 738, vec![3, 0, 0, 0])]);
        assert_eq!(write(m.set("ripple", json!(true)).unwrap()), [(1, 0xa00 + 707, vec![3, 0, 0, 0])]);
        assert_eq!(write(m.set(BUTTONS, json!({"3": {"n": "0002010a"}})).unwrap()), [(4, 0xa00 + 8, vec![2, 0x0a, 1, 0])]);
        assert_eq!(write(m.set(BUTTONS, json!({"3": {"n": "0002000a"}})).unwrap()), [(4, 0xa00 + 8, vec![0, 0, 0x0a, 0])]);
        assert!(m.set(BUTTONS, json!({"1": {"n": "07000000"}})).is_err());
        // The new left click goes first.
        let swap = write(m.set(BUTTONS, json!({"1": {"n": "03000200"}, "3": {"n": "03000100"}})).unwrap());
        assert_eq!(swap.iter().map(|w| w.1).collect::<Vec<_>>(), [0xa00 + 8, 0xa00]);
        m.set(BUTTONS, json!({"1": {"n": "03000100"}})).unwrap();
        // With four stages in use, changing one of them leaves four; the seventh brings in the ones before.
        m.sim.edit(|m| {
            m.0[0xa00 + 662] = 3;
            m.0[0xa00 + 656..][..6].fill(0xff);
        });
        m.set("dpi_2", json!(900)).unwrap();
        m.sim.edit(|m| assert_eq!(m.0[0xa00 + 662], 3));
        m.set("dpi_7", json!(3000)).unwrap();
        m.sim.edit(|m| assert_eq!((m.0[0xa00 + 662], word(&m.0, 0xa00 + 656), word(&m.0, 0xa00 + 658), word(&m.0, 0xa00 + 660)), (6, 1600, 1600, 3000)));
        m.set("rate", json!(500)).unwrap();
        // Not one of the modes at 500 Hz.
        assert!(m.set("mode", json!(5)).is_err() && m.val("mode") == 2);
        m.set("profile", json!(1)).unwrap();
        assert_eq!((m.val("profile"), m.val("dpi_1"), m.val("rate")), (json!(1), Value::Null, Value::Null));
        m.set("dpi_1", json!(800)).unwrap();
        m.sim.edit(|m| assert_eq!((m.0[0x600 + 662], m.0[0x600 + 712..][..2].to_vec()), (0, 800u16.to_le_bytes().to_vec())));
    }

    #[test]
    fn answers_to_the_request_before() {
        for late in 1..24 {
            for (id, n) in [("dpi_2", 900), ("glass", 0)] {
                let m = other(GEN2);
                let mut want = vec![];
                m.sim.edit(|m| {
                    m.3 = late;
                    m.4 = padded(&[8, 1], 33);
                    want = m.0.clone();
                });
                let _ = write(&m.sim.dev(), GEN2, id, &Input { n, ..Default::default() });
                m.sim.edit(|m| {
                    // Each axis is stored on its own, but nothing else changes.
                    for at in [0xa00 + 650, 0xa00 + 651, 0xa00 + 714, 0xa00 + 715, 0xa00 + 709] {
                        want[at] = m.0[at];
                    }
                    assert!(m.0 == want, "{id} {late}");
                });
            }
        }
    }

    /// Steps, heights and way of a VT2 MAX by cable.
    #[test]
    fn fine_sensor_by_cable() {
        let mut m = other(Vt { wired: true, fine: true });
        assert_eq!(m.val("lod"), 1);
        assert!(!m.has("angle_snap") && !m.has("ripple") && m.has("glass"));
        assert!(m.all().iter().any(|s| s.id == "lod" && matches!(&s.kind, Kind::Choice { options } if options[0].label == "0.7 mm" && options[10].label == "1.7 mm")));
        m.round(&["mode"]);
        m.set("dpi_1", json!(45000)).unwrap();
        assert_eq!(m.val("dpi_1"), 45000);
        assert!(m.set("dpi_1", json!(45050)).is_err());
        assert_eq!((m.fit("dpi_1", 1610), m.fit("dpi_1", 12330)), (1610, 12350));
    }

    #[test]
    fn macros() {
        let mut m = other(GEN2);
        // What open-ahub works out by hand.
        let list = json!([{"id": 2, "name": "Go", "events": [{"t": "wait", "ms": 10}, {"t": "down", "key": 0x2c}, {"t": "up", "key": 0x2c}]}]);
        m.set("macros", list.clone()).unwrap();
        m.sim.edit(|m| assert_eq!((&m.0[0x11000..0x1100b], &m.0[0xfd10..0xfd13]), (&[10, 0, 1, 0, 0x15, 0, 0x2c, 0, 0, 0x2c, 0][..], &b"Go\0"[..])));
        assert_eq!(m.val("macros"), list);
        let events: Vec<Value> = (0..40).flat_map(|_| [json!({"t": "press", "button": 5}), json!({"t": "wait", "ms": 8000}), json!({"t": "release", "button": 5}), json!({"t": "wheel", "up": false})]).collect();
        let long = json!([list[0], {"id": 12, "name": "Wheel", "events": events}]);
        m.set("macros", long.clone()).unwrap();
        assert_eq!(m.val("macros"), long);
        m.set(BUTTONS, json!({"4": {"n": "05000b00"}})).unwrap();
        m.sim.edit(|m| assert_eq!(m.0[0xa00 + 12..0xa00 + 16], [5, 0, 11, 0]));
        // Not while a button uses it, in this profile or in another.
        m.set("profile", json!(5)).unwrap();
        assert!(m.set("macros", json!([])).is_err() && m.val("macros") == long);
        m.set("profile", json!(2)).unwrap();
        m.set(BUTTONS, json!({"4": {"n": "08000500"}})).unwrap();
        m.set("macros", json!([])).unwrap();
        assert_eq!(m.val("macros"), json!([]));
        for e in [json!([{"t": "down", "key": 4}, {"t": "up", "key": 4}, {"t": "wait", "ms": 5}]), json!([{"t": "wait", "ms": 40000}, {"t": "down", "key": 4}, {"t": "up", "key": 4}])] {
            assert!(m.set("macros", json!([{"id": 1, "name": "x", "events": e}])).is_err());
        }
        // One that moves the pointer or repeats is neither shown nor replaced.
        m.sim.edit(|m| m.0[0x10000..0x1000a].copy_from_slice(&[10, 0, 1, 0, 0x3c, 0, 247, 0xe0, 0xd4, 0x96]));
        assert!(m.all().iter().any(|s| matches!(&s.kind, Kind::Macros { taken, .. } if taken[..] == [1])));
        assert!(m.set("macros", json!([{"id": 1, "name": "x", "events": [{"t": "down", "key": 4}, {"t": "up", "key": 4}]}])).is_err());
    }

    #[test]
    fn macros_from_others_and_waits_in_a_row() {
        let mut m = other(GEN2);
        // One that leaves a key pressed.
        m.sim.edit(|m| m.0[0x10000..0x10007].copy_from_slice(&[7, 0, 1, 0, 1, 0, 4]));
        assert_eq!(m.val("macros"), json!([]));
        assert!(m.all().iter().any(|s| matches!(&s.kind, Kind::Macros { taken, .. } if taken[..] == [1])));
        let b = Bench::new("rapoo_macros");
        let of = |waits: &[u32]| {
            let mut events = vec![json!({"t": "down", "key": 4})];
            events.extend(waits.iter().map(|ms| json!({"t": "wait", "ms": ms})));
            events.push(json!({"t": "up", "key": 4}));
            json!([{"id": 2, "name": "Go", "events": events}])
        };
        b.set(m.driver(), "macros", of(&[10, 20, 5])).unwrap();
        assert_eq!(m.val("macros"), of(&[35]));
        assert!(b.set(m.driver(), "macros", of(&[u32::MAX, 1])).is_err());
        b.reset(m.driver()).unwrap();
        assert_eq!(m.val("macros"), json!([]));
    }

    #[test]
    fn vt2_rt() {
        let mut m = other(Vt2Rt);
        for (id, v) in [("click_left_point", json!(3)), ("click_left_rapid", json!(4)), ("click_right_rapid", json!(0)), ("click_right_haptic", json!(8))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert!(!m.has("dpi_1") && !m.has(BUTTONS) && !m.has("profile"));
        m.round(&["mode"]);
        m.set("click_left_rapid", json!(4)).unwrap();
        m.set("click_left_rapid", json!(0)).unwrap();
        m.sim.edit(|m| assert_eq!((m.0[0xa00 + 740], m.0[0xa00 + 745]), (0, 4)));
        let mut m = other(Vt3s);
        assert!(!m.has("click_left_point") && m.val("mode") == 5);
        m.round(&["mode"]);
        m.sim.edit(|m| m.0[0x10c] = 8);
        assert!(read(&m.sim.dev(), Vt3s).is_err());
    }

    #[test]
    fn doubtful_data() {
        let v = Variant::Receiver;
        let mut m = mouse();
        m.sim.edit(|m| (m.drop, m.stale) = (2, 2));
        assert_eq!(m.val("rate"), 2000);
        m.sim.edit(|m| m.stuck = true);
        assert!(m.set("sleep", json!(20)).is_err());
        for f in [|m: &mut Rapoo| m.drop = 9, |m: &mut Rapoo| m.stale = 9] {
            let m = mouse();
            m.sim.edit(f);
            assert!(read(&m.sim.dev(), v).is_err());
        }
    }
}
