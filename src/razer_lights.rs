// SPDX-FileCopyrightText: 2015 Terri Cain and OpenRazer contributors
// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! The other Razer keyboards: lighting, game mode, polling rate and battery. Protocol per OpenRazer (GPL-2.0-or-later);
//! interfaces per OpenRGB (GPL-2.0-or-later).

use crate::{
    device::*,
    keyboards::Port,
    razer,
    razer_boards::MODELS,
    razer_keys,
};
use hidapi::{DeviceInfo, HidApi};
use serde_json::{Value, json};

/// Like OpenRazer, it writes to the keyboard memory.
const STORE: u8 = 1;
const LED: u8 = 5;
const GAME: u8 = 8;
/// `bright_led` of laptops: their brightness has its own command.
pub const LAPTOP: u8 = 0xff;
/// Highest rate of those that allow changing it.
const RATES: &[(u16, u16)] = &[(0x026b, 8000), (0x026c, 8000), (0x0287, 8000), (0x028d, 8000), (0x02a5, 8000), (0x02b3, 8000), (0x02c2, 1000), (0x02c4, 1000), (0x02c9, 1000), (0x02cc, 1000), (0x02d2, 1000), (0x02d4, 1000), (0x02d5, 1000), (0x02d7, 1000)];
/// They light the colors per key but, according to OpenRazer, do not answer those commands.
const MUTE: [u16; 4] = [0x0287, 0x028d, 0x02a5, 0x02cd];
/// The Pro Type Ultra only breathes with one color, and OpenRazer knows no game mode for it.
const WHITE: [u16; 2] = [0x0277, 0x027b];
/// Only what is stored in the profile in use is seen.
const TARTARUS_V2_PRO: u16 = 0x02eb;
const HUNTSMAN_V3_HE: u16 = 0x02ea;
const BY_PROFILE: [u16; 2] = [TARTARUS_V2_PRO, HUNTSMAN_V3_HE];
/// Of a single color: BlackWidow Ultimate 2016, X Ultimate, Lite and Essential, and Ornata.
const MONO: [u16; 5] = [0x0214, 0x0217, 0x0235, ESSENTIAL, 0x021f];
const ESSENTIAL: u16 = 0x0237;
const BLADE_15_2022: u16 = 0x027a;
const ANANSI: u16 = 0x010f;
const NOSTROMO: u16 = 0x0111;
const ORBWEAVER: u16 = 0x0113;
const TARTARUS: u16 = 0x0201;
/// Keypads with three indicator lights, usually for the profile.
const KEYPADS: [u16; 6] = [NOSTROMO, ORBWEAVER, TARTARUS, 0x0207, 0x0208, 0x022b];
const INDICATORS: [(&str, &str, u8); 3] = [("led_red", "Red indicator light", 0x0c), ("led_green", "Green indicator light", 0x0d), ("led_blue", "Blue indicator light", 0x0e)];
/// `port` of those whose interface OpenRazer does not number: it uses the only one with a mouse.
pub const ANY: i32 = -1;
/// Ornata V3: their wave goes the other way.
const FLIPPED: [u16; 2] = [0x028f, 0x02a1];
/// Tartarus Pro and V2: they breathe with another transaction.
const TARTARUS_V2: [u16; 2] = [0x0244, 0x022b];
/// BlackWidow V3, V3 Tenkeyless and V3 Pro by cable: they take the color of each key with another transaction.
const ROWS: [u16; 3] = [0x024e, 0x0a24, 0x025a];
/// Huntsman V2 and V2 Tenkeyless.
const OPTICAL: [u16; 2] = [0x026b, 0x026c];

pub struct Model {
    pub pid: u16,
    pub name: &'static str,
    /// Interface, usage page and usage. The interface may be `ANY`.
    pub port: (i32, u16, u16),
    /// Uses the 0F commands; otherwise the 03 ones.
    pub extended: bool,
    /// Transaction for brightness, effects and static color.
    pub tids: [u8; 3],
    pub bright_led: u8,
    pub spectrum: bool,
    pub wave: bool,
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let (iface, port) = (d.interface_number(), (d.usage_page(), d.usage()));
    let ours = d.vendor_id() == 0x1532 && MODELS.iter().any(|m| m.pid == d.product_id() && (m.port.1, m.port.2) == port && [ANY, iface].contains(&m.port.0));
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = MODELS.iter().find(|m| m.pid == d.product_id()).ok_or(Error::Offline)?;
    let hid = crate::device::open(api, d).map_err(|e| Error::Io(e.to_string()))?;
    Ok(vec![Box::new(Lights { hid, model })])
}

