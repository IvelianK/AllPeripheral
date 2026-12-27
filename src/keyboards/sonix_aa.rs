// SPDX-FileCopyrightText: 2026 The Keymotion contributors
// SPDX-FileCopyrightText: 2026 chudoyoodo (ajazz-ak820-max-he)
// SPDX-FileCopyrightText: 2026 IO Type 68 for Linux contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! Keyboards with the newer SONiX firmware: keys, actuation, Rapid Trigger, dead zones and macros, besides the lights of
//! `sonix04`. Protocol per Keymotion and ajazz-ak820-max-he (MIT) and io-type68-linux (GPL-3.0).
//!
//! The firmware checks no address: a write past a table would erase its own code. Only whole tables that fit in one
//! flash page are written, from their start.

use super::{drunkdeer::changes, *};
use crate::macros::{self, Event, Macro};
use serde_json::Map;
use std::collections::BTreeMap;

/// A table: how it is read and written, and its size.
struct Table(u8, u8, usize);
const INFO: Table = Table(0x10, 0, 48);
const OPTIONS: Table = Table(0x11, 0x21, 56);
const LAYERS: [(&str, Table); 2] = [("n", Table(0x12, 0x22, 512)), ("f", Table(0x16, 0x26, 512))];
const SWITCHES: Table = Table(0x17, 0x27, 1024);

/// Macros: a table of addresses and the steps of each. Their size changes by model, up to one page.
const MACROS: (u8, u8) = (0x15, 0x25);
const MACRO_TABLE: usize = 400;
/// What the original uses on keyboards that do not vouch for the size they report.
const MACRO_AREA: usize = 912;
const PAGE: usize = 1024;
const MAX_MACROS: u8 = 99;
/// Shortest wait between two steps, in milliseconds.
const SHORTEST: u32 = 5;
const MACRO_LIST: &str = "aa_macros";
/// The wheel: only the settings the maker has for this model let it be changed.
const KNOB: (u16, [(u8, &str, usize); 3]) = (0x8803, [(201, "Knob, left", 14), (202, "Knob, press", 15), (203, "Knob, right", 13)]);

const KEYMAP: &str = "aa_keymap";
const TRAVEL: &str = "aa_travel";
const RATE: &str = "aa_rate";
/// With their byte in the options.
const DEAD_ZONES: [(&str, &str, usize); 2] = [("aa_dead_top", "Dead zone at the top", 8), ("aa_dead_bottom", "Dead zone at the bottom", 9)];
/// Turns both on, on the keyboards whose source knows it.
const DEAD_ON: usize = 11;
const RATE_AT: usize = 5;
const RATES: [(u8, &str); 3] = [(3, "1000 Hz"), (5, "4000 Hz"), (6, "8000 Hz")];

struct Magnetic {
    /// Deepest actuation and range of Rapid Trigger, in millimeters.
    max: f64,
    rapid: (f64, f64),
    dead: f64,
    dead_switch: bool,
    /// Rapid Trigger has its own bit. If not, it is off with both distances at zero.
    flag: bool,
    rate: bool,
}

pub struct Board {
    pid: u16,
    keymap: bool,
    macros: bool,
    magnetic: Option<Magnetic>,
}

const BOARDS: [Board; 5] = [
    Board { pid: 0x8039, keymap: true, macros: true, magnetic: None },
    Board { pid: 0x8802, keymap: true, macros: true, magnetic: None },
    Board { pid: 0x8803, keymap: true, macros: true, magnetic: None },
    Board { pid: 0x80b1, keymap: true, macros: false, magnetic: Some(Magnetic { max: 4.0, rapid: (0.02, 2.0), dead: 1.0, dead_switch: true, flag: false, rate: true }) },
    Board { pid: 0x0256, keymap: false, macros: false, magnetic: Some(Magnetic { max: 3.2, rapid: (0.1, 3.2), dead: 0.5, dead_switch: false, flag: true, rate: false }) },
];

pub fn board(m: &Model) -> Option<&'static Board> {
    BOARDS.iter().find(|b| (0x0c45, b.pid) == (m.vid, m.pid))
}

#[cfg(test)]
pub fn functions(m: &Model) -> &'static [&'static str] {
    match board(m) {
        Some(Board { keymap: true, magnetic: Some(_), .. }) => &["keymap", "travel", "rapid"],
        Some(Board { magnetic: Some(_), .. }) => &["travel", "rapid"],
        Some(_) => &["keymap", "macros"],
        None => &[],
    }
}

/// Page of an entry that presses a key: modifiers and key follow.
const COMBO: &str = "0200";
/// The function the key left the factory with.
const DEFAULT: [u8; 4] = [0; 4];

fn actions(macros: &[Macro]) -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, e: [u8; 4]| out.push(Action { group, label, value: text(&e) });
    add("Special", "Default".into(), DEFAULT);
    for u in crate::usages::all() {
        add(u.group, u.label, [2, 0, u.key, 0]);
    }
    for (u, l) in [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop")] {
        add("Media", l.into(), [3, u, 0, 0]);
    }
    for (b, l) in [(1, "Left click"), (2, "Right click"), (4, "Middle click"), (8, "Back"), (16, "Forward")] {
        add("Mouse", l.into(), [1, 1, b, 0]);
    }
    for (n, l) in [(1, "Scroll up"), (0xff, "Scroll down")] {
        add("Mouse", l.into(), [1, 3, n, 0]);
    }
    for m in macros {
        for (mode, label) in [(0, m.name.clone()), (2, format!("{} (repeat until pressed again)", m.name))] {
            add("Macros", label, [6, m.id - 1, mode, 0]);
        }
    }
    out
}

