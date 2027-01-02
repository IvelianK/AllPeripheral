// SPDX-FileCopyrightText: 2013-2016 Red Hat, Inc. and libratbag contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Mice from several brands. Protocols from libratbag (MIT) and OpenRGB (GPL-2.0-or-later).

pub mod aerox;
pub mod asus;
mod aula;
pub(crate) mod aurora;
pub mod bitmouse;
mod bykc;
pub mod cherry;
pub mod compx;
pub mod corsair;
pub mod corsair_legacy;
pub mod endgame;
pub mod esports;
pub mod evga;
pub mod fusion;
mod glorious;
pub mod gseries;
pub mod hyperx;
mod incott;
pub mod keychron;
pub mod kludge;
mod kone_air;
pub mod lights;
mod g3m;
mod m3;
mod mc7;
pub mod mats;
pub mod mchose;
pub mod models;
pub mod others;
pub mod pending;
pub mod rapoo;
mod rat8;
pub mod redragon;
pub mod roccat;
pub mod royuan;
pub mod shark;
pub mod sinowealth;
pub(crate) mod steel_buttons;
pub mod steelseries;
mod xctech;
pub mod yjx;

pub(crate) use crate::headsets::{Input, Io, LIGHT, choice, info, io, padded, rejected, unread, with};
use crate::{device::*, headsets::{Hid, Port, check}, macros, usages};
use hidapi::{DeviceInfo, HidApi};
use models::MODELS;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};

pub struct Model {
    pub vid: u16,
    pub pid: u16,
    pub name: &'static str,
    pub at: At,
    pub proto: Proto,
}

/// HID collection used to talk to the device.
#[derive(Clone, Copy)]
pub enum At {
    /// Interface, page and usage.
    Exact(i32, u16, u16),
    Page(i32, u16),
    Usage(u16, u16),
    Interface(i32),
    /// Page, with any usage.
    Vendor(u16),
    /// Any page of the maker, when the source does not say which.
    Private,
    /// The one that declares this report.
    Report(u8),
}

#[derive(Clone, Copy)]
pub enum Proto {
    /// Whether it goes through the receiver.
    Aerox(aerox::Variant),
    Asus(asus::Variant),
    /// Whether it goes through the receiver.
    Aula(bool),
    /// Through the receiver.
    Bykc(bool),
    Cherry(cherry::Variant),
    Glorious,
    Aurora(aurora::Variant),
    SteelSeries(steelseries::Variant),
    SinoWealth,
    Roccat(roccat::Variant),
    KoneAir,
    Other(others::Variant),
    Pending(pending::Variant),
    Compx(compx::Variant),
    Corsair(corsair::Variant),
    CorsairLegacy(corsair_legacy::Variant),
    Endgame(endgame::Variant),
    Esports(esports::Variant),
    /// Lighting only.
    Evga(evga::Variant),
    Fusion(fusion::Variant),
    GSeries(gseries::Variant),
    HyperX(hyperx::Variant),
    /// Whether it goes through the receiver.
    Incott(bool),
    Keychron(keychron::Variant),
    Kludge(kludge::Variant),
    /// HECATE, through its receiver.
    G3m,
    /// Darmoshark, through its receiver.
    M3,
    /// Turtle Beach, over the cable.
    Mc7,
    Mchose(mchose::Variant),
    Rapoo(rapoo::Variant),
    /// Mad Catz: only its lights.
    Rat8,
    Redragon(redragon::Variant),
    /// Whether it goes through the receiver.
    Royuan(royuan::Variant),
    Shark(shark::Variant),
    Xctech,
    Yjx(yjx::Variant),
    /// 0 wired, 1 through the receiver.
    BitMouse(bitmouse::Target),
    /// Lighting only.
    Light(lights::Variant),
    /// Not mice: mats, docks, stands and speakers with lights.
    Mat(mats::Variant),
}

#[cfg(test)]
pub(crate) fn fake(i: usize, port: Box<dyn Port>) -> Box<dyn Driver> {
    Box::new(Mouse::new(&MODELS[i], Dev::new(Io::new(port, None), vec![4, 5])))
}

fn find(vid: u16, pid: u16) -> Option<&'static Model> {
    MODELS.iter().find(|m| (m.vid, m.pid) == (vid, pid))
}

fn fits(at: At, page: u16, usage: u16, interface: i32) -> bool {
    // A device with a single interface does not number it.
    let on = |n: i32| interface == n || (n == 0 && interface < 0);
    match at {
        At::Exact(n, p, u) => on(n) && (page, usage) == (p, u),
        At::Page(n, p) => on(n) && page == p,
        At::Usage(p, u) => (page, usage) == (p, u),
        At::Interface(n) => on(n),
        At::Vendor(p) => page == p,
        At::Private => page >= 0xff00,
        At::Report(_) => true,
    }
}

