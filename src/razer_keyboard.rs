// SPDX-FileCopyrightText: 2015 Terri Cain and OpenRazer contributors
// SPDX-FileCopyrightText: 2026 Jyn (EasyRazer)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Razer Huntsman V3 analog keyboards. Protocol per EasyRazer (GPL-3.0-or-later) and OpenRazer (GPL-2.0-or-later).
//!
//! Settings are written to profile 0, the working copy in RAM: it does not wear the onboard memory and,
//! on disconnect, the keyboard returns to its stored profiles. Only macros and "save to keyboard" use the memory.

use crate::device::*;
use crate::keyboards::Port;
use crate::keys::{Board, Plate};
use crate::macros::{self, Macro};
use crate::{keymap, keys, razer, razer_keys, usages};
use hidapi::{DeviceInfo, HidApi};
use serde_json::{Map, Value, json};
use std::{cell::OnceCell, collections::BTreeMap};

const TID: u8 = 0x1f;
const RAM: u8 = 0;
const LED: u8 = 5;
const COLS: usize = 22;
const SLOTS: u8 = 6;
const MACROS: u8 = 50;
/// Data per packet when reading or writing a macro.
const CHUNK: usize = 72;
/// The keyboard commits to memory about 100 ms after the last command.
const FLASH: u64 = 300;
/// Firmware units per millimeter.
const MM: f64 = 16380.0;

pub struct Model {
    pub pid: u16,
    pub name: &'static str,
    /// Unless `razer_keys` has its matrix.
    board: Board,
    max_mm: f64,
    /// Buttons M next to the dial, or `None` without a dial, as in Razer's manuals.
    dial: Option<usize>,
}

const fn model(pid: u16, name: &'static str, board: Board, dial: Option<usize>) -> Model {
    Model { pid, name, board, max_mm: 4.0, dial }
}

/// Controls that are not keys, and what they send whatever function they are given (`Key::sends`).
/// Seen in a real Huntsman V3 Pro TKL: it stores and gives back the new function, but pressing them does the same as before.
const DIAL: [(u8, &str, Option<u8>); 8] = [
    (0xce, "Knob, left", None),
    (0xc8, "Knob, press", Some(usages::MUTE)),
    (0xcc, "Knob, right", None),
    (0xcd, "Media button, once", Some(usages::PLAY)),
    (0xca, "Media button, twice", Some(usages::NEXT)),
    (0xc9, "Media button, three times", Some(usages::PREVIOUS)),
    (0xd6, "Button M1", Some(0)),
    (0xd7, "Button M2", Some(0)),
];

pub const MODELS: &[Model] = &[
    model(0x02a7, "Razer Huntsman V3 Pro TKL", Board::ProTkl, Some(1)),
    model(0x02b0, "Razer Huntsman V3 Pro Mini", Board::ProTkl, None),
    model(0x02a6, "Razer Huntsman V3 Pro", Board::Full, Some(2)),
    model(0x02cf, "Razer Huntsman V3 Pro 8KHz", Board::Full, Some(2)),
    model(0x02d0, "Razer Huntsman V3 Pro TKL 8KHz", Board::ProTkl, Some(1)),
    model(0x02d8, "Razer Huntsman Signature Edition", Board::ProTkl, None),
    model(0x02e5, "Razer Huntsman V3 TKL 8KHz", Board::Tkl, None),
    Model { max_mm: 2.8, ..model(0x02e6, "Razer Huntsman V3 Pro Low-profile TKL 8KHz", Board::ProTkl, Some(1)) },
];

const EFFECTS: &[(u8, EffectOpt)] = &[
    (0, EffectOpt { value: "off", label: "Off", colors: 0, speed: false, direction: false, keys: false, exact: false }),
    (1, EffectOpt { value: "static", label: "Static", colors: 1, speed: false, direction: false, keys: false, exact: false }),
    (2, EffectOpt { value: "breathing", label: "Breathing", colors: 2, speed: false, direction: false, keys: false, exact: false }),
    (3, EffectOpt { value: "spectrum", label: "Spectrum", colors: 0, speed: false, direction: false, keys: false, exact: false }),
    (4, EffectOpt { value: "wave", label: "Wave", colors: 0, speed: false, direction: true, keys: false, exact: false }),
    (5, EffectOpt { value: "reactive", label: "Reactive", colors: 1, speed: true, direction: false, keys: false, exact: false }),
    (6, EffectOpt { value: "ripple", label: "Reactive ripple", colors: 1, speed: true, direction: false, keys: false, exact: false }),
    (7, EffectOpt { value: "starlight", label: "Starlight", colors: 2, speed: true, direction: false, keys: false, exact: false }),
    (8, EffectOpt { value: "custom", label: "Per key", colors: 0, speed: false, direction: false, keys: true, exact: false }),
];

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let ours = d.vendor_id() == 0x1532 && d.interface_number() == 3 && MODELS.iter().any(|m| m.pid == d.product_id());
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = MODELS.iter().find(|m| m.pid == d.product_id()).ok_or(Error::Offline)?;
    let hid = crate::device::open(api, d).map_err(|e| Error::Io(e.to_string()))?;
    Ok(vec![Box::new(Keyboard { hid, model, colors: None, macros: BTreeMap::new(), plate: OnceCell::new() })])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    MODELS.iter().map(|model| (model.name.into(), Keyboard { hid: (), model, colors: None, macros: BTreeMap::new(), plate: OnceCell::from(None) }.assignable())).collect()
}

