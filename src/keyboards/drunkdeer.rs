// SPDX-FileCopyrightText: 2026 deerios
// SPDX-FileCopyrightText: 2026 svumo
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! DrunkDeer keyboards. Protocol per DrunkDeerSDK and DrunkDeer Control (both MIT).
//!
//! There are three families: the first ones only tell their switches; those with fine sensors also tell the travel of
//! each key; the newest ones (VID 19F5) give read and write access to their whole memory.

use super::*;
use crate::keys::{Board, board};
use crate::usages::{self as names, MODIFIERS};
use serde_json::Map;

const VID: u16 = 0x352d;
const PIDS: [u16; 14] = [0x2382, 0x2383, 0x2384, 0x2386, 0x2387, 0x238f, 0x2390, 0x2391, 0x2394, 0x23b3, 0x23b4, 0x23b5, 0x23b6, 0x2a08];
const NEW_VID: u16 = 0x19f5;
const NEW: [(u16, &str); 2] = [(0xfb5c, "DrunkDeer A75 Pro"), (ULTRA, "DrunkDeer A75 Ultra")];
const ULTRA: u16 = 0xfb3e;
const REPORT: u8 = 4;
const PROFILES: u8 = 4;

const IDENTITY: [u8; 3] = [0xa0, 2, 0];
const SWITCHES: u8 = 0xb5;
const FINE: u8 = 0xfd;
/// Number for writing, number for asking and that of the reply.
const FINE_POINTS: [(&str, [u8; 3]); 3] = [("act", [1, 1, 8]), ("down", [4, 3, 0x0a]), ("up", [5, 4, 0x0b])];
const FINE_KEYS: usize = 126;

mod area {
    pub const BASE: u8 = 4;
    pub const FUNCTIONS: u8 = 5;
    pub const PUT_FUNCTIONS: u8 = 6;
    pub const FACTORY_KEYS: u8 = 7;
    pub const KEYS: u8 = 8;
    pub const PUT_KEYS: u8 = 9;
    pub const PUT_PROFILE: u8 = 0x0e;
    pub const TRAVEL: u8 = 0xa0;
    pub const PUT_TRAVEL: u8 = 0xa1;
}
const SLOTS: usize = 128;

const RAPID_TRIGGER: &str = "deer_rapid_trigger";
const TURBO: &str = "deer_turbo";
const LAST_WIN: &str = "deer_last_win";
const PROFILE: &str = "deer_profile";
const TRAVEL: &str = "deer_travel_";
const KEYMAP: &str = "deer_keymap_";
/// A key press: modifiers and key follow.
const COMBO: &str = "0010";

/// Switches of the function block: name, label, byte and mask.
const FLAGS: [(&str, &str, usize, u8); 3] = [("deer_win_lock_", "Lock the Windows key", 6, 1), ("deer_alt_tab_", "Lock Alt+Tab", 6, 2), ("deer_alt_f4_", "Lock Alt+F4", 6, 4)];
/// Only on the A75 Pro: on the others the bit has not been checked.
const LAST_WIN_FLAG: (&str, &str, usize, u8) = ("deer_last_win_", "Last Win", 7, 8);
type Choices = (&'static str, &'static str, usize, u8, &'static [(u8, &'static str)]);
const RATE_BYTE: usize = 4;
/// Only on the A75 Ultra.
const CHOICES: [Choices; 2] = [("deer_rate_", "Polling rate", RATE_BYTE, 0x0f, &[(4, "1000 Hz"), (3, "2000 Hz"), (2, "4000 Hz"), (1, "8000 Hz")]), ("deer_debounce_", "Debounce time", 7, 0x60, &[(0, "Low"), (1, "Medium"), (2, "High")])];
const LAST_WIN_HELP: &str = "Between two paired keys, the last one pressed wins. The pairs are set in the DrunkDeer app.";

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let old = d.vendor_id() == VID && PIDS.contains(&d.product_id()) && d.usage_page() == 0xff00;
    let new = d.vendor_id() == NEW_VID && NEW.iter().any(|n| n.0 == d.product_id()) && (d.usage_page(), d.usage()) == (1, 0);
    (old || new).then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    Ok(vec![Box::new(Deer::new(crate::device::open(api, d).map_err(io)?, d.vendor_id(), d.product_id())?)])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    [("A75", Layout::A75), ("A75 Master", Layout::Master), ("X60", Layout::X60)].map(|(n, l)| (n.into(), place(&slots(l)).into_iter().map(|k| k.0).collect())).into()
}

#[cfg(test)]
pub fn ids() -> impl Iterator<Item = (u16, u16)> {
    PIDS.iter().map(|p| (VID, *p)).chain(NEW.iter().map(|n| (NEW_VID, n.0)))
}