/// On Windows each collection is a device: the vendor one goes before the mouse one, which the system does not allow writing to.
fn candidates<'a>(all: &'a [DeviceInfo], m: &Model) -> Vec<&'a DeviceInfo> {
    let mut c: Vec<_> = all.iter().filter(|d| (d.vendor_id(), d.product_id()) == (m.vid, m.pid) && fits(m.at, d.usage_page(), d.usage(), d.interface_number())).collect();
    c.sort_by_key(|d| d.usage_page() < 0xff00);
    // Wired, it has two alike and only the last one takes commands.
    if let Proto::Incott(_) = m.proto {
        c.reverse();
    }
    c
}

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    MODELS.iter().filter_map(|m| candidates(all, m).first().copied()).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = find(d.vendor_id(), d.product_id()).ok_or(Error::Offline)?;
    let mut failed = None;
    for d in candidates(all, model) {
        let dev = match crate::device::open(api, d) {
            Ok(dev) => dev,
            Err(e) => {
                failed.get_or_insert(io(e));
                continue;
            }
        };
        let reports = declared(&dev);
        if matches!(model.at, At::Report(r) if !reports.contains(&r)) {
            continue;
        }
        let port = Hid { dev, path: d.path().into() };
        // Any usage with a 0.
        let own = d.interface_number();
        let (interface, page, usage) = match model.proto {
            Proto::Compx(v) if v.reply == 9 => (own, 0xff01, 0),
            Proto::CorsairLegacy(_) => (0, 0xffc2, 0),
            Proto::Mc7 => (1, 0xff01, 0),
            Proto::Shark(_) => (own, 0x0a, 0),
            Proto::Rapoo(v) if v.full() => (own, 0xff00, 0x0f),
            _ => (own, 0, 0),
        };
        let back = all.iter().find(|b| page != 0 && (b.vendor_id(), b.product_id(), b.interface_number(), b.usage_page()) == (model.vid, model.pid, interface, page) && (usage == 0 || b.usage() == usage) && b.path() != d.path());
        let port: Box<dyn Port> = match back {
            Some(b) => Box::new(Split { out: port, back: Hid { dev: crate::device::open(api, b).map_err(io)?, path: b.path().into() }, features: usage != 0 }),
            None => Box::new(port),
        };
        let model = match (model.vid, model.pid) {
            (0x0b05, models::OMNI) => {
                let same = all.iter().filter(|o| (o.vendor_id(), o.product_id(), o.interface_number()) == (model.vid, model.pid, d.interface_number()));
                let mut open = std::iter::once(d).chain(same).filter_map(|o| Some(Hid { dev: crate::device::open(api, o).ok()?, path: o.path().into() }));
                let Some(list) = open.find(|h| declared(&h.dev).contains(&1)) else { return Ok(vec![]) };
                let Some(m) = asus::paired(&Io::new(Box::new(list), None))? else { return Ok(vec![]) };
                m
            }
            (0x0b05, models::HARPE_2_AIR) if d.product_string().is_some_and(|n| n.to_uppercase().contains("EXTREME")) => models::EXTREME,
            _ => model,
        };
        return Ok(vec![Box::new(Mouse::new(model, Dev::new(Io::new(port, None), reports)))]);
    }
    Err(failed.unwrap_or_else(|| Error::Io("its configuration interface was not found".into())))
}

/// Devices that answer through another collection, which Windows opens separately.
struct Split {
    out: Hid,
    back: Hid,
    /// Whether it also gives the `feature` reports.
    features: bool,
}

impl Port for Split {
    fn write(&self, data: &[u8]) -> Result<()> {
        self.out.write(data)
    }
    fn feature(&self, data: &[u8]) -> Result<()> {
        self.out.feature(data)
    }
    fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
        if self.features { self.back.get_feature(buf) } else { self.out.get_feature(buf) }
    }
    fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
        self.back.read(buf, ms)
    }
    fn input(&self, buf: &mut [u8]) -> Result<usize> {
        self.out.input(buf)
    }
}

fn declared(dev: &hidapi::HidDevice) -> Vec<u8> {
    let mut b = [0; 4096];
    dev.get_report_descriptor(&mut b).map(|n| report_ids(&b[..n.min(b.len())])).unwrap_or_default()
}

/// Report numbers declared by a HID descriptor.
pub(crate) fn report_ids(mut d: &[u8]) -> Vec<u8> {
    let mut ids = Vec::new();
    while let [head, rest @ ..] = d {
        let size = match head {
            0xfe => 2 + rest.first().map_or(0, |n| *n as usize),
            h => [0, 1, 2, 4][(h & 3) as usize],
        };
        if *head == 0x85 && let Some(id) = rest.first() {
            ids.push(*id);
        }
        d = rest.get(size..).unwrap_or_default();
    }
    ids
}

/// Last values sent to the lights, which many models cannot read back.
#[derive(Clone, Default)]
struct Lit {
    effects: Vec<(usize, Input)>,
    bright: Option<u8>,
}

pub struct Dev {
    io: Io,
    reports: Vec<u8>,
    lit: RefCell<Lit>,
    /// Number of the mouse behind the receiver and whether it has profiles, as last read.
    heard: Cell<(u8, bool)>,
}

impl Dev {
    fn new(io: Io, reports: Vec<u8>) -> Self {
        Dev { io, reports, lit: RefCell::default(), heard: Cell::default() }
    }

    fn port(&self) -> &dyn Port {
        &*self.io.main
    }

    /// `feature` report of at least `min` bytes, counting its number.
    fn get(&self, id: u8, len: usize, min: usize) -> Result<Vec<u8>> {
        let mut b = vec![0; len];
        b[0] = id;
        let n = self.port().get_feature(&mut b)?;
        b.truncate(n);
        if n < min { rejected("incomplete response") } else { Ok(b) }
    }

    /// Zero-pads up to `len`.
    fn set(&self, data: &[u8], len: usize) -> Result<()> {
        self.port().feature(&padded(data, len))
    }

    /// Sends the effect or the brightness, in percent. Both travel in the same message, so the last ones are remembered.
    fn light(&self, zones: &[Zone], id: &str, i: &Input, send: impl Fn(usize, &Input, u8) -> Result<()>) -> Result<()> {
        let mut lit = self.lit.borrow_mut();
        if id == "brightness" {
            if lit.effects.is_empty() {
                return invalid("choose a light effect first");
            }
            for (at, i2) in &lit.effects {
                send(*at, i2, i.n as u8)?;
            }
            lit.bright = Some(i.n as u8);
            return Ok(());
        }
        let Some(at) = zones.iter().position(|z| z.0 == id) else { return invalid("unknown setting") };
        send(at, i, lit.bright.unwrap_or(100))?;
        lit.effects.retain(|(z, _)| *z != at);
        lit.effects.push((at, i.clone()));
        Ok(())
    }
}

/// Id and name.
type Zone = (&'static str, &'static str);
const WHOLE: &[Zone] = &[("light", "Effect")];

/// Zones go before brightness: when restoring settings, brightness needs to know the effect.
fn light_settings(zones: &[Zone], effects: &[EffectOpt], bright: bool) -> Vec<Setting> {
    let mut s: Vec<Setting> = zones.iter().map(|z| effect(z.0, z.1, effects)).collect();
    if bright {
        s.push(brightness(100));
    }
    s
}

fn brightness(max: u16) -> Setting {
    span("brightness", LIGHT, "Brightness", 0, max, 1, if max == 100 { "%" } else { "" })
}

fn effect(id: &'static str, label: &str, effects: &[EffectOpt]) -> Setting {
    unread(id, LIGHT, label, Kind::Effect { options: effects.to_vec(), keys: Vec::new() }, "")
}

const fn fx(value: &'static str, label: &'static str, colors: u8, speed: bool, direction: bool) -> EffectOpt {
    EffectOpt { value, label, colors, speed, direction, keys: false, exact: true }
}

