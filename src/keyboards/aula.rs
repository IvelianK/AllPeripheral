// SPDX-FileCopyrightText: 2026 Marcos Rios
// SPDX-FileCopyrightText: 2026 AULA F87 Pro for Linux contributors
// SPDX-FileCopyrightText: 2026 Roman (GX87 Studio)
// SPDX-FileCopyrightText: 2026 aipno
// SPDX-FileCopyrightText: 2026 sinkclose
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! AULA F75, F87, F87 Pro and F99, over the cable or their receiver. Protocol per AULA Keyboard Software and AULA F87
//! Pro for Linux (both MIT). MCHOSE GX87, G75 Pro and K99 V2 are close relatives, only over the cable here. Protocol
//! per GX87 Studio, mchose-hub-rs and mchose-linux (all MIT).
//!
//! Many keyboards share these identifiers, so only those that answer with a known model are used.

use super::*;
use crate::keys::FN;
use crate::macros::{self, Event, Macro};
use crate::usages::{self as names, MODIFIERS};
use drunkdeer::changes;
use serde_json::Map;

const CABLE: (u16, u16) = (0x258a, 0x010c);
const RECEIVER: (u16, u16) = (0x3554, 0xfa09);

/// Command over the air and over the cable, and size. Reading adds 0x40 and 0x80.
struct Block(u8, u8, usize);
const KEYS_BLOCK: Block = Block(1, 3, 512);
const COLORS: Block = Block(2, 6, 384);
const MACROS: Block = Block(3, 5, 512);
const CONFIG: Block = Block(4, 4, 128);
const PALETTE: Block = Block(9, 0x0a, 512);
const NOTICE: u8 = 0x0a;
const BATTERY: u8 = 0x4a;
const CABLE_BATTERY: u8 = 0x87;

/// Bytes of the configuration.
mod at {
    pub const RATE: usize = 1;
    pub const DEBOUNCE: usize = 3;
    /// On MCHOSE, in place of the debounce time.
    pub const LATENCY: usize = 3;
    pub const PER_KEY: usize = 9;
    pub const EFFECT: usize = 0x0a;
    pub const GROUP: usize = 0x0b;
    pub const WIN_LOCK: usize = 0x0f;
    pub const SIDE: usize = 0x12;
    pub const TAP: usize = 0x16;
    pub const SLEEP: usize = 0x18;
    pub const MAC: usize = 0x1b;
    pub const BADGE: usize = 0x1c;
    pub const EFFECTS: usize = 0x3a;
    pub const PAINT: usize = 0x75;
    pub const END: usize = 0x7e;
}
const END: [u8; 2] = [0x5a, 0xa5];
const PER_KEY: u8 = 0x15;
/// Instead of a palette entry: every color.
const COLORFUL: u8 = 7;
/// Red, green and blue of each key, one after another.
const PLANE: usize = 126;
/// Data in each packet over the air.
const PART: usize = 14;
const MACRO_MEMORY: usize = 4096;
const MAX_MACROS: u8 = 32;

type Slots = &'static [(u8, &'static [u8])];

struct Model {
    codes: [u16; 2],
    name: &'static str,
    slots: Slots,
    fn_key: u8,
    levels: u8,
    /// Light strips: group, settings and where they are.
    strips: &'static [(&'static str, [&'static str; 4], usize)],
    battery: u8,
    /// Has three layers and no taps, one set of colors per key, switches of its own, and macros that cannot be read.
    mchose: bool,
}

impl Model {
    /// Minutes. For MCHOSE, the longest its programs give.
    fn max_sleep(&self) -> f64 {
        if self.mchose { 30.0 } else { 127.5 }
    }
}

const SIDE: [&str; 4] = ["aula_side", "aula_side_color", "aula_side_brightness", "aula_side_speed"];
const BADGE: [&str; 4] = ["aula_badge", "aula_badge_color", "aula_badge_brightness", "aula_badge_speed"];
const F87: Model = Model { codes: [0x010b, 0x00a9], name: "AULA F87 Pro", slots: F87_SLOTS, fn_key: 59, levels: 5, strips: &[("Badge light", BADGE, at::BADGE), ("Side lights", SIDE, at::SIDE)], battery: 0x0c, mchose: false };
const K99: u16 = 0x01df;
const MODELS: [Model; 7] = [
    F87,
    Model { codes: [0x008f; 2], name: "AULA F87", ..F87 },
    Model { codes: [0x00cd, 0x00e1], name: "AULA F75", slots: F75_SLOTS, fn_key: 53, levels: 10, strips: &[("Light strip", SIDE, at::SIDE)], battery: 0x11, mchose: false },
    Model { codes: [0x00a4, 0x009a], name: "AULA F99", slots: F99_SLOTS, fn_key: 59, levels: 5, strips: &[("Light strip", BADGE, at::BADGE)], battery: 0x0c, mchose: false },
    Model { codes: [0x0174; 2], name: "MCHOSE GX87", slots: GX87_SLOTS, fn_key: 59, levels: 10, strips: &[("Light strip", BADGE, at::BADGE)], battery: 0, mchose: true },
    Model { codes: [0x0115; 2], name: "MCHOSE G75 Pro", slots: G75_SLOTS, fn_key: 53, levels: 10, strips: &[], battery: 0, mchose: true },
    Model { codes: [K99; 2], name: "MCHOSE K99 V2", slots: F99_SLOTS, fn_key: 59, levels: 101, strips: &[], battery: 0, mchose: true },
];

/// First slot and usages of the keys that follow it, six slots apart.
const COMMON: Slots = &[
    (0, &[0x29]), (1, &[0x35, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a]), (2, &[0x2b, 0x14, 0x1a, 8, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x31]),
    (3, &[0x39, 4, 0x16, 7, 9, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34]), (81, &[0x28]), (4, &[0xe1, 0x1d, 0x1b, 6, 0x19, 5, 0x11, 0x10, 0x36, 0x37, 0x38]), (5, &[0xe0, 0xe3, 0xe2]), (35, &[0x2c]),
];
const F_KEYS: &[u8] = &[0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45];
const F87_SLOTS: Slots = &[(12, F_KEYS), (84, &[0x46, 0x47, 0x48]), (85, &[0x49, 0x4a, 0x4b]), (86, &[0x4c, 0x4d, 0x4e]), (82, &[0xe5]), (94, &[0x52]), (53, &[0xe6]), (65, &[0x65]), (83, &[0xe4, 0x50, 0x51, 0x4f])];
const F75_SLOTS: Slots = &[(12, F_KEYS), (85, &[0x4c]), (86, &[0x4b]), (87, &[0x4e]), (70, &[0xe5, 0, 0x52, 0x4d]), (59, &[0xe4]), (77, &[0x50, 0x51, 0x4f])];
const F99_SLOTS: Slots = &[
    (6, F_KEYS), (78, &[0x4c]), (90, &[0x4a, 0x4d, 0x4b, 0x4e]), (91, &[0x53, 0x54, 0x55, 0x56]), (92, &[0x5f, 0x60, 0x61, 0x57]), (93, &[0x5c, 0x5d, 0x5e]), (82, &[0xe5, 0x52]), (94, &[0x59, 0x5a, 0x5b, 0x58]),
    (53, &[0xe6]), (65, &[0xe4]), (83, &[0x50, 0x51, 0x4f]), (101, &[0x62, 0x63]),
];
const G75_SLOTS: Slots = &[
    (6, F_KEYS), (78, &[0x49]), (90, &[0x4c]), (91, &[0x4a]), (92, &[0x4b]), (93, &[0x4e]), (94, &[0x4d]), (82, &[0xe5, 0x52]), (59, &[0xe4]), (83, &[0x50, 0x51, 0x4f]),
];
const GX87_SLOTS: Slots = &[
    (12, F_KEYS), (85, &[0x49, 0x4a, 0x4b]), (86, &[0x4c, 0x4d, 0x4e]), (90, &[0x46, 0x47, 0x48]), (82, &[0xe5]), (94, &[0x52]), (53, &[0xe6]), (65, &[0xe7]), (83, &[0xe4, 0x50, 0x51, 0x4f]),
];

/// Those that can take one color come twice.
fn effects() -> Vec<Fx> {
    [
        &[fx("off", "Off", 0, 0, 0), fx("static", "Static", 1, 1, 0), fx("static-varied", "Static, varied colors", 1, 0, 0), fx("keys", "Per key", PER_KEY, 0, KEYS)][..],
        &both!("breathing", "Breathing", 2, SPEED),
        &[fx("spectrum", "Spectrum", 3, 0, SPEED)],
        &both!("wave", "Wave", 11, SPEED | DIR),
        &both!("sine", "Sine wave", 13, SPEED),
        &both!("raindrops", "Raindrops", 5, SPEED),
        &both!("starlight", "Starlight", 8, SPEED),
        &both!("snake", "Snake", 10, SPEED),
        &[fx("windmill", "Rainbow windmill", 15, 0, SPEED | DIR), fx("waterfall", "Vertical rainbow", 16, 0, SPEED | DIR), fx("blossom", "Rainbow circle", 17, 0, SPEED)],
        &both!("reactive", "Reactive", 12, SPEED),
        &both!("line", "Reactive line", 4, SPEED),
        &both!("ripple", "Reactive ripple", 7, SPEED),
    ]
    .concat()
}

const EFFECT: &str = "aula_effect";
const BRIGHTNESS: &str = "aula_brightness";
const EFFECT_SPEED: &str = "aula_speed";
const DEBOUNCE: &str = "aula_debounce";
const SLEEP: &str = "aula_sleep";
const TAP: &str = "aula_tap_time";
const RATE: &str = "aula_rate";
const LATENCY: &str = "aula_low_latency";
/// Switches of the MCHOSE keyboards.
const SWITCHES: [(&str, &str, usize); 2] = [("aula_win_lock", "Lock the Windows key", at::WIN_LOCK), ("aula_mac", "Mac layout", at::MAC)];
const MACRO_LIST: &str = "aula_macros";
const KEYMAPS: [(&str, u8, &str, [&str; 2]); 2] = [("aula_keymap", 0, "Key assignments", ["Normal", "With Fn"]), ("aula_keymap_2", 2, "Key assignments: Fn2 and tap", ["With Fn2", "Tap"])];
/// Text of a function that presses one key: modifiers and key follow.
const COMBO: &str = "0000";

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let ids = (d.vendor_id(), d.product_id());
    let ours = ids == CABLE && (d.usage_page(), d.usage()) == (0xff00, 1) || ids == RECEIVER && (d.usage_page(), d.usage()) == (0xff02, 2);
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    Ok(vec![Box::new(Aula::new(crate::device::open(api, d).map_err(io)?, d.vendor_id() == CABLE.0)?)])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    MODELS.iter().map(|m| (m.name.into(), place(m).into_iter().map(|k| k.0).collect())).collect()
}

