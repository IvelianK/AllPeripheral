// SPDX-FileCopyrightText: 2021 Kyoken
// SPDX-FileCopyrightText: 2020 Adam Honse
// SPDX-FileCopyrightText: 2023-2026 seerge and G-Helper contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! ASUS ROG and TUF: 64-byte messages. Settings from libratbag and G-Helper; effects from OpenRGB.

use super::*;

#[derive(Clone, Copy)]
pub struct Variant {
    /// Without them only the lights are known.
    pub conf: Option<Conf>,
    pub lights: Lights,
    pub link: Link,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Link {
    Usb,
    /// Same without the last byte.
    Short,
    /// Receiver of a single mouse.
    Dongle,
    /// Receiver shared by several devices, with an optional rate booster.
    Omni,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Battery {
    No,
    Percent,
    Quarters,
    /// Only the Strix Carry: quarters, with everything one or two bytes away.
    Carry,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Lift {
    No,
    Plain,
    /// The first ones keep it elsewhere.
    Old,
}

/// How the active stage is chosen.
#[derive(Clone, Copy, PartialEq)]
pub enum Pick {
    /// Only with the button of the mouse.
    No,
    FromOne,
    FromZero,
}

#[derive(Clone, Copy)]
pub struct Conf {
    pub profiles: u8,
    pub buttons: usize,
    pub dpis: usize,
    pub min: u16,
    pub max: u16,
    pub step: u16,
    /// DPI that each unit is worth.
    pub unit: u16,
    /// The active profile arrives one byte earlier.
    pub strix: bool,
    /// DPI is read separately, with both axes.
    pub xy: bool,
    pub leds: Leds,
    /// Polling and the rest stay in place even with fewer stages.
    pub fixed: bool,
    pub hz: &'static [u16],
    pub debounce: bool,
    pub battery: Battery,
    pub sleep: bool,
    /// Has a low battery warning.
    pub low: bool,
    pub lift: Lift,
    /// Largest sensor rotation and its step.
    pub turn: (i8, u8),
    /// Each stage has a color.
    pub colors: bool,
    pub sync: bool,
    pub accel: bool,
    /// The number of stages can be changed.
    pub count: bool,
    pub pick: Pick,
    /// Button codes in the order the mouse stores them; 0 is a gap.
    pub map: [&'static [u8]; 2],
}

#[derive(Clone, Copy, PartialEq)]
pub enum Leds {
    /// All lights in one response.
    Together,
    /// One response per light.
    Apart,
}

#[derive(Clone, Copy)]
pub struct Lights {
    /// 0 logo, 1 wheel, 2 base.
    pub zones: &'static [u8],
    pub modes: &'static [Mode],
    pub max: u8,
    /// Speed from slow to fast.
    pub speed: [u8; 3],
    /// Zone that receives whole-mouse effects.
    pub all: u8,
    /// Has room for a second color.
    pub two: bool,
}

/// Effect, its number and whether it covers the whole mouse.
pub type Mode = (EffectOpt, u8, bool);

const MAP: [&[u8]; 2] = [&[0xf0, 0xf1, 0xf2, 0xe4, 0xe5, 0xe6, 0xe8, 0xe9], &[]];
pub const CONF: Conf = Conf {
    profiles: 3, buttons: 8, dpis: 4, min: 100, max: 16000, step: 100, unit: 50, strix: false, xy: false, leds: Leds::Together, fixed: false, hz: HZ, debounce: true, battery: Battery::No, sleep: false, low: false, lift: Lift::No, turn: (0, 1),
    colors: false, sync: false, accel: false, count: false, pick: Pick::FromOne, map: MAP,
};
/// The wireless generation from the AimPoint sensor on.
pub const AIM: Conf = Conf { profiles: 5, max: 36000, step: 50, xy: true, leds: Leds::Apart, battery: Battery::Percent, sleep: true, low: true, lift: Lift::Plain, turn: (20, 1), colors: true, ..CONF };
/// Optical switches: nothing to debounce.
pub const ACE: Conf = Conf { max: 42000, debounce: false, turn: (20, 5), ..AIM };

const REACTIVE: EffectOpt = REACTIVE_PLAIN;
const COMET: EffectOpt = fx("comet", "Comet", 1, true, true);
const RAINBOW: EffectOpt = fx("wave", "Tide", 0, true, true);
const BATTERY: EffectOpt = fx("battery", "Battery level", 0, false, false);
const fn one(e: EffectOpt, n: u8) -> Mode {
    (e, n, false)
}
const fn every(e: EffectOpt, n: u8) -> Mode {
    (e, n, true)
}
pub const NONE: &[Mode] = &[];
pub const PUGIO: &[Mode] = &[one(STATIC, 0), one(BREATHING_PLAIN, 1)];
pub const BASIC: &[Mode] = &[one(STATIC, 0), one(BREATHING_PLAIN, 1), one(SPECTRUM_PLAIN, 2)];
pub const A: &[Mode] = &[one(STATIC, 0), one(BREATHING_PLAIN, 1), every(SPECTRUM_PLAIN, 2), every(RAINBOW, 3), one(REACTIVE, 4), every(COMET, 5)];
pub const A_BATTERY: &[Mode] = &[one(STATIC, 0), one(BREATHING_PLAIN, 1), every(SPECTRUM_PLAIN, 2), every(RAINBOW, 3), one(REACTIVE, 4), every(COMET, 5), every(BATTERY, 6)];
pub const B: &[Mode] = &[one(STATIC, 0), one(BREATHING_PLAIN, 1), every(SPECTRUM_PLAIN, 2), one(REACTIVE, 3)];
pub const B_BATTERY: &[Mode] = &[one(STATIC, 0), one(BREATHING_PLAIN, 1), every(SPECTRUM_PLAIN, 2), one(REACTIVE, 3), every(BATTERY, 6)];
pub const C: &[Mode] = &[one(STATIC, 0), one(BREATHING_PLAIN, 1), every(SPECTRUM_PLAIN, 2), one(REACTIVE, 4)];
pub const C_BATTERY: &[Mode] = &[one(STATIC, 0), one(BREATHING_PLAIN, 1), every(SPECTRUM_PLAIN, 2), one(REACTIVE, 4), every(BATTERY, 6)];

/// Like the previous one, and it can be turned off.
pub const C_OFF: &[Mode] = &[one(STATIC, 0), one(BREATHING_PLAIN, 1), every(SPECTRUM_PLAIN, 2), one(REACTIVE, 4), every(BATTERY, 6), one(OFF, 0xf0)];

const ZONES: [(&str, &str); 3] = [("light_logo", "Logo"), ("light_wheel", "Wheel"), ("light_base", "Base")];
/// In the whole-mouse setting: let each zone decide.
const EACH: EffectOpt = fx("zones", "Each zone separately", 0, false, false);

const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
pub const HZ: &[u16] = &[125, 250, 500, 1000];
pub const FAST: &[u16] = &RATES;
const LEFT: u32 = 0xf0;
const ACTIONS: [Act; 26] = [
    (LEFT, "Left click"), (0xf1, "Right click"), (0xf2, "Middle click"), (0xe4, "Back"), (0xe5, "Forward"), (0xe1, "Back, right side"), (0xe2, "Forward, right side"), (0xe8, "Scroll up"), (0xe9, "Scroll down"),
    (0xe6, "Cycle DPI"), (0xe7, "DPI shift"), (0xea, "Side A"), (0xeb, "Side B"), (0xec, "Side C"), (0xed, "Side D"), (0xee, "Side E"), (0xef, "Side F"), (DISABLED, "Disabled"),
    (0xe3, "Double click"), (KEY | 0xf0, "Play/pause"), (KEY | 0xf1, "Stop"), (KEY | 0xf2, "Next track"), (KEY | 0xf3, "Previous track"), (KEY | 0xf4, "Mute"), (KEY | 0xf5, "Volume down"), (KEY | 0xf6, "Volume up"),
];
const DISABLED: u32 = 0xff;
/// Order in which the buttons are numbered.
const ORDER: [u8; 17] = [0xf0, 0xf1, 0xf2, 0xe8, 0xe9, 0xe6, 0xe4, 0xe5, 0xe1, 0xe2, 0xe7, 0xea, 0xeb, 0xec, 0xed, 0xee, 0xef];
/// Keys carry a different type from buttons.
const KEY: u32 = 0x100;

/// Keys it is known to accept.
fn has_key(k: u32) -> bool {
    matches!(k, 4..=0x31 | 0x33..=0x46 | 0x49..=0x52 | 0x59..=0x63 | 0x68..=0x73 | 0xe0..=0xe7)
}

impl Link {
    fn ask(self, d: &Dev, cmd: &[u8]) -> Result<Vec<u8>> {
        let (id, len) = match self {
            Link::Usb => (0, 65),
            Link::Short => (0, 64),
            Link::Dongle | Link::Omni => (3, 64),
        };
        // It also reports button presses on its own, and the settings say which part they are.
        let mine = |r: &[u8]| r.starts_with(&cmd[..2]) && (cmd[..2] != [0x12, 4] || r.get(2) == cmd.get(2)) || r.starts_with(&[0xff, 0xaa]);
        let skip = (id != 0) as usize;
        let mut r = d.io.ask(&[&[id], cmd].concat(), len, 63, |r| r.starts_with(&[id][..skip]) && mine(r.get(skip..).unwrap_or_default()))?;
        r.drain(..skip);
        r.resize(64, 0);
        // Asleep or out of range.
        if r[..2] == [0xff, 0xaa] { Err(Error::Offline) } else { Ok(r) }
    }
}

struct State {
    profile: u8,
    active: u8,
    /// As the mouse stores it.
    dpi: Vec<u16>,
    colors: Vec<[u8; 3]>,
    /// Stages in use.
    used: u8,
    /// Polling, debounce, angle snapping and rotation.
    rest: [u8; 4],
    /// The rate goes above 1000 Hz.
    fast: bool,
    /// Button and its function, with `KEY` if it is a key.
    buttons: Vec<(u8, u32)>,
    /// Mode, brightness and color per zone.
    leds: Vec<[u8; 5]>,
}

/// Position of the polling rate, right after the stages.
fn after(c: &Conf) -> usize {
    if c.fixed { 4 } else { c.dpis }
}

fn state(d: &Dev, v: &Variant, c: &Conf) -> Result<State> {
    let ask = |cmd: &[u8]| v.link.ask(d, cmd);
    let p = ask(&[0x12, 0])?;
    let s = ask(&[0x12, 4, 0])?;
    let at = 4 + 2 * after(c);
    // With the booster the high half holds the wireless rate.
    let boost = v.link == Link::Omni && ask(&[0x7d, 0x20, 2])?[4] == 1;
    let hz = if boost && s[at] > 15 { s[at] >> 4 } else { s[at] & 7 };
    let rest = [hz, s[at + 2], s[at + 4], s[at + 6]];
    let dpi = if c.xy {
        let s = ask(&[0x12, 4, 2])?;
        (0..c.dpis).map(|i| word(&s, 4 + 4 * i)).collect()
    } else {
        (0..c.dpis).map(|i| word(&s, 4 + 2 * i)).collect()
    };
    let colors = if c.colors { ask(&[0x12, 4, 3])?[4..].as_chunks::<3>().0[..c.dpis].to_vec() } else { Vec::new() };
    let mut slots = Vec::new();
    for (group, map) in c.map.iter().enumerate().filter(|m| !m.1.is_empty()) {
        let r = ask(&[0x12, 5, group as u8])?;
        slots.extend(map.iter().enumerate().map(|(i, code)| (*code, match (r[4 + 2 * i] as u32, r[5 + 2 * i]) {
            (0, 0) => DISABLED,
            (DISABLED, _) => DISABLED,
            (n, 0) => n | KEY,
            (n, _) => n,
        })));
    }
    let buttons = ORDER.iter().filter_map(|o| slots.iter().find(|s| s.0 == *o).copied()).take(c.buttons).collect();
    let mut leds = Vec::new();
    let mut together = Vec::new();
    for (i, z) in v.lights.zones.iter().enumerate() {
        let (r, at) = if c.leds == Leds::Together {
            if together.is_empty() {
                together = ask(&[0x12, 3, 0])?;
            }
            (together.clone(), 4 + if v.lights.two { 9 } else { 5 } * *z as usize)
        } else {
            (ask(&[0x12, 3, i as u8])?, 4)
        };
        // Whether the second color is in use goes before the first.
        let rgb = at + 2 + v.lights.two as usize;
        leds.push([r[at], r[at + 1], r[rgb], r[rgb + 1], r[rgb + 2]]);
    }
    let active = match (c.battery, c.pick) {
        (Battery::Carry, _) => p[10],
        (_, Pick::FromZero) => p[11].saturating_add(1),
        _ => p[11],
    };
    Ok(State { profile: p[if c.strix { 9 } else { 10 }], active, dpi, colors, used: p[18], rest, fast: boost, buttons, leds })
}

/// The whole-mouse effect currently set, if any.
fn whole(l: &Lights, s: &State) -> Option<&'static Mode> {
    let first = s.leds.first()?[0];
    l.modes.iter().find(|m| m.2 && m.1 == first)
}

/// `null` if it has something that cannot be read.
fn shown(m: &Mode, led: &[u8; 5]) -> Value {
    if m.0.speed || m.0.direction {
        return Value::Null;
    }
    let colors: Vec<String> = (0..m.0.colors).map(|_| hex(&led[2..])).collect();
    json!({"effect": m.0.value, "colors": colors})
}

fn options(l: &Lights, keep: impl Fn(&Mode) -> bool) -> Vec<EffectOpt> {
    l.modes.iter().filter(|m| keep(m)).map(|m| m.0.clone()).collect()
}

pub(super) fn read(d: &Dev, v: &Variant) -> Result<Vec<Setting>> {
    let l = &v.lights;
    let Some(c) = &v.conf else { return Ok(light_settings(WHOLE, &options(l, |_| true), true)) };
    let s = state(d, v, c)?;
    let ask = |cmd: &[u8]| v.link.ask(d, cmd);
    let mut out = vec![profile(c.profiles, s.profile.saturating_add(1))];
    if c.battery != Battery::No {
        let r = ask(&[0x12, 7])?;
        out.extend(power(c, &r));
    }
    let hz = if s.fast { FAST } else { c.hz };
    out.push(known(rate(hz), RATES.get(s.rest[0] as usize).copied().unwrap_or(0)));
    if c.debounce {
        out.push(known(unread("debounce", PERFORMANCE, "Debounce time", Kind::Choice { options: (1..=8).map(|i| opt(i * 4, format!("{} ms", i * 4))).collect() }, ""), (s.rest[1] as u16 + 1) * 4));
    }
    out.push(with(unread("angle_snap", PERFORMANCE, "Angle snapping", Kind::Toggle, "Straightens nearly straight strokes."), s.rest[2] != 0));
    if c.turn.0 != 0 {
        let kind = Kind::Range { min: -c.turn.0 as f64, max: c.turn.0 as f64, step: c.turn.1 as f64, unit: "°" };
        out.push(known(unread("rotation", PERFORMANCE, "Sensor rotation", kind, "Makes up for holding the mouse at an angle."), s.rest[3] as i8));
    }
    if c.lift != Lift::No {
        let r = ask(&[0x12, 6])?;
        out.push(known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: vec![opt(0, "Low"), opt(1, "High")] }, ""), r[if c.lift == Lift::Old { 4 } else { 7 }]));
    }
    if c.sync {
        let r = ask(&[0x12, 4, 4])?;
        out.push(with(unread("motion_sync", PERFORMANCE, "Motion Sync", Kind::Toggle, "Not available at 8000 Hz."), r[4] == 1));
    }
    if c.accel {
        let r = ask(&[0x12, 4, 1])?;
        out.extend([known(span("acceleration", PERFORMANCE, "Acceleration", 0, 9, 1, ""), r[4]), known(span("deceleration", PERFORMANCE, "Deceleration", 0, 9, 1, ""), r[6])]);
    }
    let n = if c.count && (2..=4).contains(&s.used) { s.used } else { c.dpis as u8 };
    if c.count {
        out.push(known(span("stages", STAGES, "Number of stages", 2, 4, 1, ""), s.used));
    }
    if c.pick != Pick::No {
        out.push(known(nth("dpi_stage", STAGES, "Active stage", n), s.active));
    }
    for (i, raw) in s.dpi.iter().enumerate().take(n as usize) {
        out.push(known(stage(i, c.min, c.max, c.step), raw.saturating_add(1).saturating_mul(c.unit)));
        out.extend(s.colors.get(i).map(|rgb| stage_color(i, *rgb)));
    }
    let names: Vec<&str> = s.buttons.iter().map(|b| ACTIONS.iter().find(|a| a.0 == b.0 as u32).map_or("Button", |a| a.1)).collect();
    let mut o = actions(&ACTIONS);
    o.extend(usages::all().into_iter().filter(|u| has_key(u.key as u32)).map(|u| Action { group: u.group, label: u.label, value: text(KEY | u.key as u32) }));
    out.push(buttons(&names, o, ALONE, NO_COMBO, &[s.buttons.iter().map(|b| b.1).collect()]));
    if l.zones.is_empty() {
        return Ok(out);
    }
    let now = whole(l, &s);
    let single = l.zones.len() == 1;
    if !single && l.modes.iter().any(|m| m.2) {
        let mut o = vec![EACH];
        o.extend(options(l, |m| m.2));
        out.push(with(effect("light", "Whole mouse", &o), now.map_or(json!({"effect": EACH.value, "colors": []}), |m| shown(m, &s.leds[0]))));
    }
    for (z, led) in l.zones.iter().zip(&s.leds) {
        let mode = l.modes.iter().find(|m| m.1 == led[0] && (single || !m.2 && now.is_none()));
        let (id, name) = if single { WHOLE[0] } else { ZONES[*z as usize] };
        let e = Setting { help: if single { "" } else { "Takes effect when the whole mouse is set to \"Each zone separately\"." }, ..effect(id, name, &options(l, |m| single || !m.2)) };
        out.push(with(e, mode.map_or(Value::Null, |m| shown(m, led))));
    }
    out.push(known(brightness(l.max as u16), s.leds[0][1]));
    Ok(out)
}

