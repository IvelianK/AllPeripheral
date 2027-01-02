// SPDX-FileCopyrightText: 2026 broroeror
// SPDX-FileCopyrightText: 2026 supernova-ctl contributors
// SPDX-FileCopyrightText: 2026 OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! GameSir Nova 2 Lite, per Deadband, and Super Nova over its receiver, per supernova-ctl and Deadband (all MIT).
//! The light of the Lite, per OpenRGB (GPL-2.0-or-later).

use super::*;
use crate::mice;

const VID: u16 = 0x3537;
#[rustfmt::skip]
const MODELS: [(u16, u16, &str); 3] = [
    (0x100f, 0xff7a, "GameSir Nova 2 Lite (wired)"),
    (0x1098, 0xff7a, "GameSir Nova 2 Lite (receiver)"),
    (0x103e, 0xffa0, "GameSir Super Nova (receiver)"),
];
const SUPER: usize = 2;

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    all.iter().filter(|d| find(d).is_some()).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn find(d: &DeviceInfo) -> Option<usize> {
    MODELS.iter().position(|m| (d.vendor_id(), d.product_id(), d.usage_page()) == (VID, m.0, m.1))
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let (d, i) = all.iter().filter(|d| d.path().to_string_lossy() == key).find_map(|d| Some((d, find(d)?))).ok_or(Error::Offline)?;
    let io = open_path(api, d)?;
    if i != SUPER {
        return Ok(vec![Box::new(Lite { io, pid: MODELS[i].0, name: MODELS[i].2 })]);
    }
    let pad = Super { io };
    pad.info()?;
    Ok(vec![Box::new(pad)])
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, &'static str, Vec<&'static str>)> {
    MODELS.iter().map(|m| (VID, m.0, m.2, vec!["battery buttons vibration_left stick_left_start trigger_left_start", "effect"]))
}

#[cfg(test)]
pub const COUNT: usize = MODELS.len();

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    if i == SUPER { Box::new(Super { io: port }) } else { Box::new(Lite { io: port, pid: MODELS[i].0, name: MODELS[i].2 }) }
}

fn answer(io: &impl Port, frame: &[u8], is: impl Fn(&[u8]) -> bool) -> Result<[u8; 65]> {
    for _ in 0..3 {
        // One that came late would pass for this one.
        drain(io)?;
        io.write(frame)?;
        // Between answers it says how the buttons are.
        for _ in 0..500 {
            let mut r = [0; 65];
            if io.read(&mut r, 300)? == 0 {
                break;
            }
            if is(&r) {
                return Ok(r);
            }
        }
    }
    Err(Error::Offline)
}

fn unsaved() -> Error {
    Error::Rejected("it did not save the change".into())
}

fn unknown() -> Error {
    Error::Rejected("unknown response".into())
}

fn charge(level: u8) -> Option<Setting> {
    let text = match level {
        0..=100 => format!("{level} %"),
        // It does not say how much it has.
        0xff => "Charging".into(),
        _ => return None,
    };
    Some(setting("battery", "Information", "Battery", Kind::Info, json!(text)))
}

struct Lite<P: Port> {
    io: P,
    pid: u16,
    name: &'static str,
}

const PAD: u32 = 1 << 16;
const DISABLED: u8 = 0xd2;
#[rustfmt::skip]
const LITE: [&[(u8, &str)]; 4] = [
    &[(0xbe, "LT"), (0xba, "LB"), (0xcb, "L4"), (0xcd, "R4"), (0xbb, "RB"), (0xbf, "RT")],
    &[(0xb0, "↑"), (0xb1, "↓"), (0xb2, "←"), (0xb3, "→"), (0xb4, "A"), (0xb5, "B"), (0xb7, "X"), (0xb8, "Y")],
    &[(0xc0, "L3"), (0xc1, "R3"), (0xbc, "View"), (0xbd, "Menu"), (0xd4, "Share")],
    &[],
];
/// The command of each trigger: where it starts and where it ends.
const LITE_TRIGGERS: [[u8; 2]; 2] = [[5, 7], [6, 8]];
/// The motors only have these strengths.
const STEP: f64 = 25.0;
const LITE_ROUND: [(&str, &str, &str, u8); 3] = [
    ("stick_left_round", "Sticks", "Left stick: circular range", 0x10),
    ("stick_right_round", "Sticks", "Right stick: circular range", 0x11),
    ("stick_swap", "Sticks", "Swap the left stick and the directional pad", 4),
];
/// The light cannot be read back.
const LITE_LIGHT: [EffectOpt; 2] = [effect("off", "Off", false), EffectOpt { colors: 1, ..effect("static", "Static", false) }];
const LITE_HAIR: [(&str, &str); 2] = [("trigger_left_quick", "Left trigger: hair trigger"), ("trigger_right_quick", "Right trigger: hair trigger")];

impl<P: Port> Lite<P> {
    /// The command, whose last byte is the sum of the others. `is`: how the answer starts, and where it says whose it is.
    fn ask(&self, command: &[u8], is: &[(usize, u8)]) -> Result<[u8; 65]> {
        let mut b = [&[0], command, &[command.iter().fold(0, |n: u8, b| n.wrapping_add(*b))]].concat();
        b.resize(65, 0);
        answer(&self.io, &b, |r| is.iter().all(|(i, v)| r[*i] == *v))
    }

    fn put(&self, command: &[u8]) -> Result<()> {
        let mut b = [&[0], command, &[command.iter().fold(0, |n: u8, b| n.wrapping_add(*b))]].concat();
        b.resize(65, 0);
        self.io.write(&b)?;
        self.io.pause(30);
        Ok(())
    }

