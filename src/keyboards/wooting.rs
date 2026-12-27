// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 The Hubless contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the original's MIT license: THIRD_PARTY.md.
//! Wooting with ARM firmware: profiles, actuation, Rapid Trigger, key functions, opposite keys and brightness. Protocol follows Hubless (MIT).
//!
//! Commands are 8-byte feature reports and settings are protobuf: unknown data is written back untouched.

use super::{drunkdeer::changes, *};
use crate::usages::{self as names, MODIFIERS};
use serde_json::Map;

const VID: u16 = 0x31e3;
/// Models with the older processor lack this page.
const PAGE: u16 = 0xff55;
const RAM: u8 = 0;

mod cmd {
    pub const SAVE_RGB: u8 = 8;
    pub const CURRENT_PROFILE: u8 = 11;
    pub const ACTIVATE: u8 = 23;
    pub const RGB_ROWS: [u8; 2] = [35, 36];
    pub const RELOAD: u8 = 38;
    pub const PROFILE: u8 = 39;
    pub const KEYS: u8 = 48;
    pub const TRAVEL_KEYS: u8 = 49;
    pub const RGB_CORE: u8 = 50;
    pub const ADVANCED: u8 = 52;
    pub const SAVE_ADVANCED: u8 = 53;
    pub const METADATA: u8 = 55;
    pub const RT_KEYS: u8 = 61;
}
mod report {
    pub const RGB_ROWS: [u8; 2] = [0x0e, 0x0f];
    pub const PROFILE: u8 = 0x11;
    pub const KEYS: u8 = 0x14;
    pub const TRAVEL_KEYS: u8 = 0x15;
    pub const RGB_CORE: u8 = 0x16;
    pub const ADVANCED: u8 = 0x18;
    pub const RT_KEYS: u8 = 0x1d;
}
/// ID and size of the output reports.
const SIZES: [(u8, usize); 6] = [(1, 32), (2, 62), (3, 254), (4, 510), (5, 1022), (6, 2046)];

macro_rules! ids {
    ($($slot:literal)*) => {
        [$([concat!("actuation_", $slot), concat!("rapid_trigger_", $slot), concat!("rt_press_", $slot), concat!("rt_release_", $slot), concat!("rt_continuous_", $slot), concat!("tachyon_", $slot), concat!("brightness_", $slot), concat!("keymap_", $slot), concat!("keymap_fn2_", $slot), concat!("travel_", $slot)]),*]
    };
}
/// One ID per profile, so what was saved for one is never written to another.
const IDS: [[&str; 10]; 4] = ids!(1 2 3 4);
const PAIR: &str = "opposite_";
/// Pairs shown, and advanced keys of any kind the keyboard holds.
const PAIRS: usize = 8;
const ADVANCED: usize = 40;
/// A key without a function. On the other layers it does what it does on the first one.
const NONE: u8 = 0xff;
const COLUMNS: usize = 21;

/// Keys of the shared layout in the matrix, per OpenRGB (GPL-2.0-or-later). The smaller keyboards have part of the same one.
#[rustfmt::skip]
const BIG: [&[u8]; 6] = [
    &[110, 0, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 123, 124, 126, 125],
    &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 75, 80, 85, 90, 95, 100, 105],
    &[16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 42, 76, 81, 86, 91, 96, 101, 106],
    &[30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 0, 0, 0, 92, 97, 102],
    &[44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 0, 57, 0, 83, 0, 93, 98, 103, 108],
    &[58, 127, 60, 0, 0, 0, 61, 0, 0, 0, 62, 128, 59, 64, 79, 84, 89, 0, 99, 104],
];
#[rustfmt::skip]
const EIGHTY: [&[u8]; 6] = [
    &[110, 112, 113, 114, 115, 116, 117, 118, 119, 0, 120, 121, 122, 123, 0, 124, 126],
    &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 0, 15, 75, 80],
    &[16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 0, 42, 76, 81],
    &[30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 0, 43],
    &[44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 0, 0, 57, 83],
    &[58, 127, 60, 0, 0, 0, 61, 0, 0, 0, 62, 128, 59, 0, 79, 84, 89],
];

#[derive(Clone, Debug, PartialEq)]
enum Data {
    Num(u64),
    Bytes(Vec<u8>),
}
type Msg = Vec<(u64, Data)>;

fn broken<T>() -> Result<T> {
    Err(Error::Rejected("unknown response".into()))
}

fn varint(b: &mut &[u8]) -> Result<u64> {
    let mut v = 0;
    for shift in (0..63).step_by(7) {
        let Some((x, rest)) = b.split_first() else { return broken() };
        *b = rest;
        v |= ((x & 0x7f) as u64) << shift;
        if x & 0x80 == 0 {
            return Ok(v);
        }
    }
    broken()
}

fn decode(mut b: &[u8]) -> Result<Msg> {
    let mut out = vec![];
    while !b.is_empty() {
        let key = varint(&mut b)?;
        out.push((key >> 3, match key & 7 {
            0 => Data::Num(varint(&mut b)?),
            2 => {
                let n = varint(&mut b)?;
                let Some((data, rest)) = usize::try_from(n).ok().and_then(|n| b.split_at_checked(n)) else { return broken() };
                b = rest;
                Data::Bytes(data.to_vec())
            }
            _ => return broken(),
        }));
    }
    Ok(out)
}