#[cfg(test)]
pub fn pids() -> impl Iterator<Item = (u16, &'static str)> {
    MODELS.iter().map(|m| (m.pid, m.name))
}

#[cfg(test)]
pub fn count() -> usize {
    MODELS.len()
}

#[cfg(test)]
pub fn fake(i: usize, hid: impl Port + 'static) -> Box<dyn Driver> {
    let model = &MODELS[i];
    Box::new(Lights { hid, model })
}

struct Lights<P: Port> {
    hid: P,
    model: &'static Model,
}

type Command = (u8, u8, u8, Vec<u8>);

fn effects(m: &Model) -> Vec<EffectOpt> {
    let e = |value, label, colors| EffectOpt { value, label, colors, ..Default::default() };
    match m.pid {
        ANANSI => return vec![e("off", "Off", 0), e("static", "Static", 1), e("spectrum", "Spectrum", 0)],
        NOSTROMO => return vec![],
        ORBWEAVER => return vec![e("off", "Off", 0), e("static", "Static", 0), e("breathing", "Breathing", 0)],
        TARTARUS => return vec![e("static", "Static", 1), e("breathing", "Breathing", 0)],
        _ if classic(m) => return vec![e("static", "Static", 0), e("breathing", "Breathing", 0)],
        _ => {}
    }
    let one = WHITE.contains(&m.pid) || MONO.contains(&m.pid);
    let mut out = vec![e("off", "Off", 0), e("static", "Static", 1)];
    if m.spectrum {
        out.push(e("spectrum", "Spectrum", 0));
    }
    if m.wave {
        out.push(EffectOpt { direction: true, ..e("wave", "Wave", 0) });
    }
    if matches!(m.pid, 0x0287 | 0x028d | 0x0293 | 0x02a5 | 0x02b3 | 0x02b4) {
        out.push(EffectOpt { direction: true, ..e("wheel", "Wheel", 0) });
    }
    if m.pid != 0x0256 {
        out.push(e("breathing", "Breathing", if one { 1 } else { 2 }));
    }
    if m.wave && !matches!(m.pid, 0x0204 | 0x0207) || m.pid == BLADE_15_2022 {
        out.push(EffectOpt { speed: true, ..e("reactive", "Reactive", 1) });
    }
    if matches!(m.pid, 0x0214 | 0x0217 | 0x0221) || m.extended && m.wave && !matches!(m.pid, 0x0266 | 0x0282 | 0x028f | 0x02a1 | 0x02a3) {
        out.push(EffectOpt { speed: true, ..e("starlight", "Starlight", if one { 1 } else { 2 }) });
    }
    if razer_keys::matrix(m.pid).is_some() {
        out.push(EffectOpt { keys: true, ..e("custom", "Per key", 0) });
    }
    out
}

/// Boards OpenRazer lights as a single LED, through commands older than those of the matrix.
fn classic(m: &Model) -> bool {
    m.pid < 0x0203
}

fn single(m: &Model, v: &Value) -> Result<Vec<Command>> {
    let Some(e) = effects(m).into_iter().find(|e| v["effect"] == e.value) else { return invalid("unknown effect") };
    let colors = v["colors"].as_array().map_or(&[][..], |a| a);
    if colors.len() != e.colors as usize {
        return invalid("wrong number of colors");
    }
    let rgb = colors.iter().map(color).collect::<Result<Vec<_>>>()?.concat();
    let (state, effect) = (|on| (0xff, 3, 0, vec![STORE, m.bright_led, on]), |code| (0xff, 3, 2, vec![STORE, m.bright_led, code]));
    Ok(match (m.pid, e.value) {
        (ORBWEAVER, "off") => vec![(0xff, 3, 0x0a, vec![0])],
        (TARTARUS, "static") => vec![(0xff, 3, 0x0a, [&[6][..], &rgb].concat())],
        (_, "off") => vec![state(0)],
        (ANANSI, "static") => vec![state(1), effect(0), (0xff, 3, 1, [&[STORE, m.bright_led][..], &rgb].concat())],
        (_, "spectrum") => vec![state(1), effect(4)],
        (_, "breathing") => vec![effect(2)],
        _ => vec![effect(0)],
    })
}

