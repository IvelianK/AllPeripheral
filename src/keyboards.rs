// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Lighting for keyboards of several brands: effects stored by the device, and per-key color where sending it once is enough.
//! Protocols follow OpenRGB (GPL-2.0-or-later), except Wooting's.

/// Effects that run with the keyboard's colors or with one.
macro_rules! both {
    ($id:literal, $label:literal, $code:expr, $flags:expr) => {
        [fx($id, $label, $code, 0, $flags), fx(concat!($id, "-color"), concat!($label, ", one color"), $code, 1, $flags)]
    };
}

mod alloy_origins;
mod apex_pro;
mod asus;
mod asus_ace;
mod asus_azoth;
mod aula;
mod bragi;
mod cherry;
mod chilkey;
mod cooler_master;
mod corsair;
pub mod dareu;
mod redragon;
mod das;
mod drunkdeer;
mod eightbitdo;
mod evision;
mod legion;
mod hyperx;
mod kludge;
mod laptops;
mod leds;
mod macropad;
mod models;
mod nuphy;
mod nuphy_io;
mod ok_he;
mod others;
mod plain;
mod roccat;
mod royuan;
mod royuan_boards;
mod royuan_he;
mod sonix;
mod sonix04;
mod sonix_aa;
mod steelseries;
mod witmod_he;
mod wooting;

use crate::{device::*, keys};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use models::MODELS;
use plain::Plain;
use serde_json::{Value, json};
use std::{thread::sleep, time::Duration};

type Rgb = [u8; 3];

const MACRO_HELP: &str = "Saved in the keyboard, unencrypted: do not record passwords. Many online games ban macros.";

/// For effects that take the rainbow colors one by one.
const RAINBOW: [Rgb; 7] = [[255, 0, 0], [255, 127, 0], [255, 255, 0], [0, 255, 0], [0, 0, 255], [75, 0, 130], [148, 0, 211]];

struct Model {
    vid: u16,
    pid: u16,
    name: &'static str,
    /// Interface, usage page and usage; -1 for the first and 0 for the others if the source does not give them.
    at: (i32, u16, u16),
    size: Size,
    proto: Proto,
}

#[derive(Clone, Copy, PartialEq)]
enum Size {
    Full,
    NoPad,
    Mini,
}

#[derive(Clone, Copy)]
enum Proto {
    Apex(steelseries::Apex),
    Apex3,
    Apex3Tkl,
    ApexOld,
    /// `tail`: data in each channel's third packet.
    Corsair { tail: u8 },
    /// Effects stored in the keyboard.
    CorsairStored,
    /// Like `Corsair`, but its keys have to be told what to do before it takes colors. `mk2`: see `corsair::take`.
    CorsairMapped { tail: u8, mk2: bool },
    /// The same with three zones.
    CorsairZones,
    HyperX,
    Roccat(roccat::Kind),
    Asus(asus::Kind),
    /// `extra`: supports the effects the maker does not advertise.
    Cherry { extra: bool },
    EVision,
    LegionK510,
    LegionK500,
    CoolerMaster,
    Msi,
    Ducky,
    Evga,
    Alienware,
    Plain(&'static Plain),
    Royuan(royuan::Kind),
    Das(das::Das),
    Acer(laptops::Target),
    Kludge(kludge::Kind),
}

const SPEED: u8 = 1;
const DIR: u8 = 2;
const KEYS: u8 = 4;
/// In `Fx::code`: the same effect, top to bottom instead of sideways.
const VERTICAL: u8 = 0x80;

#[derive(Clone, Copy, Debug)]
struct Fx {
    id: &'static str,
    label: &'static str,
    code: u8,
    colors: u8,
    flags: u8,
}

const fn fx(id: &'static str, label: &'static str, code: u8, colors: u8, flags: u8) -> Fx {
    Fx { id, label, code, colors, flags }
}

/// What the user asks for, already validated.
struct Look {
    fx: Fx,
    colors: Vec<Rgb>,
    /// 0 slow, 1 normal, 2 fast.
    speed: usize,
    /// Opposite to the first direction.
    back: bool,
    /// Color of each HID usage, in per-key mode.
    keys: Vec<(u8, Rgb)>,
    /// Brightness, 0 to 100.
    level: f64,
    /// Royal Kludge: when the lights turn off by themselves.
    idle: u8,
}

impl Look {
    fn color(&self) -> Rgb {
        self.colors.first().copied().unwrap_or_default()
    }
    /// 0 for effects without speed, like OpenRGB.
    fn pick(&self, slow_to_fast: [u8; 3]) -> u8 {
        if self.fx.flags & SPEED != 0 { slow_to_fast[self.speed] } else { 0 }
    }
    fn way(&self, [first, second]: [u8; 2]) -> u8 {
        if self.back { second } else { first }
    }
    fn code(&self) -> u8 {
        self.fx.code & !VERTICAL
    }
    /// 0 and 1, sideways; 2 and 3, vertical.
    fn sense(&self) -> u8 {
        (self.fx.code & VERTICAL) >> 6 | self.back as u8
    }
    /// For those with no brightness command.
    fn dimmed(&self, c: Rgb) -> Rgb {
        c.map(|v| (v as f64 * self.level / 100.0) as u8)
    }
    fn bright(&self, min: u8, max: u8) -> u8 {
        min + (self.level / 100.0 * (max - min) as f64).round() as u8
    }
    /// Color of each light; those of no known key stay off in per-key mode.
    fn cells(&self, table: &[(u8, u8)], n: usize) -> Vec<Rgb> {
        let mut out = vec![self.color(); n];
        for (usage, c) in &self.keys {
            for (_, led) in table.iter().filter(|(u, _)| u == usage) {
                out[*led as usize] = *c;
            }
        }
        out
    }
}

#[derive(Debug, PartialEq, Clone)]
enum Step {
    Write(Vec<u8>),
    Feature(Vec<u8>),
    Wait(u64),
    /// Discards the reply, if it arrives within these milliseconds.
    Reply(i32),
    /// The same, but without it nothing else is sent.
    Acknowledged(i32),
    /// Discards anything pending.
    Drain,
    /// Waits for report 4, of this size, to say it is done.
    Ready(usize),
    /// Discards a reply that comes in 8-byte chunks.
    Answer,
    /// Order, packets that will follow and sum of the bytes sent before: see `sonix04::order`.
    Order(u8, u8, u16),
    /// Values for the profile in use: see `cooler_master::store`.
    Store(&'static cooler_master::Board, Vec<(u16, Vec<u8>)>),
    /// Hands the lights over to the computer: see `corsair::take`.
    Take(bool),
}

/// Zeroed `len`-byte report with these parts in place.
fn packet(len: usize, parts: &[(usize, &[u8])]) -> Vec<u8> {
    let mut b = vec![0; len];
    for (at, data) in parts {
        b[*at..at + data.len()].copy_from_slice(data);
    }
    b
}

enum Brightness {
    None,
    /// Goes inside the effect command.
    InEffect,
    /// Maximum, in keyboard units, and command.
    Own(u8, fn(u8) -> Vec<Step>),
}

impl Proto {
    fn effects(&self) -> Vec<Fx> {
        match self {
            Proto::Apex(_) => steelseries::APEX.to_vec(),
            Proto::Apex3 | Proto::ApexOld => steelseries::FIXED.to_vec(),
            Proto::Apex3Tkl => steelseries::APEX3_TKL.to_vec(),
            Proto::Corsair { .. } | Proto::CorsairMapped { .. } => corsair::LIVE.to_vec(),
            Proto::CorsairZones => corsair::LIVE[..2].to_vec(),
            Proto::CorsairStored => corsair::STORED.to_vec(),
            Proto::HyperX => hyperx::EFFECTS.to_vec(),
            Proto::Roccat(k) => roccat::effects(*k),
            Proto::Asus(k) => asus::effects(*k),
            Proto::Cherry { extra } => sonix::cherry_effects(*extra),
            Proto::EVision => sonix::evision_effects(),
            Proto::LegionK510 => sonix::k510_effects(),
            Proto::LegionK500 => others::K500.to_vec(),
            Proto::CoolerMaster => cooler_master::EFFECTS.to_vec(),
            Proto::Msi => others::MSI.to_vec(),
            Proto::Ducky => others::DUCKY.to_vec(),
            Proto::Evga => others::EVGA.to_vec(),
            Proto::Alienware => others::ALIENWARE.to_vec(),
            Proto::Plain(p) => p.effects.concat(),
            Proto::Royuan(k) => royuan::effects(*k),
            Proto::Das(_) => das::EFFECTS.to_vec(),
            Proto::Acer(t) => laptops::acer_effects(*t),
            Proto::Kludge(k) => kludge::effects(*k),
        }
    }

    fn brightness(&self) -> Brightness {
        match self {
            Proto::Apex(_) => Brightness::Own(10, steelseries::apex_brightness),
            Proto::Apex3Tkl => Brightness::Own(16, steelseries::apex_brightness),
            Proto::Apex3 => Brightness::Own(100, steelseries::apex3_brightness),
            Proto::Corsair { .. } | Proto::CorsairMapped { .. } | Proto::CorsairZones | Proto::HyperX | Proto::Ducky | Proto::Alienware | Proto::Das(_) | Proto::Plain(Plain { dims: false, .. }) => Brightness::None,
            _ => Brightness::InEffect,
        }
    }

    /// Light of each key, for those with per-key color.
    fn leds(&self) -> &'static [(u8, u8)] {
        match self {
            Proto::Corsair { .. } | Proto::CorsairMapped { .. } => leds::CORSAIR,
            Proto::HyperX => leds::HYPERX,
            Proto::Roccat(k) => roccat::leds(*k),
            Proto::Cherry { .. } => leds::CHERRY,
            Proto::EVision => leds::EVISION,
            Proto::Plain(p) => p.leds,
            Proto::Kludge(k) => k.leds,
            Proto::Das(d) => if d.ansi { leds::DAS_US } else { leds::DAS_EU },
            _ => &[],
        }
    }

    fn encode(&self, l: &Look) -> Vec<Step> {
        match self {
            Proto::Apex(a) => steelseries::apex(a, l),
            Proto::Apex3 => steelseries::apex3(l),
            Proto::Apex3Tkl => steelseries::apex3_tkl(l),
            Proto::ApexOld => steelseries::apex_old(l),
            Proto::Corsair { tail } => corsair::live(*tail, l),
            Proto::CorsairStored => corsair::stored(l),
            Proto::CorsairMapped { tail, mk2 } => corsair::mapped(*tail, *mk2, l),
            Proto::CorsairZones => corsair::zones(l),
            Proto::HyperX => hyperx::encode(l),
            Proto::Roccat(k) => roccat::encode(*k, l),
            Proto::Asus(k) => asus::encode(*k, l),
            Proto::Cherry { .. } => sonix::cherry(l),
            Proto::EVision => sonix::evision(l),
            Proto::LegionK510 => sonix::k510(l),
            Proto::LegionK500 => others::k500(l),
            Proto::CoolerMaster => cooler_master::encode(l),
            Proto::Msi => others::msi(l),
            Proto::Ducky => others::ducky(l),
            Proto::Evga => others::evga(l),
            Proto::Alienware => others::alienware(l),
            Proto::Plain(p) => (p.encode)(l),
            Proto::Royuan(k) => royuan::encode(*k, l),
            Proto::Das(d) => das::encode(*d, l),
            Proto::Acer(t) => laptops::acer(*t, l),
            Proto::Kludge(k) => kludge::encode(*k, l),
        }
    }
}

/// HID usages of a key in the shared layout, which uses Razer's numbers. `Fn` has none.
pub fn usages(id: u8) -> &'static [u8] {
    #[rustfmt::skip]
    const TABLE: [u8; 130] = [
        0, 0x35, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0, 0x2a,
        0x2b, 0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0, 0x39, 0x04,
        0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0x32, 0x28, 0xe1, 0x64, 0x1d, 0x1b,
        0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0, 0xe5, 0xe0, 0, 0xe2, 0x2c, 0xe6, 0,
        0xe4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x49, 0x4c, 0, 0, 0x50,
        0x4a, 0x4d, 0, 0x52, 0x51, 0x4b, 0x4e, 0, 0, 0x4f, 0x53, 0x5f, 0x5c, 0x59, 0, 0x54,
        0x60, 0x5d, 0x5a, 0x62, 0x55, 0x61, 0x5e, 0x5b, 0x63, 0x56, 0x57, 0, 0x58, 0, 0x29, 0,
        0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0xe3,
        0xe7, 0x65,
    ];
    match id {
        // The same key is backslash on ANSI and hash on ISO.
        42 => &[0x31, 0x32],
        _ => match TABLE.get(id as usize..=id as usize) {
            Some([0]) | None => &[],
            Some(u) => u,
        },
    }
}

impl Model {
    fn keys(&self) -> Vec<Key> {
        let table = self.proto.leds();
        let lit = |u: &u8| matches!(self.proto, Proto::Apex(_)) || table.iter().any(|(k, _)| k == u);
        let fits = |u: &u8| self.size != Size::Mini || !matches!(u, 0x35 | 0x3a..=0x52);
        let mut keys = match self.proto {
            Proto::Apex(_) if self.size != Size::Full => keys::board(keys::Board::Tkl),
            Proto::Apex(_) => keys::board(keys::Board::Full),
            _ => keys::all(),
        };
        keys.retain(|k| (self.size == Size::Full || !matches!(usages(k.id), [0x53..=0x63])) && usages(k.id).iter().any(|u| lit(u) && fits(u)));
        let slots: Vec<(u8, usize)> = keys.iter().flat_map(|k| table.iter().filter(|(u, _)| usages(k.id).contains(u)).map(|l| (k.id, l.1 as usize))).collect();
        // These have a table for each version.
        let own = matches!(self.proto, Proto::Kludge(_) | Proto::Das(_)) && table.iter().any(|(u, _)| *u == 0x64);
        keys::arrange(&mut keys, slots, own.then_some(keys::Plate::Iso));
        keys
    }