fn put(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn encode(m: &Msg) -> Vec<u8> {
    let mut out = vec![];
    for (f, d) in m {
        match d {
            Data::Num(v) => {
                put(&mut out, f << 3);
                put(&mut out, *v);
            }
            Data::Bytes(b) => {
                put(&mut out, f << 3 | 2);
                put(&mut out, b.len() as u64);
                out.extend(b);
            }
        }
    }
    out
}

fn num(m: &Msg, field: u64) -> Option<u64> {
    m.iter().find_map(|(f, d)| match d {
        Data::Num(v) if *f == field => Some(*v),
        _ => None,
    })
}

fn sub(m: &Msg, field: u64) -> Option<&[u8]> {
    m.iter().find_map(|(f, d)| match d {
        Data::Bytes(b) if *f == field => Some(&b[..]),
        _ => None,
    })
}

fn set(m: &mut Msg, field: u64, d: Data) {
    match m.iter_mut().find(|(f, _)| *f == field) {
        Some(x) => x.1 = d,
        None => m.push((field, d)),
    }
    m.sort_by_key(|(f, _)| *f);
}

fn all(m: &Msg, field: u64) -> impl Iterator<Item = &[u8]> {
    m.iter().filter_map(move |(f, d)| match d {
        Data::Bytes(b) if *f == field => Some(&b[..]),
        _ => None,
    })
}

fn packed(mut b: &[u8]) -> Result<Vec<u64>> {
    let mut out = vec![];
    while !b.is_empty() {
        out.push(varint(&mut b)?);
    }
    Ok(out)
}

fn pack(v: &[u64]) -> Data {
    let mut out = vec![];
    v.iter().for_each(|v| put(&mut out, *v));
    Data::Bytes(out)
}

/// Edits the message in field 1, where the settings live, and leaves the rest alone.
fn edit(raw: &[u8], f: impl FnOnce(&mut Msg)) -> Result<Vec<u8>> {
    let mut top = decode(raw)?;
    let Some(inner) = sub(&top, 1) else { return broken() };
    let mut m = decode(inner)?;
    f(&mut m);
    set(&mut top, 1, Data::Bytes(encode(&m)));
    Ok(encode(&top))
}

fn to_code(mm: f64) -> u64 {
    0x4000 | (mm / 4.0 * 16383.0).round() as u64
}

fn to_mm(code: u64) -> f64 {
    ((code & 0x3fff) as f64 / 16383.0 * 400.0).round() / 100.0
}

#[derive(Debug, PartialEq)]
struct Travel {
    actuation: f64,
    rapid: bool,
    press: f64,
    release: f64,
    continuous: bool,
    tachyon: bool,
}

impl Travel {
    fn parse(raw: &[u8]) -> Result<Self> {
        let top = decode(raw)?;
        let Some(inner) = sub(&top, 1) else { return broken() };
        let m = decode(inner)?;
        let mm = |f, default: f64| num(&m, f).map_or(default, to_mm);
        let press = mm(4, 0.15);
        Ok(Travel { actuation: mm(1, 2.0), rapid: num(&m, 3) == Some(1), press, release: mm(8, press), continuous: num(&m, 7) == Some(0), tachyon: num(&m, 5) == Some(1) })
    }
}

/// The keyboard numbers its functions its own way. The source gives no code for the numeric keypad.
fn code(usage: u8) -> Option<u8> {
    Some(match usage {
        4..=0x31 | 0x33..=0x52 => usage - 3,
        0x32 => 0x2f,
        0x64 => 0x61,
        0x65 => 0x77,
        0x68..=0x73 => usage + 3,
        MODIFIERS..=0xe7 => usage - MODIFIERS + 0x63,
        _ => return None,
    })
}

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, code: u8| out.push(Action { group, label, value: format!("{code:02x}") });
    for (l, c) in [("Same as without Fn", NONE), ("Fn", 0xe7), ("Fn2", 0xea), ("Fn3", 0xeb), ("Profile 1", 0xe5), ("Profile 2", 0xe2), ("Profile 3", 0xe3), ("Profile 4", 0xe4), ("Cycle profile", 0xec), ("Lock the keyboard", 0xe8), ("Sleep computer", 0xd2)] {
        add("Special", l.into(), c);
    }
    for u in names::all() {
        if let Some(c) = code(u.key) {
            add(u.group, u.label, c);
        }
    }
    for (l, c) in [("Volume up", 0xc4), ("Volume down", 0xc5), ("Mute", 0xc3), ("Play/pause", 0xc2), ("Next track", 0xc0), ("Previous track", 0xc1), ("Media player", 0xc6), ("Mail", 0xc7), ("Calculator", 0xc8), ("My computer", 0xc9), ("Search", 0xca), ("Browser", 0xcb), ("Browser back", 0xcc), ("Browser forward", 0xcd), ("Screen brightness up", 0xd7), ("Screen brightness down", 0xd6)] {
        add("Media", l.into(), c);
    }
    for (l, c) in [("Left click", 0xd8), ("Right click", 0xd9), ("Middle click", 0xda), ("Back", 0xdb), ("Forward", 0xdc)] {
        add("Mouse", l.into(), c);
    }
    for (l, c) in [("Brightness up", 0xe0), ("Brightness down", 0xe1), ("Next effect", 0xe6)] {
        add("Lighting", l.into(), c);
    }
    out
}

/// Functions by row and column. A row without data has nothing assigned.
fn rows(raw: &[u8]) -> Result<Vec<Vec<u8>>> {
    all(&decode(raw)?, 1).map(|r| Ok(sub(&decode(r)?, 1).map_or(vec![NONE; COLUMNS], <[u8]>::to_vec))).collect()
}

fn cell(rows: &[Vec<u8>], id: usize) -> Option<u8> {
    rows.get(id >> 5)?.get(id & 31).copied()
}

/// Keys with a function, with their matrix number: row by 32, plus column. Named after what they do without Fn, which is
/// all the keyboard tells.
fn place(base: &[Vec<u8>], names: &[Action]) -> Vec<(Key, usize)> {
    let used: Vec<usize> = base.iter().take(7).enumerate().flat_map(|(r, row)| row.iter().take(31).enumerate().filter(|(_, c)| **c != NONE).map(move |(c, _)| r << 5 | c)).collect();
    let name = |id: usize| {
        let c = cell(base, id).unwrap_or(NONE);
        names.iter().find(|a| c != NONE && a.value == format!("{c:02x}")).map_or_else(|| unnamed(id), |a| intern(&a.label))
    };
    let mut out: Vec<(Key, usize)> = used.iter().map(|id| (Key::new(*id as u8 + 1, name(*id), (id >> 5) as u8, (id & 31) as f32, 1.0), *id)).collect();
    // A keypad has too few keys to tell where they are.
    if used.len() < 50 {
        return out;
    }
    // The 80HE has F1 in the second column and the others, in the third.
    let table = if used.contains(&1) { &EIGHTY } else { &BIG };
    let shared = |id: usize| table.get(id >> 5)?.get(id & 31).copied().filter(|k| *k != 0);
    let mut spare = 130..;
    let mut taken = vec![];
    let mut drawn: Vec<Key> = used.iter().map(|id| match shared(*id).filter(|k| !taken.contains(k)) {
        Some(k) => {
            taken.push(k);
            Key::new(k, "", 0u8, 0.0, 1.0)
        }
        // Neither the layout nor the space for the others knows them.
        None => Key::control(spare.next().unwrap_or(255), unnamed(*id), Form::Key),
    }).collect();
    let slots: Vec<(u8, usize)> = drawn.iter().map(|k| k.id).zip(used).collect();
    keys::arrange(&mut drawn, slots, None);
    for ((k, _), d) in out.iter_mut().zip(drawn) {
        *k = Key { id: k.id, label: k.label, ..d };
    }
    out
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    // ISO: with nothing at the end of the row of Q.
    let base = |table: &[&[u8]]| -> Vec<Vec<u8>> { table.iter().enumerate().map(|(r, row)| row.iter().map(|k| if *k == 0 || (r, *k) == (2, 42) { NONE } else { 1 }).collect()).collect() };
    let mut sixty = base(&BIG.map(|r| &r[..r.len().min(14)]));
    sixty[0].clear();
    [("Wooting Two", base(&BIG)), ("Wooting One", base(&BIG.map(|r| &r[..r.len().min(17)]))), ("Wooting 80HE", base(&EIGHTY)), ("Wooting 60HE", sixty)].map(|(n, b)| (n.into(), place(&b, &[]).into_iter().map(|k| k.0).collect())).into()
}

fn unnamed(id: usize) -> &'static str {
    intern(&format!("Key {}-{}", (id >> 5) + 1, (id & 31) + 1))
}

/// Keys with their own actuation, as code by 65536 plus key.
fn own_points(raw: &[u8]) -> Result<Vec<u64>> {
    Ok(all(&decode(raw)?, 4).map(|e| packed(sub(&decode(e)?, 1).unwrap_or_default())).collect::<Result<Vec<_>>>()?.concat())
}

/// Keys with their own Rapid Trigger and its settings, by groups.
fn groups(raw: &[u8]) -> Result<Vec<(Vec<u64>, Msg)>> {
    all(&decode(raw)?, 1).map(|g| {
        let m = decode(g)?;
        Ok((packed(sub(&m, 1).unwrap_or_default())?, decode(sub(&m, 2).unwrap_or_default())?))
    }).collect()
}