#[cfg(test)]
pub fn count() -> usize {
    MODELS.len() + NEW.len()
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    let model = MODELS.get(i);
    let ultra = i == MODELS.len() + 1;
    Box::new(Deer { io: port, name: String::new(), id: String::new(), size: if model.is_some() { 63 } else { 64 }, ultra, model })
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    // The old ones say which model they are, not their USB id.
    let old = PIDS.into_iter().flat_map(|p| MODELS.iter().map(move |m| (p, m))).map(|(p, m)| {
        let extra = [(m.turbo, "deer_turbo"), (m.fine.is_some(), "travel"), (m.memory, "profile"), (m.memory, "game")];
        (VID, p, format!("DrunkDeer {}", m.name), ["rapid", "pair"].into_iter().chain(extra.into_iter().filter(|e| e.0).map(|e| e.1)).collect())
    });
    old.chain(NEW.into_iter().map(|(pid, name)| {
        let own: &[&str] = if pid == ULTRA { &["rate", "debounce"] } else { &["pair"] };
        (NEW_VID, pid, name.into(), [&["profile", "game", "travel", "rapid", "keymap"], own].concat())
    }))
}

struct Model {
    id: [u8; 3],
    name: &'static str,
    turbo: bool,
    /// Lets you read its function block.
    memory: bool,
    fine: Option<Layout>,
}

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    A75,
    Master,
    X60,
}

#[rustfmt::skip]
const MODELS: [Model; 19] = [
    model([0x0b, 4, 1], "A75", true), model([0x0b, 1, 1], "A75", true), model([0x0b, 4, 2], "A75", true), model([0x0b, 4, 3], "A75 Pro", true),
    model([0x0b, 4, 5], "G75", false), model([0x0b, 4, 7], "G75", false), model([0x0b, 2, 1], "G65", false), model([0x0f, 1, 1], "G65", false),
    model([0x0b, 2, 2], "G65", false), model([0x0b, 2, 5], "G65 Lite", false), model([0x0b, 3, 1], "G60", false), model([0x0b, 3, 2], "G60", false),
    memory([0x0b, 2, 3], "G65", None), memory([0x0b, 0x10, 1], "G65", None), memory([0x0b, 0x12, 1], "G65", None), memory([0x0b, 3, 3], "G60", None),
    memory([0x0b, 4, 4], "A75 Ultra", Some(Layout::A75)), memory([0x0b, 5, 4], "A75 Master", Some(Layout::Master)), memory([0x0b, 6, 5], "X60", Some(Layout::X60)),
];

const fn model(id: [u8; 3], name: &'static str, turbo: bool) -> Model {
    Model { id, name, turbo, memory: false, fine: None }
}
const fn memory(id: [u8; 3], name: &'static str, fine: Option<Layout>) -> Model {
    Model { id, name, turbo: true, memory: true, fine }
}

/// Usages of the keys that follow each other from a slot.
#[rustfmt::skip]
const COMMON: [(u8, &[u8]); 11] = [
    (0, &[0x29]), (22, &[0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a]), (42, &[0x2b, 0x14, 0x1a, 8, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31]),
    (63, &[0x39, 4, 0x16, 7, 9, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34]), (76, &[0x28]), (84, &[0xe1, 0x64, 0x1d, 0x1b, 6, 0x19, 5, 0x11, 0x10, 0x36, 0x37, 0x38]), (97, &[0xe5, 0x52]),
    (105, &[0xe0, 0xe3, 0xe2]), (111, &[0x2c]), (115, &[0xe6]), (119, &[0x50, 0x51, 0x4f]),
];
const NOT_X60: [(u8, &[u8]); 6] = [(2, &[0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45]), (21, &[0x35]), (57, &[0x4b]), (78, &[0x4e]), (99, &[0x4d]), (117, &[0x65])];

fn slots(l: Layout) -> Vec<(usize, u8)> {
    let mut parts = COMMON.to_vec();
    parts.push((14, &[0x4c]));
    if l != Layout::X60 {
        parts.extend(NOT_X60);
    }
    if l == Layout::A75 {
        parts.push((36, &[0x4a]));
    }
    parts.into_iter().flat_map(|(first, all)| (first as usize..).zip(all.iter().copied())).collect()
}

/// The keys of a full layout the keyboard has, with their slot.
fn place(slots: &[(usize, u8)]) -> Vec<(Key, usize)> {
    keys::arranged(board(Board::Tkl).into_iter().filter_map(|k| Some((slots.iter().find(|(_, u)| usages(k.id).contains(u))?.0, k)).map(|(s, k)| (k, s))).collect(), None)
}

/// Usage a memory entry presses, if it presses just one.
fn usage(e: &[u8]) -> Option<u8> {
    match e {
        [0x10, 0, key] if *key != 0 => Some(*key),
        [0x10, mods, 0] if mods.count_ones() == 1 => Some(MODIFIERS + mods.trailing_zeros() as u8),
        _ => None,
    }
}

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, e: [u8; 3]| out.push(Action { group, label, value: text(&e) });
    add("Special", "Off".into(), [0; 3]);
    for u in names::all() {
        let mods = u.key >= MODIFIERS;
        add(u.group, u.label, if mods { [0x10, 1 << (u.key - MODIFIERS), 0] } else { [0x10, 0, u.key] });
    }
    for (u, l) in [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop")] {
        add("Media", l.into(), [0x30, u, 0]);
    }
    for (b, l) in [(1, "Left click"), (2, "Right click"), (4, "Middle click"), (16, "Back"), (8, "Forward")] {
        add("Mouse", l.into(), [0x20, b, 0]);
    }
    for (n, l) in [(1, "Scroll up"), (0xff, "Scroll down")] {
        add("Mouse", l.into(), [0x21, 0, n]);
    }
    out
}

fn text(e: &[u8]) -> String {
    e.iter().fold("00".into(), |s, b| format!("{s}{b:02x}"))
}

