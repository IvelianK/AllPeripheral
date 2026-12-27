// SPDX-FileCopyrightText: 2026 JR Lanteigne
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Hall-effect keyboards with ROYUAN electronics (RY5088 chip): MonsGeek, Akko, Attack Shark, HATOR, VKMS, Cherry...
//! Protocol per sharkfin (GPL-3.0).
//!
//! Older ROYUAN boards give the same command numbers other meanings, so only boards whose identifier is known are used.

use super::royuan_boards::{BOARDS, controls};
use super::{drunkdeer::changes, *};
use crate::macros::{self, Event, Macro};
use crate::usages::{self as names, MODIFIERS};
use serde_json::Map;
use std::collections::BTreeMap;

pub struct Board {
    pub id: u32,
    pub usb: (u16, u16),
    pub name: &'static str,
    pub keys: &'static str,
    pub profiles: u8,
    /// Which of 7 and 8 means one color and which means rainbow changes by board. `None` if unknown.
    pub swapped: Option<bool>,
    /// Without sideways waves or one-color flowers.
    pub few_effects: bool,
    pub sleep: bool,
}

/// Reading is always the writing command plus 0x80.
mod op {
    pub const PROFILE: u8 = 4;
    pub const LIGHT: u8 = 7;
    pub const KEYS: u8 = 0x0a;
    pub const MACRO: u8 = 0x0b;
    pub const FN_KEYS: u8 = 0x10;
    pub const SLEEP: u8 = 0x11;
    pub const SWITCHES: u8 = 0x65;
    pub const IDENTITY: u8 = 0x8f;
    pub const GET: u8 = 0x80;
}

/// Columns of the switch table: one value per slot.
mod column {
    pub const ACT: u8 = 0;
    pub const REL: u8 = 1;
    pub const DOWN: u8 = 2;
    pub const UP: u8 = 3;
    pub const MODE: u8 = 7;
    pub const PARTNER: u8 = 9;
}
const POINTS: [(&str, u8, f64, f64); 4] = [("act", column::ACT, 0.1, MAX_TRAVEL), ("rel", column::REL, 0.1, MAX_TRAVEL), ("down", column::DOWN, 0.01, 2.5), ("up", column::UP, 0.01, 2.5)];
const MAX_TRAVEL: f64 = 3.3;
/// The rest of the mode is what the key does: 0 normal, 7 paired; others belong to advanced functions.
const RAPID: u8 = 0x80;
const PAIRED: u8 = 7;
const ALONE: u16 = 0xff;
const PAIRS: usize = 8;

const SLOTS: usize = 128;
const PAGE: usize = 64;
/// Macro slots shown, of the 50 there are: reading each takes several requests.
const MACROS: u8 = 16;
/// Data bytes of a macro packet.
const PART: usize = 56;
/// Four whole packets. A fifth would run over the next slot, which starts 256 bytes later.
const MACRO_SIZE: usize = 4 * PART;

const PROFILE: &str = "he_profile";
const TRAVEL: &str = "he_travel_";
const PAIR: &str = "he_pair_";
const KEYMAP: &str = "he_keymap_";
const EFFECT: &str = "he_effect";
const BRIGHTNESS: &str = "he_brightness";
const MACRO_LIST: &str = "he_macros";
/// In the order the keyboard gives them, in seconds. With the least minutes allowed.
const SLEEP: [(&str, &str, u8); 4] = [("he_sleep_bt", "Sleep over Bluetooth after", 1), ("he_sleep_24", "Sleep with the receiver after", 1), ("he_deep_bt", "Deep sleep over Bluetooth after", 10), ("he_deep_24", "Deep sleep with the receiver after", 10)];
/// Text of an entry that presses a key: modifiers and key follow.
const COMBO: &str = "0000";

pub fn link(d: &DeviceInfo) -> Option<Link> {
    // The PIDs of `MODELS` have their link already; its opening tries this driver first.
    let ours = known(d) && MODELS.iter().all(|m| (m.vid, m.pid) != (d.vendor_id(), d.product_id()));
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

pub fn known(d: &DeviceInfo) -> bool {
    BOARDS.iter().any(|b| b.usb == (d.vendor_id(), d.product_id())) && (d.usage_page(), d.usage()) == (0xffff, 2)
}

pub fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    Ok(vec![Box::new(HallEffect::new(crate::device::open(api, d).map_err(io)?)?)])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    BOARDS.iter().map(|b| (b.name.into(), HallEffect::with((), b, 0.0).assignable().into_iter().map(|k| k.0).collect())).collect()
}

#[cfg(test)]
pub fn ids() -> impl Iterator<Item = (u16, u16)> {
    let all: std::collections::BTreeSet<_> = BOARDS.iter().map(|b| b.usb).collect();
    all.into_iter().filter(|id| MODELS.iter().all(|m| (m.vid, m.pid) != *id))
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    BOARDS.iter().map(|b| (b.usb.0, b.usb.1, b.name.into(), vec!["profile", "travel", "rapid", "pair", "keymap", "macros", "light", if b.sleep { "sleep" } else { "light" }]))
}

#[cfg(test)]
pub fn count() -> usize {
    BOARDS.len()
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(HallEffect::with(port, &BOARDS[i], 200.0))
}