#[cfg(test)]
pub fn count() -> usize {
    MODELS.len()
}

#[cfg(test)]
pub fn fake(i: usize, hid: impl Port + 'static) -> Box<dyn Driver> {
    let model = &MODELS[i];
    Box::new(Keyboard { hid, model, colors: None, macros: BTreeMap::new(), plate: OnceCell::new() })
}

struct Keyboard<P: Port> {
    hid: P,
    model: &'static Model,
    /// Per-key colors sent. The keyboard does not allow reading them.
    colors: Option<BTreeMap<u8, [u8; 3]>>,
    /// Macros already read. Only the application stores the name.
    macros: BTreeMap<u8, Macro>,
    /// ISO, ANSI or JIS, once asked.
    plate: OnceCell<Option<Plate>>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Travel {
    act: u16,
    rel: u16,
    rt: bool,
    down: u16,
    up: u16,
}

/// Version of the keyboard from its language, by the numbers in OpenRazer (GPL-2.0-or-later). The rest are not known.
fn plate(language: u8) -> Option<Plate> {
    match language {
        0x01 | 0x81 => Some(Plate::Ansi),
        // German, French, British, Nordic, Turkish, Swiss, Spanish, Italian and Portuguese.
        0x03 | 0x04 | 0x06 | 0x07 | 0x0a | 0x0f..=0x12 => Some(Plate::Iso),
        0x0c => Some(Plate::Jis),
        _ => None,
    }
}

fn mm(raw: u16) -> f64 {
    (raw as f64 / MM * 100.0).round() / 100.0
}

fn raw(mm: f64) -> u16 {
    (mm * MM).round() as u16
}

fn encode_effect(slot: u8, v: &Value) -> Result<Vec<u8>> {
    let Some((code, e)) = EFFECTS.iter().find(|(_, e)| v["effect"] == e.value) else { return invalid("unknown effect") };
    let colors = match &v["colors"] {
        Value::Null => vec![],
        Value::Array(a) if a.len() <= e.colors as usize => a.iter().map(color).collect::<Result<Vec<_>>>()?,
        _ => return invalid("too many colors for this effect"),
    };
    if matches!(e.value, "static" | "reactive" | "ripple") && colors.is_empty() {
        return invalid("this effect needs a color");
    }
    let speed = if e.speed { number(v.get("speed").unwrap_or(&json!(2)), 1.0, 3.0)? as u8 } else { 0 };
    let n = colors.len() as u8;
    let mut b = vec![slot, LED, *code];
    b.extend(match e.value {
        "static" => [0, 0, 1],
        "breathing" => [n, 0, n],
        "wave" => [number(v.get("direction").unwrap_or(&json!(1)), 1.0, 2.0)? as u8, 0x28, 0],
        "reactive" | "ripple" => [0, speed, 1],
        "starlight" => [0, speed, n],
        _ => [0, 0, 0],
    });
    b.extend(colors.concat());
    b.resize(12, 0);
    Ok(b)
}

fn decode_effect(r: &[u8]) -> Value {
    let Some((_, e)) = EFFECTS.iter().find(|(c, _)| *c == r[2]) else { return Value::Null };
    let n = r[5].min(e.colors) as usize;
    let mut v = json!({ "effect": e.value });
    if e.colors > 0 {
        v["colors"] = r[6..12].chunks(3).take(n).map(hex).collect();
    }
    if e.speed {
        v["speed"] = r[4].into();
    }
    if e.direction {
        v["direction"] = r[3].into();
    }
    v
}

/// Applies the changes on top of the current values. Returns only the keys that change.
fn merge(now: &BTreeMap<u8, Travel>, changes: &Map<String, Value>, max: f64) -> Result<BTreeMap<u8, Travel>> {
    let mut out = BTreeMap::new();
    for (key, v) in changes {
        let Some((id, old)) = key.parse().ok().and_then(|id| Some((id, *now.get(&id)?))) else { return invalid("unknown key") };
        let Some(fields) = v.as_object() else { return invalid("expected one object per key") };
        let mut t = old;
        for (f, v) in fields {
            let same = |now: u16| v.as_f64().is_some_and(|v| v >= 0.0 && raw(v) == now);
            match f.as_str() {
                // Whatever a key already has does not keep the others from changing.
                "act" if same(old.act) => {}
                "rel" if same(old.rel) => {}
                "down" if same(old.down) => {}
                "up" if same(old.up) => {}
                "act" => t.act = raw(number(v, 0.1, max)?),
                "rel" => t.rel = raw(number(v, 0.02, max)?),
                "down" => t.down = raw(number(v, 0.02, max)?),
                "up" => t.up = raw(number(v, 0.02, max)?),
                "rt" => t.rt = v.as_bool().ok_or(Error::Invalid("rt must be true or false".into()))?,
                _ => return invalid("unknown field"),
            }
        }
        if t != old && t.rel > t.act {
            return invalid("release cannot be below actuation");
        }
        if t != old {
            out.insert(id, t);
        }
    }
    Ok(out)
}

/// Adds the requested colors to the existing ones.
fn merge_colors(keys: &[Key], now: Option<&BTreeMap<u8, [u8; 3]>>, changes: &Value) -> Result<BTreeMap<u8, [u8; 3]>> {
    let Some(changes) = changes.as_object() else { return invalid("expected one color per key") };
    let mut out = now.cloned().unwrap_or_else(|| keys.iter().map(|k| (k.id, [0; 3])).collect());
    for (id, c) in changes {
        let Some(old) = id.parse().ok().and_then(|id: u8| out.get_mut(&id)) else { return invalid("unknown key") };
        *old = color(c)?;
    }
    Ok(out)
}

impl<P: Port> Keyboard<P> {
    fn keys(&self) -> Vec<Key> {
        self.arranged([].iter())
    }