    fn vibration(&self) -> Result<[u8; 2]> {
        let r = self.ask(&[0x25, 1, 13, 0, 0, 0, 0, 0, 0, 0, 0, 0], &[(0, 0x25), (1, 1), (3, 0)])?;
        Ok([r[4], r[8]])
    }

    /// One value of a group: 7 the triggers and 23h the rest.
    fn value(&self, group: u8, sub: u8) -> Result<u8> {
        Ok(self.ask(&[group, sub, 6, 0, 0], &[(0, group), (1, sub), (3, 0)])?[4])
    }

    fn set_value(&self, group: u8, sub: u8, v: u8) -> Result<()> {
        self.put(&[group, sub, 6, 1, v])?;
        if self.value(group, sub)? == v { Ok(()) } else { Err(unsaved()) }
    }

    /// 1 on, 2 off.
    fn hair(&self) -> Result<[u8; 2]> {
        let r = self.ask(&[0x21, 0, 0, 0], &[(0, 0x21), (1, 0)])?;
        Ok([r[2], r[3]])
    }

    /// Start, least output, three points of the curve, end, most output and the curve.
    fn stick(&self, i: usize) -> Result<[u8; 12]> {
        let n = i as u8 + 1;
        let r = self.ask(&[&[0xf0, 0, 17, n][..], &[0; 12]].concat(), &[(0, 0xf0), (1, 0), (3, n)])?;
        Ok(r[4..16].try_into().unwrap())
    }

    fn function(&self, button: u8) -> Result<u32> {
        let r = self.ask(&[0xf1, 0, 9, button, 0, 0, 0, 0], &[(0, 0xf1), (1, 0), (3, button)])?;
        Ok(if r[4] == 0 || r[5] == 0 || r[5] == button { 0 } else { PAD | (r[4] as u32 - 1) << 8 | r[5] as u32 })
    }

    fn assignments(&self) -> Result<Setting> {
        let mut now = std::collections::BTreeMap::new();
        for b in LITE.iter().copied().flatten() {
            now.insert(b.0, self.function(b.0)?);
        }
        let actions = [action("Special", "Default", 0), action("Special", "Off", PAD | DISABLED as u32)];
        // The ones on its back are not known to be a function.
        let pads = LITE.iter().copied().flatten().filter(|b| !matches!(b.0, 0xcb | 0xcd)).map(|b| action("Buttons", b.1, PAD | b.0 as u32));
        Ok(assignments(&LITE, actions.into_iter().chain(pads).collect(), "none", |id| now.get(&id).copied()))
    }
}

impl<P: Port> Driver for Lite<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.pid)
    }
    fn name(&self) -> String {
        self.name.into()
    }
    fn category(&self) -> &'static str {
        CATEGORY
    }
    fn stored(&self, id: &str) -> bool {
        id != "effect"
    }
    fn fit(&self, id: &str, v: &Value) -> Value {
        if id == BUTTONS { itself(v) } else { v.clone() }
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        // The question does not carry the sum.
        let mut b = [0; 65];
        b[1..3].copy_from_slice(&[1, 1]);
        let info = answer(&self.io, &b, |r| r[0] == 1 && r[1] != 0)?;
        let mut out: Vec<_> = charge(info[18]).into_iter().collect();
        out.push(self.assignments()?);
        for (i, (ids, labels, group)) in ZONES[..2].iter().enumerate() {
            let s = self.stick(i)?;
            out.extend([0, 8, 1].iter().enumerate().map(|(n, at)| percent(ids[n], group, labels[n], json!(s[*at].min(100)))));
        }
        for (id, group, label, sub) in LITE_ROUND {
            let on = self.value(0x23, sub)?;
            out.push(setting(id, group, label, Kind::Toggle, json!((on == 0) != (sub == 4))));
        }
        for i in 0..2 {
            let (ids, labels, group) = ZONES[2 + i];
            for n in 0..2 {
                out.push(percent(ids[n], group, labels[n], json!(self.value(7, LITE_TRIGGERS[i][n])?.min(100))));
            }
        }
        let hair = self.hair()?;
        out.extend((0..2).map(|i| setting(LITE_HAIR[i].0, "Triggers", LITE_HAIR[i].1, Kind::Toggle, json!(hair[i] == 1))));
        let v = self.vibration()?;
        out.extend((0..2).map(|i| setting(MOTORS[i].0, "Vibration", MOTORS[i].1, Kind::Range { min: 0.0, max: 100.0, step: STEP, unit: "%" }, json!(v[i].min(100)))));
        out.push(setting("effect", "Lighting", "Effect", Kind::Effect { options: LITE_LIGHT.to_vec(), keys: vec![] }, Value::Null));
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if id == BUTTONS {
            return mice::changes(&self.assignments()?, v)?.into_iter().try_for_each(|(_, n, code)| {
                let b = n as u8 + 1;
                let to = code as u8;
                self.put(&if to == 0 || to == b { [0xf1, 2, 9, b, 0, 0, 0, 0] } else { [0xf1, 1, 9, b, 1, to, 0, 0] })?;
                if self.function(b)? == if to == b { 0 } else { code } { Ok(()) } else { Err(unsaved()) }
            });
        }
        if let Some((zone, n)) = zone(id) {
            let new = number(v, 0.0, 100.0)?.round() as u8;
            if zone < 2 {
                let mut s = self.stick(zone)?;
                if s[0] >= s[8] || s[..10].iter().any(|v| *v > 100) {
                    return Err(unknown());
                }
                s[[0, 8, 1][n]] = new;
                if s[0] >= s[8] {
                    return invalid("the start must be below the end");
                }
                self.put(&[&[0xf0, 1, 17, zone as u8 + 1][..], &s].concat())?;
                return if self.stick(zone)? == s { Ok(()) } else { Err(unsaved()) };
            }
            let subs = LITE_TRIGGERS[zone - 2];
            if n > 1 {
                return invalid("unknown setting");
            }
            let (old, other) = (self.value(7, subs[n])?, self.value(7, subs[1 - n])?);
            if old == other || old.max(other) > 100 {
                return Err(unknown());
            }
            if n == 0 && new >= other || n == 1 && new <= other {
                return invalid("the start must be below the end");
            }
            return self.set_value(7, subs[n], new);
        }
        if let Some((.., sub)) = LITE_ROUND.iter().find(|r| r.0 == id) {
            let new = toggle(v)? == (*sub == 4);
            if self.value(0x23, *sub)? > 1 {
                return Err(unknown());
            }
            return self.set_value(0x23, *sub, new as u8);
        }
        if let Some(i) = LITE_HAIR.iter().position(|h| h.0 == id) {
            let on = toggle(v)?;
            let mut hair = self.hair()?;
            if hair.iter().any(|h| !(1..=2).contains(h)) {
                return Err(unknown());
            }
            hair[i] = if on { 1 } else { 2 };
            self.put(&[0x21, 1, hair[0], hair[1]])?;
            return if self.hair()? == hair { Ok(()) } else { Err(unsaved()) };
        }
        if let Some(i) = MOTORS.iter().position(|m| m.0 == id) {
            let new = (number(v, 0.0, 100.0)? / STEP).round() * STEP;
            let mut both = self.vibration()?;
            if both.iter().any(|v| *v > 100) {
                return Err(unknown());
            }
            both[i] = new as u8;
            self.put(&[0x25, 1, 13, 1, both[0], 3, 0, 0, both[1], 3, 0, 0])?;
            return if self.vibration()? == both { Ok(()) } else { Err(unsaved()) };
        }
        if id == "effect" {
            let [r, g, b] = look(&LITE_LIGHT, v)?.1.first().copied().unwrap_or_default();
            return self.put(&[5, 8, 10, 1, 3, r, g, b, 0]);
        }
        invalid("unknown setting")
    }
}

