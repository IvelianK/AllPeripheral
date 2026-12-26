// SPDX-FileCopyrightText: 2026 milescoviello
// SPDX-FileCopyrightText: 2026 Henrique Aron
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! SteelSeries Apex Pro. With firmware 4.16.8: actuation, Rapid Trigger, Rapid Tap and key functions. Protocol per
//! steelmc (MIT), which checked every command on that version only.
//!
//! Apex Pro TKL Gen 3, per apex-control (MIT): only key functions, the one thing it lets you read back.
//!
//! Nothing here is saved: when unplugged, the keyboard goes back to its stored configuration.

use super::*;
use crate::usages::{self as names, MODIFIERS};
use serde_json::Map;
use std::collections::BTreeMap;

const MODELS: [u16; 3] = [0x1610, 0x1614, 0x1640];
const TKL_GEN3: u16 = 0x1642;
/// USB version of the only firmware the commands of the first ones are known for.
pub const FIRMWARE: u16 = 0x0416;

const CALIBRATION: u8 = 0xda;
const POINTS: u8 = 0x31;
const MODE: u8 = 0x32;
const DISTANCE: u8 = 0x34;
/// Reading is the same number with this bit.
const READ: u8 = 0x80;
const TAP: u8 = 0x1a;
const TAP_PAIRS: u8 = 0x1b;
const BIND: u8 = 0x63;
const GET_BIND: u8 = 0xe3;
const LAYER_LIGHTS: u8 = 0x4d;

const GEN3_BIND: u8 = 0x36;
const GEN3_GET_BIND: u8 = 0xb6;
const GEN3_LAYER_LIGHTS: u8 = 0x3c;
/// Report number and data.
const GEN3_REPORT: usize = 645;
/// Usages of the keys that can change function.
#[rustfmt::skip]
const GEN3_KEYS: [u8; 91] = [
    4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39,
    40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 73, 74, 75, 76, 77, 78,
    79, 80, 81, 82, 100, 135, 136, 137, 138, 139, 224, 225, 226, 227, 228, 229, 230, 231, 240,
];

/// Left Win accepts Rapid Trigger, but not another actuation point.
const LEFT_WIN: u8 = 0xe3;
const PAIRS: usize = 10;
/// Keys per packet: what the source asks about, and the most that the firmware takes when changing them.
const ASKED: usize = 12;
const CHANGED: usize = 30;
/// Calibration of a key that is not fitted.
const EMPTY: [u8; 4] = [0x54, 0x0b, 0xa0, 0x03];
/// Tenths of a millimeter, press and release points.
#[rustfmt::skip]
const LEVELS: [[u8; 3]; 20] = [
    [1, 5, 5], [2, 6, 5], [4, 10, 8], [6, 14, 12], [8, 18, 16], [10, 23, 21], [12, 28, 26], [14, 34, 31], [16, 42, 38], [18, 50, 46],
    [20, 60, 55], [22, 71, 65], [24, 84, 77], [26, 99, 91], [28, 118, 108], [30, 139, 128], [32, 165, 151], [34, 201, 180], [37, 210, 206], [40, 215, 210],
];

const TRAVEL: &str = "apex_travel";
const KEYMAP: &str = "apex_keymap";
const RAPID_TAP: &str = "apex_rapid_tap";
const PAIR: &str = "apex_pair_";
const PAIR_MODE: &str = "apex_pair_mode_";
const PAIR_MODES: [&str; 4] = ["The last one pressed wins", "The first key wins", "The second key wins", "Neither works"];
/// A key press: modifiers and key follow.
const COMBO: &str = "5100";

const KEYS_KIND: u8 = 0x51;
const MEDIA_KIND: u8 = 0x61;
const BUILTIN_KIND: u8 = 0x62;
/// What the keyboard does with the SteelSeries key and each of these.
const BUILTINS: [([u8; 2], &str); 9] = [([1, 0], "F9"), ([2, 1], "F10"), ([3, 1], "F11"), ([4, 1], "F12"), ([5, 0], "Win"), ([6, 0], "O"), ([7, 0], "I"), ([8, 0], "T"), ([10, 0], "Q")];
type Record = [u8; 5];
const GEN3_OFF: Record = [KEYS_KIND, 0, 0, 0, 0];

#[derive(Clone, Copy, PartialEq)]
pub enum Family {
    /// Models with firmware 4.16.8.
    Full,
    TklGen3,
}