    fn arranged<'a>(&self, controls: impl Iterator<Item = &'a (u8, &'static str, Option<u8>)>) -> Vec<Key> {
        let rows = razer_keys::matrix(self.model.pid);
        let mut out = rows.map_or_else(|| keys::board(self.model.board), razer_keys::keys);
        out.extend(controls.map(|&(id, label, sends)| Key { sends, ..Key::control(id, label, if label.starts_with("Knob") { Form::Dial } else { Form::Button }) }));
        let slots = rows.map_or_else(|| keys::slots(self.model.board), razer_keys::slots);
        keys::arrange(&mut out, slots, *self.plate.get_or_init(|| self.ask(0, 0x86, 2, &[]).ok().and_then(|r| plate(r[0]))));
        out
    }

    /// The keys and the controls next to them.
    fn assignable(&self) -> Vec<Key> {
        // As they are, from left to right.
        let (rest, buttons) = DIAL.split_at(6);
        self.arranged(self.model.dial.into_iter().flat_map(|macros| buttons[..macros].iter().chain(rest)))
    }

    fn assignments(&self, slot: u8) -> Result<BTreeMap<u8, [keymap::Raw; 2]>> {
        let ids: Vec<u8> = self.assignable().iter().map(|k| k.id).filter(|id| *id != keys::FN).collect();
        let mut out = BTreeMap::new();
        for ids in ids.chunks(8) {
            let query = |layer| {
                let mut args = vec![slot];
                ids.iter().for_each(|id| args.extend([*id, layer, 0, 0, 0, 0, 0, 0, 0]));
                self.ask(2, 0x9e, args.len() as u8, &args)
            };
            // Another program talking to the keyboard can leave us its reply: what is missing is asked for again, once.
            for _ in 0..2 {
                let (normal, func) = (query(0)?, query(1)?);
                for (i, id) in ids.iter().enumerate() {
                    let (n, f) = (&normal[1 + i * 9..][..9], &func[1 + i * 9..][..9]);
                    if n[..2] == [*id, 0] && f[..2] == [*id, 1] {
                        out.insert(*id, [keymap::raw(&n[2..]), keymap::raw(&f[2..])]);
                    }
                }
                if ids.iter().all(|id| out.contains_key(id)) {
                    break;
                }
            }
        }
        Ok(out)
    }

    fn paint(&self, slot: u8, colors: &BTreeMap<u8, [u8; 3]>) -> Result<()> {
        let mut grid = [[[0; 3]; COLS]; 6];
        for (id, c) in colors {
            for (row, col) in keys::cells(*id) {
                grid[row][col] = *c;
            }
        }
        let grid: Vec<Vec<[u8; 3]>> = match razer_keys::matrix(self.model.pid) {
            Some(rows) => rows.iter().map(|r| r.iter().map(|k| colors.get(k).copied().unwrap_or_default()).collect()).collect(),
            None => grid.map(Vec::from).into(),
        };
        for (row, cells) in (0..).zip(grid) {
            let mut args = vec![slot, LED, row, 0, cells.len() as u8 - 1];
            args.extend(cells.concat());
            self.ask(0x0f, 3, args.len() as u8, &args)?;
        }
        self.ask(0x0f, 2, 12, &[slot, LED, 8])?;
        Ok(())
    }

    fn ask(&self, class: u8, id: u8, size: u8, args: &[u8]) -> Result<Vec<u8>> {
        Ok(razer::request(&self.hid, TID, class, id, size, args)?)
    }