struct Super<P: Port> {
    io: P,
}

/// The receiver is the same one as that of another model.
const KIND: u8 = 3;
/// Two blocks for each stick, one for each trigger and one for each button. The one that writes comes right before.
const STICK: [u8; 2] = [2, 2];
const STICK_MAP: [u8; 2] = [2, 4];
const TRIGGER: [u8; 2] = [3, 2];
const BUTTON: [u8; 2] = [5, 2];
const VIBRATION: [u8; 2] = [6, 2];
const LIGHT: [u8; 2] = [7, 2];
const COLOR: [u8; 2] = [7, 4];
const PANEL: u8 = 4;

/// One more than its code, because there is no button zero.
#[rustfmt::skip]
const SUPER_ROWS: [&[(u8, &str)]; 3] = [
    &[(6, "LT"), (5, "LB"), (0x25, "L4"), (0x26, "R4"), (8, "RB"), (9, "RT")],
    &[(15, "↑"), (16, "↓"), (13, "←"), (14, "→"), (2, "A"), (1, "B"), (4, "X"), (3, "Y")],
    &[(7, "L3"), (10, "R3"), (11, "View"), (12, "Menu"), (0x2e, "Share")],
];
/// Keys: 2, how many codes, modifiers and key.
const COMBO: &str = "0002";
#[rustfmt::skip]
const OTHERS: [(&str, &str, u32); 15] = [
    ("Mouse", "Left click", 0x03_0001), ("Mouse", "Right click", 0x03_0002), ("Mouse", "Middle click", 0x03_0004), ("Mouse", "Forward", 0x03_0008), ("Mouse", "Back", 0x03_0010),
    ("Mouse", "Scroll up", 0x03_0100), ("Mouse", "Scroll down", 0x03_ff00),
    ("Media", "Mute", 0x04_0001), ("Media", "Volume down", 0x04_0002), ("Media", "Volume up", 0x04_0004), ("Media", "Mute microphone", 0x04_0008), ("Media", "Play/pause", 0x04_0010),
    ("Media", "Previous track", 0x04_0020), ("Media", "Stop", 0x04_0040), ("Media", "Next track", 0x04_0080),
];
const NOTHING: u32 = 0x0100_0000;
const UNKNOWN: u32 = 0xffff_ffff;

const fn effect(value: &'static str, label: &'static str, speed: bool) -> EffectOpt {
    EffectOpt { value, label, colors: 0, speed, direction: false, keys: false, exact: true }
}
/// In the order of their codes.
#[rustfmt::skip]
const EFFECTS: [EffectOpt; 6] = [
    effect("off", "Off", false), effect("static", "Static", false), effect("breathing", "Breathing", true), effect("colorful", "Colorful", true), effect("spectrum", "Rainbow", true), effect("radar", "Radar", true),
];
const PANEL_COLOR: [EffectOpt; 1] = [EffectOpt { colors: 1, ..effect("static", "Static", false) }];
const SPEEDS: [u8; 3] = [20, 50, 80];
const HAIR: [&str; 3] = ["Off", "Adaptive", "Fixed"];
#[rustfmt::skip]
const INVERT: [(&str, &str, u8, usize); 4] = [
    ("stick_left_invert_x", "Left stick: invert horizontally", 0, 4), ("stick_left_invert_y", "Left stick: invert vertically", 0, 5),
    ("stick_right_invert_x", "Right stick: invert horizontally", 1, 4), ("stick_right_invert_y", "Right stick: invert vertically", 1, 5),
];
const ROUND: [(&str, &str); 2] = [("stick_left_round", "Left stick: circular range"), ("stick_right_round", "Right stick: circular range")];
const HAIRS: [(&str, &str); 2] = [("trigger_left_hair", "Left trigger: hair trigger"), ("trigger_right_hair", "Right trigger: hair trigger")];

