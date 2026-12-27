// SPDX-FileCopyrightText: 2026 Dorennor
// SPDX-FileCopyrightText: 2026 Shawn McCool
// SPDX-FileCopyrightText: 2026 mikkeyboi
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND Apache-2.0 AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' licenses: THIRD_PARTY.md.
//! Razer Wolverine in PC mode: their onboard profiles. V3 Pro per Wolverine Tool (Apache-2.0), V3 Pro 8K PC per wolverine-ctl and V4 Pro
//! per hyprdeck-razer (both MIT).

use super::*;
use crate::{mice, razer};
use std::cell::Cell;

const VID: u16 = 0x1532;

#[derive(Clone, Copy, PartialEq)]
pub enum Gen {
    V3,
    V3Eight,
    V4,
}

pub const MODELS: [(u16, &str, Gen); 4] = [
    (0x0a4c, "Razer Wolverine V3 Pro", Gen::V3),
    (0x0a57, "Razer Wolverine V3 Pro 8K PC (wired)", Gen::V3Eight),
    (0x0a59, "Razer Wolverine V3 Pro 8K PC (receiver)", Gen::V3Eight),
    (0x0a79, "Razer Wolverine V4 Pro", Gen::V4),
];

const LEFT: u8 = 1;
const RIGHT: u8 = 2;
/// Vibration motors: the two of the grips and the two of the triggers.
const MOTORS: std::ops::RangeInclusive<u8> = 5..=8;
const LEVELS: [u8; 7] = [0, 17, 33, 50, 67, 83, 100];

/// How a setting of each stick or trigger goes, with its command and the size of the data.
#[derive(Clone, Copy)]
enum Field {
    /// Two bytes, high first, and others that stay as they are.
    DeadZone,
    /// Where the byte is.
    Percent(usize),
    Flag(usize),
}
use Field::*;

/// Id, group, name, stick or trigger, command, size and form. In V3 Pro only.
#[rustfmt::skip]
const FIELDS: [(&str, &str, &str, u8, u8, u8, Field); 18] = [
    ("stick_left_start", "Sticks", "Left stick: dead zone", LEFT, 5, 9, DeadZone),
    ("stick_right_start", "Sticks", "Right stick: dead zone", RIGHT, 5, 9, DeadZone),
    ("stick_left_slow", "Sticks", "Left stick: sensitivity while its button is held", LEFT, 2, 3, Percent(2)),
    ("stick_right_slow", "Sticks", "Right stick: sensitivity while its button is held", RIGHT, 2, 3, Percent(2)),
    ("stick_left_round", "Sticks", "Left stick: circular range", LEFT, 0x12, 3, Flag(2)),
    ("stick_right_round", "Sticks", "Right stick: circular range", RIGHT, 0x12, 3, Flag(2)),
    ("stick_left_double", "Sticks", "Left stick: avoid a double dead zone", LEFT, 5, 9, Flag(8)),
    ("stick_right_double", "Sticks", "Right stick: avoid a double dead zone", RIGHT, 5, 9, Flag(8)),
    ("trigger_left_start", "Triggers", "Left trigger: dead zone", LEFT, 0x13, 4, Percent(2)),
    ("trigger_left_end", "Triggers", "Left trigger: where it reaches the maximum", LEFT, 0x13, 4, Percent(3)),
    ("trigger_left_digital", "Triggers", "Left trigger: works as a button", LEFT, 0x15, 3, Flag(2)),
    ("trigger_left_point", "Triggers", "Left trigger: actuation point as a button", LEFT, 0x16, 4, Percent(2)),
    ("trigger_left_rapid", "Triggers", "Left trigger: Rapid Trigger as a button", LEFT, 0x16, 4, Flag(3)),
    ("trigger_right_start", "Triggers", "Right trigger: dead zone", RIGHT, 0x13, 4, Percent(2)),
    ("trigger_right_end", "Triggers", "Right trigger: where it reaches the maximum", RIGHT, 0x13, 4, Percent(3)),
    ("trigger_right_digital", "Triggers", "Right trigger: works as a button", RIGHT, 0x15, 3, Flag(2)),
    ("trigger_right_point", "Triggers", "Right trigger: actuation point as a button", RIGHT, 0x16, 4, Percent(2)),
    ("trigger_right_rapid", "Triggers", "Right trigger: Rapid Trigger as a button", RIGHT, 0x16, 4, Flag(3)),
];

const EXTRA: [(u8, &str); 7] = [(16, "M1"), (17, "M2"), (18, "M3"), (19, "M4"), (20, "M5"), (21, "M6"), (0x3d, "Share")];
/// Kinds of function.
const KEY: u8 = 2;
const MEDIA: u8 = 0x0a;
const PAD: u8 = 0x10;
/// Start of a key press in the texts of the functions.
const COMBO: &str = "0002";
const HOLD: [(u8, &str); 3] = [(55, "Sensitivity of the left stick while held"), (56, "Sensitivity of the right stick while held"), (58, "Sensitivity of both sticks while held")];