#[cfg(test)]
pub fn ids() -> impl Iterator<Item = (u16, u16)> {
    [CABLE, RECEIVER].into_iter()
}

#[cfg(test)]
fn links() -> impl Iterator<Item = (bool, &'static Model)> {
    MODELS.iter().flat_map(|m| [(true, m), (false, m)]).filter(|(cable, m)| *cable || !m.mchose)
}

#[cfg(test)]
pub fn count() -> usize {
    links().count()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    links().map(|(cable, m)| {
        let mut what = vec!["light", "keys", "keymap", "sleep"];
        what.extend_from_slice(if m.mchose { &["rate", "battery"] } else { &["macros", "debounce"] });
        if cable {
            return (CABLE.0, CABLE.1, m.name.into(), what);
        }
        what.push("battery");
        (RECEIVER.0, RECEIVER.1, format!("{} (receiver)", m.name), what)
    })
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    let (cable, model) = links().nth(i).unwrap();
    Box::new(Aula::with(port, cable, model))
}

fn place(m: &Model) -> Vec<(Key, usize)> {
    let slots: Vec<(usize, u8)> = COMMON.iter().chain(m.slots).flat_map(|(first, all)| (*first as usize..).step_by(6).zip(all.iter().copied())).collect();
    let find = |k: &Key| if k.id == FN { Some(m.fn_key as usize) } else { slots.iter().find(|(_, u)| usages(k.id).contains(u)).map(|s| s.0) };
    keys::arranged(keys::all().into_iter().filter_map(|k| Some((find(&k)?, k))).map(|(s, k)| (k, s)).collect(), None)
}

fn actions(m: &Model, macros: &[Macro]) -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, e: [u8; 4]| out.push(Action { group, label, value: text(&e) });
    for (l, e) in [("Fn", [0x0d, 0, 0, 0]), ("Fn2", [0x0d, 1, 0, 0])] {
        add("Special", l.into(), e);
    }
    if !m.mchose {
        add("Special", "Off".into(), [0; 4]);
        for (l, e) in [("Lock the Windows key", [7, 0, 0, 1]), ("Show battery", [7, 0, 0, m.battery]), ("2.4 GHz receiver", [7, 0, 0, 8])] {
            add("Special", l.into(), e);
        }
        for n in 1..=3 {
            add("Special", format!("Bluetooth device {n}"), [7, 0, 0, 4 + n]);
        }
        for (l, e) in [("Next effect", [8, 0, 0, 0]), ("Next color", [8, 2, 0, 0]), ("Brightness up", [8, 3, 1, 0]), ("Brightness down", [8, 3, 2, 0]), ("Faster effect", [8, 4, 1, 0]), ("Slower effect", [8, 4, 2, 0])] {
            add("Lighting", l.into(), e);
        }
    }
    for u in names::all() {
        add(u.group, u.label, if u.key >= MODIFIERS { [0, 1 << (u.key - MODIFIERS), 0, 0] } else { [0, 0, 0, u.key] });
    }
    for (u, l) in [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop")] {
        add("Media", l.into(), [2, 0, 0, u]);
    }
    let (back, forward) = if m.mchose { (4, 5) } else { (5, 4) };
    for (l, e) in [("Left click", [1, 1, 1, 0]), ("Right click", [1, 2, 1, 0]), ("Middle click", [1, 3, 1, 0]), ("Back", [1, back, 1, 0]), ("Forward", [1, forward, 1, 0]), ("Double click", [1, 1, 2, 0]), ("Scroll up", [1, 8, u8::from(m.mchose), 0]), ("Scroll down", [1, 9, u8::from(m.mchose), 0])] {
        add("Mouse", l.into(), e);
    }
    for m in macros {
        for (mode, label) in [(1, m.name.clone()), (2, format!("{} (while held)", m.name)), (4, format!("{} (repeat until another key is pressed)", m.name))] {
            add("Macros", label, [3, mode, 1, m.id - 1]);
        }
    }
    out
}

/// A function can press two keys. Those that press one get the common form.
fn text(e: &[u8]) -> String {
    match *e {
        [0, mods, 0, key] => format!("{COMBO}{mods:02x}{key:02x}"),
        [0, mods, other, key] => format!("ff{mods:02x}{other:02x}{key:02x}"),
        _ => e.iter().map(|b| format!("{b:02x}")).collect(),
    }
}

fn parse(v: &Value) -> Option<[u8; 4]> {
    let s = v.as_str().filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let e = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    let e = match e {
        [0, 0, mods, key] => [0, mods, 0, key],
        [0, ..] => return None,
        [0xff, mods, other, key] => [0, mods, other, key],
        e => e,
    };
    valid(&e).then_some(e)
}

/// The functions the sources know, including those the factory gives to some keys.
fn valid(e: &[u8]) -> bool {
    match *e {
        [0, ..] | [1, 1..=5 | 8 | 9, _, 0] | [1, 7, 0xff, 0x32] | [2, 0, ..] | [3, 1, 1..=255, 0..=199] | [3, 2 | 4, 1, 0..=199] => true,
        [7, 0, 0, n] => matches!(n, 1 | 2 | 4..=8 | 0x0a | 0x0c | 0x11 | 0x18..=0x1b),
        [8, 0 | 2..=4, 0..=2, 0..=2] | [0x0d, 0 | 1, 0, 0] => true,
        _ => false,
    }
}

/// What the keyboard stores for each macro. `None` if the table makes no sense.
fn split(memory: &[u8]) -> Option<Vec<Vec<u8>>> {
    let word = |at: usize| Some(u16::from_le_bytes([*memory.get(at)?, *memory.get(at + 1)?]) as usize);
    let first = word(0)?;
    if first == 0 || memory.iter().all(|b| *b == 0xff) {
        return Some(vec![]);
    }
    let mut end = first;
    let mut out = vec![];
    for entry in (0..first).step_by(4) {
        let (from, len) = (word(entry)?, word(entry + 2)?);
        if first % 4 != 0 || from != end || len == 0 {
            return None;
        }
        end += len;
        out.push(memory.get(from..end)?.to_vec());
    }
    Some(out)
}

/// Bytes in use, according to the table in the first block.
fn used(first: &[u8]) -> Option<usize> {
    let mut whole = first.to_vec();
    whole.resize(MACRO_MEMORY, 0);
    Some(split(&whole)?.iter().map(|m| m.len() + 4).sum())
}

