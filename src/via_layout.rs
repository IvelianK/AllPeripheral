// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Physical layout of a VIA keyboard, taken from the JSON definition the user provides.
//!
//! The firmware does not provide it. Keys use the Keyboard Layout Editor format, with "row,column" in the first legend and
//! "option,choice" in the fourth. The tenth marks knobs: "e0" in VIA; "e" in Vial, with "knob,direction" in the first.

use serde_json::{Map, Value};
use crate::{device::{self, Error, Form, Key, invalid}, store, via_keymap, via_known, via_menus::{self, Item}};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::Path};

const MAX_FILE: u64 = 2 << 20;

#[derive(Debug, PartialEq, Clone)]
pub struct Place {
    pub row: u8,
    pub col: u8,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Number of the knob that presses it, if the definition says so.
    pub knob: Option<u8>,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Layout {
    pub rows: u8,
    pub cols: u8,
    pub keys: Vec<Place>,
    /// Numbers of the knobs whose turns can be assigned.
    pub encoders: Vec<u8>,
    pub menus: Vec<Item>,
}

impl Layout {
    /// Key number for the UI, from 1. `parse` checks that it fits.
    pub fn id(&self, p: &Place) -> u8 {
        p.row * self.cols + p.col + 1
    }

    pub fn key(&self, p: &Place, label: &'static str) -> Key {
        Key { h: p.h, form: if p.knob.is_some() { Form::Dial } else { Form::Key }, ..Key::new(self.id(p), label, p.y, p.x, p.w) }
    }

    /// Its name, after what it does on the first layer.
    pub fn label(&self, p: &Place, code: u16) -> &'static str {
        p.knob.map_or_else(|| via_keymap::label(code), |n| device::intern(&format!("Knob {}, press", n + 1)))
    }
}

/// Device id, and the name of its imported definition.
pub fn name(vid: u16, pid: u16) -> String {
    format!("{vid:04x}-{pid:04x}")
}

/// Saves that device's definition in the folder, if it is its own and parses. With `changed` settings, keys must keep their
/// numbers, or the original functions would go back to other keys.
pub fn import(folder: &Path, device: &str, v: &Value, changed: bool) -> device::Result<()> {
    let (Some(vid), Some(pid)) = (hex(&v["vendorId"]), hex(&v["productId"])) else { return invalid("not a VIA definition") };
    if name(vid, pid) != device {
        return invalid(&format!("the definition is for another keyboard, {}", name(vid, pid)));
    }
    let new = parse(v).map_err(|e| Error::Invalid(format!("definition: {e}")))?;
    let old = load(folder, vid, pid).map_or_else(|| via_known::columns(vid, pid), |old| old.iter().map(|l| l.cols).collect());
    if changed && old.iter().any(|cols| *cols != new.cols) {
        return invalid("this definition numbers the keys differently: restore the original settings first");
    }
    let save = || {
        fs::create_dir_all(folder)?;
        store::write_atomic(&folder.join(name(vid, pid)).with_extension("json"), &serde_json::to_vec(v)?)
    };
    save().map_err(|e| Error::Io(format!("could not save: {e}")))
}

/// That device's definition in the folder: the imported one, else the first. `None` if there is none.
pub fn load(folder: &Path, vid: u16, pid: u16) -> Option<Result<Layout, String>> {
    let mut files: Vec<_> = fs::read_dir(folder).ok()?.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))).collect();
    files.sort_by_key(|p| (p.file_stem().is_none_or(|s| *s != *name(vid, pid)), p.clone()));
    files.iter().find_map(|p| {
        if fs::metadata(p).ok()?.len() > MAX_FILE {
            return None;
        }
        let data = fs::read(p).ok()?;
        let v: Value = serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data)).ok()?;
        (hex(&v["vendorId"]) == Some(vid) && hex(&v["productId"]) == Some(pid)).then(|| parse(&v))
    })
}

