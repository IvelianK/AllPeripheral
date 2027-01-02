// SPDX-FileCopyrightText: 2019 Jason Williams and QMK contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! QMK and VIA keyboards. Protocol per QMK's quantum/via.h (GPL-2.0-or-later).
//!
//! The save-lights command is never sent: lights stay in RAM and do not wear the EEPROM. Keys, however, are always saved by the firmware.

use crate::{device::*, keychron, madlions, macros::Macro, store, via_keymap, via_known, via_layout::{self, Layout}, via_macros, via_menus, vial::{self, Vial}};
use hidapi::{BusType, DeviceInfo, HidApi, HidDevice};
use serde_json::{Map, Value, json};
use std::{collections::{BTreeMap, HashMap}, path::PathBuf};

pub const LEN: usize = 32;
const SET_KEY: u8 = 5;
pub const SET: u8 = 7;
pub const GET: u8 = 8;
const LAYER_COUNT: u8 = 0x11;
const GET_KEYS: u8 = 0x12;
const GET_ENCODER: u8 = 0x14;
const SET_ENCODER: u8 = 0x15;
pub const UNHANDLED: u8 = 0xff;
/// Keymap or macro bytes that fit in one reply.
pub const CHUNK: usize = 28;

/// What a page of assignments changes. The UI shows layers two at a time.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Grid {
    Keys,
    Knobs,
    TapDance,
    Combos,
}
const LAYERS: [[&str; 2]; 4] = [["Layer 0", "Layer 1"], ["Layer 2", "Layer 3"], ["Layer 4", "Layer 5"], ["Layer 6", "Layer 7"]];
/// Setting, first of its two layers and their names.
const GRIDS: &[(&str, Grid, u8, [&str; 2])] = &[
    ("keymap", Grid::Keys, 0, LAYERS[0]),
    ("keymap_2", Grid::Keys, 2, LAYERS[1]),
    ("keymap_3", Grid::Keys, 4, LAYERS[2]),
    ("keymap_4", Grid::Keys, 6, LAYERS[3]),
    ("knobs", Grid::Knobs, 0, LAYERS[0]),
    ("knobs_2", Grid::Knobs, 2, LAYERS[1]),
    ("knobs_3", Grid::Knobs, 4, LAYERS[2]),
    ("knobs_4", Grid::Knobs, 6, LAYERS[3]),
    ("tap_dance", Grid::TapDance, 0, ["Tap", "Hold"]),
    ("tap_dance_2", Grid::TapDance, 2, ["Double tap", "Tap, then hold"]),
    ("combos", Grid::Combos, 0, ["Key 1", "Key 2"]),
    ("combos_2", Grid::Combos, 2, ["Key 3", "Key 4"]),
    ("combos_3", Grid::Combos, 4, ["Result", ""]),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Unit {
    Percent,
    Raw,
}

struct Field {
    id: &'static str,
    group: &'static str,
    label: &'static str,
    help: &'static str,
    /// Channel and value since protocol 12.
    new: (u8, u8),
    /// Value in earlier protocols; 0 if it did not exist.
    old: u8,
    /// Byte within the value: hue and saturation travel together.
    at: usize,
    unit: Unit,
}

const EFFECT: &str = "Firmware effect number. 0 turns it off.";
#[allow(clippy::too_many_arguments)]
const fn f(id: &'static str, group: &'static str, label: &'static str, help: &'static str, new: (u8, u8), old: u8, at: usize, unit: Unit) -> Field {
    Field { id, group, label, help, new, old, at, unit }
}
const FIELDS: &[Field] = &[
    f("matrix_effect", "Key lights", "Effect", EFFECT, (3, 2), 0, 0, Unit::Raw),
    f("matrix_brightness", "Key lights", "Brightness", "", (3, 1), 0, 0, Unit::Percent),
    f("matrix_speed", "Key lights", "Speed", "", (3, 3), 0, 0, Unit::Percent),
    f("matrix_hue", "Key lights", "Hue", "", (3, 4), 0, 0, Unit::Raw),
    f("matrix_saturation", "Key lights", "Saturation", "", (3, 4), 0, 1, Unit::Percent),
    f("glow_effect", "Underglow", "Effect", EFFECT, (2, 2), 0x81, 0, Unit::Raw),
    f("glow_brightness", "Underglow", "Brightness", "", (2, 1), 0x80, 0, Unit::Percent),
    f("glow_speed", "Underglow", "Speed", "", (2, 3), 0x82, 0, Unit::Raw),
    f("glow_hue", "Underglow", "Hue", "", (2, 4), 0x83, 0, Unit::Raw),
    f("glow_saturation", "Underglow", "Saturation", "", (2, 4), 0x83, 1, Unit::Percent),
    f("led_effect", "Single-color lights", "Effect", EFFECT, (5, 2), 0, 0, Unit::Raw),
    f("led_brightness", "Single-color lights", "Brightness", "", (5, 1), 0, 0, Unit::Percent),
    f("led_speed", "Single-color lights", "Speed", "", (5, 3), 0, 0, Unit::Percent),
    f("back_effect", "Backlight", "Effect", EFFECT, (1, 2), 0x0a, 0, Unit::Raw),
    f("back_brightness", "Backlight", "Brightness", "", (1, 1), 0x09, 0, Unit::Percent),
];

pub fn link(d: &DeviceInfo) -> Option<Link> {
    ((d.usage_page(), d.usage()) == (0xff60, 0x61) && !crate::keyboards::dareu::known(d)).then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let hid = crate::device::open(api, d).map_err(|e| Error::Io(e.to_string()))?;
    // Over Bluetooth its owner may have named it, and the name goes into the device report.
    let name = d.product_string().filter(|_| matches!(d.bus_type(), BusType::Usb)).map(str::trim).filter(|n| !n.is_empty()).unwrap_or("QMK keyboard").to_string();
    let mut k = Via::new(Hid(hid), (d.vendor_id(), d.product_id()), name);
    k.folder = store::dir().map(|d| d.join("via")).unwrap_or_default();
    let r = k.ask(&[1])?;
    k.version = u16::from_be_bytes([r[1], r[2]]);
    // Versions before 7 use other commands.
    if !(7..=0x0fff).contains(&k.version) {
        return Ok(vec![]);
    }
    if d.serial_number().is_some_and(|s| s.contains(vial::SERIAL)) {
        k.open_vial()?;
    } else if let Some((name, layout)) = madlions::board(k.ids.0, k.ids.1).filter(|_| madlions::supported(k.version)) {
        (k.name, k.layout, k.builtin) = (name.into(), Some(layout), true);
    }
    k.published();
    Ok(vec![Box::new(k)])
}

pub trait Io {
    fn write(&self, b: &[u8]) -> Result<()>;
    /// `None` if nothing arrives in those milliseconds.
    fn read(&self, ms: i32) -> Result<Option<[u8; LEN]>>;
}

/// Plain VIA, Keychron and Madlions, with the old and new protocols, and with and without Vial.
#[cfg(test)]
pub fn count() -> usize {
    12
}

#[cfg(test)]
pub fn fake(i: usize, io: impl Io + 'static) -> Box<dyn Driver> {
    let mut k = Via::new(io, [(1, 2), (0x3434, 1), (0x373b, 0x1058)][i % 3], String::new());
    k.version = [9, 12][i / 3 % 2];
    if i >= 6 {
        let _ = k.open_vial();
        k.vial = Some(Vial::full());
    }
    k.layout = madlions::board(0x373b, 0x1058).map(|b| b.1);
    Box::new(k)
}

/// One whose definition was imported.
#[cfg(test)]
pub fn fake_with(io: impl Io + 'static, layout: Layout) -> Box<dyn Driver> {
    let mut k = Via::new(io, (0x3434, 0x0a1b), String::new());
    (k.version, k.layout) = (12, Some(layout));
    Box::new(k)
}

struct Hid(HidDevice);
impl Io for Hid {
    fn write(&self, b: &[u8]) -> Result<()> {
        self.0.write(b).map(|_| ()).map_err(|e| Error::Io(e.to_string()))
    }
    fn read(&self, ms: i32) -> Result<Option<[u8; LEN]>> {
        let mut b = [0; LEN];
        let n = self.0.read_timeout(&mut b, ms).map_err(|e| Error::Io(e.to_string()))?;
        Ok((n == LEN).then_some(b))
    }
}

pub struct Via<I> {
    pub io: I,
    id: String,
    name: String,
    pub version: u16,
    /// The firmware scales brightness to its maximum, so reading it back may differ slightly.
    pub sent: HashMap<&'static str, u8>,
    pub ids: (u16, u16),
    /// Where the keyboard definitions live.
    folder: PathBuf,
    pub layout: Option<Layout>,
    /// The layout does not come from an imported definition.
    pub builtin: bool,
    pub vial: Option<Vial>,
    /// Macros already read. Only the application stores the name.
    pub macros: BTreeMap<u8, Macro>,
    /// The macro buffer as last read.
    pub macro_raw: Option<Vec<u8>>,
    /// Keys of the pairs last written, since a firmware forgets those that are off.
    pub pairs: HashMap<&'static str, [u8; 2]>,
    /// Color last written to each light: the firmware rounds them.
    pub colors: HashMap<u8, [u8; 3]>,
    /// The same on Madlions keyboards, with what they return for it.
    pub mad_color: Option<([u8; 3], [u8; 3])>,
}

impl<I: Io> Via<I> {
    pub fn new(io: I, ids: (u16, u16), name: String) -> Self {
        Via { io, id: via_layout::name(ids.0, ids.1), name, version: 0, sent: HashMap::new(), ids, folder: PathBuf::new(), layout: None, builtin: false, vial: None, macros: BTreeMap::new(), macro_raw: None, pairs: HashMap::new(), colors: HashMap::new(), mad_color: None }
    }

    /// Without a definition of its own, the one published for it. One that the user imports goes before.
    fn published(&mut self) {
        if self.layout.is_none()
            && let Some((name, layout)) = via_known::find(self.ids.0, self.ids.1, self.version)
        {
            (self.name, self.layout) = (name, Some(layout));
        }
    }

    pub fn ask(&self, req: &[u8]) -> Result<[u8; LEN]> {
        // The value follows the address, which is echoed back.
        let head = match req[0] {
            GET | SET => self.head(),
            SET_KEY | GET_KEYS | via_macros::GET | via_macros::SET | GET_ENCODER | SET_ENCODER => 4,
            _ => 1,
        };
        self.exchange(req, head)
    }

    fn send(&self, req: &[u8]) -> Result<[u8; LEN + 1]> {
        let mut out = [0; LEN + 1];
        out[1..=req.len()].copy_from_slice(req);
        self.io.write(&out)?;
        Ok(out)
    }

    /// The first `head` bytes of the answer repeat the request.
    pub fn exchange(&self, req: &[u8], head: usize) -> Result<[u8; LEN]> {
        let out = self.send(req)?;
        // Discard anything not answering this request, such as a reply to another program.
        for _ in 0..8 {
            let Some(r) = self.io.read(300)? else { return Err(Error::Offline) };
            if (r[0] == req[0] || r[0] == UNHANDLED) && r[1..head] == out[2..=head] {
                return Ok(r);
            }
        }
        Err(Error::Offline)
    }

    /// For commands whose answer repeats nothing of the request: whatever was waiting to be read is discarded first.
    pub fn blind(&self, req: &[u8]) -> Result<[u8; LEN]> {
        for _ in 0..64 {
            if self.io.read(0)?.is_none() {
                break;
            }
        }
        self.send(req)?;
        self.io.read(500)?.ok_or(Error::Offline)
    }

    /// Protocol version whose keycodes the firmware uses.
    pub fn codes(&self) -> u16 {
        match &self.vial {
            Some(v) if v.protocol >= 6 => via_keymap::NEW,
            Some(_) => 9,
            None if madlions::board(self.ids.0, self.ids.1).is_some() => via_keymap::NEW,
            None => self.version,
        }
    }

    /// Header bytes before the value.
    fn head(&self) -> usize {
        if self.version >= 12 { 3 } else { 2 }
    }

    fn address(&self, f: &Field) -> Option<Vec<u8>> {
        if self.version >= 12 { Some(vec![f.new.0, f.new.1]) } else { (f.old != 0).then(|| vec![f.old]) }
    }

    /// First two bytes of the value, or `None` if the firmware lacks it.
    fn get(&self, f: &Field) -> Result<Option<[u8; 2]>> {
        let Some(a) = self.address(f) else { return Ok(None) };
        let r = self.ask(&[&[GET][..], &a].concat())?;
        let h = self.head();
        Ok((r[0] != UNHANDLED).then(|| [r[h], r[h + 1]]))
    }

    /// A single number, or 0 if the firmware does not know the command.
    pub fn count(&self, order: u8) -> Result<u8> {
        let r = self.ask(&[order])?;
        Ok(if r[0] == UNHANDLED { 0 } else { r[1] })
    }

    /// A layer's keys, by rows. `None` if the firmware will not read them.
    pub fn layer(&self, l: &Layout, layer: u8) -> Result<Option<Vec<u16>>> {
        let size = l.rows as usize * l.cols as usize * 2;
        let start = layer as usize * size;
        let mut out = vec![];
        for at in (start..start + size).step_by(CHUNK) {
            let n = CHUNK.min(start + size - at);
            let [hi, lo] = (at as u16).to_be_bytes();
            let r = self.ask(&[GET_KEYS, hi, lo, n as u8])?;
            if r[0] == UNHANDLED {
                return Ok(None);
            }
            out.extend(r[4..4 + n].as_chunks().0.iter().map(|b| u16::from_be_bytes(*b)));
        }
        Ok(Some(out))
    }

    fn keymaps(&self, l: &Layout, out: &mut Vec<Setting>) -> Result<()> {
        let layers = self.count(LAYER_COUNT)?;
        if layers == 0 {
            return Ok(());
        }
        let macros = self.count(via_macros::COUNT)?;
        let [taps, combos] = self.vial.as_ref().map_or([0; 2], |v| v.entries);
        let actions = via_keymap::actions(self.codes(), layers, macros, taps);
        let page = |out: &mut Vec<Setting>, grid: Grid, label: &str, keys: &[Key], codes: &[Vec<u16>], help| {
            for (id, _, first, names) in GRIDS.iter().filter(|g| g.1 == grid) {
                let shown = codes.len().saturating_sub(*first as usize).min(2);
                if shown == 0 || keys.is_empty() {
                    continue;
                }
                let value: Map<String, Value> = keys.iter().enumerate().map(|(i, k)| (k.id.to_string(), ["n", "f"].iter().zip(&codes[*first as usize..]).map(|(f, c)| (f.to_string(), json!(via_keymap::text(c[i])))).collect::<Map<_, _>>().into())).collect();
                let kind = Kind::KeyMap { keys: keys.to_vec(), actions: actions.clone(), layers: names[..shown].to_vec(), combo: via_keymap::COMBO };
                out.push(Setting { id, group: "Keys", label: label.into(), kind, value: value.into(), help });
            }
        };

        let mut codes = vec![];
        for layer in 0..layers.min(8) {
            let Some(all) = self.layer(l, layer)? else { return Ok(()) };
            // `id` counts from 1.
            codes.push(l.keys.iter().map(|p| all[l.id(p) as usize - 1]).collect::<Vec<_>>());
        }
        let keys: Vec<Key> = l.keys.iter().zip(&codes[0]).map(|(p, c)| l.key(p, l.label(p, *c))).collect();
        page(out, Grid::Keys, "Key assignments", &keys, &codes, "Saved on the keyboard. Each key is named after what it does on layer 0.");

        let mut turns = vec![];
        'layers: for layer in 0..layers.min(8) {
            let mut row = vec![];
            for knob in &l.encoders {
                let Some(pair) = self.knob(layer, *knob)? else { break 'layers };
                row.extend(pair);
            }
            turns.push(row);
        }
        let keys: Vec<Key> = (0..).zip(&l.encoders).flat_map(|(row, n)| [(0, format!("Knob {}, left", n + 1)), (1, format!("Knob {}, right", n + 1))].map(|(d, label)| Key { x: row as f32 * 1.5, ..Key::control(n * 2 + d + 1, intern(&label), Form::Dial) })).collect();
        page(out, Grid::Knobs, "Knobs", &keys, &turns, "What each knob does when turned. Saved on the keyboard.");

        for (grid, count, label, help) in [(Grid::TapDance, taps, "Tap dance", "Several functions on one key, depending on how it is tapped. Assign the tap dance to a key to use it."), (Grid::Combos, combos, "Combos", "Pressing these keys at the same time does what the result says.")] {
            let mut codes = vec![vec![]; if grid == Grid::Combos { 5 } else { 4 }];
            for n in 0..count {
                for (c, code) in codes.iter_mut().zip(self.entry(grid == Grid::Combos, n)?) {
                    c.push(code);
                }
            }
            let keys: Vec<Key> = (0..count).map(|n| Key::new(n + 1, intern(&(n + 1).to_string()), n / 8, (n % 8) as f32 * 2.0, 2.0)).collect();
            page(out, grid, label, &keys, &codes, help);
        }
        Ok(())
    }

    /// What a knob does when turned left and right. `None` if the firmware cannot change it.
    fn knob(&self, layer: u8, n: u8) -> Result<Option<[u16; 2]>> {
        if self.vial.is_some() {
            let r = self.blind(&[vial::PREFIX, vial::GET_ENCODER, layer, n])?;
            return Ok((r[0] != UNHANDLED).then(|| [[r[0], r[1]], [r[2], r[3]]].map(u16::from_be_bytes)));
        }
        let mut out = [0; 2];
        for (side, code) in (0..).zip(&mut out) {
            let r = self.ask(&[GET_ENCODER, layer, n, side])?;
            if r[0] == UNHANDLED {
                return Ok(None);
            }
            *code = u16::from_be_bytes([r[4], r[5]]);
        }
        Ok(Some(out))
    }

    fn write_grid(&mut self, (id, grid, first, _): (&str, Grid, u8, [&str; 2]), v: &Value) -> Result<()> {
        let now = self.read()?;
        let Some(old) = now.iter().find(|s| s.id == id).and_then(|s| s.value.as_object()) else { return invalid("this keyboard does not have that setting") };
        let Some(changes) = v.as_object() else { return invalid("expected an object") };
        let mut orders = vec![];
        for (key, fields) in changes {
            let (Some(old), Ok(n)) = (old.get(key), key.parse::<u8>()) else { return invalid("unknown key") };
            let Some(fields) = fields.as_object() else { return invalid("expected one object per key") };
            for (field, v) in fields {
                let Some(before) = old.get(field) else { return invalid("unknown layer") };
                let code = via_keymap::parse(v)?;
                if v != before {
                    orders.push((n - 1, first + (field == "f") as u8, code));
                }
            }
        }
        for (n, at, code) in orders {
            let [hi, lo] = code.to_be_bytes();
            let r = match grid {
                Grid::Keys => {
                    let cols = self.layout.as_ref().map_or(1, |l| l.cols);
                    self.ask(&[SET_KEY, at, n / cols, n % cols, hi, lo])?
                }
                Grid::Knobs if self.vial.is_some() => self.blind(&[vial::PREFIX, vial::SET_ENCODER, at, n / 2, n % 2, hi, lo])?,
                Grid::Knobs => self.ask(&[SET_ENCODER, at, n / 2, n % 2, hi, lo])?,
                Grid::TapDance | Grid::Combos => {
                    let combo = grid == Grid::Combos;
                    let mut e = self.sure_entry(combo, n)?;
                    e[at as usize] = code;
                    self.set_entry(combo, n, &e)?;
                    continue;
                }
            };
            if r[0] == UNHANDLED {
                return Err(Error::Rejected("unsupported command".into()));
            }
        }
        Ok(())
    }
}

impl<I: Io> Driver for Via<I> {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }
    fn reloads(&self, id: &str) -> bool {
        id == keychron::PROFILE
    }
    fn per_profile(&self, id: &str) -> bool {
        keychron::per_profile(id)
    }
    fn stored(&self, id: &str) -> bool {
        GRIDS.iter().any(|g| g.0 == id) || id == "macros" || vial::stored(id) || keychron::stored(id)
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = vec![];
        let madlions = self.builtin && self.vial.is_none();
        // Madlions uses those numbers for something else.
        for f in FIELDS.iter().filter(|_| !madlions) {
            let Some(v) = self.get(f)? else { continue };
            let raw = match self.sent.get(f.id) {
                Some(s) if s.abs_diff(v[f.at]) <= 4 && f.unit == Unit::Percent => *s,
                _ => v[f.at],
            };
            let (max, unit, value) = match f.unit {
                Unit::Percent => (100.0, "%", (raw as f64 / 2.55).round()),
                Unit::Raw => (255.0, "", raw as f64),
            };
            if f.help == EFFECT
                && let Some(options) = self.layout.as_ref().and_then(|l| via_menus::effects(&l.menus, &[f.new.0, f.new.1], raw))
            {
                out.push(Setting { id: f.id, group: f.group, label: f.label.into(), kind: Kind::Choice { options }, value: json!(raw), help: "" });
                continue;
            }
            out.push(Setting { id: f.id, group: f.group, label: f.label.into(), kind: Kind::Range { min: 0.0, max, step: 1.0, unit }, value: json!(value), help: f.help });
        }
        let mut state = json!("Loaded");
        match via_layout::load(&self.folder, self.ids.0, self.ids.1) {
            _ if self.builtin => {}
            Some(Ok(l)) => self.layout = Some(l),
            Some(Err(e)) => (self.layout, state) = (None, json!(e)),
            None if self.layout.is_none() => state = json!("Missing"),
            None => {}
        }
        if let Some(l) = &self.layout {
            self.keymaps(l, &mut out)?;
        }
        if let Some(l) = self.layout.as_ref().filter(|_| madlions) {
            self.read_madlions(l, &mut out)?;
        }
        self.read_macros(&mut out)?;
        self.read_menus(&mut out)?;
        self.read_vial(&mut out)?;
        if self.ids.0 == keychron::VID {
            self.read_keychron(&mut out)?;
            // It chooses what several of the others show.
            if let Some(i) = out.iter().position(|s| s.id == keychron::PROFILE) {
                out[..=i].rotate_right(1);
            }
        }
        if !self.builtin {
            out.push(Setting { id: "definition", group: "Information", label: "Keyboard definition".into(), kind: Kind::Info, value: state, help: "Remapping keys requires this keyboard's VIA JSON. It is published by its maker or the VIA project." });
        }
        out.push(Setting { id: "protocol", group: "Information", label: "VIA protocol".into(), kind: Kind::Info, value: json!(self.version.to_string()), help: "" });
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some(g) = GRIDS.iter().find(|g| g.0 == id) {
            return self.write_grid(*g, v);
        }
        if id == "macros" {
            return self.write_macros(v);
        }
        if vial::owns(id) {
            return self.write_vial(id, v);
        }
        if let Some(r) = self.write_madlions(id, v) {
            return r;
        }
        if self.ids.0 == keychron::VID && keychron::owns(id) {
            return self.write_keychron(id, v);
        }
        if let Some(r) = self.write_menu(id, v) {
            return r;
        }
        let Some(f) = FIELDS.iter().find(|f| f.id == id) else { return invalid("unknown setting") };
        let raw = match f.unit {
            Unit::Percent => (number(v, 0.0, 100.0)? * 2.55).round(),
            Unit::Raw => number(v, 0.0, 255.0)?.round(),
        } as u8;
        let (Some(a), Some(mut now)) = (self.address(f), self.get(f)?) else { return invalid("this keyboard does not have that setting") };
        now[f.at] = raw;
        // Only color takes two bytes.
        let len = if f.new.1 == 4 { 2 } else { 1 };
        if self.ask(&[&[SET][..], &a, &now[..len]].concat())?[0] == UNHANDLED {
            return Err(Error::Rejected("unsupported command".into()));
        }
        self.sent.insert(f.id, raw);
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Fake firmware with a single channel and a maximum brightness of 120.
    pub(crate) struct Fake {
        version: u16,
        /// Rows and columns of each layer.
        size: (usize, usize),
        mem: RefCell<HashMap<(u8, u8), [u8; 2]>>,
        keys: RefCell<Vec<u16>>,
        writes: RefCell<Vec<[u8; 6]>>,
        buffer: RefCell<Vec<u8>>,
        macro_writes: RefCell<Vec<(usize, usize)>>,
        inbox: RefCell<Vec<[u8; LEN]>>,
    }
    impl Io for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            assert_eq!((b.len(), b[0]), (LEN + 1, 0));
            let mut r: [u8; LEN] = b[1..].try_into().unwrap();
            let new = self.version >= 12;
            let (addr, h) = if new { ((r[1], r[2]), 3) } else { ((0, r[1]), 2) };
            let mut mem = self.mem.borrow_mut();
            let mut keys = self.keys.borrow_mut();
            let mut buffer = self.buffer.borrow_mut();
            match (r[0], mem.get_mut(&addr)) {
                (LAYER_COUNT, _) if !keys.is_empty() => r[1] = (keys.len() / self.size.0 / self.size.1) as u8,
                (via_macros::COUNT, _) if !buffer.is_empty() => r[1] = 16,
                (0x0d, _) if !buffer.is_empty() => r[1..3].copy_from_slice(&(buffer.len() as u16).to_be_bytes()),
                (via_macros::GET | via_macros::SET, _) if !buffer.is_empty() => {
                    let (at, n) = (u16::from_be_bytes([r[1], r[2]]) as usize, r[3] as usize);
                    assert!(n <= CHUNK && at + n <= buffer.len(), "outside the buffer");
                    if r[0] == via_macros::GET {
                        r[4..4 + n].copy_from_slice(&buffer[at..at + n]);
                    } else {
                        buffer[at..at + n].copy_from_slice(&r[4..4 + n]);
                        self.macro_writes.borrow_mut().push((at, n));
                    }
                }
                (GET_KEYS, _) if !keys.is_empty() => {
                    let (at, n) = (u16::from_be_bytes([r[1], r[2]]) as usize, r[3] as usize);
                    assert!(n <= CHUNK && at + n <= keys.len() * 2, "read outside the map");
                    let bytes: Vec<u8> = keys.iter().flat_map(|k| k.to_be_bytes()).collect();
                    r[4..4 + n].copy_from_slice(&bytes[at..at + n]);
                }
                (SET_KEY, _) if !keys.is_empty() => {
                    self.writes.borrow_mut().push(r[..6].try_into().unwrap());
                    keys[(r[1] as usize * self.size.0 + r[2] as usize) * self.size.1 + r[3] as usize] = u16::from_be_bytes([r[4], r[5]]);
                }
                (GET, Some(v)) => r[h..h + 2].copy_from_slice(v),
                (SET, Some(v)) => {
                    v.copy_from_slice(&r[h..h + 2]);
                    if addr == (3, 1) {
                        v[0] = ((v[0] as u16 * 120 / 256) * 255 / 120) as u8;
                    }
                }
                _ => r[0] = UNHANDLED,
            }
            // A reply to another program arrives first.
            // A reply to the same command but another address does not count either.
            let mut other = [0xee; LEN];
            other[0] = if matches!(r[0], GET_KEYS | SET_KEY | via_macros::GET | via_macros::SET) { r[0] } else { 4 };
            self.inbox.borrow_mut().extend([r, other]);
            Ok(())
        }
        fn read(&self, _ms: i32) -> Result<Option<[u8; LEN]>> {
            Ok(self.inbox.borrow_mut().pop())
        }
    }

    fn keyboard(version: u16, mem: &[((u8, u8), [u8; 2])]) -> Via<Fake> {
        let io = Fake { version, size: (2, 10), mem: RefCell::new(mem.iter().copied().collect()), keys: Default::default(), writes: Default::default(), buffer: Default::default(), macro_writes: Default::default(), inbox: Default::default() };
        let mut k = Via::new(io, (1, 2), "x".into());
        k.version = version;
        k
    }

    fn value(k: &mut Via<Fake>, id: &str) -> Option<Value> {
        k.read().unwrap().into_iter().find(|s| s.id == id).map(|s| s.value)
    }

    #[test]
    fn new_protocol() {
        let mut k = keyboard(12, &[((3, 1), [255, 0]), ((3, 2), [1, 0]), ((3, 3), [128, 0]), ((3, 4), [10, 255])]);
        assert_eq!(k.read().unwrap().len(), 7);
        for p in 0..=100 {
            k.write("matrix_brightness", &json!(p)).unwrap();
            assert_eq!(value(&mut k, "matrix_brightness"), Some(json!(p as f64)));
        }
        k.write("matrix_saturation", &json!(0)).unwrap();
        assert_eq!(k.io.mem.borrow()[&(3, 4)], [10, 0]);
        for (id, v) in [("matrix_hue", json!(256)), ("matrix_hue", json!(null)), ("glow_effect", json!(1)), ("x", json!(1))] {
            assert!(matches!(k.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
    }

    #[test]
    fn old_protocol() {
        let mut k = keyboard(9, &[((0, 0x80), [255, 0]), ((0, 0x83), [1, 2])]);
        k.write("glow_hue", &json!(9)).unwrap();
        assert_eq!(k.io.mem.borrow()[&(0, 0x83)], [9, 2]);
        assert_eq!(value(&mut k, "matrix_effect"), None);
    }

    /// Three 2 x 10 layers with three drawn keys.
    fn with_keys() -> Via<Fake> {
        let mut k = keyboard(12, &[]);
        let mut keys = vec![1; 60];
        (keys[0], keys[1], keys[19], keys[39]) = (4, 0x5221, 0x0104, 0x7c00);
        k.io.keys = RefCell::new(keys);
        k.layout = Some(via_layout::parse(&json!({"matrix": {"rows": 2, "cols": 10}, "layouts": {"keymap": [["0,0", "0,1"], [{"w": 2}, "1,9"]]}})).unwrap());
        k
    }

    #[test]
    fn key_remap() {
        let mut k = with_keys();
        let all = k.read().unwrap();
        let maps: Vec<_> = all.iter().filter_map(|s| if let Kind::KeyMap { keys, layers, .. } = &s.kind { Some((s.id, keys.iter().map(|k| (k.id, k.label, k.row)).collect::<Vec<_>>(), layers.clone())) } else { None }).collect();
        let keys = vec![(1, "A", 0.0), (2, "Fn", 0.0), (20, "·", 1.0)];
        assert_eq!(maps, [("keymap", keys.clone(), vec!["Layer 0", "Layer 1"]), ("keymap_2", keys, vec!["Layer 2"])]);
        assert_eq!(value(&mut k, "keymap"), Some(json!({"1": {"n": "00000004", "f": "00010001"}, "2": {"n": "00015221", "f": "00010001"}, "20": {"n": "00000104", "f": "00017c00"}})));
        assert_eq!(value(&mut k, "keymap_2").unwrap()["20"], json!({"n": "00010001"}));

        k.write("keymap", &json!({"20": {"n": "00004005", "f": "00017c00"}})).unwrap();
        k.write("keymap_2", &json!({"2": {"n": "000100a8"}})).unwrap();
        assert_eq!(*k.io.writes.borrow(), [[5, 0, 1, 9, 0x14, 5], [5, 2, 0, 1, 0, 0xa8]], "only what changes");
        assert_eq!(value(&mut k, "keymap").unwrap()["20"], json!({"n": "00004005", "f": "00017c00"}));

        for (id, v) in [("keymap", json!({"3": {"n": "00000004"}})), ("keymap", json!({"1": {"x": "00000004"}})), ("keymap", json!({"1": {"n": "00000005"}, "2": {"n": "0"}})), ("keymap", json!({"1": 4})), ("keymap", json!(null)), ("keymap_2", json!({"1": {"f": "00000004"}})), ("keymap_3", json!({}))] {
            assert!(matches!(k.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert_eq!(k.io.writes.borrow().len(), 2);
    }

    #[test]
    fn without_keys() {
        let mut k = with_keys();
        k.io.keys = Default::default();
        assert_eq!(value(&mut k, "keymap"), None);
        let mut k = keyboard(12, &[]);
        assert!(value(&mut k, "definition").unwrap().as_str().unwrap().starts_with("Missing"));
        assert!(k.write("keymap", &json!({})).is_err());
    }

    #[test]
    fn macros() {
        let mut k = with_keys();
        // The third macro uses a keycode this app does not know.
        let mut buffer = b"hi\0\0\x01\x01\xa8\0\x01\x01\x05".to_vec();
        buffer.resize(100, 0);
        *k.io.buffer.borrow_mut() = buffer.clone();
        let all = k.read().unwrap();
        let list = all.iter().find(|s| s.id == "macros").unwrap();
        assert!(matches!(&list.kind, Kind::Macros { max: 16, taken, .. } if *taken == [3]));
        assert_eq!(list.value.as_array().unwrap().iter().map(|m| m["id"].clone()).collect::<Vec<_>>(), [1, 4]);
        assert_eq!(value(&mut k, "macro_memory"), Some(json!("87 bytes")));

        let mut want = list.value.clone();
        want[0]["name"] = json!("Greet");
        k.write("macros", &want).unwrap();
        assert_eq!((&*k.io.buffer.borrow(), k.io.macro_writes.borrow().len()), (&buffer, 0), "a name only lives in the application");
        assert_eq!(value(&mut k, "macros"), Some(want.clone()));

        let second = json!({"id": 2, "name": "Two", "events": [{"t": "down", "key": 4}, {"t": "wait", "ms": 20}, {"t": "up", "key": 4}]});
        want.as_array_mut().unwrap().insert(1, second);
        k.write("macros", &want).unwrap();
        assert!(k.io.buffer.borrow().starts_with(b"hi\0\x01\x02\x04\x01\x0420|\x01\x03\x04\0\x01\x01\xa8\0\x01\x01\x05\0\0"));
        assert_eq!(*k.io.macro_writes.borrow(), [(99, 1), (0, 28), (99, 1)], "marked, only what changes, and unmarked");
        assert_eq!(value(&mut k, "macros"), Some(want.clone()));

        want.as_array_mut().unwrap().remove(0);
        k.write("macros", &want).unwrap();
        assert!(k.io.buffer.borrow().starts_with(b"\0\x01\x02"));

        let long: Vec<_> = (0..60).flat_map(|_| [json!({"t": "down", "key": 4}), json!({"t": "up", "key": 4})]).collect();
        for bad in [json!([{"id": 3, "name": "x", "events": long[..2]}]), json!([{"id": 1, "name": "x", "events": long}]), json!([{"id": 17, "name": "x", "events": long[..2]}]), json!(null)] {
            let before = k.io.buffer.borrow().clone();
            assert!(matches!(k.write("macros", &bad), Err(Error::Invalid(_))), "{bad}");
            assert_eq!(*k.io.buffer.borrow(), before);
        }
    }

    #[test]
    fn definition_menus() {
        let mut k = keyboard(12, &[((2, 2), [1, 0]), ((0, 1), [1, 44]), ((0, 2), [1, 0]), ((0, 4), [7, 8])]);
        k.layout = Some(via_layout::parse(&json!({"matrix": {"rows": 1, "cols": 1}, "layouts": {"keymap": [["0,0"]]}, "menus": ["qmk_rgblight", {"label": "Knob", "content": [
            {"label": "Speed", "type": "range", "options": [0, 1000], "content": ["a", 0, 1]}, {"label": "Wake", "type": "toggle", "content": ["b", 0, 2]}, {"label": "Bar", "type": "color", "content": ["c", 0, 4]}, {"label": "Gone", "type": "toggle", "content": ["d", 0, 9]},
        ]}]})).unwrap());
        assert!(k.read().unwrap().iter().any(|s| s.id == "glow_effect" && matches!(&s.kind, Kind::Choice { options } if options[1].label == "Solid Color")));
        assert_eq!(["menu_0_1", "menu_0_2", "menu_0_4_hue", "menu_0_9"].map(|i| value(&mut k, i)), [Some(json!(300)), Some(json!(true)), Some(json!(7)), None]);
        for (id, v) in [("menu_0_1", json!(1000)), ("menu_0_2", json!(false)), ("menu_0_4_saturation", json!(9))] {
            k.write(id, &v).unwrap();
            assert_eq!(value(&mut k, id), Some(v));
        }
        assert_eq!(k.io.mem.borrow()[&(0, 4)], [7, 9]);
        for (id, v) in [("menu_0_1", json!(1001)), ("menu_0_2", json!(1)), ("menu_0_9", json!(true)), ("menu_2_2", json!(1))] {
            assert!(matches!(k.write(id, &v), Err(Error::Invalid(_))), "{id}");
        }
    }

    /// Its options can be several bytes, and all of them are the value (custom-control.tsx of the-via/app).
    #[test]
    fn switch_of_two_bytes() {
        let mut k = keyboard(12, &[((0, 2), [2, 0])]);
        k.layout = Some(via_layout::parse(&json!({"matrix": {"rows": 1, "cols": 1}, "layouts": {"keymap": [["0,0"]]}, "menus": [{"label": "Light", "type": "toggle", "options": [[255, 255], [2, 0]], "content": ["a", 0, 2]}]})).unwrap());
        for (v, bytes) in [(true, [2, 0]), (false, [255, 255]), (true, [2, 0])] {
            k.write("menu_0_2", &json!(v)).unwrap();
            assert_eq!(k.io.mem.borrow()[&(0, 2)], bytes);
            assert_eq!(value(&mut k, "menu_0_2"), Some(json!(v)));
        }
    }

    /// A 0xCB 1337 as it comes, with lights under the keys, one layer and no macros. `known` is whether its definition is used.
    pub(crate) fn bought(known: bool) -> Via<Fake> {
        let mut k = keyboard(12, &[((1, 1), [255, 0]), ((1, 2), [0, 0]), ((2, 1), [255, 0]), ((2, 2), [1, 0]), ((2, 3), [0, 0]), ((2, 4), [10, 255])]);
        (k.ids, k.id) = ((0xcb00, 0x1337), "cb00-1337".into());
        (k.io.size, k.io.keys) = ((3, 3), RefCell::new((4..13).collect()));
        if known {
            k.published();
        }
        k
    }

    /// The lights it has, and how many keys were written.
    pub(crate) fn state(k: &Via<Fake>) -> (BTreeMap<(u8, u8), [u8; 2]>, usize) {
        (k.io.mem.borrow().clone().into_iter().collect(), k.io.writes.borrow().len())
    }

    #[test]
    fn published_definition() {
        let mut k = bought(true);
        assert_eq!((k.name(), value(&mut k, "definition")), ("0xCB 1337".into(), Some(json!("Loaded"))));
        let all = k.read().unwrap();
        assert!(matches!(&all.iter().find(|s| s.id == "keymap").unwrap().kind, Kind::KeyMap { keys, .. } if keys.len() == 9 && keys[0].label == "A"));
        assert!(all.iter().any(|s| s.id == "glow_effect" && matches!(&s.kind, Kind::Choice { options } if options[1].label == "Solid Color")));
        k.write("keymap", &json!({"9": {"n": "00000005"}})).unwrap();
        assert_eq!(*k.io.writes.borrow(), [[5, 0, 2, 2, 0, 5]]);
        // The one the user imported goes before, and an unusable one is told.
        k.folder = std::env::temp_dir().join(format!("allperipheral-known-{}", std::process::id()));
        let mut own = json!({"vendorId": "0xCB00", "productId": "0x1337", "matrix": {"rows": 3, "cols": 3}, "layouts": {"keymap": [["0,0"]]}});
        via_layout::import(&k.folder, "cb00-1337", &own, true).unwrap();
        assert_eq!(value(&mut k, "keymap").unwrap().as_object().unwrap().len(), 1);
        std::fs::remove_dir_all(&k.folder).unwrap();
        own["matrix"]["cols"] = json!(4);
        assert!(matches!(via_layout::import(&k.folder, "cb00-1337", &own, true), Err(Error::Invalid(_))), "the keys already changed have other numbers");
        // The one that the keyboard gives goes before too.
        let mut k = bought(false);
        (k.layout, k.builtin) = (via_layout::parse(&own).ok(), true);
        k.published();
        assert_eq!((k.name(), k.layout.unwrap().keys.len()), ("x".into(), 1));
    }

    /// What was saved without a definition is still there with it, and takes the same values.
    #[test]
    fn every_published_definition_takes_what_was_saved_without_it() {
        for (ids, definitions) in via_known::all() {
            for version in [9, 12] {
                let Some((name, layout)) = via_known::choose(definitions, version) else { continue };
                let mem: Vec<_> = FIELDS.iter().map(|f| (if version < 12 { (0, f.old) } else { f.new }, [1, 1])).filter(|m| m.0 != (0, 0)).collect();
                let mut k = keyboard(version, &mem);
                let before: Vec<_> = k.read().unwrap().iter().filter(|s| !matches!(s.kind, Kind::Info)).map(|s| s.id).collect();
                (k.ids, k.name, k.layout) = (*ids, name, Some(layout));
                let after = k.read().unwrap();
                assert!(before.iter().all(|id| after.iter().any(|s| s.id == *id)), "{}", k.name);
                let effects: Vec<_> = before.iter().filter(|id| id.ends_with("_effect")).collect();
                assert!(!effects.is_empty());
                for v in [0, 5, 44, 255] {
                    effects.iter().for_each(|id| k.write(id, &json!(v)).unwrap());
                    for s in k.read().unwrap().iter().filter(|s| effects.contains(&&s.id)) {
                        assert!(crate::service::matches(&json!(v), &s.value), "{} {}: {v} {}", k.name, s.id, s.value);
                    }
                }
            }
        }
    }

    #[test]
    fn what_is_offered_and_only_that() {
        let mut k = with_keys();
        *k.io.buffer.borrow_mut() = vec![0; 100];
        crate::fuzz::contract(&mut k, &[]);
        crate::fuzz::contract(&mut keyboard(12, &[((3, 1), [255, 0]), ((3, 2), [1, 0]), ((3, 3), [128, 0]), ((3, 4), [10, 255])]), &[]);
    }
}