/// Keys of a full layout the keyboard has, with their slot.
fn place(keys: &str, controls: Vec<(Key, usize)>) -> Vec<(Key, usize)> {
    let slots: Vec<u8> = keys.as_bytes().chunks(2).map(|c| u8::from_str_radix(&String::from_utf8_lossy(c), 16).unwrap_or(0)).collect();
    let has = |u: u8| slots.contains(&u);
    // The Japanese ones have a key of their own next to the right Shift.
    let known = if has(0x87) { Some(keys::Plate::Jis) } else { (has(0x64) && has(0x31) != has(0x32)).then_some(keys::Plate::Iso) };
    let find = |k: &Key| usages(k.id).iter().find_map(|u| slots.iter().position(|s| s == u && *s != 0));
    let all = keys::all().into_iter().filter_map(|k| Some((find(&k)?, k))).map(|(s, k)| (k, s)).chain(controls);
    keys::arranged(all.collect(), known)
}

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, e: [u8; 4]| out.push(Action { group, label, value: text(&e) });
    add("Special", "Off".into(), [0; 4]);
    for (l, e) in [("Fn", [10, 1, 0, 0]), ("Next profile", [8, 0, 1, 0]), ("Previous profile", [8, 0, 2, 0]), ("Lock the Windows key", [10, 3, 0, 0]), ("Knob: volume or brightness", [10, 14, 0, 0]), ("Show battery", [10, 8, 0, 0]), ("Sleep computer", [2, 130, 0, 0])] {
        add("Special", l.into(), e);
    }
    let lights = [("Toggle light", 0, 0), ("Next effect", 1, 1), ("Previous effect", 1, 2), ("Brightness up", 2, 1), ("Brightness down", 2, 2), ("Effect speed up", 3, 1), ("Effect speed down", 3, 2)];
    for (l, what, n) in lights {
        add("Lighting", l.into(), [13, what, n, 0]);
    }
    for u in names::all() {
        add(u.group, u.label, [0, 0, u.key, 0]);
    }
    for (u, l) in [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop"), (0x183, "Media player"), (0x18a, "Mail"), (0x192, "Calculator"), (0x194, "My computer"), (0x6f, "Screen brightness up"), (0x70, "Screen brightness down"), (0x221, "Search"), (0x223, "Home page")] {
        let [lo, hi] = u16::to_le_bytes(u);
        add("Media", l.into(), [3, 0, lo, hi]);
    }
    for (b, l) in [(0xf0, "Left click"), (0xf1, "Right click"), (0xf2, "Middle click"), (0xf3, "Back"), (0xf4, "Forward")] {
        add("Mouse", l.into(), [1, 0, b, 0]);
    }
    for (n, l) in [(1, "Scroll up"), (0xff, "Scroll down")] {
        add("Mouse", l.into(), [1, 0, 0xf5, n]);
    }
    for n in 0..MACROS {
        add("Keyboard macros", format!("Macro {}", n + 1), [9, 0, n, 0]);
    }
    out
}

/// An entry presses up to three keys, the main one in the middle. Those that are modifiers and a key get the common form.
fn text(e: &[u8]) -> String {
    let mods = [e[1], e[3]].iter().filter(|m| **m != 0).try_fold(0u8, |all, m| Some(all | 1 << m.checked_sub(MODIFIERS).filter(|b| *b < 8)?));
    match (e[0], mods) {
        (0, Some(mods)) => format!("{COMBO}{mods:02x}{:02x}", e[2]),
        (0, None) => format!("ff{:02x}{:02x}{:02x}", e[1], e[2], e[3]),
        _ => e.iter().map(|b| format!("{b:02x}")).collect(),
    }
}

fn parse(s: &str, known: &[Action]) -> Result<[u8; 4]> {
    let plain = s.strip_prefix(COMBO).filter(|c| c.len() == 4 && c.is_ascii() && !c.ends_with("00")).map(|c| format!("{COMBO}00{}", &c[2..]));
    if !known.iter().any(|a| a.value == s || Some(&a.value) == plain.as_ref()) {
        return invalid("unknown function");
    }
    let Ok(n) = u32::from_str_radix(s, 16) else { return invalid("unknown function") };
    let e = n.to_be_bytes();
    if plain.is_none() {
        return Ok(e);
    }
    let mut mods = (0..8).filter(|b| e[2] >> b & 1 == 1).map(|b| MODIFIERS + b);
    let out = [0, mods.next().unwrap_or(0), e[3], mods.next().unwrap_or(0)];
    if mods.next().is_some() { invalid("this keyboard allows two modifiers at most") } else { Ok(out) }
}

/// `None` if there is anything this app does not write.
fn decode(b: &[u8]) -> Option<Vec<Event>> {
    if b[..2] != [1, 0] {
        return None;
    }
    let (mut out, mut at) = (vec![], 2);
    while *b.get(at)? != 0 {
        let (code, flags) = (b[at], *b.get(at + 1)?);
        let down = flags & 0x80 != 0;
        out.push(match (code, down) {
            (4..=0xef, true) => Event::Down { key: code },
            (4..=0xef, false) => Event::Up { key: code },
            (0xf0..=0xf4, true) => Event::Press { button: code - 0xef },
            (0xf0..=0xf4, false) => Event::Release { button: code - 0xef },
            _ => return None,
        });
        let ms = match flags & 0x7f {
            0 => {
                at += 2;
                u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?])
            }
            ms => ms as u16,
        };
        at += 2;
        if ms > 0 {
            out.push(Event::Wait { ms: ms as u32 });
        }
    }
    macros::check(&out).is_ok().then_some(out)
}

/// Each press or release carries the wait that follows it. It plays once.
fn encode(events: &[Event]) -> Result<Vec<u8>> {
    let mut steps: Vec<(u8, u8, u32)> = vec![];
    for e in events {
        match *e {
            Event::Down { key } => steps.push((key, 0x80, 0)),
            Event::Up { key } => steps.push((key, 0, 0)),
            Event::Press { button } => steps.push((0xef + button, 0x80, 0)),
            Event::Release { button } => steps.push((0xef + button, 0, 0)),
            Event::Wheel { .. } => return invalid("this keyboard does not support the wheel in macros"),
            Event::Wait { ms } => match steps.last_mut() {
                Some(s) if s.2 + ms <= u16::MAX as u32 => s.2 += ms,
                Some(_) => return invalid("this keyboard allows waits of 65 seconds at most"),
                None => return invalid("on this keyboard a macro cannot start with a wait"),
            },
        }
    }
    let mut out = vec![1, 0];
    for (code, down, ms) in steps {
        if (1..=127).contains(&ms) {
            out.extend([code, down | ms as u8]);
        } else {
            let [lo, hi] = (ms as u16).to_le_bytes();
            out.extend([code, down, lo, hi]);
        }
    }
    // It ends with four zeros.
    if out.len() + 4 > MACRO_SIZE {
        return invalid("it does not fit in the keyboard memory");
    }
    out.resize(MACRO_SIZE, 0);
    Ok(out)
}

struct HallEffect<P: Port> {
    io: P,
    board: &'static Board,
    keys: Vec<(Key, usize)>,
    /// Wheel and special buttons, which can only be assigned.
    controls: Vec<(Key, usize)>,
    /// Counts per millimeter.
    scale: f64,
    /// Names of the macros, which the keyboard does not store.
    macros: BTreeMap<u8, Macro>,
    /// Slots of the key pairs in the order shown, with those turned off, which the keyboard forgets.
    pairs: Vec<[usize; 2]>,
}

/// What a column holds, two bytes per slot in some.
type Column = Vec<u16>;