fn parse(s: &str, known: &[Action]) -> Option<[u8; 3]> {
    // Never written: it is not offered, but it has to be possible to go back to it.
    if s == text(&[0xff; 3]) {
        return Some([0xff; 3]);
    }
    let key = s.strip_prefix(COMBO).filter(|c| c.len() == 4 && c.is_ascii()).map(|c| format!("{COMBO}00{}", &c[2..]));
    if !known.iter().any(|a| a.value == s || Some(&a.value) == key.as_ref()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    Some([n[1], n[2], n[3]])
}

/// Hundredths of a millimeter, stored in 9 bits minus one.
fn depth(r: &[u8], at: usize) -> f64 {
    (u16::from_le_bytes([r[at], r[at + 1] & 1]) + 1) as f64 / 100.0
}

fn put_depth(r: &mut [u8], at: usize, mm: f64) {
    let [low, high] = ((mm * 100.0).round() as u16 - 1).to_le_bytes();
    r[at] = low;
    r[at + 1] = r[at + 1] & !1 | high;
}

struct Deer<P: Port> {
    io: P,
    name: String,
    id: String,
    /// Payload of its reports.
    size: usize,
    ultra: bool,
    /// `None` on the newest ones.
    model: Option<&'static Model>,
}

impl<P: Port> Deer<P> {
    fn new(io: P, vid: u16, pid: u16) -> Result<Self> {
        let new = NEW.iter().find(|n| (NEW_VID, n.0) == (vid, pid));
        let mut deer = Deer { io, name: String::new(), id: format!("{vid:04x}-{pid:04x}"), size: if new.is_some() { 64 } else { 63 }, ultra: pid == ULTRA, model: None };
        if let Some((_, name)) = new {
            deer.name = name.to_string();
            deer.profile()?;
            return Ok(deer);
        }
        let r = deer.identity()?;
        let Some(m) = MODELS.iter().find(|m| r[4..7] == m.id) else { return Err(Error::Rejected("unknown model".into())) };
        deer.name = format!("DrunkDeer {}", m.name);
        deer.model = Some(m);
        Ok(deer)
    }

    fn send(&self, data: &[u8]) -> Result<()> {
        self.io.write(&[&[REPORT], data, &vec![0; self.size - data.len()][..]].concat())
    }

    /// Next report, without its number, and how much of it arrived.
    fn next(&self) -> Result<Option<([u8; 64], usize)>> {
        let mut b = [0; 65];
        let n = self.io.read(&mut b, 500)?;
        let from = usize::from(b[0] == REPORT);
        let mut out = [0; 64];
        out.copy_from_slice(&b[from..from + 64]);
        Ok((n > 0).then(|| (out, n.saturating_sub(from))))
    }

    /// Replies shorter than `need` are discarded: the missing bytes would pass for zeros.
    fn ask(&self, data: &[u8], need: usize, fits: impl Fn(&[u8]) -> bool) -> Result<[u8; 64]> {
        for _ in 0..3 {
            drain(&self.io)?;
            self.send(data)?;
            for _ in 0..16 {
                match self.next()? {
                    None => break,
                    Some((r, n)) if n >= need && fits(&r) => return Ok(r),
                    Some(_) => {}
                }
            }
        }
        Err(Error::Offline)
    }

    fn identity(&self) -> Result<[u8; 64]> {
        self.ask(&IDENTITY, 31, |r| r.starts_with(&IDENTITY))
    }

    /// Turbo, Rapid Trigger, Last Win and automatic match: they are all written together.
    fn switches(&self) -> Result<[u8; 4]> {
        let r = self.identity()?;
        let s = [r[15], r[16], r[19], r[30]];
        if s[0] > 1 || s[1] > 1 || s[2] > 3 || s[3] > 1 { Err(Error::Rejected("unknown response".into())) } else { Ok(s) }
    }

    fn put_switches(&self, [turbo, rapid, last, matching]: [u8; 4]) -> Result<()> {
        self.ask(&[SWITCHES, 0, 0x1e, 1, 0, 0, 1, turbo, rapid, 0, last, matching], 1, |r| r[0] == SWITCHES).map(drop)
    }

    fn fine(&self, ask: u8, reply: u8) -> Result<Vec<u16>> {
        drain(&self.io)?;
        self.send(&[FINE, 7, ask])?;
        let mut parts: [Option<[u8; 64]>; 5] = [None; 5];
        for _ in 0..32 {
            let Some((r, n)) = self.next()? else { break };
            if n >= 63 && r[..2] == [FINE, reply] && r[2] < 5 {
                parts[r[2] as usize] = Some(r);
            }
            if parts.iter().all(Option::is_some) {
                return Ok(parts.iter().flatten().flat_map(|r| r[3..63].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]]))).take(FINE_KEYS).collect());
            }
        }
        Err(Error::Offline)
    }

    fn put_fine(&self, order: u8, values: &[u16]) -> Result<()> {
        for (n, part) in (0..).zip(values.chunks(30)) {
            let mut b = vec![FINE, order, n];
            b.extend(part.iter().flat_map(|v| v.to_le_bytes()));
            // Number 6 is the live travel.
            self.ask(&b, 2, |r| r[0] == FINE && r[1] != 6)?;
        }
        Ok(())
    }

    /// Data bytes per memory packet, after its 8-byte header.
    fn part(&self) -> usize {
        self.size - 8
    }

    fn load(&self, area: u8, at: usize, len: usize) -> Result<Vec<u8>> {
        let mut out = vec![];
        for from in (0..len).step_by(self.part()) {
            let n = (len - from).min(self.part());
            let [lo, hi] = ((at + from) as u16).to_le_bytes();
            let sum = (n as u8).wrapping_add(lo).wrapping_add(hi);
            let r = self.ask(&[0x55, area, 0, sum, n as u8, lo, hi], 8 + n, |r| r[..3] == [0xaa, area, 0] && r[4..7] == [n as u8, lo, hi])?;
            out.extend(&r[8..8 + n]);
        }
        Ok(out)
    }

    fn store(&self, area: u8, at: usize, data: &[u8]) -> Result<()> {
        let parts = data.chunks(self.part());
        let last = parts.len() - 1;
        for (i, part) in parts.enumerate() {
            let [lo, hi] = ((at + self.part() * i) as u16).to_le_bytes();
            let mut b = vec![part.len() as u8, lo, hi, u8::from(i == last)];
            b.extend(part);
            let sum = b.iter().fold(0u8, |s, x| s.wrapping_add(*x));
            // Not repeated by hand if the reply is lost: the same data in the same place changes nothing.
            self.ask(&[&[0x55, area, 0, sum][..], &b].concat(), 7, |r| r[..3] == [0xaa, area, 0] && r[4..7] == b[..3])?;
        }
        Ok(())
    }

    fn profile(&self) -> Result<u8> {
        let p = self.load(area::BASE, 0, 32)?[0];
        if p < PROFILES { Ok(p) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn flags(&self) -> Vec<(&'static str, &'static str, usize, u8)> {
        let last = (self.model.is_none() && !self.ultra).then_some(LAST_WIN_FLAG);
        FLAGS.into_iter().chain(last).collect()
    }

    fn choices(&self) -> &'static [Choices] {
        if self.model.is_none() && self.ultra { &CHOICES } else { &[] }
    }

    /// Settings of the active profile. Their names carry it, so what was saved for one is never written to another.
    fn read_profile(&self, p: u8, out: &mut Vec<Setting>) -> Result<()> {
        let mut s = |id: String, group, label: &str, kind, value, help| out.push(Setting { id: intern(&id), group, label: label.into(), kind, value, help });
        let options = (0..PROFILES).map(|n| opt(n, format!("Profile {}", n + 1))).collect();
        s(PROFILE.into(), "Keyboard memory", "Active onboard profile", Kind::Choice { options }, json!(p), "");
        let block = self.load(area::FUNCTIONS, 64 * p as usize, 64)?;
        for (id, label, byte, mask) in self.flags() {
            let last = mask == LAST_WIN_FLAG.3;
            s(format!("{id}{p}"), if last { "Keys" } else { "Game mode" }, label, Kind::Toggle, json!(block[byte] & mask != 0), if last { LAST_WIN_HELP } else { "" });
        }
        for (id, label, byte, mask, options) in self.choices() {
            let v = (block[*byte] & mask) >> mask.trailing_zeros();
            // A value out of the list is not shown: it could not be put back.
            if options.iter().any(|o| o.0 == v) {
                s(format!("{id}{p}"), "Performance", label, Kind::Choice { options: options.iter().map(|(v, l)| opt(*v, *l)).collect() }, json!(v), "");
            }
        }
        Ok(())
    }

    fn put_block(&self, p: u8, byte: usize, mask: u8, value: u8) -> Result<()> {
        let at = 64 * p as usize;
        let mut block = self.load(area::FUNCTIONS, at, 64)?;
        let new = block[byte] & !mask | value;
        if byte != RATE_BYTE {
            block[byte] = new;
            return self.store(area::PUT_FUNCTIONS, at, &block);
        }
        if new == block[byte] {
            return Ok(());
        }
        block[byte] = new;
        // It reconnects to apply it, sometimes without answering: in one piece, and only an old value read back is a failure.
        let sent = self.store(area::PUT_FUNCTIONS, at + byte, &block[byte..byte + 4]);
        if sent.is_err() && self.load(area::FUNCTIONS, at, 64).is_ok_and(|b| b[byte] != new) { sent } else { Ok(()) }
    }

    /// Keys of the newest ones, where each keyboard has its own order.
    fn placed(&self, p: u8) -> Result<Vec<(Key, usize)>> {
        let factory = self.load(area::FACTORY_KEYS, 2048 * p as usize, 3 * SLOTS)?;
        let slots: Vec<(usize, u8)> = factory.chunks(3).enumerate().filter_map(|(i, e)| Some((i, usage(e)?))).collect();
        Ok(place(&slots))
    }

    fn records(&self, p: u8) -> Result<Vec<u8>> {
        self.load(area::TRAVEL, 1024 * p as usize, 8 * SLOTS)
    }

    fn read_memory(&self, p: u8, out: &mut Vec<Setting>) -> Result<()> {
        let keys = self.placed(p)?;
        let records = self.records(p)?;
        let (mut sensors, mut value) = (vec![], Map::new());
        for (k, slot) in &keys {
            let r = &records[8 * slot..][..8];
            // Modes other than Rapid Trigger and none belong to advanced functions.
            if r[0] >> 4 == 0x0a && r[1] & 0x0f <= 1 {
                sensors.push(k.clone());
                value.insert(k.id.to_string(), json!({ "act": depth(r, 2), "rt": r[1] & 0x0f == 1, "down": depth(r, 4), "up": depth(r, 6) }));
            }
        }
        out.push(Setting { id: intern(&format!("{TRAVEL}{p}")), group: "Keys", label: "Actuation and Rapid Trigger".into(), kind: Kind::KeyTravel { keys: sensors, max: 3.3 }, value: value.into(), help: "" });
        let [normal, held] = self.entries(p)?;
        let value: Map<_, _> = keys.iter().map(|(k, s)| (k.id.to_string(), json!({ "n": text(&normal[3 * s..][..3]), "f": text(&held[3 * s..][..3]) }))).collect();
        let kind = Kind::KeyMap { keys: keys.into_iter().map(|k| k.0).collect(), actions: actions(), layers: vec!["Normal", "With Fn"], combo: COMBO };
        out.push(Setting { id: intern(&format!("{KEYMAP}{p}")), group: "Keys", label: "Key assignments".into(), kind, value: value.into(), help: "" });
        Ok(())
    }

    fn entries(&self, p: u8) -> Result<[Vec<u8>; 2]> {
        let layer = |l: usize| self.load(area::KEYS, 2048 * p as usize + 512 * l, 3 * SLOTS);
        Ok([layer(0)?, layer(1)?])
    }

    fn put_travel(&self, p: u8, v: &Value) -> Result<()> {
        let keys = self.placed(p)?;
        let records = self.records(p)?;
        let mut out = vec![];
        for (slot, fields) in changes(&keys, v)? {
            let old = &records[8 * slot..][..8];
            if old[0] >> 4 != 0x0a || old[1] & 0x0f > 1 {
                return invalid("unknown key");
            }
            let mut r = old.to_vec();
            for (f, v) in fields {
                match f.as_str() {
                    "act" => put_depth(&mut r, 2, number(v, 0.1, 3.3)?),
                    "down" => put_depth(&mut r, 4, number(v, 0.01, 3.1)?),
                    "up" => put_depth(&mut r, 6, number(v, 0.01, 3.1)?),
                    "rt" => r[1] = r[1] & 0xf0 | u8::from(v.as_bool().ok_or(Error::Invalid("rt must be true or false".into()))?),
                    _ => return invalid("unknown field"),
                }
            }
            if r != old {
                out.push((slot, r));
            }
        }
        out.iter().try_for_each(|(slot, r)| self.store(area::PUT_TRAVEL, 1024 * p as usize + 8 * slot, r))
    }

    fn put_keys(&self, p: u8, v: &Value) -> Result<()> {
        let keys = self.placed(p)?;
        let now = self.entries(p)?;
        let known = actions();
        let mut out = vec![];
        for (slot, layers) in changes(&keys, v)? {
            for (layer, v) in layers {
                let Some(l) = ["n", "f"].iter().position(|n| n == layer) else { return invalid("unknown layer") };
                if *v != text(&now[l][3 * slot..][..3]) {
                    let Some(e) = v.as_str().and_then(|s| parse(s, &known)) else { return invalid("unknown function") };
                    if parse(&text(&now[l][3 * slot..][..3]), &known).is_none() {
                        return invalid("that key has a function from another program that could not be restored");
                    }
                    out.push((2048 * p as usize + 512 * l + 3 * slot, e));
                }
            }
        }
        out.iter().try_for_each(|(at, e)| self.store(area::PUT_KEYS, *at, e))
    }

    fn put_fine_travel(&self, layout: Layout, v: &Value) -> Result<()> {
        let keys = place(&slots(layout));
        let changes = changes(&keys, v)?;
        if changes.iter().any(|(_, fields)| fields.keys().any(|k| FINE_POINTS.iter().all(|f| f.0 != k))) {
            return invalid("unknown field");
        }
        let mut out = vec![];
        for (field, [write, ask, reply]) in FINE_POINTS {
            let mut new = vec![];
            for (slot, fields) in &changes {
                if let Some(v) = fields.get(field) {
                    let (min, max) = if field == "act" { (0.2, 3.3) } else { (0.01, 2.0) };
                    new.push((*slot, (number(v, min, max)? * 200.0).round() as u16));
                }
            }
            if new.is_empty() {
                continue;
            }
            let mut all = self.fine(ask, reply)?;
            let before = all.clone();
            new.iter().for_each(|(slot, v)| all[*slot] = *v);
            if all != before {
                out.push((write, all));
            }
        }
        out.iter().try_for_each(|(write, all)| self.put_fine(*write, all))
    }
}