    fn travel(&self, slot: u8) -> Result<BTreeMap<u8, Travel>> {
        let ids: Vec<u8> = self.keys().iter().map(|k| k.id).collect();
        let mut out = BTreeMap::new();
        for ids in ids.chunks(13) {
            let query = |cmd, step: usize| {
                let mut args = vec![0; 2 + ids.len() * step];
                args[1] = slot;
                for (i, id) in ids.iter().enumerate() {
                    args[2 + i * step] = *id;
                }
                self.ask(2, cmd, args.len() as u8, &args)
            };
            let act = query(0x99, 5)?;
            let rt = query(0x9a, 6)?;
            for (i, id) in ids.iter().enumerate() {
                let (a, r) = (&act[2 + i * 5..][..5], &rt[2 + i * 6..][..6]);
                // A key this keyboard does not have is not echoed back.
                if a[0] == *id && r[0] == *id {
                    let word = |s: &[u8]| u16::from_be_bytes([s[0], s[1]]);
                    out.insert(*id, Travel { rel: word(&a[1..]), act: word(&a[3..]), rt: r[1] == 1, up: word(&r[2..]), down: word(&r[4..]) });
                }
            }
        }
        Ok(out)
    }
}

impl<P: Port> Driver for Keyboard<P> {
    fn id(&self) -> String {
        format!("1532-{:04x}", self.model.pid)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let fw = self.ask(0, 0x81, 2, &[])?;
        let macros = self.read_macros()?;
        let free = self.ask(6, 0x86, 12, &[])?;
        let mut v = self.values(RAM)?;
        let assigned = v["keymap"].as_object().cloned().unwrap_or_default();
        let traveled = v["travel"].as_object().cloned().unwrap_or_default();
        let only = |m: &Map<String, Value>| self.keys().into_iter().filter(|k| m.contains_key(&k.id.to_string())).collect::<Vec<_>>();
        let mut actions = keymap::actions();
        actions.extend(keymap::macro_actions(&macros));
        // What the buttons M bring from the factory: without it here, there would be no way back to it.
        actions.extend((1..=self.model.dial.unwrap_or(0) as u8).map(|n| Action { group: "Special", label: format!("Factory function of M{n}"), value: format!("1101{:02x}", 0xf4 + n) }));
        let mut s = |id: &'static str, group, label: &str, kind, help| Setting { id, group, label: label.into(), kind, value: v.remove(id).unwrap_or_default(), help };
        let slots = (1..=SLOTS).map(|n| opt(n, format!("Profile {n}"))).collect();
        let mut out = vec![
            s("profile", "Keyboard memory", "Active onboard profile", Kind::Choice { options: slots }, "The keyboard loads what it has in that profile, and then what you chose here for it. It can also be changed with Fn."),
            s("macros", "Macros", "Keyboard macros", Kind::Macros { keys: usages::all(), max: MACROS, repeat: false, taken: vec![] }, "Saved in the keyboard, unencrypted: do not record passwords. Many online games ban macros."),
            s("brightness", "Lighting", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, ""),
            s("effect", "Lighting", "Effect", Kind::Effect { options: EFFECTS.iter().map(|(_, e)| e.clone()).collect(), keys: self.keys() }, ""),
            s("keymap", "Keys", "Key assignments", Kind::KeyMap { keys: self.assignable().into_iter().filter(|k| assigned.contains_key(&k.id.to_string())).collect(), actions, layers: vec!["Normal", "With Fn"], combo: "0202" }, ""),
            s("travel", "Keys", "Actuation and Rapid Trigger", Kind::KeyTravel { keys: only(&traveled), max: self.model.max_mm }, ""),
            s("rt_continuous", "Keys", "Continuous Rapid Trigger", Kind::Toggle, "Stays active until the key is fully released."),
            s("snap_tap", "Keys", "Snap Tap", Kind::KeyPair { keys: only(&traveled) }, "Some games, such as Counter-Strike 2, kick you from the match for using it."),
        ];
        out[0].value = self.ask(5, 0x84, 1, &[])?[0].into();
        out[1].value = json!(macros);
        let info = |id, label: &str, value: String| Setting { id, group: "Information", label: label.into(), kind: Kind::Info, value: value.into(), help: "" };
        out.push(info("firmware", "Firmware", format!("{}.{}", fw[0], fw[1])));
        out.push(info("macro_memory", "Free macro memory", format!("{} KB", be32(&free[8..]) / 1024)));
        let others = u16::from_be_bytes([free[0], free[1]]) as usize - macros.len().min(u16::from_be_bytes([free[0], free[1]]) as usize);
        if others > 0 {
            out.push(info("other_macros", "Macros from other programs", format!("{others}, left untouched")));
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match id {
            "profile" => match v.as_u64() {
                Some(n) if (1..=SLOTS as u64).contains(&n) => {
                    self.ask(5, 4, 1, &[n as u8])?;
                    self.colors = None;
                    self.hid.pause(FLASH);
                    Ok(())
                }
                _ => invalid("unknown profile"),
            },
            "macros" => self.write_macros(macros::parse(v, MACROS, false)?),
            _ => self.put(RAM, id, v),
        }
    }

    fn stored(&self, id: &str) -> bool {
        matches!(id, "profile" | "macros")
    }

    fn reloads(&self, id: &str) -> bool {
        id == "profile"
    }

    fn per_profile(&self, id: &str) -> bool {
        id != "macros"
    }

    fn slots(&self) -> u8 {
        SLOTS
    }

    fn read_slot(&mut self, slot: u8) -> Result<Map<String, Value>> {
        if !(1..=SLOTS).contains(&slot) {
            return invalid("unknown profile");
        }
        self.values(slot)
    }

    fn write_slot(&mut self, slot: u8, settings: &Map<String, Value>) -> Result<()> {
        if !(1..=SLOTS).contains(&slot) {
            return invalid("unknown profile");
        }
        for (id, v) in settings {
            if !v.is_null() && !self.stored(id) {
                self.put(slot, id, v)?;
            }
        }
        self.hid.pause(FLASH);
        Ok(())
    }
}

impl<P: Port> Keyboard<P> {
    /// The settings of an onboard profile, or of the working copy if it is 0.
    fn values(&self, slot: u8) -> Result<Map<String, Value>> {
        let bright = self.ask(0x0f, 0x84, 3, &[slot, LED])?[2];
        let effect = self.ask(0x0f, 0x82, 12, &[slot, LED])?;
        let snap = self.ask(2, 0xa1, 4, &[slot])?;
        let cont = self.ask(2, 0xa0, 2, &[slot])?;
        let effect = match (effect[2], self.colors.as_ref().filter(|_| slot == RAM)) {
            (8, Some(c)) => json!({ "effect": "custom", "keys": c.iter().map(|(id, c)| (id.to_string(), hex(c).into())).collect::<Map<_, _>>() }),
            (8, None) => Value::Null,
            _ => decode_effect(&effect),
        };
        let travel = self.travel(slot)?;
        let travel: Map<String, Value> =
            travel.iter().map(|(id, t)| (id.to_string(), json!({ "act": mm(t.act), "rel": mm(t.rel), "rt": t.rt, "down": mm(t.down), "up": mm(t.up) }))).collect();
        Ok(Map::from_iter([
            ("brightness".into(), json!((bright as f64 / 2.55).round())),
            ("effect".into(), effect),
            ("keymap".into(), keymap::to_json(&self.assignments(slot)?, false)),
            ("travel".into(), travel.into()),
            ("rt_continuous".into(), json!(cont[1] == 1)),
            ("snap_tap".into(), json!({ "on": snap[1] == 1, "a": snap[2], "b": snap[3] })),
        ]))
    }