impl<P: Port> HallEffect<P> {
    fn new(io: P) -> Result<Self> {
        let k = Self::with(io, &BOARDS[0], 0.0);
        let r = k.identity()?;
        let id = u32::from_le_bytes([r[1], r[2], r[3], r[4]]);
        let Some(b) = BOARDS.iter().find(|b| b.id == id) else { return Err(Error::Rejected("unknown model".into())) };
        let scale = match r[8] {
            3 | 4 => 100.0,
            5 => 200.0,
            _ => return Err(Error::Rejected("unknown firmware version".into())),
        };
        Ok(Self::with(k.io, b, scale))
    }

    fn with(io: P, board: &'static Board, scale: f64) -> Self {
        let form = |label: &str| if label.starts_with("Knob") { Form::Dial } else { Form::Key };
        let controls = (201..).zip(controls(board.id)).map(|(id, (label, slot))| (Key::control(id, label, form(label)), slot)).collect();
        let (controls, keys) = place(board.keys, controls).into_iter().partition(|k| k.0.id > 200);
        HallEffect { io, board, keys, controls, scale, macros: BTreeMap::new(), pairs: vec![] }
    }

    /// `data` starts with the command; whatever does not fit before the checksum starts at byte 8.
    fn send(&self, head: &[u8], data: &[u8]) -> Result<()> {
        let mut b = [0; PAGE + 1];
        b[1..=head.len()].copy_from_slice(head);
        b[9..9 + data.len()].copy_from_slice(data);
        // The lighting command has one more byte and its checksum goes after it.
        let at = if head[0] == op::LIGHT { 9 } else { 8 };
        b[at] = !b[1..at].iter().fold(0u8, |s, x| s.wrapping_add(*x));
        self.io.feature(&b)?;
        // Faster, it stops answering until unplugged.
        self.io.pause(12);
        Ok(())
    }

    /// Reply that meets a condition, which takes a while to be ready. None carries a checksum or repeats more than the
    /// command.
    fn reply(&self, fits: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
        for n in 0..5 {
            self.io.pause(10 * n);
            let mut b = [0; PAGE + 1];
            if self.io.get_feature(&mut b)? > PAGE && fits(&b[1..]) {
                return Ok(b[1..].to_vec());
            }
        }
        // If it is only late, let it arrive before the next request.
        self.io.pause(500);
        Err(Error::Offline)
    }

    fn identity(&self) -> Result<Vec<u8>> {
        self.send(&[op::IDENTITY], &[])?;
        self.reply(|r| r[0] == op::IDENTITY)
    }

    fn is_mark(&self, r: &[u8]) -> bool {
        r[0] == op::IDENTITY && r[1..5] == self.board.id.to_le_bytes()
    }

    /// The keyboard keeps its last reply. With the identity in its place, whatever comes next answers the next request.
    fn mark(&self) -> Result<()> {
        self.send(&[op::IDENTITY], &[])?;
        self.reply(|r| self.is_mark(r)).map(drop)
    }

    fn ask(&self, command: u8) -> Result<Vec<u8>> {
        self.mark()?;
        self.send(&[command], &[])?;
        self.reply(|r| r[0] == command)
    }

    /// Pages come without a header.
    fn page(&self, request: &[u8]) -> Result<Vec<u8>> {
        self.mark()?;
        self.send(request, &[])?;
        // A command it does not know comes back as it was sent.
        self.reply(|r| !self.is_mark(r) && !r.starts_with(request))
    }

    fn pages(&self, n: u8, request: impl Fn(u8) -> Vec<u8>) -> Result<Vec<u8>> {
        Ok((0..n).map(|p| self.page(&request(p))).collect::<Result<Vec<_>>>()?.concat())
    }

    /// It is saved to flash: too many in a row leave it without answering.
    fn save(&self, head: &[u8], data: &[u8], ms: u64) -> Result<()> {
        self.send(head, data)?;
        self.io.pause(ms);
        Ok(())
    }