/// Slot of each key to change and its fields.
pub(super) fn changes<'a>(keys: &[(Key, usize)], v: &'a Value) -> Result<Vec<(usize, &'a Map<String, Value>)>> {
    let Some(all) = v.as_object() else { return invalid("expected an object") };
    all.iter()
        .map(|(id, fields)| {
            let Some((_, slot)) = keys.iter().find(|(k, _)| k.id.to_string() == *id) else { return invalid("unknown key") };
            fields.as_object().map_or_else(|| invalid("expected one object per key"), |f| Ok((*slot, f)))
        })
        .collect()
}

impl<P: Port> Driver for Deer<P> {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = vec![];
        let p = if self.model.is_none_or(|m| m.memory) { Some(self.profile()?) } else { None };
        if let Some(p) = p {
            self.read_profile(p, &mut out)?;
        }
        if let Some(m) = self.model {
            let [turbo, rapid, last, _] = self.switches()?;
            let mut s = |id, label: &str, kind, value, help| out.push(Setting { id, group: "Keys", label: label.into(), kind, value, help });
            s(RAPID_TRIGGER, "Rapid Trigger", Kind::Toggle, json!(rapid == 1), "");
            s(LAST_WIN, "Last Win", Kind::Toggle, json!(last & 1 == 1), LAST_WIN_HELP);
            if m.turbo {
                s(TURBO, "Turbo", Kind::Toggle, json!(turbo == 1), "Holding a key repeats it very quickly.");
            }
            if let Some(layout) = m.fine {
                let keys = place(&slots(layout));
                let points = FINE_POINTS.iter().map(|(f, [_, ask, reply])| Ok((*f, self.fine(*ask, *reply)?))).collect::<Result<Vec<_>>>()?;
                let value: Map<_, _> = keys.iter().map(|(k, slot)| (k.id.to_string(), points.iter().map(|(f, v)| (f.to_string(), json!(v[*slot] as f64 / 200.0))).collect::<Map<_, _>>().into())).collect();
                s("deer_travel", "Actuation and Rapid Trigger", Kind::KeyTravel { keys: keys.into_iter().map(|k| k.0).collect(), max: 3.3 }, value.into(), "");
            }
        }
        if let (Some(p), None) = (p, self.model) {
            self.read_memory(p, &mut out)?;
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some(m) = self.model
            && let Some(at) = [TURBO, RAPID_TRIGGER, LAST_WIN].iter().position(|s| *s == id && (m.turbo || id != TURBO))
        {
            let Some(on) = v.as_bool() else { return invalid("expected true or false") };
            let mut s = self.switches()?;
            s[at] = s[at] & !1 | u8::from(on);
            return self.put_switches(s);
        }
        if let Some(Model { fine: Some(layout), .. }) = self.model
            && id == "deer_travel"
        {
            return self.put_fine_travel(*layout, v);
        }
        if self.model.is_some_and(|m| !m.memory) {
            return invalid("unknown setting");
        }
        if id == PROFILE {
            return self.store(area::PUT_PROFILE, 0, &[whole(v, 0, PROFILES - 1)?]);
        }
        let p = self.profile()?;
        let is = |name: &str| id.strip_prefix(name) == Some(&p.to_string());
        if let Some((_, _, byte, mask)) = self.flags().into_iter().find(|f| is(f.0)) {
            let Some(on) = v.as_bool() else { return invalid("expected true or false") };
            return self.put_block(p, byte, mask, if on { mask } else { 0 });
        }
        if let Some((_, _, byte, mask, options)) = self.choices().iter().find(|c| is(c.0)) {
            let n = whole(v, 0, 15)?;
            return if options.iter().any(|o| o.0 == n) { self.put_block(p, *byte, *mask, n << mask.trailing_zeros()) } else { invalid("unknown option") };
        }
        match self.model {
            None if is(TRAVEL) => self.put_travel(p, v),
            None if is(KEYMAP) => self.put_keys(p, v),
            _ => invalid("unknown setting"),
        }
    }

