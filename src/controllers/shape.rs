// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The profile of a controller: what is done to what it sends before passing it on.

use super::pads::{BUTTONS, LT, Pad, RT, bit};
use crate::{device::{Result, color, invalid}, usages};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Percentages of the travel. `curve` is the exponent in tenths: 10 is a straight line, more is softer near the centre.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Stick {
    pub inner: u8,
    pub outer: u8,
    pub curve: u8,
    pub flip_x: bool,
    pub flip_y: bool,
}

impl Default for Stick {
    fn default() -> Self {
        Stick { inner: 0, outer: 100, curve: 10, flip_x: false, flip_y: false }
    }
}

/// Where a trigger starts and where it is already at its end, in percentages.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Trigger {
    pub from: u8,
    pub to: u8,
}

impl Default for Trigger {
    fn default() -> Self {
        Trigger { from: 0, to: 100 }
    }
}

/// What a button does instead of its own thing.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Action {
    Nothing,
    Button { button: String },
    Key { key: u8 },
    /// 1 left, 2 right, 3 middle, 4 back, 5 forward.
    Mouse { button: u8 },
    Wheel { up: bool },
    /// One of the software macros, by its number.
    Macro { id: u8 },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    /// Only keys, mouse and macros: nothing pretends to be another controller.
    #[default]
    Keys,
    Xbox,
    Playstation,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Profile {
    pub left: Stick,
    pub right: Stick,
    pub triggers: [Trigger; 2],
    pub map: BTreeMap<String, Action>,
    /// How much of the vibration of the game reaches the controller, in percentage.
    pub rumble: u8,
    pub light: Option<String>,
    /// From 0, lights off, to 5.
    pub player: u8,
    pub target: Target,
    /// Hide the real one from the games while the virtual one exists.
    pub hide: bool,
    /// Whether the user has turned the emulation on.
    pub on: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Profile { left: Stick::default(), right: Stick::default(), triggers: Default::default(), map: BTreeMap::new(), rumble: 100, light: None, player: 0, target: Target::Keys, hide: false, on: false }
    }
}

impl Profile {
    pub fn check(&self) -> Result<()> {
        for s in [self.left, self.right] {
            if s.inner > 90 || s.outer > 100 || s.outer < s.inner + 5 || !(5..=30).contains(&s.curve) {
                return invalid("dead zone or curve out of range");
            }
        }
        if self.triggers.iter().any(|t| t.from > 95 || t.to > 100 || t.to < t.from + 5) {
            return invalid("trigger range out of range");
        }
        if self.rumble > 100 || self.player > 5 {
            return invalid("vibration or player out of range");
        }
        if let Some(c) = &self.light {
            color(&c.as_str().into())?;
        }
        for (from, to) in &self.map {
            let ok = bit(from).is_some()
                && match to {
                    Action::Button { button } => bit(button).is_some(),
                    Action::Key { key } => usages::all().iter().any(|k| k.key == *key),
                    Action::Mouse { button } => (1..=5).contains(button),
                    Action::Macro { id } => (1..=crate::soft::MAX).contains(id),
                    Action::Nothing | Action::Wheel { .. } => true,
                };
            if !ok {
                return invalid("unknown button or action");
            }
        }
        Ok(())
    }

    /// Whether any button simulates the keyboard or the mouse.
    pub fn types(&self) -> bool {
        self.map.values().any(|a| !matches!(a, Action::Nothing | Action::Button { .. }))
    }

    /// What the virtual controller has to say, and the buttons held whose action is not another button.
    pub fn apply(&self, p: &Pad) -> (Pad, u32) {
        let ([lx, ly], [rx, ry]) = (stick(self.left, [p.sticks[0], p.sticks[1]]), stick(self.right, [p.sticks[2], p.sticks[3]]));
        let pull = [0, 1].map(|i| trigger(self.triggers[i], p.triggers[i]));
        // Those that are switches, or that count as pressed only at the very end, follow the threshold too.
        let mut held = p.buttons & !(LT | RT);
        for (value, bit) in [(pull[0], LT), (pull[1], RT)] {
            if value > 0 {
                held |= bit;
            }
        }
        let mut out = Pad { buttons: 0, sticks: [lx, ly, rx, ry], triggers: [0; 2] };
        let mut others = 0;
        for (i, name) in BUTTONS.iter().enumerate().filter(|(i, _)| held & 1 << i != 0) {
            let own = 1 << i;
            let to = match self.map.get(*name) {
                None => own,
                Some(Action::Button { button }) => bit(button).unwrap_or(0),
                Some(Action::Nothing) => 0,
                Some(_) => {
                    others |= own;
                    0
                }
            };
            out.buttons |= to;
            // A trigger that becomes the other one keeps how far it is pulled.
            let value = match own {
                LT => pull[0],
                RT => pull[1],
                _ => 255,
            };
            for (t, bit) in out.triggers.iter_mut().zip([LT, RT]) {
                if to == bit {
                    *t = value.max(*t);
                }
            }
        }
        (out, others)
    }
}