/// Transaction, class, command and data.
fn encode(m: &Model, v: &Value) -> Result<Command> {
    let Some(e) = effects(m).into_iter().find(|e| v["effect"] == e.value) else { return invalid("unknown effect") };
    let colors = match &v["colors"] {
        Value::Null => vec![],
        Value::Array(a) if a.len() <= e.colors as usize => a.iter().map(color).collect::<Result<Vec<_>>>()?,
        _ => return invalid("too many colors for this effect"),
    };
    if e.colors == 1 && colors.is_empty() {
        return invalid("this effect needs a color");
    }
    let dir = if e.direction { number(v.get("direction").unwrap_or(&json!(1)), 1.0, 2.0)? as u8 } else { 0 };
    let dir = if e.value == "wave" && FLIPPED.contains(&m.pid) { 3 - dir } else { dir };
    let speed = if e.speed { number(v.get("speed").unwrap_or(&json!(2)), 1.0, 3.0)? as u8 } else { 0 };
    let n = colors.len() as u8;
    // With no color it picks them at random.
    let random = if n == 0 { 3 } else { n };
    // Some take a few effects with other commands or another transaction.
    let (extended, tid) = match (m.pid, e.value) {
        (ESSENTIAL, "spectrum" | "reactive" | "starlight") | (BLADE_15_2022, "off") => (false, 0xff),
        (BLADE_15_2022, "breathing") => (true, 0x3f),
        (pid, "breathing") if TARTARUS_V2.contains(&pid) => (m.extended, 0x3f),
        _ => (m.extended, m.tids[if matches!(e.value, "static" | "reactive") { 2 } else { 1 }]),
    };
    let head = match (e.value, extended) {
        ("off", true) => vec![STORE, LED, 0, 0, 0, 0],
        ("static", true) => vec![STORE, LED, 1, 0, 0, 1],
        ("breathing", true) => vec![STORE, LED, 2, n, 0, n],
        ("spectrum", true) => vec![STORE, LED, 3, 0, 0, 0],
        ("wave", true) => vec![STORE, LED, 4, dir, 0x28, 0],
        ("reactive", true) => vec![STORE, LED, 5, 0, speed, 1],
        ("starlight", true) => vec![STORE, LED, 7, 0, speed, n],
        ("wheel", true) => vec![STORE, LED, 10, dir, 0x28, 0],
        ("off", false) => vec![0],
        ("wave", false) => vec![1, dir],
        ("reactive", false) => vec![2, speed],
        ("breathing", false) => vec![3, random],
        ("spectrum", false) => vec![4],
        ("static", false) => vec![6],
        ("starlight", false) => vec![0x19, random, speed],
        _ => return invalid("unknown effect"),
    };
    let (class, id) = if extended { (0x0f, 2) } else { (3, 0x0a) };
    Ok((tid, class, id, [head, colors.concat()].concat()))
}

/// One command per row and the one that shows them. Keys without a color are turned off.
fn paint(m: &Model, v: &Value) -> Result<Vec<Command>> {
    let (Some(rows), Some(colors)) = (razer_keys::matrix(m.pid), v["keys"].as_object()) else { return invalid("expected one color per key") };
    let known = razer_keys::keys(rows);
    let mut rgb = [[0; 3]; 256];
    for (id, c) in colors {
        let Some(k) = known.iter().find(|k| k.id.to_string() == *id) else { return invalid("unknown key") };
        rgb[k.id as usize] = color(c)?;
    }
    let mut out: Vec<Command> = Vec::new();
    let tid = if ROWS.contains(&m.pid) { 0x1f } else { m.tids[1] };
    for (n, row) in (0..).zip(rows) {
        let (id, mut args) = if m.extended { (3, vec![0, 0]) } else { (0x0b, vec![0xff]) };
        args.extend([n, 0, row.len() as u8 - 1]);
        args.extend(row.iter().flat_map(|k| rgb[*k as usize]));
        out.push((tid, if m.extended { 0x0f } else { 3 }, id, args));
    }
    out.push(if m.extended { (m.tids[1], 0x0f, 2, [&[0, 0, 8][..], &[0; 9]].concat()) } else { (m.tids[1], 3, 0x0a, vec![5, 0]) });
    Ok(out)
}

/// Declared size, for the commands that do not declare the one of their data.
fn size(class: u8, id: u8, args: &[u8]) -> u8 {
    match (class, id, args.first()) {
        (3, 0x0a, Some(3)) => 8,
        // OpenRazer declares 1 and sends the rest: here, what it carries.
        _ => args.len() as u8,
    }
}

fn brightness(m: &Model, set: Option<u8>) -> Command {
    let read = if set.is_some() { 0 } else { 0x80 };
    let mut out = match (m.bright_led, m.extended) {
        (LAPTOP, _) => (m.tids[0], 0x0e, 4 | read, vec![1]),
        (led, _) if m.pid == HUNTSMAN_V3_HE && set.is_none() => (0xff, 3, 0x83, vec![STORE, led]),
        (led, true) => (m.tids[0], 0x0f, 4 | read, vec![STORE, led]),
        (led, false) => (m.tids[0], 3, 3 | read, vec![STORE, led]),
    };
    out.3.push(set.unwrap_or_default());
    out
}