    fn stored(&self, id: &str) -> bool {
        id == PROFILE
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }
    /// These orders carry no profile number: the source calls them global.
    fn per_profile(&self, id: &str) -> bool {
        ![TURBO, RAPID_TRIGGER, LAST_WIN, "deer_travel"].contains(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::{HashMap, VecDeque};

    struct State {
        identity: [u8; 64],
        fine: [Vec<u16>; 3],
        areas: HashMap<u8, Vec<u8>>,
        inbox: VecDeque<Vec<u8>>,
        writes: Vec<Vec<u8>>,
        /// Bytes missing from each memory reply.
        cut: usize,
        /// Leaves when its settings change.
        leaves: bool,
        gone: bool,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, data: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            if s.gone {
                return Err(Error::Offline);
            }
            assert!(data[0] == 4 && (data.len() == 64 || data[1] == 0x55 && data.len() == 65));
            let b = &data[1..];
            let mut reply = |mut r: Vec<u8>| {
                r.resize(64, 0);
                s.inbox.push_back([&[4], &r[..63]].concat());
            };
            match b[0] {
                0xa0 => reply(s.identity.to_vec()),
                0xb5 => {
                    (s.identity[15], s.identity[16], s.identity[19], s.identity[30]) = (b[7], b[8], b[10], b[11]);
                    s.writes.push(b.to_vec());
                    reply(vec![0xb5]);
                }
                0xfd if b[1] == 7 => {
                    let i = [1, 3, 4].iter().position(|n| *n == b[2]).unwrap();
                    reply(vec![0xfd, 6, 9, 9]);
                    for n in [1, 0, 2, 3, 4] {
                        let part = s.fine[i][30 * n..].iter().take(30).flat_map(|v| v.to_le_bytes());
                        reply([0xfd, [8, 10, 11][i], n as u8].into_iter().chain(part).collect());
                    }
                }
                0xfd => {
                    let i = [1, 4, 5].iter().position(|n| *n == b[1]).unwrap();
                    for (k, c) in b[3..63].chunks(2).enumerate().take_while(|(k, _)| 30 * b[2] as usize + k < 126) {
                        s.fine[i][30 * b[2] as usize + k] = u16::from_le_bytes([c[0], c[1]]);
                    }
                    s.writes.push(b.to_vec());
                    reply(vec![0xfd, b[1]]);
                }
                0x55 => {
                    let (n, at) = (b[4] as usize, b[5] as usize | (b[6] as usize) << 8);
                    assert!(8 + n <= b.len(), "does not fit in the report");
                    let target = match b[1] { 6 => 5, 9 => 8, 14 => 4, 0xa1 => 0xa0, x => x };
                    let reading = target == b[1];
                    assert_eq!(b[3], b[4..if reading { 7 } else { 8 + n }].iter().fold(0u8, |s, x| s.wrapping_add(*x)));
                    let mut r = vec![0xaa, b[1], 0, 0, b[4], b[5], b[6], 0];
                    let area = &mut s.areas.get_mut(&target).unwrap()[at..at + n];
                    if reading {
                        r.extend(&*area);
                    } else {
                        area.copy_from_slice(&b[8..8 + n]);
                        s.writes.push(b[..8 + n].to_vec());
                        if s.leaves {
                            s.gone = true;
                            return Ok(());
                        }
                    }
                    r.resize(b.len(), 0);
                    r.truncate(b.len() - s.cut);
                    // The older ones number their reports.
                    s.inbox.push_back(if data.len() == 64 { [&[4], &r[..]].concat() } else { r });
                }
                _ => panic!("{b:02x?}"),
            }
            Ok(())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, buf: &mut [u8], _: i32) -> Result<usize> {
            let Some(r) = self.0.borrow_mut().inbox.pop_front() else { return Ok(0) };
            buf[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
    }

    fn fake(id: [u8; 3]) -> Fake {
        let mut identity = [0; 64];
        identity[..7].copy_from_slice(&[0xa0, 2, 0, 0, id[0], id[1], id[2]]);
        (identity[16], identity[19]) = (1, 2);
        let mut keys = vec![0xff; 8192];
        // Its own order: A in slot 37, Ctrl in slot 0.
        keys[2048 + 3 * 37..][..3].copy_from_slice(&[0x10, 0, 4]);
        keys[2048..][..3].copy_from_slice(&[0x10, 1, 0]);
        let travel = [0xa0, 1, 74, 0, 24, 6, 24, 0].repeat(4 * SLOTS);
        let mut base = vec![0; 32];
        base[0] = 1;
        let areas = HashMap::from([(4, base), (5, vec![0; 256]), (7, keys.clone()), (8, keys), (0xa0, travel)]);
        Fake(RefCell::new(State { identity, fine: [vec![400; 126], vec![40; 126], vec![60; 126]], areas, inbox: VecDeque::new(), writes: vec![], cut: 0, leaves: false, gone: false }))
    }

    fn value(d: &mut impl Driver, id: &str) -> Value {
        d.read().unwrap().into_iter().find(|s| s.id == id).unwrap_or_else(|| panic!("{id}")).value
    }

    #[test]
    fn switches() {
        let f = fake([0x0b, 4, 1]);
        let mut d = Deer::new(&f, VID, 0x2382).unwrap();
        assert_eq!((d.name(), d.read().unwrap().len()), ("DrunkDeer A75".into(), 3));
        d.write(LAST_WIN, &json!(true)).unwrap();
        d.write(TURBO, &json!(true)).unwrap();
        d.write(RAPID_TRIGGER, &json!(false)).unwrap();
        assert_eq!(f.0.borrow().writes[2][..12], [0xb5, 0, 0x1e, 1, 0, 0, 1, 1, 0, 0, 3, 0]);
        assert_eq!((value(&mut d, LAST_WIN), value(&mut d, RAPID_TRIGGER)), (json!(true), json!(false)));
        for (id, v) in [(TURBO, json!(1)), (PROFILE, json!(1)), ("deer_travel", json!({}))] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id}");
        }
        f.0.borrow_mut().identity[15] = 9;
        assert!(d.read().is_err() && d.write(TURBO, &json!(false)).is_err());
        assert!(Deer::new(&fake([1, 2, 3]), VID, 0x2382).is_err());
    }

    #[test]
    fn fine_travel() {
        let f = fake([0x0b, 5, 4]);
        let mut d = Deer::new(&f, VID, 0x2387).unwrap();
        assert_eq!(value(&mut d, "deer_travel")["31"], json!({"act": 2.0, "down": 0.2, "up": 0.3}));
        d.write("deer_travel", &json!({"31": {"act": 1.5, "up": 0.3}})).unwrap();
        assert_eq!((f.0.borrow().writes.len(), f.0.borrow().fine[0][64], f.0.borrow().fine[0][65]), (5, 300, 400));
        for v in [json!({"31": {"act": 0.1}}), json!({"31": {"rt": true}}), json!({"31": {"down": 2.1}}), json!({"999": {}}), json!(1)] {
            assert!(matches!(d.write("deer_travel", &v), Err(Error::Invalid(_))), "{v}");
        }
        assert_eq!(f.0.borrow().writes.len(), 5);
        assert_eq!([Layout::A75, Layout::Master, Layout::X60].map(|l| (slots(l).len(), place(&slots(l)).len())), [(82, 82), (81, 81), (64, 64)]);
    }

    #[test]
    fn memory_of_the_newest() {
        let f = fake([0; 3]);
        let mut d = Deer::new(&f, NEW_VID, 0xfb5c).unwrap();
        assert_eq!(value(&mut d, "deer_travel_1"), json!({"31": {"act": 0.75, "rt": true, "down": 0.25, "up": 0.25}, "58": {"act": 0.75, "rt": true, "down": 0.25, "up": 0.25}}));
        d.write("deer_travel_1", &json!({"31": {"act": 3.3, "rt": false, "down": 0.01}})).unwrap();
        assert_eq!(f.0.borrow().writes[0], [0x55, 0xa1, 0, 0x3e, 8, 0x28, 5, 1, 0xa0, 0, 0x49, 1, 0, 6, 24, 0]);
        d.write("deer_keymap_1", &json!({"31": {"n": "00100205", "f": "0030e900"}, "58": {"n": "00100100"}})).unwrap();
        assert_eq!(value(&mut d, "deer_keymap_1")["31"], json!({"n": "00100205", "f": "0030e900"}));
        assert_eq!(f.0.borrow().writes.len(), 3);
        d.write("deer_alt_f4_1", &json!(true)).unwrap();
        d.write("deer_last_win_1", &json!(true)).unwrap();
        assert_eq!(f.0.borrow().areas[&5][70..72], [4, 8]);
        for (id, v) in [("deer_travel_0", json!({})), ("deer_rate_1", json!(1)), ("deer_keymap_1", json!({"31": {"n": "00100000"}})), ("deer_keymap_1", json!({"31": {"n": "00940000"}})), ("deer_profile", json!(4))] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        d.write(PROFILE, &json!(0)).unwrap();
        assert_eq!(value(&mut d, PROFILE), json!(0));
        let mut ultra = Deer::new(&f, NEW_VID, ULTRA).unwrap();
        ultra.write("deer_debounce_0", &json!(2)).unwrap();
        assert_eq!(value(&mut ultra, "deer_debounce_0"), json!(2));
        assert_eq!(f.0.borrow().areas[&5][7], 0x40);
        f.0.borrow_mut().leaves = true;
        ultra.write("deer_rate_0", &json!(4)).unwrap();
        assert_eq!(f.0.borrow().writes.last().unwrap()[..], [0x55, 6, 0, 0x4d, 4, 4, 0, 1, 4, 0, 0, 0x40]);
        let known = actions();
        assert!(known.iter().all(|a| parse(&a.value, &known).is_some_and(|e| text(&e) == a.value)) && parse("0010ñ4", &known).is_none());
    }

    #[test]
    fn memory_of_the_older() {
        let f = fake([0x0b, 0x12, 1]);
        let mut d = Deer::new(&f, VID, 0x2382).unwrap();
        assert_eq!(d.read().unwrap()[0].id, PROFILE);
        // What is common to all the profiles is what has no profile in its name.
        assert!(d.read().unwrap().iter().skip(1).all(|s| d.per_profile(s.id) == s.id.ends_with(char::is_numeric)));
        let block: Vec<u8> = (0..64).collect();
        f.0.borrow_mut().areas.get_mut(&5).unwrap()[64..128].copy_from_slice(&block);
        d.write("deer_alt_f4_1", &json!(true)).unwrap();
        assert_eq!(value(&mut d, "deer_alt_f4_1"), json!(true));
        let expected = |i: usize| if i == 6 { 6 | 4 } else { i as u8 };
        assert!(f.0.borrow().areas[&5][64..128].iter().enumerate().all(|(i, b)| *b == expected(i)));
        assert_eq!(f.0.borrow().writes.iter().map(|w| (w[4], w[5], w[7])).collect::<Vec<_>>(), [(55, 64, 0), (9, 119, 1)]);
        // One byte short, it writes nothing.
        f.0.borrow_mut().cut = 1;
        assert!(d.write("deer_alt_f4_1", &json!(false)).is_err() && f.0.borrow().writes.len() == 2);
    }

    /// Whatever its memory holds, it fails or shows something, and nothing else.
    #[test]
    fn random_memory() {
        let mut x = 1u64;
        let mut dice = move || {
            x = x.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
            (x >> 40) as u8
        };
        for round in 0..50 {
            let f = fake([0; 3]);
            f.0.borrow_mut().areas.values_mut().flatten().for_each(|v| *v = dice());
            f.0.borrow_mut().areas.get_mut(&4).unwrap()[0] = round % PROFILES;
            let mut k = Deer::new(&f, NEW_VID, NEW[round as usize % 2].0).unwrap();
            for s in k.read().unwrap() {
                for v in [s.value.clone(), json!(null), json!(-1), json!(1e300), json!({}), json!([[]]), json!(true)] {
                    let _ = k.write(s.id, &v);
                }
            }
        }
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut Deer::new(&fake([0x0b, 4, 1]), VID, 0x2382).unwrap(), &[]);
        crate::fuzz::contract(&mut Deer::new(&fake([0; 3]), NEW_VID, 0xfb5c).unwrap(), &[]);
    }
}
