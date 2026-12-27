// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Game controllers that keep their settings in their own memory. Reading, testing and emulating any controller is in `controllers`.

mod eightbitdo;
mod wolverine;

use crate::{device::*, keyboards::Port};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde_json::{Map, Value, json};

const CATEGORY: &str = "controller";
const PROFILE: &str = "profile";
const BUTTONS: &str = "buttons";

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    eightbitdo::links(all).chain(wolverine::links(all))
}

#[cfg(test)]
pub fn count() -> usize {
    eightbitdo::IDS.len() + wolverine::MODELS.len()
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    match i.checked_sub(eightbitdo::IDS.len()) {
        None => eightbitdo::fake(i, port),
        Some(i) => wolverine::fake(i, port),
    }
}

/// Ids, name and what can be changed, in the order of `fake`.
#[cfg(test)]
pub fn listed() -> Vec<(u16, u16, &'static str, Vec<&'static str>)> {
    eightbitdo::listed().chain(wolverine::listed()).collect()
}

fn open_path(api: &HidApi, d: &DeviceInfo) -> Result<HidDevice> {
    d.open_device(api).map_err(|e| Error::Io(e.to_string()))
}

fn setting(id: &'static str, group: &'static str, label: &str, kind: Kind, value: Value) -> Setting {
    Setting { id, group, label: label.into(), kind, value, help: "" }
}

fn percent(id: &'static str, group: &'static str, label: &str, value: Value) -> Setting {
    setting(id, group, label, Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, value)
}

fn toggle(v: &Value) -> Result<bool> {
    v.as_bool().map_or_else(|| invalid("expected on or off"), Ok)
}

/// `rows`: id and name of each button, by rows. `now`: function of each id, in `mice::text` form.
fn assignments(rows: &[&[(u8, &'static str)]], actions: Vec<Action>, combo: &'static str, now: impl Fn(u8) -> Option<u32>) -> Setting {
    let all = || rows.iter().enumerate().flat_map(|(y, r)| r.iter().enumerate().map(move |(x, b)| (y, x, b)));
    let keys = all().map(|(y, x, b)| Key::new(b.0, b.1, y as u8, x as f32 * 2.0, 2.0)).collect();
    let value: Map<_, _> = all().map(|(.., b)| (b.0.to_string(), now(b.0).map_or(json!({}), |c| json!({ "n": crate::mice::text(c) })))).collect();
    setting(BUTTONS, "Buttons", "Button assignments", Kind::KeyMap { keys, actions, layers: vec!["Normal"], combo }, value.into())
}

fn action(group: &'static str, label: &str, code: u32) -> Action {
    Action { group, label: label.into(), value: crate::mice::text(code) }
}

/// An effect of the ones offered, with its colors.
fn look(s: &[EffectOpt], v: &Value) -> Result<(&'static str, Vec<[u8; 3]>)> {
    let Some(o) = s.iter().find(|o| v["effect"] == o.value) else { return invalid("unknown effect") };
    let colors = v["colors"].as_array().map_or(&[][..], |a| a).iter().map(color).collect::<Result<Vec<_>>>()?;
    if colors.len() != o.colors as usize {
        return invalid("wrong number of colors for this effect");
    }
    Ok((o.value, colors))
}

/// 1 slow, 2 normal, 3 fast.
fn pace(v: &Value, of: [u8; 3]) -> Result<u8> {
    let n = number(v.get("speed").unwrap_or(&json!(2)), 1.0, 3.0)?;
    if n.fract() == 0.0 { Ok(of[n as usize - 1]) } else { invalid("must be a whole number") }
}