/// Level, sleep and warning. Sleep goes in the same message as the warning.
fn power(c: &Conf, r: &[u8]) -> Vec<Setting> {
    let quarters = c.battery != Battery::Percent;
    let scale = |n: u8| if quarters { n.saturating_mul(25) } else { n };
    let (level, sleep) = if c.battery == Battery::Carry { (r[6], r[4]) } else { (r[4], r[5]) };
    let mut out = vec![compx::battery(scale(level), r[9] != 0)];
    if c.sleep {
        let options = [(0, "1 min"), (1, "2 min"), (2, "3 min"), (3, "5 min"), (4, "10 min"), (0xff, "Never")].map(|o| opt(o.0, o.1)).into();
        out.push(known(unread("sleep", "Power", "Sleep when idle after", Kind::Choice { options }, ""), sleep));
    }
    if c.low {
        out.push(known(span("low_battery", "Power", "Low battery warning at", 0, 50, if quarters { 25 } else { 10 }, "%"), scale(r[6])));
    }
    out
}

/// The battery alone, asked as in `read`, after what says there that the mouse is awake. Empty if there is nothing to save.
pub(super) fn charge(d: &Dev, v: &Variant) -> Result<Vec<Setting>> {
    let Some(c) = v.conf.as_ref().filter(|c| c.battery != Battery::No) else { return Ok(vec![]) };
    let p = v.link.ask(d, &[0x12, 0])?;
    let mut out = power(c, &v.link.ask(d, &[0x12, 7])?);
    out.push(profile(c.profiles, p[if c.strix { 9 } else { 10 }].saturating_add(1)));
    Ok(out)
}