fn join(all: &[Vec<u8>]) -> Result<Vec<u8>> {
    let mut at = 4 * all.len();
    if at + all.iter().map(Vec::len).sum::<usize>() > MACRO_MEMORY {
        return invalid("it does not fit in the keyboard memory");
    }
    let mut out = vec![];
    for m in all {
        out.extend((at as u16).to_le_bytes());
        out.extend((m.len() as u16).to_le_bytes());
        at += m.len();
    }
    out.extend(all.iter().flatten());
    Ok(out)
}

/// Fills the place of a macro that does not exist: no name and no steps.
const EMPTY: [u8; 1] = [0];

/// `None` if there is anything this app does not write.
fn decode(id: u8, b: &[u8]) -> Option<Macro> {
    let (name, steps) = b.get(1..)?.split_at_checked(b[0] as usize)?;
    let name = String::from_utf16(&name.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()).ok()?;
    let mut events = vec![];
    for s in steps.chunks(4) {
        let [head, high, low, code] = *s else { return None };
        events.push(match (head >> 4, code) {
            (1, key) => Event::Down { key },
            (9, key) => Event::Up { key },
            (2, 1 | 2 | 4) => Event::Press { button: code.trailing_zeros() as u8 + 1 },
            (0x0a, 1 | 2 | 4) => Event::Release { button: code.trailing_zeros() as u8 + 1 },
            (5, 1 | 0xff) => Event::Wheel { up: code == 1 },
            _ => return None,
        });
        let ms = u32::from_be_bytes([0, head & 0x0f, high, low]);
        if ms > 0 {
            events.push(Event::Wait { ms });
        }
    }
    let name = if name.is_empty() { format!("Macro {id}") } else { name };
    let m = Macro { id, name, repeat: Default::default(), events };
    macros::parse(&json!([m]), MAX_MACROS, false).is_ok().then_some(m)
}

/// Each step carries the wait that follows it.
fn encode(m: &Macro) -> Result<Vec<u8>> {
    let name: Vec<u16> = m.name.encode_utf16().collect();
    if name.len() > 30 {
        return invalid("this keyboard allows macro names of 30 characters at most");
    }
    let mut steps: Vec<(u8, u8, u32)> = vec![];
    for e in &m.events {
        steps.push(match *e {
            Event::Down { key } => (0x10, key, 0),
            Event::Up { key } => (0x90, key, 0),
            Event::Press { button: b @ 1..=3 } => (0x20, 1 << (b - 1), 0),
            Event::Release { button: b @ 1..=3 } => (0xa0, 1 << (b - 1), 0),
            Event::Press { .. } | Event::Release { .. } => return invalid("this keyboard does not support side buttons in macros"),
            Event::Wheel { up } => (0x50, if up { 1 } else { 0xff }, 0),
            Event::Wait { ms } => {
                let Some(last) = steps.last_mut() else { return invalid("on this keyboard a macro cannot start with a wait") };
                last.2 += ms;
                continue;
            }
        });
    }
    let mut out = vec![2 * name.len() as u8];
    out.extend(name.iter().flat_map(|u| u.to_le_bytes()));
    for (kind, code, ms) in steps {
        let [_, top, high, low] = ms.to_be_bytes();
        out.extend([kind | top, high, low, code]);
    }
    Ok(out)
}

struct Aula<P: Port> {
    io: P,
    cable: bool,
    model: &'static Model,
    /// Every key with a light. All but Fn can change function.
    keys: Vec<(Key, usize)>,
}

impl<P: Port> Aula<P> {
    fn new(io: P, cable: bool) -> Result<Self> {
        let k = Self::with(io, cable, &MODELS[0]);
        let r = if cable { k.fetch([0x82, 1, 1, 0], 6)? } else { k.gather(5, 0, 6)? };
        let code = u16::from_be_bytes([r[4], r[5]]);
        match MODELS.iter().find(|m| r[..4] == [3, 0, 0, 0] && m.codes.contains(&code) && (cable || !m.mchose)) {
            Some(m) => Ok(Self::with(k.io, cable, m)),
            None => Err(Error::Rejected("unknown model".into())),
        }
    }

    fn with(io: P, cable: bool, model: &'static Model) -> Self {
        Aula { io, cable, model, keys: place(model) }
    }

    /// `head`: command, argument, number of pieces and which one.
    fn report([command, argument, pieces, piece]: [u8; 4], len: usize, data: &[u8]) -> Vec<u8> {
        let [low, high] = (len as u16).to_le_bytes();
        packet(520, &[(0, &[6, command, argument, 0, pieces, piece, low, high]), (8, data)])
    }

    fn fetch(&self, head: [u8; 4], len: usize) -> Result<Vec<u8>> {
        for _ in 0..3 {
            self.io.pause(20);
            let ask = Self::report(head, len, &[]);
            self.io.feature(&ask)?;
            self.io.pause(if self.model.mchose { 90 } else { 20 });
            let mut b = packet(520, &[(0, &[6])]);
            let n = self.io.get_feature(&mut b)?;
            // Busy, the K99 V2 can repeat an earlier reply. Whether the others also return the request is not known.
            if n >= 8 + len && b[0] == 6 && (self.model.codes[0] != K99 || b[..8] == ask[..8]) {
                return Ok(b[8..8 + len].to_vec());
            }
            self.io.pause(70);
        }
        Err(Error::Offline)
    }

    fn frame(command: u8, count: u8, index: u8, argument: u8, data: &[u8]) -> Vec<u8> {
        let mut b = packet(20, &[(0, &[0x13, command, count, index, argument << 4 | data.len() as u8]), (5, data)]);
        b[19] = b.iter().fold(0, |s: u8, x| s.wrapping_add(*x));
        b
    }

    /// Next intact packet, or `None` if nothing arrives in time.
    fn next(&self, ms: i32) -> Result<Option<[u8; 20]>> {
        for _ in 0..64 {
            let mut b = [0; 65];
            let n = self.io.read(&mut b, ms)?;
            if n == 0 {
                break;
            }
            if n >= 20 && b[0] == 0x13 && b[19] == b[..19].iter().fold(0u8, |s, x| s.wrapping_add(*x)) && b[4] & 0x0f <= PART as u8 {
                return Ok(b.first_chunk().copied());
            }
        }
        Ok(None)
    }

    /// The packets of a reply may repeat or get lost, and the keyboard leaves out the unused end.
    fn gather(&self, command: u8, argument: u8, len: usize) -> Result<Vec<u8>> {
        let mut parts: Vec<Option<[u8; PART]>> = vec![];
        for _ in 0..5 {
            self.io.pause(15);
            drain(&self.io)?;
            self.io.write(&Self::frame(command, 1, 0, argument, &[]))?;
            for _ in 0..200 {
                let Some(b) = self.next(300)? else { break };
                let (count, index) = ((b[2] & 0x7f) as usize, b[3] as usize);
                if b[1] != command || b[4] >> 4 != argument || count > len.div_ceil(PART) {
                    continue;
                }
                if parts.is_empty() {
                    parts.resize(count, None);
                }
                if count == parts.len()
                    && let Some(p) = parts.get_mut(index)
                    && (b[4] & 0x0f == PART as u8 || index + 1 == count)
                {
                    *p = b[5..19].first_chunk().copied();
                }
                if !parts.is_empty() && parts.iter().all(Option::is_some) {
                    let mut out = parts.into_iter().flatten().flatten().collect::<Vec<u8>>();
                    // Functions, colors and the palette can lack their end, which holds nothing.
                    if out.len() + 2 * PART < len || !matches!(command, 0x41 | 0x42 | 0x49) && out.len() < len {
                        return Err(Error::Rejected("unknown response".into()));
                    }
                    out.resize(len, 0);
                    return Ok(out);
                }
            }
        }
        Err(Error::Offline)
    }

    fn load(&self, b: &Block, n: u8) -> Result<Vec<u8>> {
        match b {
            _ if !self.cable => self.gather(b.0 | 0x40, n, b.2),
            _ if self.model.mchose => {
                let len = match b.0 {
                    1 => 504,
                    2 => 3 * PLANE,
                    _ => b.2,
                };
                let mut all = self.fetch([b.1 | 0x80, n, 1, 0], len)?;
                // Busy, it answers with zeros, which only the colors and the last layer can have.
                if all.iter().all(|x| *x == 0) && (b.0, n) != (2, 0) && (b.0, n) != (1, 2) {
                    return Err(Error::Offline);
                }
                all.resize(b.2, 0);
                Ok(all)
            }
            Block(3, ..) => self.fetch([b.1 | 0x80, 0, 8, n], b.2),
            _ => {
                let all = self.fetch([b.1 | 0x80, n, 1, 0], b.2)?;
                // As its relatives do when busy. Written back, it would leave the keyboard without keys.
                if (b.0, n) == (KEYS_BLOCK.0, 0) && all.iter().all(|x| *x == 0) { Err(Error::Offline) } else { Ok(all) }
            }
        }
    }