const OFF: EffectOpt = fx("off", "Off", 0, false, false);
const STATIC: EffectOpt = fx("static", "Static", 1, false, false);
/// With and without speed.
const BREATHING: EffectOpt = fx("breathing", "Breathing", 1, true, false);
const BREATHING_PLAIN: EffectOpt = fx("breathing", "Breathing", 1, false, false);
const SPECTRUM: EffectOpt = fx("spectrum", "Color cycle", 0, true, false);
const SPECTRUM_PLAIN: EffectOpt = fx("spectrum", "Color cycle", 0, false, false);
const WAVE: EffectOpt = fx("wave", "Tide", 0, true, false);
const REACTIVE_PLAIN: EffectOpt = fx("reactive", "Reactive", 1, false, false);

/// Slow, medium or fast.
fn pace<T: Copy>(i: &Input, v: [T; 3]) -> T {
    v[(i.speed.clamp(1, 3) - 1) as usize]
}

/// Maps a percentage to the device scale.
fn scale(percent: u8, max: u8) -> u8 {
    ((percent.min(100) as u32 * max as u32 + 50) / 100) as u8
}

pub(crate) const PROFILE: &str = "Profile";
pub(crate) const OF_PROFILE: &str = "The other settings belong to the active profile.";
const PERFORMANCE: &str = "Performance";
const STAGES: &str = "DPI stages";

const DPI: [&str; 8] = ["dpi_1", "dpi_2", "dpi_3", "dpi_4", "dpi_5", "dpi_6", "dpi_7", "dpi_8"];
/// Color of the light in each stage.
const COLORS: [&str; 8] = ["dpi_color_1", "dpi_color_2", "dpi_color_3", "dpi_color_4", "dpi_color_5", "dpi_color_6", "dpi_color_7", "dpi_color_8"];
/// Setting that holds the function of every button.
const BUTTONS: &str = "buttons";
pub(crate) const NAMES: [&str; 24] = [
    "Button 1", "Button 2", "Button 3", "Button 4", "Button 5", "Button 6", "Button 7", "Button 8", "Button 9", "Button 10", "Button 11", "Button 12", "Button 13", "Button 14", "Button 15", "Button 16", "Button 17", "Button 18", "Button 19",
    "Button 20", "Button 21", "Button 22", "Button 23", "Button 24",
];

/// Position of `dpi_3` in its list.
/// The nearest multiple.
fn round(n: u16, step: u16) -> u16 {
    ((n as u32 + step as u32 / 2) / step as u32 * step as u32).min(u16::MAX as u32) as u16
}

fn place(ids: &[&str], id: &str) -> Option<usize> {
    ids.iter().position(|i| *i == id)
}

fn span(id: &'static str, group: &'static str, label: &str, min: u16, max: u16, step: u16, unit: &'static str) -> Setting {
    unread(id, group, label, Kind::Range { min: min as f64, max: max as f64, step: step as f64, unit }, "")
}

fn stage(i: usize, min: u16, max: u16, step: u16) -> Setting {
    span(DPI[i], STAGES, &format!("Stage {}", i + 1), min, max, step, "")
}

fn stage_color(i: usize, rgb: [u8; 3]) -> Setting {
    with(effect(COLORS[i], &format!("Color, stage {}", i + 1), &[STATIC]), json!({"effect": "static", "colors": [hex(&rgb)]}))
}

/// A device value outside the allowed range stays unknown.
fn known(s: Setting, value: impl Into<Value>) -> Setting {
    let v = value.into();
    if check(&s.kind, &v).is_ok() { with(s, v) } else { s }
}

/// Numbered from 1.
fn nth(id: &'static str, group: &'static str, label: &str, n: u8) -> Setting {
    unread(id, group, label, Kind::Choice { options: (1..=n).map(|i| opt(i, i.to_string())).collect() }, "")
}

fn profile(n: u8, active: u8) -> Setting {
    Setting { help: OF_PROFILE, ..known(nth("profile", PROFILE, "Active profile", n), active) }
}

fn doze(seconds: &[u16]) -> Setting {
    let name = |s: u16| match s {
        0 => "Never".into(),
        1..60 => format!("{s} s"),
        _ => format!("{} min", s / 60),
    };
    unread("sleep", "Power", "Sleep when idle after", Kind::Choice { options: seconds.iter().map(|s| opt(*s, name(*s))).collect() }, "")
}

fn rate(hz: &[u16]) -> Setting {
    unread("rate", PERFORMANCE, "Polling rate", Kind::Choice { options: hz.iter().map(|r| opt(*r, format!("{r} Hz"))).collect() }, "")
}

/// Device code and what it does.
type Act = (u32, &'static str);

pub(crate) fn text(code: u32) -> String {
    format!("{code:08x}")
}

fn actions(a: &[Act]) -> Vec<Action> {
    a.iter().map(|a| Action { group: "Mouse and media", label: a.1.into(), value: text(a.0) }).collect()
}

/// Keys with modifiers: `prefix` takes the first two bytes and the third holds the modifiers.
pub(crate) fn key_actions(prefix: u16) -> impl Iterator<Item = Action> {
    usages::all().into_iter().map(move |u| {
        let low = if u.key >= usages::MODIFIERS { 0x100 << (u.key - usages::MODIFIERS) } else { u.key as u32 };
        Action { group: u.group, label: u.label, value: text((prefix as u32) << 16 | low) }
    })
}

/// No keys with modifiers: no code starts like this.
const NO_COMBO: &str = "none";

/// `now` holds one list of codes per layer. A button without a name keeps its number but is not shown.
fn buttons(names: &[&'static str], actions: Vec<Action>, layers: &[&'static str], combo: &'static str, now: &[Vec<u32>]) -> Setting {
    let there = || names.iter().enumerate().filter(|n| !n.1.is_empty());
    let keys = there().map(|(i, label)| Key::new(i as u8 + 1, label, (i / 8) as u8, (i % 8) as f32 * 2.0, 2.0)).collect();
    let value: serde_json::Map<_, _> = there().map(|(i, _)| ((i + 1).to_string(), ["n", "f"].iter().zip(now).map(|(l, codes)| (l.to_string(), text(codes[i]).into())).collect::<serde_json::Map<_, _>>().into())).collect();
    with(unread(BUTTONS, "Buttons", "Button assignments", Kind::KeyMap { keys, actions, layers: layers.to_vec(), combo }, "At least one button must remain left click."), value)
}

const ALONE: &[&str] = &["Normal"];

/// Is it one of the offered functions, or one of their keys with modifiers?
pub(crate) fn offered(actions: &[Action], combo: &str, code: &str) -> bool {
    let has = |c: &str| actions.iter().any(|a| a.value == c);
    let mods = |rest: &str| rest.len() == 4 && if &rest[2..] == "00" { &rest[..2] != "00" } else { has(&format!("{combo}00{}", &rest[2..])) };
    has(code) || code.is_ascii() && code.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) && code.strip_prefix(combo).is_some_and(mods)
}