/// The brightness is that of the whole controller.
fn panel(h: u8, s: u8) -> [u8; 3] {
    rgb(((h as u32 * 360 + 127) / 255) as u16, s, 100)
}

fn known(button: u8, b: &[u8]) -> u32 {
    match (b[10], b[11], &b[12..16]) {
        (0, 0, _) => NOTHING,
        (1, 1, [c, ..]) if *c == button => 0,
        (1, 1, [c, ..]) => PAD | (*c as u32 + 1),
        (2, 2, [mods, key, ..]) => 2 << 16 | (*mods as u32) << 8 | *key as u32,
        (kind @ (3 | 4), 4, [0, 0, wheel, bits]) => (kind as u32) << 16 | (*wheel as u32) << 8 | *bits as u32,
        _ => UNKNOWN,
    }
}

fn become_of(button: u8, code: u32) -> [u8; 6] {
    let [_, kind, a, b] = code.to_be_bytes();
    match kind {
        _ if code == NOTHING => [0; 6],
        0 => [1, 1, button, 0, 0, 0],
        1 => [1, 1, b - 1, 0, 0, 0],
        2 => [2, 2, a, b, 0, 0],
        _ => [kind, 4, 0, 0, a, b],
    }
}

/// Start, least output, three points, end and most output. The points move with the ends, as in the manufacturer's program.
fn moved(p: &mut [u8], n: usize, new: u8) -> Result<()> {
    if p[0] >= p[8] || p.iter().any(|v| *v > 100) {
        return Err(unknown());
    }
    let (start, end) = (p[0] as f64, p[8] as f64);
    p[[0, 8, 1][n]] = new;
    if p[0] >= p[8] {
        return invalid("the start must be below the end");
    }
    if n < 2 {
        let (from, to) = (p[0] as f64, p[8] as f64);
        for i in [2, 4, 6] {
            p[i] = (from + (p[i] as f64 - start) * (to - from) / (end - start) + 0.5).clamp(0.0, 100.0) as u8;
        }
    }
    Ok(())
}

impl<P: Port> Super<P> {
    fn ask(&self, [group, op]: [u8; 2], data: &[u8], own: &[u8], size: usize) -> Result<Vec<u8>> {
        let mut b = [&[7, data.len() as u8 + 3, group, op], data].concat();
        b.resize(32, 0);
        let r = answer(&self.io, &b, |r| r[0] == 6 && r[1] as usize >= size + 3 && r[2..4] == [group, op] && r[4..].starts_with(own))?;
        Ok(r[4..4 + size].to_vec())
    }

    fn info(&self) -> Result<Vec<u8>> {
        let r = self.ask([10, 1], &[], &[], 11)?;
        if r[0] == KIND { Ok(r) } else { Err(Error::Rejected("the controller of that receiver is another model".into())) }
    }

    fn set(&self, op: [u8; 2], data: &[u8]) -> Result<()> {
        let status = self.ask(op, data, &[], 1)?[0];
        if status == 0 { Ok(()) } else { Err(Error::Rejected(format!("the device refused it: {status:02x}"))) }
    }

    /// Changes something of a block, and saves it if it has it.
    fn change(&self, [group, op]: [u8; 2], which: &[u8], own: &[u8], size: usize, f: impl FnOnce(&mut [u8]) -> Result<()>) -> Result<()> {
        self.info()?;
        let old = self.ask([group, op], which, own, size)?;
        let blank = |with: u8| old[own.len()..].iter().all(|b| *b == with);
        if blank(0xff) || blank(0) && matches!(group, 2 | 3) {
            return Err(unknown());
        }
        let mut new = old.clone();
        f(&mut new)?;
        if new == old {
            return Ok(());
        }
        let there = self.set([group, op - 1], &new).and_then(|()| if self.ask([group, op], which, own, size)? == new { Ok(()) } else { Err(unsaved()) });
        let done = there.clone().and_then(|()| self.set([8, 3], &[]));
        // Even if it did not say so, it can have it, and the next change would save it.
        if done.is_err() && self.set([group, op - 1], &old).is_ok() && there.is_ok() {
            let _ = self.set([8, 3], &[]);
        }
        done
    }