    /// Before writing it back. Over the cable no reply says what it answers, so a late one would pass for it.
    fn current(&self, b: &Block, n: u8) -> Result<Vec<u8>> {
        let mut last = self.load(b, n)?;
        for _ in 0..3 {
            if !self.cable {
                return Ok(last);
            }
            let again = self.load(b, n)?;
            if again == last {
                return Ok(again);
            }
            last = again;
        }
        Err(Error::Offline)
    }

    fn store(&self, b: &Block, n: u8, data: &[u8]) -> Result<()> {
        if self.cable {
            let head = if b.0 == MACROS.0 { [b.1, 0, 8, n] } else { [b.1, n, 1, 0] };
            self.io.pause(20);
            // This is the length MCHOSE's own program gives.
            let len = if self.model.mchose && b.0 == KEYS_BLOCK.0 { 504 } else { data.len() };
            self.io.feature(&Self::report(head, len, data))?;
            if self.model.mchose {
                // Sooner, it refuses the next one.
                self.io.pause(1200);
            }
            return Ok(());
        }
        let parts = data.chunks(PART);
        let count = parts.len() as u8;
        for (i, part) in (0..).zip(parts) {
            self.put_frame(&Self::frame(b.0, count, i, n, part))?;
        }
        Ok(())
    }

    /// The keyboard repeats each packet to confirm it.
    fn put_frame(&self, frame: &[u8]) -> Result<()> {
        for _ in 0..5 {
            self.io.pause(15);
            drain(&self.io)?;
            self.io.write(frame)?;
            for _ in 0..16 {
                match self.next(250)? {
                    Some(b) if b[1] == frame[1] && b[3] == frame[3] && b[4] >> 4 == frame[4] >> 4 => {
                        if b[2] & 0x80 == 0 {
                            return Ok(());
                        }
                        break;
                    }
                    Some(_) => {}
                    None => break,
                }
            }
        }
        Err(Error::Offline)
    }

