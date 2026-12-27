// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! What a shortcut, a scene or the panel of the icon can do. Only a software macro simulates input.

use crate::{device::{Result, color, invalid}, launch, soft, usages};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MAX_SHORTCUTS: usize = 64;
const MAX_SCENES: usize = 30;
const MAX_NAME: usize = 200;

pub const CTRL: u8 = 1;
pub const SHIFT: u8 = 2;
pub const ALT: u8 = 4;
pub const META: u8 = 8;

/// A key by its HID usage, with the modifiers held.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Combo {
    #[serde(default)]
    pub mods: u8,
    pub key: u8,
}

impl Combo {
    /// Without Ctrl, Alt or the system key, a key that types or moves the cursor would stop working everywhere.
    fn check(&self) -> Result<()> {
        let Some(k) = usages::all().into_iter().chain(usages::media()).find(|u| u.key == self.key) else { return invalid("unknown key") };
        if self.mods > 15 || k.group == "Modifiers" || k.code == "BackslashUS" {
            return invalid("a shortcut needs a key besides Ctrl, Shift, Alt or Win");
        }
        let alone = matches!(k.group, "F keys" | "Media") || matches!(k.code.as_str(), "Pause" | "ScrollLock" | "PrintScreen");
        if alone || self.mods & (CTRL | ALT | META) != 0 { Ok(()) } else { invalid("that key needs Ctrl, Alt or Win, or it would stop working in other programs") }
    }
}

/// Something of the computer known by an identifier, and by its name if that changes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Sound,
    Calls,
    Both,
}