fn text(e: &[u8]) -> String {
    match e {
        [2, mods, key, 0] => format!("{COMBO}{mods:02x}{key:02x}"),
        [2, rest @ ..] => format!("ff{}", rest.iter().map(|b| format!("{b:02x}")).collect::<String>()),
        _ => e.iter().map(|b| format!("{b:02x}")).collect(),
    }
}

/// `None` if it is not something this app writes.
fn parse(s: &str) -> Option<[u8; 4]> {
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let e = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    match e {
        DEFAULT => Some(e),
        [2, 0, mods, key] if matches!(key, 4..=0xa4) || mods == 0 && matches!(key, 0xe0..=0xe7) => Some([2, mods, key, 0]),
        [1, 1, 1 | 2 | 4 | 8 | 16, 0] | [1, 3, 1 | 0xff, 0] => Some(e),
        [6, 0..100, 0 | 2, 0] | [6, 0..100, 1, 1..=255] => Some(e),
        [3, low, high @ 0..=3, 0] if (low, high) != (0, 0) => Some(e),
        _ => None,
    }
}

/// Steps of a macro as the keyboard keeps them: wait after the step, key or button, and what it does.
fn decode(steps: &[u8]) -> Option<Vec<Event>> {
    let mut out = vec![];
    for e in steps.chunks(4) {
        let button = || e[2].is_power_of_two().then(|| e[2].trailing_zeros() as u8 + 1).filter(|b| *b <= 5);
        out.push(match e[3] {
            0xb0 => Event::Down { key: e[2] },
            0x30 => Event::Up { key: e[2] },
            0x90 => Event::Press { button: button()? },
            0x10 => Event::Release { button: button()? },
            _ => return None,
        });
        let ms = u16::from_le_bytes([e[0], e[1]]);
        if ms > 0 {
            out.push(Event::Wait { ms: ms.into() });
        }
    }
    macros::check(&out).is_ok().then_some(out)
}

fn encode(events: &[Event]) -> Result<Vec<u8>> {
    let mut steps: Vec<(u32, u8, u8)> = vec![];
    for e in events {
        match *e {
            Event::Down { key } => steps.push((0, key, 0xb0)),
            Event::Up { key } => steps.push((0, key, 0x30)),
            Event::Press { button } => steps.push((0, 1 << (button - 1), 0x90)),
            Event::Release { button } => steps.push((0, 1 << (button - 1), 0x10)),
            Event::Wheel { .. } => return invalid("this keyboard does not support the wheel in macros"),
            Event::Wait { ms } => match steps.last_mut() {
                Some(s) if s.0 + ms <= u16::MAX as u32 => s.0 += ms,
                Some(_) => return invalid("this keyboard allows waits of 65 seconds at most"),
                None => return invalid("on this keyboard a macro cannot start with a wait"),
            },
        }
    }
    let last = steps.len() - 1;
    Ok(steps.iter().enumerate().flat_map(|(i, (ms, code, what))| {
        let [low, high] = (if i < last { *ms.max(&SHORTEST) } else { *ms } as u16).to_le_bytes();
        [low, high, *code, *what]
    }).collect())
}

/// Steps of each macro. `None` if any is out of the memory this app reads.
fn split(raw: &[u8]) -> Option<Vec<Vec<u8>>> {
    raw[..MACRO_TABLE].chunks(4).map(|p| {
        let at = u32::from_le_bytes([p[0], p[1], p[2], p[3]]) as usize;
        if at == 0 || at == u32::MAX as usize {
            return Some(vec![]);
        }
        let head = raw.get(at..at.checked_add(4)?).filter(|_| at >= MACRO_TABLE)?;
        match u16::from_le_bytes([head[0], head[1]]) {
            // Erased: a write that was cut.
            u16::MAX => Some(vec![]),
            n => Some(raw.get(at + 4..at + 4 + 4 * (n as usize / 2))?.to_vec()),
        }
    }).collect()
}

fn join(all: &[Vec<u8>], size: usize) -> Result<Vec<u8>> {
    let mut out = vec![0; MACRO_TABLE];
    for (slot, steps) in all.iter().enumerate().filter(|s| !s.1.is_empty()) {
        let at = out.len() as u32;
        out[4 * slot..][..4].copy_from_slice(&at.to_le_bytes());
        out.extend((steps.len() as u32 / 2).to_le_bytes());
        out.extend(steps);
    }
    if out.len() > size {
        return invalid("it does not fit in the keyboard memory");
    }
    out.resize(size, 0);
    Ok(out)
}

pub struct SonixAa<P: Port> {
    pub lights: Lights<P>,
    board: &'static Board,
    keys: Vec<(Key, usize)>,
    /// Rapid Trigger distances of the keys that have it off, which the keyboard does not keep.
    resting: BTreeMap<usize, [f64; 2]>,
    /// Names of the macros, which the keyboard does not keep, with their steps.
    names: BTreeMap<u8, (String, Vec<u8>)>,
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    MODELS.iter().filter_map(|m| Some((m.name.into(), SonixAa::new(Lights::new(m, (), 0), board(m)?).keys.into_iter().map(|k| k.0).collect()))).collect()
}

