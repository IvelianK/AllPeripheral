// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Reads what can be read of a settings file, and remembers the rest so that saving does not take it away.

use super::Config;
use crate::decks;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

type Path = Vec<String>;

/// Something of the file that this version does not have in its settings.
#[derive(Clone, Debug, PartialEq)]
enum Kept {
    /// The first `solid` steps of the path have to be there. The rest are left out of the file when empty.
    Key { path: Path, solid: usize, raw: Value },
    /// An item of a list, and how this version writes it if it understood part of it.
    Item { list: Path, at: usize, now: Option<Value>, raw: Value },
}

#[derive(Default, Debug, PartialEq)]
pub struct Rest(Vec<Kept>);

#[derive(Debug)]
pub struct Read {
    pub config: Config,
    pub rest: Rest,
    /// Where each value that was not understood is, and what it was.
    pub bad: Vec<(String, Value)>,
    /// How many of the last ones are keys of a deck, which stand on their own.
    pub keys: usize,
}

/// Notepad and PowerShell put a mark at the start.
pub fn value(data: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data)).map_err(|e| e.to_string())
}

pub fn read(data: &[u8]) -> Result<Read, String> {
    let raw = value(data)?;
    if raw["version"].as_u64() != Some(1) {
        return Err(format!("unsupported version {}", raw["version"]));
    }
    let mut lost = Lost::default();
    let good = lost.mend(&mut vec![], &raw).ok_or("nothing in it is understood")?;
    let mut config: Config = serde_json::from_value(good).map_err(|e| e.to_string())?;
    let known = lost.bad.len();
    for (id, d) in &mut config.devices {
        let sets = [("settings".to_string(), &mut d.settings), ("original".into(), &mut d.original)].into_iter()
            .chain(d.onboard.iter_mut().map(|(n, s)| (format!("onboard/{n}"), s)))
            .chain(d.memory.iter_mut().map(|(n, s)| (format!("memory/{n}"), s)))
            .chain(d.others.iter_mut().map(|(n, s)| (format!("others/{n}"), s)))
            .chain(d.profiles.iter_mut().map(|(n, s)| (format!("profiles/{n}"), s)));
        for (place, set) in sets {
            lost.bad.extend(decks::tidy(set).into_iter().map(|(at, v)| (format!("devices/{id}/{place}/{at}"), v)));
        }
    }
    let keys = lost.bad.len() - known;
    // The page needs them in order, and one that comes back may have another in its place.
    config.soft.macros.sort_by_key(|m| m.id);
    let mut rest = vec![];
    let now = serde_json::to_value(&config).map_err(|e| e.to_string())?;
    lost.compare(&mut vec![], None, &raw, &now, &mut rest);
    Ok(Read { config, rest: Rest(rest), bad: lost.bad, keys })
}

/// Lists whose items stand on their own. The others, such as the steps of a macro, are read whole or not at all.
fn apart(path: &[String]) -> bool {
    let p: Vec<&str> = path.iter().map(String::as_str).collect();
    matches!(p[..], ["shortcuts" | "scenes"] | ["soft", "macros"] | ["layout", _] | ["ui", "off"])
}

/// Whether this version understands a value in that place.
fn fits(path: &[String], v: &Value) -> bool {
    let mut all = path.iter().rev().fold(v.clone(), |v, k| json!({ k: v }));
    all["version"] = json!(1);
    serde_json::from_value::<Config>(all).is_ok_and(|c| c.ui.valid())
}

#[derive(Default)]
struct Lost {
    /// Items left out of each list.
    items: BTreeMap<Path, Vec<usize>>,
    bad: Vec<(String, Value)>,
}

impl Lost {
    /// The value without the parts that are not understood, if anything is left.
    fn mend(&mut self, path: &mut Path, v: &Value) -> Option<Value> {
        if fits(path, v) {
            return Some(v.clone());
        }
        let known = self.bad.len();
        let out = match v {
            Value::Array(all) if apart(path) => {
                let (good, bad): (Vec<_>, Vec<_>) = all.iter().enumerate().partition(|(_, x)| fits(path, &json!([x])));
                self.bad.extend(bad.iter().map(|(_, x)| (path.join("/"), (*x).clone())));
                self.items.insert(path.clone(), bad.into_iter().map(|b| b.0).collect());
                Some(good.into_iter().map(|g| g.1.clone()).collect())
            }
            Value::Object(all) if fits(path, &json!({})) => {
                let mut good = Map::new();
                for (k, v) in all {
                    path.push(k.clone());
                    if let Some(v) = self.mend(path, v) {
                        good.insert(k.clone(), v);
                    }
                    path.pop();
                }
                Some(Value::Object(good))
            }
            // Some of its fields are needed: at most, one of the others is wrong.
            Value::Object(all) => all.iter().find_map(|(k, wrong)| {
                let mut good = all.clone();
                good.remove(k);
                let good = Value::Object(good);
                fits(path, &good).then(|| {
                    self.bad.push((format!("{}/{k}", path.join("/")), wrong.clone()));
                    good
                })
            }),
            _ => None,
        };
        let out = out.filter(|v| fits(path, v));
        if out.is_none() {
            self.bad.truncate(known);
            self.bad.push((path.join("/"), v.clone()));
        }
        out
    }