const fn effect(value: &'static str, label: &'static str, colors: u8, speed: bool) -> EffectOpt {
    EffectOpt { value, label, colors, speed, direction: false, keys: false, exact: true }
}
const EFFECTS: [EffectOpt; 3] = [effect("off", "Off", 0, false), effect("static", "Static", 1, false), effect("spectrum", "Color cycle", 0, true)];
/// The steady colors it comes with. After them go eight of the user.
const PRESETS: [[u8; 3]; 8] = [[0, 0xff, 0], [0, 0xff, 0xff], [0, 0, 0xff], [0x80, 0, 0x80], [0xff, 0, 0], [0xff, 0xa5, 0], [0xff, 0xff, 0], [0xff, 0xff, 0xff]];
const STATIC: u8 = 0x0d;
const SPECTRUM: u8 = 3;
const SPEEDS: [u8; 3] = [1, 0, 2];

fn ours(d: &DeviceInfo) -> bool {
    // The configuration is in a collection of its own, next to those of a keyboard and a mouse. Some have it in a page of the system.
    let place = d.usage_page() >= 0xff00 || matches!(d.product_id(), 0x0a59 | 0x0a79) && d.usage_page() == 1 && !matches!(d.usage(), 2 | 6 | 0x80);
    d.vendor_id() == VID && MODELS.iter().any(|m| m.0 == d.product_id()) && d.interface_number() == 1 && place
}

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    MODELS.iter().filter_map(|m| all.iter().find(|d| d.product_id() == m.0 && ours(d))).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = MODELS.iter().find(|m| m.0 == d.product_id()).ok_or(Error::Offline)?;
    // With the cable and the receiver plugged in, both are listed and only one reaches the controller.
    let mut last = Error::Offline;
    for d in all.iter().filter(|d| d.product_id() == model.0 && ours(d)) {
        let pad = Wolverine { io: open_path(api, d)?, pid: model.0, name: model.1, version: model.2, tid: Cell::new(0) };
        match pad.profile() {
            Ok(_) => return Ok(vec![Box::new(pad)]),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, &'static str, Vec<&'static str>)> {
    MODELS.iter().map(|m| {
        let own = match m.2 {
            Gen::V3 => "stick_left_start trigger_left_start vibration effect sleep",
            Gen::V3Eight => "rate",
            Gen::V4 => "vibration",
        };
        (VID, m.0, m.1, vec!["profile rate buttons battery", own])
    })
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    let m = &MODELS[i];
    Box::new(Wolverine { io: port, pid: m.0, name: m.1, version: m.2, tid: Cell::new(0) })
}

struct Wolverine<P: Port> {
    io: P,
    pid: u16,
    name: &'static str,
    version: Gen,
    tid: Cell<u8>,
}

impl<P: Port> Wolverine<P> {
    fn ask(&self, class: u8, id: u8, size: u8, args: &[u8]) -> Result<Vec<u8>> {
        let hid = |e: Error| razer::Error::Hid(match e {
            Error::Io(e) => e,
            e => e.to_string(),
        });
        // The 8K one stops answering for a second if it is asked sooner.
        let (report, gap) = if self.version == Gen::V3 { (4, 15) } else { (10, 30) };
        self.tid.set(self.tid.get() % 31 + 1);
        let send = |b: &[u8]| {
            self.io.pause(gap);
            self.io.feature(&[&[report], &b[1..]].concat()).map_err(hid)
        };
        let get = |b: &mut [u8]| {
            self.io.pause(gap);
            b[0] = report;
            self.io.get_feature(b).map_err(hid)
        };
        Ok(razer::exchange(send, get, self.tid.get(), class, id, size, args)?)
    }

    /// The answer has to start with what was asked about.
    fn get(&self, class: u8, id: u8, size: u8, args: &[u8]) -> Result<Vec<u8>> {
        let r = self.ask(class, id | 0x80, size, args)?;
        if r.starts_with(args) { Ok(r) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn profile(&self) -> Result<u8> {
        match self.ask(5, 0x84, 1, &[])?[0] {
            0 => Err(Error::Rejected("unknown response".into())),
            p => Ok(p),
        }
    }

    /// Those in a list: how many and which ones.
    fn ids(&self, class: u8, id: u8) -> Result<Vec<u8>> {
        let r = self.ask(class, id, 80, &[])?;
        Ok(r[1..].iter().take(r[0] as usize).copied().collect())
    }

    /// The controller tells which receiver it goes through, if it does.
    fn on_receiver(&self) -> bool {
        self.version == Gen::V3 && self.ask(0, 0x93, 4, &[]).is_ok()
    }

    fn rates(&self) -> &'static [(u16, u8)] {
        match self.version {
            Gen::V3 => &[(250, 4), (1000, 1)],
            _ => &[(250, 32), (500, 16), (1000, 8), (2000, 4), (4000, 2), (8000, 1)],
        }
    }
    fn rate_command(&self) -> u8 {
        if self.version == Gen::V3 { 0x0e } else { 0x40 }
    }
    fn assignment_size(&self) -> u8 {
        if self.version == Gen::V3 { 80 } else { 10 }
    }

    /// What the 8K does not take as an empty function, it takes as a button of the controller with no number.
    fn off(&self) -> u32 {
        if self.version == Gen::V3Eight { (PAD as u32) << 16 } else { 0 }
    }

    fn actions(&self) -> Vec<Action> {
        const TARGETS: [(&str, u8); 16] = [
            ("A", 32), ("B", 33), ("X", 34), ("Y", 35), ("LB", 36), ("RB", 37), ("LT", 38), ("RT", 39), ("L3", 40), ("R3", 41), ("↑", 44), ("↓", 45), ("←", 46), ("→", 47), ("View", 52), ("Menu", 53),
        ];
        let pad = |id: u8| (PAD as u32) << 16 | (id as u32) << 8;
        let mut out = vec![action("Special", "Off", self.off())];
        if self.version == Gen::V4 {
            out.push(action("Special", "Default", pad(0)));
        }
        out.extend(TARGETS.iter().map(|(l, c)| action("Buttons", l, pad(*c))));
        if self.version == Gen::V3 {
            out.extend(HOLD.iter().map(|(c, l)| action("Sticks", l, pad(*c))));
            for (l, u) in [("Volume up", 0xe9u8), ("Volume down", 0xea), ("Mute", 0xe2), ("Play/pause", 0xcd), ("Next track", 0xb5), ("Previous track", 0xb6), ("Stop", 0xb7)] {
                out.push(action("Media", l, (MEDIA as u32) << 16 | (u as u32) << 8));
            }
        }
        out.extend(mice::key_actions(KEY as u16));
        out
    }

    fn assignment(&self, profile: u8, button: u8) -> Result<u32> {
        let r = self.get(2, 0x0c, self.assignment_size(), &[profile, button, 0])?;
        let bytes = match (r[3], r[4]) {
            (0, 0) => [0, 0, 0],
            // On the V3 Pro, a button that sends its own number does nothing.
            (PAD, 1) if self.version == Gen::V3 && r[5] == button => [0, 0, 0],
            (PAD, 1) => [PAD, r[5], 0],
            // A modifier on its own goes as a key.
            (KEY, 2) if r[5] == 0 && r[6] >= 0xe0 && r[6] < 0xe8 => [KEY, 1 << (r[6] - 0xe0), 0],
            (kind @ (KEY | MEDIA), 2) => [kind, r[5], r[6]],
            // One that does not exist.
            _ => [0xff; 3],
        };
        Ok(u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]))
    }

    fn assign(&self, profile: u8, button: u8, code: u32) -> Result<()> {
        let [_, kind, a, b] = code.to_be_bytes();
        let data = match (kind, a, b) {
            (KEY, mods, 0) if mods.is_power_of_two() => [2, 0, 0xe0 + mods.trailing_zeros() as u8],
            (KEY, _, 0) => return invalid("choose a key besides the modifiers"),
            (KEY | MEDIA, ..) => [2, a, b],
            (PAD, ..) => [1, a, 0],
            _ => [0, 0, 0],
        };
        self.ask(2, 0x0c, self.assignment_size(), &[profile, button, 0, kind, data[0], data[1], data[2]]).map(drop)
    }

    fn buttons(&self, profile: u8) -> Result<Setting> {
        let there = self.ids(2, 0x84)?;
        let row: Vec<_> = EXTRA.iter().copied().filter(|b| there.contains(&b.0)).collect();
        if row.is_empty() {
            return Err(Error::Rejected("unknown response".into()));
        }
        let now = row.iter().map(|b| Ok((b.0, self.assignment(profile, b.0)?))).collect::<Result<Vec<_>>>()?;
        let actions = self.actions();
        let known = |c: &u32| mice::offered(&actions, COMBO, &mice::text(*c));
        let value = |id| now.iter().find(|n| n.0 == id).map(|n| n.1).filter(known);
        Ok(assignments(&[&row], actions.clone(), COMBO, value))
    }

    fn light(&self, profile: u8) -> Result<Value> {
        let r = self.get(0x0f, 2, 80, &[profile, 0])?;
        Ok(match r[2] {
            0 => json!({ "effect": "off" }),
            SPECTRUM => json!({ "effect": "spectrum", "speed": SPEEDS.iter().position(|s| *s == r[4]).map_or(2, |i| i + 1) }),
            STATIC => {
                let (index, palette) = self.palette(profile)?;
                PRESETS.iter().chain(&palette).nth(index as usize).map_or(Value::Null, |c| json!({ "effect": "static", "colors": [hex(c)] }))
            }
            _ => Value::Null,
        })
    }

    /// The color in use and the eight of the user. It only says them if asked like this.
    fn palette(&self, profile: u8) -> Result<(u8, Vec<[u8; 3]>)> {
        let r = self.ask(0x0f, 0x82, 80, &[profile, 0, STATIC, 0, 1])?;
        if r[..3] != [profile, 0, STATIC] || r[5] > 8 {
            return Err(Error::Rejected("unknown response".into()));
        }
        Ok((r[3], r[6..6 + 3 * r[5] as usize].chunks(3).map(|c| [c[0], c[1], c[2]]).collect()))
    }

    fn set_light(&self, profile: u8, v: &Value) -> Result<()> {
        let (id, colors) = look(&EFFECTS, v)?;
        if !matches!(self.get(0x0f, 2, 80, &[profile, 0])?[2], 0 | SPECTRUM | STATIC) {
            return invalid(OTHERS);
        }
        let data = match id {
            "static" => {
                // The first one of the user. The rest stay.
                let mut palette = self.palette(profile)?.1;
                palette.resize(8, [0xff; 3]);
                palette[0] = colors[0];
                [&[STATIC, 8, 1, 8][..], &palette.concat()].concat()
            }
            "spectrum" => vec![SPECTRUM, 0, pace(v, SPEEDS)?, 0],
            _ => vec![0; 4],
        };
        self.ask(0x0f, 2, 80, &[&[profile, 0][..], &data].concat()).map(drop)
    }
}