    fn put(&mut self, slot: u8, id: &str, v: &Value) -> Result<()> {
        match id {
            "brightness" => {
                let b = (number(v, 0.0, 100.0)? * 2.55).round() as u8;
                self.ask(0x0f, 0x04, 3, &[slot, LED, b])?;
            }
            "effect" if v["effect"] == "custom" => {
                let colors = merge_colors(&self.keys(), self.colors.as_ref(), &v["keys"])?;
                self.paint(slot, &colors)?;
                if slot == RAM {
                    self.colors = Some(colors);
                }
            }
            "effect" => {
                self.ask(0x0f, 0x02, 12, &encode_effect(slot, v)?)?;
            }
            "keymap" => {
                for part in keymap::merge(&self.assignments(slot)?, v, false)?.chunks(8) {
                    let mut args = vec![slot];
                    part.iter().for_each(|(id, layer, r)| {
                        args.extend([*id, *layer]);
                        args.extend(r);
                    });
                    self.ask(2, 0x1e, args.len() as u8, &args)?;
                }
            }
            "rt_continuous" => {
                let Some(on) = v.as_bool() else { return invalid("expected true or false") };
                self.ask(2, 0x20, 2, &[slot, on as u8])?;
            }
            "snap_tap" => {
                let known = |v: &Value| self.keys().iter().find(|k| v.as_u64() == Some(k.id as u64)).map(|k| k.id);
                let (Some(on), Some(a), Some(b)) = (v["on"].as_bool(), known(&v["a"]), known(&v["b"])) else { return invalid("expected two keys") };
                if a == b {
                    return invalid("the two keys must be different");
                }
                self.ask(2, 0x21, 4, &[slot, on as u8, a, b])?;
            }
            "travel" => {
                let Some(changes) = v.as_object() else { return invalid("expected an object") };
                let mut now = self.travel(slot)?;
                let changed = merge(&now, changes, self.model.max_mm)?;
                let rapid = |t: &Travel| (t.rt, t.down, t.up);
                let touched = changed.iter().any(|(id, t)| rapid(t) != rapid(&now[id]));
                for part in changed.iter().collect::<Vec<_>>().chunks(13) {
                    let mut act = vec![0, slot];
                    for (id, t) in part {
                        act.push(**id);
                        act.extend([t.rel, t.act].map(u16::to_be_bytes).concat());
                    }
                    self.ask(2, 0x19, act.len() as u8, &act)?;
                }
                if touched {
                    now.extend(changed);
                    // Key FF is the switch of the whole profile and changes every key, so all of them follow.
                    let mut rt = vec![[0xff, now.values().any(|t| t.rt) as u8, 0, 0, 0, 0]];
                    rt.extend(now.iter().map(|(id, t)| {
                        let ([a, b], [c, d]) = (t.up.to_be_bytes(), t.down.to_be_bytes());
                        [*id, t.rt as u8, a, b, c, d]
                    }));
                    for part in rt.chunks(13) {
                        let args = [&[0, slot], part.as_flattened()].concat();
                        self.ask(2, 0x1a, args.len() as u8, &args)?;
                    }
                }
            }
            _ => return invalid("unknown setting"),
        }
        Ok(())
    }

    /// Our own macros on the keyboard. Those of other programs are left alone: they cannot be read in full.
    fn read_macros(&mut self) -> Result<Vec<Macro>> {
        let ids = self.ask(6, 0x81, 80, &[])?;
        let count = u16::from_be_bytes([ids[0], ids[1]]) as usize;
        // ponytail: one reply carries 39 ids; with more macros the rest are not seen.
        let ours: Vec<u8> = ids[2..].as_chunks::<2>().0.iter().take(count).filter(|c| c[0] == keymap::macro_id(0)[0] && (1..=MACROS).contains(&c[1])).map(|c| c[1]).collect();
        self.macros.retain(|id, _| ours.contains(id));
        for id in ours {
            if !self.macros.contains_key(&id)
                && let Some(events) = self.read_body(id)?
            {
                self.macros.insert(id, Macro { id, name: format!("Macro {id}"), repeat: Default::default(), events });
            }
        }
        Ok(self.macros.values().cloned().collect())
    }