    /// Looks in `raw`, from the file, for what `now` does not have.
    fn compare(&self, path: &mut Path, solid: Option<usize>, raw: &Value, now: &Value, out: &mut Vec<Kept>) {
        match (raw, now) {
            (Value::Object(raw), Value::Object(now)) => {
                for (k, raw) in raw {
                    let above = path.len();
                    path.push(k.clone());
                    match (now.get(k), raw) {
                        (Some(now), _) => self.compare(path, solid, raw, now, out),
                        (None, Value::Array(_)) if apart(path) => self.compare(path, solid, raw, &json!([]), out),
                        // It can be that this version does not write it when empty.
                        (None, Value::Object(o)) if !o.is_empty() && fits(path, &json!({})) => self.compare(path, solid.or(Some(above)), raw, &json!({}), out),
                        _ => out.push(Kept::Key { path: path.clone(), solid: solid.unwrap_or(above), raw: raw.clone() }),
                    }
                    path.pop();
                }
            }
            (Value::Array(raw), Value::Array(now)) => {
                let gone = self.items.get(path);
                let mut now = now.iter();
                for (i, raw) in raw.iter().enumerate() {
                    let now = if gone.is_some_and(|g| g.contains(&i)) { None } else { now.next() };
                    if now.is_none_or(|now| more(raw, now)) {
                        out.push(Kept::Item { list: path.clone(), at: i, now: now.cloned(), raw: raw.clone() });
                    }
                }
            }
            _ => {}
        }
    }
}

/// Whether there is a field in `raw` that `now` does not have.
fn more(raw: &Value, now: &Value) -> bool {
    match (raw, now) {
        (Value::Object(raw), Value::Object(now)) => raw.iter().any(|(k, v)| now.get(k).is_none_or(|n| more(v, n))),
        (Value::Array(raw), Value::Array(now)) => raw.iter().zip(now).any(|(r, n)| more(r, n)),
        _ => false,
    }
}

/// What tells an item of a list from another.
fn name(v: &Value) -> Option<&Value> {
    if v.is_object() { v.get("id").or_else(|| v.get("name")) } else { Some(v) }
}

impl Rest {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Puts it back where it was, except where there is something new or what it belonged to has been deleted.
    pub fn put_back(&self, all: &mut Value) {
        for k in &self.0 {
            let (path, solid) = match k {
                Kept::Key { path, solid, .. } => (path, *solid),
                Kept::Item { list, .. } => (list, list.len() - 1),
            };
            let Some((last, up)) = path.split_last() else { continue };
            let place = up.iter().enumerate().try_fold(&mut *all, |v, (i, k)| {
                let o = v.as_object_mut()?;
                if i < solid { o.get_mut(k) } else { Some(o.entry(k).or_insert_with(|| json!({}))) }
            });
            let Some(Value::Object(place)) = place else { continue };
            match k {
                Kept::Key { raw, .. } => {
                    place.entry(last).or_insert_with(|| raw.clone());
                }
                Kept::Item { now: Some(now), raw, .. } => {
                    if let Some(x) = place.get_mut(last).and_then(Value::as_array_mut).and_then(|a| a.iter_mut().find(|x| *x == now)) {
                        *x = raw.clone();
                    }
                }
                Kept::Item { now: None, at, raw, .. } => {
                    // Those at the top are left out of the file when empty. One that is missing further in was deleted.
                    if up.is_empty() {
                        place.entry(last).or_insert_with(|| json!([]));
                    }
                    if let Some(Value::Array(a)) = place.get_mut(last)
                        && a.iter().all(|x| name(raw).is_none() || name(x) != name(raw))
                    {
                        a.insert((*at).min(a.len()), raw.clone());
                    }
                }
            }
        }
    }
}