/// The mouse behind the shared receiver. It answers in another collection, which Windows opens separately.
pub(super) fn paired(io: &Io) -> Result<Option<&'static Model>> {
    let r = io.ask(&[1, 0xa0, 0, 0], 64, 8, |r| r.starts_with(&[1, 0xa0]))?;
    let ids = r[5..].as_chunks::<4>().0.iter().map(|e| word(e, 0)).take_while(|id| *id != 0);
    Ok(ids.filter_map(|id| models::PAIRED.iter().find(|m| m.pid == id)).next())
}

/// Common to every profile.
pub(super) fn common(id: &str) -> bool {
    matches!(id, "sleep" | "low_battery")
}

/// An empty color means nothing for effects that do not use one.
fn paint(d: &Dev, v: &Variant, zone: u8, m: &Mode, bright: u8, i: &Input) -> Result<()> {
    let l = &v.lights;
    let [r, g, b] = i.color;
    let mut p = vec![0x51, 0x28, zone, 0, m.1, bright];
    if l.two {
        p.push(0);
    }
    p.extend_from_slice(&[r, g, b]);
    if l.two {
        p.extend_from_slice(&[0; 3]);
    }
    if m.0.speed {
        p.extend_from_slice(&[i.direction.saturating_sub(1), 0, pace(i, l.speed)]);
    }
    v.link.ask(d, &p).map(drop)
}