fn hex(v: &Value) -> Option<u16> {
    let s = v.as_str()?;
    u16::from_str_radix(s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s), 16).ok()
}

fn pair(s: &str) -> Option<(u8, u8)> {
    let (a, b) = s.split_once([',', '\u{ff0c}'])?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

pub fn parse(v: &Value) -> Result<Layout, String> {
    let size = |k: &str| v["matrix"][k].as_u64().and_then(|n| u8::try_from(n).ok()).filter(|n| *n > 0);
    let (Some(rows), Some(cols)) = (size("rows"), size("cols")) else { return Err("missing matrix size".into()) };
    if rows as u16 * cols as u16 > 255 {
        return Err("the matrix is too large".into());
    }
    let Some(lines) = v["layouts"]["keymap"].as_array() else { return Err("missing layout".into()) };

    let mut found: BTreeMap<(u8, u8), (bool, Place)> = BTreeMap::new();
    let mut encoders = BTreeSet::new();
    let (mut x, mut y, mut w, mut h, mut angle, mut origin, mut decal) = (0.0, 0.0, 1.0, 1.0, 0.0f64, (0.0, 0.0), false);
    for line in lines.iter().filter_map(Value::as_array) {
        for item in line {
            match item {
                Value::Object(o) => {
                    let n = |k: &str| get(o, k);
                    angle = n("r")?.unwrap_or(angle);
                    if let Some(rx) = n("rx")? {
                        origin.0 = rx;
                    }
                    if let Some(ry) = n("ry")? {
                        origin.1 = ry;
                    }
                    if o.contains_key("rx") || o.contains_key("ry") {
                        (x, y) = origin;
                    }
                    x += n("x")?.unwrap_or(0.0);
                    y += n("y")?.unwrap_or(0.0);
                    w = n("w")?.unwrap_or(w);
                    h = n("h")?.unwrap_or(h);
                    decal = o.get("d").and_then(Value::as_bool).unwrap_or(decal);
                }
                Value::String(s) => {
                    let legends: Vec<&str> = s.split('\n').collect();
                    let turn = legends.get(9).and_then(|l| l.trim().strip_prefix(['e', 'E']));
                    let vial = turn == Some("");
                    let knob: Option<u8> = if vial { pair(legends[0]).map(|(n, _)| n) } else { turn.and_then(|n| n.parse().ok()) };
                    if let Some(n) = knob {
                        // The UI numbers each knob's two directions from 1.
                        if n > 126 {
                            return Err(format!("knob {n} is out of range"));
                        }
                        encoders.insert(n);
                    }
                    if let Some((row, col)) = pair(legends[0]).filter(|_| !decal && !vial) {
                        if row >= rows || col >= cols {
                            return Err(format!("key {row},{col} does not fit in the matrix"));
                        }
                        if [w, h].iter().any(|s| !(*s > 0.0 && *s <= 30.0)) {
                            return Err(format!("key {row},{col} does not have a valid size"));
                        }
                        // The UI does not rotate keys: place the center where it belongs.
                        let (sin, cos) = angle.to_radians().sin_cos();
                        let (dx, dy) = (x + w / 2.0 - origin.0, y + h / 2.0 - origin.1);
                        let place = Place { row, col, x: (origin.0 + dx * cos - dy * sin - w / 2.0) as f32, y: (origin.1 + dx * sin + dy * cos - h / 2.0) as f32, w: w as f32, h: h as f32, knob };
                        // The first variant wins; from the others, only keys it lacks.
                        let main = legends.get(3).and_then(|l| pair(l)).is_none_or(|(_, choice)| choice == 0);
                        let old = found.get(&(row, col));
                        if old.is_none_or(|(m, _)| main && !m) {
                            found.insert((row, col), (main, place));
                        }
                    }
                    x += w;
                    (w, h, decal) = (1.0, 1.0, false);
                }
                _ => {}
            }
        }
        x = origin.0;
        y += 1.0;
    }
    let mut keys: Vec<Place> = found.into_values().map(|(_, p)| p).collect();
    let left = keys.iter().map(|k| k.x).fold(f32::INFINITY, f32::min);
    let top = keys.iter().map(|k| k.y).fold(f32::INFINITY, f32::min);
    for k in &mut keys {
        k.x -= left;
        k.y -= top;
    }
    if keys.is_empty() {
        return Err("it has no keys".into());
    }
    if keys.iter().any(|k| k.x > 100.0 || k.y > 100.0) {
        return Err("the layout is too large".into());
    }
    Ok(Layout { rows, cols, keys, encoders: encoders.into_iter().collect(), menus: via_menus::parse(&v["menus"]) })
}

fn get(o: &Map<String, Value>, k: &str) -> Result<Option<f64>, String> {
    match o.get(k) {
        None => Ok(None),
        Some(v) => v.as_f64().filter(|n| n.abs() <= 360.0).map(Some).ok_or_else(|| format!("invalid value in {k}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn definition() -> Value {
        json!({"name": "x", "vendorId": "0x3434", "productId": "0x0a1b", "matrix": {"rows": 2, "cols": 4}, "layouts": {"labels": ["ISO"], "keymap": [
            {"name": "x"},
            [{"x": 1, "c": "#777"}, "0,0", {"w": 2}, "0,1\n\n\n0,0", {"x": 1, "d": true}, "0,3", {"w": 1.25}, "0,1\n\n\n0,1", "0,2\n\n\n0,1"],
            [{"y": 0.25}, "1,0", "e0", "1,1\n\n\n1,0\n\n\n\n\n\ne0"],
            [{"r": 90, "rx": 5, "ry": 1}, "1,2"],
        ]}})
    }

    #[test]
    fn parses_definition() {
        let l = parse(&definition()).unwrap();
        let at = |r, c| l.keys.iter().find(|k| (k.row, k.col) == (r, c)).map(|k| (k.x, k.y, k.w));
        assert_eq!((l.rows, l.cols, l.keys.len()), (2, 4, 6));
        assert_eq!(at(0, 0), Some((1.0, 0.0, 1.0)));
        assert_eq!(at(0, 1), Some((2.0, 0.0, 2.0)), "the default variant");
        assert_eq!(at(0, 2), Some((7.25, 0.0, 1.0)), "only in the other variant");
        assert_eq!(at(0, 3), None, "decal");
        assert_eq!((at(1, 0), at(1, 1)), (Some((0.0, 1.25, 1.0)), Some((2.0, 1.25, 1.0))));
        assert_eq!(at(1, 2), Some((4.0, 1.0, 1.0)), "rotated");
        let knob = l.keys.iter().find(|k| k.knob == Some(0)).map(|k| l.key(k, "")).unwrap();
        assert_eq!((knob.form, knob.row, knob.h), (Form::Dial, 1.25, 1.0));
        assert_eq!(l.encoders, [0]);
        assert_eq!(l.keys.iter().map(|k| l.label(k, 4)).collect::<Vec<_>>(), ["A", "A", "A", "A", "Knob 1, press", "A"]);
        let mut ids: Vec<u8> = l.keys.iter().map(|k| l.id(k)).collect();
        ids.sort();
        assert_eq!(ids, [1, 2, 3, 5, 6, 7]);
    }

    /// The spellings the-via/reader accepts: any case, spaces around, and the full width comma.
    #[test]
    fn loose_legends() {
        let l = parse(&json!({"matrix": {"rows": 1, "cols": 2}, "layouts": {"keymap": [["0\u{ff0c}0", "0,1\n\n\n\n\n\n\n\n\nE1 "]]}})).unwrap();
        assert_eq!((l.keys.len(), l.encoders), (2, vec![1]));
    }

    #[test]
    fn vial_knobs() {
        let l = parse(&json!({"matrix": {"rows": 1, "cols": 2}, "layouts": {"keymap": [["0,0", "0,0\n\n\n\n\n\n\n\n\ne", "0,1\n\n\n\n\n\n\n\n\ne", "2,1\n\n\n\n\n\n\n\n\ne"]]}})).unwrap();
        assert_eq!((l.keys.len(), l.encoders), (1, vec![0, 2]));
        assert!(parse(&json!({"matrix": {"rows": 1, "cols": 2}, "layouts": {"keymap": [["0,0", "200,0\n\n\n\n\n\n\n\n\ne"]]}})).is_err());
    }

    #[test]
    fn rejects_invalid() {
        let bad = |path: &str, v: Value| {
            let mut d = definition();
            *d.pointer_mut(path).unwrap() = v;
            assert!(parse(&d).is_err(), "{path}");
        };
        bad("/matrix", json!(null));
        bad("/matrix/rows", json!(0));
        bad("/matrix/rows", json!(1));
        bad("/matrix/cols", json!(200));
        bad("/matrix/cols", json!(-1));
        bad("/layouts/keymap", json!([]));
        bad("/layouts/keymap", json!({}));
        for item in [json!({"x": "1"}), json!({"x": 1e300}), json!({"w": 0}), json!({"w": -1}), json!({"y": 200})] {
            bad("/layouts/keymap", json!([["0,1", item, "0,0"]]));
        }
        assert!(parse(&json!(null)).is_err() && parse(&json!([])).is_err());
    }

    #[test]
    fn imports() {
        let dir = std::env::temp_dir().join(format!("allperipheral-import-{}", std::process::id()));
        let good = definition();
        for (device, v) in [("3434-0a1c", good.clone()), ("3434-0a1b", json!({"vendorId": "0x3434", "productId": "0x0a1b"})), ("3434-0a1b", json!({})), ("3434-0a1b", json!(null)), ("3434-0a1b", json!([]))] {
            assert!(matches!(import(&dir, device, &v, false), Err(Error::Invalid(_))), "{v}");
        }
        assert!(!dir.exists());
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("0.json"), r#"{"vendorId": "0x3434", "productId": "0x0a1b"}"#).unwrap();
        assert!(load(&dir, 0x3434, 0x0a1b).unwrap().is_err());
        // The imported one wins over hand-copied ones, and can be imported again.
        for _ in 0..2 {
            import(&dir, "3434-0a1b", &good, true).unwrap();
            assert_eq!(load(&dir, 0x3434, 0x0a1b), Some(parse(&good)));
        }
        let mut wider = good.clone();
        wider["matrix"]["cols"] = json!(good["matrix"]["cols"].as_u64().unwrap() + 1);
        assert!(matches!(import(&dir, "3434-0a1b", &wider, true), Err(Error::Invalid(_))));
        import(&dir, "3434-0a1b", &wider, false).unwrap();
        for n in ["0.json", "3434-0a1b.json"] {
            fs::remove_file(dir.join(n)).unwrap();
        }
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn loads_from_folder() {
        let dir = std::env::temp_dir().join(format!("allperipheral-via-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let files = [("a.json", "{"), ("b.json", "[]"), ("c.txt", "{}")];
        for (n, t) in files {
            fs::write(dir.join(n), t).unwrap();
        }
        assert_eq!(load(&dir, 0x3434, 0x0a1b), None);
        fs::write(dir.join("d.json"), format!("\u{feff}{}", definition())).unwrap();
        assert_eq!(load(&dir, 0x3434, 0x0a1b), Some(parse(&definition())));
        assert_eq!(load(&dir, 0x3434, 1), None);
        fs::write(dir.join("d.json"), r#"{"vendorId": "3434", "productId": "0X0A1B"}"#).unwrap();
        assert!(load(&dir, 0x3434, 0x0a1b).unwrap().is_err());
        for n in ["a.json", "b.json", "c.txt", "d.json"] {
            fs::remove_file(dir.join(n)).unwrap();
        }
        fs::remove_dir(&dir).unwrap();
        assert_eq!(load(&dir, 0x3434, 0x0a1b), None);
    }
}