impl<P: Port> SonixAa<P> {
    pub fn answers(&self) -> bool {
        self.scales().is_ok()
    }

    pub fn new(lights: Lights<P>, board: &'static Board) -> Self {
        let place = |k: &Key| lights.proto.leds().iter().find(|(u, _)| usages(k.id).contains(u)).map(|l| l.1 as usize);
        let mut keys: Vec<_> = lights.model.keys().into_iter().filter_map(|k| Some((place(&k)?, k))).map(|(at, k)| (k, at)).collect();
        if board.pid == KNOB.0 {
            keys.extend(KNOB.1.map(|(id, label, slot)| (Key::control(id, label, Form::Dial), slot)));
        }
        SonixAa { lights, board, keys: keys::arranged(keys, None), resting: BTreeMap::new(), names: BTreeMap::new() }
    }

    fn transfer(&self, op: u8, size: usize, data: Option<&[u8]>) -> Result<Vec<u8>> {
        let io = &self.lights.io;
        let mut out = vec![];
        for at in (0..size).step_by(56) {
            let len = (size - at).min(56);
            let [low, high] = (at as u16).to_le_bytes();
            let head = [0xaa, op, len as u8, low, high, 0, (at + len == size) as u8];
            drain(io)?;
            io.write(&packet(65, &[(1, &head), (9, data.map_or(&[], |d| &d[at..at + len]))]))?;
            // Other notices can come before the reply.
            let reply = (0..4).find_map(|_| {
                let mut b = [0; 65];
                match io.read(&mut b, 700) {
                    Ok(n) if n < 8 + len || b[..2] != [0x55, op] || b[3..5] != [low, high] => None,
                    r => Some(r.map(|_| b)),
                }
            });
            out.extend_from_slice(&reply.ok_or(Error::Offline)??[8..8 + len]);
        }
        Ok(out)
    }

    fn load(&self, t: &Table) -> Result<Vec<u8>> {
        self.transfer(t.0, t.2, None)
    }

    /// Just switched on, the keyboard answers but does not save. A write cut halfway leaves the table half empty: it is
    /// sent again.
    fn save(&self, t: &Table, data: &[u8], same: impl Fn(&[u8]) -> bool) -> Result<()> {
        let mut last = Ok(());
        for wait in [0, 3000] {
            self.lights.io.pause(wait);
            last = self.transfer(t.1, t.2, Some(data)).and_then(|_| self.load(t)).and_then(|now| if same(&now) { Ok(()) } else { Err(Error::Rejected("the keyboard did not confirm the change".into())) });
            if last.is_ok() {
                break;
            }
        }
        last
    }

    /// Macro memory, all in the first page. `None` if the keyboard uses another format or waits for an update.
    fn macro_table(&self) -> Result<Option<Table>> {
        let i = self.load(&INFO)?;
        let told = u16::from_le_bytes([i[2], i[3]]) as usize;
        let size = match (&i[6..10], i[1]) {
            // Firmware 769 of the AK980 PRO, whose code shows three pages.
            ([0x39, 0x80, 1, 3], _) => told.clamp(MACRO_AREA, PAGE),
            (_, 1) => told.clamp(MACRO_TABLE, PAGE),
            _ => MACRO_AREA,
        };
        Ok((self.board.macros && (i[30], i[32]) == (0, 0)).then_some(Table(MACROS.0, MACROS.1, size)))
    }

    fn known(&self, all: &[Vec<u8>]) -> Vec<Option<Macro>> {
        (1..).zip(all).map(|(id, steps)| {
            let name = self.names.get(&id).filter(|n| n.1 == *steps).map_or_else(|| format!("Macro {id}"), |n| n.0.clone());
            Some(Macro { id, name, repeat: Default::default(), events: decode(steps)? })
        }).collect()
    }

    /// The macros this app can show and the numbers of the rest. `None` without the macro memory or if it does not read.
    fn macros(&self) -> Result<Option<(Vec<Macro>, Vec<u8>)>> {
        let Some(t) = self.macro_table()? else { return Ok(None) };
        let Some(all) = split(&self.load(&t)?) else { return Ok(None) };
        let known = self.known(&all);
        let taken = (1..).zip(&all).zip(&known).filter(|((_, s), k)| !s.is_empty() && k.is_none()).map(|((id, _), _)| id).collect();
        Ok(Some((known.into_iter().flatten().collect(), taken)))
    }

    fn put_macros(&mut self, v: &Value) -> Result<()> {
        let want = macros::parse(v, MAX_MACROS, false)?;
        let Some(t) = self.macro_table()? else { return invalid("unknown setting") };
        let Some(old) = split(&self.load(&t)?) else { return Err(Error::Rejected("unknown response".into())) };
        let known = self.known(&old);
        let mut new = old.clone();
        let mut gone = vec![];
        for ((id, raw), k) in (1..).zip(&mut new).zip(&known) {
            match (want.iter().find(|m| m.id == id), k) {
                (Some(_), None) if !raw.is_empty() => return Err(Error::Invalid(format!("macro {id} was made with another program and cannot be read"))),
                (Some(m), k) if k.as_ref().is_none_or(|k| k.events != m.events) => *raw = encode(&m.events)?,
                (None, Some(k)) => {
                    raw.clear();
                    gone.push(k);
                }
                _ => {}
            }
        }
        if !gone.is_empty() {
            for (_, table) in &LAYERS {
                let keys = self.load(table)?;
                if let Some(m) = gone.iter().find(|m| keys.chunks(4).any(|e| e[0] == 6 && e[1] == m.id - 1)) {
                    return Err(Error::Invalid(format!("\"{}\" is assigned to a key; change it before deleting the macro", m.name)));
                }
            }
        }
        if new != old {
            let data = join(&new, t.2)?;
            self.save(&t, &data, |now| now == data)?;
        }
        self.names = want.into_iter().map(|m| (m.id, (m.name, new[m.id as usize - 1].clone()))).collect();
        Ok(())
    }