/// A whole-mouse effect, or the same one on every zone.
fn paint_all(d: &Dev, v: &Variant, i: &Input, bright: u8) -> Result<()> {
    let l = &v.lights;
    let Some(m) = l.modes.iter().find(|m| m.0.value == i.effect) else { return invalid("unknown effect") };
    if m.2 {
        return paint(d, v, l.all, m, bright, i);
    }
    l.zones.iter().try_for_each(|z| paint(d, v, *z, m, bright, i))
}

pub(super) fn write(d: &Dev, v: &Variant, id: &str, i: &Input) -> Result<()> {
    let l = &v.lights;
    let ask = |cmd: &[u8]| v.link.ask(d, cmd);
    let save = || ask(&[0x50, 3]).map(drop);
    let Some(c) = &v.conf else {
        return d.light(WHOLE, id, i, |_, i, bright| {
            paint_all(d, v, i, scale(bright, l.max))?;
            save()
        });
    };
    let n = i.n as u8;
    let field = |at: usize, v: u16| {
        ask(&[0x51, 0x31, at as u8, 0, v as u8, (v >> 8) as u8])?;
        save()
    };
    // The color travels with the DPI.
    let store = |at: usize, raw: u16, rgb: Option<&[u8; 3]>| ask(&[&[0x51, 0x31, at as u8, 0, raw as u8, (raw >> 8) as u8][..], rgb.map_or(&[], |c| &c[..])].concat()).map(drop);
    let at = after(c);
    match id {
        "profile" => return ask(&[0x50, 2, n - 1]).map(drop),
        "rate" => return field(at, RATES.iter().position(|r| *r == i.n).unwrap_or(0) as u16),
        "debounce" => return field(at + 1, i.n / 4 - 1),
        "angle_snap" => return field(at + 2, i.n),
        "acceleration" => return field(7, i.n),
        "deceleration" => return field(8, i.n),
        "dpi_stage" => return field(9, i.n - (c.pick == Pick::FromZero) as u16),
        // Two's complement.
        "rotation" => return field(0x0b, i.n),
        "lod" => {
            ask(&if c.lift == Lift::Old { [0x51, 0x35, 0, 0, n, 0] } else { [0x51, 0x35, 0xff, 0, 0xff, n] })?;
            return save();
        }
        "sleep" | "low_battery" => {
            let r = ask(&[0x12, 7])?;
            let (sleep, low) = match (c.battery, id == "sleep") {
                (Battery::Carry, _) => (n, 0),
                (_, true) => (n, r[6]),
                (Battery::Quarters, _) => (r[5], n / 25),
                _ => (r[5], n),
            };
            ask(&[0x51, 0x37, 0, 0, sleep, 0, low])?;
            return save();
        }
        _ => {}
    }
    let s = state(d, v, c)?;
    if id == "motion_sync" {
        // Its own program does not allow it either.
        return if i.n == 1 && s.rest[0] == 6 { invalid("not available at 8000 Hz") } else { field(0x12, i.n) };
    }
    if let Some(at) = place(&DPI[..c.dpis], id) {
        store(at, i.n / c.unit - 1, s.colors.get(at))?;
        return save();
    }
    if let Some(at) = place(&COLORS[..s.colors.len()], id) {
        store(at, s.dpi[at], Some(&i.color))?;
        return save();
    }
    if id == "stages" {
        ask(&[0x51, 0x31, 0x0a, 0, n])?;
        for (at, raw) in s.dpi.iter().enumerate().take(n as usize) {
            store(at, *raw, s.colors.get(at))?;
        }
        return save();
    }
    if id == BUTTONS {
        let mut now = [s.buttons.iter().map(|b| b.1).collect()];
        let order = remap(&mut now, i, LEFT)?;
        for (_, at, code) in &order {
            ask(&[0x51, 0x21, 0, 0, s.buttons[*at].0, 1, *code as u8, (code & KEY == 0) as u8])?;
        }
        return save();
    }
    let Some(first) = s.leds.first() else { return invalid("unknown setting") };
    let now = whole(l, &s);
    let single = l.zones.len() == 1;
    let same = |led: &[u8; 5]| Input { effect: "", color: [led[2], led[3], led[4]], speed: 2, direction: 1, ..Default::default() };
    match id {
        "brightness" => match now {
            Some(m) => paint(d, v, l.all, m, n, &same(first))?,
            None => {
                for (z, led) in l.zones.iter().zip(&s.leds) {
                    let Some(m) = l.modes.iter().find(|m| m.1 == led[0]) else { return rejected("unknown effect") };
                    paint(d, v, *z, m, n, &same(led))?;
                }
            }
        },
        "light" if i.effect == EACH.value => {
            for (z, led) in l.zones.iter().zip(&s.leds) {
                paint(d, v, *z, &l.modes[0], led[1], &same(led))?;
            }
        }
        "light" => paint_all(d, v, i, first[1])?,
        _ if single => return invalid("unknown setting"),
        _ if now.is_some() => return invalid("choose \"Each zone separately\" first"),
        _ => {
            let Some(at) = l.zones.iter().position(|z| ZONES[*z as usize].0 == id) else { return invalid("unknown setting") };
            let Some(m) = l.modes.iter().find(|m| m.0.value == i.effect) else { return invalid("unknown effect") };
            paint(d, v, l.zones[at], m, s.leds[at][1], i)?;
        }
    }
    save()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    /// What it answers to each query, by its first three bytes.
    #[derive(Clone)]
    struct Fake {
        id: u8,
        stages: usize,
        old: bool,
        pages: Vec<([u8; 3], Vec<u8>)>,
    }

    impl Fake {
        fn page(&mut self, k: [u8; 3]) -> &mut Vec<u8> {
            let at = self.pages.iter().position(|p| p.0 == k).unwrap_or_else(|| {
                self.pages.push((k, vec![0; 64]));
                self.pages.len() - 1
            });
            &mut self.pages[at].1
        }
    }

    fn answer(s: &mut Fake, b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!((b[0], b.len()), if s.id == 3 { (3, 64) } else { (0, 65) });
        let c = b[1..].to_vec();
        let mut r = vec![0; 64];
        r[..3].copy_from_slice(&c[..3]);
        match c[..2] {
            [0x12 | 0x7d, _] => {
                r = s.page([c[0], c[1], c[2]]).clone();
                r[..3].copy_from_slice(&c[..3]);
            }
            [0x50, 2] => s.page([0x12, 0, 0])[10] = c[2],
            [0x50, 3] => {}
            [0x51, 0x21] => {
                let codes = [0xf0, 0xf1, 0xf2, 0xe4, 0xe5, 0xe6, 0xe8, 0xe9];
                let at = codes.iter().position(|x| *x == c[4]).unwrap();
                s.page([0x12, 5, 0])[4 + 2 * at..][..2].copy_from_slice(&c[6..8]);
            }
            [0x51, 0x28] => {
                for z in if c[2] == 3 { 0..=2 } else { c[2]..=c[2] } {
                    s.page([0x12, 3, 0])[4 + 5 * z as usize..][..5].copy_from_slice(&c[4..9]);
                }
            }
            [0x51, 0x31] => match c[2] as usize {
                i if i < s.stages => {
                    s.page([0x12, 4, 0])[4 + 2 * i..][..2].copy_from_slice(&c[4..6]);
                    s.page([0x12, 4, 2])[4 + 4 * i..][..2].copy_from_slice(&c[4..6]);
                    s.page([0x12, 4, 3])[4 + 3 * i..][..3].copy_from_slice(&c[6..9]);
                }
                i if i < s.stages + 3 => s.page([0x12, 4, 0])[4 + 2 * i] = c[4],
                7 | 8 => s.page([0x12, 4, 1])[2 * c[2] as usize - 10] = c[4],
                9 => s.page([0x12, 0, 0])[11] = c[4],
                10 => s.page([0x12, 0, 0])[18] = c[4],
                11 => s.page([0x12, 4, 0])[18..20].copy_from_slice(&c[4..6]),
                0x12 => s.page([0x12, 4, 4])[4] = c[4],
                _ => panic!("{c:02x?}"),
            },
            [0x51, 0x35] if s.old => s.page([0x12, 6, 0])[4] = c[4],
            [0x51, 0x35] => s.page([0x12, 6, 0])[7] = c[5],
            [0x51, 0x37] => s.page([0x12, 7, 0])[5..7].copy_from_slice(&[c[4], c[6]]),
            _ => panic!("{c:02x?}"),
        }
        if s.id == 3 {
            r.insert(0, 3);
            r.truncate(64);
        }
        // A press of the DPI button gets in between.
        let mut event = vec![0; 64];
        event[..3].copy_from_slice(if s.id == 3 { &[3, 0x12, 1] } else { &[0x12, 1, 1] });
        vec![event, r]
    }

    /// 800, 1600, 3200 and 6400 DPI at 1000 Hz, 12 ms.
    fn mouse(link: Link, conf: Conf, lights: Lights) -> SimMouse<Fake> {
        let mut f = Fake { id: if matches!(link, Link::Usb) { 0 } else { 3 }, stages: after(&conf), old: conf.lift == Lift::Old, pages: vec![] };
        for i in 0..conf.dpis {
            let raw = ((800u16 << i) / conf.unit - 1).to_le_bytes();
            f.page([0x12, 4, 0])[4 + 2 * i..][..2].copy_from_slice(&raw);
            f.page([0x12, 4, 2])[4 + 4 * i..][..2].copy_from_slice(&raw);
            f.page([0x12, 4, 3])[4 + 3 * i..][..3].copy_from_slice(&[i as u8, 7, 8]);
        }
        let at = 4 + 2 * f.stages;
        f.page([0x12, 4, 0])[at..at + 5].copy_from_slice(&[3, 0, 2, 0, 0]);
        f.page([0x12, 0, 0])[10..19].copy_from_slice(&[1, 2, 0, 0, 0, 0, 0, 0, 3]);
        for (i, k) in [[0xf0, 1], [0xf1, 1], [0xf2, 1], [0xe4, 1], [4, 0], [0xe6, 1], [0xe8, 1], [0, 0]].iter().enumerate() {
            f.page([0x12, 5, 0])[4 + 2 * i..][..2].copy_from_slice(k);
        }
        f.page([0x12, 3, 0])[4..14].copy_from_slice(&[0, 4, 1, 2, 3, 1, 4, 9, 8, 7]);
        f.page([0x12, 7, 0])[4..10].copy_from_slice(&[3, 1, 1, 0, 0, 1]);
        Sim::new(f, answer).mouse(Proto::Asus(Variant { conf: Some(conf), lights, link }))
    }

    const LIGHTS: Lights = Lights { zones: &[0, 1], modes: A, max: 4, speed: [255, 128, 1], all: 3, two: false };
    const NO_LIGHTS: Lights = Lights { zones: &[], ..LIGHTS };

    #[test]
    fn with_settings() {
        let mut m = mouse(Link::Usb, Conf { dpis: 2, unit: 100, max: 12000, ..CONF }, LIGHTS);
        for (id, v) in [("profile", json!(2)), ("dpi_1", json!(800)), ("dpi_2", json!(1600)), ("rate", json!(1000)), ("debounce", json!(12)), ("angle_snap", json!(false)), ("dpi_stage", json!(2)), ("brightness", json!(4)), ("light_logo", json!({"effect": "static", "colors": ["#010203"]}))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        let b = m.val("buttons");
        assert_eq!([&b["1"]["n"], &b["8"]["n"], &b["5"]["n"]], ["000000f0", "00000104", "000000ff"]);
        assert!(!m.has("battery") && !m.has("lod") && !m.has("dpi_color_1") && !m.has("rotation"));

        let mut sent = |id: &str, v: Value| {
            let all = m.set(id, v).unwrap();
            let last = all.iter().filter(|b| b[1] != 0x12).map(|b| b[1..13].to_vec()).collect::<Vec<_>>();
            assert!(id == "profile" || last.last().unwrap()[..2] == [0x50, 3], "{id}");
            last[0].clone()
        };
        assert_eq!(sent("dpi_2", json!(3200))[..6], [0x51, 0x31, 1, 0, 31, 0]);
        assert_eq!(sent("rate", json!(500))[..6], [0x51, 0x31, 2, 0, 2, 0]);
        assert_eq!(sent("profile", json!(3))[..3], [0x50, 2, 2]);
        assert_eq!(sent("buttons", json!({"7": {"n": "00000105"}}))[..8], [0x51, 0x21, 0, 0, 0xe4, 1, 5, 0]);
        assert_eq!(sent("light_wheel", json!({"effect": "breathing", "colors": ["#090807"]}))[..9], [0x51, 0x28, 1, 0, 1, 4, 9, 8, 7]);
        assert_eq!(sent("light", json!({"effect": "comet", "colors": ["#090807"], "speed": 3, "direction": 2})), [0x51, 0x28, 3, 0, 5, 4, 9, 8, 7, 1, 0, 1]);
        mouse(Link::Usb, Conf { dpis: 2, max: 12000, ..CONF }, NO_LIGHTS).round(&["buttons"]);
    }

    /// Nine bytes per zone, with the first empty.
    #[test]
    fn with_two_colors_per_zone() {
        let mut m = mouse(Link::Usb, Conf { dpis: 2, unit: 100, max: 12000, ..CONF }, Lights { zones: &[1, 2], two: true, ..LIGHTS });
        m.sim.edit(|f| f.page([0x12, 3, 0])[4..31].copy_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 1, 2, 3, 0, 0, 0, 1, 4, 0, 9, 8, 7, 0, 0, 0]));
        assert_eq!((m.val("light_wheel"), m.val("light_base")), (json!({"effect": "static", "colors": ["#010203"]}), json!({"effect": "breathing", "colors": ["#090807"]})));
        let sent = m.set("brightness", json!(2)).unwrap();
        let sent: Vec<_> = sent.iter().filter(|b| b[1..3] == [0x51, 0x28]).map(|b| b[3..14].to_vec()).collect();
        assert_eq!(sent, [[1, 0, 0, 2, 0, 1, 2, 3, 0, 0, 0], [2, 0, 1, 2, 0, 9, 8, 7, 0, 0, 0]]);
    }

    #[test]
    fn aimpoint() {
        let one = Lights { zones: &[1], modes: C_OFF, max: 100, ..LIGHTS };
        for link in [Link::Usb, Link::Dongle] {
            let mut m = mouse(link, Conf { hz: FAST, sync: true, accel: true, count: true, ..AIM }, one);
            for (id, v) in [("battery", json!("3 %, charging")), ("sleep", json!(1)), ("dpi_3", json!(3200)), ("stages", json!(3)), ("lod", json!(0)), ("rotation", json!(0)), ("motion_sync", json!(false)), ("dpi_color_2", json!({"effect": "static", "colors": ["#010708"]}))] {
                assert_eq!(m.val(id), v, "{id}");
            }
            assert!(!m.has("dpi_4"), "not in use");
            // Each half of a stage keeps the other.
            m.set("dpi_2", json!(1650)).unwrap();
            assert_eq!(m.val("dpi_color_2")["colors"][0], "#010708");
            m.set("dpi_color_2", json!({"effect": "static", "colors": ["#0a0b0c"]})).unwrap();
            assert_eq!(m.val("dpi_2"), 1650);
            m.set("rotation", json!(-3)).unwrap();
            assert_eq!(m.val("rotation"), -3);
            m.set("low_battery", json!(20)).unwrap();
            m.set("sleep", json!(255)).unwrap();
            assert_eq!([m.val("low_battery"), m.val("sleep")], [20, 255]);
            m.set("motion_sync", json!(true)).unwrap();
            m.set("motion_sync", json!(false)).unwrap();
            m.set("rate", json!(8000)).unwrap();
            assert!(matches!(m.set("motion_sync", json!(true)), Err(Error::Invalid(_))));
            mouse(link, Conf { hz: FAST, accel: true, count: true, ..AIM }, one).round(&["light", "brightness", "dpi_color_1", "dpi_color_2", "dpi_color_3"]);
        }
    }

    #[test]
    fn older_ones() {
        let mut m = mouse(Link::Usb, Conf { unit: 100, battery: Battery::Quarters, sleep: true, low: true, lift: Lift::Old, pick: Pick::No, ..CONF }, NO_LIGHTS);
        assert_eq!([m.val("battery"), m.val("low_battery")], [json!("75 %, charging"), json!(25)]);
        assert!(!m.has("dpi_stage"));
        m.set("low_battery", json!(50)).unwrap();
        m.sim.edit(|s| assert_eq!(s.page([0x12, 7, 0])[5..7], [1, 2]));
        m.round(&[]);
        let mut m = mouse(Link::Usb, Conf { colors: true, pick: Pick::FromZero, ..CONF }, NO_LIGHTS);
        assert_eq!(m.val("dpi_stage"), 3);
        m.round(&COLORS);
        mouse(Link::Usb, Conf { dpis: 2, max: 7000, fixed: true, ..CONF }, NO_LIGHTS).round(&[]);
        // The Carry moves the level where others keep the warning.
        let mut m = mouse(Link::Usb, Conf { battery: Battery::Carry, sleep: true, ..CONF }, NO_LIGHTS);
        assert_eq!([m.val("battery"), m.val("sleep")], [json!("25 %, charging"), json!(3)]);
    }

    #[test]
    fn shared_receiver() {
        let mut m = mouse(Link::Omni, AIM, NO_LIGHTS);
        assert!(m.set("rate", json!(4000)).is_err());
        m.sim.edit(|s| {
            s.page([0x7d, 0x20, 2])[4] = 1;
            s.page([0x12, 4, 0])[12] = 0x53;
        });
        assert_eq!(m.val("rate"), 4000);
        m.set("rate", json!(8000)).unwrap();

        let named = |r: &[u8]| paired(&Sim::new(r.to_vec(), |s: &mut Vec<u8>, _| vec![s.clone()]).dev().io).unwrap().map(|m| m.name);
        assert_eq!(named(&[1, 0xa0, 0, 0, 0, 0x85, 0x1a, 1, 0, 0x65, 0x1b, 1, 0, 0, 0, 0, 0]), Some("ASUS ROG Harpe Ace Mini"));
        assert_eq!(named(&[1, 0xa0, 0, 0, 0, 0x85, 0x1a, 1, 0, 0, 0, 0, 0, 0x65, 0x1b, 1, 0]), None);
    }

    #[test]
    fn asleep() {
        let mut r = vec![0; 64];
        r[..2].fill(0xff);
        r[1] = 0xaa;
        let t = Sim::new(r, |s: &mut Vec<u8>, _| vec![s.clone()]).dev();
        assert_eq!(Link::Usb.ask(&t, &[0x12, 0]), Err(Error::Offline));
    }

    #[test]
    fn lights_only() {
        let mut m = Sim::new(Fake { id: 0, stages: 0, old: false, pages: vec![] }, answer).mouse(Proto::Asus(Variant { conf: None, lights: LIGHTS, link: Link::Usb }));
        let sent = m.set("light", json!({"effect": "static", "colors": ["#010203"]})).unwrap();
        assert_eq!(sent.iter().map(|b| b[1..10].to_vec()).collect::<Vec<_>>(), [vec![0x51, 0x28, 0, 0, 0, 4, 1, 2, 3], vec![0x51, 0x28, 1, 0, 0, 4, 1, 2, 3], vec![0x50, 3, 0, 0, 0, 0, 0, 0, 0]]);
        assert_eq!(m.set("brightness", json!(50)).unwrap()[1][1..10], [0x51, 0x28, 1, 0, 0, 2, 1, 2, 3]);
    }
}