    fn look(&self, v: &Value, level: f64) -> Result<Look> {
        let Some(fx) = self.proto.effects().into_iter().find(|f| v["effect"] == f.id) else { return invalid("unknown effect") };
        let colors = match &v["colors"] {
            Value::Null => vec![],
            Value::Array(a) => a.iter().map(color).collect::<Result<Vec<_>>>()?,
            _ => return invalid("colors must be a list"),
        };
        if colors.len() > fx.colors as usize || (fx.colors == 1 && colors.is_empty()) {
            return invalid("wrong number of colors for this effect");
        }
        let speed = if fx.flags & SPEED != 0 { whole(v.get("speed").unwrap_or(&json!(2)), 1, 3)? - 1 } else { 1 };
        let back = fx.flags & DIR != 0 && whole(v.get("direction").unwrap_or(&json!(1)), 1, 2)? == 2;
        let mut out = vec![];
        if fx.flags & KEYS != 0 {
            let Some(map) = v["keys"].as_object() else { return invalid("key colors are missing") };
            let known = self.keys();
            for (id, c) in map {
                let Some(k) = known.iter().find(|k| k.id.to_string() == *id) else { return invalid("unknown key") };
                let c = color(c)?;
                out.extend(usages(k.id).iter().map(|u| (*u, c)));
            }
        }
        Ok(Look { fx, colors, speed: speed as usize, back, keys: out, level, idle: kludge::NEVER })
    }
}

fn whole(v: &Value, min: u8, max: u8) -> Result<u8> {
    let n = number(v, min as f64, max as f64)?;
    if n.fract() == 0.0 { Ok(n as u8) } else { invalid("must be a whole number") }
}

fn same_pair(x: [usize; 2], y: [usize; 2]) -> bool {
    x == y || [x[1], x[0]] == y
}

/// Keeps each pair of opposite keys in its place, also turned off, and adds those the keyboard has. The last one is always free, so
/// what was chosen for a pair can be applied even with those before it off.
fn remember_pairs(pairs: &mut Vec<[usize; 2]>, live: &[[usize; 2]], spare: [usize; 2], max: usize) {
    let on = |x: [usize; 2]| live.iter().any(|l| same_pair(x, *l));
    for l in live {
        if pairs.iter().any(|x| same_pair(*x, *l)) {
            continue;
        }
        match pairs.iter_mut().find(|x| !on(**x)) {
            Some(free) => *free = *l,
            None => pairs.push(*l),
        }
    }
    if pairs.len() < max && pairs.last().is_none_or(|x| on(*x) || *x != spare) {
        pairs.push(spare);
    }
}

fn locate<'a>(all: &'a [DeviceInfo], m: &Model) -> Option<&'a DeviceInfo> {
    all.iter().find(|d| (d.vendor_id(), d.product_id()) == (m.vid, m.pid) && fits(m.at, (d.interface_number(), d.usage_page(), d.usage())))
}

/// If the source gives no page, only vendor pages count: the others are the system keyboard and mouse.
fn fits(at: (i32, u16, u16), d: (i32, u16, u16)) -> bool {
    let page = if at.1 == 0 { d.1 == 0 || d.1 >= 0xff00 } else { d.1 == at.1 };
    (at.0 == -1 || d.0 == at.0) && page && (at.2 == 0 || d.2 == at.2)
}

/// Without that of the Redragon keyboards, which is already in `MODELS`.
#[cfg(test)]
pub(crate) fn ids() -> impl Iterator<Item = (u16, u16)> {
    MODELS.iter().map(|m| (m.vid, m.pid)).chain(drunkdeer::ids()).chain(royuan_he::ids()).chain(aula::ids()).chain(nuphy::ids()).chain(evision::ids()).chain(alloy_origins::ids()).chain(legion::ids()).chain(macropad::ids()).chain(chilkey::listed().chain(dareu::listed()).chain(bragi::listed()).chain(nuphy_io::listed()).chain(eightbitdo::listed()).chain(cherry::listed()).chain(ok_he::listed()).chain(witmod_he::listed()).map(|l| (l.0, l.1)))
}

#[cfg(test)]
pub(crate) fn count() -> usize {
    MODELS.len() + drunkdeer::count() + royuan_he::count() + aula::count() + nuphy::count() + evision::count() + legion::count() + witmod_he::count() + redragon::count() + bragi::count() + cherry::count() + 8
}

/// How many are in `MODELS`.
#[cfg(test)]
pub(crate) fn plain() -> usize {
    MODELS.len()
}

/// Ids, name and what can be changed. Those of `MODELS` go first, as in `fake`.
/// Every keyboard with keys drawn that are known before asking it.
#[cfg(test)]
pub(crate) fn drawn() -> Vec<(String, Vec<Key>)> {
    let table = MODELS.iter().map(|m| (m.name.to_string(), m.keys())).filter(|m| !m.1.is_empty());
    table.chain([evision::drawn(), aula::drawn(), redragon::drawn(), drunkdeer::drawn(), nuphy::drawn(), nuphy_io::drawn(), dareu::drawn(), legion::drawn(), macropad::drawn(), royuan_he::drawn(), asus_azoth::drawn(), wooting::drawn(), sonix_aa::drawn(), eightbitdo::drawn()].concat()).collect()
}

#[cfg(test)]
pub(crate) fn listed() -> Vec<(u16, u16, String, Vec<&'static str>)> {
    let table = MODELS.iter().map(|m| {
        let mut what = vec!["light"];
        if m.proto.effects().iter().any(|f| f.flags & KEYS != 0) && !m.keys().is_empty() {
            what.push("keys");
        }
        if matches!(m.proto, Proto::Kludge(_)) {
            what.push("sleep");
        }
        what.extend_from_slice(match apex_pro::family(m.vid, m.pid, apex_pro::FIRMWARE) {
            Some(apex_pro::Family::Full) => &["keymap", "travel", "rapid", "pair"],
            Some(apex_pro::Family::TklGen3) => &["keymap"],
            None if asus_azoth::known(m) => &["profile", "keymap", "sleep", "saver", "low_battery", "battery"],
            None if asus_ace::known(m) => &["travel"],
            None => sonix_aa::functions(m),
        });
        (m.vid, m.pid, m.name.to_string(), what)
    });
    table.chain(drunkdeer::listed()).chain(royuan_he::listed()).chain(aula::listed()).chain(nuphy::listed()).chain(evision::listed()).chain(alloy_origins::listed()).chain(legion::listed()).chain(macropad::listed()).chain(chilkey::listed()).chain(dareu::listed()).chain(redragon::listed()).chain(bragi::listed()).chain(nuphy_io::listed()).chain(eightbitdo::listed()).chain(cherry::listed()).chain(ok_he::listed()).chain(witmod_he::listed()).collect()
}

#[cfg(test)]
pub(crate) fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    let Some(model) = MODELS.get(i) else {
        let i = i - MODELS.len();
        let Some(i) = i.checked_sub(drunkdeer::count()) else { return drunkdeer::fake(i, port) };
        let Some(i) = i.checked_sub(royuan_he::count()) else { return royuan_he::fake(i, port) };
        let Some(i) = i.checked_sub(aula::count()) else { return aula::fake(i, port) };
        let Some(i) = i.checked_sub(nuphy::count()) else { return nuphy::fake(i, port) };
        let Some(i) = i.checked_sub(evision::count()) else { return evision::fake(i, port) };
        let Some(i) = i.checked_sub(cherry::count()) else { return cherry::fake(i, port) };
        let Some(i) = i.checked_sub(1) else { return alloy_origins::fake(port) };
        let Some(i) = i.checked_sub(1) else { return macropad::fake(port) };
        let Some(i) = i.checked_sub(1) else { return ok_he::fake(port) };
        let Some(i) = i.checked_sub(witmod_he::count()) else { return witmod_he::fake(port) };
        let Some(i) = i.checked_sub(1) else { return chilkey::fake(port) };
        let Some(i) = i.checked_sub(1) else { return dareu::fake(port) };
        let Some(i) = i.checked_sub(redragon::count()) else { return redragon::fake(i, port) };
        let Some(i) = i.checked_sub(bragi::count()) else { return bragi::fake(i, port) };
        let Some(i) = i.checked_sub(1) else { return nuphy_io::fake(port) };
        let Some(i) = i.checked_sub(1) else { return eightbitdo::fake(port) };
        return if i < legion::count() { legion::fake(i, port) } else { wooting::fake(port) };
    };
    // The only version whose Apex Pro settings are known.
    let mut lights = Lights::new(model, port, 0x0416);
    let _ = lights.identify("");
    if let Some(b) = sonix_aa::board(model) {
        return Box::new(sonix_aa::SonixAa::new(lights, b));
    }
    if asus_azoth::known(model) {
        return Box::new(asus_azoth::Azoth::new(lights));
    }
    if asus_ace::known(model) {
        return Box::new(asus_ace::Ace(lights));
    }
    Box::new(lights)
}

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    MODELS.iter().filter_map(|m| locate(all, m)).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open }).chain(all.iter().filter_map(|d| wooting::link(d).or_else(|| drunkdeer::link(d)).or_else(|| royuan_he::link(d)).or_else(|| aula::link(d)).or_else(|| nuphy::link(d)).or_else(|| nuphy_io::link(d)).or_else(|| evision::link(d)).or_else(|| cherry::link(d)).or_else(|| ok_he::link(d)).or_else(|| witmod_he::link(d)).or_else(|| alloy_origins::link(d)).or_else(|| legion::link(d)).or_else(|| macropad::link(d)).or_else(|| chilkey::link(d)).or_else(|| dareu::link(d)).or_else(|| bragi::link(d)).or_else(|| eightbitdo::link(d)))).chain(redragon::link(all))
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    // They share their PID with keyboards of another protocol, told apart by their answer.
    if royuan_he::known(d)
        && let Ok(k) = royuan_he::open(api, all, key)
    {
        return Ok(k);
    }
    if evision::known(d)
        && let Ok(k) = evision::open(api, all, key)
    {
        return Ok(k);
    }
    let model = MODELS.iter().find(|m| (m.vid, m.pid) == (d.vendor_id(), d.product_id())).ok_or(Error::Offline)?;
    let dev = if let Proto::Kludge(_) = model.proto {
        // Other brands use some of these identifiers, but without this report.
        match with_report(api, all, d, kludge::REPORT) {
            Some(dev) => dev,
            None if redragon::link(all).is_some_and(|l| l.key == key) => return redragon::open(api, all, key),
            None => return Ok(vec![]),
        }
    } else {
        crate::device::open(api, d).map_err(io)?
    };
    let mut lights = Lights::new(model, dev, d.release_number());
    lights.identify(d.product_string().unwrap_or_default())?;
    if let Some(b) = sonix_aa::board(model) {
        let k = sonix_aa::SonixAa::new(lights, b);
        // Its firmware checks no address: without an answer it is not known to be the one its tables were made for.
        return if k.answers() { Ok(vec![Box::new(k)]) } else { Err(Error::Offline) };
    }
    if asus_azoth::known(model) {
        return Ok(vec![Box::new(asus_azoth::Azoth::new(lights))]);
    }
    if asus_ace::known(model) {
        return Ok(vec![Box::new(asus_ace::Ace(lights))]);
    }
    Ok(vec![Box::new(lights)])
}

/// On Windows each collection of an interface is a device with some of its reports.
fn with_report(api: &HidApi, all: &[DeviceInfo], d: &DeviceInfo, report: u8) -> Option<HidDevice> {
    let id = |d: &DeviceInfo| (d.vendor_id(), d.product_id(), d.interface_number());
    all.iter().filter(|o| id(o) == id(d) && !matches!((o.usage_page(), o.usage()), (1, 2 | 6))).find_map(|o| {
        let dev = crate::device::open(api, o).ok()?;
        let mut b = [0; hidapi::MAX_REPORT_DESCRIPTOR_SIZE];
        let n = dev.get_report_descriptor(&mut b).ok()?;
        crate::mice::report_ids(&b[..n.min(b.len())]).contains(&report).then_some(dev)
    })
}

fn io(e: hidapi::HidError) -> Error {
    Error::Io(e.to_string())
}

pub trait Port {
    fn write(&self, data: &[u8]) -> Result<()>;
    fn feature(&self, data: &[u8]) -> Result<()>;
    /// 0 if nothing arrives in time.
    fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize>;
    fn get_feature(&self, buf: &mut [u8]) -> Result<usize>;
    fn pause(&self, ms: u64) {
        sleep(Duration::from_millis(ms));
    }
}

/// Nothing connected.
#[cfg(test)]
impl Port for () {
    fn write(&self, _: &[u8]) -> Result<()> {
        Err(Error::Offline)
    }
    fn feature(&self, _: &[u8]) -> Result<()> {
        Err(Error::Offline)
    }
    fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
        Err(Error::Offline)
    }
    fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
        Err(Error::Offline)
    }
}

impl Port for HidDevice {
    fn write(&self, data: &[u8]) -> Result<()> {
        self.write(data).map(drop).map_err(io)
    }
    fn feature(&self, data: &[u8]) -> Result<()> {
        self.send_feature_report(data).map_err(io)
    }
    fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
        self.read_timeout(buf, ms).map_err(io)
    }
    fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
        self.get_feature_report(buf).map_err(io)
    }
}