    /// Counts per millimeter of the actuation and of Rapid Trigger.
    fn scales(&self) -> Result<(f64, f64)> {
        match self.load(&INFO)?[29] {
            0 => Ok((100.0, 100.0)),
            1 => Ok((100.0, 1000.0)),
            2 => Ok((1000.0, 1000.0)),
            _ => Err(Error::Rejected("unknown firmware version".into())),
        }
    }

    /// Keys whose switch has values within its travel: the others belong to advanced functions or were never set.
    fn sensors(&self, m: &Magnetic, raw: &[u8], scale: f64) -> Vec<(Key, usize)> {
        let fits = |at: usize| (0.05..=m.max + 0.5).contains(&(depth(raw, 8 * at + 2) / scale)) && raw[8 * at] != 0xff && (m.flag || raw[8 * at] != 0);
        self.keys.iter().filter(|k| fits(k.1)).cloned().collect()
    }

    fn read_magnetic(&self, m: &Magnetic, out: &mut Vec<Setting>) -> Result<()> {
        let s = |id, group, label: &str, kind, value| Setting { id, group, label: label.into(), kind, value, help: "" };
        let (act, rapid) = self.scales()?;
        let raw = self.load(&SWITCHES)?;
        let mm = |at: usize, scale: f64| (depth(&raw, at) / scale * 1000.0).round() / 1000.0;
        let sensors = self.sensors(m, &raw, act);
        let value: Map<_, _> = sensors.iter().map(|(k, slot)| {
            let at = 8 * slot;
            let mut points = [mm(at + 4, rapid), mm(at + 6, rapid)];
            let on = if m.flag { raw[at + 1] & 1 == 1 } else { points != [0.0; 2] };
            if points == [0.0; 2] {
                points = self.resting.get(slot).copied().unwrap_or(RESTING);
            }
            (k.id.to_string(), json!({ "act": mm(at + 2, act), "rt": on, "down": points[0], "up": points[1] }))
        }).collect();
        if !sensors.is_empty() {
            out.push(s(TRAVEL, "Keys", "Actuation and Rapid Trigger", Kind::KeyTravel { keys: sensors.into_iter().map(|k| k.0).collect(), max: m.max }, value.into()));
        }
        let options = self.load(&OPTIONS)?;
        let off = m.dead_switch && options[DEAD_ON] == 0;
        for (id, label, at) in DEAD_ZONES {
            out.push(s(id, "Keys", label, Kind::Range { min: 0.0, max: m.dead, step: 0.01, unit: "mm" }, json!(if off { 0.0 } else { options[at] as f64 / 100.0 })));
        }
        if m.rate && RATES.iter().any(|r| r.0 == options[RATE_AT]) {
            out.push(s(RATE, "Performance", "Polling rate", Kind::Choice { options: RATES.iter().map(|(n, l)| opt(*n, *l)).collect() }, json!(options[RATE_AT])));
        }
        Ok(())
    }

    fn put_travel(&mut self, m: &Magnetic, v: &Value) -> Result<()> {
        let (act, rapid) = self.scales()?;
        let old = self.load(&SWITCHES)?;
        let mut new = old.clone();
        let mut resting = self.resting.clone();
        for (slot, fields) in changes(&self.sensors(m, &old, act), v)? {
            let r = &mut new[8 * slot..][..8];
            let mut points = [depth(r, 4) / rapid, depth(r, 6) / rapid];
            let mut on = if m.flag { r[1] & 1 == 1 } else { points != [0.0; 2] };
            if points == [0.0; 2] {
                points = resting.get(&slot).copied().unwrap_or(RESTING);
            }
            for (f, v) in fields {
                match f.as_str() {
                    "act" => put_depth(r, 2, number(v, 0.1, m.max)? * act),
                    "down" => points[0] = number(v, m.rapid.0, m.rapid.1)?,
                    "up" => points[1] = number(v, m.rapid.0, m.rapid.1)?,
                    "rt" => on = v.as_bool().ok_or(Error::Invalid("rt must be true or false".into()))?,
                    _ => return invalid("unknown field"),
                }
            }
            resting.insert(slot, points);
            if m.flag {
                r[1] = r[1] & !1 | on as u8;
            } else if !on {
                r[1] = 0;
                points = [0.0; 2];
            }
            put_depth(r, 4, points[0] * rapid);
            put_depth(r, 6, points[1] * rapid);
        }
        if new != old {
            self.save(&SWITCHES, &new, |now| now == new)?;
        }
        self.resting = resting;
        Ok(())
    }

    fn put_options(&self, edit: impl FnOnce(&mut [u8])) -> Result<()> {
        let old = self.load(&OPTIONS)?;
        let mut new = old.clone();
        edit(&mut new);
        if new == old { Ok(()) } else { self.save(&OPTIONS, &new, |now| now == new) }
    }