pub fn family(vid: u16, pid: u16, release: u16) -> Option<Family> {
    match (vid, pid) {
        (0x1038, TKL_GEN3) => Some(Family::TklGen3),
        (0x1038, _) if MODELS.contains(&pid) && release == FIRMWARE => Some(Family::Full),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Travel {
    press: u8,
    mode: u8,
    distance: u8,
}

/// Firmware point to millimeters, at the nearest level.
fn depth(press: u8) -> f64 {
    LEVELS.iter().min_by_key(|l| l[1].abs_diff(press)).map_or(0.0, |l| l[0] as f64 / 10.0)
}

fn level(mm: f64) -> [u8; 3] {
    LEVELS.into_iter().min_by_key(|l| ((mm * 100.0) as i32 - l[0] as i32 * 10).abs()).unwrap_or(LEVELS[0])
}

fn actions(family: Family) -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, r: Record| out.push(Action { group, label, value: text(&r) });
    if family == Family::TklGen3 {
        add("Special", "Default".into(), [0; 5]);
        add("Special", "Off".into(), GEN3_OFF);
    } else {
        add("Special", "Off".into(), [0; 5]);
    }
    for u in names::all() {
        add(u.group, u.label, [KEYS_KIND, u.key, 0, 0, 0]);
    }
    for (u, l) in [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop")] {
        add("Media", l.into(), [MEDIA_KIND, u, 0, 0, 0]);
    }
    for (b, l) in (1..).zip(["Left click", "Right click", "Middle click", "Back", "Forward"]) {
        add("Mouse", l.into(), [b, 0, 0, 0, 0]);
    }
    for (b, l) in [(0x31, "Scroll up"), (0x32, "Scroll down")] {
        add("Mouse", l.into(), [b, 0, 0, 0, 0]);
    }
    for ([a, b], key) in BUILTINS {
        add("Keyboard", format!("Factory function of Fn + {key}"), [BUILTIN_KIND, a, b, 0, 0]);
    }
    out
}

/// A press of modifiers and up to one key as such; anything else, whole.
fn text(r: &Record) -> String {
    let (mut mods, mut keys) = (0, vec![]);
    for k in r[1..].iter().filter(|k| **k != 0) {
        if (MODIFIERS..MODIFIERS + 8).contains(k) { mods |= 1 << (k - MODIFIERS) } else { keys.push(*k) }
    }
    match (r[0], &keys[..]) {
        (KEYS_KIND, []) if mods != 0 => format!("{COMBO}{mods:02x}00"),
        (KEYS_KIND, [key]) => format!("{COMBO}{mods:02x}{key:02x}"),
        _ => r.iter().map(|b| format!("{b:02x}")).collect(),
    }
}

fn parse(s: &str, known: &[Action]) -> Option<Record> {
    let bytes = |s: &str| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect::<Option<Vec<u8>>>();
    let Some(combo) = s.strip_prefix(COMBO).filter(|c| c.len() == 4) else {
        return known.iter().find(|a| a.value == s).and_then(|a| bytes(&a.value)?.try_into().ok());
    };
    let b = bytes(combo)?;
    let mut r = [KEYS_KIND, 0, 0, 0, 0];
    let all = (0..8).filter(|i| b[0] >> i & 1 == 1).map(|i| MODIFIERS + i).chain((b[1] != 0).then_some(b[1]));
    let mut n = 0;
    for k in all {
        n += 1;
        *r.get_mut(n)? = k;
    }
    let key = b[1] == 0 || known.iter().any(|a| a.value == format!("{COMBO}00{:02x}", b[1]));
    (n > 0 && key).then_some(r)
}

/// Sends a request and waits for the reply that fits: they carry no number.
fn ask(io: &impl Port, req: &[u8], fits: impl Fn(&[u8]) -> bool) -> Result<[u8; 64]> {
    for _ in 0..3 {
        drain(io)?;
        io.write(&packet(65, &[(1, req)]))?;
        for _ in 0..8 {
            let mut b = [0; 64];
            match io.read(&mut b, 100)? {
                0 => break,
                _ if fits(&b) => return Ok(b),
                _ => {}
            }
        }
    }
    Err(Error::Offline)
}

fn send(io: &impl Port, order: &[u8]) -> Result<()> {
    io.write(&packet(65, &[(1, order)]))?;
    io.pause(5);
    Ok(())
}

/// `size` bytes about each key, which come after its number.
fn per_key(io: &impl Port, head: &[u8], size: usize, usages: &[u8]) -> Result<Vec<Vec<u8>>> {
    let mut out = vec![];
    for part in usages.chunks(((62 - head.len() + 1) / (size + 1)).min(ASKED)) {
        let mut req = [head, &[part.len() as u8]].concat();
        for u in part {
            req.push(*u);
            req.resize(req.len() + size, 0);
        }
        let r = ask(io, &req, |r| part.iter().zip(r.chunks(size + 1)).all(|(u, c)| c[0] == *u))?;
        out.extend(r.chunks(size + 1).take(part.len()).map(|c| c[1..].to_vec()));
    }
    Ok(out)
}

/// What changes for each key, in as few packets as fit.
fn put(io: &impl Port, head: &[u8], items: &[Vec<u8>]) -> Result<()> {
    let Some(size) = items.first().map(Vec::len) else { return Ok(()) };
    items.chunks(((62 - head.len() + 1) / size).min(CHANGED)).try_for_each(|part| send(io, &[head, &[part.len() as u8], &part.concat()].concat()))
}

/// Keys with a sensor and the usage under which this keyboard has them.
fn fitted(io: &impl Port, keys: &[Key]) -> Result<Vec<(Key, u8)>> {
    // Neither Esc, the F row, the navigation keys, the numeric keypad nor Menu have one.
    let all: Vec<(&Key, u8)> = keys.iter().flat_map(|k| usages(k.id).iter().map(move |u| (k, *u))).filter(|(_, u)| !matches!(u, 0x29 | 0x3a..=0x63 | 0x65)).collect();
    let list: Vec<u8> = all.iter().map(|k| k.1).collect();
    let mut out: Vec<(Key, u8)> = vec![];
    for ((k, u), c) in all.into_iter().zip(per_key(io, &[CALIBRATION], 4, &list)?) {
        if c != EMPTY && out.iter().all(|o| o.0.id != k.id) {
            out.push((k.clone(), u));
        }
    }
    Ok(out)
}

fn travel(io: &impl Port, keys: &[(Key, u8)]) -> Result<Vec<Travel>> {
    let list: Vec<u8> = keys.iter().map(|k| k.1).collect();
    let (points, modes, distances) = (per_key(io, &[POINTS | READ], 2, &list)?, per_key(io, &[MODE | READ], 1, &list)?, per_key(io, &[DISTANCE | READ], 1, &list)?);
    Ok(points.iter().zip(modes).zip(distances).map(|((p, m), d)| Travel { press: p[0], mode: m[0], distance: d[0] }).collect())
}

fn pairs(io: &impl Port) -> Result<Vec<[u8; 3]>> {
    let r = ask(io, &[TAP_PAIRS | READ, PAIRS as u8, 0], |r| r[0] == TAP_PAIRS | READ && r[2] as usize == PAIRS && r[3] == 0)?;
    Ok((0..PAIRS).map(|i| [r[4 + 6 * i], r[5 + 6 * i], r[6 + 6 * i]]).collect())
}

/// Keys with their number and usage, all of which can change function.
fn assignable(family: Family, keys: &[Key]) -> Vec<(&Key, u8)> {
    keys.iter().filter_map(|k| usages(k.id).first().map(|u| (k, *u))).filter(|(_, u)| family == Family::Full || GEN3_KEYS.contains(u)).collect()
}

/// Function of each usage in each layer.
fn functions(io: &impl Port, family: Family, keys: &[(&Key, u8)]) -> Result<[BTreeMap<u8, Record>; 2]> {
    let list: Vec<u8> = keys.iter().map(|k| k.1).collect();
    let layer = |l| -> Result<_> {
        match family {
            Family::Full => Ok(list.iter().copied().zip(per_key(io, &[GET_BIND, l], 5, &list)?.into_iter().filter_map(|r| r.try_into().ok())).collect()),
            Family::TklGen3 => gen3_functions(io, l),
        }
    };
    Ok([layer(0)?, layer(1)?])
}

/// The keyboard often answers that it cannot: it has to be asked again.
fn gen3_functions(io: &impl Port, layer: u8) -> Result<BTreeMap<u8, Record>> {
    let mut req = vec![0, GEN3_GET_BIND, layer, GEN3_KEYS.len() as u8];
    for u in GEN3_KEYS {
        req.extend([u, 0, 0, 0, 0, 0]);
    }
    req.resize(GEN3_REPORT, 0);
    for _ in 0..8 {
        io.feature(&req)?;
        let mut b = [0; GEN3_REPORT];
        let n = io.get_feature(&mut b)?.min(b.len());
        let blocks = b[5..].chunks(6).take(GEN3_KEYS.len());
        if n >= 5 + 6 * GEN3_KEYS.len() && b[1..5] == [GEN3_GET_BIND, 0, layer, GEN3_KEYS.len() as u8] && blocks.clone().zip(GEN3_KEYS).all(|(c, u)| c[0] == u) {
            return Ok(blocks.map(|c| (c[0], [c[1], c[2], c[3], c[4], c[5]])).collect());
        }
        io.pause(50);
    }
    Err(Error::Offline)
}

pub fn read(io: &impl Port, family: Family, keys: &[Key], out: &mut Vec<Setting>) -> Result<()> {
    if family == Family::Full {
        read_travel(io, keys, out)?;
    }
    let all = assignable(family, keys);
    let [normal, held] = functions(io, family, &all)?;
    let map: Map<_, _> = all.iter().filter_map(|(k, u)| Some((k.id.to_string(), json!({ "n": text(normal.get(u)?), "f": text(held.get(u)?) })))).collect();
    let kind = Kind::KeyMap { keys: all.iter().map(|k| k.0.clone()).collect(), actions: actions(family), layers: vec!["Normal", "With Fn"], combo: COMBO };
    out.push(Setting { id: KEYMAP, group: "Keys", label: "Key assignments".into(), kind, value: map.into(), help: "" });
    Ok(())
}

fn read_travel(io: &impl Port, keys: &[Key], out: &mut Vec<Setting>) -> Result<()> {
    let sensors = fitted(io, keys)?;
    let mut s = |id, label: &str, kind, value, help| out.push(Setting { id, group: "Keys", label: label.into(), kind, value, help });
    let value: Map<_, _> = sensors
        .iter()
        .zip(travel(io, &sensors)?)
        .map(|((k, _), t)| {
            let d = t.distance as f64 / 10.0;
            (k.id.to_string(), json!({ "act": depth(t.press), "rt": t.mode == 2, "down": d, "up": d }))
        })
        .collect();
    let list: Vec<Key> = sensors.iter().map(|k| k.0.clone()).collect();
    s(TRAVEL, "Actuation and Rapid Trigger", Kind::KeyTravel { keys: list.clone(), max: 4.0 }, value.into(), "This keyboard uses the same distance for press and release, and 20 actuation depths.");
    let on = ask(io, &[TAP | READ], |r| r[0] <= 1 && r[1..].iter().all(|b| *b == 0))?[0];
    s(RAPID_TAP, "Rapid Tap", Kind::Toggle, json!(on == 1), "Some games, such as Counter-Strike 2, kick you from the match for using it.");
    let id = |usage: u8| sensors.iter().find(|k| k.1 == usage).map(|k| k.0.id);
    let pairs = pairs(io)?;
    let shown = pairs.iter().rposition(|p| p[0] != 0).map_or(1, |i| i + 2).min(PAIRS);
    if let [first, second, ..] = &list[..] {
        for (n, [a, b, mode]) in (1..).zip(&pairs[..shown]) {
            let keys = id(*a).zip(id(*b));
            let (a, b) = keys.unwrap_or((first.id, second.id));
            s(intern(&format!("{PAIR}{n}")), &format!("Opposite keys {n}"), Kind::KeyPair { keys: list.clone() }, json!({ "on": keys.is_some(), "a": a, "b": b }), "");
            if keys.is_some() {
                s(intern(&format!("{PAIR_MODE}{n}")), &format!("Priority of pair {n}"), Kind::Choice { options: (0..).zip(PAIR_MODES).map(|(v, l)| opt(v, l)).collect() }, json!(mode & 0x7f), "");
            }
        }
    }
    Ok(())
}

/// `None` if it is not one of these settings.
pub fn write(io: &impl Port, family: Family, keys: &[Key], id: &str, v: &Value) -> Option<Result<()>> {
    Some(match id {
        KEYMAP => put_functions(io, family, keys, v),
        _ if family != Family::Full => return None,
        TRAVEL => put_travel(io, keys, v),
        RAPID_TAP => v.as_bool().map_or_else(|| invalid("expected true or false"), |on| send(io, &[TAP, on as u8])),
        _ => {
            let (n, mode) = id.strip_prefix(PAIR_MODE).map(|n| (n, true)).or_else(|| Some((id.strip_prefix(PAIR)?, false)))?;
            let n = n.parse::<usize>().ok().filter(|n| (1..=PAIRS).contains(n))? - 1;
            put_pair(io, keys, n, mode, v)
        }
    })
}

fn put_travel(io: &impl Port, keys: &[Key], v: &Value) -> Result<()> {
    let Some(changes) = v.as_object() else { return invalid("expected an object") };
    let sensors = fitted(io, keys)?;
    let now = travel(io, &sensors)?;
    let (mut points, mut modes, mut distances) = (vec![], vec![], vec![]);
    for (key, fields) in changes {
        let Some(((_, usage), old)) = sensors.iter().zip(&now).find(|((k, _), _)| k.id.to_string() == *key) else { return invalid("unknown key") };
        let Some(fields) = fields.as_object() else { return invalid("expected one object per key") };
        let mut new = *old;
        let mut distance = None;
        for (f, v) in fields {
            match f.as_str() {
                "act" => {
                    let mm = number(v, 0.1, 4.0)?;
                    if depth(old.press) != mm {
                        new.press = level(mm)[1];
                    }
                }
                "rt" => {
                    let on = v.as_bool().ok_or(Error::Invalid("rt must be true or false".into()))?;
                    // Other modes exist: turning off what is not on changes nothing.
                    if on != (old.mode == 2) {
                        new.mode = if on { 2 } else { 0 };
                    }
                }
                "down" | "up" => {
                    let d = (number(v, 0.1, 4.0)? * 10.0).round() as u8;
                    if d != old.distance && distance.replace(d).is_some_and(|other| other != d) {
                        return invalid("press and release must have the same distance");
                    }
                }
                _ => return invalid("unknown field"),
            }
        }
        new.distance = distance.unwrap_or(old.distance);
        if new.press != old.press {
            if *usage == LEFT_WIN {
                return invalid("the actuation of the left Win key cannot be changed");
            }
            let [_, press, release] = level(depth(new.press));
            points.push(vec![*usage, press, release]);
        }
        if new.mode != old.mode {
            modes.push(vec![*usage, new.mode]);
        }
        if new.distance != old.distance {
            distances.push(vec![*usage, new.distance]);
        }
    }
    put(io, &[POINTS], &points)?;
    put(io, &[DISTANCE], &distances)?;
    put(io, &[MODE], &modes)
}

fn put_functions(io: &impl Port, family: Family, keys: &[Key], v: &Value) -> Result<()> {
    let Some(changes) = v.as_object() else { return invalid("expected an object") };
    let all = assignable(family, keys);
    let mut now = functions(io, family, &all)?;
    let known = actions(family);
    let mut out = [vec![], vec![]];
    for (key, layers) in changes {
        let Some((k, usage)) = all.iter().find(|(k, _)| k.id.to_string() == *key) else { return invalid("unknown key") };
        let Some(layers) = layers.as_object() else { return invalid("expected one object per key") };
        for (layer, v) in layers {
            let Some(l) = ["n", "f"].iter().position(|n| n == layer) else { return invalid("unknown layer") };
            if now[l].get(usage).is_some_and(|r| *v == text(r)) {
                continue;
            }
            let Some(r) = v.as_str().and_then(|s| parse(s, &known)) else { return invalid("unknown function") };
            // Both backslash keys, of which each keyboard has one.
            for u in usages(k.id) {
                out[l].push([&[*u][..], &r].concat());
                now[l].insert(*u, r);
            }
        }
    }
    for (layer, items) in (0..).zip(&out).filter(|(_, items)| !items.is_empty()) {
        if family == Family::Full {
            put(io, &[BIND, layer], items)?;
            continue;
        }
        let mut b = vec![0, GEN3_BIND, layer, GEN3_KEYS.len() as u8];
        for (u, r) in &now[layer as usize] {
            b.push(*u);
            b.extend(r);
        }
        b.resize(GEN3_REPORT, 0);
        io.feature(&b)?;
    }
    if out[1].is_empty() {
        return Ok(());
    }
    // While Fn is held, keys that do something light up.
    let (order, mut lights) = match family {
        Family::Full => (LAYER_LIGHTS, ask(io, &[LAYER_LIGHTS | READ], |_| true)?),
        Family::TklGen3 => (GEN3_LAYER_LIGHTS, [0; 64]),
    };
    for (u, r) in now[1].iter().filter(|(u, _)| family == Family::TklGen3 || out[1].iter().any(|i| i[0] == **u)) {
        let (byte, bit) = (*u as usize / 8, 1 << (u % 8));
        if r[0] == 0 || *r == GEN3_OFF { lights[byte] &= !bit } else { lights[byte] |= bit }
    }
    send(io, &[&[order], &lights[..32]].concat())
}

fn put_pair(io: &impl Port, keys: &[Key], n: usize, mode: bool, v: &Value) -> Result<()> {
    let mut all = pairs(io)?;
    if mode {
        if all[n][0] == 0 {
            return invalid("that pair is off");
        }
        all[n][2] = all[n][2] & 0x80 | whole(v, 0, PAIR_MODES.len() as u8 - 1)?;
    } else {
        let Some(on) = v["on"].as_bool() else { return invalid("on must be true or false") };
        if on {
            let sensors = fitted(io, keys)?;
            let usage = |f: &str| sensors.iter().find(|(k, _)| v[f] == k.id).map(|k| k.1);
            let Some((a, b)) = usage("a").zip(usage("b")).filter(|(a, b)| a != b) else { return invalid("choose two different keys") };
            let used = |u| all.iter().enumerate().any(|(i, p)| i != n && p[0] != 0 && p[..2].contains(&u));
            if used(a) || used(b) {
                return invalid("a key can only be in one pair");
            }
            (all[n][0], all[n][1]) = (a, b);
        } else {
            all[n] = [0; 3];
        }
    }
    let mut b = vec![TAP_PAIRS, PAIRS as u8];
    for (i, p) in (0..).zip(&all) {
        b.extend([i, p[0], p[1], p[2], 0, 0]);
    }
    b.truncate(60);
    send(io, &b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap};

    struct State {
        points: HashMap<u8, [u8; 4]>,
        binds: [HashMap<u8, Record>; 2],
        tap: u8,
        pairs: Vec<u8>,
        lights: [u8; 32],
        sent: Vec<Vec<u8>>,
        inbox: Vec<Vec<u8>>,
    }
    struct Fake(RefCell<State>);

    impl Port for Fake {
        fn write(&self, data: &[u8]) -> Result<()> {
            assert!(data.len() == 65 && data[0] == 0);
            let s = &mut *self.0.borrow_mut();
            let b = &data[1..];
            let n = b[1] as usize;
            assert!(n <= match b[0] { 0xda | 0xb1 | 0xb2 | 0xb4 => 12, 0x31 => 20, 0x32 | 0x34 => 30, _ => 255 }, "{b:02x?}");
            let mut r = vec![];
            match b[0] {
                0xda => b[2..].chunks(5).take(n).for_each(|c| r.extend([&[c[0]][..], if c[0] == 0x31 { &EMPTY } else { &[0, 9, 0, 5] }].concat())),
                0xb1 => b[2..].chunks(3).take(n).for_each(|c| r.extend([c[0], s.points[&c[0]][0], s.points[&c[0]][1]])),
                0xb2 => b[2..].chunks(2).take(n).for_each(|c| r.extend([c[0], s.points[&c[0]][2]])),
                0xb4 => b[2..].chunks(2).take(n).for_each(|c| r.extend([c[0], s.points[&c[0]][3]])),
                0x31 => b[2..].chunks(3).take(n).for_each(|c| s.points.get_mut(&c[0]).unwrap()[..2].copy_from_slice(&c[1..])),
                0x32 => b[2..].chunks(2).take(n).for_each(|c| s.points.get_mut(&c[0]).unwrap()[2] = c[1]),
                0x34 => b[2..].chunks(2).take(n).for_each(|c| s.points.get_mut(&c[0]).unwrap()[3] = c[1]),
                0xe3 => b[3..].chunks(6).take(b[2] as usize).for_each(|c| r.extend([&[c[0]][..], &s.binds[n].get(&c[0]).copied().unwrap_or(if n == 0 { [0x51, c[0], 0, 0, 0] } else { [0; 5] })].concat())),
                0x63 => b[3..].chunks(6).take(b[2] as usize).for_each(|c| { s.binds[n].insert(c[0], c[1..].try_into().unwrap()); }),
                0x9a => r = vec![s.tap],
                0x1a => s.tap = b[1],
                0x9b => r = [&[0x9b, 0, 10, 0], &s.pairs[..]].concat(),
                0x1b => s.pairs = b[2..60].chunks(6).flat_map(|c| [c[1], c[2], c[3], 0, 0, 0]).collect::<Vec<_>>()[..60].to_vec(),
                0xcd => r = s.lights.to_vec(),
                0x4d => s.lights = b[1..33].try_into().unwrap(),
                _ => panic!("{b:02x?}"),
            }
            if b[0] & 0x80 == 0 {
                s.sent.push(b.to_vec());
            } else {
                r.resize(64, 0);
                s.inbox.push(r);
            }
            Ok(())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, buf: &mut [u8], _: i32) -> Result<usize> {
            let Some(r) = self.0.borrow_mut().inbox.pop() else { return Ok(0) };
            buf[..64].copy_from_slice(&r);
            Ok(64)
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn keyboard() -> (Fake, Vec<Key>) {
        let state = State { points: (0..=255).map(|u| (u, [60, 55, 0, 2])).collect(), binds: [HashMap::new(), HashMap::from([(0x42, [0x62, 1, 0, 0, 0])])], tap: 0, pairs: vec![0; 60], lights: [0; 32], sent: vec![], inbox: vec![] };
        (Fake(RefCell::new(state)), keys::board(keys::Board::Full))
    }

    fn value(f: &Fake, keys: &[Key], id: &str) -> Value {
        let mut out = vec![];
        read(f, Family::Full, keys, &mut out).unwrap();
        out.into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn travel_per_key() {
        let (f, keys) = keyboard();
        assert_eq!(value(&f, &keys, TRAVEL)["31"], json!({"act": 2.0, "rt": false, "down": 0.2, "up": 0.2}));
        write(&f, Family::Full, &keys, TRAVEL, &json!({"31": {"act": 0.1, "rt": true, "down": 0.2, "up": 0.5}, "32": {"act": 2.0}, "42": {"act": 4.0}})).unwrap().unwrap();
        assert_eq!(value(&f, &keys, TRAVEL)["31"], json!({"act": 0.1, "rt": true, "down": 0.5, "up": 0.5}));
        let sent = f.0.borrow().sent.clone();
        assert_eq!((&sent[0][..8], &sent[1][..4], &sent[2][..4], sent.len()), (&[0x31, 2, 4, 5, 5, 0x32, 215, 210][..], &[0x34, 1, 4, 5][..], &[0x32, 1, 4, 2][..], 3));
        for v in [json!({"110": {"act": 1.0}}), json!({"31": {"act": 0.0}}), json!({"31": {"down": 1.0, "up": 2.0}}), json!({"127": {"act": 1.0}}), json!({"31": {"rel": 1.0}}), json!([])] {
            assert!(matches!(write(&f, Family::Full, &keys, TRAVEL, &v), Some(Err(Error::Invalid(_)))), "{v}");
        }
        assert_eq!(f.0.borrow().sent.len(), 3);
        let all: Map<_, _> = value(&f, &keys, TRAVEL).as_object().unwrap().keys().map(|k| (k.clone(), json!({"rt": true, "down": 1.0, "up": 1.0}))).collect();
        write(&f, Family::Full, &keys, TRAVEL, &all.into()).unwrap().unwrap();
        assert!(value(&f, &keys, TRAVEL).as_object().unwrap().values().all(|k| k["rt"] == true && k["down"] == 1.0));
        for l in LEVELS {
            assert_eq!((depth(l[1]), level(l[0] as f64 / 10.0)), (l[0] as f64 / 10.0, l));
        }
    }

    #[test]
    fn rapid_tap() {
        let (f, keys) = keyboard();
        assert_eq!(value(&f, &keys, "apex_pair_1")["on"], false);
        write(&f, Family::Full, &keys, "apex_pair_1", &json!({"on": true, "a": 31, "b": 33})).unwrap().unwrap();
        write(&f, Family::Full, &keys, "apex_pair_mode_1", &json!(2)).unwrap().unwrap();
        write(&f, Family::Full, &keys, RAPID_TAP, &json!(true)).unwrap().unwrap();
        assert_eq!((value(&f, &keys, "apex_pair_1"), value(&f, &keys, "apex_pair_mode_1"), value(&f, &keys, RAPID_TAP)), (json!({"on": true, "a": 31, "b": 33}), json!(2), json!(true)));
        for (id, v) in [("apex_pair_2", json!({"on": true, "a": 31, "b": 32})), ("apex_pair_2", json!({"on": true, "a": 34, "b": 34})), ("apex_pair_mode_2", json!(0)), ("apex_pair_mode_1", json!(4))] {
            assert!(matches!(write(&f, Family::Full, &keys, id, &v), Some(Err(Error::Invalid(_)))), "{id} {v}");
        }
        write(&f, Family::Full, &keys, "apex_pair_1", &json!({"on": false})).unwrap().unwrap();
        assert_eq!(value(&f, &keys, "apex_pair_1")["on"], false);
        assert!(["apex_pair_0", "apex_pair_11", "effect"].iter().all(|id| write(&f, Family::Full, &keys, id, &json!(1)).is_none()));
    }

    #[test]
    fn key_functions() {
        let (f, keys) = keyboard();
        let known = actions(Family::Full);
        for a in &known {
            assert_eq!(parse(&a.value, &known).map(|r| text(&r)), Some(a.value.clone()), "{}", a.label);
        }
        assert_eq!((parse("51000306", &known), parse("51001f06", &known), parse("51000000", &known), parse("510000ff", &known), parse("5100é", &known)), (Some([0x51, 0xe0, 0xe1, 6, 0]), None, None, None, None));
        assert_eq!(value(&f, &keys, KEYMAP)["31"], json!({"n": "51000004", "f": "0000000000"}));
        write(&f, Family::Full, &keys, KEYMAP, &json!({"31": {"n": "51000106", "f": "61e9000000"}, "42": {"n": "0000000000"}, "120": {"f": "0000000000"}})).unwrap().unwrap();
        assert_eq!(value(&f, &keys, KEYMAP)["31"], json!({"n": "51000106", "f": "61e9000000"}));
        let s = f.0.borrow();
        assert!(s.binds[0][&0x31] == [0; 5] && s.binds[0][&0x32] == [0; 5] && s.binds[1][&0x42] == [0; 5] && s.lights[0] == 1 << 4);
        drop(s);
        assert!(matches!(write(&f, Family::Full, &keys, KEYMAP, &json!({"31": {"n": "7101000000"}})), Some(Err(Error::Invalid(_)))));
    }

    /// Answers with an error every other time, as the real one does.
    struct Gen3(RefCell<(Vec<Vec<u8>>, Vec<u8>, bool)>, RefCell<[Vec<u8>; 2]>);
    impl Port for Gen3 {
        fn write(&self, data: &[u8]) -> Result<()> {
            self.0.borrow_mut().0.push(data.to_vec());
            Ok(())
        }
        fn feature(&self, b: &[u8]) -> Result<()> {
            assert!(b.len() == 645 && b[0] == 0 && b[3] == 91 && b[4..].chunks(6).take(91).zip(GEN3_KEYS).all(|(c, u)| c[0] == u));
            if b[1] == 0xb6 { self.0.borrow_mut().1 = b.to_vec() } else { self.1.borrow_mut()[b[2] as usize] = b[4..550].to_vec() }
            Ok(())
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            Ok(0)
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            let s = &mut *self.0.borrow_mut();
            s.2 = !s.2;
            buf[1..5].copy_from_slice(&[0xb6, s.2 as u8, s.1[2], 91]);
            if !s.2 {
                buf[5..551].copy_from_slice(&self.1.borrow()[s.1[2] as usize]);
            }
            Ok(645)
        }
        fn pause(&self, _: u64) {}
    }

    #[test]
    fn tkl_gen3_functions() {
        assert!(family(0x1038, 0x1614, 0x0415).is_none() && family(0x1038, 0x1614, FIRMWARE) == Some(Family::Full));
        let family = family(0x1038, TKL_GEN3, 0).unwrap();
        let layers = [GEN3_KEYS.iter().flat_map(|u| [*u, 0x51, *u, 0, 0, 0]).collect(), GEN3_KEYS.iter().flat_map(|u| if *u == 0x42 { [*u, 0x62, 1, 0, 0, 0] } else { [*u, 0, 0, 0, 0, 0] }).collect()];
        let (f, keys) = (Gen3(RefCell::new((vec![], vec![], false)), RefCell::new(layers)), keys::board(keys::Board::Tkl));
        let value = || {
            let mut out = vec![];
            read(&f, family, &keys, &mut out).unwrap();
            assert_eq!(out.len(), 1);
            out.remove(0).value
        };
        assert_eq!(value()["31"], json!({"n": "51000004", "f": "0000000000"}));
        write(&f, family, &keys, KEYMAP, &json!({"31": {"n": "5100000000", "f": "61e9000000"}, "110": {"n": "51000039"}})).unwrap().unwrap();
        assert_eq!((&value()["31"], &value()["110"]["n"], &value()["33"]["n"]), (&json!({"n": "5100000000", "f": "61e9000000"}), &json!("51000039"), &json!("51000007")));
        let lights = f.0.borrow().0.concat();
        assert_eq!((lights[1], lights[2], lights[2 + 8], lights.len()), (0x3c, 0x10, 0x04, 65));
        assert!(write(&f, family, &keys, TRAVEL, &json!({})).is_none());
        assert!(matches!(write(&f, family, &keys, KEYMAP, &json!({"31": {"n": "7201000000"}})), Some(Err(Error::Invalid(_)))));
    }
}