/// The two keys of an advanced key that gives priority to the last one pressed.
fn pair(m: &Msg) -> Option<[usize; 2]> {
    let other = num(&decode(sub(m, 4)?).ok()?, 1).unwrap_or(0);
    Some([num(m, 8).unwrap_or(0) as usize, other as usize])
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    ((d.vendor_id(), d.usage_page()) == (VID, PAGE)).then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let name = d.product_string().map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Wooting keyboard").to_string();
    // The last digit changes with the kind of gamepad it emulates.
    Ok(vec![Box::new(Wooting::new(crate::device::open(api, d).map_err(io)?, d.product_id() & 0xfff0, name))])
}

#[cfg(test)]
pub fn fake(io: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Wooting::new(io, 0, String::new()))
}

struct Wooting<P: Port> {
    io: P,
    pid: u16,
    name: String,
    /// Opposite keys of the profile in use, with those turned off, which the keyboard forgets.
    pairs: (u8, Vec<[usize; 2]>),
    /// Travel of the whole keyboard in the last reading.
    travel: Option<Travel>,
}

impl<P: Port> Wooting<P> {
    fn new(io: P, pid: u16, name: String) -> Self {
        Wooting { io, pid, name, pairs: (0, vec![]), travel: None }
    }

    fn command(&self, id: u8, slot: u8) -> Result<Vec<u8>> {
        self.layer_command(id, slot, 0)
    }

    fn layer_command(&self, id: u8, slot: u8, layer: u8) -> Result<Vec<u8>> {
        drain(&self.io)?;
        self.io.feature(&[1, 0xd1, 0xda, id, slot, 0, layer, 0])?;
        let mut b = vec![0; 2048];
        // Other notifications arrive on the same interface.
        for _ in 0..32 {
            let n = self.io.read(&mut b, 1500)?.min(b.len());
            match &b[..n] {
                [] => return Err(Error::Offline),
                [_, 0xd1, 0xda, echo, status, lo, hi, data @ ..] if *echo == id => {
                    if *status != 0x88 {
                        return Err(Error::Rejected(format!("the keyboard rejected command {id}: {status:#04x}")));
                    }
                    return data.get(..u16::from_le_bytes([*lo, *hi]) as usize).map_or_else(broken, |d| Ok(d.to_vec()));
                }
                _ => {}
            }
        }
        Err(Error::Offline)
    }

    fn send(&self, kind: u8, flags: u8, data: &[u8]) -> Result<()> {
        self.send_to(&[kind, flags], data)
    }

    fn send_to(&self, head: &[u8], data: &[u8]) -> Result<()> {
        let body = [&[0xd1, 0xda], head, &(data.len() as u16).to_le_bytes(), data].concat();
        let Some((id, size)) = SIZES.iter().find(|(_, s)| *s >= body.len()) else { return invalid("the settings do not fit in a report") };
        self.io.write(&packet(size + 1, &[(0, &[*id]), (1, &body)]))
    }

    fn slot(&self) -> Result<u8> {
        match self.command(cmd::CURRENT_PROFILE, 0)?[..] {
            [s, ..] if (s as usize) < IDS.len() => Ok(s),
            _ => broken(),
        }
    }

    /// Live and in the profile's memory.
    fn send_both(&self, slot: u8, kind: u8, data: &[u8]) -> Result<()> {
        self.send(kind, RAM, data)?;
        self.send(kind, slot << 1 | 1, data)?;
        self.io.pause(25);
        Ok(())
    }

    /// Empty if the firmware does not have it.
    fn optional(&self, id: u8, slot: u8, layer: u8) -> Result<Vec<u8>> {
        match self.layer_command(id, slot, layer) {
            Err(Error::Rejected(_)) => Ok(vec![]),
            r => r,
        }
    }

    fn put_keys(&self, slot: u8, first: u8, v: &Value) -> Result<()> {
        let known = actions();
        let keys = place(&rows(&self.optional(cmd::KEYS, slot, 0)?)?, &known);
        let wanted = changes(&keys, v)?;
        if wanted.iter().any(|(_, l)| l.keys().any(|l| l != "n" && (l != "f" || first > 0))) {
            return invalid("unknown layer");
        }
        let mut out = vec![];
        for (layer, name) in [(first, "n"), (first + 1, "f")] {
            let new: Vec<_> = wanted.iter().filter_map(|(id, l)| Some((*id, l.get(name)?))).collect();
            if new.is_empty() {
                continue;
            }
            let raw = self.layer_command(cmd::KEYS, slot, layer)?;
            let now = rows(&raw)?;
            let mut table = now.clone();
            for (id, v) in new {
                let Some(old) = cell(&now, id) else { return invalid("unknown key") };
                if *v == format!("{old:02x}") {
                    continue;
                }
                let find = |v: &Value| known.iter().find(|a| *v == a.value).and_then(|a| u8::from_str_radix(&a.value, 16).ok());
                let Some(code) = find(v) else { return invalid("unknown function") };
                if layer == 0 && code == NONE {
                    return invalid("that function is only for the layers of the Fn keys");
                }
                if find(&format!("{old:02x}").into()).is_none() {
                    return invalid("that key has a function from another program that could not be restored");
                }
                table[id >> 5][id & 31] = code;
            }
            if table != now {
                let mut top = decode(&raw)?;
                let lines = top.iter_mut().filter_map(|(f, d)| if let (1, Data::Bytes(b)) = (*f, d) { Some(b) } else { None });
                for (line, new) in lines.zip(table) {
                    let mut m = decode(line)?;
                    set(&mut m, 1, Data::Bytes(new));
                    *line = encode(&m);
                }
                out.push((layer, encode(&top)));
            }
        }
        for (layer, data) in out {
            for flags in [RAM, slot << 1 | 1] {
                self.send_to(&[report::KEYS, flags, layer, 0, 0], &data)?;
            }
            self.io.pause(25);
        }
        Ok(())
    }

    /// Travel of each key: its own or the one of the whole keyboard, which `all` repeats.
    fn key_travel(&self, slot: u8, keys: &[(Key, usize)], t: &Travel) -> Result<Map<String, Value>> {
        let points = own_points(&self.command(cmd::TRAVEL_KEYS, slot)?)?;
        let groups = groups(&self.command(cmd::RT_KEYS, slot)?)?;
        Ok(keys.iter().map(|(k, id)| {
            let act = points.iter().find(|v| (**v & 0xff) as usize == *id).map_or(t.actuation, |v| to_mm(v >> 16));
            let own = groups.iter().find(|g| g.0.contains(&(*id as u64)));
            let mm = |f, default| own.map_or(default, |g| num(&g.1, f).map_or(default, to_mm));
            let mut all = Map::new();
            if points.iter().all(|v| (*v & 0xff) as usize != *id) {
                all.insert("act".into(), json!(t.actuation));
            }
            if own.is_none() {
                all.extend([("rt", json!(t.rapid)), ("down", json!(t.press)), ("up", json!(t.release))].map(|(f, v)| (f.to_string(), v)));
            }
            (k.id.to_string(), json!({ "act": act, "rt": own.is_some() || t.rapid, "down": mm(1, t.press), "up": mm(2, t.release), "all": all }))
        }).collect())
    }