impl Role {
    pub fn sound(self) -> bool {
        self != Role::Calls
    }
    pub fn calls(self) -> bool {
        self != Role::Sound
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Next,
    Previous,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum To {
    Step(Step),
    /// A profile saved on this computer.
    Saved(String),
    /// One in the memory of the device, by the value of its setting.
    Onboard(Value),
}

/// How a setting changes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// A number goes up, or down if it is negative.
    Add(f64),
    /// The value after the one it has, or the first one. With one alone, always that one.
    Next(Vec<Value>),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    Profile { device: Named, to: To },
    /// Goes through the devices of the list that are connected.
    Audio { input: bool, role: Role, step: Step, devices: Vec<Named> },
    Scene { name: String },
    Mute,
    /// Turns the lights of everything off for a while, or back on.
    Lights,
    /// One of the software macros, which do simulate input. They have to be turned on.
    Macro { id: u8 },
    /// One setting of a device.
    Set { device: Named, setting: Named, how: How },
    /// A program, a file, a folder or an address.
    Open { target: String },
}

impl Action {
    pub fn check(&self) -> Result<()> {
        match self {
            Action::Profile { device, to: To::Saved(name) } => named(&device.id).and(named(name))?,
            Action::Profile { device, .. } => named(&device.id)?,
            Action::Scene { name } => named(name)?,
            Action::Audio { devices, .. } => {
                if devices.is_empty() || devices.len() > 32 {
                    return invalid("choose at least one audio device");
                }
                devices.iter().try_for_each(|d| named(&d.id))?;
            }
            Action::Mute | Action::Lights => {}
            Action::Set { device, setting, how } => {
                [&device.id, &setting.id, &setting.name].into_iter().try_for_each(|n| named(n))?;
                let good = |v: &Value| v.is_boolean() || v.is_number() || v.as_str().is_some_and(|s| s.len() <= MAX_NAME && !s.chars().any(char::is_control));
                if !match how {
                    How::Add(n) => n.is_finite() && *n != 0.0,
                    How::Next(all) => (1..=32).contains(&all.len()) && all.iter().all(good),
                } {
                    return invalid("choose at least one value");
                }
            }
            Action::Open { target } => launch::check(target)?,
            Action::Macro { id } => {
                if !(1..=soft::MAX).contains(id) {
                    return invalid("that macro does not exist");
                }
            }
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Shortcut {
    pub keys: Combo,
    pub action: Action,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Sound {
    pub input: bool,
    pub role: Role,
    pub device: Named,
}

/// One look for every light. It is kept whole, so that the scene does not depend on the saved lights of the page.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Light {
    pub name: String,
    pub effect: String,
    #[serde(default)]
    pub colors: Vec<String>,
    /// Brightness in percent. Without it, it stays as it is.
    #[serde(default)]
    pub level: Option<u8>,
}

/// The effects that can be asked of several devices at once.
pub const EFFECTS: [&str; 5] = ["off", "static", "breathing", "spectrum", "wave"];

impl Light {
    fn check(&self) -> Result<()> {
        named(&self.name)?;
        if !EFFECTS.contains(&self.effect.as_str()) {
            return invalid("unknown effect");
        }
        if self.colors.len() > 16 || self.level.is_some_and(|n| n > 100) || (self.colors.is_empty() && matches!(self.effect.as_str(), "static" | "breathing")) {
            return invalid("a light value is out of range");
        }
        self.colors.iter().try_for_each(|c| color(&c.as_str().into()).map(drop))
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Scene {
    pub name: String,
    /// Profile of each device, by the identifier of the device.
    #[serde(default)]
    pub profiles: BTreeMap<String, To>,
    #[serde(default)]
    pub audio: Vec<Sound>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lights: Option<Light>,
    /// Name of the saved profile of each controller, by its model.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub controllers: BTreeMap<String, String>,
    /// Name of a sound profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
}

impl Scene {
    /// Whether both do the same, whatever they are called.
    pub fn alike(&self, other: &Scene) -> bool {
        Scene { name: other.name.clone(), ..self.clone() } == *other
    }
}

fn read<T: DeserializeOwned>(v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).or_else(|e| invalid(&e.to_string()))
}

fn named(s: &str) -> Result<()> {
    if s.trim().is_empty() || s.chars().count() > MAX_NAME || s.chars().any(char::is_control) { invalid("the name must have between 1 and 60 characters") } else { Ok(()) }
}

/// The name of a profile of a controller or of the sound.
pub fn check_name(s: &str) -> Result<()> {
    if s.chars().count() > 60 { invalid("the name must have between 1 and 60 characters") } else { named(s) }
}

pub fn shortcuts(v: &Value) -> Result<Vec<Shortcut>> {
    let all: Vec<Shortcut> = read(v)?;
    if all.len() > MAX_SHORTCUTS {
        return invalid("there is room for 64 shortcuts at most");
    }
    for s in &all {
        s.keys.check()?;
        s.action.check()?;
    }
    Ok(all)
}

pub fn scenes(v: &Value) -> Result<Vec<Scene>> {
    let mut all: Vec<Scene> = read(v)?;
    if all.len() > MAX_SCENES {
        return invalid("there is room for 30 scenes at most");
    }
    let mut seen = BTreeSet::new();
    for s in &mut all {
        s.name = s.name.trim().into();
        named(&s.name)?;
        if s.name.chars().count() > 60 {
            return invalid("the name must have between 1 and 60 characters");
        }
        if !seen.insert(s.name.clone()) {
            return invalid("there is already a scene with that name");
        }
        if s.alike(&Scene::default()) {
            return invalid("the scene does not change anything");
        }
        if let Some(l) = &s.lights {
            l.check()?;
        }
        s.controllers.iter().flat_map(|(key, name)| [key, name]).chain(&s.sound).try_for_each(|n| named(n))?;
        if s.profiles.values().any(|p| matches!(p, To::Step(_))) || s.profiles.len() > 64 || s.controllers.len() > 64 || s.audio.len() > 4 {
            return invalid("a scene needs a specific profile for each device");
        }
    }
    Ok(all)
}

/// Where the change starts from: of two equal ones, the one chosen last. One that failed is left behind.
pub fn place(last: Option<usize>, failed: bool, on: &[bool]) -> Option<usize> {
    last.filter(|i| failed || on[*i]).or_else(|| on.iter().position(|o| *o)).or(last)
}

/// Where to go from `now` in a list of `len`, or `None` if it is empty. From outside the list it enters by the near end.
pub fn step(now: Option<usize>, len: usize, step: Step) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(match (now, step) {
        (None, Step::Next) => 0,
        (None, Step::Previous) => last,
        (Some(i), Step::Next) => if i >= last { 0 } else { i + 1 },
        (Some(i), Step::Previous) => if i == 0 { last } else { i - 1 },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_profile_that_fails_does_not_stop_the_round() {
        let on = [true, false, false];
        assert_eq!(step(place(Some(1), true, &on), 3, Step::Next), Some(2));
        assert_eq!(place(Some(1), false, &on), Some(0));
        assert_eq!(place(Some(1), false, &[true, true, false]), Some(1));
        assert_eq!(place(Some(2), false, &[false; 3]), Some(2));
        assert_eq!(place(None, false, &[]), None);
    }

    #[test]
    fn keys_that_type_need_a_modifier() {
        let ok = |mods, key| shortcuts(&json!([{"keys": {"mods": mods, "key": key}, "action": {"do": "mute"}}])).is_ok();
        assert!(ok(0, 0x68) && ok(0, 0x3a) && ok(5, 0x42) && ok(CTRL, 4) && ok(META, 0x59) && ok(0, 0x48));
        assert_eq!(ok(0, usages::PLAY), cfg!(not(target_os = "macos")));
        // A alone, Shift+A, Ctrl alone, no such key, no such modifier.
        assert!(!ok(0, 4) && !ok(SHIFT, 4) && !ok(CTRL, 0xe0) && !ok(CTRL, 0) && !ok(16, 0x68) && !ok(0, 0x59));
    }

    #[test]
    fn actions_from_the_page() {
        let mouse = json!({"id": "1", "name": "Mouse"});
        for a in [
            json!({"do": "profile", "device": mouse, "to": {"step": "next"}}),
            json!({"do": "profile", "device": mouse, "to": {"saved": "Work"}}),
            json!({"do": "profile", "device": mouse, "to": {"onboard": 2}}),
            json!({"do": "audio", "input": false, "role": "both", "step": "previous", "devices": [mouse]}),
            json!({"do": "scene", "name": "Night"}),
            json!({"do": "lights"}),
            json!({"do": "set", "device": mouse, "setting": {"id": "dpi", "name": "DPI"}, "how": {"add": -100.0}}),
            json!({"do": "set", "device": mouse, "setting": {"id": "rate", "name": "Rate"}, "how": {"next": [1000, "auto", true]}}),
            json!({"do": "open", "target": "https://example.com/"}),
        ] {
            let all = shortcuts(&json!([{"keys": {"key": 0x68}, "action": a}])).unwrap();
            assert_eq!(serde_json::to_value(&all).unwrap()[0]["action"], a);
        }
        for bad in [json!({"do": "audio", "input": false, "role": "both", "step": "next", "devices": []}), json!({"do": "scene", "name": " "}), json!({"do": "run", "name": "calc"}), json!({"do": "open", "target": "calc"}), json!({"do": "open"}), json!(null),
            json!({"do": "set", "device": mouse, "setting": mouse, "how": {"add": 0}}), json!({"do": "set", "device": mouse, "setting": mouse, "how": {"next": []}}), json!({"do": "set", "device": mouse, "setting": mouse, "how": {"next": [{}]}}), json!({"do": "set", "device": mouse, "setting": mouse, "how": {"next": ["1\r\n2"]}})] {
            assert!(shortcuts(&json!([{"keys": {"key": 0x68}, "action": bad}])).is_err(), "{bad}");
        }
    }

    #[test]
    fn scenes_need_a_name_and_something_to_do() {
        let s = |name: &str| json!({"name": name, "profiles": {"1": {"saved": "Work"}}});
        assert_eq!(scenes(&json!([s(" Night "), s("Day")])).unwrap()[0].name, "Night");
        let more = json!([{"name": "a", "lights": {"name": "Warm", "effect": "static", "colors": ["#ff8800"], "level": 40}}, {"name": "b", "controllers": {"045e-0b13": "Race"}}, {"name": "c", "sound": "Films"}]);
        let all = scenes(&more).unwrap();
        assert_eq!(scenes(&json!(all)).unwrap(), all);
        assert!(all[0].alike(&Scene { name: "z".into(), ..all[0].clone() }) && !all[0].alike(&all[1]));
        for bad in [json!({"effect": "x"}), json!({"effect": "static"}), json!({"effect": "static", "colors": ["red"]}), json!({"effect": "off", "level": 101})] {
            let mut light = json!({"name": "x"});
            light.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
            assert!(scenes(&json!([{"name": "a", "lights": light}])).is_err(), "{bad}");
        }
        for bad in [json!([{"name": "a", "sound": ""}]), json!([{"name": "a", "controllers": {"045e-0b13": " "}}]), json!([s("")]), json!([s("a"), s("a")]), json!([{"name": "a"}]), json!([{"name": "a", "profiles": {"1": {"step": "next"}}}]), json!({})] {
            assert!(scenes(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn steps_wrap_around() {
        use Step::*;
        assert_eq!([step(None, 0, Next), step(Some(0), 1, Next), step(Some(0), 2, Next), step(Some(1), 2, Next), step(Some(0), 3, Previous), step(None, 3, Previous), step(None, 3, Next)], [None, Some(0), Some(1), Some(0), Some(2), Some(2), Some(0)]);
    }
}