fn drain(io: &impl Port) -> Result<()> {
    for _ in 0..64 {
        if io.read(&mut [0; 65], 0)? == 0 {
            break;
        }
    }
    Ok(())
}

fn run(io: &impl Port, steps: &[Step]) -> Result<()> {
    for s in steps {
        match s {
            Step::Write(b) => io.write(b)?,
            Step::Feature(b) => io.feature(b)?,
            Step::Wait(ms) => io.pause(*ms),
            Step::Reply(ms) => drop(io.read(&mut [0; 65], *ms)?),
            Step::Acknowledged(ms) => {
                if io.read(&mut [0; 65], *ms)? == 0 {
                    return Err(Error::Offline);
                }
            }
            Step::Drain => drain(io)?,
            Step::Ready(len) => ready(io, *len)?,
            Step::Answer => drop(das::answer(io)),
            Step::Order(op, count, sum) => sonix04::order(io, *op, *count, *sum)?,
            Step::Store(board, values) => cooler_master::store(io, board, values)?,
            Step::Take(mk2) => corsair::take(io, *mk2)?,
        }
    }
    Ok(())
}

fn ready(io: &impl Port, len: usize) -> Result<()> {
    for _ in 0..100 {
        let mut b = packet(len, &[(0, &[4])]);
        if io.get_feature(&mut b).is_ok_and(|n| n > 1) && b[1] == 1 {
            return Ok(());
        }
        io.pause(25);
    }
    Err(Error::Rejected("the keyboard did not confirm the change".into()))
}

struct Lights<P: Port> {
    io: P,
    model: &'static Model,
    proto: Proto,
    /// Last accepted effect, to resend it at another brightness.
    last: Option<Value>,
    level: f64,
    idle: u8,
    /// Accepts the Apex Pro settings.
    apex_pro: Option<apex_pro::Family>,
}

impl<P: Port> Lights<P> {
    /// `release`: version the keyboard declares over USB.
    fn new(model: &'static Model, io: P, release: u16) -> Self {
        let mut proto = model.proto;
        let apex_pro = apex_pro::family(model.vid, model.pid, release);
        if let Proto::Apex(a) = &mut proto
            && apex_pro != Some(apex_pro::Family::Full)
        {
            steelseries::update_generation(a, &io);
        }
        Lights { io, model, proto, last: None, level: 100.0, idle: kludge::NEVER, apex_pro }
    }

    /// Adjusts the protocol to what the keyboard answers.
    fn identify(&mut self, product: &str) -> Result<()> {
        if (self.model.vid, self.model.pid) == (models::F108.vid, models::F108.pid) && product.contains("F108") {
            self.model = models::F108;
            self.proto = self.model.proto;
        }
        self.proto = match self.proto {
            Proto::Royuan(k) => Proto::Royuan(royuan::identify(k, self.model.pid, product, &self.io)?),
            Proto::Das(_) => Proto::Das(das::identify(&self.io)?),
            Proto::Acer(_) => Proto::Acer(laptops::acer_target(&self.io)),
            p => p,
        };
        Ok(())
    }

    fn send(&self, effect: &Value, level: f64, idle: u8) -> Result<()> {
        let look = Look { idle, ..self.model.look(effect, level)? };
        run(&self.io, &self.proto.encode(&look))
    }
}