/// Requested changes compared with what was read.
pub(crate) fn changes(s: &Setting, v: &Value) -> Result<Vec<(usize, usize, u32)>> {
    let Kind::KeyMap { keys, actions, layers, combo } = &s.kind else { return invalid("unknown setting") };
    let Some(v) = v.as_object() else { return invalid("expected an object") };
    let mut out = Vec::new();
    for (key, wanted) in v {
        let Some(i) = key.parse::<usize>().ok().filter(|i| keys.iter().any(|k| k.id as usize == *i)) else { return invalid("unknown button") };
        let Some(wanted) = wanted.as_object() else { return invalid("expected one object per button") };
        for (layer, code) in wanted {
            let Some(l) = ["n", "f"][..layers.len()].iter().position(|l| l == layer) else { return invalid("unknown layer") };
            let old = &s.value[i.to_string()][layer];
            if code == old && !code.is_null() {
                continue;
            }
            let Some(code) = code.as_str().filter(|c| offered(actions, combo, c)) else { return invalid("unknown function") };
            if !s.value.is_null() && !old.as_str().is_some_and(|o| offered(actions, combo, o)) {
                return invalid("that button has a function from another program that could not be restored");
            }
            out.push((l, i - 1, u32::from_str_radix(code, 16).map_err(|_| Error::Invalid("unknown function".into()))?));
        }
    }
    Ok(out)
}

/// Applies the changes. Without any left click they could not be undone with the mouse. Returns them in the order to
/// write them one by one: new left clicks first, so that a cut halfway never leaves it without one.
fn remap(now: &mut [Vec<u32>], i: &Input, left: u32) -> Result<Vec<(usize, usize, u32)>> {
    for (layer, at, code) in &i.buttons {
        match now.get_mut(*layer).and_then(|l| l.get_mut(*at)) {
            Some(c) => *c = *code,
            None => return invalid("unknown button"),
        }
    }
    if !now.first().is_some_and(|l| l.contains(&left)) {
        return invalid("no button would be left click");
    }
    let mut order = i.buttons.clone();
    order.sort_by_key(|(layer, _, code)| (*layer, *code) != (0, left));
    Ok(order)
}