    /// `None` if it is incomplete or holds something unknown.
    fn read_body(&self, id: u8) -> Result<Option<Vec<macros::Event>>> {
        let key = keymap::macro_id(id);
        let size = be32(&self.ask(6, 0x88, 6, &key)?[2..]) as usize;
        if size < macros::PAD.len() || size > macros::MAX_EVENTS * 5 {
            return Ok(None);
        }
        let mut body = vec![];
        // It does not return the last six bytes, the padding.
        while body.len() < size - macros::PAD.len() {
            let n = (size - macros::PAD.len() - body.len()).min(CHUNK);
            let args = [&key[..], &(body.len() as u32).to_be_bytes(), &[n as u8]].concat();
            let r = self.ask(6, 0x89, 7 + n as u8, &args)?;
            if r[6] as usize != n {
                return Ok(None);
            }
            body.extend(&r[7..7 + n]);
        }
        body.extend(macros::PAD);
        Ok(macros::decode(&body))
    }

    /// Touches the keyboard memory only if the steps change.
    fn write_macros(&mut self, want: Vec<Macro>) -> Result<()> {
        let now = self.read_macros()?;
        let gone: Vec<u8> = now.iter().map(|m| m.id).filter(|id| want.iter().all(|w| w.id != *id)).collect();
        let used = self.assignments(RAM)?;
        if let Some(m) = now.iter().find(|m| gone.contains(&m.id) && used.values().flatten().any(|r| keymap::plays(r, m.id))) {
            return invalid(&format!("\"{}\" is assigned to a key; change it before deleting the macro", m.name));
        }
        let new: Vec<(&Macro, Vec<u8>)> = want.iter().filter(|w| now.iter().all(|m| (m.id, &m.events) != (w.id, &w.events))).map(|m| (m, macros::encode(&m.events))).collect();
        let free = self.ask(6, 0x86, 12, &[])?;
        // Each one takes eight bytes more than its size, rounded to eight.
        let need: usize = new.iter().map(|(_, b)| 8 + (b.len() + 6).next_multiple_of(8)).sum();
        if need > be32(&free[4..]) as usize {
            return invalid("it does not fit in the keyboard memory");
        }
        let touched = !new.is_empty() || !gone.is_empty();
        for id in gone.iter().copied().chain(new.iter().map(|(m, _)| m.id).filter(|id| now.iter().any(|m| m.id == *id))) {
            self.ask(6, 3, 2, &keymap::macro_id(id))?;
            self.macros.remove(&id);
        }
        for (m, body) in new {
            let key = keymap::macro_id(m.id);
            // One half-written by an earlier interruption is not listed, but takes up the slot.
            if let Err(e) = self.store_macro(&key, &body) {
                let _ = self.ask(6, 3, 2, &key);
                return Err(e);
            }
        }
        if touched {
            self.hid.pause(FLASH);
        }
        // Read back from the keyboard and only then named.
        self.read_macros()?;
        for w in want {
            if let Some(m) = self.macros.get_mut(&w.id) {
                m.name = w.name;
            }
        }
        Ok(())
    }

    fn store_macro(&self, key: &[u8; 2], body: &[u8]) -> Result<()> {
        let alloc = [&key[..], &(body.len() as u32).to_be_bytes()].concat();
        if self.ask(6, 8, 6, &alloc).is_err() {
            let _ = self.ask(6, 3, 2, key);
            self.ask(6, 8, 6, &alloc)?;
        }
        for (i, part) in (0..).zip(body.chunks(CHUNK)) {
            let args = [&key[..], &(i * CHUNK as u32).to_be_bytes(), &[part.len() as u8], part].concat();
            self.ask(6, 9, args.len() as u8, &args)?;
        }
        Ok(())
    }
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_round_trip() {
        for v in [
            json!({"effect": "off"}),
            json!({"effect": "static", "colors": ["#ffc0cb"]}),
            json!({"effect": "breathing", "colors": []}),
            json!({"effect": "breathing", "colors": ["#010203", "#040506"]}),
            json!({"effect": "wave", "direction": 2}),
            json!({"effect": "starlight", "colors": ["#010203"], "speed": 3}),
        ] {
            assert_eq!(decode_effect(&encode_effect(RAM, &v).unwrap()), v);
        }
        // Bytes read from a real Huntsman V3 Pro TKL.
        assert_eq!(decode_effect(&[4, 5, 1, 0, 0, 1, 0xff, 0xc0, 0xcb, 0, 0, 0]), json!({"effect": "static", "colors": ["#ffc0cb"]}));
        for v in [json!(null), json!({"effect": "static"}), json!({"effect": "off", "colors": ["#010203"]}), json!({"effect": "wave", "direction": 3})] {
            assert!(encode_effect(RAM, &v).is_err(), "{v}");
        }
    }