fn game(m: &Model, set: Option<bool>) -> Option<Command> {
    if m.bright_led == LAPTOP || matches!(m.pid, NOSTROMO | ORBWEAVER | TARTARUS | 0x0207 | 0x0208 | 0x0244 | TARTARUS_V2_PRO) || WHITE.contains(&m.pid) {
        return None;
    }
    let (tid, store) = if OPTICAL.contains(&m.pid) { (0x1f, 0) } else { (0xff, STORE) };
    Some((tid, 3, if set.is_some() { 0 } else { 0x80 }, vec![store, GAME, (set == Some(true)) as u8]))
}

fn indicators(m: &Model) -> &'static [(&'static str, &'static str, u8)] {
    if KEYPADS.contains(&m.pid) { &INDICATORS } else { &[] }
}

/// What can be changed on a model.
#[cfg(test)]
pub fn offers(m: &Model) -> Vec<&'static str> {
    let extra = [(razer_keys::matrix(m.pid).is_some(), "keys"), (game(m, None).is_some(), "game"), (RATES.iter().any(|r| r.0 == m.pid), "rate"), (OPTICAL.contains(&m.pid), "switches"), (battery_tid(m).is_some(), "low_battery battery"), (KEYPADS.contains(&m.pid), "led_red")];
    std::iter::once("light").chain(extra.into_iter().filter(|e| e.0).flat_map(|e| e.1.split(' '))).collect()
}

fn battery_tid(m: &Model) -> Option<u8> {
    match m.pid {
        0x025c | 0x0271 | 0x0290 | 0x0296 | 0x027b | 0x02ba | 0x02c2 | 0x02c9 | 0x02d2 | 0x02d5 => Some(0x9f),
        0x0258 | 0x0292 | 0x0277 | 0x0298 | 0x02b9 | 0x02c4 | 0x02cc | 0x02cd | 0x02d4 | 0x02d7 => Some(0x1f),
        0x025a => Some(0x3f),
        _ => None,
    }
}

impl<P: Port> Lights<P> {
    fn ask(&self, (tid, class, id, mut args): Command) -> Result<Vec<u8>> {
        if BY_PROFILE.contains(&self.model.pid) && class == 0x0f && args[0] == STORE {
            args[0] = razer::request(&self.hid, tid, 5, 0x84, 1, &[])?[0];
        }
        Ok(razer::request(&self.hid, tid, class, id, size(class, id, &args), &args)?)
    }
}

impl<P: Port> Driver for Lights<P> {
    fn id(&self) -> String {
        format!("1532-{:04x}", self.model.pid)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let m = self.model;
        let b = self.ask(brightness(m, None))?[if m.bright_led == LAPTOP { 1 } else { 2 }];
        let s = |id, group, label: &str, kind, value, help| Setting { id, group, label: label.into(), kind, value, help };
        let options = effects(m);
        let mut out = vec![s("brightness", "Lighting", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, json!((b as f64 / 2.55).round()), "")];
        if !options.is_empty() {
            out.push(s("effect", "Lighting", "Effect", Kind::Effect { options, keys: razer_keys::matrix(m.pid).map_or_else(Vec::new, razer_keys::keys) }, Value::Null, "The keyboard does not allow reading its current effect."));
        }
        for (id, label, led) in indicators(m) {
            if let Ok(r) = self.ask((0xff, 3, 0x80, vec![STORE, *led, 0])) {
                out.push(s(id, "Lighting", label, Kind::Toggle, json!(r[2] != 0), ""));
            }
        }
        if let Some(r) = game(m, None).and_then(|c| self.ask(c).ok()) {
            out.push(s("game", "Performance", "Game mode", Kind::Toggle, json!(r[2] != 0), ""));
        }
        if let Some((_, max)) = RATES.iter().find(|r| r.0 == m.pid)
            && let Ok(r) = self.ask((m.tids[0], 0, 0xc0, vec![0]))
        {
            let options = [125, 250, 500, 1000, 2000, 4000, 8000].into_iter().filter(|hz| hz <= max).map(|hz| Opt { value: json!(hz), label: format!("{hz} Hz") }).collect();
            let hz = if r[1].is_power_of_two() && r[1] <= 0x40 { json!(8000 / r[1] as u16) } else { Value::Null };
            out.push(s("rate", "Performance", "Polling rate", Kind::Choice { options }, hz, ""));
        }
        if OPTICAL.contains(&m.pid)
            && let Ok(r) = self.ask((0x1f, 2, 0x82, vec![0; 4]))
        {
            let options = [("typing", "Typing"), ("gaming", "Gaming")].map(|(v, l)| Opt { value: json!(v), label: l.into() }).into();
            out.push(s("switches", "Performance", "Switch optimization", Kind::Choice { options }, json!(if r[1] == 0x14 { "typing" } else { "gaming" }), "Gaming responds sooner; typing avoids accidental repeats."));
        }
        if let Some(tid) = battery_tid(m) {
            if let (Ok(r), Ok(c)) = (self.ask((tid, 7, 0x80, vec![0; 2])), self.ask((tid, 7, 0x84, vec![0; 2]))) {
                let percent = r[1] as u16 * 100 / 255;
                out.push(s("battery", "Information", "Battery", Kind::Info, json!(if c[1] == 1 { format!("{percent} %, charging") } else { format!("{percent} %") }), ""));
            }
            if let Ok(r) = self.ask((0xff, 7, 0x81, vec![0])) {
                out.push(s("low_battery", "Power", "Low battery warning at", Kind::Range { min: 5.0, max: 25.0, step: 1.0, unit: "%" }, json!((r[0] as f64 / 2.55).round()), ""));
            }
        }
        Ok(out)
    }