    fn put_travel(&self, slot: u8, v: &Value) -> Result<()> {
        let keys = place(&rows(&self.optional(cmd::KEYS, slot, 0)?)?, &[]);
        let t = Travel::parse(&self.command(cmd::PROFILE, slot)?)?;
        let now = self.key_travel(slot, &keys, &t)?;
        let raw = [self.command(cmd::TRAVEL_KEYS, slot)?, self.command(cmd::RT_KEYS, slot)?];
        let (mut points, mut groups) = (own_points(&raw[0])?, groups(&raw[1])?);
        let old = (points.clone(), groups.clone());
        for (id, fields) in changes(&keys, &follow(&t, v))? {
            let was = &now[&(id + 1).to_string()];
            let mut new = was.clone();
            for (f, v) in fields {
                new[f] = match &f[..] {
                    "act" | "down" | "up" => json!(millimetres(v)?),
                    "rt" => json!(v.as_bool().map_or_else(|| invalid("rt must be true or false"), Ok)?),
                    "all" if v.is_object() => continue,
                    _ => return invalid("unknown field"),
                };
            }
            let follows = |f: &str| fields.get("all").is_some_and(|a| a.get(f).is_some());
            if follows("act") {
                points.retain(|v| (*v & 0xff) as usize != id);
            } else if new["act"] != was["act"] {
                points.retain(|v| (*v & 0xff) as usize != id);
                points.push(to_code(new["act"].as_f64().unwrap_or(0.0)) << 16 | id as u64);
            }
            if follows("rt") {
                groups.iter_mut().for_each(|g| g.0.retain(|k| *k != id as u64));
                continue;
            }
            if ["rt", "down", "up"].iter().all(|f| new[f] == was[f]) {
                continue;
            }
            if new["rt"] == false && t.rapid {
                return invalid("to turn it off on one key, turn off Rapid Trigger for the whole keyboard first");
            }
            let mut own = vec![(3, Data::Num(1))];
            for g in &mut groups {
                if g.0.contains(&(id as u64)) {
                    g.0.retain(|k| *k != id as u64);
                    own = g.1.clone();
                }
            }
            if new["rt"] == true {
                for (f, name) in [(1, "down"), (2, "up")] {
                    set(&mut own, f, Data::Num(to_code(new[name].as_f64().unwrap_or(0.0))));
                }
                match groups.iter_mut().find(|g| g.1 == own) {
                    Some(g) => {
                        g.0.push(id as u64);
                        g.0.sort();
                    }
                    None => groups.push((vec![id as u64], own)),
                }
            }
        }
        // What this app does not know of each message goes after its own part, in the order of the fields.
        let rebuild = |raw: &[u8], field: u64, new: Msg| -> Result<Vec<u8>> {
            let mut m: Msg = decode(raw)?.into_iter().filter(|f| f.0 != field).chain(new).collect();
            m.sort_by_key(|f| f.0);
            Ok(encode(&m))
        };
        if points != old.0 {
            let new = vec![(4, Data::Bytes(encode(&vec![(1, pack(&points))])))];
            self.send_both(slot, report::TRAVEL_KEYS, &rebuild(&raw[0], 4, new)?)?;
        }
        if groups != old.1 {
            let new = groups.iter().filter(|g| !g.0.is_empty()).map(|g| (1, Data::Bytes(encode(&vec![(1, pack(&g.0)), (2, Data::Bytes(encode(&g.1)))])))).collect();
            self.send_both(slot, report::RT_KEYS, &rebuild(&raw[1], 1, new)?)?;
        }
        Ok(())
    }

    fn put_pair(&mut self, slot: u8, n: usize, v: &Value) -> Result<()> {
        let keys = place(&rows(&self.optional(cmd::KEYS, slot, 0)?)?, &[]);
        let id = |f: &str| keys.iter().find(|k| v[f] == k.0.id).map(|k| k.1);
        let (Some(on), Some(a), Some(b)) = (v["on"].as_bool(), id("a"), id("b")) else { return invalid("expected two keys") };
        if a == b {
            return invalid("the two keys must be different");
        }
        let mut entries: Vec<Msg> = all(&decode(&self.command(cmd::ADVANCED, slot)?)?, 1).map(decode).collect::<Result<_>>()?;
        self.keep_pairs(slot, &entries.iter().filter_map(pair).collect::<Vec<_>>(), &keys);
        let Some(old) = self.pairs.1.get(n).copied() else { return invalid("unknown setting") };
        let at = entries.iter().position(|m| pair(m).is_some_and(|p| same_pair(p, old)));
        if let Some(i) = at {
            entries.remove(i);
        }
        if on {
            let taken = |k: usize| entries.iter().any(|m| num(m, 8).unwrap_or(0) == k as u64 || pair(m).is_some_and(|p| p.contains(&k)));
            if taken(a) || taken(b) {
                return invalid("one of the keys already has another function");
            }
            if entries.len() >= ADVANCED {
                return invalid("it does not fit in the keyboard memory");
            }
            let new = vec![(4, Data::Bytes(encode(&vec![(1, Data::Num(b as u64)), (2, Data::Num(0))]))), (8, Data::Num(a as u64)), (9, Data::Num(0))];
            entries.insert(at.unwrap_or(entries.len()), new);
        }
        if on || at.is_some() {
            let mut top: Msg = entries.iter().map(|m| (1, Data::Bytes(encode(m)))).collect();
            top.extend([(2, Data::Num(0)), (3, Data::Num(entries.len() as u64))]);
            self.send(report::ADVANCED, RAM, &encode(&top))?;
            self.command(cmd::SAVE_ADVANCED, slot)?;
            self.io.pause(25);
        }
        self.pairs.1[n] = [a, b];
        Ok(())
    }

    fn keep_pairs(&mut self, slot: u8, live: &[[usize; 2]], keys: &[(Key, usize)]) {
        if self.pairs.0 != slot {
            self.pairs = (slot, vec![]);
        }
        if let [a, b, ..] = keys {
            remember_pairs(&mut self.pairs.1, live, [a.1, b.1], PAIRS);
        }
    }

    fn read_keys(&mut self, slot: u8, t: &Travel, out: &mut Vec<Setting>) -> Result<()> {
        let layers = (0..3).map(|l| rows(&self.optional(cmd::KEYS, slot, l)?)).collect::<Result<Vec<_>>>()?;
        let actions = actions();
        let keys = place(&layers[0], &actions);
        if keys.is_empty() {
            return Ok(());
        }
        let list: Vec<Key> = keys.iter().map(|k| k.0.clone()).collect();
        let [.., keymap, second, travel] = IDS[slot as usize];
        let text = |l: usize, id| cell(&layers[l], id).map(|c| format!("{c:02x}"));
        for (id, label, first, names) in [(keymap, "Key assignments", 0, &["Normal", "With Fn"][..]), (second, "Key assignments: Fn2", 2, &["With Fn2"])] {
            if layers[first].is_empty() {
                continue;
            }
            let value: Map<_, _> = keys.iter().map(|(k, id)| (k.id.to_string(), names.iter().zip(["n", "f"]).enumerate().filter_map(|(l, (_, n))| Some((n.to_string(), json!(text(first + l, *id)?)))).collect::<Map<_, _>>().into())).collect();
            out.push(Setting { id, group: "Keys", label: label.into(), kind: Kind::KeyMap { keys: list.clone(), actions: actions.clone(), layers: names.to_vec(), combo: "none" }, value: value.into(), help: "Each key is named after what it does without Fn." });
        }
        let value = self.key_travel(slot, &keys, t)?;
        out.push(Setting { id: travel, group: "Keys", label: "Actuation and Rapid Trigger by key".into(), kind: Kind::KeyTravel { keys: list.clone(), max: 4.0 }, value: value.into(), help: "" });

        let pairs: Vec<_> = all(&decode(&self.command(cmd::ADVANCED, slot)?)?, 1).filter_map(|m| pair(&decode(m).ok()?)).collect();
        self.keep_pairs(slot, &pairs, &keys);
        for (n, p) in self.pairs.1.iter().take(PAIRS).enumerate() {
            let [a, b] = p.map(|id| keys.iter().find(|k| k.1 == id).map(|k| k.0.id));
            let help = if n == 0 { "Some games, such as Counter-Strike 2, kick you from the match for using it." } else { "" };
            out.push(Setting { id: intern(&format!("{PAIR}{}_{}", slot + 1, n + 1)), group: "Keys", label: format!("Opposite keys {}", n + 1), kind: Kind::KeyPair { keys: list.clone() }, value: json!({ "on": pairs.iter().any(|l| same_pair(*l, *p)), "a": a, "b": b }), help });
        }
        Ok(())
    }