    /// Answers every key asked with "Mute", as the firmware does even with keys it does not have.
    struct Echo(std::cell::RefCell<[u8; 90]>);
    impl Port for Echo {
        fn write(&self, _: &[u8]) -> Result<()> {
            Ok(())
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            Ok(0)
        }
        fn feature(&self, b: &[u8]) -> Result<()> {
            self.0.borrow_mut().copy_from_slice(&b[1..]);
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let mut r = *self.0.borrow();
            r[0] = 2;
            for k in r[9..88].as_chunks_mut::<9>().0.iter_mut().filter(|k| k[0] != 0) {
                k[2..6].copy_from_slice(&[0x0a, 2, 0, 0xe2]);
            }
            r[88] = r[2..88].iter().fold(0, |a, b| a ^ b);
            b[1..].copy_from_slice(&r);
            Ok(91)
        }
    }

    #[test]
    fn dial_and_buttons() {
        for (pid, extra) in [(0x02a7, 7), (0x02a6, 8), (0x02b0, 0)] {
            let model = MODELS.iter().find(|m| m.pid == pid).unwrap();
            let k = Keyboard { hid: Echo([0; 90].into()), model, colors: None, macros: BTreeMap::new(), plate: OnceCell::from(None) };
            let all = k.assignable();
            assert_eq!(all.len() - k.keys().len(), extra);
            assert!(all.iter().enumerate().all(|(i, a)| all[..i].iter().all(|b| b.id != a.id)));
            let now = k.assignments(RAM).unwrap();
            assert_eq!((now.len(), now.contains_key(&0xcc)), (all.len() - 1, extra > 0));
        }
    }

    /// Travel of the keys as in EasyRazer: entries of single keys leave the Rapid Trigger switch of the profile alone, and key FF sets it along with all of them.
    struct Travels {
        switch: bool,
        keys: BTreeMap<u8, [u8; 5]>,
        last: [u8; 90],
    }
    #[derive(Clone)]
    struct Analog(std::rc::Rc<std::cell::RefCell<Travels>>);
    impl Port for Analog {
        fn write(&self, _: &[u8]) -> Result<()> {
            Ok(())
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            Ok(0)
        }
        fn feature(&self, b: &[u8]) -> Result<()> {
            let Travels { switch, keys, last } = &mut *self.0.borrow_mut();
            last.copy_from_slice(&b[1..]);
            let end = 8 + last[5] as usize;
            match last[7] {
                0x9a => {
                    for k in last[10..end].as_chunks_mut::<6>().0 {
                        let id = k[0];
                        k[1..].copy_from_slice(keys.entry(id).or_insert([0, 0x2c, 0xca, 0x2c, 0xca]));
                    }
                }
                0x1a => {
                    for k in last[10..end].as_chunks::<6>().0 {
                        if k[0] == 0xff {
                            *switch = k[1] == 1;
                            assert_eq!(k[2..], [0; 4], "keeps the distances");
                            keys.values_mut().for_each(|v| v[0] = k[1]);
                        } else {
                            keys.insert(k[0], k[1..].try_into().unwrap());
                        }
                    }
                }
                _ => {}
            }
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let mut r = self.0.borrow().last;
            r[0] = 2;
            r[88] = r[2..88].iter().fold(0, |a, b| a ^ b);
            b[1..].copy_from_slice(&r);
            Ok(91)
        }
    }

    #[test]
    fn rapid_trigger_switch() {
        let hid = Analog(std::rc::Rc::new(Travels { switch: false, keys: BTreeMap::new(), last: [0; 90] }.into()));
        let mut k = Keyboard { hid: hid.clone(), model: &MODELS[0], colors: None, macros: BTreeMap::new(), plate: OnceCell::from(None) };
        let on = || hid.0.borrow().keys.iter().filter(|(_, v)| v[0] == 1).map(|(id, _)| *id).collect::<Vec<_>>();
        for (v, switch, keys) in [
            (json!({"31": {"rt": true, "down": 0.1}}), true, vec![31]),
            (json!({"32": {"rt": true}}), true, vec![31, 32]),
            (json!({"31": {"rt": false}}), true, vec![32]),
            (json!({"32": {"rt": false}}), false, vec![]),
        ] {
            k.put(RAM, "travel", &v).unwrap();
            assert_eq!((hid.0.borrow().switch, on()), (switch, keys), "{v}");
        }
        assert_eq!(hid.0.borrow().keys[&31], [0, 0x2c, 0xca, 0x06, 0x66]);
    }

    #[test]
    fn per_key_colors() {
        let all = keys::board(Board::Full);
        let a = merge_colors(&all, None, &json!({"18": "#010203"})).unwrap();
        assert_eq!((a.len(), a[&18], a[&17]), (all.len(), [1, 2, 3], [0; 3]));
        let b = merge_colors(&all, Some(&a), &json!({"17": "#040506"})).unwrap();
        assert_eq!((b[&18], b[&17]), ([1, 2, 3], [4, 5, 6]));
        for v in [json!(null), json!({"0": "#010203"}), json!({"300": "#010203"}), json!({"18": "red"})] {
            assert!(merge_colors(&all, None, &v).is_err(), "{v}");
        }
        let cells: Vec<_> = all.iter().flat_map(|k| keys::cells(k.id)).collect();
        for (i, c) in cells.iter().enumerate() {
            assert!(c.0 < 6 && c.1 < COLS && !cells[..i].contains(c), "{c:?}");
        }
        assert!(all.iter().all(|k| !keys::cells(k.id).is_empty()));
    }

