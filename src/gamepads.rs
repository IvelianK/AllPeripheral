// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Game controllers that keep their settings in their own memory. Reading, testing and emulating any controller is in `controllers`.

mod bigbigwon;
mod easysmx;
mod edge;
mod eightbitdo;
mod flydigi;
mod gamesir;
mod nova;
mod wolverine;
mod x56;

use crate::{device::*, keyboards::Port};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde_json::{Map, Value, json};

const CATEGORY: &str = "controller";
const PROFILE: &str = "profile";
const BUTTONS: &str = "buttons";
const OTHERS: &str = "that comes from another program and could not be restored";
const MOTORS: [(&str, &str); 2] = [("vibration_left", "Left motor"), ("vibration_right", "Right motor")];
/// Sticks and triggers. Of each one, where it starts, where it ends and the output it starts from.
type Zone = ([&'static str; 3], [&'static str; 3], &'static str);
const ZONES: [Zone; 4] = [
    (["stick_left_start", "stick_left_end", "stick_left_least"], ["Left stick: dead zone", "Left stick: where it reaches the maximum", "Left stick: least output"], "Sticks"),
    (["stick_right_start", "stick_right_end", "stick_right_least"], ["Right stick: dead zone", "Right stick: where it reaches the maximum", "Right stick: least output"], "Sticks"),
    (["trigger_left_start", "trigger_left_end", "trigger_left_least"], ["Left trigger: dead zone", "Left trigger: where it reaches the maximum", "Left trigger: least output"], "Triggers"),
    (["trigger_right_start", "trigger_right_end", "trigger_right_least"], ["Right trigger: dead zone", "Right trigger: where it reaches the maximum", "Right trigger: least output"], "Triggers"),
];

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    eightbitdo::links(all).chain(wolverine::links(all)).chain(gamesir::links(all)).chain(nova::links(all)).chain(flydigi::links(all)).chain(bigbigwon::links(all)).chain(easysmx::links(all)).chain(edge::links(all)).chain(x56::links(all))
}

#[cfg(test)]
pub fn count() -> usize {
    eightbitdo::IDS.len() + wolverine::MODELS.len() + gamesir::COUNT + nova::COUNT + flydigi::COUNT + bigbigwon::COUNT + easysmx::COUNT + edge::COUNT + x56::COUNT
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    let Some(mut i) = i.checked_sub(eightbitdo::IDS.len()) else { return eightbitdo::fake(i, port) };
    macro_rules! of {
        ($($m:ident $n:expr),*) => {
            $(if i < $n {
                return $m::fake(i, port);
            }
            i -= $n;)*
        };
    }
    of!(wolverine wolverine::MODELS.len(), gamesir gamesir::COUNT, nova nova::COUNT, flydigi flydigi::COUNT, bigbigwon bigbigwon::COUNT, easysmx easysmx::COUNT, edge edge::COUNT, x56 x56::COUNT);
    unreachable!("{i}")
}

/// Ids, name and what can be changed, in the order of `fake`.
#[cfg(test)]
pub fn listed() -> Vec<(u16, u16, &'static str, Vec<&'static str>)> {
    eightbitdo::listed().chain(wolverine::listed()).chain(gamesir::listed()).chain(nova::listed()).chain(flydigi::listed()).chain(bigbigwon::listed()).chain(easysmx::listed()).chain(edge::listed()).chain(x56::listed()).collect()
}

fn open_path(api: &HidApi, d: &DeviceInfo) -> Result<HidDevice> {
    crate::device::open(api, d).map_err(|e| Error::Io(e.to_string()))
}

/// Discards what came late, capped in case it never stops sending.
fn drain(io: &impl Port) -> Result<()> {
    for _ in 0..64 {
        if io.read(&mut [0; 256], 0)? == 0 {
            break;
        }
    }
    Ok(())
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

/// Which of `ZONES`, and which of its three.
fn zone(id: &str) -> Option<(usize, usize)> {
    ZONES.iter().enumerate().find_map(|(i, z)| Some((i, z.0.iter().position(|n| *n == id)?)))
}

/// `rows`: id and name of each button, by rows. `now`: function of each id, in `mice::text` form.
fn assignments(rows: &[&[(u8, &'static str)]], actions: Vec<Action>, combo: &'static str, now: impl Fn(u8) -> Option<u32>) -> Setting {
    let all = || rows.iter().enumerate().flat_map(|(y, r)| r.iter().enumerate().map(move |(x, b)| (y, x, b)));
    let keys = all().map(|(y, x, b)| Key::new(b.0, b.1, y as u8, x as f32 * 2.0, 2.0)).collect();
    let value: Map<_, _> = all().map(|(.., b)| (b.0.to_string(), now(b.0).map_or(json!({}), |c| json!({ "n": crate::mice::text(c) })))).collect();
    setting(BUTTONS, "Buttons", "Button assignments", Kind::KeyMap { keys, actions, layers: vec!["Normal"], combo }, value.into())
}

/// A button that is asked to be itself is left with its own function, and reads as that.
fn itself(v: &Value) -> Value {
    let mut v = v.clone();
    for (id, f) in v.as_object_mut().into_iter().flatten() {
        if id.parse::<u8>().is_ok_and(|id| f["n"] == crate::mice::text(1 << 16 | id as u32)) {
            *f = json!({ "n": "00000000" });
        }
    }
    v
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

/// The colors as they are once saved, which is what is read back.
fn tinted(v: &Value, to: impl Fn([u8; 3]) -> [u8; 3]) -> Value {
    let mut v = v.clone();
    for c in v.get_mut("colors").and_then(Value::as_array_mut).into_iter().flatten() {
        if let Ok(rgb) = color(c) {
            *c = json!(hex(&to(rgb)));
        }
    }
    v
}

/// Degrees, and saturation and brightness in percentages.
fn hue(c: [u8; 3]) -> (u16, u8, u8) {
    let [r, g, b] = c.map(|v| v as f64);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    if d == 0.0 {
        return (0, 0, (max / 2.55).round() as u8);
    }
    let h = if max == r { (g - b) / d } else if max == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
    ((h.rem_euclid(6.0) * 60.0).round() as u16 % 360, (100.0 * d / max).round() as u8, (max / 2.55).round() as u8)
}

fn rgb(h: u16, s: u8, v: u8) -> [u8; 3] {
    let (h, s, v) = (h as f64 / 60.0, s.min(100) as f64 / 100.0, v.min(100) as f64 * 2.55);
    [5.0, 3.0, 1.0].map(|n: f64| {
        let k = (n + h).rem_euclid(6.0);
        (v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)).round() as u8
    })
}