impl<P: Port> Driver for Wolverine<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.pid)
    }
    fn name(&self) -> String {
        self.name.into()
    }
    fn category(&self) -> &'static str {
        CATEGORY
    }
    fn stored(&self, _: &str) -> bool {
        true
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }
    fn per_profile(&self, id: &str) -> bool {
        !matches!(id, "battery" | "sleep")
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let p = self.profile()?;
        let mut all = self.ids(5, 0x81)?;
        if !all.contains(&p) {
            all = vec![p];
        }
        let options = all.into_iter().map(|n| opt(n, n.to_string())).collect();
        let mut out = vec![Setting { help: mice::OF_PROFILE, ..setting(PROFILE, mice::PROFILE, "Active profile", Kind::Choice { options }, json!(p)) }];
        let (level, charging) = (self.ask(7, 0x80, 2, &[])?[1], self.ask(7, 0x84, 2, &[])?[1]);
        out.push(setting("battery", "Information", "Battery", Kind::Info, json!(format!("{} %{}", level as u16 * 100 / 255, if matches!(charging, 1 | 4) { ", charging" } else { "" }))));
        // Through the receiver, the V3 Pro always goes at 250.
        if !self.on_receiver() {
            let code = self.get(0, self.rate_command(), 2, &[p])?[1];
            let options = self.rates().iter().map(|r| opt(r.0, format!("{} Hz", r.0))).collect();
            let now = self.rates().iter().find(|r| r.1 == code).map_or(Value::Null, |r| json!(r.0));
            out.push(setting("rate", "Performance", "Polling rate", Kind::Choice { options }, now));
        }
        out.push(self.buttons(p)?);
        if self.version == Gen::V3 {
            for (id, group, label, part, command, size, form) in FIELDS {
                let r = self.get(0x0c, command, size, &[p, part])?;
                out.push(match form {
                    DeadZone => percent(id, group, label, json!(u16::from_be_bytes([r[2], r[3]]).min(100))),
                    Percent(at) => percent(id, group, label, json!(r[at].min(100))),
                    Flag(at) => setting(id, group, label, Kind::Toggle, json!(r[at] != 0)),
                });
            }
        }
        if self.version != Gen::V3Eight {
            let now = self.get(0x0c, 6, 3, &[p, *MOTORS.start()])?[2];
            let options = LEVELS.iter().map(|l| opt(*l, if *l == 0 { "Off".into() } else { format!("{l} %") })).collect();
            out.push(setting("vibration", "Vibration", "Vibration", Kind::Choice { options }, if LEVELS.contains(&now) { json!(now) } else { Value::Null }));
        }
        if self.version == Gen::V3 {
            let s = self.ask(7, 0x83, 2, &[])?;
            out.push(setting("sleep", "Power", "Sleep when idle after", Kind::Range { min: 1.0, max: 240.0, step: 1.0, unit: "min" }, json!((u16::from_le_bytes([s[0], s[1]]) / 60).clamp(1, 240))));
            out.push(setting("effect", "Lighting", "Effect", Kind::Effect { options: EFFECTS.to_vec(), keys: vec![] }, self.light(p)?));
            out.push(percent("brightness", "Lighting", "Brightness", json!((self.get(0x0f, 4, 3, &[p, 0])?[2] as f64 / 2.55).round())));
        }
        Ok(out)
    }

    fn read_battery(&mut self, last: &[Setting]) -> Result<Option<Vec<Setting>>> {
        let p = self.profile()?;
        let (level, charging) = (self.ask(7, 0x80, 2, &[])?[1], self.ask(7, 0x84, 2, &[])?[1]);
        let level = format!("{} %{}", level as u16 * 100 / 255, if matches!(charging, 1 | 4) { ", charging" } else { "" });
        Ok(recharged(last, [(PROFILE, json!(p)), ("battery", json!(level))]))
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let p = self.profile()?;
        if self.version == Gen::V3 && let Some((.., part, command, size, form)) = FIELDS.iter().find(|f| f.0 == id) {
            let mut r = self.get(0x0c, *command, *size, &[p, *part])?;
            match form {
                DeadZone => r[2..4].copy_from_slice(&[0, number(v, 0.0, 100.0)?.round() as u8]),
                Percent(at) => r[*at] = number(v, 0.0, 100.0)?.round() as u8,
                Flag(at) => r[*at] = toggle(v)? as u8,
            }
            if *command == 0x13 && r[2] >= r[3] {
                return invalid("the start must be below the end");
            }
            return self.ask(0x0c, *command, *size, &r[..*size as usize]).map(drop);
        }
        match id {
            PROFILE => {
                let Some(n) = self.ids(5, 0x81)?.into_iter().find(|n| *v == json!(n)) else { return invalid("unknown profile") };
                self.ask(5, 4, 1, &[n]).map(drop)
            }
            "rate" if !self.on_receiver() => {
                let Some((_, code)) = self.rates().iter().find(|r| *v == json!(r.0)) else { return invalid("unknown polling rate") };
                self.ask(0, self.rate_command(), 2, &[p, *code]).map(drop)
            }
            BUTTONS => {
                for (_, n, code) in mice::changes(&self.buttons(p)?, v)? {
                    self.assign(p, n as u8 + 1, code)?;
                }
                Ok(())
            }
            "vibration" if self.version != Gen::V3Eight => {
                let Some(level) = LEVELS.iter().find(|l| *v == json!(l)) else { return invalid("unknown value") };
                MOTORS.into_iter().try_for_each(|m| self.ask(0x0c, 6, 3, &[p, m, *level]).map(drop))
            }
            "sleep" if self.version == Gen::V3 => {
                let [lo, hi] = ((number(v, 1.0, 240.0)?.round() * 60.0) as u16).to_le_bytes();
                self.ask(7, 3, 2, &[lo, hi]).map(drop)
            }
            "effect" if self.version == Gen::V3 => self.set_light(p, v),
            "brightness" if self.version == Gen::V3 => self.ask(0x0f, 4, 3, &[p, 0, (number(v, 0.0, 100.0)? * 2.55).round() as u8]).map(drop),
            _ => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::BTreeMap};

    struct State {
        report: u8,
        profile: u8,
        /// Answers, by class, command and first data. What is written goes to the same place.
        data: BTreeMap<(u8, u8, Vec<u8>), Vec<u8>>,
        last: Vec<u8>,
        sent: Vec<Vec<u8>>,
        asked: usize,
        status: u8,
    }
    struct Fake(RefCell<State>);

    /// How much of the data says what it is about.
    fn about(class: u8, id: u8) -> usize {
        match (class, id) {
            (2, 0x0c) => 3,
            (0x0c, 0x17) | (0, 0x0e | 0x40) => 1,
            (0x0c, _) | (0x0f, _) => 2,
            _ => 0,
        }
    }

    impl Port for &Fake {
        fn feature(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (91, s.report));
            assert!(d[2] > 0 && d[2] < 32 && d[89] == d[3..89].iter().fold(0, |a, b| a ^ b));
            let (size, class, id) = (d[6] as usize, d[7], d[8]);
            let args = d[9..9 + size].to_vec();
            s.asked += 1;
            let mut r = d.to_vec();
            r[1] = s.status;
            if (class, id & 0x7f) == (5, 4) {
                if id & 0x80 == 0 {
                    s.profile = args[0];
                }
                r[9] = s.profile;
            } else {
                let mut key = (class, id & 0x7f, args[..about(class, id & 0x7f)].to_vec());
                // The colors of the user are kept with any effect.
                if (class, id & 0x7f) == (0x0f, 2) && args.get(2) == Some(&STATIC) {
                    if id & 0x80 == 0 {
                        s.data.insert((0x0f, 0x7e, args[..2].to_vec()), args.clone());
                    } else if s.data.contains_key(&(0x0f, 0x7e, args[..2].to_vec())) {
                        key.1 = 0x7e;
                    }
                }
                if id & 0x80 == 0 {
                    s.data.insert(key, args);
                } else if let Some(v) = s.data.get(&key) {
                    r[9..9 + v.len()].copy_from_slice(v);
                } else {
                    r[1] = 5;
                }
            }
            if id & 0x80 == 0 {
                s.sent.push(d[6..9 + size].to_vec());
            }
            r[89] = r[3..89].iter().fold(0, |a, b| a ^ b);
            s.last = r;
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let s = self.0.borrow();
            assert_eq!((b.len(), b[0]), (91, s.report));
            b.copy_from_slice(&s.last);
            Ok(91)
        }
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn bytes(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn fake(version: Gen, answers: &[(u8, u8, &str)]) -> Fake {
        let data = answers.iter().map(|(class, id, r)| {
            let r = bytes(r);
            ((*class, *id, r[..about(*class, *id)].to_vec()), r)
        });
        Fake(RefCell::new(State { report: if version == Gen::V3 { 4 } else { 10 }, profile: 1, data: data.collect(), last: vec![], sent: vec![], asked: 0, status: 2 }))
    }

    fn pad(f: &Fake, i: usize) -> Wolverine<&Fake> {
        Wolverine { io: f, pid: MODELS[i].0, name: MODELS[i].1, version: MODELS[i].2, tid: Cell::new(0) }
    }

    /// What the source read from its first profile, over the cable.
    fn v3() -> Fake {
        fake(Gen::V3, &[
            (5, 1, "0401020304"), (7, 0, "00ff"), (7, 4, "0001"), (7, 3, "8403"), (0, 0x0e, "0101"), (2, 4, "06101112131415"),
            (0x0c, 2, "010132"), (0x0c, 5, "010100070000000001"), (0x0c, 0x12, "010100"), (0x0c, 0x15, "010100"), (0x0c, 0x13, "01010064"), (0x0c, 0x16, "01010a00"),
            (0x0c, 2, "010232"), (0x0c, 5, "010200070000000001"), (0x0c, 0x12, "010200"), (0x0c, 0x15, "010200"), (0x0c, 0x13, "01020064"), (0x0c, 0x16, "01020a00"),
            (0x0c, 6, "010543"), (0x0f, 4, "01003f"), (0x0f, 2, "01000d00000800ff0000ffff0000ff800080ff0000ffa500ffff00ffffff"),
            (2, 0x0c, "0110001001220000"), (2, 0x0c, "0111001001230000"), (2, 0x0c, "01120010012c0000"), (2, 0x0c, "0113001001210000"), (2, 0x0c, "0114000202061e00"), (2, 0x0c, "0115001001150000"),
        ])
    }

    /// The same in all of its profiles.
    fn everywhere(f: Fake) -> Fake {
        let own: Vec<_> = f.0.borrow().data.iter().filter(|((_, _, about), _)| !about.is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect();
        for (p, ((class, id, mut about), mut v)) in (2..5).flat_map(|p| own.clone().into_iter().map(move |o| (p, o))) {
            (about[0], v[0]) = (p, p);
            f.0.borrow_mut().data.insert((class, id, about), v);
        }
        f
    }

    #[test]
    fn on_a_bad_day() {
        fn memory(f: &Fake) -> Vec<u8> {
            let s = f.0.borrow();
            s.data.values().flatten().copied().chain([s.profile]).collect()
        }
        let v3 = || {
            let f = everywhere(v3());
            for p in 1..5 {
                let s = &mut *f.0.borrow_mut();
                s.data.extend((5..9).map(|m| ((0x0c, 6, vec![p, m]), vec![p, m, 0x43])));
                s.data.insert((0x0f, 0x7e, vec![p, 0]), s.data[&(0x0f, 2, vec![p, 0])].clone());
            }
            f
        };
        crate::fuzz::contract(&mut pad(&v3(), 0), &[]);
        // Each order is an answer of its own, and the one who calls reads it back.
        let all: Vec<_> = pad(&v3(), 0).read().unwrap().iter().map(|s| s.id).collect();
        crate::fuzz::ordeal(v3, |io| Box::new(Wolverine { io, pid: MODELS[0].0, name: MODELS[0].1, version: MODELS[0].2, tid: Cell::new(0) }), memory, &all);
        // An effect of another program.
        let f = v3();
        f.0.borrow_mut().data.get_mut(&(0x0f, 2, vec![1, 0])).unwrap()[2] = 9;
        assert!(matches!(pad(&f, 0).write("effect", &json!({ "effect": "off" })), Err(Error::Invalid(_))));
    }

    fn value(d: &mut dyn Driver, id: &str) -> Value {
        d.read().unwrap().into_iter().find(|s| s.id == id).unwrap_or_else(|| panic!("{id}")).value
    }

    fn sent(f: &Fake, d: &mut dyn Driver, id: &str, v: Value) -> Vec<Vec<u8>> {
        f.0.borrow_mut().sent.clear();
        d.write(id, &v).unwrap();
        std::mem::take(&mut f.0.borrow_mut().sent)
    }

    #[test]
    fn v3_pro() {
        let f = v3();
        let d = &mut pad(&f, 0);
        d.read().unwrap();
        f.0.borrow_mut().asked = 0;
        let last = d.read().unwrap();
        assert_eq!(std::mem::take(&mut f.0.borrow_mut().asked), 36);
        assert_eq!(json!(d.read_battery(&last).unwrap()), json!(last));
        assert_eq!(f.0.borrow().asked, 3);
        f.0.borrow_mut().data.insert((7, 0, vec![]), vec![0, 128]);
        assert_eq!(json!(d.read_battery(&last).unwrap()), json!(d.read().unwrap()));
        f.0.borrow_mut().data.insert((7, 0, vec![]), vec![0, 255]);
        f.0.borrow_mut().profile = 2;
        assert!(d.read_battery(&last).unwrap().is_none());
        f.0.borrow_mut().profile = 1;
        let all: BTreeMap<_, _> = d.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect();
        for (id, v) in [
            (PROFILE, json!(1)), ("battery", json!("100 %, charging")), ("rate", json!(1000)), ("stick_left_start", json!(7)), ("stick_right_slow", json!(50)), ("stick_left_double", json!(true)), ("trigger_left_end", json!(100)),
            ("trigger_right_point", json!(10)), ("vibration", json!(67)), ("sleep", json!(15)), ("brightness", json!(25.0)), ("effect", json!({ "effect": "static", "colors": ["#00ff00"] })),
        ] {
            assert_eq!(all[id], v, "{id}");
        }
        // X, Y, the pad upwards, B, Shift + Alt + 1, and one that sends itself.
        assert_eq!(all[BUTTONS], json!({ "16": {"n": "00102200"}, "17": {"n": "00102300"}, "18": {"n": "00102c00"}, "19": {"n": "00102100"}, "20": {"n": "0002061e"}, "21": {"n": "00000000"} }));
        // Size, class, command and data.
        assert_eq!(sent(&f, d, "stick_left_start", json!(12)), [[9, 0x0c, 5, 1, 1, 0, 12, 0, 0, 0, 0, 1]]);
        assert_eq!(sent(&f, d, "trigger_right_end", json!(80)), [[4, 0x0c, 0x13, 1, 2, 0, 80]]);
        assert_eq!(sent(&f, d, "trigger_left_rapid", json!(true)), [[4, 0x0c, 0x16, 1, 1, 10, 1]]);
        assert_eq!(sent(&f, d, "rate", json!(250)), [[2, 0, 0x0e, 1, 4]]);
        assert_eq!(sent(&f, d, "sleep", json!(15)), [[2, 7, 3, 0x84, 3]]);
        assert_eq!(sent(&f, d, "vibration", json!(33)), [5, 6, 7, 8].map(|m| [3, 0x0c, 6, 1, m, 33]));
        let one = |r: Vec<Vec<u8>>| r[0][..10].to_vec();
        assert_eq!(one(sent(&f, d, BUTTONS, json!({ "16": { "n": "00020009" } }))), [80, 2, 0x0c, 1, 16, 0, 2, 2, 0, 9]);
        assert_eq!(one(sent(&f, d, BUTTONS, json!({ "16": { "n": "000ae900" } }))), [80, 2, 0x0c, 1, 16, 0, 10, 2, 0xe9, 0]);
        assert_eq!(one(sent(&f, d, BUTTONS, json!({ "16": { "n": "00000000" } }))), [80, 2, 0x0c, 1, 16, 0, 0, 0, 0, 0]);
        assert_eq!(one(sent(&f, d, "effect", json!({ "effect": "spectrum", "speed": 3 }))), [80, 0x0f, 2, 1, 0, 3, 0, 2, 0, 0]);
        f.0.borrow_mut().data.insert((0x0f, 2, vec![1, 0]), bytes("01000d00000800ff0000ffff0000ff800080ff0000ffa500ffff00ffffff"));
        let r = sent(&f, d, "effect", json!({ "effect": "static", "colors": ["#102030"] }));
        assert_eq!(r[0][..15], [80, 0x0f, 2, 1, 0, 0x0d, 8, 1, 8, 0x10, 0x20, 0x30, 0, 0xff, 0xff]);
        assert_eq!(value(d, "effect")["colors"][0], "#102030");
        assert_eq!(sent(&f, d, PROFILE, json!(3)), [[1, 5, 4, 3]]);
        // The receiver only does 250.
        f.0.borrow_mut().profile = 1;
        f.0.borrow_mut().data.insert((0, 0x13, vec![]), vec![2, 0, 3, 0]);
        assert!(d.read().unwrap().iter().all(|s| s.id != "rate") && d.write("rate", &json!(1000)).is_err());
    }

    #[test]
    fn every_function() {
        for (i, own) in [(0, 20), (1, 0x3d), (3, 18)] {
            let f = if i == 0 { v3() } else { newer(i) };
            if i > 0 {
                crate::fuzz::contract(&mut pad(&everywhere(newer(i)), i), &[]);
            }
            let d = &mut pad(&f, i);
            for a in d.actions() {
                d.write(BUTTONS, &json!({ own.to_string(): { "n": a.value } })).unwrap();
                assert_eq!(value(d, BUTTONS)[own.to_string()]["n"], a.value, "{i} {a:?}");
            }
        }
    }

    fn newer(i: usize) -> Fake {
        let list = if i == 3 { "06101112131415" } else { "071011121314153d" };
        let mut all = vec![(5, 1, "0401020304"), (7, 0, "0080"), (7, 4, "0000"), (0, 0x40, "0108"), (2, 4, list), (0x0c, 6, "010532")];
        all.extend(["0110001001000000", "0111001001000000", "0112001001200000", "0113000202000400", "0114001001000000", "0115001001000000", "013d0002020c4600"].map(|r| (2, 0x0c, r)));
        fake(MODELS[i].2, &all)
    }

    #[test]
    fn newer_ones() {
        let f = newer(2);
        let d = &mut pad(&f, 2);
        assert_eq!((value(d, "rate"), value(d, "battery")), (json!(1000), json!("50 %")));
        // The button to share comes as Alt, Win and PrtSc.
        assert_eq!((&value(d, BUTTONS)["61"]["n"], &value(d, BUTTONS)["16"]["n"]), (&json!("00020c46"), &json!("00100000")));
        assert_eq!(sent(&f, d, "rate", json!(8000)), [[2, 0, 0x40, 1, 1]]);
        assert_eq!(sent(&f, d, BUTTONS, json!({ "18": { "n": "00100000" } })), [[10, 2, 0x0c, 1, 18, 0, 0x10, 1, 0, 0, 0, 0, 0]]);
        // A modifier on its own.
        assert_eq!(sent(&f, d, BUTTONS, json!({ "18": { "n": "00020200" } })), [[10, 2, 0x0c, 1, 18, 0, 2, 2, 0, 0xe1, 0, 0, 0]]);
        for id in ["vibration", "sleep", "effect", "brightness", "stick_left_start"] {
            assert!(d.write(id, &json!(50)).is_err() && d.read().unwrap().iter().all(|s| s.id != id), "{id}");
        }
        let f = newer(3);
        let d = &mut pad(&f, 3);
        assert_eq!(value(d, "vibration"), json!(50));
        assert_eq!(sent(&f, d, BUTTONS, json!({ "18": { "n": "00000000" } })), [[10, 2, 0x0c, 1, 18, 0, 0, 0, 0, 0, 0, 0, 0]]);
    }

    #[test]
    fn what_it_refuses() {
        let f = v3();
        let d = &mut pad(&f, 0);
        for (id, v) in [
            (PROFILE, json!(5)), (PROFILE, json!(null)), ("rate", json!(500)), ("stick_left_start", json!(101)), ("trigger_left_start", json!(100)), ("trigger_left_digital", json!(1)), ("vibration", json!(40)), ("sleep", json!(0)),
            (BUTTONS, json!({ "16": { "n": "00020300" } })), (BUTTONS, json!({ "16": { "n": "00103a01" } })), (BUTTONS, json!({ "32": { "n": "00102000" } })), ("effect", json!({ "effect": "static" })), ("effect", json!({ "effect": "spectrum", "speed": 4 })), ("other", json!(1)),
        ] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert!(f.0.borrow().sent.is_empty());
        // One of a kind it does not know stays.
        f.0.borrow_mut().data.insert((2, 0x0c, vec![1, 16, 0]), vec![1, 16, 0, 3, 2, 1, 1]);
        assert_eq!(value(d, BUTTONS)["16"], json!({}));
        assert!(d.write(BUTTONS, &json!({ "16": { "n": "00102000" } })).is_err());
        // Asleep.
        f.0.borrow_mut().status = 4;
        assert_eq!(d.read().unwrap_err(), Error::Offline);
    }
}