impl<P: Port> Driver for Lights<P> {
    fn id(&self) -> String {
        format!("{:04x}-{:04x}", self.model.vid, self.model.pid)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let fx = self.proto.effects();
        let keys = if fx.iter().any(|f| f.flags & KEYS != 0) { self.model.keys() } else { vec![] };
        let options = fx.iter().map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, speed: f.flags & SPEED != 0, direction: f.flags & DIR != 0, keys: f.flags & KEYS != 0, exact: false }).collect();
        let s = |id, label: &str, kind, value, help| Setting { id, group: "Lighting", label: label.into(), kind, value, help };
        let mut out = vec![s("effect", "Effect", Kind::Effect { options, keys }, Value::Null, "The keyboard does not let you read the current effect.")];
        let (max, level, help) = match (self.proto, self.proto.brightness()) {
            (_, Brightness::None) => return Ok(out),
            (_, Brightness::InEffect) => (100, Some(Value::Null), "Sent along with the effect: choose one first."),
            (Proto::Apex(_), Brightness::Own(max, _)) => (max, steelseries::read_brightness(&self.io, true, max)?, "Only affects the keyboard profile lights."),
            (Proto::Apex3Tkl, Brightness::Own(max, _)) => (max, steelseries::read_brightness(&self.io, false, max)?, ""),
            (_, Brightness::Own(max, _)) => (max, Some(Value::Null), "The keyboard does not let you read the current brightness."),
        };
        if let Some(v) = level {
            out.push(s("brightness", "Brightness", Kind::Range { min: 0.0, max: max as f64, step: 1.0, unit: if max == 100 { "%" } else { "" } }, v, help));
        }
        if let Proto::Kludge(_) = self.proto {
            let options = kludge::IDLE.iter().map(|(n, l)| opt(*n, *l)).collect();
            out.push(s("idle", "Turn off the lights when idle after", Kind::Choice { options }, Value::Null, "Sent along with the effect: choose one first. Until you choose a time, they never turn off."));
        }
        if let Some(family) = self.apex_pro {
            apex_pro::read(&self.io, family, &self.model.keys(), &mut out)?;
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some(family) = self.apex_pro
            && let Some(r) = apex_pro::write(&self.io, family, &self.model.keys(), id, v)
        {
            return r;
        }
        match (id, self.proto.brightness()) {
            ("effect", _) => {
                self.send(v, self.level, self.idle)?;
                self.last = Some(v.clone());
            }
            ("brightness", Brightness::Own(max, encode)) => run(&self.io, &encode(whole(v, 0, max)?))?,
            ("brightness", Brightness::InEffect) => {
                let level = number(v, 0.0, 100.0)?;
                let Some(last) = &self.last else { return invalid("choose an effect first: brightness is sent with it") };
                self.send(last, level, self.idle)?;
                self.level = level;
            }
            ("idle", _) if matches!(self.proto, Proto::Kludge(_)) => {
                let Some((idle, _)) = kludge::IDLE.iter().find(|o| *v == o.0) else { return invalid("unknown time") };
                let Some(last) = &self.last else { return invalid("choose a light effect first") };
                self.send(last, self.level, *idle)?;
                self.idle = *idle;
            }
            _ => return invalid("unknown setting"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Step::*, *};
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    #[derive(Default)]
    struct Log {
        sent: Vec<Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
    }

    /// Fake keyboard: records what it gets and gives the queued replies in order.
    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<Log>>);

    impl Port for Fake {
        fn write(&self, data: &[u8]) -> Result<()> {
            self.0.borrow_mut().sent.push(data.to_vec());
            Ok(())
        }
        fn feature(&self, data: &[u8]) -> Result<()> {
            self.write(data)
        }
        fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms == 0 { vec![] } else { self.0.borrow_mut().replies.pop_front().unwrap_or_default() };
            let n = r.len().min(buf.len());
            buf[..n].copy_from_slice(&r[..n]);
            Ok(n)
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            self.read(buf, 1)
        }
        fn pause(&self, _: u64) {}
    }

    fn model(vid: u16, pid: u16) -> &'static Model {
        MODELS.iter().find(|m| (m.vid, m.pid) == (vid, pid)).unwrap()
    }

    fn steps(vid: u16, pid: u16, v: Value, level: f64) -> Vec<Step> {
        let m = model(vid, pid);
        m.proto.encode(&m.look(&v, level).unwrap())
    }

    /// What is sent, without trailing zeros, with each report's size.
    fn sent(s: &[Step]) -> Vec<(Vec<u8>, usize)> {
        s.iter()
            .filter_map(|s| match s {
                Write(b) | Feature(b) => Some((b[..b.iter().rposition(|x| *x != 0).map_or(0, |i| i + 1)].to_vec(), b.len())),
                _ => None,
            })
            .collect()
    }

    /// A valid value for each effect.
    fn sample(f: &Fx, keys: &[Key]) -> Value {
        let colors: Vec<_> = (0..f.colors).map(|_| "#010203").collect();
        let keys: serde_json::Map<_, _> = keys.iter().map(|k| (k.id.to_string(), json!("#0a0b0c"))).collect();
        json!({ "effect": f.id, "colors": colors, "speed": 3, "direction": 2, "keys": keys })
    }

    #[test]
    fn model_table() {
        let razer = crate::razer_mice::MODELS.iter().map(|m| (0x1532, m.pid)).chain(crate::razer_boards::MODELS.iter().map(|m| (0x1532, m.pid)));
        let heads = crate::headsets::models::MODELS.iter().map(|m| (m.vid, m.pid));
        let mut ids: Vec<(u16, u16)> = MODELS.iter().map(|m| (m.vid, m.pid)).chain(razer).chain(heads).collect();
        ids.sort_unstable();
        for p in ids.windows(2) {
            assert_ne!(p[0], p[1], "{:04x?} duplicated", p[0]);
        }
        for m in MODELS {
            assert!(!matches!(m.vid, 0x046d | 0x31e3) && m.at.1 != 0xff60, "{}: handled by another driver", m.name);
        }
    }

    #[test]
    fn hid_collection() {
        assert!(fits((1, 0xffc2, 0), (1, 0xffc2, 7)) && !fits((1, 0xffc2, 0), (0, 0xffc2, 7)) && !fits((1, 0xffc2, 0), (1, 1, 6)));
        assert!(fits((1, 0, 0), (1, 0, 0)) && fits((1, 0, 0), (1, 0xffc0, 1)) && !fits((1, 0, 0), (1, 1, 6)) && !fits((1, 0, 0), (1, 0x0c, 1)));
        assert!(!fits((3, 0xffc0, 1), (3, 0xffc0, 2)));
        assert!(fits((-1, 0xff19, 0xff19), (0, 0xff19, 0xff19)) && fits((-1, 0xff19, 0), (2, 0xff19, 1)) && !fits((-1, 0xff19, 0), (2, 1, 6)));
    }

    #[test]
    fn key_usages() {
        let id = |label: &str| keys::board(keys::Board::Full).into_iter().find(|k| k.label == label).unwrap().id;
        for (label, usage) in [("Esc", 0x29), ("Q", 0x14), ("M", 0x10), ("F12", 0x45), ("Tab", 0x2b)] {
            assert_eq!(usages(id(label)), [usage], "{label}");
        }
        assert!(usages(keys::FN).is_empty() && usages(0).is_empty() && usages(255).is_empty());
        let mut all: Vec<u8> = keys::board(keys::Board::Full).iter().flat_map(|k| usages(k.id)).copied().collect();
        let n = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!((all.len(), n), (n, 105));
        for t in [leds::CORSAIR, leds::HYPERX, leds::AIMO, leds::PYRO, leds::VULCAN2, leds::VULCAN2MAX, leds::VULCANTKL, leds::VULCAN2TKLPRO, leds::THOR, leds::CERBERUS, leds::B820R, leds::CHERRY, leds::EVISION, leds::COUGAR, leds::ZET, leds::XPG, leds::POSEIDON, leds::KEYROX, leds::DARK_PROJECT, leds::DAS_US, leds::DAS_EU, leds::ANNE_PRO, leds::MOUNTAIN, leds::WINBOND, leds::AOC, leds::CLEVO_8291, leds::CLEVO_829X, leds::MSI_LAPTOP, leds::SONIX04, leds::SONIX04_F108, leds::SONIX_AA, leds::MASTERKEYS_S, leds::MASTERKEYS_L, leds::CK351, leds::CK721, leds::SHINE, leds::VULCAN2MINI] {
            let mut l: Vec<u8> = t.iter().map(|p| p.1).collect();
            l.sort_unstable();
            // The layout has Fn where the right Windows key would be.
            assert!(l.windows(2).all(|p| p[0] != p[1]) && t.iter().all(|(u, _)| *u == 0xe7 || all.contains(u)));
        }
        assert_eq!(model(0x1038, 0x1620).keys().iter().filter(|k| k.label == "F1" || k.label == "Esc").count(), 1);
    }

    /// No effect overflows its report, and invalid input is never encoded.
    #[test]
    fn all_effects() {
        for m in MODELS {
            let keys = m.keys();
            let fx = m.proto.effects();
            for (i, f) in fx.iter().enumerate() {
                assert!(fx[..i].iter().all(|o| o.id != f.id && o.label != f.label), "{}: {} duplicated", m.name, f.id);
                let v = sample(f, &keys);
                for level in [0.0, 50.0, 100.0] {
                    assert!(m.proto.encode(&m.look(&v, level).unwrap()).iter().any(|s| matches!(s, Write(_) | Feature(_) | Store(..))));
                }
                let mut bad = vec![json!({ "effect": f.id, "colors": ["#010203", "#010203", "#010203"] }), json!({ "effect": f.id, "colors": "x" }), json!({ "effect": f.id, "colors": ["red"] })];
                if f.flags & SPEED != 0 {
                    bad.extend([json!(0), json!(4), json!(1.5), json!("1")].map(|s| json!({ "effect": f.id, "colors": v["colors"], "speed": s })));
                }
                if f.flags & DIR != 0 {
                    bad.push(json!({ "effect": f.id, "colors": v["colors"], "direction": 3 }));
                }
                if f.flags & KEYS != 0 {
                    assert!(!keys.is_empty(), "{}", m.name);
                    bad.extend([json!(null), json!({ "0": "#010203" }), json!({ "59": "#010203" }), json!({ "31": "x" })].map(|k| json!({ "effect": f.id, "keys": k })));
                }
                if f.colors == 1 {
                    bad.push(json!({ "effect": f.id }));
                }
                for b in bad {
                    assert!(matches!(m.look(&b, 100.0), Err(Error::Invalid(_))), "{} {b}", m.name);
                }
            }
            assert!(m.look(&json!(null), 100.0).is_err() && m.look(&json!({ "effect": "x" }), 100.0).is_err());
        }
    }

    #[test]
    fn steelseries_bytes() {
        let q = json!({ "effect": "keys", "keys": { "17": "#010203" } });
        let s = sent(&steps(0x1038, 0x1610, q.clone(), 100.0));
        assert_eq!((s.len(), s[0].1, &s[0].0[..7]), (1, 643, &[0, 0x3a, 112, 4, 0, 0, 0][..]));
        assert_eq!(s[0].0[3 + 16 * 4..], [0x14, 1, 2, 3, 0x15, 0, 0, 0, 0x16, 0, 0, 0, 0x17].iter().copied().chain(s[0].0[3 + 19 * 4 + 1..].iter().copied()).collect::<Vec<_>>());
        let s = sent(&steps(0x1038, 0x1630, q.clone(), 100.0));
        assert_eq!((s[0].clone(), &s[1].0[..3], s[1].1), ((vec![0, 0x4b], 65), &[0, 0x61, 112][..], 643));
        let s = sent(&steps(0x1038, 0x1634, q, 100.0));
        assert_eq!((s.len(), &s[0].0[..3], s[0].1), (1, &[0, 0x40, 112][..], 513));
        let profile = json!({ "effect": "profile" });
        assert_eq!(sent(&steps(0x1038, 0x1610, profile.clone(), 100.0)), [(vec![0, 0x3b], 65)]);
        assert_eq!(sent(&steps(0x1038, 0x1642, profile, 100.0)), [(vec![0, 0x41], 65)]);
        let fixed = json!({ "effect": "static", "colors": ["#010203"] });
        assert_eq!(sent(&steps(0x1038, 0x161a, fixed.clone(), 100.0)), [([&[0, 0x0b, 0][..], &[1, 2, 3].repeat(10)].concat(), 33)]);
        assert_eq!(sent(&steps(0x1038, 0x1622, fixed.clone(), 100.0)), [([&[0, 0x21, 0xff][..], &[1, 2, 3].repeat(8)].concat(), 65)]);
        assert_eq!(sent(&steps(0x1038, 0x1202, fixed, 50.0)), [([&[0, 7, 0][..], &[1, 2, 3, 4].repeat(5)].concat(), 33)]);
    }

    #[test]
    fn steelseries_reads() {
        let f = Fake::default();
        f.0.borrow_mut().replies = [b"\x901.19.7\0".to_vec(), vec![0xa3, 0, 7]].into();
        let mut k = Lights::new(model(0x1038, 0x1614), f.clone(), 0);
        assert!(matches!(k.proto, Proto::Apex(a) if a.generation == 3));
        assert_eq!(k.read().unwrap()[1].value, json!(7));
        k.write("brightness", &json!(4)).unwrap();
        assert_eq!(f.0.borrow().sent.last().unwrap()[..3], [0, 0x23, 4]);
        for v in [json!(11), json!(-1), json!(2.5), json!(null)] {
            assert!(matches!(k.write("brightness", &v), Err(Error::Invalid(_))));
        }
        for (r, generation) in [(&b"\x901.19.6"[..], 1), (b"1.20.0", 3), (b"2.0.0", 3), (b"", 1), (b"\x90", 1), (b"1.19", 1), (b"\xff\xfe", 1), (b"99999999999.1.1", 1)] {
            let f = Fake::default();
            f.0.borrow_mut().replies = [r.to_vec()].into();
            assert!(matches!(Lights::new(model(0x1038, 0x1614), f, 0).proto, Proto::Apex(a) if a.generation == generation), "{r:?}");
        }
        for r in [vec![], vec![0xa3], vec![0xa3, 0xff, 3], vec![0xa3, 0, 11], vec![0x90, 0, 3]] {
            let f = Fake::default();
            f.0.borrow_mut().replies = [r].into();
            assert_eq!(Lights::new(model(0x1038, 0x1610), f, 0).read().unwrap().len(), 1, "no valid reply, no brightness");
        }
    }

    #[test]
    fn corsair_bytes() {
        let s = sent(&steps(0x1b1c, 0x1b13, json!({ "effect": "keys", "keys": { "110": "#010203", "17": "#040506" } }), 100.0));
        assert_eq!(s.len(), 13);
        assert_eq!(s[0], (vec![0, 7, 5, 2, 0, 3], 65));
        // Esc is position 0 and Q, 14.
        assert_eq!(s[1].0, [&[0, 0x7f, 1, 60, 0, 1][..], &[0; 13], &[4]].concat());
        assert_eq!((s[2].0.clone(), s[3].0.clone()), (vec![0, 0x7f, 2, 60], vec![0, 0x7f, 3, 24]));
        assert_eq!((s[4].0.clone(), s[12].0.clone()), (vec![0, 7, 0x28, 1, 3, 1], vec![0, 7, 0x28, 3, 3, 2]));
        assert_eq!(sent(&steps(0x1b1c, 0x1b11, json!({ "effect": "off" }), 100.0))[3].0, [0, 0x7f, 3, 48]);
        let s = sent(&steps(0x1b1c, 0x1b49, json!({ "effect": "color-wave", "colors": ["#010203", "#040506"], "speed": 1, "direction": 2 }), 100.0));
        assert_eq!(s[0].0, [0, 7, 5, 2, 0, 3]);
        assert_eq!(s[1].0, *b"\x00\x07\x17\x05\x00lght_00.d");
        assert_eq!(s[2].0, [0, 0x7f, 1, 0x0d, 0, 4, 1, 3, 2, 0, 1, 2, 3, 0xff, 4, 5, 6, 0xff]);
        assert_eq!([&s[3].0[..], &s[4].0, &s[5].0], [&[0, 7, 0x17, 9][..], &[0, 7, 0x17, 8], &[0, 7, 4, 1]]);
        assert_eq!(sent(&steps(0x1b1c, 0x1b49, json!({ "effect": "reactive", "speed": 3 }), 0.0))[2].0, [0, 0x7f, 1, 0x0d, 0, 8, 0, 1, 0, 3]);
        assert_eq!(sent(&steps(0x1b1c, 0x1b49, json!({ "effect": "spiral", "speed": 3 }), 0.0))[2].0, [0, 0x7f, 1, 0x0d, 0, 2, 3, 0, 5]);
    }

    #[test]
    fn corsair_mapped_bytes() {
        let go = |pid, layout: Option<u8>| {
            let io = Fake::default();
            let reply = |l| packet(64, &[(0, &[0x0e, 1]), (0x14, &[0xc0]), (0x17, &[l])]);
            io.0.borrow_mut().replies = layout.map(reply).into_iter().collect();
            let done = run(&io, &steps(0x1b1c, pid, json!({ "effect": "static", "colors": ["#010203"] }), 100.0));
            let sent = std::mem::take(&mut io.0.borrow_mut().sent);
            (done, sent.into_iter().map(|b| b[..b.iter().rposition(|x| *x != 0).unwrap() + 1].to_vec()).collect::<Vec<_>>())
        };
        let (done, s) = go(0x1b2d, Some(0));
        assert_eq!((done, s.len()), (Ok(()), 8 + 12));
        assert_eq!([&s[0][..], &s[1], &s[2], &s[3]], [&[0, 0x0e, 1][..], &[0, 7, 4, 2], &[0, 7, 5, 2, 0, 3], &[0, 7, 5, 8, 0, 1]]);
        assert_eq!((&s[4][..9], &s[4][63..]), (&[0, 7, 0x40, 0x1e, 0, 0, 0xc0, 1, 0xc0][..], &[0x1d, 0xc0][..]));
        let keys = |s: &[Vec<u8>]| s[4..8].iter().flat_map(|b| b[5..].iter().step_by(2).copied().collect::<Vec<_>>()).collect::<Vec<_>>();
        let us = keys(&s);
        assert_eq!((us.len(), us.last(), us.contains(&0x31), us.contains(&0x50)), (120, Some(&0x83), false, true));
        assert_eq!((&s[8][..6], &s[10][..4], s[10].len(), &s[11][..]), (&[0, 0x7f, 1, 60, 0, 1][..], &[0, 0x7f, 3, 48][..], 53, &[0, 7, 0x28, 1, 3, 1][..]));
        let eu = keys(&go(0x1b4f, Some(1)).1);
        assert_eq!((eu.last(), eu.contains(&0x31), eu.contains(&0x50), eu.contains(&0x79)), (Some(&0x83), true, false, true));
        assert_eq!((keys(&go(0x1b38, Some(1)).1).last(), go(0x1b38, Some(1)).1[10][3]), (Some(&0x88), 24));
        assert_eq!(go(0x1b3d, Some(0)).1[8..], [vec![0, 7, 0x25, 0, 0, 1, 2, 3, 1, 2, 3, 1, 2, 3]]);
        // Without knowing the layout nothing is changed.
        let (done, s) = go(0x1b2d, None);
        assert!(matches!(done, Err(Error::Rejected(_))) && s.len() == 1);
    }

    #[test]
    fn vulcan_tkl_pro_bytes() {
        let s = steps(0x10f5, 0x5001, json!({ "effect": "keys", "keys": { "110": "#010203", "75": "#040506" } }), 100.0);
        let Feature(b) = &s[0] else { panic!() };
        // Esc is light 0 and Insert, 90, the last one: each color starts 91 after the one before.
        assert_eq!((b.len(), &b[..10]), (284, &[0x11, 0x1c, 1, 3, 1, 6, 0x45, 0x0b, 1, 1][..]));
        assert_eq!([b[99], b[100], b[190], b[191], b[281]], [4, 2, 5, 3, 6]);
        assert_eq!(b[282..], b[..282].iter().map(|x| *x as u16).sum::<u16>().to_le_bytes());
        assert_eq!(s[1..], [Ready(3), Feature(vec![0x0e, 5, 0, 0, 0]), Ready(3)]);
    }

    #[test]
    fn thor_and_cerberus_bytes() {
        let s = |v, level| sent(&steps(0x258a, 0x0090, v, level));
        assert_eq!(s(json!({ "effect": "off" }), 100.0), [(vec![0x0a, 3, 1], 8), (vec![0x0a, 0x0a, 0x10, 0, 2, 7], 8)]);
        assert_eq!(s(json!({ "effect": "rotation", "speed": 3, "direction": 2 }), 50.0)[1].0, [0x0a, 0x0a, 9, 2, 4, 7]);
        let one = model(0x258a, 0x0090).proto.effects().into_iter().find(|f| f.code == 0x0a && f.colors == 1).unwrap();
        assert_eq!(s(json!({ "effect": one.id, "colors": ["#00ffff"], "speed": 2 }), 100.0)[1].0, [0x0a, 0x0a, 0x0a, 4, 2, 5]);
        let k = two_keys(0x258a, 0x0090, 100.0);
        // The mode, 103 keys, Fn and the end. Esc is light 1 and Q, 0x30.
        assert_eq!((k.len(), k[1].0.clone(), k[106].0.clone()), (107, vec![0x0a, 0x0a, 0x13, 4, 2, 7], vec![0x0a, 0x0c, 1, 0x89]));
        assert!(k.contains(&(vec![0x0a, 0x0c, 1, 1, 1, 2, 3], 8)) && k.contains(&(vec![0x0a, 0x0c, 1, 0x30, 4, 5, 6], 8)));

        let s = |v| sent(&steps(0x195d, 0x2047, v, 100.0)).into_iter().map(|b| b.0).collect::<Vec<_>>();
        assert_eq!(s(json!({ "effect": "static", "colors": ["#010203"] })), [vec![7, 3, 1], vec![7, 0x0a, 1], vec![7, 0x0b, 1, 0, 1, 2, 3], vec![7, 0x0c, 1, 4]]);
        assert_eq!(s(json!({ "effect": "wave", "direction": 2 }))[1], [7, 0x0a, 1, 6, 1]);
        let k = two_keys(0x195d, 0x2047, 100.0);
        assert_eq!((k.len(), k[4].0.clone(), k[5].0.clone(), k[8 + 105].0.clone()), (1 + 4 + 3 + 104 + 2, vec![7, 0x0e, 1, 3], vec![7, 0x0a, 1, 7, 1], vec![7, 0x0d, 1, 255]));
        assert!(k.contains(&(vec![7, 0x0d, 1, 0x0b, 1, 2, 3], 8)) && k.contains(&(vec![7, 0x0d, 1, 8, 4, 5, 6], 8)));
    }

    #[test]
    fn sagaris_b820r_and_horde_bytes() {
        let s = sent(&steps(0x0b05, 0x1835, json!({ "effect": "reactive", "colors": ["#102030"], "speed": 3 }), 100.0));
        assert_eq!(s, [(vec![6, 0x0b, 4, 0, 0, 1, 2, 3], 65), (vec![6, 0x0b, 1, 5, 3, 3], 65)]);
        assert_eq!(sent(&steps(0x0b05, 0x1835, json!({ "effect": "breathing", "colors": ["#102030"] }), 100.0)).len(), 8);
        let k = two_keys(0x09da, 0xfa10, 100.0);
        // Esc is light 0 and Q, 38.
        assert_eq!((k.len(), k[0].0.clone(), k[1].0.clone()), (8, vec![7, 3, 6, 1], vec![7, 3, 6, 0, 0, 0, 0, 0, 1]));
        assert_eq!([&k[2].0[..7], &k[3].0, &k[4].0[..7], &k[7].0], [&[7, 3, 6, 7, 0, 0, 1][..], &[7, 3, 6, 8], &[7, 3, 6, 9, 0, 0, 2], &[7, 3, 6, 0x0c]]);
        assert_eq!([k[2].0[44], k[4].0[44], k[6].0[44]], [4, 5, 6]);
        let s = sent(&steps(0x1e7d, 0x303e, json!({ "effect": "static", "colors": ["#ff0203"] }), 100.0));
        assert_eq!((s[0].clone(), s[1].1, &s[1].0[..7], &s[1].0[22..]), ((vec![0x13, 8, 1], 8), 24, &[0x18, 24, 0xff, 0xff, 0xff, 2, 3][..], &(0x18 + 24 + 2 * 0xff + 6 * 0x104u16).to_le_bytes()[..]));
    }

    #[test]
    fn hyperx_bytes() {
        let s = sent(&steps(0x0951, 0x16be, json!({ "effect": "breathing", "colors": ["#010203", "#040506"], "speed": 3 }), 100.0));
        let (b, len) = &s[0];
        assert_eq!((s.len(), *len, &b[..0x0b]), (1, 264, &[7, 2, 1, 0, 0, 0, 0, 0, 0, 1, 2][..]));
        assert_eq!([&b[0x29..0x2c], &b[0x41..0x44], &b[0x59..0x5c]], [[0, 1, 4], [0, 2, 5], [0, 3, 6]]);
        assert_eq!(b[0x6b..], [9, 9, 5, 5, 6, 5, 9, 9, 1, 1, 1, 1, 1, 1, 1, 1]);
        let s = sent(&steps(0x0951, 0x16be, json!({ "effect": "static", "colors": ["#010203"] }), 100.0));
        assert_eq!(s.len(), 5);
        assert_eq!((&s[2].0[..9], s[2].0[149]), (&[7, 6, 1, 2, 0, 0, 0, 0, 2][..], 2));
        assert_eq!((&s[4].0[..10], s[4].0[0x28], s[4].0[0x39]), (&[7, 6, 1, 4, 0, 0, 0, 0, 1, 1][..], 2, 3));
        assert_eq!(s[4].0.iter().filter(|v| **v != 0).count(), 4 + 66);
    }

    #[test]
    fn cooler_master_v3() {
        let keyboard = |pid, v: Value, profile: &[u8]| {
            let io = Fake::default();
            io.0.borrow_mut().replies.extend([vec![9; 64], profile.to_vec()]);
            let m = model(0x2516, pid);
            let r = run(&io, &m.proto.encode(&m.look(&v, 100.0).unwrap()));
            let sent = io.0.borrow().sent.clone();
            (r, sent)
        };
        let reply = [2, 0x81, 0x24, 3, 1, 0, 2, 0];
        let fire = json!({ "effect": "fireball", "speed": 3, "colors": ["#010203"] });
        let (r, s) = keyboard(0x016f, fire.clone(), &reply);
        r.unwrap();
        assert!(s.iter().all(|b| b.len() == 65));
        assert_eq!(s[0][..8], [0, 2, 0x81, 0x24, 3, 1, 0, 0]);
        // 2 * 0xc9 + 0xc8, and 2 * 0xc9 + 12 * 10.
        assert_eq!(s[1][..9], [0, 1, 0x81, 0x5a, 2, 1, 0, 12, 0]);
        assert_eq!(s[2][..18], [0, 1, 0x81, 0x0a, 2, 10, 0, 255, 255, 0x54, 1, 2, 3, 0, 0, 0, 1, 0]);
        let (r, s) = keyboard(0x014f, fire.clone(), &[2, 0x81, 0x44, 2, 1, 0, 0]);
        r.unwrap();
        assert_eq!((&s[0][..5], &s[1][..8], &s[2][..16]), (&[0, 2, 0x81, 0x44, 2][..], &[0, 1, 0x81, 0x90, 0, 1, 0, 11][..], &[0, 1, 0x81, 99, 0, 9, 0, 255, 255, 0x54, 1, 2, 3, 0, 0, 0][..]));
        // Without knowing the profile, or in one that does not exist, nothing is written.
        for bad in [&[][..], &[2, 0x81, 0x24, 3, 1], &[2, 0x81, 0x24, 3, 1, 0, 4]] {
            let (r, s) = keyboard(0x016f, fire.clone(), bad);
            assert!(r.is_err() && s.len() == 1);
        }
        // Per key, the receiver takes 20 bytes per packet: 4 + 71 * 4.
        let (r, s) = keyboard(0x01c3, json!({ "effect": "keys", "keys": { "110": "#010203" } }), &reply);
        r.unwrap();
        let keys: Vec<_> = s.iter().filter(|b| b[1] == 0x0a).collect();
        assert!(s.iter().all(|b| b.len() == 33) && keys.len() == 15);
        assert_eq!((&keys[0][..12], keys[1][2]), (&[0, 0x0a, 0x8f, 0, 0, 0x1c, 1, 1, 2, 3, 255, 0][..], 1));
    }

    #[test]
    fn masterkeys_bytes() {
        let s = sent(&steps(0x2516, 0x003b, json!({ "effect": "wave", "speed": 3, "direction": 2, "colors": ["#010203"] }), 100.0));
        assert_eq!((s[0].0.clone(), s[1].0.clone()), (vec![0, 0x41, 1], vec![0, 0x51, 0x28, 0, 0, 4]));
        assert_eq!(s[2], ([&[0, 0x51, 0x2c, 0, 0, 4, 0x2a, 4, 255, 255, 255, 1, 2, 3, 0, 0, 0][..], &[255; 48]].concat(), 65));
        // Q is light 8 on the large one.
        let s = sent(&steps(0x2516, 0x003b, json!({ "effect": "keys", "keys": { "17": "#010203" } }), 100.0));
        assert_eq!((s.len(), s[0].0.clone(), s[1].0[..5].to_vec(), s[1].0[29..].to_vec(), s[8].0.clone()), (9, vec![0, 0x41, 2], vec![0, 0xc0, 2, 0, 0], vec![1, 2, 3], vec![0, 0xc0, 2, 14]));
    }

    #[test]
    fn ducky_shine_bytes() {
        let s = sent(&steps(0x04d9, 0x0348, json!({ "effect": "keys", "keys": { "110": "#010203", "57": "#040506" } }), 100.0));
        assert_eq!((s.len(), s[0].0.clone(), s[10].0.clone()), (11, vec![0, 0x41, 1], vec![0, 0x51, 0x28, 0, 0, 255]));
        assert_eq!(s[1].0, [0, 0x56, 0x81, 0, 0, 1, 0, 0, 0, 8, 0, 0, 0, 0xaa, 0xaa, 0xaa, 0xaa]);
        assert_eq!(s[2].0, [0, 0x56, 0x83, 0, 0, 1, 0, 0, 0, 0x80, 1, 0, 0xc1, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 1, 2, 3]);
        // Right Shift is light 82, at 246 - 40 = 3 * 60 + 26.
        assert_eq!((&s[6].0[..5], &s[6].0[31..]), (&[0, 0x56, 0x83, 4, 0][..], &[4, 5, 6][..]));
    }

    #[test]
    fn roccat_bytes() {
        let sum = |b: &[u8]| b[..b.len() - 2].iter().map(|v| *v as u16).sum::<u16>().to_le_bytes();
        let s = steps(0x1e7d, 0x307a, json!({ "effect": "keys", "keys": { "110": "#010203", "17": "#040506" } }), 100.0);
        let [Feature(b), Ready(3), Feature(off), Ready(3)] = &s[..] else { panic!("{s:?}") };
        // Q is light 7 and Esc, 0; twelve reds, twelve greens and twelve blues.
        assert_eq!((b.len(), &b[..9]), (443, &[0x0d, 0xbb, 1, 0, 1, 6, 0, 0x45, 0][..]));
        assert_eq!((b[9], b[21], b[33], b[16], b[28], b[40]), (1, 2, 3, 4, 5, 6));
        assert_eq!((b[441..].to_vec(), off.clone()), (sum(b).to_vec(), vec![0x15, 0, 0]));
        let s = steps(0x1e7d, 0x3124, json!({ "effect": "static", "colors": ["#010203"] }), 0.0);
        let [Feature(b), Ready(4), Feature(off), _] = &s[..] else { panic!("{s:?}") };
        assert_eq!(b[..24], [0x11, 26, 0, 1, 6, 1, 0, 0, 0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3]);
        assert_eq!((b[24..].to_vec(), off.clone()), (sum(b).to_vec(), vec![0x0e, 5, 0, 0, 0]));
        assert_eq!(sent(&steps(0x1e7d, 0x2ee2, json!({ "effect": "wave", "speed": 3 }), 100.0))[0].0[..7], [0x11, 0x1e, 2, 0, 0x0a, 11, 0x45]);
        let s = steps(0x1e7d, 0x2f09, json!({ "effect": "keys", "keys": { "17": "#040506" } }), 100.0);
        let ([Feature(b), Ready(3), Feature(keep), ..], [.., Feature(off), Ready(3)]) = (&s[..], &s[..]) else { panic!("{s:?}") };
        assert_eq!((b.len(), &b[..9], b[9 + 21], b[9 + 22], b[9 + 23], &b[330..]), (332, &[0x11, 0x4c, 1, 2, 1, 6, 0x45, 0xfb, 0][..], 4, 5, 6, &sum(b)[..]));
        assert_eq!((keep.len(), &keep[..3], keep[19], keep[23], keep[67], keep[91], off.len()), (123, &[0x13, 0x7b, 0x1e][..], 0xa4, 0xa5, 0xb0, 0xb6, 5));
        assert_eq!(s.iter().filter(|x| *x == &Feature(keep.clone())).count(), 3);
    }

    #[test]
    fn sonix_bytes() {
        let s = sent(&steps(0x046a, 0x0079, json!({ "effect": "static", "colors": ["#010203"] }), 100.0));
        assert_eq!(s, [(vec![4, 0x71, 0, 6, 9, 0, 0, 0x55, 0, 3, 4, 0, 0, 0, 1, 2, 3], 64)]);
        // 0xff counts as -1.
        assert_eq!(sent(&steps(0x046a, 0x0079, json!({ "effect": "static", "colors": ["#ff0000"] }), 100.0))[0].0[1..3], [0x6a, 0]);
        let s = sent(&steps(0x046a, 0x0079, json!({ "effect": "keys", "keys": { "110": "#010203", "17": "#040506" } }), 100.0));
        assert_eq!((s.len(), s[0].0.clone(), s[8].0.clone()), (10, vec![4, 1, 0, 1], vec![4, 2, 0, 2]));
        // Q is light 8.
        assert_eq!(s[1].0, [&[4, 0x56, 0, 0x0b, 0x36, 0, 0, 0, 1, 2, 3][..], &[0; 21], &[4, 5, 6]].concat());
        assert_eq!(s[7].0, [4, 0x86, 0, 0x0b, 0x36, 0x44, 1]);
        let s = sent(&steps(0x320f, 0x5000, json!({ "effect": "vertical", "speed": 3, "direction": 2 }), 50.0));
        assert_eq!(s, [(vec![4, 0x20, 0, 6, 8, 0, 0, 0, 0x0c, 2, 0, 3, 1], 64)]);
        let s = sent(&steps(0x320f, 0x5000, json!({ "effect": "keys", "keys": { "110": "#010203" } }), 100.0));
        assert_eq!((s.len(), &s[0].0[8..], &s[1].0[..11]), (8, &[0x14, 4][..], &[4, 0x4d, 0, 0x11, 0x36, 0, 0, 0, 1, 2, 3][..]));
        let s = sent(&steps(0x17ef, 0x619a, json!({ "effect": "corrugated", "speed": 1 }), 100.0));
        assert_eq!(s, [(vec![4, 0, 0, 6, 0x38, 0, 0, 0, 0, 1, 2, 4, 1, 1], 64)]);
    }

    #[test]
    fn cooler_master_bytes() {
        let s = sent(&steps(0x2516, 0x0067, json!({ "effect": "wave", "speed": 1 }), 100.0));
        let want: [&[u8]; 6] = [
            &[0, 0x41, 0x80],
            &[0, 0x52],
            &[0, 0x56, 0x81, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0x99, 0x99, 0x99, 0x99],
            &[0, 0x56, 0x83, 0, 0, 1, 0, 0, 0, 0, 0x32, 0, 0xc1, 0x17, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 4, 1, 0, 0, 4, 8],
            &[0, 0x41, 0x80],
            &[0, 0x51, 0x28, 0, 0, 0xff],
        ];
        assert_eq!(s, want.map(|b| (b.to_vec(), 65)));
        let look = |v| sent(&steps(0x2516, 0x0067, v, 100.0))[3].0[9..].to_vec();
        assert_eq!(look(json!({ "effect": "static", "colors": ["#010203"] })), [0, 1, 0, 0xc1, 0, 0, 0, 0, 1, 2, 3, 0xff]);
        assert_eq!(look(json!({ "effect": "spectrum" })), [0, 0x31, 0, 0xc1, 8, 0, 0, 0, 0x40, 0, 0xff, 0xff, 0, 0, 3]);
        assert_eq!(look(json!({ "effect": "breathing", "colors": ["#010203"] })), [0, 0x30, 0, 0xc1, 0x0c, 0, 0, 0, 1, 2, 3, 0xff, 1, 0, 4]);
        assert_eq!(look(json!({ "effect": "circle" })), [0, 0x34, 0, 0xc1, 4, 0, 0, 0, 0, 0, 0xff, 0xff, 0, 0, 0xfd, 0, 0, 8, 0, 4, 0xa0, 0, 0x30]);
        assert_eq!(look(json!({ "effect": "tornado", "direction": 2, "speed": 1 })), [0, 0x83, 0, 0xc1, 4, 0, 0, 0, 0, 0, 0xff, 0xff, 0, 0, 0, 0, 0, 0x0c, 0, 0, 0x30, 0, 0x10]);
    }

    #[test]
    fn asus_bytes() {
        let s = |pid, v, level| sent(&steps(0x0b05, pid, v, level));
        assert_eq!(s(0x1875, json!({ "effect": "static", "colors": ["#010203"] }), 100.0), [(vec![0, 0x51, 0x2c, 0, 0, 0, 100, 0, 0, 2, 1, 2, 3], 65)]);
        assert_eq!(s(0x1875, json!({ "effect": "breathing", "colors": ["#010203", "#040506"], "speed": 1 }), 50.0)[0].0, [0, 0x51, 0x2c, 1, 0, 15, 50, 16, 0, 2, 1, 2, 3, 4, 5, 6]);
        assert_eq!(s(0x18f8, json!({ "effect": "reactive" }), 100.0)[0].0, [0, 0x51, 0x2c, 3, 0, 30, 100, 1, 0, 2]);
        assert_eq!(s(0x18f8, json!({ "effect": "wave", "speed": 1 }), 100.0)[0].0[..19], [0, 0x51, 0x2c, 4, 0, 255, 100, 0, 4, 2, 7, 14, 255, 0, 0, 28, 255, 127, 0]);
        let w = s(0x1ab3, json!({ "effect": "wave", "speed": 3, "direction": 2 }), 100.0);
        assert_eq!(w[0].0, [0, 0x51, 0x2c, 4, 2, 0, 100, 0, 0, 2, 7, 14, 255, 0, 0, 28, 255, 127]);
        assert_eq!(w[1].0, [0, 0x51, 0x2c, 4, 1, 42, 255, 255, 0, 57, 0, 255, 0, 71, 0, 0, 255, 85, 75, 0, 130]);
        assert_eq!(w[2].0, [0, 0x51, 0x2c, 4, 0, 100, 148, 0, 211]);
        assert_eq!(s(0x1899, json!({ "effect": "wave" }), 100.0)[0].0[..18], [0, 0x51, 0x2c, 4, 0, 30, 100, 0, 4, 5, 1, 255, 0, 0, 2, 255, 127, 0]);
        assert_eq!(s(0x1945, json!({ "effect": "breathing", "colors": ["#010203"] }), 100.0)[0].0, [0, 0x51, 0x2c, 1, 0, 1, 100, 0, 0, 1, 2, 3]);
    }

    #[test]
    fn other_bytes() {
        let msi = |v| sent(&steps(0x0db0, 0x0b30, v, 100.0));
        assert_eq!(msi(json!({ "effect": "breathing", "colors": ["#00ff10"], "speed": 1 })), [(vec![7, 0xff, 0x20, 3, 0, 1, 3], 8)]);
        assert_eq!(msi(json!({ "effect": "rainbow", "direction": 2 })), [(vec![7, 0xff, 0x30, 0, 1, 2, 3], 8)]);
        assert_eq!(msi(json!({ "effect": "static", "colors": ["#000000"] })), [(vec![7, 0xff], 8)]);

        let ducky = |v| sent(&steps(0x04d9, 0x0245, v, 100.0));
        let s = ducky(json!({ "effect": "reactive-color", "colors": ["#010203"] }));
        assert_eq!(s[3].0, [&[0, 0x51, 0x2b, 2, 0, 4, 0x38, 0, 0xff, 0xff, 0xff, 1, 2, 3, 0, 0, 0][..], &[0xff; 48]].concat());
        assert_eq!([&s[0].0[..], &s[1].0, &s[2].0, &s[4].0], [&[0, 0x41][..], &[0, 0x41, 1], &[0, 0x51, 0x28, 0, 0, 4], &[0, 0x52, 0x28]]);
        assert_eq!(s[5].0, [&[0, 0x51, 0x28, 0, 0, 0xe1][..], &[0; 12], &[4]].concat());
        assert_eq!(ducky(json!({ "effect": "wave", "direction": 2 }))[3].0[5..9], [5, 0x3c, 6, 0x0a]);
        assert_eq!(ducky(json!({ "effect": "wave" })).len(), 9);
        assert_eq!(ducky(json!({ "effect": "static", "colors": ["#010203"] }))[4].0, [0, 0xc0, 0, 0, 0, 1, 2, 3]);

        let s = sent(&steps(0x17ef, 0x60d5, json!({ "effect": "starlight-two", "colors": ["#010203", "#040506"], "speed": 3 }), 100.0));
        assert_eq!(s[0], (vec![0, 0x14, 0, 0x5a], 9));
        assert_eq!((&s[1].0[..5], &s[1].0[0x11..0x19], s[1].1), (&[0, 1, 0x0a, 2, 3][..], &[1, 2, 3, 0, 4, 5, 6, 0][..], 65));
        assert_eq!(s[1].0[0x19..], [0, 0xff, 0, 0, 0, 0, 0xff, 0, 0xff, 0, 0xff, 0, 0xff, 0, 0xff, 0xff, 0, 0, 0, 0xff, 0xff]);

        let evga = |v| sent(&steps(0x3842, 0x2608, v, 100.0));
        let s = evga(json!({ "effect": "static", "colors": ["#010203"] }));
        assert_eq!((s[0].clone(), s[1].clone()), ((vec![6, 0xea, 2], 792), (vec![7, 0xea, 2, 0x0c, 0, 0, 0, 0xff, 1], 136)));
        assert_eq!(s[2].0, [&[7, 0xea, 2, 0x0d, 0, 0, 0, 0x7b, 0x80][..], &[0; 15], &[0xff, 1, 2, 3]].concat());
        let s = evga(json!({ "effect": "breathing", "colors": ["#010203"], "speed": 1 }));
        assert_eq!((s[2].0[3], &s[2].0[24..]), (0x0e, &[0x10, 0x27, 0x0a, 0xff, 1, 2, 3][..]));
        let s = evga(json!({ "effect": "wave", "speed": 3 }));
        assert_eq!((&s[1].0[8..], s[2].0[12], &s[2].0[24..31]), (&[5, 3][..], 3, &[0xf4, 1, 7, 0xff, 255, 0, 0][..]));

        let alien = |v| sent(&steps(0x04f2, 0x1830, v, 100.0));
        let s = alien(json!({ "effect": "wave", "speed": 1 }));
        assert_eq!(s[0], (vec![0, 5, 1, 0x51], 65));
        assert_eq!(s[1].0, [0, 5, 1, 0x10, 0, 0, 0, 0, 0, 0, 0x2d, 0x0a, 0, 1, 3, 1]);
        assert_eq!(s[2].0, [0, 5, 1, 0, 0, 0, 0, 0, 0, 0, 0x10, 0x0a, 1, 2, 1]);
        assert_eq!(alien(json!({ "effect": "morph", "colors": ["#010203", "#040506"] }))[1].0, [0, 5, 1, 3, 1, 2, 3, 4, 5, 6, 0x23, 0x0a, 0, 1, 2]);
    }

    #[test]
    fn royuan_bytes() {
        let s = |pid, v, level| steps(0x3151, pid, v, level);
        // 07 + 04 + 02 + 04 + 17 (other way, one color) + 01 + 02 + 03 = 2e.
        let v = s(0x4003, json!({ "effect": "wave-color", "colors": ["#010203"], "speed": 2, "direction": 2 }), 100.0);
        assert_eq!((v.len(), &v[0], &v[2]), (3, &Wait(500), &Wait(1500)));
        assert_eq!(sent(&v), [(vec![0, 7, 4, 2, 4, 0x17, 1, 2, 3, 0xff - 0x2e], 65)]);
        assert_eq!(sent(&s(0x4003, json!({ "effect": "wave-vertical", "speed": 3 }), 50.0))[0].0, [0, 7, 4, 0, 2, 0x28, 0, 0, 0, 0xff - 0x35]);
        assert_eq!(sent(&s(0x4003, json!({ "effect": "off" }), 100.0))[0].0, [0, 7, 0, 4, 0, 8, 0, 0, 0, 0xff - 0x13]);
        assert_eq!(s(0x5029, json!({ "effect": "static", "colors": ["#010203"] }), 100.0).len(), 1);
        assert_eq!(sent(&s(0x5029, json!({ "effect": "spectrum", "speed": 1 }), 0.0))[0].0, [0, 7, 3, 4, 0, 7, 0, 0, 0, 0xff - 0x15]);
        // 07 + 04 + 05 + 04 + 38 = 4c; the next power of two is 80.
        assert_eq!(sent(&s(0x4010, json!({ "effect": "drift-vertical", "speed": 3, "direction": 2 }), 100.0))[0].0, [0, 7, 4, 5, 4, 0x38, 0, 0, 0, 0x80 - 0x4c - 1]);
        assert_eq!(sent(&s(0x4010, json!({ "effect": "snow", "speed": 3 }), 100.0))[0].0[..6], [0, 7, 0x11, 4, 4, 8]);
        // 07 + 01 + 00 + 04 + 07 + 2d = 40, already a power of two.
        assert_eq!(sent(&s(0x4015, json!({ "effect": "static", "colors": ["#2d0000"] }), 100.0))[0].0, [0, 7, 1, 0, 4, 7, 0x2d, 0, 0, 0xff]);
    }

    fn answering(replies: Vec<Vec<u8>>) -> Fake {
        let f = Fake::default();
        f.0.borrow_mut().replies = replies.into();
        f
    }

    #[test]
    fn royuan_identity() {
        let ask = |pid, product: &str, replies| {
            let f = answering(replies);
            let mut k = Lights::new(model(0x3151, pid), f.clone(), 0);
            (k.identify(product).is_ok(), k, f)
        };
        let reply = [&[0, 0x87][..], &[0; 63]].concat();
        let (ok, k, f) = ask(0x4015, "Akko 5075B Plus", vec![vec![], reply.clone()]);
        assert!(ok && matches!(k.proto, Proto::Royuan(royuan::Kind::Akko5075)));
        assert_eq!(f.0.borrow().sent[0][..10], [0, 0x87, 0, 0, 0, 0, 0, 0, 0x78, 0]);
        assert_eq!(sent(&k.proto.encode(&k.model.look(&json!({ "effect": "off" }), 100.0).unwrap()))[0].0[..6], [0, 7, 1, 4, 0, 7]);
        assert_eq!(sent(&k.proto.encode(&k.model.look(&json!({ "effect": "static", "colors": ["#010203"] }), 100.0).unwrap()))[0].0[..6], [0, 7, 1, 4, 4, 8]);
        let (ok, k, f) = ask(0x4015, "", vec![]);
        assert!(ok && matches!(k.proto, Proto::Royuan(royuan::Kind::Legacy)) && f.0.borrow().sent.is_empty());
        assert!(ask(0x4003, "", vec![reply]).0);
        for r in [vec![], vec![vec![0, 0x87]], vec![vec![0; 65]; 5]] {
            assert!(!ask(0x4003, "Akko", r).0, "no reply, no commands");
        }
    }

    #[test]
    fn das_bytes() {
        let v = json!({ "effect": "keys", "keys": { "110": "#010203", "42": "#040506" } });
        let s = sent(&steps(0x24f0, 0x2037, v.clone(), 100.0));
        assert_eq!((s.len(), s[5].clone()), (132, (vec![1, 0xea, 8, 0x78, 8, 5, 1, 1, 2, 3, 0xea ^ 0x78 ^ 5 ^ 1 ^ 1 ^ 2 ^ 3], 11)));
        // On ISO, key 42 is light 81; light 7 sits next to the left Shift.
        assert_eq!((&s[7].0[5..10], &s[81].0[5..10]), (&[7, 1, 0, 0, 0][..], &[81, 1, 4, 5, 6][..]));
        assert_eq!((&s[130].0[..5], s[130].1), (&[1, 0xea, 6, 0x78, 6][..], 9));
        assert_eq!(s[131], (vec![1, 0xea, 3, 0x78, 0x0a, 0xea ^ 3 ^ 0x78 ^ 0x0a], 6));

        // Version with \"16\" or \"63\" in place, and a zero checksum.
        let version = |layout: &[u8; 2], len: u8| {
            let mut a = [&[1, len, 0xb0, 0][..], b"V00", layout, &[b'1'; 15]].concat();
            a[23] = a[..23].iter().fold(0, |x, y| x ^ y);
            [a.chunks(8).map(<[u8]>::to_vec).collect(), vec![vec![0]]].concat()
        };
        let ask = |replies| {
            let f = answering(replies);
            let mut k = Lights::new(model(0x24f0, 0x2037), f.clone(), 0);
            k.identify("").unwrap();
            let Proto::Das(d) = k.proto else { panic!() };
            (d.split, d.ansi, k, f)
        };
        for (r, want) in [(version(b"16", 20), (false, true)), (version(b"63", 20), (false, true)), (version(b"10", 20), (false, false)), (version(b"16", 12), (false, false)), (version(b"16", 60), (false, false)), (vec![], (true, false))] {
            let (split, ansi, ..) = ask(r);
            assert_eq!((split, ansi), want);
        }
        let (_, _, mut k, f) = ask([vec![vec![0]], version(b"16", 20)].concat());
        assert!(matches!(k.proto, Proto::Das(das::Das { split: true, ansi: true })));
        assert_eq!(f.0.borrow().sent, [vec![1, 0xea, 2, 0xb0, 0xea ^ 2 ^ 0xb0], vec![1, 0xea, 2, 0xb0, 0xea ^ 2 ^ 0xb0, 0, 0, 0]]);
        f.0.borrow_mut().sent.clear();
        k.write("effect", &v).unwrap();
        let sent = &f.0.borrow().sent;
        assert_eq!((&sent[14], &sent[15], sent.len()), (&vec![1, 0xea, 8, 0x78, 8, 7, 1, 4], &vec![1, 5, 6, 0xea ^ 0x78 ^ 7 ^ 1 ^ 4 ^ 5 ^ 6, 0, 0, 0, 0], 130 * 2 + 2 + 1));
    }

    #[test]
    fn laptop_bytes() {
        let len = |v, level| sent(&steps(0x048d, 0xc965, v, level));
        assert_eq!(len(json!({ "effect": "static", "colors": ["#010203"] }), 100.0), [([&[0xcc, 0x16, 1, 1, 2][..], &[1, 2, 3].repeat(4)].concat(), 33)]);
        assert_eq!(len(json!({ "effect": "wave", "speed": 3 }), 0.0)[0].0, [&[0xcc, 0x16, 4, 4, 1][..], &[0; 13], &[1]].concat());
        assert_eq!(len(json!({ "effect": "wave", "speed": 1, "direction": 2 }), 0.0)[0].0, [&[0xcc, 0x16, 4, 1, 1][..], &[0; 14], &[1]].concat());
        let rog = |v, level| sent(&steps(0x0b05, 0x19b6, v, level));
        let end = |bright| [(vec![0x5d, 0xb4], 64), (vec![0x5d, 0xba, 0xc5, 0xc4, bright], 64)];
        let b = rog(json!({ "effect": "starlight", "colors": ["#010203", "#040506"], "speed": 3 }), 100.0);
        assert_eq!((&b[0], &b[1..]), (&(vec![0x5d, 0xb3, 0, 4, 1, 2, 3, 0xf5, 0, 0, 4, 5, 6], 64), &end(3)[..]));
        let b = rog(json!({ "effect": "rainbow-vertical", "direction": 2 }), 33.0);
        assert_eq!((&b[0].0[..9], &b[1..]), (&[0x5d, 0xb3, 0, 3, 0, 0, 0, 0xeb, 3][..], &end(1)[..]));
        assert_eq!(rog(json!({ "effect": "flash" }), 0.0)[0].0, [0x5d, 0xb3, 0, 0x0a, 0, 0, 0, 0xeb, 0, 0xff]);

        let q = json!({ "effect": "keys", "keys": { "17": "#010203" } });
        let clevo = |v| steps(0x048d, 0x600b, v, 50.0);
        let s = clevo(q.clone());
        assert_eq!((s.len(), &s[0], &s[7]), (13, &Feature(vec![8, 2, 0x33, 0, 25, 0, 0, 0]), &Feature(vec![0x16, 0, 3, 0, 0, 0, 0, 0])));
        // The Q is the third light of the fourth row: blue, green and red go apart.
        assert_eq!(s[8], Write(packet(65, &[(4, &[3]), (25, &[2]), (46, &[1])])));
        assert_eq!(clevo(json!({ "effect": "wave-vertical", "speed": 1, "direction": 2 })), [Feature(vec![8, 2, 3, 10, 25, 8, 4, 0])]);
        assert_eq!(clevo(json!({ "effect": "off" })), [Feature(vec![8, 1, 0, 0, 0, 0, 0, 0])]);
        let clevo = |v| steps(0x048d, 0x8910, v, 50.0);
        let s = clevo(q.clone());
        assert_eq!((s.len(), &s[..2]), (122, &[Feature(vec![0xcc, 0, 0x0c, 0, 0, 0]), Feature(vec![0xcc, 9, 5, 0, 0, 0])][..]));
        assert_eq!(s[2..].iter().filter(|s| matches!(s, Feature(b) if b[3..] != [0; 3])).collect::<Vec<_>>(), [&Feature(vec![0xcc, 1, 0x42, 1, 2, 3])]);
        assert_eq!(clevo(json!({ "effect": "wave", "direction": 2 })), [Feature(vec![0xcc, 0, 4, 0, 0, 0]), Feature(vec![0xcc, 0x15, 0x78, 0, 0, 0]), Feature(vec![0xcc, 9, 5, 5, 0, 0])]);
        assert_eq!(clevo(json!({ "effect": "flash-color", "colors": ["#010203"], "speed": 3 })), [Feature(vec![0xcc, 0x0b, 0xaa, 1, 2, 3]), Feature(vec![0xcc, 9, 5, 10, 0, 0])]);
        let s = steps(0x1038, 0x113a, q, 100.0);
        let Feature(b) = &s[0] else { panic!() };
        assert_eq!((s.len(), b.len(), &b[..9], &b[69..73]), (2, 525, &[0, 0x0c, 0, 0x66, 0, 4, 0, 0, 0][..], &[0x14, 1, 2, 3][..]));
        assert!(matches!(&s[1], Feature(b) if b[5 + 4 * 63] == 0xff));
        let two = |e| json!({ "effect": e, "colors": ["#0a0b0c", "#646464"], "speed": 3, "direction": 2 });
        assert_eq!(steps(0x1462, 0x1563, two("morph"), 50.0), [Feature(packet(64, &[(0, &[2, 0, 6, 2, 5, 2, 10, 11, 12, 100, 100, 100])]))]);
        assert_eq!(steps(0x1462, 0x1563, json!({ "effect": "off" }), 50.0), [Feature(packet(64, &[(0, &[2])]))]);
        let zones = [Feature(packet(64, &[(0, &[2, 1, 15])])), Feature(packet(64, &[(0, &[2, 2, 4, 0x2c, 1, 0, 0, 15, 1, 1, 0, 5, 5, 6, 50, 50, 50, 50, 100, 5, 5, 6])]))];
        assert_eq!(steps(0x1462, 0x1601, two("wave"), 50.0), zones);
        assert_eq!(steps(0x0cf2, 0x5130, json!({ "effect": "wave", "speed": 3, "direction": 2 }), 50.0), [Feature(vec![0xa4, 0x21, 7, 50, 9, 2, 0, 0, 0, 0x0f, 0])]);

        let ask = |replies| {
            let f = answering(replies);
            let mut k = Lights::new(model(0x0cf2, 0x5130), f.clone(), 0);
            k.identify("").unwrap();
            (k, f)
        };
        // The first one has a single zone: it is the logo.
        let (mut k, f) = ask(vec![vec![0xa1, 2, 0x83, 0x21, 0], vec![0xa3, 0x83, 0, 5, 1, 2, 0, 0, 0], vec![0xa3, 0x21, 0, 5, 16, 0x0a, 0, 0, 0]]);
        assert_eq!(k.proto.effects().iter().map(|f| f.id).collect::<Vec<_>>(), ["static", "breathing"]);
        k.write("effect", &json!({ "effect": "breathing", "colors": ["#010203"], "speed": 2 })).unwrap();
        assert_eq!(f.0.borrow().sent, [vec![0xa2, 0x83], vec![0xa2, 0x21], vec![0xa4, 0x21, 4, 100, 3, 1, 1, 2, 3, 0xff, 0xff]]);
        for r in [vec![], vec![vec![0xa1, 1]], vec![vec![0xa1, 255, 0, 0, 0]], vec![vec![0xa1, 1, 0x21, 0, 0], vec![0xa3, 0x21, 0, 9, 17, 0, 0, 0, 0]], vec![vec![0xa1, 1, 0x21, 0, 0], vec![0xa3, 0x20, 0, 9, 4, 0, 0, 0, 0]]] {
            assert!(matches!(ask(r).0.proto, Proto::Acer(t) if t == laptops::NITRO));
        }
    }

    /// Esc in one color and Q in another.
    fn two_keys(vid: u16, pid: u16, level: f64) -> Vec<(Vec<u8>, usize)> {
        sent(&steps(vid, pid, json!({ "effect": "keys", "keys": { "110": "#010203", "17": "#040506" } }), level))
    }

    #[test]
    fn corsair_k55_xt_bytes() {
        let s = |v| sent(&steps(0x1b1c, 0x1ba1, v, 100.0));
        let v = s(json!({ "effect": "static", "colors": ["#010203"] }));
        assert_eq!((v.len(), v.iter().all(|p| p.1 == 65)), (10, true));
        assert_eq!([&v[0].0[..], &v[1].0, &v[2].0, &v[3].0, &v[4].0], [&[0, 8, 1, 3, 0, 2][..], &[0, 8, 2, 0x5f], &[0, 8, 0x0d, 0, 1], &[0, 8, 0x0d, 1, 0x61, 0x6d], &[0, 8, 9, 1]]);
        assert_eq!(v[5].0[..21], [0, 8, 6, 1, 0x7c, 0, 0, 0, 0x7e, 0x20, 1, 0, 0, 0, 1, 0xff, 3, 2, 1, 0x70, 0x6e]);
        // 46 filler bytes in the first, 61 in the second and the last 6 in the third.
        assert_eq!((v[5].0[64], &v[6].0[..6], &v[7].0[..]), (0x09, &[0, 8, 7, 1, 0x07, 0x27][..], &[0, 8, 7, 1, 0x32, 0x30, 0x51, 0x50, 0x52, 0x6d][..]));
        assert_eq!([&v[8].0[..], &v[9].0], [&[0, 8, 5, 1, 1][..], &[0, 0, 1, 3, 0, 1]]);
        assert_eq!(s(json!({ "effect": "color-wave", "colors": ["#010203", "#040506"], "speed": 3, "direction": 2 }))[5].0[..24], [0, 8, 6, 1, 0x80, 0, 0, 0, 0xff, 0x7b, 1, 5, 5, 0, 2, 0xff, 3, 2, 1, 0xff, 6, 5, 4, 0x70]);
        assert_eq!(s(json!({ "effect": "rain", "speed": 1 }))[5].0[..16], [0, 8, 6, 1, 0x78, 0, 0, 0, 0x7e, 0xa0, 2, 3, 1, 0, 0, 0x70]);
        assert_eq!(s(json!({ "effect": "spiral", "direction": 2 }))[5].0[8..15], [0x87, 0xab, 0, 4, 7, 0, 0]);
        assert_eq!(s(json!({ "effect": "watercolor" }))[5].0[8..19], [0x22, 0, 3, 4, 0, 0, 1, 0xff, 0xff, 0xff, 0xff]);
    }

    #[test]
    fn per_key_bytes() {
        let s = two_keys(0x04d9, 0xa292, 100.0);
        // 70 lights: four reports of 51 bytes and one of 6.
        assert_eq!((s.len(), &s[0].0[..16], s[0].1), (5, &[0, 123, 16, 65, 0x50, 55, 0, 0, 125, 32, 3, 255, 2, 1, 2, 3][..], 64));
        assert_eq!((s[4].0[4..6].to_vec(), s[0].0[13 + 45..].to_vec()), (vec![0x54, 10], vec![4, 5, 6]));

        let s = two_keys(0x125f, 0x9418, 100.0);
        // Esc is light 11 and Q, 8.
        assert_eq!((s.len(), s[0].clone(), s[2].0[..7].to_vec()), (3, (vec![7, 0xea], 265), vec![7, 0xa3, 8, 0, 1, 0, 100]));
        assert_eq!((&s[1].0[6 + 32..6 + 36], &s[1].0[6 + 44..6 + 48]), (&[100, 4, 5, 6][..], &[100, 1, 2, 3][..]));

        let s = two_keys(0x195d, 0x2061, 100.0);
        // Esc is position 5 and Q, 7.
        assert_eq!((s[0].1, s[1].1, &s[0].0[..13]), (256, 256, &[8, 7, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 4][..]));
        assert_eq!((&s[0].0[107..], &s[1].0[..]), (&[0, 0, 0, 0, 0, 2, 0, 5][..], &[8, 7, 0, 1, 0, 0, 0, 0, 0, 0, 3, 0, 6][..]));

        let s = two_keys(0x264a, 0x3006, 50.0);
        // Esc is position 8 and Q, 0x12.
        assert_eq!((s.len(), &s[0].0[..], s[0].1), (4, &[7, 9, 1, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4][..], 264));
        assert_eq!(s[3].0, [7, 2, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 2, 0, 0, 8, 0, 0, 0x50]);
        assert_eq!(sent(&steps(0x264a, 0x3006, json!({ "effect": "wave", "speed": 1, "direction": 2 }), 100.0))[0].0, [7, 2, 1, 0, 0, 0, 0, 0, 1, 0, 1, 0, 3, 4, 0, 0, 8, 0, 0x10, 0x50]);
    }

    #[test]
    fn fnatic_bytes() {
        let s = |v, level| sent(&steps(0x2f0e, 0x0101, v, level));
        let v = s(json!({ "effect": "wave-color", "colors": ["#0a1420"], "speed": 3, "direction": 2 }), 50.0);
        assert_eq!(v, [(vec![0, 5, 10, 0, 0, 0, 0, 0, 5, 1, 2, 7, 0, 5, 10, 16, 100, 2], 65), (vec![0, 0x13, 1, 0, 0, 0, 0, 0, 0x13], 65), (vec![0, 4, 2, 0, 0, 0, 0, 0, 4, 1], 65)]);
        assert_eq!(s(json!({ "effect": "rain" }), 100.0)[0].0[8..], [5, 1, 2, 0x0b, 2, 0, 0, 0, 50, 3]);
        assert_eq!(s(json!({ "effect": "reactive" }), 100.0)[0].0[8..], [5, 1, 2, 9, 1, 0, 0, 0, 50, 1]);
        let v = s(json!({ "effect": "spectrum", "speed": 3 }), 100.0);
        assert_eq!((v[0].0[1..3].to_vec(), &v[0].0[8..22], v[0].0[8 + 3 + 43]), (vec![5, 47], &[5, 1, 2, 0x0d, 1, 6, 255, 0, 0, 0, 255, 255, 0, 20][..], 100));
        assert_eq!(s(json!({ "effect": "gradient" }), 100.0)[0].0[..17], [0, 5, 45, 0, 0, 0, 0, 0, 5, 1, 2, 0x0c, 6, 255, 0, 0, 0]);
    }

    #[test]
    fn cougar_bytes() {
        let s = |v, level| sent(&steps(0x060b, 0x7010, v, level));
        assert_eq!(s(json!({ "effect": "static", "colors": ["#010203"] }), 100.0), [(vec![0, 0x14, 0x2c, 0, 0, 0, 100, 0, 4, 0, 1, 2, 3], 65)]);
        assert_eq!(
            s(json!({ "effect": "wave-color", "colors": ["#102030"], "speed": 3 }), 50.0)[0].0,
            [0, 0x14, 0x2c, 4, 0, 1, 50, 0, 0, 2, 5, 20, 16, 32, 48, 40, 8, 16, 24, 60, 2, 4, 6, 80, 8, 16, 24, 100, 16, 32, 48]
        );
        assert_eq!(s(json!({ "effect": "wave-vertical", "speed": 1, "direction": 2 }), 100.0)[0].0, [0, 0x14, 0x2c, 4, 0, 10, 100, 2, 2, 2, 1, 100]);
        assert_eq!(s(json!({ "effect": "ripple-color", "colors": ["#010203"] }), 100.0)[0].0, [0, 0x14, 0x2c, 5, 0, 5, 100, 0, 4, 0, 1, 100, 1, 2, 3]);
        assert_eq!(s(json!({ "effect": "spectrum" }), 100.0)[0].0, [0, 0x14, 0x2c, 2, 0, 5, 100, 1, 4]);
        let k = two_keys(0x060b, 0x7010, 100.0);
        assert_eq!((k.len(), &k[0].0[..18]), (9, &[0, 0x14, 0x2c, 0x0b, 0, 0xff, 100, 0, 1, 0, 1, 2, 3, 9, 0, 0, 0, 18][..]));
        assert_eq!((k[1].0[8], k[8].0[8]), (2, 3));
        assert_eq!(k.iter().flat_map(|p| p.0[9..].chunks(4)).filter(|c| c.len() == 4 && c[1..] == [4, 5, 6]).count(), 1);
    }

    #[test]
    fn zet_and_aoc_bytes() {
        let s = |v, level| sent(&steps(0x2ea8, 0x2125, v, level));
        // Colors go by number: red, green, blue, yellow, magenta, cyan and white.
        for (c, n) in [("#ff0000", 0), ("#00ff00", 1), ("#0000ff", 2), ("#ffff00", 3), ("#ff00ff", 4), ("#00ffff", 5), ("#404040", 6)] {
            assert_eq!(steps(0x2ea8, 0x2125, json!({ "effect": "static", "colors": [c] }), 100.0)[0], Write(packet(65, &[(0, &[4, 0xae, 1, 0, 0, 2, 0, 4, n])])));
        }
        assert_eq!(s(json!({ "effect": "static", "colors": ["#000000"] }), 100.0)[0].0, [4, 0xae, 1, 0, 0, 2]);
        assert_eq!(s(json!({ "effect": "wave-color", "colors": ["#ffff00"], "speed": 3 }), 50.0)[0].0, [4, 0xae, 1, 0, 0, 8, 4, 2, 4]);
        let k = two_keys(0x2ea8, 0x2125, 100.0);
        assert_eq!((k.len(), &k[0].0[..18]), (9, &[4, 0xae, 1, 0, 0, 0x1c, 2, 4, 0xff, 0x80, 1, 2, 3, 0x82, 0, 0, 0, 0x83][..]));
        assert_eq!((k[8].0.len(), k[8].0[37], k[8].0[41]), (42, 0xfc, 0xff));

        let s = |v, level| sent(&steps(0x3938, 0x1178, v, level));
        let v = s(json!({ "effect": "radar-color", "colors": ["#010203"], "speed": 3, "direction": 2 }), 100.0);
        assert_eq!([v[0].clone(), v[2].clone()], [(vec![9, 0x21], 64), (vec![9, 0x22], 64)]);
        let sum = 0x4a9e_u16 + 0x14 + 1 + 5 + 1 + 2 + 3 + 1 + 1 + 3;
        assert_eq!((v[1].1, &v[1].0[..7], &v[1].0[52..59], &v[1].0[115..]), (117, &[0x14, 1, 0, 0, 0, 0, 5][..], &[1, 2, 3, 0, 1, 1, 3][..], &sum.to_le_bytes()[..]));
        assert_eq!(s(json!({ "effect": "spectrum", "speed": 1 }), 0.0)[1].0[7..14], [0, 0, 0, 1, 0, 3, 0]);
        let k = two_keys(0x3938, 0x1229, 100.0);
        // Esc is light 90 and Q, 61.
        assert_eq!((k.len(), k[4].1, k[4].0[0]), (6, 361, 0x20));
        assert_eq!([1, 121, 241].map(|at| (k[4].0[at + 90], k[4].0[at + 61])), [(1, 4), (2, 5), (3, 6)]);
        // The per-key mode is chosen before sending its colors.
        assert_eq!((k[1].1, &k[1].0[..7], k[1].0[92], &k[1].0[115..]), (117, &[0x14, 1, 0, 0, 0, 0, 9][..], 1, &[0xbd, 0x4a][..]));
    }

    #[test]
    fn keyrox_bytes() {
        let s = |v, level| sent(&steps(0x1a2c, 0x1511, v, level));
        assert_eq!(s(json!({ "effect": "static", "colors": ["#010203"] }), 100.0), [(vec![0, 0, 0, 0, 0, 1, 0, 4, 0, 1], 521), (vec![0, 0, 0, 0, 0, 9, 0, 5, 1, 0x7f, 0xff, 0, 1, 2, 3], 521)]);
        let data = |v| s(v, 0.0)[1].0[8..].to_vec();
        assert_eq!(data(json!({ "effect": "wave-vertical", "speed": 3, "direction": 2 })), [0, 0, 0xff, 0x34, 0xff]);
        assert_eq!(data(json!({ "effect": "winnower", "speed": 1, "direction": 2 })), [5, 0, 0xff, 0xb0, 0xff]);
        assert_eq!(data(json!({ "effect": "breathing", "speed": 3 })), [2, 0, 0xff, 0x84, 0xff]);
        assert_eq!(data(json!({ "effect": "breathing-color", "speed": 3, "colors": ["#010203"] })), [2, 0, 0xff, 4, 1, 2, 3]);
        let k = two_keys(0x1a2c, 0x2511, 100.0);
        // Esc is position 0 and Q, 38.
        assert_eq!((k[0].0[9], &k[1].0[..13], &k[1].0[9 + 38 * 4..9 + 39 * 4]), (0x0c, &[0, 0, 0, 0, 0, 0xb0, 1, 7, 0, 1, 2, 3, 0xff][..], &[4, 5, 6, 0xff][..]));
    }

    #[test]
    fn winbond_bytes() {
        let s = |pid, v, level| sent(&steps(0x0416, pid, v, level));
        assert_eq!(s(0xb23c, json!({ "effect": "static", "colors": ["#010203"] }), 100.0), [(vec![1, 7, 0, 0, 0, 0x0e, 0, 4, 0, 1, 2, 3], 64)]);
        assert_eq!(s(0xb23c, json!({ "effect": "snake", "speed": 3, "direction": 2 }), 50.0)[0].0, [1, 7, 0, 0, 0, 0x0e, 5, 2, 4, 255, 0, 0, 0, 0, 0, 7, 1]);
        assert_eq!(s(0xb23c, json!({ "effect": "wave-vertical", "speed": 1, "colors": ["#010203", "#040506"] }), 100.0)[0].0, [1, 7, 0, 0, 0, 0x0e, 2, 4, 0, 1, 2, 3, 4, 5, 6, 2]);
        assert_eq!(s(0xc345, json!({ "effect": "radar", "speed": 3 }), 100.0)[0].0, [1, 7, 0, 0, 0, 0, 4, 4, 4, 0, 0, 0, 0, 0, 0, 7, 1]);
        for (pid, order, max) in [(0xb23c, 9, 0xc1_u16), (0xc345, 0x0f, 0xff)] {
            let k = s(pid, json!({ "effect": "keys", "keys": { "110": "#ff8000", "17": "#040506" } }), 100.0);
            assert_eq!((k.len(), k[0].0[6], k[1].0[..8].to_vec()), (9, 0x0a, vec![1, order, 0, 0, 0, 0x36, max as u8, (0x80 * max / 255) as u8]));
            // Q is the ninth light of the third report.
            assert_eq!((&k[3].0[..6], k[3].0[33]), (&[1, order, 0, 0, 2, 0x36][..], (4 * max / 255) as u8));
            assert_eq!(k[8].0, [1, order, 0, 0, 7, 0x12]);
        }
    }

    #[test]
    fn mountain_bytes() {
        let s = |v, level| sent(&steps(0x3282, 1, v, level));
        assert_eq!(s(json!({ "effect": "static", "colors": ["#010203"] }), 50.0), [(vec![0, 0x14, 0, 0, 0, 1], 65), (vec![0, 0x14, 0x2c, 0, 0, 0xff, 50, 0, 0xff, 0xff, 1, 2, 3], 65)]);
        let w = |v| s(v, 100.0)[1].0[3..].to_vec();
        assert_eq!(w(json!({ "effect": "off" })), [0x0c, 0, 0xff, 100, 0xff, 0xff, 0xff]);
        assert_eq!(w(json!({ "effect": "wave", "speed": 3, "direction": 2 })), [4, 0, 6, 100, 2, 4, 2, 0, 0xff, 0, 0, 0, 0xff]);
        assert_eq!(w(json!({ "effect": "wave-vertical", "speed": 1, "colors": ["#010203"] })), [4, 0, 10, 100, 0, 6, 0, 1, 100, 1, 2, 3, 0xff]);
        assert_eq!(w(json!({ "effect": "wave", "colors": ["#010203", "#040506"] })), [4, 0, 8, 100, 0, 0, 2, 4, 0x19, 1, 2, 3, 0x32, 4, 5, 6, 0x4b, 1, 2, 3, 0x64, 4, 5, 6]);
        assert_eq!(w(json!({ "effect": "tornado", "direction": 2 })), [7, 0, 8, 100, 2, 0x0a, 2, 0, 0xff, 0, 0, 0, 0xff]);
        assert_eq!(w(json!({ "effect": "breathing", "speed": 1, "colors": ["#010203", "#040506"] })), [1, 0, 5, 100, 0x10, 0xff, 0xff, 1, 2, 3, 4, 5, 6]);
        assert_eq!(w(json!({ "effect": "breathing", "speed": 3 })), [1, 0, 0, 100, 2, 0xff, 0xff]);
        assert_eq!(w(json!({ "effect": "matrix", "speed": 1, "colors": ["#010203"] })), [9, 0, 20, 100, 0, 0xff, 0xff, 1, 2, 3]);
        let k = two_keys(0x3282, 1, 100.0);
        assert_eq!((k.len(), k[0].0[6], &k[1].0[..8], k[1].0[64]), (12, 6, &[0, 0x14, 0x2c, 0x0a, 0, 0xff, 100, 0xff][..], 0xff));
        // Esc is light 0 and Q, 11.
        assert_eq!((&k[2].0[..11], &k[2].0[8 + 33..8 + 36]), (&[0, 0x14, 0x2c, 0, 1, 0, 100, 0, 1, 2, 3][..], &[4, 5, 6][..]));
        assert_eq!((&k[8].0[..], &k[11].0[..]), (&[0, 0x14, 0x2c, 0, 1, 6, 100][..], &[0, 0x14, 0xa0, 2][..]));
    }

    #[test]
    fn brightness_with_effect() {
        let f = Fake::default();
        let mut k = Lights::new(model(0x0db0, 0x0b30), f.clone(), 0);
        assert!(matches!(k.write("brightness", &json!(50)), Err(Error::Invalid(_))));
        k.write("effect", &json!({ "effect": "ripple", "speed": 1 })).unwrap();
        k.write("brightness", &json!(0)).unwrap();
        assert!(matches!(k.write("effect", &json!({ "effect": "x" })), Err(Error::Invalid(_))));
        assert!(matches!(k.write("brightness", &json!(101)), Err(Error::Invalid(_))));
        assert_eq!(f.0.borrow().sent, [[7, 0xff, 0x50, 0, 0, 1, 3, 0], [7, 0xff, 0x50, 0, 0, 1, 1, 0]]);
        assert!(k.read().unwrap().iter().all(|s| s.value.is_null()));
        assert!(k.write("x", &json!(1)).is_err());
    }

    #[test]
    fn waits_for_keyboard() {
        let f = Fake::default();
        f.0.borrow_mut().replies = [vec![4, 0, 0], vec![4], vec![4, 1, 0]].into();
        assert_eq!(ready(&f, 3), Ok(()));
        assert!(matches!(ready(&f, 3), Err(Error::Rejected(_))));
    }
}