/// Round dead zones: the direction is kept, and the travel starts again from zero.
fn stick(s: Stick, [x, y]: [i16; 2]) -> [i16; 2] {
    let (x, y) = (x as f32 / 32767.0, y as f32 / 32767.0);
    let far = x.hypot(y);
    let (inner, outer) = (s.inner as f32 / 100.0, s.outer as f32 / 100.0);
    // With nothing to change, the corners of the ones that are not round stay as they are.
    let k = if far <= inner {
        0.0
    } else if (s.inner, s.outer, s.curve) == (0, 100, 10) {
        1.0
    } else {
        ((far - inner) / (outer - inner)).min(1.0).powf(s.curve as f32 / 10.0) / far
    };
    [(x, s.flip_x), (y, s.flip_y)].map(|(v, flip)| ((if flip { -v } else { v }) * k * 32767.0).round().clamp(-32767.0, 32767.0) as i16)
}

fn trigger(t: Trigger, v: u8) -> u8 {
    let (from, to) = (t.from as f32 * 2.55, t.to as f32 * 2.55);
    // `as` saturates.
    if v as f32 <= from { 0 } else { ((v as f32 - from) / (to - from) * 255.0).round().max(1.0) as u8 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_changes_nothing() {
        let p = Pad { buttons: bit("a").unwrap() | LT, sticks: [32767, -32767, 5, -1], triggers: [90, 0] };
        assert_eq!(Profile::default().apply(&p), (p, 0));
        assert!(Profile::default().check().is_ok());
    }

    #[test]
    fn dead_zones() {
        let s = Stick { inner: 20, outer: 80, ..Default::default() };
        assert_eq!(stick(s, [6000, 0]), [0, 0]);
        assert_eq!(stick(s, [16384, 0])[0], 16384, "half of the travel is still half");
        assert_eq!(stick(s, [-28000, 0]), [-32767, 0]);
        let [x, y] = stick(s, [20000, 20000]);
        assert!(x == y && (22800..23400).contains(&x), "the direction is kept and it does not leave the circle: {x}");
        assert_eq!(stick(Stick { curve: 20, ..Default::default() }, [16384, 0])[0], 8192);
        assert_eq!(stick(Stick { flip_y: true, ..Default::default() }, [100, i16::MIN]), [100, 32767]);
        assert_eq!(trigger(Trigger { from: 50, to: 90 }, 127), 0);
        assert_eq!(trigger(Trigger { from: 50, to: 90 }, 255), 255);
        assert_eq!(trigger(Trigger { from: 0, to: 50 }, 64), 128);
    }

    #[test]
    fn buttons() {
        let to = |b: &str| Action::Button { button: b.into() };
        let map = [("a", to("b")), ("b", to("a")), ("x", Action::Key { key: 4 }), ("y", Action::Nothing), ("lb", to("rt")), ("lt", to("rt"))];
        let p = Profile { map: map.into_iter().map(|(k, v)| (k.into(), v)).collect(), ..Default::default() };
        assert!(p.check().is_ok() && p.types());
        let held = |names: &[&str]| names.iter().map(|n| bit(n).unwrap()).sum::<u32>();
        let (out, others) = p.apply(&Pad { buttons: held(&["a", "x", "y"]), triggers: [100, 0], ..Default::default() });
        assert_eq!((out.buttons, out.triggers, others), (held(&["b", "rt"]), [0, 100], held(&["x"])));
        assert_eq!(p.apply(&Pad { buttons: held(&["lb"]), ..Default::default() }).0.triggers, [0, 255]);
        // A trigger that is held but does not reach its threshold is not pressed.
        let p = Profile { triggers: [Trigger { from: 50, to: 100 }; 2], ..Default::default() };
        assert_eq!(p.apply(&Pad { buttons: held(&["lt"]), triggers: [100, 0], ..Default::default() }).0, Pad::default());
    }

    #[test]
    fn refuses() {
        let stick = |s: Stick| Profile { left: s, ..Default::default() };
        let map = |k: &str, a: Action| Profile { map: [(k.to_string(), a)].into(), ..Default::default() };
        for bad in [
            stick(Stick { inner: 95, ..Default::default() }), stick(Stick { inner: 50, outer: 50, ..Default::default() }), stick(Stick { curve: 0, ..Default::default() }),
            Profile { triggers: [Trigger { from: 60, to: 10 }; 2], ..Default::default() }, Profile { rumble: 101, ..Default::default() }, Profile { light: Some("red".into()), ..Default::default() },
            map("z", Action::Nothing), map("a", Action::Button { button: "z".into() }), map("a", Action::Key { key: 0 }), map("a", Action::Mouse { button: 6 }), map("a", Action::Macro { id: 0 }),
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
    }
}