    /// Changes go to the live memory and to the profile's.
    fn store_travel(&self, slot: u8, data: &[u8]) -> Result<()> {
        let keys = self.command(cmd::RT_KEYS, slot)?;
        for flags in [RAM, slot << 1 | 1] {
            // The key list goes before each profile, as the original does.
            self.send(report::RT_KEYS, flags, &keys)?;
            self.send(report::PROFILE, flags, data)?;
        }
        self.io.pause(25);
        Ok(())
    }

    /// All lighting memory gets saved, so it has to be filled completely first.
    fn store_brightness(&self, slot: u8, level: u8) -> Result<()> {
        let core = edit(&self.command(cmd::RGB_CORE, slot)?, |m| set(m, 1, Data::Num(level as u64)))?;
        let rows = [self.command(cmd::RGB_ROWS[0], slot)?, self.command(cmd::RGB_ROWS[1], slot)?];
        for (kind, data) in report::RGB_ROWS.iter().zip(&rows) {
            self.send(*kind, RAM, data)?;
        }
        self.send(report::RGB_CORE, RAM, &core)?;
        self.command(cmd::SAVE_RGB, slot)?;
        self.io.pause(25);
        Ok(())
    }
}

/// A key whose travel is the one `all` says does not have its own: it goes with that of the whole keyboard, now `t`.
fn follow(t: &Travel, v: &Value) -> Value {
    let mut v = v.clone();
    for fields in v.as_object_mut().into_iter().flat_map(Map::values_mut).filter_map(Value::as_object_mut) {
        let as_all = |f: &str| match (fields.get(f), fields.get("all").and_then(|a| a.get(f))) {
            (Some(a), Some(b)) => a == b || a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| (a - b).abs() < 0.001),
            _ => false,
        };
        let act = as_all("act");
        // Turned off, its distances do not count.
        let rapid = fields.get("rt") == Some(&json!(false)) && !t.rapid || ["rt", "down", "up"].into_iter().all(as_all);
        if !act && !rapid && !fields.contains_key("all") {
            continue;
        }
        let now = [(act, "act", json!(t.actuation)), (rapid, "rt", json!(t.rapid)), (rapid, "down", json!(t.press)), (rapid, "up", json!(t.release))];
        let all: Map<_, _> = now.into_iter().filter(|n| n.0).map(|(_, f, v)| (f.to_string(), v)).collect();
        fields.extend(all.clone());
        fields.insert("all".into(), all.into());
    }
    v
}

fn millimetres(v: &Value) -> Result<f64> {
    let n = number(v, 0.1, 4.0)?;
    if ((n * 100.0).round() - n * 100.0).abs() > 1e-6 { invalid("at most two decimals") } else { Ok(n) }
}