    fn read_keys(&self, macros: &[Macro]) -> Result<Setting> {
        let mut value: Map<String, Value> = self.keys.iter().map(|k| (k.0.id.to_string(), json!({}))).collect();
        for (name, table) in &LAYERS {
            let raw = entries(self.load(table)?)?;
            for (k, slot) in &self.keys {
                value[&k.id.to_string()][*name] = json!(text(&raw[4 * slot..][..4]));
            }
        }
        let kind = Kind::KeyMap { keys: self.keys.iter().map(|k| k.0.clone()).collect(), actions: actions(macros), layers: vec!["Normal", "With Fn"], combo: COMBO };
        Ok(Setting { id: KEYMAP, group: "Keys", label: "Key assignments".into(), kind, value: value.into(), help: "" })
    }

    fn put_keys(&self, v: &Value) -> Result<()> {
        let wanted = changes(&self.keys, v)?;
        if wanted.iter().any(|(_, f)| f.keys().any(|n| LAYERS.iter().all(|l| l.0 != n))) {
            return invalid("unknown layer");
        }
        let mut out = vec![];
        for (name, table) in &LAYERS {
            let old = entries(self.load(table)?)?;
            let mut new = old.clone();
            for (slot, v) in wanted.iter().filter_map(|(slot, f)| Some((*slot, f.get(*name)?))) {
                let e = &mut new[4 * slot..][..4];
                if *v == text(e) {
                    continue;
                }
                let Some(want) = v.as_str().and_then(parse) else { return invalid("unknown function") };
                if parse(&text(e)).is_none() {
                    return invalid("that key has a function from another program that could not be restored");
                }
                if want[0] == 6 && !self.macros()?.is_some_and(|m| m.0.iter().any(|m| m.id - 1 == want[1])) {
                    return invalid("unknown function");
                }
                e.copy_from_slice(&want);
            }
            if new != old {
                out.push((table, new));
            }
        }
        for (table, new) in out {
            // The keyboard answers with the function itself where the default one was asked for.
            self.save(table, &new, |now| now.chunks(4).zip(new.chunks(4)).all(|(a, b)| a == b || b == DEFAULT))?;
        }
        Ok(())
    }
}

/// What the source starts with, in millimeters.
const RESTING: [f64; 2] = [0.3, 0.2];

fn depth(raw: &[u8], at: usize) -> f64 {
    u16::from_le_bytes([raw[at], raw[at + 1]]) as f64
}

fn put_depth(raw: &mut [u8], at: usize, counts: f64) {
    raw[at..at + 2].copy_from_slice(&(counts.round() as u16).to_le_bytes());
}

/// The kinds of function the sources know. With any other, the table is not what is expected.
fn entries(raw: Vec<u8>) -> Result<Vec<u8>> {
    if raw.chunks(4).all(|e| matches!(e[0], 0..=0x10 | 0x80..)) { Ok(raw) } else { Err(Error::Rejected("unknown response".into())) }
}

impl<P: Port> Driver for SonixAa<P> {
    fn id(&self) -> String {
        self.lights.id()
    }
    fn name(&self) -> String {
        self.lights.name()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = vec![];
        let macros = if self.board.macros { self.macros()? } else { None };
        if self.board.keymap {
            out.push(self.read_keys(macros.as_ref().map_or(&[], |m| &m.0))?);
        }
        if let Some((list, taken)) = macros {
            let kind = Kind::Macros { keys: crate::usages::all(), max: MAX_MACROS, repeat: false, taken };
            out.push(Setting { id: MACRO_LIST, group: "Macros", label: "Keyboard macros".into(), kind, value: json!(list), help: MACRO_HELP });
        }
        if let Some(m) = &self.board.magnetic {
            self.read_magnetic(m, &mut out)?;
        }
        out.extend(self.lights.read()?);
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match (id, &self.board.magnetic) {
            (KEYMAP, _) if self.board.keymap => self.put_keys(v),
            (MACRO_LIST, _) if self.board.macros => self.put_macros(v),
            (TRAVEL, Some(m)) => self.put_travel(m, v),
            (RATE, Some(m)) if m.rate => match RATES.iter().find(|r| *v == r.0) {
                Some(r) => self.put_options(|o| o[RATE_AT] = r.0),
                None => invalid("unknown polling rate"),
            },
            (id, Some(m)) if DEAD_ZONES.iter().any(|z| z.0 == id) => {
                let n = (number(v, 0.0, m.dead)? * 100.0).round() as u8;
                self.put_options(|o| {
                    if m.dead_switch && o[DEAD_ON] == 0 {
                        DEAD_ZONES.iter().for_each(|z| o[z.2] = 0);
                        o[DEAD_ON] = (n > 0) as u8;
                    }
                    DEAD_ZONES.iter().filter(|z| z.0 == id).for_each(|z| o[z.2] = n);
                })
            }
            _ => self.lights.write(id, v),
        }
    }