    fn button(&self, b: u8) -> Result<Vec<u8>> {
        let r = self.ask(BUTTON, &[0, b], &[0], 16)?;
        if r[6] == b { Ok(r) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn assignments(&self) -> Result<Setting> {
        let mut now = std::collections::BTreeMap::new();
        for (id, _) in SUPER_ROWS.iter().copied().flatten() {
            now.insert(*id, known(id - 1, &self.button(id - 1)?));
        }
        let mut actions = vec![action("Special", "Default", 0), action("Special", "Off", NOTHING)];
        actions.extend(SUPER_ROWS.iter().copied().flatten().map(|b| action("Buttons", b.1, PAD | b.0 as u32)));
        actions.extend(OTHERS.iter().map(|o| action(o.0, o.1, o.2)));
        actions.extend(mice::key_actions(2));
        let fits = |c: &u32| mice::offered(&actions, COMBO, &mice::text(*c));
        now.retain(|_, c| fits(c));
        Ok(assignments(&SUPER_ROWS, actions, COMBO, |id| now.get(&id).copied()))
    }
}

impl<P: Port> Driver for Super<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", MODELS[SUPER].0)
    }
    fn name(&self) -> String {
        MODELS[SUPER].2.into()
    }
    fn category(&self) -> &'static str {
        CATEGORY
    }
    fn stored(&self, _: &str) -> bool {
        true
    }
    fn fit(&self, id: &str, v: &Value) -> Value {
        match id {
            BUTTONS => itself(v),
            "light_panel" => tinted(v, |c| {
                let (h, s, _) = hue(c);
                panel((h * 255 / 360) as u8, s)
            }),
            _ => v.clone(),
        }
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let info = self.info()?;
        let mut out: Vec<_> = charge(info[9]).into_iter().collect();
        out.push(self.assignments()?);
        let mut zones = |i: usize, p: &[u8]| {
            let (ids, labels, group) = ZONES[i];
            out.extend([0, 8, 1].iter().enumerate().map(|(n, at)| percent(ids[n], group, labels[n], json!(p[*at].min(100)))));
        };
        let mut rest = vec![];
        for i in 0..2 {
            let s = self.ask(STICK, &[i, 0], &[i, 0], 21)?;
            zones(i as usize, &s[9..19]);
            let (id, label) = ROUND[i as usize];
            rest.push(setting(id, "Sticks", label, Kind::Toggle, json!(s[7] == 1)));
            let m = self.ask(STICK_MAP, &[i], &[i], 12)?;
            rest.extend(INVERT.iter().filter(|v| v.2 == i).map(|(id, label, _, at)| setting(id, "Sticks", label, Kind::Toggle, json!(m[*at] != 0))));
        }
        for i in 0..2 {
            let t = self.ask(TRIGGER, &[i], &[i], 16)?;
            zones(2 + i as usize, &t[4..14]);
            let (id, label) = HAIRS[i as usize];
            let options = HAIR.iter().enumerate().map(|(n, l)| opt(n, *l)).collect();
            rest.push(setting(id, "Triggers", label, Kind::Choice { options }, if t[1] < 3 { json!(t[1]) } else { Value::Null }));
        }
        out.extend(rest);
        let v = self.ask(VIBRATION, &[], &[], 6)?;
        out.extend((0..2).map(|i| percent(MOTORS[i].0, "Vibration", MOTORS[i].1, json!(v[i].min(100)))));
        let l = self.ask(LIGHT, &[], &[], 3)?;
        let speed = 1 + SPEEDS.iter().enumerate().min_by_key(|s| s.1.abs_diff(l[1])).map_or(1, |s| s.0);
        let now = EFFECTS.get(l[2] as usize).map_or(Value::Null, |e| if e.speed { json!({ "effect": e.value, "speed": speed }) } else { json!({ "effect": e.value }) });
        out.push(setting("effect", "Lighting", "Effect", Kind::Effect { options: EFFECTS.to_vec(), keys: vec![] }, now));
        out.push(percent("brightness", "Lighting", "Brightness", json!(l[0].min(100))));
        let c = self.ask(COLOR, &[PANEL], &[PANEL], 13)?;
        let color = hex(&panel(c[1], c[2]));
        out.push(setting("light_panel", "Lighting", "Color of the front", Kind::Effect { options: PANEL_COLOR.to_vec(), keys: vec![] }, json!({ "effect": "static", "colors": [color] })));
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if id == BUTTONS {
            self.info()?;
            return mice::changes(&self.assignments()?, v)?.into_iter().try_for_each(|(_, b, code)| {
                self.change(BUTTON, &[0, b as u8], &[0], 16, |r| {
                    r[10..16].copy_from_slice(&become_of(b as u8, code));
                    Ok(())
                })
            });
        }
        if let Some((zone, n)) = zone(id) {
            let new = number(v, 0.0, 100.0)?.round() as u8;
            let i = zone as u8 % 2;
            return if zone < 2 { self.change(STICK, &[i, 0], &[i, 0], 21, |b| moved(&mut b[9..19], n, new)) } else { self.change(TRIGGER, &[i], &[i], 16, |b| moved(&mut b[4..14], n, new)) };
        }
        let put = |at: usize, new: u8| move |b: &mut [u8]| {
            b[at] = new;
            Ok(())
        };
        if let Some(i) = ROUND.iter().position(|r| r.0 == id) {
            let i = i as u8;
            return self.change(STICK, &[i, 0], &[i, 0], 21, put(7, toggle(v)? as u8));
        }
        if let Some((.., i, at)) = INVERT.iter().find(|r| r.0 == id) {
            return self.change(STICK_MAP, &[*i], &[*i], 12, put(*at, toggle(v)? as u8));
        }
        if let Some(i) = HAIRS.iter().position(|r| r.0 == id) {
            let Some(new) = (0..3u8).find(|n| *v == json!(n)) else { return invalid("unknown value") };
            return self.change(TRIGGER, &[i as u8], &[i as u8], 16, put(1, new));
        }
        if let Some(i) = MOTORS.iter().position(|m| m.0 == id) {
            return self.change(VIBRATION, &[], &[], 6, put(i, number(v, 0.0, 100.0)?.round() as u8));
        }
        match id {
            "brightness" => self.change(LIGHT, &[], &[], 3, put(0, number(v, 0.0, 100.0)?.round() as u8)),
            "effect" => {
                let (id, _) = look(&EFFECTS, v)?;
                let speed = pace(v, SPEEDS)?;
                let i = EFFECTS.iter().position(|e| e.value == id).unwrap_or(0);
                self.change(LIGHT, &[], &[], 3, |b| {
                    if b[2] as usize >= EFFECTS.len() {
                        return invalid(super::OTHERS);
                    }
                    b[2] = i as u8;
                    if EFFECTS[i].speed {
                        b[1] = speed;
                    }
                    Ok(())
                })
            }
            "light_panel" => {
                let (_, colors) = look(&PANEL_COLOR, v)?;
                let (h, s, _) = hue(colors[0]);
                // The brightness is that of the whole controller.
                self.change(COLOR, &[PANEL], &[PANEL], 13, |b| {
                    b[1..3].copy_from_slice(&[(h * 255 / 360) as u8, s]);
                    Ok(())
                })
            }
            _ => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::{BTreeMap, VecDeque}};

    #[derive(Default)]
    struct State {
        blocks: BTreeMap<Vec<u8>, Vec<u8>>,
        out: VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
        kind: u8,
        broken: bool,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            let mut r = if d[0] == 0 { lite(s, d) } else { nova(s, d) };
            r.resize(64, 0);
            s.out.push_back([&[6, 26, 10, 3][..], &[128; 60]].concat());
            s.out.push_back(r);
            Ok(())
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            Ok(self.0.borrow_mut().out.pop_front().map_or(0, |r| {
                b[..r.len()].copy_from_slice(&r);
                r.len()
            }))
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn lite(s: &mut State, d: &[u8]) -> Vec<u8> {
        assert_eq!(d.len(), 65);
        let d = &d[1..];
        if d[..3] == [1, 1, 0] {
            // Firmware 1.82 and 60 %.
            let mut r = vec![1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0x82, 1, 0, 0, 0, 0, 4, 2];
            r.push(60);
            return r;
        }
        // Where the sum goes and whether it writes.
        let (len, write, key) = match d[0] {
            0x25 => (13, d[3] == 1, vec![0x25]),
            0x23 | 7 => (6, d[3] == 1, vec![d[0], d[1]]),
            0x21 => (5, d[1] == 1, vec![0x21]),
            5 => (10, true, vec![5]),
            0xf0 => (17, d[1] == 1, vec![0xf0, d[3]]),
            0xf1 => (9, d[1] != 0, vec![0xf1, d[3]]),
            _ => unreachable!(),
        };
        assert_eq!(d[len - 1], d[..len - 1].iter().fold(0, |n: u8, b| n.wrapping_add(*b)));
        if write {
            s.sent.push(d[..len - 1].to_vec());
            let mut kept = d[..len - 1].to_vec();
            kept[if matches!(d[0], 0x25 | 0x23 | 7) { 3 } else { 1 }] = 0;
            s.blocks.insert(key, kept);
            return d[..len].to_vec();
        }
        s.blocks[&key].clone()
    }

    fn nova(s: &mut State, d: &[u8]) -> Vec<u8> {
        assert_eq!((d.len(), d[0]), (32, 7));
        let (op, data) = ([d[2], d[3]], &d[4..d[1] as usize + 1]);
        let body = match op {
            [10, 1] => vec![s.kind, 1, 0x18, 2, 0, 0, 0, 0, 1, 0x4a, 0],
            [8, 3] => {
                s.sent.push(vec![8, 3]);
                vec![0]
            }
            [group, op] if op % 2 == 1 => {
                s.sent.push([&[group, op], data].concat());
                let own = match group {
                    5 => vec![data[0], data[6]],
                    6 => vec![],
                    7 if op == 1 => vec![],
                    2 if op == 1 => data[..2].to_vec(),
                    _ => vec![data[0]],
                };
                if !s.broken {
                    s.blocks.insert([vec![group, op + 1], own].concat(), data.to_vec());
                }
                vec![0]
            }
            [group, op] => s.blocks[&[&[group, op], data].concat()].clone(),
        };
        [&[6, body.len() as u8 + 3, d[2], d[3]], &body[..]].concat()
    }

    fn all(d: &mut dyn Driver) -> BTreeMap<&'static str, Value> {
        d.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect()
    }

    fn sent(f: &Fake, d: &mut dyn Driver, id: &str, v: Value) -> Vec<Vec<u8>> {
        f.0.borrow_mut().sent.clear();
        d.write(id, &v).unwrap();
        std::mem::take(&mut f.0.borrow_mut().sent)
    }

    fn a_lite() -> Fake {
        let f = Fake(RefCell::default());
        {
            let b = &mut f.0.borrow_mut().blocks;
            b.insert(vec![0x25], vec![0x25, 1, 13, 0, 50, 3, 0, 0, 100, 3, 0, 0]);
            for i in [1, 2] {
                b.insert(vec![0xf0, i], vec![0xf0, 0, 17, i, 5, 0, 25, 25, 50, 50, 75, 75, 100, 100, 0, 100]);
            }
            for i in [4, 0x10, 0x11] {
                b.insert(vec![0x23, i], vec![0x23, i, 6, 0, 0]);
            }
            for (i, v) in [(5, 5), (6, 5), (7, 95), (8, 95)] {
                b.insert(vec![7, i], vec![7, i, 6, 0, v]);
            }
            b.insert(vec![0x21], vec![0x21, 0, 1, 2]);
            for (id, _) in LITE.iter().copied().flatten() {
                b.insert(vec![0xf1, *id], vec![0xf1, 0, 9, *id, 1, if *id == 0xcb { 0xb4 } else { *id }, 0, 0]);
            }
        }
        f
    }

    #[test]
    fn nova_2_lite() {
        let f = a_lite();
        let d = &mut Lite { io: &f, pid: 0x100f, name: MODELS[0].2 };
        let now = all(d);
        for (id, v) in [
            ("battery", json!("60 %")), ("stick_left_start", json!(5)), ("stick_right_end", json!(100)), ("stick_left_round", json!(true)), ("stick_swap", json!(false)), ("trigger_right_end", json!(95)),
            ("trigger_left_quick", json!(true)), ("trigger_right_quick", json!(false)), ("vibration_left", json!(50)), ("vibration_right", json!(100)),
        ] {
            assert_eq!(now[id], v, "{id}");
        }
        assert_eq!((&now[BUTTONS]["203"]["n"], &now[BUTTONS]["180"]["n"]), (&json!("000100b4"), &json!("00000000")));
        assert_eq!(sent(&f, d, "vibration_left", json!(30)), [[0x25, 1, 13, 1, 25, 3, 0, 0, 100, 3, 0, 0]]);
        assert_eq!(sent(&f, d, "stick_right_start", json!(12)), [[0xf0, 1, 17, 2, 12, 0, 25, 25, 50, 50, 75, 75, 100, 100, 0, 100]]);
        assert_eq!(sent(&f, d, "stick_swap", json!(true)), [[0x23, 4, 6, 1, 1]]);
        assert_eq!(sent(&f, d, "stick_right_round", json!(false)), [[0x23, 0x11, 6, 1, 1]]);
        assert_eq!(sent(&f, d, "trigger_right_start", json!(9)), [[7, 6, 6, 1, 9]]);
        assert_eq!(sent(&f, d, "trigger_right_quick", json!(true)), [[0x21, 1, 1, 1]]);
        assert_eq!(sent(&f, d, "effect", json!({ "effect": "static", "colors": ["#010203"] })), [[5, 8, 10, 1, 3, 1, 2, 3, 0]]);
        assert_eq!(sent(&f, d, "effect", json!({ "effect": "off" })), [[5, 8, 10, 1, 3, 0, 0, 0, 0]]);
        assert_eq!(sent(&f, d, BUTTONS, json!({ "203": { "n": "000100d2" } })), [[0xf1, 1, 9, 0xcb, 1, 0xd2, 0, 0]]);
        assert_eq!(sent(&f, d, BUTTONS, json!({ "203": { "n": "00000000" } })), [[0xf1, 2, 9, 0xcb, 0, 0, 0, 0]]);
        for (id, v) in [
            ("vibration_left", json!(101)), ("stick_left_start", json!(100)), ("trigger_left_end", json!(5)), ("trigger_left_least", json!(5)), ("stick_swap", json!(1)), ("trigger_left_quick", json!(1)), ("other", json!(1)),
            (BUTTONS, json!({ "203": { "n": "000100cd" } })),
        ] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert!(f.0.borrow().sent.is_empty());
    }

    fn bytes(s: &str) -> Vec<u8> {
        s.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// Blocks of a real one, from the source.
    fn a_super() -> Fake {
        let f = Fake(RefCell::new(State { kind: 3, ..Default::default() }));
        {
            let b = &mut f.0.borrow_mut().blocks;
            for i in [0, 1] {
                for (op, more, s) in [
                    (STICK, &[0][..], "00 00 00 00 00 00 00 01 32 05 00 1e 1e 32 32 46 46 64 64 00 32"), (STICK_MAP, &[], "00 64 28 50 00 00 00 00 32 32 00 00"), (TRIGGER, &[], "00 00 0a 14 05 00 1e 1e 32 32 46 46 5f 64 00 32"),
                ] {
                    let mut v = bytes(s);
                    v[0] = i;
                    b.insert([&op[..], &[i], more].concat(), v);
                }
            }
            b.insert(VIBRATION.to_vec(), bytes("4b 4b 00 00 4b 4b"));
            b.insert(LIGHT.to_vec(), bytes("32 32 05"));
            b.insert([&COLOR[..], &[PANEL]].concat(), bytes("04 55 64 06 00 00 00 00 00 00 00 00 00"));
            for (id, _) in SUPER_ROWS.iter().copied().flatten() {
                let mut v = bytes("00 00 00 00 00 00 01 00 00 00 01 01 01 00 00 00");
                (v[6], v[12]) = (id - 1, id - 1);
                b.insert([&BUTTON[..], &[0, id - 1]].concat(), v);
            }
        }
        f
    }

    #[test]
    fn super_nova() {
        let f = a_super();
        let d = &mut Super { io: &f };
        let now = all(d);
        for (id, v) in [
            ("battery", json!("74 %")), ("stick_left_start", json!(5)), ("stick_left_round", json!(true)), ("stick_right_invert_x", json!(false)), ("trigger_left_end", json!(95)), ("trigger_left_hair", json!(0)), ("vibration_right", json!(75)),
            ("effect", json!({ "effect": "radar", "speed": 2 })), ("brightness", json!(50)), ("light_panel", json!({ "effect": "static", "colors": ["#00ff00"] })),
        ] {
            assert_eq!(now[id], v, "{id}");
        }
        assert!(now[BUTTONS].as_object().unwrap().values().all(|b| b["n"] == "00000000"));
        let save = vec![8, 3];
        assert_eq!(sent(&f, d, "vibration_left", json!(50)), [bytes("06 01 32 4b 00 00 4b 4b"), save.clone()]);
        assert_eq!(sent(&f, d, "brightness", json!(79)), [vec![7, 1, 79, 50, 5], save.clone()]);
        assert_eq!(sent(&f, d, "effect", json!({ "effect": "static" })), [vec![7, 1, 79, 50, 1], save.clone()]);
        assert_eq!(sent(&f, d, "light_panel", json!({ "effect": "static", "colors": ["#ff0000"] })), [bytes("07 03 04 00 64 06 00 00 00 00 00 00 00 00 00"), save.clone()]);
        assert_eq!(sent(&f, d, "stick_right_invert_y", json!(true)), [bytes("02 03 01 64 28 50 00 01 00 00 32 32 00 00"), save.clone()]);
        assert_eq!(sent(&f, d, "trigger_right_hair", json!(2)), [bytes("03 01 01 02 0a 14 05 00 1e 1e 32 32 46 46 5f 64 00 32"), save.clone()]);
        // The function of A and where it lands: B, Ctrl + C, wheel, media and nothing.
        for (code, s) in [("00010001", "01 01 00 00 00 00"), ("00020106", "02 02 01 06 00 00"), ("0003ff00", "03 04 00 00 ff 00"), ("00040010", "04 04 00 00 00 10"), ("01000000", "00 00 00 00 00 00"), ("00000000", "01 01 01 00 00 00")] {
            let r = sent(&f, d, BUTTONS, json!({ "2": { "n": code } }));
            assert_eq!((&r[0][..9], &r[0][12..], r.len()), (&[5, 1, 0, 0, 0, 0, 0, 0, 1][..], &bytes(s)[..], 2));
            assert_eq!(all(d)[BUTTONS]["2"]["n"], code);
        }
        for (id, v) in [("vibration_left", json!(101)), ("stick_left_start", json!(100)), ("trigger_left_hair", json!(3)), ("effect", json!({ "effect": "wave" })), ("other", json!(1)), (BUTTONS, json!({ "2": { "n": "00030100" }, "9": { "n": "00050000" } }))] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        f.0.borrow_mut().broken = true;
        assert_eq!(d.write("brightness", &json!(1)), Err(unsaved()));
        // The same receiver with another controller.
        f.0.borrow_mut().kind = 2;
        assert!(d.read().is_err() && d.write("brightness", &json!(20)).is_err());
    }

    #[test]
    fn on_a_bad_day() {
        use crate::fuzz::*;
        fn memory(f: &Fake) -> Vec<u8> {
            f.0.borrow().blocks.values().flatten().copied().collect()
        }
        fn poke(f: &Fake, mut at: usize, b: u8) {
            for v in f.0.borrow_mut().blocks.values_mut() {
                if at < v.len() {
                    return v[at] = b;
                }
                at -= v.len();
            }
        }
        /// Where each block says which one it is.
        fn heads(f: &Fake, lite: bool) -> Vec<bool> {
            let own = |k: &Vec<u8>| if lite { if k[0] == 0x21 { 2 } else { 4 } } else { k.len() - 2 + 5 * (k[0] == 5) as usize };
            f.0.borrow().blocks.iter().flat_map(|(k, v)| (0..v.len()).map(|i| i < own(k)).collect::<Vec<_>>()).collect()
        }
        fn wipe(f: &Fake, lite: bool, b: u8) {
            heads(f, lite).into_iter().enumerate().filter(|h| !h.1).for_each(|(at, _)| poke(f, at, b));
        }
        fn lite<'a, P: Port + 'a>(io: P) -> Box<dyn Driver + 'a> {
            Box::new(Lite { io, pid: 0x100f, name: MODELS[0].2 })
        }
        contract(&mut *lite(&a_lite()), &[]);
        ordeal(a_lite, |io| lite(io), memory, &[]);
        // The source always writes these two whole.
        let own: Vec<_> = heads(&a_lite(), true).into_iter().zip(a_lite().0.borrow().blocks.iter().flat_map(|(k, v)| vec![matches!(k[0], 0x25 | 0xf1); v.len()])).map(|(a, b)| a || b).collect();
        strangers(a_lite, |f| lite(f), memory, poke, |at| own[at]);
        // Without a function a button has its own, and each function is an order.
        erased(a_lite, |f| lite(f), memory, |f, b| wipe(f, true, b), &[BUTTONS, "vibration_left", "vibration_right", "stick_left_round", "stick_right_round", "stick_swap"]);
        contract(&mut Super { io: &a_super() }, &[]);
        ordeal(a_super, |io| Box::new(Super { io }), memory, &[]);
        let own = heads(&a_super(), false);
        // A function is changed whole.
        let function: Vec<_> = a_super().0.borrow().blocks.iter().flat_map(|(k, v)| (0..v.len()).map(|i| k[0] == 5 && i >= 10).collect::<Vec<_>>()).collect();
        strangers(a_super, |f| Box::new(Super { io: f }), memory, poke, |at| own[at] || function[at]);
        // Off and without strength they are zeros too.
        erased(a_super, |f| Box::new(Super { io: f }), memory, |f, b| wipe(f, false, b), &[BUTTONS, "vibration_left", "vibration_right", "effect", "brightness", "light_panel"]);
    }

    /// What the manufacturer's program sends when the start of the left stick goes from 5 to 3 and to 10, from a capture of the source.
    #[test]
    fn curve() {
        for (new, x) in [(3, [18, 52, 85]), (10, [24, 55, 86])] {
            let mut p = [5, 0, 20, 16, 53, 50, 85, 84, 100, 100];
            moved(&mut p, 0, new).unwrap();
            assert_eq!((p[0], [p[2], p[4], p[6]], p[8]), (new, x, 100));
        }
    }
}