    fn profile(&self) -> Result<u8> {
        let p = self.ask(op::GET | op::PROFILE)?[1];
        if p < self.board.profiles { Ok(p) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn column(&self, c: u8) -> Result<Column> {
        let wide = c < column::MODE;
        let raw = self.pages(if wide { 4 } else { 2 }, |p| vec![op::GET | op::SWITCHES, c, 1, p])?;
        Ok(if wide { raw.chunks(2).map(|v| u16::from_le_bytes([v[0], v[1]])).collect() } else { raw.iter().map(|v| *v as u16).collect() })
    }

    /// Column, slot and value. Only the last one is marked, which applies and saves them all.
    fn put_columns(&self, changes: &[(u8, usize, u16)]) -> Result<()> {
        for (i, (c, slot, v)) in changes.iter().enumerate() {
            let last = i + 1 == changes.len();
            let data = v.to_le_bytes();
            self.save(&[op::SWITCHES, *c, 0, *slot as u8, last.into()], if *c < column::MODE { &data } else { &data[..1] }, if last { 1000 } else { 0 })?;
        }
        Ok(())
    }

    fn entries(&self, p: u8) -> Result<[Vec<u8>; 2]> {
        Ok([self.pages(8, |n| vec![op::GET | op::KEYS, p, 0xff, n, 0])?, self.pages(8, |n| vec![op::GET | op::FN_KEYS, 0, p, 0xff, n])?])
    }

    fn macro_slot(&self, slot: u8) -> Result<Vec<u8>> {
        let mut raw = vec![];
        for p in 0..4 {
            raw.extend(self.page(&[op::GET | op::MACRO, slot, p])?);
            if raw.ends_with(&[0; 4]) {
                break;
            }
        }
        Ok(raw)
    }

    /// What this app can show, with the names it remembers, and the numbers of the rest.
    fn read_macros(&mut self) -> Result<Vec<u8>> {
        let (mut shown, mut taken) = (BTreeMap::new(), vec![]);
        for id in 1..=MACROS {
            let raw = self.macro_slot(id - 1)?;
            if raw.iter().all(|b| *b == 0) || raw.iter().all(|b| *b == 0xff) {
                continue;
            }
            let Some(events) = decode(&raw) else {
                taken.push(id);
                continue;
            };
            let name = self.macros.get(&id).filter(|m| m.events == events).map_or_else(|| format!("Macro {id}"), |m| m.name.clone());
            shown.insert(id, Macro { id, name, repeat: Default::default(), events });
        }
        self.macros = shown;
        Ok(taken)
    }

    fn put_macros(&mut self, v: &Value) -> Result<()> {
        let want = macros::parse(v, MACROS, false)?;
        let taken = self.read_macros()?;
        if let Some(m) = want.iter().find(|m| taken.contains(&m.id)) {
            return Err(Error::Invalid(format!("macro {} was made with another program and cannot be read", m.id)));
        }
        let mut out: Vec<(u8, Vec<u8>)> = self.macros.keys().filter(|id| want.iter().all(|w| w.id != **id)).map(|id| (*id, vec![0; MACRO_SIZE])).collect();
        for w in &want {
            if self.macros.get(&w.id).is_none_or(|m| m.events != w.events) {
                out.push((w.id, encode(&w.events)?));
            }
        }
        for (id, data) in &out {
            for (n, part) in (0..).zip(data.chunks(PART)) {
                self.save(&[op::MACRO, id - 1, n, PART as u8, (n == 3).into()], part, if n == 3 { 2000 } else { 100 })?;
            }
        }
        self.macros = want.into_iter().map(|w| (w.id, w)).collect();
        Ok(())
    }

    fn effects(&self) -> Vec<Fx> {
        royuan::effects(royuan::Kind::Gk68).into_iter().filter(|f| !(self.board.few_effects && (f.code == 4 || f.id == "flowers-color"))).collect()
    }

    /// Mode, speed, brightness, option and color type, and color.
    fn light(&self) -> Result<[u8; 7]> {
        let r = self.ask(op::GET | op::LIGHT)?;
        Ok([r[1], r[2], r[3], r[4], r[5], r[6], r[7]])
    }

    fn put_light(&self, l: [u8; 7]) -> Result<()> {
        self.save(&[&[op::LIGHT][..], &l].concat(), &[], 1000)
    }

    fn effect_value(&self, swapped: bool, [mode, speed, _, kind, rgb @ ..]: [u8; 7]) -> Value {
        let single = kind & 0x0f == if swapped { 8 } else { 7 };
        let fits = |f: &&Fx| f.code & !VERTICAL == mode && (f.code & VERTICAL != 0) == (mode == 4 && kind >> 4 > 1) && (matches!(mode, 1 | 3) || (f.colors == 1) == single);
        let Some(f) = self.effects().iter().find(fits).copied() else { return Value::Null };
        let mut v = json!({ "effect": f.id });
        if f.colors > 0 {
            v["colors"] = json!([hex(&if rgb == [0xfa; 3] { [0xff; 3] } else { rgb })]);
        }
        if f.flags & SPEED != 0 {
            v["speed"] = json!(match speed { 0 | 1 => 3, 2 => 2, _ => 1 });
        }
        if f.flags & DIR != 0 {
            v["direction"] = json!((kind >> 4 & 1) + 1);
        }
        v
    }

    fn put_effect(&self, swapped: bool, v: &Value) -> Result<()> {
        let Some(f) = self.effects().into_iter().find(|f| v["effect"] == f.id) else { return invalid("unknown effect") };
        let mut l = self.light()?;
        let colors = match &v["colors"] {
            Value::Null => vec![],
            Value::Array(a) => a.iter().map(color).collect::<Result<Vec<_>>>()?,
            _ => return invalid("colors must be a list"),
        };
        if colors.len() != f.colors as usize {
            return invalid("wrong number of colors for this effect");
        }
        if let Some(c) = colors.first() {
            // Darker ones are taken as off, and white as something else.
            if c.iter().all(|x| *x < 8) {
                return invalid("the color is too dark for this keyboard");
            }
            l[4..].copy_from_slice(&if *c == [0xff; 3] { [0xfa; 3] } else { *c });
        }
        if f.flags & SPEED != 0 {
            l[1] = 6 - 2 * whole(v.get("speed").unwrap_or(&json!(2)), 1, 3)?;
        }
        let back = f.flags & DIR != 0 && whole(v.get("direction").unwrap_or(&json!(1)), 1, 2)? == 2;
        l[0] = f.code & !VERTICAL;
        l[3] = ((f.code & VERTICAL) >> 6 | u8::from(back)) << 4 | if (f.colors == 1) != swapped { 7 } else { 8 };
        self.put_light(l)
    }

    fn sleep(&self) -> Result<[u16; 4]> {
        let r = self.ask(op::GET | op::SLEEP)?;
        Ok(std::array::from_fn(|i| u16::from_le_bytes([r[8 + 2 * i], r[9 + 2 * i]])))
    }

    /// Pairs the keyboard has, each one once.
    fn live(&self, modes: &[u16], partners: &[u16]) -> Vec<[usize; 2]> {
        let paired = |s: usize| modes[s] as u8 & !RAPID == PAIRED;
        self.keys.iter().map(|k| k.1).filter_map(|a| {
            let b = partners[a] as usize;
            (a < b && b < SLOTS && paired(a) && paired(b) && partners[b] as usize == a && self.keys.iter().any(|k| k.1 == b)).then_some([a, b])
        }).collect()
    }

    fn read_pairs(&mut self, p: u8, modes: &[u16], partners: &[u16], out: &mut Vec<Setting>) {
        let live = self.live(modes, partners);
        remember_pairs(&mut self.pairs, &live, [self.keys[0].1, self.keys[1].1], PAIRS);
        let on = |x: &[usize; 2]| live.iter().any(|l| same_pair(*x, *l));
        let id = |slot: usize| self.keys.iter().find(|k| k.1 == slot).map(|k| k.0.id);
        let keys: Vec<Key> = self.keys.iter().filter(|k| matches!(modes[k.1] as u8 & !RAPID, 0 | PAIRED)).map(|k| k.0.clone()).collect();
        for (n, pair) in (1..).zip(&self.pairs) {
            let help = if n == 1 { "Some games, such as Counter-Strike 2, kick you from the match for using it." } else { "" };
            out.push(Setting { id: intern(&format!("{PAIR}{p}_{n}")), group: "Keys", label: format!("Opposite keys {n}"), kind: Kind::KeyPair { keys: keys.clone() }, value: json!({ "on": on(pair), "a": id(pair[0]), "b": id(pair[1]) }), help });
        }
    }

    fn put_pair(&mut self, n: usize, v: &Value) -> Result<()> {
        let slot = |f: &str| self.keys.iter().find(|k| v[f] == k.0.id).map(|k| k.1);
        let (Some(on), Some(a), Some(b)) = (v["on"].as_bool(), slot("a"), slot("b")) else { return invalid("expected two keys") };
        if a == b {
            return invalid("the two keys must be different");
        }
        let modes = self.column(column::MODE)?;
        let live = self.live(&modes, &self.column(column::PARTNER)?);
        let Some(old) = n.checked_sub(1).and_then(|n| self.pairs.get(n)).copied() else { return invalid("unknown setting") };
        let was = live.iter().any(|l| same_pair(*l, old));
        let mut out = vec![];
        if on && [a, b].iter().any(|s| modes[*s] as u8 & !RAPID != 0 && !(was && old.contains(s))) {
            return invalid("one of the keys already has another function");
        }
        for s in old.into_iter().filter(|s| was && !(on && [a, b].contains(s))) {
            out.extend([(column::PARTNER, s, ALONE), (column::MODE, s, modes[s] & RAPID as u16)]);
        }
        if on {
            for (s, other) in [(a, b), (b, a)] {
                out.extend([(column::PARTNER, s, other as u16), (column::MODE, s, modes[s] & RAPID as u16 | PAIRED as u16)]);
            }
        }
        self.put_columns(&out)?;
        self.pairs[n - 1] = [a, b];
        Ok(())
    }

    fn put_travel(&self, v: &Value) -> Result<()> {
        let modes = self.column(column::MODE)?;
        let mut out = vec![];
        for (slot, fields) in changes(&self.keys, v)? {
            if !matches!(modes[slot] as u8 & !RAPID, 0 | PAIRED) {
                return invalid("unknown key");
            }
            for (f, v) in fields {
                if f == "rt" {
                    let Some(on) = v.as_bool() else { return invalid("rt must be true or false") };
                    let mode = modes[slot] & !(RAPID as u16) | if on { RAPID as u16 } else { 0 };
                    out.push((column::MODE, slot, mode));
                } else {
                    let Some((_, c, min, max)) = POINTS.iter().find(|p| p.0 == f) else { return invalid("unknown field") };
                    out.push((*c, slot, (number(v, *min, *max)? * self.scale).round() as u16));
                }
            }
        }
        self.put_columns(&out)
    }

    fn assignable(&self) -> Vec<(Key, usize)> {
        [&self.keys[..], &self.controls].concat()
    }

    fn put_keys(&self, p: u8, v: &Value) -> Result<()> {
        let now = self.entries(p)?;
        let known = actions();
        let mut out = vec![];
        for (slot, layers) in changes(&self.assignable(), v)? {
            for (layer, v) in layers {
                let Some(l) = ["n", "f"].iter().position(|n| n == layer) else { return invalid("unknown layer") };
                if *v != text(&now[l][4 * slot..][..4]) {
                    let Some(s) = v.as_str() else { return invalid("unknown function") };
                    if parse(&text(&now[l][4 * slot..][..4]), &known).is_err() {
                        return invalid("that key has a function from another program that could not be restored");
                    }
                    out.push((l, slot as u8, parse(s, &known)?));
                }
            }
        }
        for (l, slot, e) in out {
            let head: &[u8] = if l == 0 { &[op::KEYS, p, slot, 0, 0, 1, 0] } else { &[op::FN_KEYS, 0, p, slot] };
            self.save(head, &e, 400)?;
        }
        Ok(())
    }
}

impl<P: Port> Driver for HallEffect<P> {
    fn id(&self) -> String {
        format!("royuan-{}", self.board.id)
    }
    fn name(&self) -> String {
        self.board.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = vec![];
        let p = self.profile()?;
        let options = (0..self.board.profiles).map(|n| opt(n, format!("Profile {}", n + 1))).collect();
        out.push(Setting { id: PROFILE, group: "Keyboard memory", label: "Active onboard profile".into(), kind: Kind::Choice { options }, value: json!(p), help: "" });

        let light = self.light()?;
        if let Some(swapped) = self.board.swapped {
            let options = self.effects().iter().map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, speed: f.flags & SPEED != 0, direction: f.flags & DIR != 0, keys: false, exact: false }).collect();
            out.push(Setting { id: EFFECT, group: "Lighting", label: "Effect".into(), kind: Kind::Effect { options, keys: vec![] }, value: self.effect_value(swapped, light), help: "" });
        }
        out.push(Setting { id: BRIGHTNESS, group: "Lighting", label: "Brightness".into(), kind: Kind::Range { min: 0.0, max: 100.0, step: 25.0, unit: "%" }, value: json!(light[2].min(4) as u32 * 25), help: "" });

        let modes = self.column(column::MODE)?;
        let points = POINTS.iter().map(|(f, c, ..)| Ok((*f, self.column(*c)?))).collect::<Result<Vec<_>>>()?;
        let mut value = Map::new();
        let mut sensors = vec![];
        for (k, slot) in &self.keys {
            let mode = modes[*slot] as u8;
            if matches!(mode & !RAPID, 0 | PAIRED) {
                let mut v: Map<_, _> = points.iter().map(|(f, c)| (f.to_string(), json!(c[*slot] as f64 / self.scale))).collect();
                v.insert("rt".into(), json!(mode & RAPID != 0));
                value.insert(k.id.to_string(), v.into());
                sensors.push(k.clone());
            }
        }
        out.push(Setting { id: intern(&format!("{TRAVEL}{p}")), group: "Keys", label: "Actuation and Rapid Trigger".into(), kind: Kind::KeyTravel { keys: sensors, max: MAX_TRAVEL }, value: value.into(), help: "" });
        let partners = self.column(column::PARTNER)?;
        self.read_pairs(p, &modes, &partners, &mut out);

        let [normal, held] = self.entries(p)?;
        let all = self.assignable();
        let value: Map<_, _> = all.iter().map(|(k, s)| (k.id.to_string(), json!({ "n": text(&normal[4 * s..][..4]), "f": text(&held[4 * s..][..4]) }))).collect();
        let kind = Kind::KeyMap { keys: all.iter().map(|k| k.0.clone()).collect(), actions: actions(), layers: vec!["Normal", "With Fn"], combo: COMBO };
        out.push(Setting { id: intern(&format!("{KEYMAP}{p}")), group: "Keys", label: "Key assignments".into(), kind, value: value.into(), help: "With Fn, a key set to Off does the same as without Fn." });

        if self.board.sleep {
            for ((id, label, min), seconds) in SLEEP.into_iter().zip(self.sleep()?) {
                // Zero is not known to mean "never".
                if seconds > 0 {
                    out.push(Setting { id, group: "Power", label: label.into(), kind: Kind::Range { min: min as f64, max: 60.0, step: 1.0, unit: "min" }, value: json!((seconds as f64 / 60.0).round()), help: "" });
                }
            }
        }
        let taken = self.read_macros()?;
        let list: Vec<_> = self.macros.values().collect();
        out.push(Setting { id: MACRO_LIST, group: "Macros", label: "Keyboard macros".into(), kind: Kind::Macros { keys: names::all(), max: MACROS, repeat: false, taken }, value: json!(list), help: MACRO_HELP });
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some(i) = SLEEP.iter().position(|s| s.0 == id && self.board.sleep) {
            let mut all = self.sleep()?;
            if all[i] == 0 {
                return invalid("unknown setting");
            }
            all[i] = whole(v, SLEEP[i].2, 60)? as u16 * 60;
            return self.save(&[op::SLEEP], &all.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<_>>(), 1000);
        }
        match (id, self.board.swapped) {
            (PROFILE, _) => {
                self.save(&[op::PROFILE, whole(v, 0, self.board.profiles - 1)?], &[], 1000)?;
                self.pairs.clear();
                return Ok(());
            }
            (EFFECT, Some(swapped)) => return self.put_effect(swapped, v),
            (BRIGHTNESS, _) => {
                let mut l = self.light()?;
                l[2] = (number(v, 0.0, 100.0)? / 25.0).round() as u8;
                return self.put_light(l);
            }
            (MACRO_LIST, _) => return self.put_macros(v),
            _ => {}
        }
        let p = self.profile()?;
        if let Some(n) = id.strip_prefix(&format!("{PAIR}{p}_")).and_then(|n| n.parse().ok()) {
            return self.put_pair(n, v);
        }
        if id == format!("{TRAVEL}{p}") {
            self.put_travel(v)
        } else if id == format!("{KEYMAP}{p}") {
            self.put_keys(p, v)
        } else {
            invalid("unknown setting")
        }
    }

