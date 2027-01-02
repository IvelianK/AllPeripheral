// SPDX-FileCopyrightText: 2012-2013 Daniel Pavel, 2014-2024 Solaar contributors
// SPDX-FileCopyrightText: 2026 Henry Seng
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Logitech HID++ 1.0: registers instead of features, and a device does not say which ones it has. Only what it does now is
//! changed, never the profiles in its flash memory.

use crate::device::*;
use crate::headsets::check;
use crate::hidpp::{self, GET, GET_LONG, SET, SET_LONG};
use crate::logitech::{Wire, old_battery};
use serde_json::{Value, json};
use std::rc::Rc;

mod register {
    /// Scrolling of a mouse, or light of a keyboard.
    pub const FLAGS: u8 = 0x01;
    pub const FN_SWAP: u8 = 0x09;
    pub const COLOR: u8 = 0x57;
    pub const DPI: u8 = 0x63;
    pub const RATE: u8 = 0x64;
}
const SMOOTH: u8 = 0x40;
const LIGHT_OFF: u8 = 0x30;
const HZ: [(u8, u16); 6] = [(8, 125), (5, 200), (4, 250), (3, 333), (2, 500), (1, 1000)];

#[derive(Clone, Copy)]
enum Dpi {
    Fixed,
    /// Each has its number.
    List(&'static [u16]),
    /// In one byte, with the step, which is also the lowest, and the highest.
    Steps(u16, u16),
    /// In two bytes each way. What `.0` of the sensor are in DPI, which is `.1`, and the highest.
    Fine(u32, u32, u16),
}
use Dpi::*;

#[derive(Clone, Copy, PartialEq)]
enum Id {
    Cable(u16),
    /// What the receiver calls it.
    Air(u16),
}
use Id::*;

/// `battery` is the register, and 0 if it has none.
#[derive(Clone, Copy)]
pub struct Model {
    id: Id,
    name: &'static str,
    keyboard: bool,
    battery: u8,
    dpi: Dpi,
    /// Other settings, by their id.
    more: &'static [&'static str],
}