    fn checked(c: Vec<u8>) -> Result<Vec<u8>> {
        let known = c[at::END..] == END && c[at::DEBOUNCE] < 5 && c[at::EFFECT] <= PER_KEY && c[at::GROUP] & 0x0f <= 8;
        if known { Ok(c) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn change(&self, edit: impl FnOnce(&mut [u8])) -> Result<()> {
        let old = Self::checked(self.current(&CONFIG, 0)?)?;
        let mut new = old.clone();
        edit(&mut new);
        if new == old { Ok(()) } else { self.store(&CONFIG, 0, &new) }
    }

    fn effect(c: &[u8]) -> u8 {
        if c[at::PER_KEY] != 0 { PER_KEY } else { c[at::EFFECT] }
    }

    /// Where the brightness of the current effect is; its speed and color follow, except with a color per key.
    fn level(&self, c: &[u8]) -> Option<usize> {
        match Self::effect(c) {
            0 => None,
            0x0f | 0x11 | PER_KEY if self.model.mchose => None,
            PER_KEY => Some(at::PAINT + (c[at::GROUP] & 0x0f) as usize),
            n => Some(at::EFFECTS + 2 * (n as usize - 1)),
        }
    }

    fn effect_value(&self, c: &[u8]) -> Result<Value> {
        let code = Self::effect(c);
        if code == 0 {
            return Ok(json!({ "effect": "off" }));
        }
        if code == PER_KEY {
            let all = self.load(&COLORS, self.group(c))?;
            let keys: Map<_, _> = self.keys.iter().map(|(k, s)| (k.id.to_string(), json!(hex(&[all[*s], all[PLANE + s], all[2 * PLANE + s]])))).collect();
            return Ok(json!({ "effect": "keys", "keys": keys }));
        }
        let at = self.level(c);
        let slot = at.map_or(COLORFUL, |at| c[at + 1] & 7);
        let effects = self.effects();
        let single = slot != COLORFUL && effects.iter().any(|f| f.code == code && f.colors == 1);
        let Some(f) = effects.iter().find(|f| f.code == code && (f.colors == 1) == single) else { return Ok(Value::Null) };
        let mut v = json!({ "effect": f.id });
        if single {
            let from = 21 * code as usize + 3 * slot as usize;
            v["colors"] = json!([hex(&self.load(&PALETTE, 0)?[from..from + 3])]);
        }
        if f.flags & DIR != 0
            && let Some(at) = at
        {
            v["direction"] = json!(1 + (c[at] >> 7));
        }
        Ok(v)
    }

    fn effects(&self) -> Vec<Fx> {
        let mut all = effects();
        if self.model.mchose {
            all.iter_mut().for_each(|f| f.flags &= !DIR);
        }
        all
    }

    /// Which set of colors per key is in use.
    fn group(&self, c: &[u8]) -> u8 {
        if self.model.mchose { 0 } else { c[at::GROUP] & 0x0f }
    }

    /// Bits of the brightness in its byte.
    fn mask(&self) -> u8 {
        if self.model.mchose { 0xff } else { 0x1f }
    }

    /// Layers of each of the `KEYMAPS`.
    fn layers(&self, first: u8) -> std::ops::Range<u8> {
        first..if self.model.mchose { 3.min(first + 2) } else { first + 2 }
    }

    fn put_effect(&self, v: &Value) -> Result<()> {
        let effects = self.effects();
        let Some(f) = effects.iter().find(|f| v["effect"] == f.id) else { return invalid("unknown effect") };
        let colors = match &v["colors"] {
            Value::Null => vec![],
            Value::Array(a) => a.iter().map(color).collect::<Result<Vec<_>>>()?,
            _ => return invalid("colors must be a list"),
        };
        if colors.len() != f.colors as usize {
            return invalid("wrong number of colors for this effect");
        }
        let back = f.flags & DIR != 0 && whole(v.get("direction").unwrap_or(&json!(1)), 1, 2)? == 2;
        let mut paint = vec![];
        if f.flags & KEYS != 0 {
            let Some(map) = v["keys"].as_object() else { return invalid("key colors are missing") };
            for (id, c) in map {
                let Some((_, slot)) = self.keys.iter().find(|k| k.0.id.to_string() == *id) else { return invalid("unknown key") };
                paint.push((*slot, color(c)?));
            }
        }
        let mut slot = 0;
        self.change(|c| {
            c[at::EFFECT] = f.code;
            c[at::PER_KEY] = u8::from(f.code == PER_KEY);
            let Some(at) = self.level(c).filter(|_| f.code != PER_KEY) else { return };
            if f.flags & DIR != 0 {
                c[at] = c[at] & 0x7f | u8::from(back) << 7;
            }
            if effects.iter().any(|x| x.code == f.code && x.colors == 1) {
                slot = if f.colors == 0 { COLORFUL } else { c[at + 1] & 7 };
                // The palette has seven entries: the one in use is the one that changes.
                slot = if f.colors == 1 && (slot == COLORFUL || self.model.mchose) { 0 } else { slot };
                c[at + 1] = c[at + 1] & 0xf8 | slot;
            }
        })?;
        if let Some(c) = colors.first() {
            let from = 21 * f.code as usize + 3 * slot as usize;
            self.patch(&PALETTE, 0, 0x1fa, &[(from, c)])?;
        }
        if f.code == PER_KEY {
            let group = self.group(&Self::checked(self.load(&CONFIG, 0)?)?);
            let edits: Vec<_> = paint.iter().flat_map(|(s, c)| (0..3).map(move |i| (i * PLANE + s, &c[i..=i]))).collect();
            self.patch(&COLORS, group, COLORS.2, &edits)?;
        }
        Ok(())
    }

    /// Changes only those bytes. `end`: where its closing mark goes, which the keyboard does not always return.
    fn patch(&self, b: &Block, n: u8, end: usize, edits: &[(usize, &[u8])]) -> Result<()> {
        let old = self.current(b, n)?;
        let mut new = old.clone();
        for (at, data) in edits {
            new[*at..at + data.len()].copy_from_slice(data);
        }
        if new == old {
            return Ok(());
        }
        if let Some(e) = new.get_mut(end..end + 2) {
            e.copy_from_slice(&END);
        }
        self.store(b, n, &new)
    }

    fn put_keys(&self, first: u8, v: &Value) -> Result<()> {
        // The other layers can be empty; this one tells whether it is really answering.
        self.load(&KEYS_BLOCK, 0)?;
        let now = self.layers(first).map(|l| self.current(&KEYS_BLOCK, l)).collect::<Result<Vec<_>>>()?;
        let mut out: [Vec<(usize, [u8; 4])>; 2] = Default::default();
        for (slot, layers) in changes(&self.functions(), v)? {
            for (layer, v) in layers {
                let Some(l) = ["n", "f"][..now.len()].iter().position(|n| n == layer) else { return invalid("unknown layer") };
                let old = &now[l][4 * slot..][..4];
                if *v == text(old) {
                    continue;
                }
                let Some(e) = parse(v) else { return invalid("unknown function") };
                if !valid(old) {
                    return invalid("that key has a function from another program that could not be restored");
                }
                out[l].push((4 * slot, e));
            }
        }
        for (l, edits) in (first..).zip(&out).filter(|(_, e)| !e.is_empty()) {
            let edits: Vec<(usize, &[u8])> = edits.iter().map(|(at, e)| (*at, &e[..])).collect();
            self.patch(&KEYS_BLOCK, l, 0x1fe, &edits)?;
        }
        Ok(())
    }

    fn functions(&self) -> Vec<(Key, usize)> {
        self.keys.iter().filter(|k| k.0.id != FN).cloned().collect()
    }

    fn macros(&self) -> Result<Vec<Vec<u8>>> {
        let unknown = || Error::Rejected("unknown response".into());
        let mut all = self.current(&MACROS, 0)?;
        // The table says where the last one ends; what is beyond this block is taken as zeros.
        let used = used(&all).ok_or_else(unknown)?;
        for n in 1..used.div_ceil(MACROS.2) {
            all.extend(self.current(&MACROS, n as u8)?);
        }
        split(&all).ok_or_else(unknown)
    }

    fn put_macros(&self, v: &Value) -> Result<()> {
        let want = macros::parse(v, MAX_MACROS, false)?;
        let old = self.macros()?;
        let have: Vec<Option<Macro>> = (1..).zip(&old).map(|(id, b)| decode(id, b)).collect();
        let mut new = vec![];
        for id in 1..=want.last().map_or(0, |m| m.id).max(old.len().min(200) as u8) {
            let i = id as usize - 1;
            let (raw, known) = (old.get(i), have.get(i).and_then(Option::as_ref));
            new.push(match want.iter().find(|m| m.id == id) {
                Some(_) if raw.is_some_and(|r| known.is_none() && r[..] != EMPTY) => return Err(Error::Invalid(format!("macro {id} was made with another program and cannot be read"))),
                Some(m) if known != Some(m) => encode(m)?,
                None if known.is_some() => EMPTY.to_vec(),
                _ => raw.map_or_else(|| EMPTY.to_vec(), Clone::clone),
            });
        }
        while new.last().is_some_and(|m| m[..] == EMPTY) {
            new.pop();
        }
        if new == old {
            return Ok(());
        }
        // Without macros it answers with zeros, and maybe also when busy: then the rest does not read well either.
        if old.is_empty() {
            Self::checked(self.current(&CONFIG, 0)?)?;
        }
        let gone: Vec<&Macro> = have.iter().flatten().filter(|m| want.iter().all(|w| w.id != m.id)).collect();
        if !gone.is_empty() {
            for layer in 0..4 {
                let keys = self.current(&KEYS_BLOCK, layer)?;
                if let Some(m) = gone.iter().find(|m| keys.chunks(4).any(|e| e[0] == 3 && e[3] == m.id - 1)) {
                    return Err(Error::Invalid(format!("\"{}\" is assigned to a key; change it before deleting the macro", m.name)));
                }
            }
        }
        let mut data = join(&new)?;
        // Over the cable the eight blocks go as one command.
        let blocks = if self.cable { 8 } else { data.len().div_ceil(MACROS.2).max(1) };
        data.resize(blocks * MACROS.2, 0);
        for (n, part) in (0..).zip(data.chunks(MACROS.2)) {
            self.store(&MACROS, n, part)?;
            self.io.pause(100);
        }
        Ok(())
    }
}

impl<P: Port> Driver for Aula<P> {
    fn id(&self) -> String {
        format!("aula-{:04x}-{}", self.model.codes[0], if self.cable { "usb" } else { "2.4" })
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn reconnected(&mut self) -> bool {
        let mut back = false;
        while !self.cable && let Ok(Some(b)) = self.next(0) {
            back |= b[1] == NOTICE && b[5..7] == [2, 1];
        }
        back
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let c = Self::checked(self.load(&CONFIG, 0)?)?;
        let mut out = vec![];
        let mut s = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        let range = |max: u8, step: u8, unit| Kind::Range { min: 0.0, max: max as f64 * step as f64, step: step as f64, unit };
        let fx = self.effects();
        let options = fx.iter().map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, speed: false, direction: f.flags & DIR != 0, keys: f.flags & KEYS != 0, exact: false }).collect();
        s(EFFECT, "Lighting", "Effect", Kind::Effect { options, keys: self.keys.iter().map(|k| k.0.clone()).collect() }, self.effect_value(&c)?, "");
        if let Some(at) = self.level(&c) {
            let level = c[at] & self.mask();
            if level < self.model.levels {
                s(BRIGHTNESS, "Lighting", "Brightness", range(self.model.levels - 1, 1, ""), json!(level), "Each effect keeps its own.");
            }
            if fx.iter().any(|f| f.code == Self::effect(&c) && f.flags & SPEED != 0) && c[at + 1] >> 4 < 5 {
                s(EFFECT_SPEED, "Lighting", "Speed", range(4, 1, ""), json!(c[at + 1] >> 4), "Each effect keeps its own.");
            }
        }
        for (group, [mode, color, brightness, speed], at) in self.model.strips {
            let list = |all: &[&str]| Kind::Choice { options: all.iter().enumerate().map(|(i, l)| opt(i, *l)).collect() };
            if c[*at] < 5 {
                let help = if self.model.mchose { "While it shows the charge of the battery, press Fn + right Shift to see this instead." } else { "" };
                s(mode, group, "Effect", list(&["Off", "Wave", "Spectrum", "Static", "Breathing"]), json!(c[*at]), help);
            }
            if c[at + 1] < 7 {
                s(color, group, "Color", list(&["Red", "Green", "Blue", "Yellow", "Magenta", "Cyan", "White"]), json!(c[at + 1]), "Only for Static and Breathing.");
            }
            if c[at + 2] < 5 {
                s(brightness, group, "Brightness", range(4, 1, ""), json!(c[at + 2]), "");
            }
            if c[at + 3] < 3 && !self.model.mchose {
                s(speed, group, "Speed", range(2, 1, ""), json!(c[at + 3]), "");
            }
        }
        if self.model.mchose {
            if (1..=3).contains(&c[at::RATE]) {
                s(RATE, "Performance", "Polling rate", Kind::Choice { options: [(1, "250 Hz"), (2, "500 Hz"), (3, "1000 Hz")].map(|(n, l)| opt(n, l)).into() }, json!(c[at::RATE]), "");
            }
            if matches!(c[at::LATENCY], 0 | 2) {
                s(LATENCY, "Performance", "Low latency", Kind::Toggle, json!(c[at::LATENCY] == 0), "");
            }
            for (id, label, at) in SWITCHES {
                if c[at] <= 1 {
                    s(id, "Keys", label, Kind::Toggle, json!(c[at] == 1), "");
                }
            }
        } else {
            s(DEBOUNCE, "Performance", "Debounce time", Kind::Range { min: 1.0, max: 5.0, step: 1.0, unit: "ms" }, json!(c[at::DEBOUNCE] + 1), "");
        }
        let (max, idle) = (self.model.max_sleep(), c[at::SLEEP] as f64 / 2.0);
        if idle <= max {
            s(SLEEP, "Power", "Sleep when idle after", Kind::Range { min: 0.0, max, step: 0.5, unit: "min" }, json!(idle), "With 0 it never sleeps.");
        }

        // Unreadable ones, as a cut while saving can leave them, must not hide the rest.
        let blobs = match (!self.model.mchose).then(|| self.macros()).transpose() {
            Err(Error::Rejected(_)) => None,
            r => r?,
        };
        let (mut list, mut taken) = (vec![], vec![]);
        for (id, b) in (1..=MAX_MACROS).zip(blobs.iter().flatten()).filter(|(_, b)| b[..] != EMPTY) {
            match decode(id, b) {
                Some(m) => list.push(m),
                None => taken.push(id),
            }
        }
        let actions = actions(self.model, &list);
        let keys = self.functions();
        for (id, first, label, layers) in KEYMAPS {
            let now = self.layers(first).map(|l| self.load(&KEYS_BLOCK, l)).collect::<Result<Vec<_>>>()?;
            let label = if first == 2 && self.model.mchose { "Key assignments: Fn2" } else { label };
            let value: Map<_, _> = keys
                .iter()
                .map(|(k, slot)| {
                    let layers = ["n", "f"].iter().zip(&now).map(|(l, all)| (l, &all[4 * slot..][..4])).filter(|(_, e)| valid(e));
                    (k.id.to_string(), layers.map(|(l, e)| (l.to_string(), json!(text(e)))).collect::<Map<_, _>>().into())
                })
                .collect();
            s(id, "Keys", label, Kind::KeyMap { keys: keys.iter().map(|k| k.0.clone()).collect(), actions: actions.clone(), layers: layers[..now.len()].to_vec(), combo: COMBO }, value.into(), "");
        }
        if self.model.mchose {
            if let Ok(r) = self.fetch([CABLE_BATTERY, 0, 1, 0], 2)
                && (1..=100).contains(&r[0])
            {
                s("battery", "Information", "Battery", Kind::Info, json!(format!("{} %", r[0])), "");
            }
            return Ok(out);
        }
        s(TAP, "Keys", "Longest press that counts as a tap", range(255, 20, "ms"), json!(c[at::TAP] as u32 * 20), "Tapping a key does what its Tap layer says. With 0 that layer is off.");
        if blobs.is_some() {
            s(MACRO_LIST, "Macros", "Keyboard macros", Kind::Macros { keys: names::all(), max: MAX_MACROS, repeat: false, taken }, json!(list), MACRO_HELP);
        }
        if !self.cable
            && let Ok(r) = self.gather(BATTERY, 0, PART)
            && r[0] <= 100
        {
            s("battery", "Information", "Battery", Kind::Info, json!(format!("{} %", r[0])), "");
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some((_, first, ..)) = KEYMAPS.iter().find(|k| k.0 == id) {
            return self.put_keys(*first, v);
        }
        let strip = self.model.strips.iter().find_map(|(_, ids, at)| Some((at, ids.iter().position(|s| *s == id)?)));
        let step = |max, step: f64| -> Result<u8> { Ok((number(v, 0.0, max)? / step).round() as u8) };
        match id {
            EFFECT => return self.put_effect(v),
            MACRO_LIST if !self.model.mchose => return self.put_macros(v),
            _ => {}
        }
        if let Some((at, i)) = strip.filter(|s| s.1 < 3 || !self.model.mchose) {
            let n = whole(v, 0, [4, 6, 4, 2][i])?;
            return self.change(|c| c[at + i] = n);
        }
        let n = match id {
            BRIGHTNESS => whole(v, 0, self.model.levels - 1)?,
            EFFECT_SPEED => whole(v, 0, 4)?,
            SLEEP => step(self.model.max_sleep(), 0.5)?,
            RATE if self.model.mchose => whole(v, 1, 3)?,
            _ if self.model.mchose => {
                let Some(on) = v.as_bool() else { return invalid("expected true or false") };
                let at = SWITCHES.iter().find(|s| s.0 == id).map(|s| s.2);
                return match at {
                    Some(at) => self.change(|c| c[at] = on.into()),
                    None if id == LATENCY => self.change(|c| c[at::LATENCY] = if on { 0 } else { 2 }),
                    None => invalid("unknown setting"),
                };
            }
            DEBOUNCE => whole(v, 1, 5)? - 1,
            TAP => step(5100.0, 20.0)?,
            _ => return invalid("unknown setting"),
        };
        self.change(|c| match (id, self.level(c)) {
            (BRIGHTNESS, Some(at)) => c[at] = c[at] & !self.mask() | n,
            (EFFECT_SPEED, Some(at)) if Self::effect(c) != PER_KEY => c[at + 1] = n << 4 | c[at + 1] & 0x0f,
            (DEBOUNCE, _) => c[at::DEBOUNCE] = n,
            (SLEEP, _) => c[at::SLEEP] = n,
            (RATE, _) => c[at::RATE] = n,
            (TAP, _) => c[at::TAP] = n,
            _ => {}
        })
    }

    fn stored(&self, id: &str) -> bool {
        id == MACRO_LIST
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::{HashMap, VecDeque};

    #[derive(Default)]
    struct State {
        code: u16,
        /// Contents by command over the air and argument.
        memory: HashMap<(u8, u8), Vec<u8>>,
        ask: Vec<u8>,
        inbox: VecDeque<Vec<u8>>,
        /// Blocks written, and packets being gathered.
        writes: Vec<(u8, u8)>,
        parts: Vec<u8>,
        /// Packets lost before they start to arrive, and replies that come one request late.
        lost: usize,
        refused: usize,
        late: Option<Vec<u8>>,
        /// The request it keeps answering.
        stuck: Option<Vec<u8>>,
        cut: usize,
    }
    struct Fake(RefCell<State>);

    impl State {
        fn answer(&self, command: u8, argument: u8) -> Vec<u8> {
            match command {
                5 => [&[3, 0, 0, 0][..], &self.code.to_be_bytes(), &[1, 0, 0, 0]].concat(),
                BATTERY => vec![80, 0],
                c => self.memory[&(c & 0x3f, argument)].clone(),
            }
        }
    }

    impl Port for &Fake {
        fn write(&self, data: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert!(data.len() == 20 && data[19] == data[..19].iter().fold(0u8, |s, x| s.wrapping_add(*x)));
            if s.lost > 0 {
                s.lost -= 1;
                return Ok(());
            }
            let (command, argument) = (data[1], data[4] >> 4);
            if command & 0x40 != 0 || command == 5 {
                let mut all = s.answer(command, argument);
                all.truncate(match command { 0x41 => 504, 0x42 => 378, 0x49 => 490, _ => 512 });
                let parts: Vec<&[u8]> = all.chunks(PART).collect();
                // A repeated packet, one of another command and one out of order.
                let mut frames: Vec<_> = (0..).zip(&parts).map(|(i, p)| Aula::<&Fake>::frame(command, parts.len() as u8, i, argument, p)).collect();
                frames.push(frames[0].clone());
                frames.rotate_right(1);
                frames.insert(1, Aula::<&Fake>::frame(NOTICE, 1, 0, 0, &[2, 1]));
                frames.reverse();
                s.inbox.extend(frames);
                return Ok(());
            }
            if s.refused > 0 {
                s.refused -= 1;
                s.inbox.push_back(Aula::<&Fake>::frame(command, data[2] | 0x80, data[3], argument, &data[5..19]));
                return Ok(());
            }
            if data[3] == 0 {
                s.parts.clear();
            }
            assert_eq!(s.parts.len(), data[3] as usize * PART);
            s.parts.extend(&data[5..5 + (data[4] & 15) as usize]);
            if data[3] + 1 == data[2] {
                s.memory.insert((command, argument), s.parts.clone());
                s.writes.push((command, argument));
            }
            s.inbox.push_back(data.to_vec());
            Ok(())
        }
        fn read(&self, buf: &mut [u8], _: i32) -> Result<usize> {
            let Some(r) = self.0.borrow_mut().inbox.pop_front() else { return Ok(0) };
            buf[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn feature(&self, data: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((data.len(), data[0]), (520, 6));
            let of = |wire: u8| [KEYS_BLOCK, COLORS, MACROS, CONFIG, PALETTE].into_iter().find(|b| b.1 == wire).unwrap();
            if data[1] & 0x80 != 0 {
                if s.late.is_none() {
                    s.late = Some(s.ask.clone());
                }
                s.ask = data[..8].to_vec();
                return Ok(());
            }
            let b = of(data[1]);
            let mchose = matches!(s.code, 0x0174 | 0x0115 | 0x01df);
            assert_eq!(u16::from_le_bytes([data[6], data[7]]) as usize, if mchose && b.0 == 1 { 504 } else { b.2 });
            let n = if b.0 == MACROS.0 { data[5] } else { data[2] };
            s.memory.insert((b.0, n), data[8..8 + b.2].to_vec());
            s.writes.push((b.0, n));
            Ok(())
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            let s = &mut *self.0.borrow_mut();
            let ask = s.late.take().filter(|a| !a.is_empty()).unwrap_or_else(|| s.ask.clone());
            let ask = s.stuck.clone().unwrap_or(ask);
            let r = match ask[1] {
                0x82 => s.answer(5, 0),
                0x83 => s.answer(0x41, ask[2]),
                0x84 => s.answer(0x44, 0),
                0x85 => s.answer(0x43, ask[5]),
                0x86 => s.answer(0x42, ask[2]),
                0x87 => vec![64, 0x11],
                _ => s.answer(0x49, 0),
            };
            buf[..8].copy_from_slice(&ask);
            buf[8..8 + r.len()].copy_from_slice(&r);
            // Only a request made while another was pending gets a late reply.
            s.late = Some(vec![]);
            Ok(buf.len() - s.cut)
        }
        fn pause(&self, _: u64) {}
    }

    fn fake(code: u16) -> Fake {
        let mut config = vec![0; 128];
        (config[3], config[0x0a], config[0x0b], config[0x18]) = (1, 11, 0x20, 10);
        config[0x3a..0x62].copy_from_slice(&[4, 0x47].repeat(20));
        config[0x75..0x7e].fill(4);
        config[0x7e..].copy_from_slice(&END);
        let mut memory = HashMap::from([((4, 0), config), ((9, 0), vec![0; 512]), ((2, 0), vec![0; 384])]);
        let m = MODELS.iter().find(|m| m.codes.contains(&code)).unwrap_or(&MODELS[0]);
        // One more MCHOSE layer would be other memory.
        for l in 0..if m.mchose { 3 } else { 4 } {
            let mut keys = vec![0; 512];
            for (k, slot) in place(m).iter().filter(|_| l == 0) {
                keys[4 * slot + 3] = usages(k.id).first().copied().unwrap_or(0);
            }
            memory.insert((1, l), keys);
        }
        if m.mchose {
            memory.get_mut(&(1, 1)).unwrap()[0] = 8;
            memory.insert((9, 0), vec![9; 512]);
        }
        (0..8).for_each(|n| drop(memory.insert((3, n), vec![0; 512])));
        Fake(RefCell::new(State { code, memory, ..Default::default() }))
    }

    fn value(k: &mut impl Driver, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).map_or(Value::Null, |s| s.value)
    }

    #[test]
    fn models() {
        for (m, keys) in MODELS.iter().zip([87, 87, 80, 99, 87, 82, 99]) {
            let all = place(m);
            let mut slots: Vec<usize> = all.iter().map(|k| k.1).collect();
            slots.sort_unstable();
            slots.dedup();
            assert_eq!((all.len(), slots.len()), (keys, keys), "{}", m.name);
            assert!(slots.iter().all(|s| *s < PLANE));
        }
        for cable in [true, false] {
            assert_eq!(Aula::new(&fake(0x00cd), cable).unwrap().name(), "AULA F75");
            // The F99 Pro, whose layout is unknown.
            let f = fake(0x0158);
            assert!(Aula::new(&f, cable).is_err() && f.0.borrow().writes.is_empty());
        }
    }

    #[test]
    fn repeated_reply() {
        let f = fake(K99);
        let mut k = Aula::new(&f, true).unwrap();
        // The first layer, which would end up in the second.
        f.0.borrow_mut().stuck = Some(vec![6, 0x83, 0, 0, 1, 0, 0xf8, 1]);
        assert_eq!(k.write("aula_keymap", &json!({ "31": { "f": "00000005" } })), Err(Error::Offline));
        assert!(f.0.borrow().writes.is_empty());
        f.0.borrow_mut().stuck = None;
        k.write("aula_keymap", &json!({ "31": { "f": "00000005" } })).unwrap();
        assert_eq!(f.0.borrow().writes, [(1, 1)]);
    }

    #[test]
    fn mchose() {
        let f = fake(0x0174);
        assert!(Aula::new(&f, false).is_err());
        let mut k = Aula::new(&f, true).unwrap();
        let before = f.0.borrow().memory[&(4, 0)].clone();
        assert_eq!((k.name().as_str(), value(&mut k, "battery")), ("MCHOSE GX87", json!("64 %")));
        let v = json!({ "effect": "wave-color", "colors": ["#123456"] });
        k.write(EFFECT, &v).unwrap();
        assert_eq!((value(&mut k, EFFECT), &f.0.borrow().memory[&(9, 0)][231..234]), (v, &[0x12, 0x34, 0x56][..]));
        for (id, v) in [(BRIGHTNESS, json!(9)), (RATE, json!(3)), (LATENCY, json!(true)), ("aula_win_lock", json!(true)), ("aula_mac", json!(true)), ("aula_badge_color", json!(6)), (SLEEP, json!(1.5))] {
            k.write(id, &v).unwrap();
            assert_eq!(value(&mut k, id), v, "{id}");
        }
        let after = f.0.borrow().memory[&(4, 0)].clone();
        let changed: Vec<_> = (0..128).filter(|i| before[*i] != after[*i]).map(|i| (i, after[i])).collect();
        assert_eq!(changed, [(1, 3), (3, 0), (0x0f, 1), (0x18, 3), (0x1b, 1), (0x1d, 6), (0x4e, 9), (0x4f, 0x40)]);
        // What these two have in the place of their level is something else.
        for e in ["windmill", "blossom", "keys"] {
            let v = json!({ "effect": e, "keys": {} });
            k.write(EFFECT, &v).unwrap();
            assert_eq!((&value(&mut k, EFFECT)["effect"], value(&mut k, BRIGHTNESS)), (&json!(e), Value::Null));
            k.write(BRIGHTNESS, &json!(1)).unwrap();
        }
        assert_eq!(f.0.borrow().memory[&(4, 0)][0x0f + 1..], [&after[0x10..]].concat());
        k.write("aula_keymap_2", &json!({ "31": { "n": "00000005" } })).unwrap();
        assert_eq!((&value(&mut k, "aula_keymap_2")["31"], &f.0.borrow().memory[&(1, 2)][36..40]), (&json!({ "n": "00000005" }), &[0, 0, 0, 5][..]));
        assert!(k.write("aula_keymap_2", &json!({ "31": { "f": "00000005" } })).is_err());
        for id in [DEBOUNCE, TAP, MACRO_LIST, "aula_badge_speed", "aula_side", "other", SLEEP] {
            assert!(value(&mut k, id).is_null() == (id != SLEEP) && k.write(id, &json!(31)).is_err(), "{id}");
        }
        assert!(k.read().unwrap().iter().all(|s| !matches!(&s.kind, Kind::KeyMap { actions, .. } if actions.iter().any(|a| parse(&json!(a.value)).is_none()))));
        f.0.borrow_mut().memory.get_mut(&(4, 0)).unwrap()[at::SLEEP] = 61;
        assert!(value(&mut k, SLEEP).is_null());
        // Busy, it answers with zeros.
        f.0.borrow_mut().memory.get_mut(&(1, 0)).unwrap().fill(0);
        f.0.borrow_mut().writes.clear();
        assert_eq!(k.write("aula_keymap", &json!({ "31": { "n": "00000005" } })), Err(Error::Offline));
        assert!(f.0.borrow().writes.is_empty());
    }

    #[test]
    fn functions_are_valid() {
        let m = Macro { id: 3, name: "One".into(), repeat: Default::default(), events: vec![] };
        let all = actions(&MODELS[0], &[m]);
        for (i, a) in all.iter().enumerate() {
            assert!(parse(&json!(a.value)).is_some_and(|e| text(&e) == a.value), "{a:?}");
            assert!(all[..i].iter().all(|b| b.value != a.value), "{a:?}");
        }
        assert_eq!(parse(&json!("00000506")), Some([0, 5, 0, 6]));
        assert_eq!(parse(&json!("ff050607")), Some([0, 5, 6, 7]));
        for v in [json!("00010000"), json!("0000050"), json!("07000003"), json!("ññññ"), json!(5), json!("0e000000")] {
            assert_eq!(parse(&v), None, "{v}");
        }
    }

    #[test]
    fn lights() {
        for cable in [true, false] {
            let f = fake(0x010b);
            let mut k = Aula::new(&f, cable).unwrap();
            assert_eq!(value(&mut k, EFFECT), json!({ "effect": "wave", "direction": 1 }));
            let before = f.0.borrow().memory[&(4, 0)].clone();
            let v = json!({ "effect": "wave-color", "colors": ["#123456"], "direction": 2 });
            k.write(EFFECT, &v).unwrap();
            assert_eq!(value(&mut k, EFFECT), v);
            assert_eq!(f.0.borrow().memory[&(9, 0)][231..234], [0x12, 0x34, 0x56]);
            assert_eq!(f.0.borrow().memory[&(9, 0)][0x1fa..0x1fc], END);
            k.write(BRIGHTNESS, &json!(2)).unwrap();
            k.write(EFFECT_SPEED, &json!(1)).unwrap();
            let after = f.0.borrow().memory[&(4, 0)].clone();
            let changed: Vec<_> = (0..128).filter(|i| before[*i] != after[*i]).map(|i| (i, after[i])).collect();
            assert_eq!(changed, [(0x3a + 20, 0x82), (0x3b + 20, 0x10)]);

            let mut keys = Map::new();
            keys.insert("31".into(), json!("#0a0b0c"));
            k.write(EFFECT, &json!({ "effect": "keys", "keys": keys })).unwrap();
            let now = value(&mut k, EFFECT);
            assert_eq!((&now["keys"]["31"], &now["keys"]["59"]), (&json!("#0a0b0c"), &json!("#000000")));
            assert_eq!([9, 9 + PLANE, 9 + 2 * PLANE].map(|i| f.0.borrow().memory[&(2, 0)][i]), [10, 11, 12]);
            assert_eq!((value(&mut k, BRIGHTNESS), value(&mut k, EFFECT_SPEED)), (json!(4), Value::Null));
            f.0.borrow_mut().writes.clear();
            for v in [json!({ "effect": "wave-color" }), json!({ "effect": "x" }), json!({ "effect": "keys", "keys": { "999": "#000000" } }), json!({ "effect": "wave", "direction": 3 }), json!({ "effect": "spectrum", "colors": ["#000000"] })] {
                assert!(matches!(k.write(EFFECT, &v), Err(Error::Invalid(_))), "{v}");
            }
            k.write(EFFECT, &now).unwrap();
            assert!(f.0.borrow().writes.is_empty());
        }
    }

    #[test]
    fn the_rest_of_the_configuration() {
        let f = fake(0x010b);
        let mut k = Aula::new(&f, true).unwrap();
        for (id, v) in [(DEBOUNCE, json!(5)), (SLEEP, json!(1.5)), (TAP, json!(200)), ("aula_side", json!(4)), ("aula_side_color", json!(6)), ("aula_badge_brightness", json!(3)), ("aula_badge_speed", json!(2))] {
            k.write(id, &v).unwrap();
            assert_eq!(value(&mut k, id).as_f64(), v.as_f64(), "{id}");
        }
        let c = f.0.borrow().memory[&(4, 0)].clone();
        assert_eq!([c[3], c[0x18], c[0x16], c[0x12], c[0x13], c[0x1e], c[0x1f]], [4, 3, 10, 4, 6, 3, 2]);
        for (id, v) in [(DEBOUNCE, json!(0)), (SLEEP, json!(128)), (TAP, json!(-1)), ("aula_side", json!(5)), (BRIGHTNESS, json!(5)), ("other", json!(1))] {
            assert!(matches!(k.write(id, &v), Err(Error::Invalid(_))), "{id}");
        }
        assert!(Aula::new(&fake(0x00cd), true).unwrap().write("aula_badge", &json!(1)).is_err());
        f.0.borrow_mut().writes.clear();
        f.0.borrow_mut().memory.get_mut(&(4, 0)).unwrap()[0x7f] = 0;
        assert!(k.read().is_err() && k.write(DEBOUNCE, &json!(1)).is_err() && f.0.borrow().writes.is_empty());
    }

    #[test]
    fn functions_and_macros() {
        for cable in [true, false] {
            let f = fake(0x010b);
            let mut k = Aula::new(&f, cable).unwrap();
            assert_eq!(value(&mut k, "aula_keymap")["31"], json!({ "n": "00000004", "f": "00000000" }));
            assert!(value(&mut k, "aula_keymap").get("59").is_none());
            k.write("aula_keymap", &json!({ "31": { "n": "00000506", "f": "020000e9" } })).unwrap();
            assert_eq!(value(&mut k, "aula_keymap")["31"], json!({ "n": "00000506", "f": "020000e9" }));
            assert_eq!(f.0.borrow().memory[&(1, 0)][36..40], [0, 5, 0, 6]);
            assert_eq!((f.0.borrow().writes.clone(), &f.0.borrow().memory[&(1, 1)][0x1fe..]), (vec![(1, 0), (1, 1)], &END[..]));

            let list = json!([
                { "id": 1, "name": "Hi", "events": [{ "t": "down", "key": 4 }, { "t": "wait", "ms": 70000 }, { "t": "up", "key": 4 }] },
                { "id": 3, "name": "Click", "events": [{ "t": "press", "button": 3 }, { "t": "release", "button": 3 }, { "t": "wheel", "up": false }] },
            ]);
            k.write(MACRO_LIST, &list).unwrap();
            assert_eq!(value(&mut k, MACRO_LIST), list);
            let raw = f.0.borrow().memory[&(3, 0)].clone();
            assert_eq!(raw[..25], [12, 0, 13, 0, 25, 0, 1, 0, 26, 0, 23, 0, 4, b'H', 0, b'i', 0, 0x11, 0x11, 0x70, 4, 0x90, 0, 0, 4]);
            k.write("aula_keymap_2", &json!({ "31": { "f": "03020100" } })).unwrap();
            assert!(matches!(k.write(MACRO_LIST, &json!([list[1]])), Err(Error::Invalid(_))));
            // Pointer movement, which this app does not write, stays where it was.
            f.0.borrow_mut().memory.get_mut(&(3, 0)).unwrap()[17] = 0x30;
            assert!(k.read().unwrap().iter().any(|s| matches!(&s.kind, Kind::Macros { taken, .. } if *taken == [1])));
            assert!(k.write(MACRO_LIST, &list).is_err());
            let good = std::mem::replace(f.0.borrow_mut().memory.get_mut(&(3, 0)).unwrap(), vec![0xff; 512]);
            let left = k.read().unwrap();
            assert!(left.iter().any(|s| s.id == "aula_keymap") && left.iter().all(|s| s.id != MACRO_LIST) && k.write(MACRO_LIST, &json!([])).is_err());
            f.0.borrow_mut().memory.insert((3, 0), good);
            let mut long = list[1].clone();
            long["events"] = Value::Array([json!({ "t": "down", "key": 5 }), json!({ "t": "up", "key": 5 })].into_iter().cycle().take(600).collect());
            k.write(MACRO_LIST, &json!([long])).unwrap();
            assert_eq!(value(&mut k, MACRO_LIST), json!([long]));
            assert_eq!(f.0.borrow().memory[&(3, 0)][17], 0x30);
            k.write(MACRO_LIST, &json!([])).unwrap();
            assert_eq!(value(&mut k, MACRO_LIST), json!([]));
            for m in [json!({ "t": "press", "button": 4 }), json!({ "t": "wait", "ms": 5 })] {
                assert!(k.write(MACRO_LIST, &json!([{ "id": 2, "name": "x", "events": [m, { "t": "release", "button": 4 }] }])).is_err());
            }
            long["events"] = Value::Array(long["events"].as_array().unwrap().iter().cycle().take(1100).cloned().collect());
            assert!(k.write(MACRO_LIST, &json!([long])).is_err());
        }
    }

    #[test]
    fn late_lost_or_short_replies() {
        let f = fake(0x010b);
        let mut k = Aula::new(&f, true).unwrap();
        // What was asked before arrives as the answer to the next request.
        f.0.borrow_mut().late = None;
        k.write("aula_keymap", &json!({ "31": { "n": "00000005" } })).unwrap();
        assert_eq!(f.0.borrow().memory[&(1, 0)][36..44], [0, 0, 0, 5, 0, 0, 0, 0x1d]);
        k.read().unwrap();
        f.0.borrow_mut().late = None;
        k.write(DEBOUNCE, &json!(1)).unwrap();
        let keys = std::mem::replace(f.0.borrow_mut().memory.get_mut(&(1, 0)).unwrap(), vec![0; 512]);
        f.0.borrow_mut().writes.clear();
        for id in ["aula_keymap", "aula_keymap_mac"] {
            assert!(k.write(id, &json!({ "31": { "n": "00000006" } })).is_err() && f.0.borrow().writes.is_empty(), "busy, all zeros");
        }
        f.0.borrow_mut().memory.insert((1, 0), keys);
        f.0.borrow_mut().cut = 1;
        f.0.borrow_mut().writes.clear();
        assert!(matches!(k.write("aula_keymap", &json!({ "31": { "n": "00000006" } })), Err(Error::Offline)) && f.0.borrow().writes.is_empty());

        let mut k = Aula::new(&f, false).unwrap();
        f.0.borrow_mut().lost = 4;
        k.write(DEBOUNCE, &json!(3)).unwrap();
        assert_eq!(value(&mut k, DEBOUNCE), 3);
        f.0.borrow_mut().refused = 2;
        k.write(DEBOUNCE, &json!(4)).unwrap();
        assert_eq!(value(&mut k, DEBOUNCE), 4);
        f.0.borrow_mut().lost = 5;
        assert_eq!(k.read().err(), Some(Error::Offline));
        f.0.borrow_mut().inbox.push_back(Aula::<&Fake>::frame(NOTICE, 1, 0, 0, &[2, 1]));
        assert!(k.reconnected() && !k.reconnected());
    }

    #[test]
    fn what_is_offered_and_only_that() {
        for cable in [true, false] {
            crate::fuzz::contract(&mut Aula::new(&fake(0x010b), cable).unwrap(), &[]);
        }
    }
}