    fn read_battery(&mut self, last: &[Setting]) -> Result<Option<Vec<Setting>>> {
        let m = self.model;
        let Some(tid) = battery_tid(m) else { return Ok(None) };
        self.ask(brightness(m, None))?;
        let (Ok(r), Ok(c)) = (self.ask((tid, 7, 0x80, vec![0; 2])), self.ask((tid, 7, 0x84, vec![0; 2]))) else { return Ok(None) };
        Ok(recharged(last, [("battery", json!(format!("{} %{}", r[1] as u16 * 100 / 255, if c[1] == 1 { ", charging" } else { "" })))]))
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let m = self.model;
        let on = || v.as_bool().ok_or(Error::Invalid("expected true or false".into()));
        let commands = match id {
            "brightness" => vec![brightness(m, Some((number(v, 0.0, 100.0)? * 2.55).round() as u8))],
            "effect" if v["effect"] == "custom" => {
                let commands = paint(m, v)?;
                if MUTE.contains(&m.pid) {
                    for (tid, class, id, args) in commands {
                        let report = razer::encode(tid, class, id, args.len() as u8, &args)?;
                        self.hid.feature(&[&[0][..], &report].concat())?;
                        self.hid.pause(2);
                    }
                    // It does answer this one: the keyboard is still there and has taken them.
                    vec![brightness(m, None)]
                } else {
                    commands
                }
            }
            "effect" if classic(m) => single(m, v)?,
            "effect" => vec![encode(m, v)?],
            "game" => game(m, Some(on()?)).into_iter().collect(),
            "rate" => match RATES.iter().find(|r| r.0 == m.pid) {
                Some((_, max)) => vec![(m.tids[0], 0, 0x40, vec![0, rate(v, *max)?])],
                None => return invalid("unknown setting"),
            },
            "switches" if OPTICAL.contains(&m.pid) => {
                let delay = match v.as_str() {
                    Some("typing") => [0, 0x14, 0, 0x28],
                    Some("gaming") => [0; 4],
                    _ => return invalid("unknown option"),
                };
                vec![(0x1f, 2, 2, delay.into()), (0x1f, 2, 0x15, [&[1][..], &delay].concat())]
            }
            "low_battery" if battery_tid(m).is_some() => vec![(0xff, 7, 1, vec![(number(v, 5.0, 25.0)? * 2.55).round() as u8])],
            _ => match indicators(m).iter().find(|i| i.0 == id) {
                Some((.., led)) => vec![(0xff, 3, 0, vec![STORE, *led, on()? as u8])],
                None => return invalid("unknown setting"),
            },
        };
        if commands.is_empty() {
            return invalid("unknown setting");
        }
        commands.into_iter().try_for_each(|c| self.ask(c).map(|_| ()))
    }
}

