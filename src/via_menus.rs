// SPDX-FileCopyrightText: 2026 the-via contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Settings a keyboard's VIA definition adds on its own. Format and effect names per the-via/reader and the-via/app
//! (GPL-3.0).
//!
//! Buttons are left out: they start actions, such as erasing or entering firmware flashing mode, instead of holding a value.

use crate::device::*;
use crate::via::{GET, Io, SET, UNHANDLED, Via};
use serde_json::{Value, json};

/// More than any known definition.
const MAX: usize = 300;

#[derive(Clone, Debug, PartialEq)]
enum Control {
    Range { min: u16, max: u16 },
    /// The bytes of each state: one, or two on some keyboards.
    Toggle { off: Vec<u8>, on: Vec<u8> },
    Choice(Vec<(u16, String)>),
    /// Byte of the color this setting is: hue or saturation.
    Color(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    id: &'static str,
    group: &'static str,
    label: String,
    control: Control,
    /// Channel, value and, for some, a position.
    address: Vec<u8>,
}

/// Lights every QMK keyboard shares have their own settings: only the effect names are taken from here.
fn shared(address: &[u8]) -> bool {
    matches!(address, [1..=3 | 5, 1..=4])
}

pub fn parse(menus: &Value) -> Vec<Item> {
    let mut out = vec![];
    for m in menus.as_array().into_iter().flatten() {
        match m.as_str() {
            Some(name) => common(name, &mut out),
            None => walk(m, "Keyboard settings", &mut out),
        }
    }
    out
}

fn walk(m: &Value, group: &str, out: &mut Vec<Item>) {
    let label = m["label"].as_str().map(str::trim).filter(|l| !l.is_empty()).unwrap_or(group);
    let Some(content) = m["content"].as_array() else { return };
    let Some(kind) = m["type"].as_str() else {
        content.iter().for_each(|c| walk(c, label, out));
        return;
    };
    let address: Option<Vec<u8>> = content.get(1..).unwrap_or_default().iter().map(|n| n.as_u64().and_then(|n| u8::try_from(n).ok())).collect();
    // The address and two bytes of value have to fit after the command.
    let Some(address) = address.filter(|a| (2..=8).contains(&a.len())) else { return };
    let options = m["options"].as_array().map(Vec::as_slice).unwrap_or_default();
    let number = |i: usize| options.get(i).and_then(Value::as_u64);
    let controls = match kind {
        "range" => match (number(0), number(1)) {
            (Some(min), Some(max)) if min < max && max <= u16::MAX as u64 => vec![Control::Range { min: min as u16, max: max as u16 }],
            _ => return,
        },
        "toggle" => {
            let state = |i: usize| -> Option<Vec<u8>> {
                let one = |n: &Value| n.as_u64().and_then(|n| u8::try_from(n).ok());
                match options.get(i) {
                    None => Some(vec![i as u8]),
                    Some(Value::Array(all)) => all.iter().map(one).collect(),
                    Some(n) => one(n).map(|n| vec![n]),
                }
                .filter(|b| (1..=2).contains(&b.len()))
            };
            match (state(0), state(1)) {
                (Some(off), Some(on)) if off != on => vec![Control::Toggle { off, on }],
                _ => return,
            }
        }
        "dropdown" => {
            let one = |(i, o): (usize, &Value)| match o {
                Value::String(s) => Some((u16::try_from(i).ok()?, s.clone())),
                Value::Array(p) => Some((p.get(1)?.as_u64()?.try_into().ok()?, p.first()?.as_str()?.to_string())),
                _ => None,
            };
            match options.iter().enumerate().map(one).collect::<Option<Vec<_>>>() {
                // The value takes one byte.
                Some(mut list) => {
                    list.retain(|(v, _)| *v < 256);
                    if list.is_empty() {
                        return;
                    }
                    vec![Control::Choice(list)]
                }
                _ => return,
            }
        }
        "color" => vec![Control::Color(0), Control::Color(1)],
        _ => return,
    };
    for control in controls {
        // Before keeping its texts, which stay for good.
        if out.len() >= MAX {
            return;
        }
        let (tail, label) = match control {
            Control::Color(0) => ("_hue", format!("{label}: hue")),
            Control::Color(_) => ("_saturation", format!("{label}: saturation")),
            _ => ("", label.to_string()),
        };
        let id = intern(&format!("menu{}{tail}", address.iter().map(|a| format!("_{a}")).collect::<String>()));
        if out.iter().all(|i| i.id != id) {
            out.push(Item { id, group: intern(group), label, control, address: address.clone() });
        }
    }
}

const GLOW: &str = "All Off|Solid Color|Breathing 1|Breathing 2|Breathing 3|Breathing 4|Rainbow Mood 1|Rainbow Mood 2|Rainbow Mood 3|Rainbow Swirl 1|Rainbow Swirl 2|Rainbow Swirl 3|Rainbow Swirl 4|Rainbow Swirl 5|Rainbow Swirl 6|Snake 1|Snake 2|Snake 3|Snake 4|Snake 5|Snake 6|Knight 1|Knight 2|Knight 3|Christmas|Gradient 1|Gradient 2|Gradient 3|Gradient 4|Gradient 5|Gradient 6|Gradient 7|Gradient 8|Gradient 9|Gradient 10|RGB Test|Alternating|Twinkle 1|Twinkle 2|Twinkle 3|Twinkle 4|Twinkle 5|Twinkle 6";

/// Menus a definition only names. The matrix effects are not here: which ones exist depends on how the firmware was built,
/// and a definition that names the shared menu does not tell.
fn common(name: &str, out: &mut Vec<Item>) {
    let mut effects = |channel: u8, names: &str| walk(&json!({"label": "Effect", "type": "dropdown", "content": ["", channel, 2], "options": names.split('|').collect::<Vec<_>>()}), "Lighting", out);
    if matches!(name, "qmk_backlight" | "qmk_backlight_rgblight") {
        effects(1, "Off|Breathing");
    }
    if matches!(name, "qmk_rgblight" | "qmk_backlight_rgblight") {
        effects(2, GLOW);
    }
    if name == "qmk_audio" {
        for (label, value) in [("Sound", 1), ("Key click sound", 2)] {
            walk(&json!({"label": label, "type": "toggle", "content": ["", 4, value]}), "Sound", out);
        }
    }
}

/// Names of the effects at that address, if the definition gives one for the current value.
pub fn effects(items: &[Item], address: &[u8], now: u8) -> Option<Vec<Opt>> {
    items.iter().find(|i| i.address == address).and_then(|i| match &i.control {
        Control::Choice(list) if list.iter().any(|(v, _)| *v == now as u16) => Some(list.iter().map(|(v, l)| opt(*v, l.clone())).collect()),
        _ => None,
    })
}

impl Item {
    /// Value bytes: numbers over 255 and colors take two.
    fn len(&self) -> usize {
        match &self.control {
            Control::Range { max: 256.., .. } | Control::Color(_) => 2,
            _ => 1,
        }
    }
}

impl<I: Io> Via<I> {
    fn menu_value(&self, i: &Item) -> Result<Option<[u8; 2]>> {
        let at = 1 + i.address.len();
        let r = self.exchange(&[&[GET][..], &i.address].concat(), at)?;
        Ok((r[0] != UNHANDLED).then(|| [r[at], r[at + 1]]))
    }