const fn mouse(id: Id, name: &'static str, battery: u8, dpi: Dpi, more: &'static [&'static str]) -> Model {
    Model { id, name, keyboard: false, battery, dpi, more }
}
const fn keyboard(id: Id, name: &'static str, battery: u8, more: &'static [&'static str]) -> Model {
    Model { id, name, keyboard: true, battery, dpi: Fixed, more }
}

const LEVEL: u8 = 0x07;
const PERCENT: u8 = 0x0d;
const G5: Dpi = List(&[400, 800, 1600, 2000]);
const G500: Dpi = Fine(17, 400, 5700);
const G500S: Dpi = Fine(1, 50, 8200);
const SCROLL: &[&str] = &["hires_scroll"];

pub const MODELS: &[Model] = &[
    mouse(Cable(0xc041), "Logitech G5", 0, G5, &["rate"]),
    mouse(Cable(0xc049), "Logitech G5", 0, G5, &["rate"]),
    mouse(Cable(0xc048), "Logitech G9", 0, Steps(200, 3200), &["rate", "hires_scroll", "light"]),
    mouse(Cable(0xc066), "Logitech G9x", 0, G500, &["rate", "hires_scroll", "light"]),
    mouse(Cable(0xc249), "Logitech G9x Call of Duty MW3", 0, G500, &["rate", "light"]),
    mouse(Cable(0xc068), "Logitech G500", 0, G500, &["rate"]),
    mouse(Cable(0xc24e), "Logitech G500s", 0, G500S, &["rate"]),
    mouse(Cable(0xc06b), "Logitech G700", LEVEL, G500, &["rate", "hires_scroll"]),
    mouse(Cable(0xc07c), "Logitech G700s", LEVEL, G500S, &["rate"]),
    mouse(Air(0x1023), "Logitech G700 (Receiver)", LEVEL, G500, &["rate", "hires_scroll"]),
    mouse(Air(0x102a), "Logitech G700s (Receiver)", LEVEL, G500S, &["rate", "hires_scroll"]),
    mouse(Air(0x101a), "Logitech Performance MX", LEVEL, Steps(100, 1500), SCROLL),
    mouse(Air(0x1017), "Logitech Anywhere MX", PERCENT, Fixed, SCROLL),
    mouse(Air(0x101b), "Logitech Marathon M705", PERCENT, Fixed, SCROLL),
    mouse(Air(0x101d), "Logitech M505", PERCENT, Fixed, SCROLL),
    mouse(Air(0x1014), "Logitech MX 1100", PERCENT, Fixed, SCROLL),
    mouse(Air(0x100b), "Logitech VX Nano", PERCENT, Fixed, SCROLL),
    mouse(Air(0x100f), "Logitech VX Nano", PERCENT, Fixed, SCROLL),
    mouse(Air(0x1013), "Logitech V550 Nano", PERCENT, Fixed, SCROLL),
    mouse(Air(0x1011), "Logitech V450 Nano", PERCENT, Fixed, &[]),
    mouse(Air(0x1006), "Logitech VX Revolution", PERCENT, Fixed, &[]),
    mouse(Air(0x100d), "Logitech VX Revolution", PERCENT, Fixed, &[]),
    mouse(Air(0x1007), "Logitech MX Air", PERCENT, Fixed, &[]),
    mouse(Air(0x100e), "Logitech MX Air", PERCENT, Fixed, &[]),
    mouse(Air(0x1008), "Logitech MX Revolution", PERCENT, Fixed, &[]),
    mouse(Air(0x100c), "Logitech MX Revolution", PERCENT, Fixed, &[]),
    mouse(Air(0x100a), "Logitech MX620", PERCENT, Fixed, &[]),
    mouse(Air(0x1016), "Logitech MX620", PERCENT, Fixed, &[]),
    mouse(Air(0x101c), "Logitech M350", PERCENT, Fixed, &[]),
    mouse(Air(0x101f), "Logitech M305", LEVEL, Fixed, &[]),
    mouse(Air(0x1024), "Logitech M310", LEVEL, Fixed, &[]),
    mouse(Air(0x1025), "Logitech M510", LEVEL, Fixed, &[]),
    mouse(Air(0x1001), "Logitech MX610", LEVEL, Fixed, &[]),
    mouse(Air(0x1004), "Logitech MX610, left-handed", LEVEL, Fixed, &[]),
    mouse(Air(0x1002), "Logitech G7", LEVEL, Fixed, &[]),
    mouse(Air(0x1003), "Logitech V400", LEVEL, Fixed, &[]),
    mouse(Air(0x1005), "Logitech V450", LEVEL, Fixed, &[]),
    keyboard(Cable(0xc318), "Logitech Illuminated Keyboard", 0, &["fn_swap"]),
    keyboard(Air(0x2010), "Logitech K800", LEVEL, &["fn_swap", "hand_detection"]),
    keyboard(Air(0x2008), "Logitech MK700", LEVEL, &["fn_swap"]),
    keyboard(Air(0x2011), "Logitech K520", LEVEL, &["fn_swap"]),
    keyboard(Air(0x2006), "Logitech N545", LEVEL, &[]),
    keyboard(Air(0x2007), "Logitech K340", LEVEL, &[]),
    keyboard(Air(0x200a), "Logitech K350", LEVEL, &[]),
    keyboard(Air(0x200f), "Logitech MK320", LEVEL, &[]),
];

/// The registers of a sensor count in units of their own.
fn to_dpi(d: Dpi, r: &[u8]) -> Option<u16> {
    let low = (r[0] & 0x7f) as u16;
    match d {
        List(all) => all.get(low as usize).copied().filter(|_| r[0] & 0x80 != 0),
        Steps(step, max) => Some(low * step).filter(|n| r[0] & 0x80 != 0 && (step..=max).contains(n)),
        Fine(units, dpi, max) => {
            let n = (u16::from_le_bytes([r[0], r[1]]) as u32 * dpi + units * 25) / (units * 50) * 50;
            u16::try_from(n).ok().filter(|n| (200..=max).contains(n))
        }
        Fixed => None,
    }
}

pub struct Old {
    port: Rc<dyn Wire>,
    addr: u8,
    pid: u16,
    model: &'static Model,
}

impl Old {
    fn ask(&self, sub: u8, register: u8, args: &[u8]) -> Result<Vec<u8>> {
        match self.port.register(self.addr, sub, register, args) {
            Ok(mut r) => {
                r.resize(16.max(r.len()), 0);
                Ok(r)
            }
            // It is asleep or out of reach, unlike the other codes, with which it refuses an order.
            Err(hidpp::Error::Receiver(n)) if !matches!(n, 4 | 8 | 9) => Err(Error::Rejected(format!("error {n}"))),
            Err(e) => Err(e.into()),
        }
    }

    fn charge(&self) -> Result<Option<String>> {
        let r = match self.model.battery {
            0 => return Ok(None),
            n => self.ask(GET, n, &[])?,
        };
        let (percent, charging) = if self.model.battery == PERCENT {
            (r[0] & 0x7f, r[2] & 0xf0 == 0x50)
        } else {
            // Solaar's figures for full, good, low and critical.
            ([0, 5, 0, 20, 0, 50, 0, 90][(r[0] & 7) as usize], r[1] & 0x21 == 0x21)
        };
        Ok(old_battery(&[percent, 0, charging as u8]))
    }

    /// What a setting admits, without asking for it.
    fn kind(&self, id: &str) -> Option<Kind> {
        let range = |min: u16, max: u16, step: u16| Kind::Range { min: min as f64, max: max as f64, step: step as f64, unit: "" };
        if id == "dpi" {
            return match self.model.dpi {
                Fixed => None,
                List(all) => Some(Kind::Choice { options: all.iter().map(|n| opt(*n, format!("{n}"))).collect() }),
                Steps(step, max) => Some(range(step, max, step)),
                Fine(_, _, max) => Some(range(200, max, 50)),
            };
        }
        self.model.more.iter().find(|m| **m == id).map(|_| match id {
            "rate" => Kind::Choice { options: HZ.iter().map(|(ms, hz)| opt(*ms, format!("{hz} Hz"))).collect() },
            "light" => Kind::Effect { options: vec![EffectOpt { value: "off", label: "Off", ..Default::default() }, EffectOpt { value: "static", label: "Static", colors: 1, exact: true, ..Default::default() }], keys: vec![] },
            _ => Kind::Toggle,
        })
    }

    fn one(&self, id: &'static str) -> Result<Setting> {
        let Some(kind) = self.kind(id) else { return Err(Error::Invalid("unknown setting".into())) };
        let toggle = |group, label: &str, on: Option<bool>, help| Setting { id, group, label: label.into(), kind: Kind::Toggle, value: json!(on), help };
        Ok(match id {
            "rate" => {
                let now = self.ask(GET, register::RATE, &[])?[0];
                Setting { id, group: "Performance", label: "Polling rate".into(), value: json!(HZ.iter().find(|h| h.0 == now).map(|h| h.0)), kind, help: "" }
            }
            "light" => {
                let r = self.ask(GET, register::COLOR, &[])?;
                let value = if r[..3] == [0; 3] { json!({"effect": "off", "colors": []}) } else { json!({"effect": "static", "colors": [format!("#{:02x}{:02x}{:02x}", r[0], r[1], r[2])]}) };
                Setting { id, group: "Lighting", label: "Effect".into(), kind, value, help: "" }
            }
            "fn_swap" => toggle("Keyboard", "Special functions without Fn", Some(self.ask(GET, register::FN_SWAP, &[])?[1] & 1 != 0), "When on, F1 to F12 do their special function and act as F1 to F12 with Fn."),
            "hand_detection" => {
                let on = match self.ask(GET, register::FLAGS, &[])?[2] {
                    0 => Some(true),
                    LIGHT_OFF => Some(false),
                    _ => None,
                };
                toggle("Lighting", "Turn off backlight when hands move away", on, "")
            }
            _ => toggle("Wheel", "High-resolution scrolling", Some(self.ask(GET, register::FLAGS, &[])?[0] & SMOOTH != 0), "May make some programs scroll too fast."),
        })
    }

    fn dpi(&self) -> Result<Option<Setting>> {
        let Some(kind) = self.kind("dpi") else { return Ok(None) };
        let sub = if let Fine(..) = self.model.dpi { GET_LONG } else { GET };
        let value = json!(to_dpi(self.model.dpi, &self.ask(sub, register::DPI, &[])?));
        Ok(Some(Setting { id: "dpi", group: "Performance", label: "DPI".into(), kind, value, help: "" }))
    }

    /// Three bytes, of which only some bits change.
    fn flip(&self, register: u8, change: impl Fn(&mut [u8])) -> Result<()> {
        let mut r = self.ask(GET, register, &[])?;
        change(&mut r);
        self.ask(SET, register, &r[..3]).map(drop)
    }
}

impl Driver for Old {
    fn id(&self) -> String {
        let (Cable(n) | Air(n)) = self.model.id;
        format!("046d-{:04x}-{:02x}-{n:04x}", self.pid, self.addr)
    }
    fn name(&self) -> String {
        self.model.name.trim_end_matches(" (Receiver)").into()
    }
    fn category(&self) -> &'static str {
        if self.model.keyboard { "keyboard" } else { "mouse" }
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out: Vec<_> = self.dpi()?.into_iter().collect();
        for id in self.model.more {
            out.push(self.one(id)?);
        }
        out.extend(self.charge()?.map(|level| Setting { id: "battery", group: "Information", label: "Battery".into(), kind: Kind::Info, value: json!(level), help: "" }));
        // With nothing else to ask for, a silent one would look awake and empty.
        if out.is_empty() { Err(Error::Offline) } else { Ok(out) }
    }

    fn read_battery(&mut self, last: &[Setting]) -> Result<Option<Vec<Setting>>> {
        Ok(recharged(last, self.charge()?.map(|level| ("battery", json!(level)))))
    }

    fn reconnected(&mut self) -> bool {
        self.port.reconnected()
    }

    fn fit(&self, id: &str, v: &Value) -> Value {
        let (min, step, max) = match self.model.dpi {
            Steps(step, max) => (step, step, max),
            Fine(_, _, max) => (200, 50, max),
            _ => return v.clone(),
        };
        v.as_u64().filter(|_| id == "dpi").map_or(v.clone(), |n| json!(((n.min(max as u64) as u16 + step / 2) / step * step).clamp(min, max)))
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let Some(kind) = self.kind(id) else { return Err(Error::Invalid("unknown setting".into())) };
        let i = check(&kind, v)?;
        let on = i.n != 0;
        match (id, self.model.dpi) {
            ("rate", _) => self.ask(SET, register::RATE, &[i.n as u8]).map(drop),
            ("light", _) => self.ask(SET, register::COLOR, &i.color).map(drop),
            ("fn_swap", _) => self.flip(register::FN_SWAP, |r| r[1] = r[1] & !1 | on as u8),
            ("hand_detection", _) if self.one("hand_detection")?.value.is_null() => Err(Error::Rejected("unknown state".into())),
            ("hand_detection", _) => self.flip(register::FLAGS, |r| r[2] = if on { 0 } else { LIGHT_OFF }),
            ("hires_scroll", _) => self.flip(register::FLAGS, |r| r[0] = r[0] & !SMOOTH | if on { SMOOTH } else { 0 }),
            (_, List(all)) => self.ask(SET, register::DPI, &[0x80 | all.iter().position(|n| *n == i.n).unwrap_or(0) as u8]).map(drop),
            (_, Steps(step, _)) => self.ask(SET, register::DPI, &[0x80 | (i.n / step) as u8]).map(drop),
            (_, Fine(units, dpi, _)) => {
                let mut r = self.ask(GET_LONG, register::DPI, &[])?;
                let [lo, hi] = (((i.n as u32 * units * 2 + dpi) / (dpi * 2)) as u16).to_le_bytes();
                r[..4].copy_from_slice(&[lo, hi, lo, hi]);
                // The rest of the answer is left over from another one.
                self.ask(SET_LONG, register::DPI, &r[..6]).map(drop)
            }
            _ => Err(Error::Invalid("unknown setting".into())),
        }
    }
}

fn at(port: &Rc<dyn Wire>, addr: u8, pid: u16, id: Id) -> Option<Old> {
    MODELS.iter().find(|m| m.id == id).map(|model| Old { port: port.clone(), addr, pid, model })
}

pub fn wired(port: &Rc<dyn Wire>, pid: u16) -> Option<Old> {
    at(port, 0xff, pid, Cable(pid))
}

/// Behind a receiver, which keeps what is paired with it. The old ones, for a single device, keep it somewhere else.
pub fn paired(port: &Rc<dyn Wire>, addr: u8, pid: u16) -> Option<Old> {
    let read = |sub| port.register(0xff, GET_LONG, 0xb5, &[sub]).ok().filter(|r| r.len() > 4);
    let r = match addr {
        1 => read(0x20).or_else(|| read(4))?,
        2..=6 => read(0x1f + addr)?,
        _ => return None,
    };
    at(port, addr, pid, Air(u16::from_be_bytes([r[3], r[4]])))
}

#[cfg(test)]
pub fn listed() -> Vec<(Option<u16>, &'static Model)> {
    MODELS.iter().map(|m| (if let Cable(pid) = m.id { Some(pid) } else { None }, m)).collect()
}

#[cfg(test)]
impl Model {
    pub fn says(&self) -> (&'static str, &'static str, Vec<&'static str>) {
        let dpi = (!matches!(self.dpi, Fixed)).then_some("dpi");
        (if self.keyboard { "Keyboard" } else { "Mouse" }, self.name, dpi.into_iter().chain(self.more.iter().copied()).chain((self.battery != 0).then_some("battery")).collect())
    }
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Wire + 'static) -> Box<dyn Driver> {
    let model = &MODELS[i];
    let pid = if let Cable(pid) = model.id { pid } else { 0xc52b };
    Box::new(Old { port: Rc::new(port), addr: 1, pid, model })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap};

    /// Registers of a device, and the orders that reach it.
    #[derive(Default)]
    struct Fake {
        registers: RefCell<HashMap<u8, Vec<u8>>>,
        sent: RefCell<Vec<Vec<u8>>>,
    }

    impl Wire for Fake {
        fn request(&self, _: u8, _: u8, _: u8, _: &[u8], _: bool) -> std::result::Result<Vec<u8>, hidpp::Error> {
            unreachable!()
        }
        fn register(&self, addr: u8, sub: u8, register: u8, args: &[u8]) -> std::result::Result<Vec<u8>, hidpp::Error> {
            let mut all = self.registers.borrow_mut();
            // Pairing information, by its part.
            let key = if (addr, register) == (0xff, 0xb5) { args[0] } else { register };
            let r = all.get_mut(&key).ok_or(hidpp::Error::Receiver(2))?;
            if matches!(sub, SET | SET_LONG) {
                self.sent.borrow_mut().push([&[sub, register], args].concat());
                r[..args.len()].copy_from_slice(args);
            }
            Ok(r.clone())
        }
        fn reconnected(&self) -> bool {
            false
        }
    }

    fn device(id: Id, registers: &[(u8, &[u8])]) -> (Rc<Fake>, Old) {
        let f = Rc::new(Fake { registers: RefCell::new(registers.iter().map(|(r, b)| (*r, b.to_vec())).collect()), ..Default::default() });
        let port: Rc<dyn Wire> = f.clone();
        let old = at(&port, 1, 0, id).unwrap();
        (f, old)
    }

    fn value(d: &mut Old, id: &str) -> Value {
        d.read().unwrap().into_iter().find(|s| s.id == id).map_or(Value::Null, |s| s.value)
    }

    fn set(f: &Fake, d: &mut Old, id: &str, v: Value) -> Vec<Vec<u8>> {
        d.write(id, &v).unwrap();
        assert_eq!(value(d, id), v);
        f.sent.take()
    }

    /// Bytes that G-Lite gives for the real ones and, for the G500s, for its own units.
    #[test]
    fn mice() {
        let (f, mut g9x) = device(Cable(0xc066), &[(0x57, &[255, 0, 0]), (0x64, &[2, 0, 0]), (0x01, &[2, 0, 0]), (0x63, &[0x22, 0, 0x22, 0, 0x80, 1, 9, 9, 0, 0, 0, 0, 0, 0, 0, 0])]);
        assert_eq!((value(&mut g9x, "dpi"), value(&mut g9x, "rate"), value(&mut g9x, "light")), (json!(800), json!(2), json!({"effect": "static", "colors": ["#ff0000"]})));
        assert_eq!(set(&f, &mut g9x, "dpi", json!(5700)), [[0x82, 0x63, 0xf2, 0, 0xf2, 0, 0x80, 1]]);
        assert_eq!(set(&f, &mut g9x, "dpi", json!(3200)), [[0x82, 0x63, 0x88, 0, 0x88, 0, 0x80, 1]]);
        assert_eq!(set(&f, &mut g9x, "rate", json!(1)), [[0x80, 0x64, 1]]);
        assert_eq!(set(&f, &mut g9x, "light", json!({"effect": "off", "colors": []})), [[0x80, 0x57, 0, 0, 0]]);
        assert_eq!(set(&f, &mut g9x, "hires_scroll", json!(true)), [[0x80, 0x01, 0x42, 0, 0]]);
        for (id, v) in [("dpi", json!(5750)), ("dpi", json!(810)), ("rate", json!(6)), ("battery", json!("x")), ("fn_swap", json!(true))] {
            assert!(g9x.write(id, &v).is_err() && f.sent.borrow().is_empty(), "{id}");
        }
        for n in (200..=5700).step_by(50) {
            set(&f, &mut g9x, "dpi", json!(n));
        }
        crate::fuzz::contract(&mut g9x, &[]);

        let (f, mut g9) = device(Cable(0xc048), &[(0x57, &[0, 255, 0]), (0x64, &[1, 0, 0]), (0x01, &[0, 0, 0]), (0x63, &[0x86, 0, 0x80])]);
        assert_eq!((value(&mut g9, "dpi"), set(&f, &mut g9, "dpi", json!(3200))), (json!(1200), vec![vec![0x80, 0x63, 0x90]]));
        let (f, mut g5) = device(Cable(0xc041), &[(0x64, &[8, 0, 0]), (0x63, &[0x81, 0, 0])]);
        assert_eq!((value(&mut g5, "dpi"), set(&f, &mut g5, "dpi", json!(2000))), (json!(800), vec![vec![0x80, 0x63, 0x83]]));
        let (f, mut g500s) = device(Cable(0xc24e), &[(0x64, &[2, 0, 0]), (0x63, &[0x10, 0, 0x10, 0, 0x80, 1])]);
        assert_eq!((value(&mut g500s, "dpi"), set(&f, &mut g500s, "dpi", json!(8200))), (json!(800), vec![vec![0x82, 0x63, 164, 0, 164, 0, 0x80, 1]]));
        assert_eq!(g500s.fit("dpi", &json!(830)), 850);
    }

    #[test]
    fn behind_a_receiver() {
        let (f, mut k800) = device(Air(0x2010), &[(0x07, &[5, 0x25, 0]), (0x09, &[7, 0, 3]), (0x01, &[1, 2, 0x30])]);
        assert_eq!((value(&mut k800, "battery"), value(&mut k800, "hand_detection")), (json!("50 %, charging"), json!(false)));
        assert_eq!(set(&f, &mut k800, "fn_swap", json!(true)), [[0x80, 0x09, 7, 1, 3]]);
        assert_eq!(set(&f, &mut k800, "hand_detection", json!(true)), [[0x80, 0x01, 1, 2, 0]]);
        f.registers.borrow_mut().insert(0x01, vec![1, 2, 7]);
        assert!(value(&mut k800, "hand_detection").is_null() && k800.write("hand_detection", &json!(true)).is_err() && f.sent.borrow().is_empty());

        let (_, mut m705) = device(Air(0x101b), &[(0x0d, &[0x46, 0, 0x30]), (0x01, &[0x42, 0, 0])]);
        assert_eq!((value(&mut m705, "battery"), value(&mut m705, "hires_scroll")), (json!("70 %"), json!(true)));
        // Out of reach.
        let (_, mut m310) = device(Air(0x1024), &[]);
        assert!(matches!(m310.read(), Err(Error::Rejected(_))));

        let pairing = |part: u8, id: [u8; 2]| -> Rc<dyn Wire> { Rc::new(Fake { registers: RefCell::new(HashMap::from([(part, vec![part, 0, 8, id[0], id[1], 0, 0, 2])])), ..Default::default() }) };
        assert_eq!(paired(&pairing(0x21, [0x10, 0x1a]), 2, 0xc52b).unwrap().name(), "Logitech Performance MX");
        assert_eq!(paired(&pairing(4, [0x10, 0x23]), 1, 0xc531).unwrap().id(), "046d-c531-01-1023");
        assert!(paired(&pairing(0x20, [0x40, 0x41]), 1, 0xc52b).is_none() && paired(&pairing(4, [0x10, 0x23]), 2, 0xc531).is_none());
    }
}