fn word(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

/// The vertical axis follows the one shown, unless it was set apart.
pub(crate) fn vertical(x: u16, y: u16, new: u16) -> u16 {
    if y == x || matches!(y, 0 | 0xffff) { new } else { y }
}

/// Going from `used` stages to `n`: one that was never written takes the last good one.
fn fill(stages: &mut [u8], size: usize, used: usize, n: usize, empty: impl Fn(&[u8]) -> bool) {
    let Some(last) = (0..used).rev().find(|i| !empty(&stages[size * i..][..size])) else { return };
    for i in used..n {
        if empty(&stages[size * i..][..size]) {
            stages.copy_within(size * last..size * (last + 1), size * i);
        }
    }
}

struct Mouse {
    model: &'static Model,
    dev: Dev,
    /// Settings described by the last read, used to check what is about to be written.
    seen: Vec<Setting>,
}

impl Mouse {
    fn new(model: &'static Model, dev: Dev) -> Self {
        Mouse { model, dev, seen: Vec::new() }
    }
}

impl Driver for Mouse {
    fn id(&self) -> String {
        format!("{:04x}-{:04x}", self.model.vid, self.model.pid)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        if let Proto::Mat(_) = self.model.proto { "accessory" } else { "mouse" }
    }
    fn again(&mut self) -> Option<std::time::Duration> {
        match self.model.proto {
            Proto::Light(v) | Proto::Mat(mats::Variant::Same(v)) => lights::again(&self.dev, v),
            _ => None,
        }
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let d = &self.dev;
        let r = match self.model.proto {
            Proto::Aerox(v) => aerox::read(d, v),
            Proto::Asus(v) => asus::read(d, &v),
            Proto::Aula(v) => aula::read(d, v),
            Proto::Bykc(air) => bykc::read(d, air),
            Proto::Cherry(v) => cherry::read(d, v),
            Proto::Glorious => glorious::read(d),
            Proto::Aurora(v) => aurora::read(d, v),
            Proto::SteelSeries(v) => steelseries::read(d, v),
            Proto::SinoWealth => sinowealth::read(d, self.model.pid),
            Proto::Roccat(v) => roccat::read(d, v),
            Proto::KoneAir => kone_air::read(d),
            Proto::Other(v) => others::read(d, v),
            Proto::Pending(v) => pending::read(d, v),
            Proto::Compx(v) => compx::read(d, v),
            Proto::BitMouse(v) => bitmouse::read(d, v),
            Proto::Corsair(v) => corsair::read(d, v),
            Proto::CorsairLegacy(v) => corsair_legacy::read(d, v),
            Proto::Endgame(v) => endgame::read(d, v),
            Proto::Esports(v) => esports::read(d, v),
            Proto::Evga(v) => evga::read(d, v),
            Proto::Fusion(v) => fusion::read(d, v),
            Proto::GSeries(v) => gseries::read(d, v),
            Proto::HyperX(v) => hyperx::read(d, v),
            Proto::Incott(v) => incott::read(d, v),
            Proto::Kludge(v) => kludge::read(d, v),
            Proto::Keychron(v) => keychron::read(d, v, self.model.pid),
            Proto::G3m => g3m::read(d),
            Proto::M3 => m3::read(d),
            Proto::Mc7 => mc7::read(d),
            Proto::Mchose(v) => mchose::read(d, v),
            Proto::Rapoo(v) => rapoo::read(d, v),
            Proto::Rat8 => rat8::read(d),
            Proto::Redragon(v) => redragon::read(d, v),
            Proto::Royuan(v) => royuan::read(d, v),
            Proto::Shark(v) => shark::read(d, v),
            Proto::Xctech => xctech::read(d),
            Proto::Yjx(v) => yjx::read(d, v),
            Proto::Light(v) => Ok(lights::read(v)),
            Proto::Mat(v) => mats::read(d, v),
        };
        self.seen = r.clone().unwrap_or_default();
        r
    }
    fn read_battery(&mut self, last: &[Setting]) -> Result<Option<Vec<Setting>>> {
        let d = &self.dev;
        let now = match self.model.proto {
            Proto::Aerox(v) => aerox::battery_only(d, v, last),
            Proto::Asus(v) => asus::charge(d, &v),
            Proto::Aurora(_) => aurora::charge(d),
            Proto::BitMouse(v) => bitmouse::charge(d, v, last),
            Proto::Compx(v) => compx::charge(d, v, last),
            Proto::Corsair(v) => corsair::charge(d, v),
            Proto::Fusion(v) => fusion::charge(d, v),
            Proto::HyperX(v) => hyperx::charge(d, v),
            Proto::Keychron(v) => keychron::charge(d, v),
            _ => return Ok(None),
        };
        Ok(recharged_with(last, now?))
    }
    fn stored(&self, id: &str) -> bool {
        matches!(id, "profile" | BUTTONS | "macros")
    }
    fn reloads(&self, id: &str) -> bool {
        // Only one of them can be the one that loads the rest.
        id == "profile" || id == "rate" && matches!(self.model.proto, Proto::Rapoo(v) if !v.full())
    }
    fn per_profile(&self, id: &str) -> bool {
        !match self.model.proto {
            Proto::Asus(_) => asus::common(id),
            Proto::Aurora(_) => aurora::common(id),
            Proto::Bykc(_) => !matches!(id, "rate" | "rate_air" | "dpi_stage"),
            // It belongs to the receiver.
            Proto::Compx(_) => id == "long_range",
            Proto::Fusion(_) => fusion::common(id),
            Proto::Royuan(_) => royuan::common(id),
            Proto::KoneAir => id == "light_dim",
            Proto::Mc7 => matches!(id, "lod" | "debounce" | "sleep" | "saver" | "vibration" | "bright_screen"),
            Proto::Rapoo(_) => id == "macros",
            Proto::SinoWealth => id == "debounce",
            _ => false,
        }
    }
    fn fit(&self, id: &str, v: &Value) -> Value {
        if id == "macros" && matches!(self.model.proto, Proto::Rapoo(_)) {
            return macros::join_waits(v);
        }
        if id == BUTTONS && matches!(self.model.proto, Proto::Keychron(_)) {
            return keychron::fit(v);
        }
        let Some(n) = v.as_f64().filter(|n| place(&DPI, id).is_some() && n.fract() == 0.0 && (0.0..=65535.0).contains(n)) else { return v.clone() };
        match self.model.proto {
            Proto::Compx(c) => {
                let max = self.seen.iter().find(|s| s.id == id).map_or(0.0, |s| if let Kind::Range { max, .. } = s.kind { max } else { 0.0 });
                compx::fit(c, max, n as u16)
            }
            Proto::Cherry(v) => cherry::fit(v, n as u16),
            Proto::Endgame(_) => endgame::fit(n as u16),
            Proto::Pending(v) => pending::fit(v, n as u16),
            // From here on it goes in steps of 50.
            Proto::Rapoo(rapoo::Variant::Vt { fine: true, .. }) if n >= 10050.0 => (n as u16).saturating_add(25) / 50 * 50,
            Proto::Redragon(r) => redragon::fit(r, n as u16),
            Proto::Shark(_) => shark::fit(&self.seen, id, n as u16),
            _ => n as u16,
        }
        .into()
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if self.seen.is_empty() {
            self.read()?;
        }
        let Some(s) = self.seen.iter().find(|s| s.id == id) else { return invalid("unknown setting") };
        let i = match &s.kind {
            Kind::KeyMap { .. } => Input { buttons: changes(s, v)?, ..Default::default() },
            Kind::Macros { max, repeat, .. } => Input { macros: macros::parse(v, *max, *repeat)?, ..Default::default() },
            k => check(k, v)?,
        };
        // Where they cannot be read, no changes means the factory functions.
        if id == BUTTONS && i.buttons.is_empty() && !s.value.is_null() {
            return Ok(());
        }
        let d = &self.dev;
        match self.model.proto {
            Proto::Aerox(v) => aerox::write(d, v, id, &i),
            Proto::Asus(v) => asus::write(d, &v, id, &i),
            Proto::Aula(v) => aula::write(d, v, id, &i),
            Proto::Bykc(air) => bykc::write(d, air, id, &i),
            Proto::Cherry(v) => cherry::write(d, v, id, &i),
            Proto::Glorious => glorious::write(d, id, &i),
            Proto::Aurora(v) => aurora::write(d, v, id, &i),
            Proto::SteelSeries(v) => steelseries::write(d, v, id, &i),
            Proto::SinoWealth => sinowealth::write(d, self.model.pid, id, &i),
            Proto::Roccat(v) => roccat::write(d, v, id, &i),
            Proto::KoneAir => kone_air::write(d, id, &i),
            Proto::Other(v) => others::write(d, v, id, &i),
            Proto::Pending(v) => pending::write(d, v, id, &i),
            Proto::Compx(v) => compx::write(d, v, id, &i),
            Proto::BitMouse(v) => bitmouse::write(d, v, id, &i),
            Proto::Corsair(v) => corsair::write(d, v, id, &i),
            Proto::CorsairLegacy(v) => corsair_legacy::write(d, v, id, &i),
            Proto::Endgame(v) => endgame::write(d, v, id, &i),
            Proto::Esports(v) => esports::write(d, v, id, &i),
            Proto::Evga(v) => evga::write(d, v, id, &i),
            Proto::Fusion(v) => fusion::write(d, v, id, &i),
            Proto::GSeries(v) => gseries::write(d, v, id, &i),
            Proto::HyperX(v) => hyperx::write(d, v, id, &i),
            Proto::Incott(_) => incott::write(d, id, &i),
            Proto::Kludge(v) => kludge::write(d, v, id, &i),
            Proto::Keychron(v) => keychron::write(d, v, self.model.pid, id, &i),
            Proto::G3m => g3m::write(d, id, &i),
            Proto::M3 => m3::write(d, id, &i),
            Proto::Mc7 => mc7::write(d, id, &i),
            Proto::Mchose(v) => mchose::write(d, v, id, &i),
            Proto::Rapoo(v) => rapoo::write(d, v, id, &i),
            Proto::Rat8 => rat8::write(d, id, &i),
            Proto::Redragon(v) => redragon::write(d, v, id, &i),
            Proto::Royuan(v) => royuan::write(d, v, id, &i),
            Proto::Shark(_) => shark::write(d, id, &i),
            Proto::Xctech => xctech::write(d, id, &i),
            Proto::Yjx(v) => yjx::write(d, v, id, &i),
            Proto::Light(v) => lights::write(d, v, id, &i),
            Proto::Mat(v) => mats::write(d, v, id, &i),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::headsets::fake::Fake;
    use std::{collections::VecDeque, rc::Rc};

    /// Fake mouse, already read if `replies` provides the data.
    pub struct Test {
        fake: Fake,
        mouse: RefCell<Mouse>,
        pub seen: Vec<Setting>,
    }

    impl Test {
        fn bare(model: &'static Model, replies: &[&[u8]]) -> (Fake, Mouse) {
            let fake = Fake::default();
            fake.0.borrow_mut().replies = replies.iter().map(|r| r.to_vec()).collect();
            (fake.clone(), Mouse::new(model, Dev::new(fake.io(), vec![4, 5])))
        }

        #[track_caller]
        fn with(model: &'static Model, replies: &[&[u8]]) -> Test {
            let (fake, mut mouse) = Self::bare(model, replies);
            let seen = mouse.read().unwrap();
            fake.sent();
            Test { fake, mouse: mouse.into(), seen }
        }

        #[track_caller]
        pub fn new<const N: usize>(proto: Proto, replies: [&[u8]; N]) -> Test {
            Self::pid(proto, 0, replies)
        }

        #[track_caller]
        pub fn pid<const N: usize>(proto: Proto, pid: u16, replies: [&[u8]; N]) -> Test {
            Self::with(Box::leak(Box::new(Model { vid: 0, pid, name: "", at: At::Interface(0), proto })), &replies)
        }

        pub fn replies<const N: usize>(&self, replies: [&[u8]; N]) {
            self.fake.0.borrow_mut().replies = replies.iter().map(|r| r.to_vec()).collect();
        }

        /// Reads again, as after a change that loads other settings.
        #[track_caller]
        pub fn again(&self) -> Vec<Setting> {
            let s = self.mouse.borrow_mut().read().unwrap();
            self.fake.sent();
            s
        }

        pub fn has(&self, id: &str) -> bool {
            self.seen.iter().any(|s| s.id == id)
        }

        /// How long until the lights have to be sent once more, and what was sent.
        pub fn beat(&self) -> (Option<std::time::Duration>, Vec<(Vec<u8>, usize)>) {
            (self.mouse.borrow_mut().again(), self.fake.sent())
        }

        /// Fails without sending any report of that size.
        #[track_caller]
        pub fn refuses(&self, id: &str, v: Value, len: usize) {
            assert!(self.mouse.borrow_mut().write(id, &v).is_err(), "{id} {v}");
            assert!(self.fake.sent().iter().all(|s| s.1 != len), "{id} {v}");
        }
    }

    pub fn val(t: &Test, id: &str) -> Value {
        t.seen.iter().find(|s| s.id == id).unwrap_or_else(|| panic!("missing {id}")).value.clone()
    }

    /// Writes and compares what was sent, without trailing zeros and with its size.
    #[track_caller]
    pub fn ok(t: &Test, id: &str, v: Value, want: &[(&[u8], usize)]) {
        assert_eq!(t.mouse.borrow_mut().write(id, &v), Ok(()), "{id} {v}");
        assert_eq!(t.fake.sent(), trimmed(want), "{id} {v}");
    }

    pub fn trimmed(want: &[(&[u8], usize)]) -> Vec<(Vec<u8>, usize)> {
        want.iter().map(|(b, n)| (b[..b.iter().rposition(|x| *x != 0).map_or(0, |i| i + 1)].to_vec(), *n)).collect()
    }

    /// Fake mouse that answers according to what it receives.
    #[derive(Clone)]
    pub struct Sim<S>(Rc<RefCell<SimState<S>>>);
    struct SimState<S> {
        pub state: S,
        answer: fn(&mut S, &[u8]) -> Vec<Vec<u8>>,
        queue: VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
        /// What it says from time to time on its own.
        says: Vec<u8>,
        paused: u64,
        /// How many answers are left until the one that arrives wrong, and how.
        spoil: Option<(usize, usize)>,
    }

    impl<S> Port for Sim<S> {
        fn write(&self, data: &[u8]) -> Result<()> {
            let mut s = self.0.borrow_mut();
            s.sent.push(data.to_vec());
            let r = (s.answer)(&mut s.state, data);
            s.queue.extend(r);
            Ok(())
        }
        fn feature(&self, data: &[u8]) -> Result<()> {
            self.write(data)
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            self.input(buf)
        }
        fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
            if ms > 5 && self.0.borrow().queue.is_empty() {
                let says = self.0.borrow().says.clone();
                self.0.borrow_mut().queue.push_back(says);
            }
            if ms <= 5 { Ok(0) } else { self.input(buf) }
        }
        fn input(&self, buf: &mut [u8]) -> Result<usize> {
            let mut s = self.0.borrow_mut();
            let mut r = s.queue.pop_front().unwrap_or_default();
            s.spoil = match s.spoil {
                Some((0, how)) => {
                    crate::fuzz::spoil(&mut r, how);
                    None
                }
                other => other.map(|(left, how)| (left - 1, how)),
            };
            let n = r.len().min(buf.len());
            buf[..n].copy_from_slice(&r[..n]);
            Ok(n)
        }
        fn pause(&self, ms: u64) {
            self.0.borrow_mut().paused += ms;
        }
    }

    impl<S: 'static + Clone> Sim<S> {
        pub fn new(state: S, answer: fn(&mut S, &[u8]) -> Vec<Vec<u8>>) -> Self {
            Sim(Rc::new(RefCell::new(SimState { state, answer, queue: VecDeque::new(), sent: vec![], says: vec![], paused: 0, spoil: None })))
        }
        pub fn dev(&self) -> Dev {
            Dev::new(Io::new(Box::new(self.clone()), None), vec![8])
        }
        pub fn mouse(&self, proto: Proto) -> SimMouse<S> {
            self.mouse_at(proto, self.dev())
        }
        pub fn mouse_at(&self, proto: Proto, dev: Dev) -> SimMouse<S> {
            self.mouse_of(0, proto, dev)
        }
        pub fn mouse_of(&self, pid: u16, proto: Proto, dev: Dev) -> SimMouse<S> {
            let model = Box::leak(Box::new(Model { vid: 0, pid, name: "", at: At::Interface(0), proto }));
            SimMouse { sim: self.clone(), mouse: Mouse::new(model, dev) }
        }
        pub fn sent(&self) -> Vec<Vec<u8>> {
            std::mem::take(&mut self.0.borrow_mut().sent)
        }
        /// Milliseconds waited since the last time asked.
        pub fn paused(&self) -> u64 {
            std::mem::take(&mut self.0.borrow_mut().paused)
        }
        pub fn says(&self, b: &[u8]) {
            self.0.borrow_mut().says = b.to_vec();
        }
        pub fn edit(&self, f: impl FnOnce(&mut S)) {
            f(&mut self.0.borrow_mut().state)
        }
    }

    pub struct SimMouse<S> {
        pub sim: Sim<S>,
        mouse: Mouse,
    }

    impl<S: 'static + Clone> SimMouse<S> {
        #[track_caller]
        pub fn all(&mut self) -> Vec<Setting> {
            self.mouse.read().unwrap()
        }
        pub fn driver(&mut self) -> &mut dyn Driver {
            &mut self.mouse
        }
        /// What is really stored when asked for a DPI.
        pub fn fit(&self, id: &str, n: u16) -> u16 {
            self.mouse.fit(id, &json!(n)).as_u64().unwrap() as u16
        }
        pub fn fails(&mut self) -> bool {
            let last = self.mouse.seen.clone();
            let alone = self.mouse.read_battery(&last);
            let r = self.mouse.read();
            assert!(!matches!(r, Err(Error::Offline)) || matches!(alone, Ok(None) | Err(Error::Offline)));
            r.is_err()
        }
        #[track_caller]
        pub fn val(&mut self, id: &str) -> Value {
            self.all().into_iter().find(|s| s.id == id).unwrap_or_else(|| panic!("missing {id}")).value
        }
        pub fn has(&mut self, id: &str) -> bool {
            self.all().iter().any(|s| s.id == id)
        }
        /// Writes what the setting offers and returns what was sent.
        pub fn set(&mut self, id: &str, v: Value) -> Result<Vec<Vec<u8>>> {
            self.all();
            self.sim.sent();
            let r = self.mouse.write(id, &v);
            let sent = self.sim.sent();
            r.map(|()| sent)
        }
        /// Everything offered can be written and reads back the same.
        #[track_caller]
        pub fn round(&mut self, skip: &[&str]) {
            for s in self.all() {
                // An empty list is a valid value.
                if let Kind::Macros { .. } = s.kind {
                    continue;
                }
                for v in extremes(&s) {
                    let v = v.as_f64().map_or(v, |n| json!(n as i32));
                    self.set(s.id, v.clone()).unwrap_or_else(|e| panic!("{} {v}: {e:?}", s.id));
                    assert!(skip.contains(&s.id) || self.val(s.id) == v, "{} {v}", s.id);
                }
                for v in [json!(null), json!(-131), json!(70000), json!("x"), json!([])] {
                    assert!(self.set(s.id, v).is_err() && self.sim.sent().is_empty(), "{}", s.id);
                }
            }
            assert!(self.set("made_up", json!(1)).is_err());
            crate::fuzz::contract(&mut self.mouse, skip);
            self.spoiled();
            self.alone();
        }
        /// The battery alone leaves what was read as it was. Returns the orders of reading everything and of this.
        #[track_caller]
        pub fn alone(&mut self) -> (usize, usize) {
            self.sim.sent();
            let last = self.all();
            let whole = self.sim.sent().len();
            let now = self.mouse.read_battery(&last).unwrap();
            assert!(now.is_none_or(|now| json!(now) == json!(last)));
            let few = self.sim.sent().len();
            assert!(few <= whole);
            (whole, few)
        }
        /// With any one of the answers wrong, it reads or fails, and the next time it reads the same as before.
        #[track_caller]
        fn spoiled(&mut self) {
            let before = json!(self.all());
            for at in 0.. {
                let mut reached = false;
                // The first ones say what the rest is like: later, taking turns.
                for how in (0..crate::fuzz::SPOILS).filter(|how| at < 8 || how % 12 == at % 12) {
                    self.sim.0.borrow_mut().spoil = Some((at, how));
                    let _ = self.mouse.read();
                    let mut s = self.sim.0.borrow_mut();
                    s.queue.clear();
                    reached |= s.spoil.take().is_none();
                }
                assert_eq!(json!(self.all()), before, "answer {at}");
                if !reached {
                    break;
                }
            }
        }
    }

    #[test]
    fn table() {
        let mut ids: Vec<(u16, u16)> = MODELS.iter().map(|m| (m.vid, m.pid)).collect();
        ids.extend(crate::headsets::models::MODELS.iter().map(|m| (m.vid, m.pid)));
        ids.extend(crate::keyboards::ids());
        ids.extend(crate::razer_mice::MODELS.iter().map(|m| (0x1532, m.pid)));
        ids.extend(crate::razer_boards::MODELS.iter().map(|m| (0x1532, m.pid)));
        ids.sort_unstable();
        for p in ids.windows(2) {
            assert_ne!(p[0], p[1], "{:04x?} duplicated", p[0]);
        }
        // Razer and Logitech HID++ mice have their own drivers.
        assert!(MODELS.iter().all(|m| (m.vid != 0x1532 || matches!(m.proto, Proto::Mat(_))) && (m.vid == 0x046d) == matches!(m.proto, Proto::GSeries(_)) && !m.name.is_empty()));
        assert!(find(0x258a, 0x0036).is_some() && find(0x258a, 1).is_none());
    }

    #[test]
    fn interface() {
        assert!(fits(At::Exact(0, 1, 2), 1, 2, -1) && !fits(At::Exact(1, 1, 2), 1, 2, -1) && !fits(At::Exact(1, 1, 2), 1, 3, 1));
        assert!(fits(At::Page(2, 5), 5, 9, 2) && !fits(At::Page(2, 5), 5, 9, 0) && fits(At::Usage(5, 6), 5, 6, 7) && !fits(At::Interface(3), 0, 0, 2));
        assert!(fits(At::Private, 0xff01, 9, 1) && !fits(At::Private, 1, 2, 0));
        assert_eq!(report_ids(&[6, 0, 0xff, 0x85, 4, 0x27, 0x85, 9, 9, 9, 0xfe, 2, 0, 0x85, 8, 0x85, 5, 0xc0]), [4, 5]);
        for d in [&[][..], &[0x85], &[0xfe], &[0xfe, 200, 1], &[0x27, 1]] {
            assert!(report_ids(d).is_empty(), "{d:?}");
        }
    }

    /// Extreme values of each setting.
    fn extremes(s: &Setting) -> Vec<Value> {
        match &s.kind {
            Kind::Range { min, max, .. } => vec![json!(min), json!(max)],
            Kind::Choice { options } => options.iter().map(|o| o.value.clone()).collect(),
            Kind::Effect { options, .. } => options.iter().flat_map(|o| [(1, 1, "#000000"), (3, 2, "#ff80ff")].map(|(s, d, c)| json!({"effect": o.value, "colors": vec![c; o.colors as usize], "speed": s, "direction": d}))).collect(),
            Kind::Toggle => vec![json!(true), json!(false)],
            _ => vec![],
        }
    }

    /// Nothing described by unreadable devices is rejected, and foreign values send nothing.
    #[test]
    fn everything_can_be_written() {
        for m in MODELS {
            let mat = matches!(m.proto, Proto::Mat(v) if !matches!(v, mats::Variant::Razer(_) | mats::Variant::SenseAimo));
            if !mat && !matches!(m.proto, Proto::Light(_) | Proto::Other(others::Variant::Nubwo) | Proto::Roccat(roccat::Variant::BurstProAir)) {
                continue;
            }
            let t = Test::with(m, &[]);
            for (i, s) in t.seen.iter().enumerate() {
                assert!(t.seen[..i].iter().all(|b| b.id != s.id), "{} {} duplicated", m.name, s.id);
                for v in extremes(s) {
                    t.fake.0.borrow_mut().replies = vec![vec![1; 64]; 16].into();
                    assert_eq!(t.mouse.borrow_mut().write(s.id, &v), Ok(()), "{} {} {v}", m.name, s.id);
                    let sent = t.fake.sent();
                    // Its own lights are those it has when nothing is sent.
                    assert!((!sent.is_empty() || v["effect"] == "own") && sent.iter().all(|r| r.1 <= 579), "{} {} {v}", m.name, s.id);
                }
                for v in [json!(null), json!(-1), json!(70000), json!("x"), json!({"effect": "static", "colors": ["#12345"]}), json!({"effect": "nothing", "colors": []}), json!([])] {
                    t.refuses(s.id, v, usize::MAX);
                    assert!(t.fake.sent().is_empty());
                }
            }
            t.refuses("made_up", json!(1), usize::MAX);
        }
    }

    #[test]
    fn common_to_every_profile() {
        let ids = ["rate", "debounce", "sleep", "motion_sync", "lod", "dpi_1", "dpi_stage", "light", "long_range", BUTTONS];
        for m in MODELS {
            let mouse = Mouse::new(m, Dev::new(Fake::default().io(), vec![]));
            let common: Vec<_> = ids.into_iter().filter(|id| !mouse.per_profile(id)).collect();
            let want: &[&str] = match m.proto {
                Proto::Asus(_) => &["sleep"],
                Proto::Aurora(_) => &["light"],
                Proto::Bykc(_) => &["debounce", "sleep", "motion_sync", "lod", "dpi_1", "light", "long_range", BUTTONS],
                Proto::Compx(_) => &["long_range"],
                Proto::Mc7 => &["debounce", "sleep", "lod"],
                Proto::SinoWealth => &["debounce"],
                Proto::Fusion(_) => &ids[..4],
                Proto::Royuan(_) => &ids[..5],
                _ => &[],
            };
            assert_eq!(common, want, "{}", m.name);
        }
    }

    /// Short, empty, oversized or filler responses: no out-of-range access and no doubtful block is written.
    #[test]
    fn odd_responses() {
        for m in MODELS {
            for len in [0, 1, 2, 3, 6, 12, 28, 31, 41, 43, 64, 88, 123, 174, 520, 644, 1024, 3000] {
                for fill in [0u8, 1, 0xff] {
                    let r: Vec<Vec<u8>> = vec![vec![fill; len]; 40];
                    let r: Vec<&[u8]> = r.iter().map(Vec::as_slice).collect();
                    let (fake, mut mouse) = Test::bare(m, &r);
                    let seen = mouse.read().unwrap_or_default();
                    for s in &seen {
                        for v in extremes(s) {
                            fake.0.borrow_mut().replies = r.iter().map(|r| r.to_vec()).collect();
                            let _ = mouse.write(s.id, &v);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn button_remapping() {
        let (acts, codes) = (|| actions(&[(1, "Left"), (2, "Right")]), [vec![1, 9]]);
        let mut all = acts();
        all.extend(key_actions(0x2100));
        let s = buttons(&NAMES[..2], all.clone(), ALONE, "2100", &codes);
        for (code, good) in [("00000001", true), ("21000004", true), ("21000304", true), ("21000300", true), ("21000000", false), ("210003ff", false), ("2100é4", false), ("2100ABCD", false), ("00000003", false), ("", false)] {
            assert_eq!(offered(&all, "2100", code), good, "{code}");
        }
        assert_eq!(changes(&s, &json!({"1": {"n": "00000002"}, "2": {"n": "00000009"}})), Ok(vec![(0, 0, 2)]));
        for v in [json!(null), json!({"3": {}}), json!({"0": {}}), json!({"1": 5}), json!({"1": {"f": "00000002"}}), json!({"1": {"n": null}}), json!({"2": {"n": "00000002"}})] {
            assert!(changes(&s, &v).is_err(), "{v}");
        }
        let i = |b| Input { buttons: b, ..Default::default() };
        let mut now = [vec![1, 2]];
        assert_eq!(remap(&mut now, &i(vec![(0, 0, 2), (0, 1, 1)]), 1), Ok(vec![(0, 1, 1), (0, 0, 2)]));
        assert_eq!(now, [vec![2, 1]]);
        assert!(remap(&mut now, &i(vec![(0, 1, 2)]), 1).is_err() && remap(&mut now, &i(vec![(0, 5, 1)]), 1).is_err());
    }
}