    fn stored(&self, id: &str) -> bool {
        id == PROFILE || id == MACRO_LIST
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }
    fn per_profile(&self, id: &str) -> bool {
        [TRAVEL, PAIR, KEYMAP].iter().any(|p| id.starts_with(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    struct State {
        id: u32,
        version: u16,
        profile: u8,
        light: [u8; 7],
        sleep: [u8; 8],
        /// Two bytes per slot in all of them.
        columns: HashMap<u8, Vec<u16>>,
        keys: [Vec<u8>; 2],
        macros: Vec<u8>,
        reply: Vec<u8>,
        writes: Vec<Vec<u8>>,
        /// Reads that still get the previous reply after each request, and what they get.
        slow: usize,
        stale: Vec<Vec<u8>>,
        /// Bytes missing from each reply.
        cut: usize,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
        fn feature(&self, data: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert!(data.len() == 65 && data[0] == 0);
            let b = &data[1..];
            s.stale = vec![s.reply.clone(); s.slow];
            let at = if b[0] == 7 { 8 } else { 7 };
            assert_eq!(b[at], 0xff - b[..at].iter().fold(0u8, |s, x| s.wrapping_add(*x)));
            let page = |all: &[u8], n: u8| all[64 * n as usize..][..64].to_vec();
            let mut head = |r: Vec<u8>| s.reply = [&[b[0]], &r[..]].concat();
            match b[0] {
                0x8f => head([&s.id.to_le_bytes()[..], &[0, 0], &s.version.to_le_bytes()].concat()),
                0x84 => head(vec![s.profile]),
                0x87 => head(s.light.to_vec()),
                0x91 => head([&[0; 7][..], &s.sleep].concat()),
                0x8a => s.reply = page(&s.keys[0], b[3]),
                0x90 => s.reply = page(&s.keys[1], b[4]),
                0x8b => s.reply = page(&s.macros[256 * b[1] as usize..], b[2]),
                0xe5 => {
                    let raw: Vec<u8> = s.columns[&b[1]].iter().flat_map(|v| if b[1] < 7 { v.to_le_bytes().to_vec() } else { vec![*v as u8] }).collect();
                    s.reply = page(&raw, b[3]);
                }
                _ => {
                    s.writes.push(b[..12].to_vec());
                    match b[0] {
                        4 => s.profile = b[1],
                        7 => s.light.copy_from_slice(&b[1..8]),
                        0x0a => s.keys[0][4 * b[2] as usize..][..4].copy_from_slice(&b[8..12]),
                        0x10 => s.keys[1][4 * b[3] as usize..][..4].copy_from_slice(&b[8..12]),
                        0x0b => s.macros[256 * b[1] as usize + 56 * b[2] as usize..][..56].copy_from_slice(&b[8..]),
                        0x11 => s.sleep.copy_from_slice(&b[8..16]),
                        0x65 => s.columns.get_mut(&b[1]).unwrap()[b[3] as usize] = u16::from_le_bytes([b[8], b[9]]),
                        _ => panic!("{b:02x?}"),
                    }
                }
            }
            s.reply.resize(64, 0);
            Ok(())
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            let s = &mut *self.0.borrow_mut();
            buf[1..65].copy_from_slice(&s.stale.pop().unwrap_or_else(|| s.reply.clone()));
            Ok(65 - s.cut)
        }
    }

    /// X65HE with the defaults of its firmware: 2 mm, 2.8 mm and steps of 0.5 mm.
    fn fake() -> Fake {
        let columns = HashMap::from([(0, vec![200; 128]), (1, vec![280; 128]), (2, vec![50; 128]), (3, vec![50; 128]), (7, vec![0; 128]), (9, vec![255; 128])]);
        let b = BOARDS.iter().find(|b| b.id == 2268).unwrap();
        let mut keys = vec![0; 512];
        for (k, slot) in place(b.keys, vec![]) {
            keys[4 * slot + 2] = usages(k.id)[0];
        }
        Fake(RefCell::new(State { id: 2268, version: 0x0309, profile: 1, light: [1, 2, 4, 8, 255, 0, 0], sleep: [0; 8], columns, keys: [keys, vec![0; 512]], macros: vec![0; 256 * 50], reply: vec![], writes: vec![], slow: 0, stale: vec![], cut: 0 }))
    }

    fn value(k: &mut impl Driver, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).map_or(Value::Null, |s| s.value)
    }

    #[test]
    fn boards() {
        for b in BOARDS {
            let keys = place(b.keys, vec![]);
            assert!(b.keys.len().is_multiple_of(2) && b.keys.len() <= 256 && keys.len() > 55 && (1..=4).contains(&b.profiles), "{}", b.name);
            // A letter in two places would mean a wrong table.
            assert!((4..0x1e).all(|u| b.keys.as_bytes().chunks(2).filter(|c| *c == format!("{u:02x}").as_bytes()).count() == 1), "{}", b.name);
        }
        assert!(BOARDS.is_sorted_by(|a, b| a.id < b.id));
        let refused = |change: fn(&mut State)| {
            let f = fake();
            change(&mut f.0.borrow_mut());
            HallEffect::new(&f).is_err() && f.0.borrow().writes.is_empty()
        };
        assert!(refused(|s| s.id = 1778) && refused(|s| s.version = 0x70) && refused(|s| s.version = 0x207));
    }

    #[test]
    fn travel_and_pairs() {
        let f = fake();
        let mut k = HallEffect::new(&f).unwrap();
        assert_eq!(value(&mut k, "he_travel_1")["31"], json!({ "act": 2.0, "rel": 2.8, "rt": false, "down": 0.5, "up": 0.5 }));
        k.write("he_travel_1", &json!({ "31": { "act": 0.4, "rt": true } })).unwrap();
        // A is slot 9 of this keyboard; only the last packet saves.
        let w = std::mem::take(&mut f.0.borrow_mut().writes);
        assert_eq!(w, [vec![0x65, 0, 0, 9, 0, 0, 0, 0x91, 40, 0, 0, 0], vec![0x65, 7, 0, 9, 1, 0, 0, 0x89, 0x80, 0, 0, 0]]);
        assert_eq!(value(&mut k, "he_travel_1")["31"], json!({ "act": 0.4, "rel": 2.8, "rt": true, "down": 0.5, "up": 0.5 }));

        assert_eq!(value(&mut k, "he_pair_1_1")["on"], false);
        let pair = json!({ "on": true, "a": 33, "b": 31 });
        k.write("he_pair_1_1", &pair).unwrap();
        assert_eq!(value(&mut k, "he_pair_1_1"), pair);
        assert_eq!(value(&mut k, "he_travel_1")["31"]["rt"], true);
        assert!(k.write("he_pair_1_2", &json!({ "on": true, "a": 31, "b": 32 })).is_err());
        k.write("he_pair_1_1", &json!({ "on": true, "a": 31, "b": 32 })).unwrap();
        assert_eq!(f.0.borrow().columns[&7].iter().filter(|m| **m & 0x7f == 7).count(), 2);
        k.write("he_pair_1_1", &json!({ "on": false, "a": 31, "b": 32 })).unwrap();
        assert_eq!(value(&mut k, "he_pair_1_1"), json!({ "on": false, "a": 31, "b": 32 }));
        assert!(f.0.borrow().columns[&9].iter().all(|p| *p == 255) && f.0.borrow().columns[&7][9] == 0x80);

        f.0.borrow_mut().writes.clear();
        // An advanced function is neither shown nor written.
        f.0.borrow_mut().columns.get_mut(&7).unwrap()[9] = 2;
        assert!(value(&mut k, "he_travel_1").get("31").is_none());
        for (id, v) in [("he_travel_1", json!({ "31": { "act": 1 } })), ("he_travel_1", json!({ "32": { "act": 9 } })), ("he_travel_1", json!({ "32": { "x": 1 } })), ("he_travel_0", json!({ "32": { "act": 1 } })), ("he_pair_1_1", json!({ "on": true, "a": 31, "b": 32 })), ("he_pair_1_9", pair)] {
            assert!(k.write(id, &v).is_err(), "{id} {v}");
        }
        assert!(f.0.borrow().writes.is_empty());
    }

    #[test]
    fn functions_and_macros() {
        let f = fake();
        let mut k = HallEffect::new(&f).unwrap();
        assert_eq!(value(&mut k, "he_keymap_1")["31"], json!({ "n": "00000004", "f": "00000000" }));
        k.write("he_keymap_1", &json!({ "31": { "n": "00000906", "f": "0300e900" } })).unwrap();
        // Modifiers go around the key: left Ctrl and left Win with C.
        assert_eq!(f.0.borrow().writes, [vec![0x10, 0, 1, 9, 0, 0, 0, 0xe5, 3, 0, 0xe9, 0], vec![0x0a, 1, 9, 0, 0, 1, 0, 0xea, 0, 0xe0, 6, 0xe3]]);
        assert_eq!(value(&mut k, "he_keymap_1")["31"], json!({ "n": "00000906", "f": "0300e900" }));
        f.0.borrow_mut().keys[0][36..40].copy_from_slice(&[0, 4, 5, 6]);
        assert_eq!(value(&mut k, "he_keymap_1")["31"]["n"], "ff040506");
        f.0.borrow_mut().writes.clear();
        for v in [json!({ "31": { "n": "00000706" } }), json!({ "31": { "n": "00000100" } }), json!({ "31": { "n": "7f000000" } }), json!({ "31": { "x": "00000004" } }), json!({ "0": {} })] {
            assert!(k.write("he_keymap_1", &v).is_err(), "{v}");
        }
        assert!(f.0.borrow().writes.is_empty());

        let list = json!([{ "id": 2, "name": "Hi", "events": [{ "t": "down", "key": 4 }, { "t": "wait", "ms": 20 }, { "t": "up", "key": 4 }, { "t": "wait", "ms": 300 }, { "t": "press", "button": 1 }, { "t": "release", "button": 1 }] }]);
        k.write("he_macros", &list).unwrap();
        assert_eq!(f.0.borrow().macros[256..][..20], [1, 0, 4, 0x94, 4, 0, 0x2c, 1, 0xf0, 0x80, 0, 0, 0xf0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(value(&mut k, "he_macros"), list);
        f.0.borrow_mut().macros[512] = 3;
        let s = k.read().unwrap();
        assert!(s.iter().any(|s| matches!(&s.kind, Kind::Macros { taken, .. } if *taken == [3])));
        assert!(k.write("he_macros", &json!([{ "id": 3, "name": "x", "events": [{ "t": "down", "key": 4 }, { "t": "up", "key": 4 }] }])).is_err());
        k.write("he_macros", &json!([])).unwrap();
        assert!(f.0.borrow().macros[256..512].iter().all(|b| *b == 0) && f.0.borrow().macros[512] == 3);
        let long: Vec<_> = (0..60).flat_map(|_| [Event::Down { key: 4 }, Event::Up { key: 4 }]).collect();
        assert!(encode(&long).is_err() && encode(&[Event::Wait { ms: 1 }]).is_err());
    }

    #[test]
    fn wheel() {
        for b in BOARDS {
            let mut slots: Vec<usize> = controls(b.id).iter().map(|c| c.1).chain(place(b.keys, vec![]).iter().map(|k| k.1)).collect();
            let all = slots.len();
            slots.sort();
            slots.dedup();
            assert!(slots.len() == all && slots.iter().all(|s| *s < SLOTS), "{}", b.name);
        }
        let f = fake();
        {
            // The three slots after the keys in the firmware of the MonsGeek M1 V5 TMR.
            let s = &mut *f.0.borrow_mut();
            s.id = 2949;
            s.keys[0][360..372].copy_from_slice(&[3, 0, 0xe9, 0, 3, 0, 0xea, 0, 10, 14, 0, 0]);
        }
        let mut k = HallEffect::new(&f).unwrap();
        let shown = value(&mut k, "he_keymap_1");
        assert_eq!([&shown["201"]["n"], &shown["202"]["n"], &shown["203"]["n"]], ["0300ea00", "0a0e0000", "0300e900"]);
        assert!(value(&mut k, "he_travel_1").get("201").is_none());
        k.write("he_keymap_1", &json!({ "202": { "n": "0300e200" }, "203": { "f": "03009201" } })).unwrap();
        assert_eq!(f.0.borrow().writes, [vec![0x0a, 1, 92, 0, 0, 1, 0, 0x97, 3, 0, 0xe2, 0], vec![0x10, 0, 1, 90, 0, 0, 0, 0x94, 3, 0, 0x92, 1]]);
        k.write("he_keymap_1", &json!({ "202": { "n": "0a0e0000" } })).unwrap();
        assert_eq!(value(&mut k, "he_keymap_1")["202"]["n"], "0a0e0000");
    }

    #[test]
    fn lights_sleep_and_profile() {
        let f = fake();
        let mut k = HallEffect::new(&f).unwrap();
        assert_eq!(value(&mut k, EFFECT), json!({ "effect": "static", "colors": ["#ff0000"] }));
        for v in [json!({ "effect": "wave-vertical", "speed": 3, "direction": 2 }), json!({ "effect": "ripple-color", "colors": ["#ffffff"], "speed": 1 }), json!({ "effect": "spectrum", "speed": 2 })] {
            k.write(EFFECT, &v).unwrap();
            assert_eq!(value(&mut k, EFFECT), v);
        }
        // On this keyboard 7 is rainbow and 8 one color.
        assert_eq!(f.0.borrow().writes.iter().map(|w| w[1..5].to_vec()).collect::<Vec<_>>(), [[4, 0, 4, 0x37], [5, 4, 4, 8], [3, 2, 4, 7]]);
        k.write(BRIGHTNESS, &json!(50)).unwrap();
        assert_eq!((value(&mut k, BRIGHTNESS), f.0.borrow().light[2]), (json!(50), 2));
        assert!(k.write(EFFECT, &json!({ "effect": "static", "colors": ["#010101"] })).is_err() && k.write(EFFECT, &json!({ "effect": "static" })).is_err());
        assert!(k.write("he_sleep_24", &json!(5)).is_err());
        k.write(PROFILE, &json!(2)).unwrap();
        assert_eq!(value(&mut k, PROFILE), 2);
        assert!(k.write(PROFILE, &json!(3)).is_err());

        f.0.borrow_mut().id = 3431;
        f.0.borrow_mut().version = 0x508;
        f.0.borrow_mut().sleep = [120, 0, 120, 0, 0, 0, 0x90, 1];
        let mut k = HallEffect::new(&f).unwrap();
        k.write("he_sleep_24", &json!(5)).unwrap();
        assert_eq!((value(&mut k, "he_sleep_24"), f.0.borrow().sleep), (json!(5.0), [120, 0, 0x2c, 1, 0, 0, 0x90, 1]));
        assert_eq!(value(&mut k, "he_travel_2")["31"]["act"], 1.0);
        assert!(k.write("he_deep_bt", &json!(20)).is_err() && k.write("he_deep_24", &json!(5)).is_err());
    }

    #[test]
    fn stale_or_short_replies() {
        let f = fake();
        let mut k = HallEffect::new(&f).unwrap();
        f.0.borrow_mut().sleep = [120, 0, 180, 0, 88, 2, 176, 4];
        f.0.borrow_mut().columns.get_mut(&0).unwrap()[9] = 0x8f;
        let normal: Vec<Value> = k.read().unwrap().into_iter().map(|s| s.value).collect();
        f.0.borrow_mut().slow = 3;
        assert_eq!(k.read().unwrap().into_iter().map(|s| s.value).collect::<Vec<_>>(), normal);
        // The profile and the light changed since they were last asked for.
        f.0.borrow_mut().profile = 0;
        assert!(k.write("he_travel_1", &json!({ "31": { "act": 1 } })).is_err());
        k.write(BRIGHTNESS, &json!(25)).unwrap();
        f.0.borrow_mut().light[4..].copy_from_slice(&[1, 2, 3]);
        k.write(BRIGHTNESS, &json!(50)).unwrap();
        assert_eq!(f.0.borrow().light, [1, 2, 2, 8, 1, 2, 3]);
        f.0.borrow_mut().writes.clear();
        f.0.borrow_mut().cut = 1;
        let all = json!({ "31": { "act": 1 } });
        for (id, v) in [("he_travel_0", all), (BRIGHTNESS, json!(25)), ("he_keymap_0", json!({ "31": { "n": "00000005" } })), (MACRO_LIST, json!([])), ("he_pair_0_1", json!({ "on": true, "a": 31, "b": 32 }))] {
            assert!(matches!(k.write(id, &v), Err(Error::Offline)), "{id}");
        }
        assert!(f.0.borrow().writes.is_empty());
    }

    /// Whatever its memory holds, it fails or shows something, and nothing else.
    #[test]
    fn random_memory() {
        let mut x = 1u64;
        let mut dice = move || {
            x = x.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
            (x >> 40) as u8
        };
        for b in BOARDS.iter().cycle().take(4 * BOARDS.len()) {
            let f = fake();
            {
                let s = &mut *f.0.borrow_mut();
                (s.id, s.profile, s.light, s.sleep) = (b.id, dice() % b.profiles, std::array::from_fn(|_| dice()), std::array::from_fn(|_| dice()));
                s.columns.values_mut().flatten().for_each(|v| *v = u16::from_le_bytes([dice(), dice()]));
                s.keys.iter_mut().flatten().chain(&mut s.macros).for_each(|v| *v = dice());
            }
            let mut k = HallEffect::new(&f).unwrap();
            for s in k.read().unwrap() {
                for v in [s.value.clone(), json!(null), json!(-1), json!(1e300), json!({}), json!([[]]), json!(true)] {
                    let _ = k.write(s.id, &v);
                }
            }
        }
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut HallEffect::new(&fake()).unwrap(), &[]);
    }
}