    pub fn read_menus(&self, out: &mut Vec<Setting>) -> Result<()> {
        // Earlier protocols have no channels.
        let Some(l) = self.layout.as_ref().filter(|_| self.version >= 12) else { return Ok(()) };
        for i in l.menus.iter().filter(|i| !shared(&i.address)) {
            let Some(b) = self.menu_value(i)? else { continue };
            let raw = if i.len() == 2 { u16::from_be_bytes(b) } else { b[0] as u16 };
            let (kind, value) = match &i.control {
                Control::Range { min, max } => (Kind::Range { min: *min as f64, max: *max as f64, step: 1.0, unit: "" }, json!(raw)),
                Control::Toggle { on, .. } => (Kind::Toggle, json!(b.starts_with(on))),
                Control::Choice(list) => (Kind::Choice { options: list.iter().map(|(v, l)| opt(*v, l.clone())).collect() }, json!(raw)),
                Control::Color(at) => (Kind::Range { min: 0.0, max: 255.0, step: 1.0, unit: "" }, json!(b[*at])),
            };
            out.push(Setting { id: i.id, group: i.group, label: i.label.clone(), kind, value, help: "" });
        }
        Ok(())
    }

    /// `None` if the definition has no such setting.
    pub fn write_menu(&self, id: &str, v: &Value) -> Option<Result<()>> {
        let i = self.layout.as_ref()?.menus.iter().find(|i| i.id == id && !shared(&i.address))?;
        Some(self.put_menu(i, v))
    }