    fn stored(&self, id: &str) -> bool {
        id == MACRO_LIST
    }
    /// With the shortest wait between steps.
    fn fit(&self, id: &str, v: &Value) -> Value {
        let Some(mut all) = (id == MACRO_LIST).then(|| macros::parse(v, MAX_MACROS, false).ok()).flatten() else { return v.clone() };
        for m in &mut all {
            if let Some(events) = encode(&m.events).ok().and_then(|raw| decode(&raw)) {
                m.events = events;
            }
        }
        json!(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap, rc::Rc};

    #[derive(Default)]
    struct State {
        tables: HashMap<u8, Vec<u8>>,
        replies: std::collections::VecDeque<Vec<u8>>,
        writes: Vec<u8>,
        /// Writes answered and not saved.
        deaf: usize,
        mute: bool,
        /// What a zero turns into.
        factory: Option<[u8; 4]>,
        waited: u64,
    }
    #[derive(Clone)]
    struct Fake(Rc<RefCell<State>>);

    impl Port for Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0], d[1], d[6], d[8]), (65, 0, 0xaa, 0, 0));
            let (op, len, at) = (d[2], d[3] as usize, u16::from_le_bytes([d[4], d[5]]) as usize);
            let saved = op & 0x20 != 0;
            let table = s.tables.get_mut(&(op & !0x30 | 0x10)).unwrap();
            assert!(at + len <= table.len() && at % 56 == 0 && d[7] == (at + len == table.len()) as u8);
            if s.mute {
                return Ok(());
            }
            s.replies.extend([vec![0x55, 0xfa, 1, 0, 0], [&[0x55, op, 56, 0xff, 0xff, 0, 0, 0][..], &[9; 56]].concat()]);
            let data = if saved {
                if at == 0 {
                    s.writes.push(op);
                    s.deaf = s.deaf.saturating_sub(1);
                }
                if s.deaf == 0 {
                    if at == 0 {
                        table.fill(0xff);
                    }
                    table[at..at + len].copy_from_slice(&d[9..9 + len]);
                    if let (Some(f), 0x22 | 0x26) = (s.factory, op) {
                        table[at..at + len].chunks_mut(4).filter(|e| **e == [0; 4]).for_each(|e| e.copy_from_slice(&f));
                    }
                }
                vec![0; 56]
            } else {
                [&table[at..at + len], &vec![0; 56 - len]].concat()
            };
            s.replies.push_back([&[0x55, op, len as u8, d[4], d[5], 0, d[7], 0][..], &data].concat());
            Ok(())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            let r = self.0.borrow_mut().replies.pop_front().unwrap_or_default();
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, ms: u64) {
            self.0.borrow_mut().waited += ms;
        }
    }

    fn device(pid: u16) -> (SonixAa<Fake>, Fake) {
        let mut info = vec![0; 48];
        info[29] = 1;
        let mut options = vec![0x11; 56];
        (options[5], options[8], options[9]) = (6, 30, 20);
        let keys: Vec<u8> = (0..128).flat_map(|_| [2, 0, 4, 0]).collect();
        let switches: Vec<u8> = (0..128).flat_map(|_| [3, 0, 150, 0, 0, 0, 0, 0]).collect();
        let tables = HashMap::from([(0x10, info), (0x11, options), (0x12, keys.clone()), (0x16, keys), (0x17, switches), (0x13, vec![0; 16]), (0x14, vec![0; 512]), (0x15, vec![0; MACRO_AREA])]);
        let f = Fake(Rc::new(RefCell::new(State { tables, ..Default::default() })));
        let m = MODELS.iter().find(|m| (m.vid, m.pid) == (0x0c45, pid)).unwrap();
        (SonixAa::new(Lights::new(m, f.clone(), 0), board(m).unwrap()), f)
    }

    fn value(k: &mut SonixAa<Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn functions_of_the_keys() {
        let (mut k, f) = device(0x8039);
        assert_eq!(value(&mut k, KEYMAP)["110"], json!({ "n": "02000004", "f": "02000004" }));
        assert!(k.read().unwrap().iter().all(|s| s.id != TRAVEL));
        // Escape is the first entry, and Q the one at 33.
        k.write(KEYMAP, &json!({ "110": { "n": "02000506" }, "17": { "f": "03e90000" } })).unwrap();
        let s = f.0.borrow();
        assert_eq!((&s.tables[&0x12][..8], &s.tables[&0x16][132..140]), (&[2, 5, 6, 0, 2, 0, 4, 0][..], &[3, 0xe9, 0, 0, 2, 0, 4, 0][..]));
        assert_eq!(s.writes, [0x22, 0x26]);
        drop(s);
        // Nothing changes: nothing is saved.
        k.write(KEYMAP, &json!({ "110": { "n": "02000506" } })).unwrap();
        assert_eq!(f.0.borrow().writes.len(), 2);
        for bad in ["0d000001", "02000100", "020001e0", "01010300", "03000000", "ff000400", "0200", ""] {
            assert!(matches!(k.write(KEYMAP, &json!({ "110": { "n": bad } })), Err(Error::Invalid(_))), "{bad}");
        }
        assert!(k.write(KEYMAP, &json!({ "110": { "x": "02000004" } })).is_err());
        // A function of the firmware could not be put back.
        f.0.borrow_mut().tables.get_mut(&0x12).unwrap()[0] = 0x0d;
        assert!(matches!(k.write(KEYMAP, &json!({ "110": { "n": "02000004" } })), Err(Error::Invalid(_))));
        // An unknown kind: another format.
        f.0.borrow_mut().tables.get_mut(&0x12).unwrap()[4] = 0x20;
        assert!(k.read().is_err() && k.write(KEYMAP, &json!({ "17": { "n": "02000005" } })).is_err());
        assert_eq!(f.0.borrow().writes.len(), 2);
    }

    #[test]
    fn default_functions() {
        let (mut k, f) = device(0x80b1);
        f.0.borrow_mut().factory = Some([2, 0, 0x29, 0]);
        k.write(KEYMAP, &json!({ "110": { "n": "00000000" } })).unwrap();
        assert_eq!(value(&mut k, KEYMAP)["110"]["n"], "02000029");
        for a in actions(&[]) {
            assert_eq!(text(&parse(&a.value).unwrap()), a.value, "{}", a.label);
        }
    }

    #[test]
    fn macros_of_the_keyboard() {
        let (mut k, f) = device(0x8039);
        assert_eq!(value(&mut k, MACRO_LIST), json!([]));
        assert!(k.write(KEYMAP, &json!({ "110": { "n": "06000000" } })).is_err());
        let list = json!([{ "id": 1, "name": "Hi", "events": [{ "t": "down", "key": 4 }, { "t": "wait", "ms": 10 }, { "t": "up", "key": 4 }] }]);
        k.write(MACRO_LIST, &list).unwrap();
        {
            // The one the source read back from the keyboard.
            let s = f.0.borrow();
            let raw = &s.tables[&0x15];
            assert_eq!((&raw[..8], &raw[400..416]), (&[0x90, 1, 0, 0, 0, 0, 0, 0][..], &[4, 0, 0, 0, 10, 0, 4, 0xb0, 0, 0, 4, 0x30, 0, 0, 0, 0][..]));
            assert_eq!(s.writes, [0x25]);
        }
        assert_eq!(value(&mut k, MACRO_LIST), list);
        k.write(KEYMAP, &json!({ "110": { "n": "06000200" } })).unwrap();
        assert_eq!(f.0.borrow().tables[&0x12][..4], [6, 0, 2, 0]);
        assert!(matches!(k.write(MACRO_LIST, &json!([])), Err(Error::Invalid(_))), "it is on a key");
        k.write(KEYMAP, &json!({ "110": { "n": "02000029" } })).unwrap();

        // Without waits, the shortest ones are added, and it is not a change the next time.
        let quick = json!([{ "id": 1, "name": "Hi", "events": [{ "t": "down", "key": 4 }, { "t": "up", "key": 4 }, { "t": "down", "key": 5 }, { "t": "wait", "ms": 2 }, { "t": "up", "key": 5 }] }]);
        let before = k.read().unwrap();
        let now = crate::service::change(&mut k, &before, MACRO_LIST, &quick).unwrap();
        assert_eq!(value(&mut k, MACRO_LIST)[0]["events"][1], json!({ "t": "wait", "ms": 5 }));
        let writes = f.0.borrow().writes.len();
        crate::service::apply(&mut k, now, &Map::from_iter([(MACRO_LIST.into(), quick)])).unwrap();
        assert_eq!(f.0.borrow().writes.len(), writes);
        k.write(MACRO_LIST, &list).unwrap();

        // One with a step this app does not make is kept, wherever it ends up.
        let wheel = [2, 0, 0, 0, 0, 0, 0xff, 0x90];
        {
            let raw = &mut *f.0.borrow_mut();
            let raw = raw.tables.get_mut(&0x15).unwrap();
            raw[8..12].copy_from_slice(&[0xa0, 1, 0, 0]);
            raw[416..424].copy_from_slice(&wheel);
        }
        assert!(k.read().unwrap().iter().any(|s| matches!(&s.kind, Kind::Macros { taken, .. } if *taken == [3])));
        k.write(MACRO_LIST, &json!([])).unwrap();
        assert_eq!((&f.0.borrow().tables[&0x15][..12], &f.0.borrow().tables[&0x15][400..408]), (&[0, 0, 0, 0, 0, 0, 0, 0, 0x90, 1, 0, 0][..], &wheel[..]));
        let three = json!([{ "id": 3, "name": "x", "events": [{ "t": "down", "key": 4 }, { "t": "up", "key": 4 }] }]);
        assert!(k.write(MACRO_LIST, &three).is_err());
        let long: Vec<_> = (0..64).flat_map(|_| [json!({ "t": "down", "key": 4 }), json!({ "t": "up", "key": 4 })]).collect();
        assert!(k.write(MACRO_LIST, &json!([{ "id": 1, "name": "x", "events": long }])).is_err());
        // An address out of the memory that is read: nothing is written.
        f.0.borrow_mut().tables.get_mut(&0x15).unwrap()[1] = 8;
        let before = f.0.borrow().writes.len();
        assert!(k.write(MACRO_LIST, &list).is_err() && k.read().unwrap().iter().all(|s| s.id != MACRO_LIST));
        assert_eq!(f.0.borrow().writes.len(), before);
        // The other models with this protocol have no known macro memory.
        assert!(device(0x80b1).0.write(MACRO_LIST, &list).is_err());
    }

    #[test]
    fn wheel() {
        let (mut k, f) = device(0x8803);
        f.0.borrow_mut().tables.get_mut(&0x12).unwrap()[52..64].copy_from_slice(&[3, 0xe9, 0, 0, 3, 0xea, 0, 0, 3, 0xe2, 0, 0]);
        let shown = value(&mut k, KEYMAP);
        assert_eq!([&shown["201"]["n"], &shown["202"]["n"], &shown["203"]["n"]], ["03ea0000", "03e20000", "03e90000"]);
        k.write(KEYMAP, &json!({ "202": { "n": "03cd0000" } })).unwrap();
        assert_eq!(f.0.borrow().tables[&0x12][60..64], [3, 0xcd, 0, 0]);
        assert!(value(&mut device(0x8802).0, KEYMAP).get("201").is_none());
    }

    #[test]
    fn rapid_trigger_without_a_flag() {
        let (mut k, f) = device(0x80b1);
        assert_eq!(value(&mut k, TRAVEL)["17"], json!({ "act": 1.5, "rt": false, "down": 0.3, "up": 0.2 }));
        k.write(TRAVEL, &json!({ "17": { "act": 2.0, "rt": true, "down": 0.5, "up": 0.02 } })).unwrap();
        assert_eq!(f.0.borrow().tables[&0x17][33 * 8..34 * 8], [3, 0, 200, 0, 0xf4, 1, 20, 0]);
        k.write(TRAVEL, &json!({ "17": { "rt": false } })).unwrap();
        assert_eq!(f.0.borrow().tables[&0x17][33 * 8..34 * 8], [3, 0, 200, 0, 0, 0, 0, 0]);
        assert_eq!(value(&mut k, TRAVEL)["17"], json!({ "act": 2.0, "rt": false, "down": 0.5, "up": 0.02 }));
        for bad in [json!({ "17": { "act": 4.1 } }), json!({ "17": { "down": 0.0 } }), json!({ "17": { "rel": 1.0 } }), json!({ "17": { "rt": 1 } }), json!({ "0": {} }), json!([])] {
            assert!(matches!(k.write(TRAVEL, &bad), Err(Error::Invalid(_))), "{bad}");
        }
        // A key with an advanced function is not touched.
        f.0.borrow_mut().tables.get_mut(&0x17).unwrap()[33 * 8] = 0;
        assert!(value(&mut k, TRAVEL).get("17").is_none() && k.write(TRAVEL, &json!({ "17": { "act": 1.0 } })).is_err());
        assert_eq!(f.0.borrow().writes, [0x27, 0x27]);
    }

    #[test]
    fn rapid_trigger_with_a_flag() {
        let (mut k, f) = device(0x0256);
        f.0.borrow_mut().tables.get_mut(&0x17).unwrap()[49 * 8 + 1] = 0x82;
        f.0.borrow_mut().tables.get_mut(&0x10).unwrap()[29] = 0;
        k.write(TRAVEL, &json!({ "31": { "rt": true } })).unwrap();
        assert_eq!(f.0.borrow().tables[&0x17][49 * 8..50 * 8], [3, 0x83, 150, 0, 30, 0, 20, 0]);
        k.write(TRAVEL, &json!({ "31": { "rt": false } })).unwrap();
        assert_eq!(f.0.borrow().tables[&0x17][49 * 8..50 * 8], [3, 0x82, 150, 0, 30, 0, 20, 0]);
        assert!(k.write(KEYMAP, &json!({})).is_err() && k.write(RATE, &json!(3)).is_err());
        f.0.borrow_mut().tables.get_mut(&0x10).unwrap()[29] = 3;
        assert!(!k.answers() && k.read().is_err());
    }

    #[test]
    fn options() {
        let (mut k, f) = device(0x80b1);
        assert_eq!((value(&mut k, "aa_dead_top"), value(&mut k, "aa_dead_bottom"), value(&mut k, RATE)), (json!(0.3), json!(0.2), json!(6)));
        k.write("aa_dead_top", &json!(0.55)).unwrap();
        k.write("aa_dead_bottom", &json!(0)).unwrap();
        k.write(RATE, &json!(3)).unwrap();
        let mut want = vec![0x11; 56];
        (want[5], want[8], want[9]) = (3, 55, 0);
        assert_eq!(f.0.borrow().tables[&0x11], want);
        assert!(k.write(RATE, &json!(4)).is_err() && k.write("aa_dead_top", &json!(1.1)).is_err());
        // Switched off they do nothing. Asking for one switches them on, and not the other one.
        (want[8], want[9], want[11]) = (30, 20, 0);
        f.0.borrow_mut().tables.insert(0x11, want.clone());
        assert_eq!((value(&mut k, "aa_dead_top"), value(&mut k, "aa_dead_bottom")), (json!(0.0), json!(0.0)));
        k.write("aa_dead_bottom", &json!(0.2)).unwrap();
        (want[8], want[11]) = (0, 1);
        assert_eq!(f.0.borrow().tables[&0x11], want);
        k.write("effect", &json!({ "effect": "spectrum" })).unwrap();
        assert_eq!(f.0.borrow().writes, [0x21, 0x21, 0x21, 0x21, 0x23]);
    }

    #[test]
    fn what_is_not_saved_is_sent_again() {
        let (mut k, f) = device(0x80b1);
        f.0.borrow_mut().deaf = 2;
        k.write(RATE, &json!(3)).unwrap();
        assert_eq!((f.0.borrow().writes.len(), f.0.borrow().waited), (2, 3000));
        f.0.borrow_mut().deaf = 9;
        assert!(matches!(k.write(RATE, &json!(5)), Err(Error::Rejected(_))));
        f.0.borrow_mut().mute = true;
        assert!(!k.answers() && matches!(k.write(RATE, &json!(5)), Err(Error::Offline)));
    }

    #[test]
    fn what_is_offered_and_only_that() {
        for pid in [0x0256, 0x8039, 0x80b1, 0x8803] {
            crate::fuzz::contract(&mut device(pid).0, &[]);
        }
    }
}