    #[test]
    fn key_travel() {
        assert_eq!((mm(0xb328), mm(0xacc2), mm(0x2cca), mm(0x0148)), (2.8, 2.7, 0.7, 0.02));
        for r in [0xb328, 0xacc2, 0x2cca, 0x0148] {
            assert_eq!(raw(mm(r)), r);
        }
        let now = BTreeMap::from([(18, Travel { act: raw(2.8), rel: raw(2.7), rt: false, down: raw(0.7), up: raw(0.7) })]);
        let m = |v: Value| merge(&now, v.as_object().unwrap(), 4.0);
        assert!(m(json!({"18": {"act": 2.8}})).unwrap().is_empty());
        assert_eq!(m(json!({"18": {"act": 1.0, "rel": 0.9}})).unwrap()[&18].act, 16380);
        let odd = BTreeMap::from([(18, Travel { act: raw(2.0), rel: raw(1.0), rt: false, down: 0, up: 0 })]);
        let whole = json!({"18": {"act": 1.5, "rel": 1.0, "down": 0.0, "up": 0.0, "rt": false}});
        assert_eq!(merge(&odd, whole.as_object().unwrap(), 4.0).unwrap()[&18].act, raw(1.5), "a value out of range that does not change");
        for v in [json!({"18": {"act": 1.0}}), json!({"18": {"act": 4.1}}), json!({"99": {}}), json!({"x": {}}), json!({"18": 1}), json!({"18": {"z": 1}})] {
            assert!(m(v.clone()).is_err(), "{v}");
        }
    }

    /// A keyboard that keeps what it is told: single values by command and profile, the keys one by one, and the macros.
    #[derive(Default)]
    struct Memory {
        values: BTreeMap<(u8, u8, u8), Vec<u8>>,
        keys: BTreeMap<(u8, u8, u8, u8), Vec<u8>>,
        macros: BTreeMap<u8, Vec<u8>>,
        reply: Vec<u8>,
    }
    struct Keeper(std::cell::RefCell<Memory>);
    impl Port for Keeper {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
        fn feature(&self, b: &[u8]) -> Result<()> {
            let m = &mut *self.0.borrow_mut();
            let mut r = b[1..].to_vec();
            r[0] = 2;
            let (size, class, id) = (r[5] as usize, r[6], r[7]);
            let args = r[8..8 + size].to_vec();
            let data = &mut r[8..88];
            let (set, get) = (id & 0x80 == 0, id & 0x7f);
            match (class, get) {
                (2, 0x1e | 0x19 | 0x1a) => {
                    let (head, step, own) = match get { 0x1e => (1, 9, 2), 0x19 => (2, 5, 1), _ => (2, 6, 1) };
                    for at in (head..size).step_by(step) {
                        let place = (get, args[head - 1], args[at], if own == 2 { args[at + 1] } else { 0 });
                        if set {
                            m.keys.insert(place, args[at + own..at + step].to_vec());
                        } else {
                            let new = match get { 0x1e => vec![2, 2, 0, args[at], 0, 0, 0], 0x19 => vec![0x20, 0, 0x30, 0], _ => vec![0, 9, 0, 9, 0] };
                            data[at + own..at + step].copy_from_slice(m.keys.get(&place).unwrap_or(&new));
                        }
                    }
                }
                (6, 1) => {
                    data[..2].copy_from_slice(&(m.macros.len() as u16).to_be_bytes());
                    m.macros.keys().enumerate().for_each(|(i, id)| data[2 + 2 * i..][..2].copy_from_slice(&keymap::macro_id(*id)));
                }
                (6, 6) => {
                    data[..2].copy_from_slice(&(m.macros.len() as u16).to_be_bytes());
                    data[4..12].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
                }
                (6, 3) => drop(m.macros.remove(&args[1])),
                (6, 8) if set => drop(m.macros.insert(args[1], vec![0; be32(&args[2..]) as usize])),
                (6, 8) => data[2..6].copy_from_slice(&(m.macros[&args[1]].len() as u32).to_be_bytes()),
                (6, 9) => {
                    let (at, n) = (be32(&args[2..]) as usize, args[6] as usize);
                    let body = &mut m.macros.get_mut(&args[1]).unwrap()[at..at + n];
                    if set { body.copy_from_slice(&args[7..7 + n]) } else { data[7..7 + n].copy_from_slice(body) }
                }
                // The colors by key are not told.
                (0x0f, 3) => {}
                _ => {
                    let place = (class, get, if size > 1 { args[0] } else { 0 });
                    if set { m.values.insert(place, args); } else { m.values.get(&place).into_iter().for_each(|v| data[..v.len()].copy_from_slice(v)) }
                }
            }
            r[88] = r[2..88].iter().fold(0, |a, b| a ^ b);
            m.reply = r;
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            b[1..].copy_from_slice(&self.0.borrow().reply);
            Ok(91)
        }
    }

    #[test]
    fn what_is_offered_and_only_that() {
        // The whole one with two dials, and the one without any, with another board.
        for i in [2, 6] {
            crate::fuzz::contract(fake(i, Keeper(Memory::default().into())).as_mut(), &[]);
        }
    }
}