    fn put_menu(&self, i: &Item, v: &Value) -> Result<()> {
        let mut len = i.len();
        let mut b = match self.menu_value(i)? {
            Some(b) if self.version >= 12 => b,
            _ => return invalid("this keyboard does not have that setting"),
        };
        match &i.control {
            Control::Range { min, max } => {
                let n = number(v, *min as f64, *max as f64)?.round() as u16;
                b = if i.len() == 2 { n.to_be_bytes() } else { [n as u8, 0] };
            }
            Control::Toggle { off, on } => {
                let state = if v.as_bool().ok_or(Error::Invalid("expected true or false".into()))? { on } else { off };
                len = state.len();
                b[..len].copy_from_slice(state);
            }
            Control::Choice(list) => {
                let Some((n, _)) = list.iter().find(|(n, _)| v.as_u64() == Some(*n as u64)) else { return invalid("unknown option") };
                b[0] = u8::try_from(*n).map_err(|_| Error::Invalid("unknown option".into()))?;
            }
            Control::Color(at) => b[*at] = number(v, 0.0, 255.0)?.round() as u8,
        }
        let r = self.exchange(&[&[SET][..], &i.address, &b[..len]].concat(), 1 + i.address.len())?;
        if r[0] == UNHANDLED { Err(Error::Rejected("unsupported command".into())) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_menus() {
        let items = parse(&json!(["qmk_rgblight", "qmk_audio", "core/unknown", {"label": "Extras", "content": [{"label": "Knob", "content": [
            {"label": "Speed", "type": "range", "options": [0, 1000], "content": ["id_speed", 0, 1]},
            {"label": "Wake", "type": "toggle", "content": ["id_wake", 0, 2, 7]},
            {"label": "Mode", "type": "dropdown", "options": ["One", ["Two", 5]], "content": ["id_mode", 0, 3]},
            {"label": "Bar", "type": "color", "content": ["id_bar", 0, 4]},
            {"label": "Erase", "type": "button", "content": ["id_erase", 0, 5]},
            {"label": "Bad", "type": "range", "options": [5, 5], "content": ["id_bad", 0, 6]},
            {"label": "Bad", "type": "toggle", "content": ["id_bad", 0, 256]},
            {"label": "Bad", "type": "dropdown", "options": [5], "content": ["id_bad", 0, 7]},
            {"label": "Twice", "type": "toggle", "content": ["id_wake", 0, 2, 7]},
            {"type": "toggle"}, 5,
        ]}]}]));
        let ids: Vec<_> = items.iter().map(|i| i.id).collect();
        assert_eq!(ids, ["menu_2_2", "menu_4_1", "menu_4_2", "menu_0_1", "menu_0_2_7", "menu_0_3", "menu_0_4_hue", "menu_0_4_saturation"]);
        assert_eq!((items[3].group, &items[6].label[..], items[3].len(), items[4].len()), ("Knob", "Bar: hue", 2, 1));
        assert_eq!(effects(&items, &[2, 2], 1).unwrap()[1].label, "Solid Color");
        assert!(effects(&items, &[2, 2], 200).is_none() && effects(&items, &[3, 2], 1).is_none());
        for bad in [json!(null), json!({}), json!("x"), json!([null, [], {"content": 1}])] {
            assert_eq!(parse(&bad), []);
        }
    }
}