impl<P: Port> Driver for Wooting<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.pid)
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }
    fn stored(&self, _id: &str) -> bool {
        true
    }
    fn reloads(&self, id: &str) -> bool {
        id == "profile"
    }
    fn fit(&self, id: &str, v: &Value) -> Value {
        match &self.travel {
            Some(t) if IDS.iter().any(|ids| ids[9] == id) => follow(t, v),
            _ => v.clone(),
        }
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let slot = self.slot()?;
        let mut profiles = vec![];
        for s in 0..IDS.len() as u8 {
            let name = match self.command(cmd::METADATA, s) {
                Ok(b) if !b.is_empty() => sub(&decode(&b)?, 1).map(|n| String::from_utf8_lossy(n).trim().to_string()),
                Ok(_) | Err(Error::Rejected(_)) if s != slot => continue,
                Ok(_) | Err(Error::Rejected(_)) => None,
                Err(e) => return Err(e),
            };
            profiles.push(opt(s, name.filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Profile {}", s + 1))));
        }
        let t = Travel::parse(&self.command(cmd::PROFILE, slot)?)?;
        let core = decode(&self.command(cmd::RGB_CORE, slot)?)?;
        let level = num(&decode(sub(&core, 1).unwrap_or_default())?, 1).unwrap_or(255).min(255);
        let [actuation, rapid, press, release, continuous, tachyon, bright, ..] = IDS[slot as usize];
        let mm = || Kind::Range { min: 0.1, max: 4.0, step: 0.05, unit: "mm" };
        let s = |id, group, label: &str, kind, value, help| Setting { id, group, label: label.into(), kind, value, help };
        let mut out = vec![
            s("profile", "Profile", "Profile", Kind::Choice { options: profiles }, json!(slot), "Everything else is saved to the selected profile."),
            s(actuation, "Keys", "Actuation", mm(), json!(t.actuation), "Keys with their own value keep it."),
            s(rapid, "Keys", "Rapid Trigger", Kind::Toggle, json!(t.rapid), ""),
            s(press, "Keys", "Rapid Trigger on press", mm(), json!(t.press), ""),
            s(release, "Keys", "Rapid Trigger on release", mm(), json!(t.release), ""),
            s(continuous, "Keys", "Continuous Rapid Trigger", Kind::Toggle, json!(t.continuous), "Stays active until the key is fully released."),
            s(tachyon, "Keys", "Tachyon mode", Kind::Toggle, json!(t.tachyon), "Lower latency in exchange for simpler lighting effects."),
            s(bright, "Lighting", "Brightness", Kind::Range { min: 0.0, max: 255.0, step: 1.0, unit: "" }, json!(level), ""),
        ];
        self.read_keys(slot, &t, &mut out)?;
        self.travel = Some(t);
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if id == "profile" {
            let slot = whole(v, 0, IDS.len() as u8 - 1)?;
            if self.command(cmd::METADATA, slot)?.is_empty() {
                return invalid("that profile does not exist");
            }
            for order in [cmd::ACTIVATE, cmd::RELOAD] {
                self.command(order, slot)?;
                self.io.pause(100);
            }
            return Ok(());
        }
        if let Some((s, n)) = id.strip_prefix(PAIR).and_then(|r| r.split_once('_')).and_then(|(s, n)| Some((s.parse::<u8>().ok()?.checked_sub(1)?, n.parse::<usize>().ok()?))) {
            if !(1..=PAIRS).contains(&n) {
                return invalid("unknown setting");
            }
            return if self.slot()? == s { self.put_pair(s, n - 1, v) } else { invalid("that profile is not the active one") };
        }
        let Some((slot, n)) = IDS.iter().enumerate().find_map(|(s, ids)| ids.iter().position(|i| *i == id).map(|n| (s as u8, n))) else { return invalid("unknown setting") };
        let on = || v.as_bool().map_or_else(|| invalid("expected true or false"), |b| Ok(b as u64));
        let changes = match n {
            0 => vec![(1, to_code(millimetres(v)?))],
            1 => vec![(3, on()?)],
            2 => vec![(4, to_code(millimetres(v)?))],
            3 => vec![(8, to_code(millimetres(v)?))],
            4 => vec![(7, 1 - on()?)],
            5 => vec![(5, on()?), (9, on()?)],
            6 => vec![(1, whole(v, 0, 255)? as u64)],
            _ => vec![],
        };
        if self.slot()? != slot {
            return invalid("that profile is not the active one");
        }
        match n {
            6 => return self.store_brightness(slot, changes[0].1 as u8),
            7 => return self.put_keys(slot, 0, v),
            8 => return self.put_keys(slot, 2, v),
            9 => return self.put_travel(slot, v),
            _ => {}
        }
        let old = self.command(cmd::PROFILE, slot)?;
        let now = Travel::parse(&old)?;
        let data = edit(&old, |m| {
            // The firmware needs every field: missing ones get the value they are read as.
            let full = [(1, to_code(now.actuation)), (2, 1), (3, now.rapid as u64), (4, to_code(now.press)), (5, now.tachyon as u64), (6, 2), (7, !now.continuous as u64), (9, now.tachyon as u64)];
            for (f, v) in full {
                if num(m, f).is_none() {
                    set(m, f, Data::Num(v));
                }
            }
            for (f, v) in changes {
                set(m, f, Data::Num(v));
            }
        })?;
        self.store_travel(slot, &data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::{apply, change, undo};
    use std::{cell::RefCell, collections::HashMap, rc::Rc};

    #[derive(Default)]
    struct State {
        flash: HashMap<(u8, u8), Vec<u8>>,
        slot: u8,
        inbox: Vec<Vec<u8>>,
        reports: Vec<Vec<u8>>,
        orders: Vec<[u8; 8]>,
    }

    /// Fake firmware: answers reads from each profile's memory and stores what it receives there.
    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<State>>);

    impl Port for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            let mut s = self.0.borrow_mut();
            assert!(SIZES.contains(&(b[0], b.len() - 1)) && b[1..3] == [0xd1, 0xda]);
            s.reports.push(b.to_vec());
            // The functions have the layer and two zeros before the length.
            let (at, layer) = if b[3] == 0x14 { (8, b[5]) } else { (5, 0) };
            let data = b[at + 2..][..u16::from_le_bytes([b[at], b[at + 1]]) as usize].to_vec();
            let read = [(0x0e, 35), (0x0f, 36), (0x11, 39), (0x14, 48 | layer << 6), (0x15, 49), (0x16, 50), (0x18, 52), (0x1d, 61)].iter().find(|(k, _)| *k == b[3]).unwrap().1;
            let slot = if b[4] == RAM { 0xff } else { b[4] >> 1 };
            s.flash.insert((read, slot), data);
            Ok(())
        }
        fn feature(&self, b: &[u8]) -> Result<()> {
            let mut s = self.0.borrow_mut();
            s.orders.push(b.try_into().unwrap());
            let (id, slot) = (b[3], b[4]);
            let data = match id {
                cmd::CURRENT_PROFILE => vec![s.slot],
                cmd::ACTIVATE => {
                    s.slot = slot;
                    vec![]
                }
                cmd::SAVE_RGB => {
                    for c in [35, 36, 50] {
                        let ram = s.flash[&(c, 0xff)].clone();
                        s.flash.insert((c, slot), ram);
                    }
                    vec![]
                }
                cmd::SAVE_ADVANCED => {
                    let ram = s.flash[&(52, 0xff)].clone();
                    s.flash.insert((52, slot), ram);
                    vec![]
                }
                _ => s.flash.get(&(id | b[6] << 6, slot)).cloned().unwrap_or_default(),
            };
            let [lo, hi] = (data.len() as u16).to_le_bytes();
            let reply = [&[2, 0xd1, 0xda, id, 0x88, lo, hi], &data[..], &[0; 9]].concat();
            s.inbox = vec![reply, vec![9; 20], vec![1]];
            Ok(())
        }
        fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms == 0 { vec![] } else { self.0.borrow_mut().inbox.pop().unwrap_or_default() };
            buf[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    /// Profile with an unknown field, 42, and lights with an effect.
    fn keyboard() -> (Wooting<Fake>, Fake) {
        let f = Fake::default();
        let profile = encode(&vec![(1, Data::Bytes(encode(&vec![(1, Data::Num(0x5800)), (3, Data::Num(1)), (42, Data::Num(300))]))), (7, Data::Bytes(vec![1, 2]))]);
        let core = encode(&vec![(1, Data::Bytes(vec![8, 0x80, 1])), (4, Data::Bytes(vec![10, 1, 5]))]);
        let mut s = f.0.borrow_mut();
        for slot in 0..2 {
            s.flash.extend([((39, slot), profile.clone()), ((50, slot), core.clone()), ((35, slot), vec![10, 0]), ((36, slot), vec![10, 1, 7]), ((61, slot), vec![10, 1, 9])]);
        }
        s.flash.insert((55, 0), b"\x0a\x04Game".to_vec());
        s.flash.insert((55, 1), b"\x10\x01".to_vec());
        drop(s);
        (Wooting::new(f.clone(), 0x1310, "x".into()), f)
    }

    fn values(k: &mut Wooting<Fake>) -> Vec<(&'static str, Value)> {
        k.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect()
    }

    #[test]
    fn travel() {
        assert_eq!((to_code(1.5), to_code(4.0), to_mm(0x6020)), (0x5800, 0x7fff, 2.01));
        for n in 10..=400 {
            assert_eq!(to_mm(to_code(n as f64 / 100.0)), n as f64 / 100.0);
        }
    }

    #[test]
    fn protobuf() {
        for b in [&[8][..], &[0x80], &[10, 5, 1], &[9, 0], &[0xff; 12], &[10, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f]] {
            assert!(decode(b).is_err(), "{b:x?}");
        }
        let m = vec![(1, Data::Num(300)), (300, Data::Bytes(vec![0; 200]))];
        assert_eq!(encode(&m)[..3], [8, 0xac, 2]);
        assert_eq!(decode(&encode(&m)), Ok(m));
        assert!(edit(&[8, 1], |_| ()).is_err());
    }

    #[test]
    fn read_and_write() {
        let (mut k, f) = keyboard();
        let v = values(&mut k);
        assert_eq!(v, [("profile", json!(0)), ("actuation_1", json!(1.5)), ("rapid_trigger_1", json!(true)), ("rt_press_1", json!(0.15)), ("rt_release_1", json!(0.15)), ("rt_continuous_1", json!(false)), ("tachyon_1", json!(false)), ("brightness_1", json!(128))]);
        let Kind::Choice { options } = &k.read().unwrap()[0].kind else { panic!() };
        assert_eq!(options.iter().map(|o| &o.label[..]).collect::<Vec<_>>(), ["Game", "Profile 2"]);
        assert_eq!(f.0.borrow().orders[0], [1, 0xd1, 0xda, 11, 0, 0, 0, 0]);

        k.write("actuation_1", &json!(0.8)).unwrap();
        let s = f.0.borrow();
        // Key list and profile, live and in profile 0's memory.
        assert_eq!(s.reports.iter().map(|r| (r[3], r[4])).collect::<Vec<_>>(), [(0x1d, 0), (0x11, 0), (0x1d, 1), (0x11, 1)]);
        assert_eq!(s.reports[0][..10], [1, 0xd1, 0xda, 0x1d, 0, 3, 0, 10, 1, 9]);
        let top = decode(&s.flash[&(39, 0)]).unwrap();
        let m = decode(sub(&top, 1).unwrap()).unwrap();
        assert_eq!((num(&m, 1), num(&m, 42), sub(&top, 7)), (Some(0x4ccd), Some(300), Some(&[1, 2][..])));
        assert_eq!([2, 3, 4, 5, 6, 7, 8, 9].map(|f| num(&m, f)), [Some(1), Some(1), Some(to_code(0.15)), Some(0), Some(2), Some(1), None, Some(0)]);
        drop(s);

        for (id, v) in [("rapid_trigger_1", json!(false)), ("rt_press_1", json!(0.3)), ("rt_release_1", json!(4)), ("rt_continuous_1", json!(true)), ("tachyon_1", json!(true)), ("brightness_1", json!(0))] {
            k.write(id, &v).unwrap();
            let got = values(&mut k).into_iter().find(|s| s.0 == id).unwrap().1;
            assert_eq!((got.as_f64(), got.as_bool()), (v.as_f64(), v.as_bool()), "{id}");
        }
        assert_eq!(sub(&decode(&f.0.borrow().flash[&(50, 0)]).unwrap(), 4), Some(&[10, 1, 5][..]), "the effect is kept");

        k.write("profile", &json!(1)).unwrap();
        assert_eq!(values(&mut k)[1], ("actuation_2", json!(1.5)));
    }

    /// A 60HE: from the second row, with the codes of the source.
    fn with_keys() -> (Wooting<Fake>, Fake) {
        const NOTHING: [&[u8]; 6] = [&[]; 6];
        const ROWS: [&[u8]; 6] = [
            &[],
            &[0x26, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x2a, 0x2b, 0x27],
            &[0x28, 0x11, 0x17, 5, 0x12, 0x14, 0x19, 0x15, 9, 0x0f, 0x10, 0x2c, 0x2d, 0x2e],
            &[0x36, 1, 0x13, 4, 6, 7, 8, 0x0a, 0x0b, 0x0c, 0x30, 0x31, 0xff, 0x25],
            &[0x64, 0xff, 0x1a, 0x18, 3, 0x16, 2, 0x0e, 0x0d, 0x33, 0x34, 0x35, 0xff, 0x68],
            &[0x63, 0x66, 0x65, 0xff, 0xff, 0xff, 0x29, 0xff, 0xff, 0xff, 0x69, 0x6a, 0x77, 0xe7],
        ];
        let (k, f) = keyboard();
        let layer = |rows: &[&[u8]]| encode(&rows.iter().map(|r| (1, Data::Bytes(encode(&vec![(1, Data::Bytes([r, &vec![0xff; 21 - r.len()][..]].concat()))])))).collect());
        f.0.borrow_mut().flash.extend([((48, 0), layer(&ROWS)), ((48 | 64, 0), layer(&NOTHING)), ((48 | 128, 0), layer(&NOTHING)), ((61, 0), vec![])]);
        (k, f)
    }

    fn one(k: &mut Wooting<Fake>, id: &str) -> Value {
        values(k).into_iter().find(|s| s.0 == id).unwrap_or_else(|| panic!("{id}")).1
    }

    #[test]
    fn key_functions() {
        let (mut k, f) = with_keys();
        let s = k.read().unwrap();
        let Kind::KeyMap { keys, .. } = &s.iter().find(|s| s.id == "keymap_1").unwrap().kind else { panic!() };
        // A is on the fourth row, second column: 3 << 5 | 1.
        let a = keys.iter().find(|k| k.label == "A").unwrap();
        assert_eq!((keys.len(), a.id, a.row, a.x), (61, 98, 2.0, 1.75));
        assert_eq!(one(&mut k, "keymap_1")["98"], json!({ "n": "01", "f": "ff" }));
        k.write("keymap_1", &json!({ "98": { "n": "02", "f": "c4" } })).unwrap();
        {
            let s = f.0.borrow();
            assert_eq!(s.reports.iter().map(|r| r[3..8].to_vec()).collect::<Vec<_>>(), [[0x14, 0, 0, 0, 0], [0x14, 1, 0, 0, 0], [0x14, 0, 1, 0, 0], [0x14, 1, 1, 0, 0]]);
            // Six rows of 21 codes, each in two messages.
            assert_eq!(s.reports[0][8..14], [150, 0, 10, 23, 10, 21]);
        }
        assert_eq!(one(&mut k, "keymap_1")["98"], json!({ "n": "02", "f": "c4" }));
        assert_eq!(one(&mut k, "keymap_1")["99"], json!({ "n": "13", "f": "ff" }));
        k.write("keymap_fn2_1", &json!({ "98": { "n": "e2" } })).unwrap();
        assert_eq!(one(&mut k, "keymap_fn2_1")["98"], json!({ "n": "e2" }));
        f.0.borrow_mut().reports.clear();
        for (id, v) in [("keymap_1", json!({ "98": { "n": "ff" } })), ("keymap_1", json!({ "98": { "n": "00" } })), ("keymap_1", json!({ "98": { "x": "01" } })), ("keymap_fn2_1", json!({ "98": { "f": "01" } })), ("keymap_1", json!({ "4": { "n": "01" } })), ("keymap_2", json!({ "98": { "n": "01" } }))] {
            assert!(k.write(id, &v).is_err(), "{id} {v}");
        }
        assert!(f.0.borrow().reports.is_empty());
        // Every function has its own code and the letters are those of the source.
        let all = actions();
        assert!(all.iter().enumerate().all(|(i, a)| all[..i].iter().all(|b| a.value != b.value)));
        for (label, code) in [("Z", "1a"), ("0", "24"), ("F12", "42"), ("PrtSc", "43"), ("↑", "4f"), ("AltGr", "69"), ("F24", "76")] {
            assert_eq!(all.iter().find(|a| a.label == label).unwrap().value, code);
        }
    }

    #[test]
    fn key_travel() {
        let (mut k, f) = with_keys();
        assert_eq!(one(&mut k, "travel_1")["98"], json!({ "act": 1.5, "rt": true, "down": 0.15, "up": 0.15, "all": { "act": 1.5, "rt": true, "down": 0.15, "up": 0.15 } }));
        k.write("travel_1", &json!({ "98": { "act": 1.0, "rt": true, "down": 0.3, "up": 0.15 }, "99": { "act": 1.5, "rt": true, "down": 0.3, "up": 0.15 } })).unwrap();
        assert_eq!(one(&mut k, "travel_1")["98"], json!({ "act": 1.0, "rt": true, "down": 0.3, "up": 0.15, "all": {} }));
        {
            let s = f.0.borrow();
            assert_eq!(s.reports.iter().map(|r| (r[3], r[4])).collect::<Vec<_>>(), [(0x15, 0), (0x15, 1), (0x1d, 0), (0x1d, 1)]);
            assert_eq!(own_points(&s.flash[&(49, 0)]).unwrap(), [to_code(1.0) * 65536 + 97]);
            let g = groups(&s.flash[&(61, 0)]).unwrap();
            assert_eq!(g, [(vec![97, 98], vec![(1, Data::Num(to_code(0.3))), (2, Data::Num(to_code(0.15))), (3, Data::Num(1))])]);
        }
        assert!(k.write("travel_1", &json!({ "98": { "rt": false } })).is_err());
        k.write("rapid_trigger_1", &json!(false)).unwrap();
        k.write("travel_1", &json!({ "98": { "rt": false } })).unwrap();
        assert_eq!((&one(&mut k, "travel_1")["98"]["rt"], &one(&mut k, "travel_1")["99"]["rt"]), (&json!(false), &json!(true)));
        for v in [json!({ "98": { "act": 5 } }), json!({ "98": { "x": 1 } }), json!({ "4": { "act": 1 } }), json!([])] {
            assert!(k.write("travel_1", &v).is_err(), "{v}");
        }
    }

    /// What the service saves after each change, applied again.
    fn chosen(k: &mut Wooting<Fake>, ids: &[&str]) -> Map<String, Value> {
        values(k).into_iter().filter(|(id, _)| ids.contains(id)).map(|(id, v)| (id.into(), v)).collect()
    }

    #[test]
    fn keys_without_their_own_travel_follow_the_keyboard() {
        let (mut k, f) = with_keys();
        let now = k.read().unwrap();
        let mut original: Map<String, Value> = now.iter().map(|s| (s.id.into(), s.value.clone())).collect();
        // As the page sends it: whole, and with what the key said.
        let mut one_key = original["travel_1"]["98"].clone();
        one_key["act"] = json!(1);
        let now = change(&mut k, &now, "travel_1", &json!({ "98": one_key })).unwrap();
        let mut want = chosen(&mut k, &["travel_1"]);
        let mut now = change(&mut k, &now, "actuation_1", &json!(2)).unwrap();
        for (id, v) in [("rapid_trigger_1", json!(false)), ("rt_press_1", json!(0.5))] {
            now = change(&mut k, &now, id, &v).unwrap();
        }
        want.extend(chosen(&mut k, &["actuation_1", "rapid_trigger_1", "rt_press_1"]));
        f.0.borrow_mut().reports.clear();
        let mut now = apply(&mut k, now, &want).unwrap();
        assert!(f.0.borrow().reports.is_empty(), "the rest of the keys still follow the keyboard");

        // Its own Rapid Trigger, and off again, with distances of its own.
        for on in [true, false] {
            now = change(&mut k, &now, "travel_1", &json!({ "99": { "act": 2, "rt": on, "down": 0.3, "up": 0.3 } })).unwrap();
        }
        assert!(groups(&f.0.borrow().flash[&(61, 0)]).unwrap().is_empty());
        assert_eq!(undo(&mut k, &mut now, &mut original), Ok(None));
        assert!(original.is_empty() && own_points(&f.0.borrow().flash[&(49, 0)]).unwrap().is_empty());
        assert_eq!(one(&mut k, "travel_1")["98"]["act"], 1.5);
    }

    #[test]
    fn a_pair_turned_off_stays_off() {
        let (mut k, f) = with_keys();
        f.0.borrow_mut().flash.insert((52, 0), vec![]);
        let now = k.read().unwrap();
        let mut original: Map<String, Value> = now.iter().map(|s| (s.id.into(), s.value.clone())).collect();
        let pair = |on, a, b| json!({ "on": on, "a": a, "b": b });
        let now = change(&mut k, &now, "opposite_1_1", &pair(true, 98, 100)).unwrap();
        original.extend(chosen(&mut k, &["opposite_1_2"]));
        let now = change(&mut k, &now, "opposite_1_2", &pair(true, 99, 101)).unwrap();
        change(&mut k, &now, "opposite_1_1", &pair(false, 98, 100)).unwrap();
        let want = chosen(&mut k, &["opposite_1_1", "opposite_1_2"]);
        assert_eq!((&want["opposite_1_1"], &want["opposite_1_2"]), (&pair(false, 98, 100), &pair(true, 99, 101)));
        // After connecting it again it only knows the second one.
        let mut k = Wooting::new(f.clone(), 0x1310, "x".into());
        let now = k.read().unwrap();
        let mut now = apply(&mut k, now, &want).unwrap();
        assert_eq!(chosen(&mut k, &["opposite_1_1", "opposite_1_2"]), want);
        assert_eq!(undo(&mut k, &mut now, &mut original), Ok(None));
        assert_eq!(all(&decode(&f.0.borrow().flash[&(52, 0)]).unwrap(), 1).count(), 0);
        // And with none in its memory.
        let mut k = Wooting::new(f.clone(), 0x1310, "x".into());
        let now = k.read().unwrap();
        apply(&mut k, now, &want).unwrap();
        assert_eq!(chosen(&mut k, &["opposite_1_1", "opposite_1_2"]), want);
    }

    #[test]
    fn opposite_keys() {
        let (mut k, f) = with_keys();
        // A key that does one thing when tapped and another when held.
        let other = encode(&vec![(2, Data::Bytes(vec![8, 1, 16, 2])), (8, Data::Num(33)), (9, Data::Num(0))]);
        f.0.borrow_mut().flash.insert((52, 0), encode(&vec![(1, Data::Bytes(other.clone())), (2, Data::Num(0)), (3, Data::Num(1))]));
        assert_eq!(one(&mut k, "opposite_1_1")["on"], false);
        let pair = json!({ "on": true, "a": 98, "b": 100 });
        k.write("opposite_1_1", &pair).unwrap();
        assert_eq!(one(&mut k, "opposite_1_1"), pair);
        let new = [10, 4, 8, 99, 16, 0, 64, 97, 72, 0].map(|b| if b == 10 { 34 } else { b });
        assert_eq!(f.0.borrow().flash[&(52, 0)], [&[10, other.len() as u8][..], &other, &[10, 10], &new, &[16, 0, 24, 2]].concat());
        for v in [json!({ "on": true, "a": 98, "b": 101 }), json!({ "on": true, "a": 34, "b": 101 }), json!({ "on": true, "a": 101, "b": 101 }), json!({ "on": true })] {
            assert!(k.write("opposite_1_2", &v).is_err(), "{v}");
        }
        k.write("opposite_1_1", &json!({ "on": false, "a": 98, "b": 100 })).unwrap();
        assert_eq!(f.0.borrow().flash[&(52, 0)], encode(&vec![(1, Data::Bytes(other)), (2, Data::Num(0)), (3, Data::Num(1))]));
        assert!(k.write("opposite_2_1", &pair).is_err() && k.write("opposite_1_9", &pair).is_err());
    }

    #[test]
    fn invalid_input() {
        let (mut k, f) = keyboard();
        for (id, v) in [("actuation_1", json!(0)), ("actuation_1", json!(4.01)), ("rt_press_1", json!(0.123)), ("rapid_trigger_1", json!(1)), ("brightness_1", json!(256)), ("profile", json!(2)), ("profile", json!(4)), ("profile", json!(null)), ("actuation_2", json!(1)), ("x", json!(1))] {
            assert!(matches!(k.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert!(f.0.borrow().reports.is_empty());
        f.0.borrow_mut().flash.insert((39, 0), vec![]);
        assert!(k.write("actuation_1", &json!(1)).is_err() && f.0.borrow().reports.is_empty(), "nothing is written without a profile to keep");
    }

    #[test]
    fn odd_replies() {
        struct Raw(Vec<u8>);
        impl Port for Raw {
            fn write(&self, _: &[u8]) -> Result<()> {
                Ok(())
            }
            fn feature(&self, _: &[u8]) -> Result<()> {
                Ok(())
            }
            fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
                let n = if ms == 0 { 0 } else { self.0.len() };
                buf[..n].copy_from_slice(&self.0[..n]);
                Ok(n)
            }
            fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
                Ok(0)
            }
            fn pause(&self, _: u64) {}
        }
        for r in [vec![], vec![2, 0xd1, 0xda, 11], vec![2, 0xd1, 0xda, 11, 0x88, 9, 0, 1], vec![2, 0xd1, 0xda, 11, 0x88, 1, 0, 9], vec![2, 0xd1, 0xda, 11, 0x88, 0, 0], vec![2, 0xd1, 0xda, 11, 0x11, 1, 0, 0], vec![2, 0xd1, 0xda, 12, 0x88, 1, 0, 0]] {
            let k = Wooting::new(Raw(r), 0, String::new());
            assert!(k.slot().is_err());
        }
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut with_keys().0, &[]);
    }
}