fn rate(v: &Value, max: u16) -> Result<u8> {
    match v.as_u64() {
        Some(hz @ (125 | 250 | 500 | 1000 | 2000 | 4000 | 8000)) if hz <= max as u64 => Ok((8000 / hz) as u8),
        _ => invalid("unknown polling rate"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table() {
        for (i, m) in MODELS.iter().enumerate() {
            assert!(MODELS[..i].iter().all(|o| o.pid != m.pid), "{} is duplicated", m.name);
            assert!(!m.name.is_empty() && m.tids.iter().all(|t| *t != 0));
        }
    }

    #[test]
    fn bytes() {
        let by = |extended| MODELS.iter().find(|m| m.extended == extended && m.wave && m.spectrum && m.tids[1] == m.tids[2]).unwrap();
        let (a, b) = (by(true), by(false));
        let fixed = json!({"effect": "static", "colors": ["#010203"]});
        assert_eq!(encode(a, &fixed), Ok((a.tids[2], 0x0f, 2, vec![1, 5, 1, 0, 0, 1, 1, 2, 3])));
        assert_eq!(encode(b, &fixed), Ok((b.tids[2], 3, 0x0a, vec![6, 1, 2, 3])));
        assert_eq!(encode(a, &json!({"effect": "wave", "direction": 2})), Ok((a.tids[1], 0x0f, 2, vec![1, 5, 4, 2, 0x28, 0])));
        for v in [json!(null), json!({"effect": "static"}), json!({"effect": "off", "colors": ["#010203"]}), json!({"effect": "wave", "direction": 0}), json!({"effect": "x"})] {
            assert!(encode(a, &v).is_err() && encode(b, &v).is_err(), "{v}");
        }
    }

    #[test]
    fn effects_with_colors() {
        let by = |pid| MODELS.iter().find(|m| m.pid == pid).unwrap();
        let args = |pid, v: Value| encode(by(pid), &v).map(|c| (c.0, c.3));
        assert_eq!(args(0x0227, json!({"effect": "reactive", "speed": 1, "colors": ["#ffff00"]})), Ok((0x3f, vec![1, 5, 5, 0, 1, 1, 0xff, 0xff, 0])));
        assert_eq!(args(0x0227, json!({"effect": "starlight", "speed": 3, "colors": ["#ff0000", "#00ff00"]})), Ok((0x3f, vec![1, 5, 7, 0, 3, 2, 0xff, 0, 0, 0, 0xff, 0])));
        assert_eq!(args(0x0227, json!({"effect": "breathing"})), Ok((0x3f, vec![1, 5, 2, 0, 0, 0])));
        assert_eq!(args(0x028d, json!({"effect": "wheel", "direction": 2})), Ok((0x1f, vec![1, 5, 10, 2, 0x28, 0])));
        assert_eq!(args(0x027b, json!({"effect": "breathing", "colors": ["#ffffff"]})), Ok((0x9f, vec![1, 5, 2, 1, 0, 1, 0xff, 0xff, 0xff])));
        assert!(args(0x027b, json!({"effect": "breathing"})).is_err());
        assert_eq!(args(0x0203, json!({"effect": "breathing", "colors": ["#010203"]})), Ok((0xff, vec![3, 1, 1, 2, 3])));
        assert_eq!(args(0x0221, json!({"effect": "starlight"})), Ok((0x3f, vec![0x19, 3, 2])));
        for (pid, v) in [(0x0227, "wheel"), (0x02a1, "starlight"), (0x0204, "reactive"), (0x0256, "breathing"), (0x0252, "wave")] {
            assert!(args(pid, json!({"effect": v, "colors": []})).is_err(), "{pid:04x} {v}");
        }
        for m in MODELS {
            for e in effects(m).into_iter().filter(|e| !e.keys) {
                let v = json!({"effect": e.value, "colors": vec!["#010203"; e.colors as usize]});
                assert!(if classic(m) { single(m, &v).is_ok() } else { encode(m, &v).is_ok() }, "{} {}", m.name, e.value);
            }
        }
    }

    #[test]
    fn single_led_boards() {
        let by = |pid| MODELS.iter().find(|m| m.pid == pid).unwrap();
        let args = |pid, e, colors: &[&str]| single(by(pid), &json!({"effect": e, "colors": colors}));
        assert_eq!(args(0x010d, "static", &[]), Ok(vec![(0xff, 3, 2, vec![1, 4, 0])]));
        assert_eq!(args(0x0202, "breathing", &[]), Ok(vec![(0xff, 3, 2, vec![1, 5, 2])]));
        assert_eq!(args(0x0113, "off", &[]), Ok(vec![(0xff, 3, 0x0a, vec![0])]));
        assert_eq!(args(0x0201, "static", &["#010203"]), Ok(vec![(0xff, 3, 0x0a, vec![6, 1, 2, 3])]));
        assert_eq!(args(0x010f, "static", &["#010203"]), Ok(vec![(0xff, 3, 0, vec![1, 5, 1]), (0xff, 3, 2, vec![1, 5, 0]), (0xff, 3, 1, vec![1, 5, 1, 2, 3])]));
        assert_eq!(args(0x010f, "spectrum", &[]), Ok(vec![(0xff, 3, 0, vec![1, 5, 1]), (0xff, 3, 2, vec![1, 5, 4])]));
        assert!(args(0x010f, "static", &[]).is_err() && args(0x010d, "static", &["#010203"]).is_err() && args(0x0111, "static", &[]).is_err());
        assert_eq!(brightness(by(0x010d), Some(9)), (0xff, 3, 3, vec![1, 4, 9]));
        assert_eq!((game(by(0x0113), None), game(by(0x0118), Some(true))), (None, Some((0xff, 3, 0, vec![1, 8, 1]))));
        assert!(indicators(by(0x0111)).len() == 3 && indicators(by(0x0244)).is_empty());
    }

    #[test]
    fn boards_with_mixed_commands() {
        let by = |pid| MODELS.iter().find(|m| m.pid == pid).unwrap();
        let args = |pid, v: Value| encode(by(pid), &v).unwrap();
        assert_eq!(args(0x0214, json!({"effect": "starlight", "speed": 1, "colors": ["#00ff00"]})), (0xff, 3, 0x0a, vec![0x19, 1, 1, 0, 0xff, 0]));
        assert_eq!(args(0x0237, json!({"effect": "spectrum"})), (0xff, 3, 0x0a, vec![4]));
        assert_eq!(args(0x0237, json!({"effect": "reactive", "speed": 3, "colors": ["#010203"]})), (0xff, 3, 0x0a, vec![2, 3, 1, 2, 3]));
        assert_eq!(args(0x0237, json!({"effect": "wave"})), (0x3f, 0x0f, 2, vec![1, 5, 4, 1, 0x28, 0]));
        assert_eq!(args(0x027a, json!({"effect": "off"})), (0xff, 3, 0x0a, vec![0]));
        assert_eq!(args(0x027a, json!({"effect": "breathing", "colors": ["#010203"]})), (0x3f, 0x0f, 2, vec![1, 5, 2, 1, 0, 1, 1, 2, 3]));
        assert_eq!(args(0x027a, json!({"effect": "spectrum"})), (0x1f, 0x0f, 2, vec![1, 5, 3, 0, 0, 0]));
        assert_eq!(brightness(by(0x027a), None), (0xff, 0x0e, 0x84, vec![1, 0]));
        assert_eq!([None, Some(9)].map(|b| brightness(by(0x02ea), b)), [(0xff, 3, 0x83, vec![1, 5, 0]), (0x1f, 0x0f, 4, vec![1, 5, 9])]);
        for pid in [0x0214, 0x0217, 0x021f, 0x0235, 0x0237] {
            assert!(encode(by(pid), &json!({"effect": "breathing"})).is_err(), "{pid:04x}");
        }
    }

    #[test]
    fn exceptions_of_openrazer() {
        let model = |pid| MODELS.iter().find(|m| m.pid == pid).unwrap();
        let wave = |pid, dir| encode(model(pid), &json!({"effect": "wave", "direction": dir})).unwrap().3[3];
        for pid in FLIPPED {
            assert_eq!([1, 2].map(|d| wave(pid, d)), [2, 1]);
        }
        assert_eq!([1, 2].map(|d| wave(0x02a3, d)), [1, 2]);
        for pid in TARTARUS_V2 {
            let tid = |e| encode(model(pid), &json!({"effect": e, "colors": ["#010203"]})).unwrap().0;
            assert_eq!((tid("breathing"), tid("static")), (0x3f, 0x1f));
        }
        for pid in ROWS {
            let rows = paint(model(pid), &json!({"keys": {}})).unwrap();
            assert_eq!((rows[0].0, rows[0].2, rows[rows.len() - 1].0), (0x1f, 3, 0x3f));
        }
    }

    #[test]
    fn color_per_key() {
        let by = |pid| MODELS.iter().find(|m| m.pid == pid).unwrap();
        let v = json!({"effect": "custom", "keys": {"17": "#010203", "105": "#040506"}});
        // Q is in row 2, column 2, and Num - in row 1, column 21.
        let c = paint(by(0x0227), &v).unwrap();
        assert_eq!((c.len(), &c[2].3[..5], &c[2].3[11..14], c[2].3.len()), (7, &[0, 0, 2, 0, 21][..], &[1, 2, 3][..], 71));
        assert_eq!((c[1].0, c[1].1, c[1].2, &c[1].3[68..]), (0x3f, 0x0f, 3, &[4, 5, 6][..]));
        assert_eq!(c[6], (0x3f, 0x0f, 2, vec![0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        let c = paint(by(0x0203), &v).unwrap();
        assert_eq!((c[2].0, c[2].1, c[2].2, &c[2].3[..4], &c[2].3[10..13], c[2].3.len()), (0xff, 3, 0x0b, &[0xff, 2, 0, 21][..], &[1, 2, 3][..], 70));
        assert_eq!(c[6], (0xff, 3, 0x0a, vec![5, 0]));
        // One column to the right because of the macro keys.
        assert_eq!(paint(by(0x0287), &v).unwrap()[2].3[14..17], [1, 2, 3]);
        for v in [json!({"keys": {"105": "#010203"}}), json!({"keys": {"x": "#010203"}}), json!({"keys": {"17": 1}}), json!({}), json!({"keys": []})] {
            assert!(paint(by(0x0257), &v).is_err(), "{v}");
        }
        assert!(paint(by(0x0294), &v).is_err());
        for m in MODELS {
            let Some(rows) = razer_keys::matrix(m.pid) else { continue };
            let keys = razer_keys::keys(rows);
            assert!(rows.concat().iter().all(|id| *id == 0 || keys.iter().any(|k| k.id == *id)), "{}", m.name);
            assert!(rows.iter().all(|r| r.len() == rows[0].len()), "{}", m.name);
            assert_eq!(paint(m, &v).is_ok(), keys.iter().any(|k| k.id == 105), "{}", m.name);
            assert!(encode(m, &json!({"effect": "custom"})).is_err());
        }
    }

    /// Answers everything but the colors per key.
    #[derive(Default)]
    struct Mute(std::cell::RefCell<Vec<Vec<u8>>>);

    impl Port for &Mute {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn feature(&self, d: &[u8]) -> Result<()> {
            self.0.borrow_mut().push(d.to_vec());
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let last = self.0.borrow().last().unwrap().clone();
            b.copy_from_slice(&last);
            b[1] = if last[8] == 0x84 { 2 } else { 0 };
            if last[7] == 5 {
                // The third profile, and the checksum that goes with it.
                b[9] = 3;
                b[89] ^= 3;
            }
            Ok(b.len())
        }
        fn pause(&self, _: u64) {}
    }

    #[test]
    fn some_do_not_answer_the_colors() {
        let v = json!({"effect": "custom", "keys": {"17": "#010203"}});
        for (pid, ok) in [(0x0287, true), (0x0227, false)] {
            let f = Mute::default();
            let model = MODELS.iter().find(|m| m.pid == pid).unwrap();
            assert_eq!(Lights { hid: &f, model }.write("effect", &v).is_ok(), ok);
            assert_eq!(f.0.borrow().len(), if ok { 8 } else { 1 });
        }
    }

    #[test]
    fn profile_of_the_tartarus() {
        let f = Mute::default();
        let model = MODELS.iter().find(|m| m.pid == TARTARUS_V2_PRO).unwrap();
        assert!(Lights { hid: &f, model }.write("effect", &json!({"effect": "spectrum"})).is_err());
        let sent: Vec<_> = f.0.borrow().iter().map(|r| r[6..12].to_vec()).collect();
        assert_eq!(sent, [[1, 5, 0x84, 0, 0, 0], [6, 0x0f, 2, 3, 5, 3]]);
    }

    #[test]
    fn modes() {
        let by = |pid| MODELS.iter().find(|m| m.pid == pid).unwrap();
        assert_eq!(brightness(by(0x0233), Some(9)), (0xff, 0x0e, 4, vec![1, 9]));
        assert_eq!(brightness(by(0x0233), None), (0xff, 0x0e, 0x84, vec![1, 0]));
        assert_eq!(brightness(by(0x0203), None), (0xff, 3, 0x83, vec![1, 5, 0]));
        assert_eq!(brightness(by(0x022b), Some(9)), (0x1f, 0x0f, 4, vec![1, 0, 9]));
        assert_eq!(game(by(0x026c), Some(true)), Some((0x1f, 3, 0, vec![0, 8, 1])));
        assert_eq!(game(by(0x0203), None), Some((0xff, 3, 0x80, vec![1, 8, 0])));
        assert_eq!(game(by(0x0233), None), None);
        assert_eq!((rate(&json!(8000), 8000), rate(&json!(125), 1000)), (Ok(1), Ok(0x40)));
        assert!(rate(&json!(8000), 1000).is_err() && rate(&json!(300), 8000).is_err() && rate(&json!(0), 8000).is_err());
        assert!(RATES.iter().all(|(p, _)| MODELS.iter().any(|m| m.pid == *p)));
    }

    #[test]
    fn what_is_offered_and_only_that() {
        for (i, m) in MODELS.iter().enumerate() {
            // One keeps its brightness with a command and says it with another.
            let skip: &[&str] = if m.pid == HUNTSMAN_V3_HE { &["brightness"] } else { &[] };
            crate::fuzz::contract(fake(i, crate::razer_mouse::tests::keeper()).as_mut(), skip);
        }
    }
}
