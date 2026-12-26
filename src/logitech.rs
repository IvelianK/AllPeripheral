// SPDX-FileCopyrightText: 2012-2013 Daniel Pavel, 2014-2024 Solaar contributors
// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Logitech HID++ 2.0. The device declares its features, so a new model needs no code.
//! Features based on Solaar (GPL-2.0-or-later) and HeadsetControl (GPL-3.0-only).

use crate::device::*;
use crate::hidpp;
use crate::logitech_memory::Memory;
use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde_json::{Value, json};
use std::{collections::HashMap, rc::Rc};

const MODE: u16 = 0x8100;
const DPI: u16 = 0x2202;
const RATE: u16 = 0x8061;
const OLD_DPI: u16 = 0x2201;
const OLD_RATE: u16 = 0x8060;
const BATTERY: u16 = 0x1004;
const VOLTAGE: u16 = 0x1f20;
const OLD_BATTERY: u16 = 0x1000;
const OLD_VOLTAGE: u16 = 0x1001;
const EQ: u16 = 0x8310;
const SIDETONE: u16 = 0x8300;
const MICROPHONE: u16 = 0x8370;

const RATES: [&str; 7] = ["125 Hz", "250 Hz", "500 Hz", "1000 Hz", "2000 Hz", "4000 Hz", "8000 Hz"];

/// Long report collection and the device addresses behind it.
fn long(d: &DeviceInfo) -> Option<&'static [u8]> {
    match (d.vendor_id(), d.usage_page(), d.usage()) {
        (0x046d, 0xff00, 2) => Some(&[1, 2, 3, 4, 5, 6, 0xff]),
        // The high byte says which report lengths there are, the low one which is this.
        (0x046d, 0xff43, u) if u & 0xff == 2 => Some(&[0xff]),
        _ => None,
    }
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    long(d).map(|_| Link { key: d.path().to_string_lossy().into_owned(), open })
}

struct Port {
    out: HidDevice,
    short: Option<HidDevice>,
    /// Very long reports, when they have their own collection.
    wide: Option<HidDevice>,
}

impl Port {
    fn reconnected(&self) -> bool {
        let mut found = false;
        for d in std::iter::once(&self.out).chain(&self.short).chain(&self.wide) {
            let mut b = [0; 64];
            // Capped, in case the device never stops sending.
            for _ in 0..64 {
                match d.read_timeout(&mut b, 0) {
                    // 0x41: the receiver announces a device; bit 0x40 means it has left.
                    // A headset only speaks unprompted when it powers on or changes state.
                    Ok(n) if n > 4 => found |= (b[2] == 0x41 && b[4] & 0x40 == 0) || (b[1] == 0xff && b[2] < 0x80 && b[3] & 0x0f == 0),
                    _ => break,
                }
            }
        }
        found
    }
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    // On Linux and macOS every collection of an interface has the same path.
    let d = all.iter().find(|d| d.path().to_string_lossy() == key && long(d).is_some()).ok_or(Error::Offline)?;
    let io = |e: hidapi::HidError| Error::Io(e.to_string());
    let same = |s: &&DeviceInfo| (s.vendor_id(), s.product_id(), s.interface_number(), s.serial_number()) == (d.vendor_id(), d.product_id(), d.interface_number(), d.serial_number());
    let side = |page, usage: u16| all.iter().filter(same).find(|s| s.path() != d.path() && s.usage_page() == page && s.usage() & 0xff == usage).and_then(|s| s.open_device(api).ok());
    let port = Rc::new(Port { out: d.open_device(api).map_err(io)?, short: side(0xff00, 1), wide: side(0xff43, 4) });
    let mut out: Devices = Vec::new();
    for &addr in long(d).unwrap_or(&[]) {
        match Logitech::new(port.clone(), addr, d.product_id()) {
            Ok(l) => out.push(Box::new(l)),
            Err(Error::Io(e)) => return Err(Error::Io(e)),
            Err(_) => {
                if let Some(p) = Paired::find(&port, addr, d.product_id()) {
                    out.push(Box::new(p));
                }
            }
        }
    }
    Ok(out)
}

/// Device paired with the receiver that is currently off or asleep.
struct Paired {
    port: Rc<Port>,
    id: String,
    name: String,
    kind: &'static str,
}

impl Paired {
    fn find(port: &Rc<Port>, addr: u8, pid: u16) -> Option<Self> {
        let short = port.short.as_ref()?;
        let read = |sub| hidpp::receiver_info(short, &[&port.out, short], sub).ok();
        if !(1..=6).contains(&addr) {
            return None;
        }
        let info = read(0x20 + addr - 1)?;
        let kind = match info.get(7)? & 0x0f {
            1 => "keyboard",
            2 => "mouse",
            _ => return None,
        };
        let name = read(0x40 + addr - 1).and_then(|r| Some(String::from_utf8_lossy(r.get(2..2 + *r.get(1)? as usize)?).into_owned()));
        Some(Paired { port: port.clone(), id: format!("046d-{pid:04x}-{addr:02x}"), name: name.unwrap_or_else(|| "paired device".into()), kind })
    }
}

impl Driver for Paired {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn name(&self) -> String {
        format!("Logitech {}", self.name)
    }
    fn category(&self) -> &'static str {
        self.kind
    }
    /// Asleep, it only gives a short name: the page says it is not responding instead.
    fn read(&mut self) -> Result<Vec<Setting>> {
        Err(Error::Offline)
    }
    fn reconnected(&mut self) -> bool {
        self.port.reconnected()
    }
    fn write(&mut self, _: &str, _: &Value) -> Result<()> {
        Err(Error::Offline)
    }
}

pub struct Logitech {
    port: Rc<Port>,
    addr: u8,
    pid: u16,
    name: String,
    kind: &'static str,
    features: HashMap<u16, u8>,
    memory: Option<Memory>,
}

impl From<hidpp::Error> for Error {
    fn from(e: hidpp::Error) -> Self {
        match e {
            hidpp::Error::Hid(e) => Error::Io(e),
            hidpp::Error::NoReply | hidpp::Error::Receiver(_) => Error::Offline,
            e => Error::Rejected(format!("{e:?}")),
        }
    }
}

fn words(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks().0.iter().map(|c| u16::from_be_bytes(*c)).collect()
}

/// DPI list: single values or ranges `start, 0xE000 + step, end`. Returns the ranges.
fn dpi_ranges(words: &[u16]) -> Vec<(u16, u16, u16)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() && words[i] != 0 {
        match (words[i], words.get(i + 1), words.get(i + 2)) {
            (from, Some(&step), Some(&to)) if step > 0xe000 && to > from => {
                out.push((from, step - 0xe000, to));
                i += 2;
                if words.get(i + 1).is_none_or(|w| *w <= 0xe000) {
                    i += 1;
                }
            }
            (w, _, _) => {
                out.push((w, 1, w));
                i += 1;
            }
        }
    }
    out
}

fn dpi_valid(ranges: &[(u16, u16, u16)], v: u16) -> bool {
    ranges.iter().any(|&(a, step, b)| (a..=b).contains(&v) && (v - a).is_multiple_of(step))
}

fn dpi_fit(ranges: &[(u16, u16, u16)], v: u16) -> u16 {
    let near = |&(a, step, b): &(u16, u16, u16)| {
        let step = step.max(1) as u32;
        let n = v.clamp(a, b);
        ((n - a) as u32 + step / 2) / step * step + a as u32
    };
    // The end of a range may be off its own step, and is then the start of the next.
    ranges.iter().map(near).filter_map(|n| u16::try_from(n).ok()).filter(|n| dpi_valid(ranges, *n)).min_by_key(|n| n.abs_diff(v)).unwrap_or(v)
}

fn volts_to_percent(mv: u16) -> u8 {
    const CURVE: [(u16, u8); 13] = [(4186, 100), (4067, 90), (3989, 80), (3922, 70), (3859, 60), (3811, 50), (3778, 40), (3751, 30), (3717, 20), (3671, 10), (3646, 5), (3579, 2), (3500, 0)];
    CURVE.iter().find(|(v, _)| mv >= *v).map_or(0, |(_, p)| *p)
}

/// Level, next level and state. It only knows a few levels, and none while charging.
fn old_battery(r: &[u8]) -> Option<String> {
    match (r[0], matches!(r[2], 1..=4)) {
        (0, true) => Some("Charging".into()),
        (0, false) => None,
        (n, charging) => Some(format!("{} %{}", n.min(100), if charging { ", charging" } else { "" })),
    }
}

impl Logitech {
    fn new(port: Rc<Port>, addr: u8, pid: u16) -> Result<Self> {
        let mut l = Logitech { port, addr, pid, name: String::new(), kind: "mouse", features: HashMap::new(), memory: None };
        let set = l.raw(0, 0, &[0, 1], true)?[0];
        if set == 0 {
            return Err(Error::Offline);
        }
        for i in 1..=l.raw(set, 0, &[], true)?[0] {
            let r = l.raw(set, 1, &[i], true)?;
            l.features.insert(u16::from_be_bytes([r[0], r[1]]), i);
        }
        let len = l.ask(5, 0, &[])?[0] as usize;
        let mut name = Vec::new();
        while name.len() < len {
            let part = l.ask(5, 1, &[name.len() as u8])?;
            name.extend(part.iter().take(len - name.len()));
        }
        l.name = String::from_utf8_lossy(&name).trim_end_matches('\0').into();
        l.kind = match l.ask(5, 2, &[]).map(|r| r[0]) {
            Ok(0) => "keyboard",
            Ok(8) => "headset",
            _ if l.features.contains_key(&SIDETONE) || l.features.contains_key(&MICROPHONE) => "headset",
            _ => "mouse",
        };
        Ok(l)
    }

    fn raw(&self, index: u8, func: u8, args: &[u8], idempotent: bool) -> Result<Vec<u8>> {
        let p = &self.port;
        let replies: Vec<&HidDevice> = std::iter::once(&p.out).chain(&p.short).chain(&p.wide).collect();
        let out = p.wide.as_ref().filter(|_| args.len() > hidpp::LEN - 4).unwrap_or(&p.out);
        let mut r = hidpp::request(out, &replies, self.addr, index, func, args, idempotent)?;
        // Short replies carry 3 data bytes; this keeps every fixed index in bounds.
        r.resize(16.max(r.len()), 0);
        Ok(r)
    }

    /// Reading and setting an absolute value is safe to repeat.
    pub fn ask(&self, feature: u16, func: u8, args: &[u8]) -> Result<Vec<u8>> {
        let i = *self.features.get(&feature).ok_or_else(|| Error::Rejected("the device does not have this feature".into()))?;
        match self.raw(i, func, args, true) {
            // The receiver of a powered-off headset answers for it with this error.
            Err(Error::Rejected(e)) if self.kind == "headset" && e == "Device(5)" => Err(Error::Offline),
            r => r,
        }
    }

    /// No retry on silence: the command depends on the previous ones.
    pub fn once(&self, feature: u16, func: u8, args: &[u8]) -> Result<Vec<u8>> {
        let i = *self.features.get(&feature).ok_or_else(|| Error::Rejected("the device does not have this feature".into()))?;
        self.raw(i, func, args, false)
    }

    /// Supported polling rates, with the value that identifies each.
    fn rates(&self) -> Result<Vec<Opt>> {
        if self.has(RATE) {
            let r = self.ask(RATE, 1, &[self.link()])?;
            let flags = u16::from_be_bytes([r[0], r[1]]);
            Ok((0..7).filter(|i| flags & (1 << i) != 0).map(|i| opt(i, RATES[i])).collect())
        } else if self.has(OLD_RATE) {
            let flags = self.ask(OLD_RATE, 0, &[])?[0];
            Ok((1..=8u8).filter(|ms| flags & (1 << (ms - 1)) != 0).map(|ms| opt(ms, format!("{} Hz", 1000 / ms as u16))).collect())
        } else {
            Ok(vec![])
        }
    }

    fn sensor(&self) -> Result<Vec<(u16, u16, u16)>> {
        if self.has(DPI) { self.dpi_ranges() } else { self.old_dpi_ranges() }
    }

    fn has(&self, f: u16) -> bool {
        self.features.contains_key(&f)
    }

    fn dpi_ranges(&self) -> Result<Vec<(u16, u16, u16)>> {
        // Each page carries 13 bytes, so a number can be split across two.
        let mut bytes = Vec::new();
        for page in 0..=255 {
            bytes.extend_from_slice(&self.ask(DPI, 2, &[0, 0, page])?[3..16]);
            if words(&bytes).contains(&0) {
                break;
            }
        }
        Ok(dpi_ranges(&words(&bytes)))
    }

    /// Wired (0) or receiver (1): each link has its own polling rate.
    fn link(&self) -> u8 {
        (self.addr != 0xff) as u8
    }

    fn old_dpi_ranges(&self) -> Result<Vec<(u16, u16, u16)>> {
        Ok(dpi_ranges(&words(&self.ask(OLD_DPI, 1, &[0])?[1..15])))
    }

    fn managed(&self) -> Result<bool> {
        Ok(!self.has(MODE) || self.ask(MODE, 2, &[])?[0] == 2)
    }

    fn eq(&self) -> Result<(usize, i8, i8)> {
        let r = self.ask(EQ, 0, &[])?;
        let (n, range, lo, hi) = (r[0] as usize, r[1] as i8, r[3] as i8, r[4] as i8);
        if n == 0 || n > 12 {
            return Err(Error::Rejected("unrecognized equalizer".into()));
        }
        Ok((n, if lo == 0 { -range } else { lo }, if hi == 0 { range } else { hi }))
    }
}

impl Driver for Logitech {
    fn id(&self) -> String {
        format!("046d-{:04x}-{:02x}-{}", self.pid, self.addr, self.name.to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-"))
    }
    fn name(&self) -> String {
        format!("Logitech {}", self.name)
    }
    fn category(&self) -> &'static str {
        self.kind
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = Vec::new();
        let mut add = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        if self.has(MODE) {
            add("managed", "Performance", "Managed by AllPeripheral", Kind::Toggle, json!(self.managed()?), "When on, its DPI and polling rate are changed here. Turn it off for the mouse to use its own memory, and to change the buttons, macros and DPI stages in it.");
        }
        if self.has(DPI) {
            let r = self.ask(DPI, 5, &[0])?;
            let ranges = self.dpi_ranges()?;
            if let (Some(a), Some(b)) = (ranges.first(), ranges.last()) {
                add("dpi", "Performance", "DPI", Kind::Range { min: a.0 as f64, max: b.2 as f64, step: 50.0, unit: "" }, json!(u16::from_be_bytes([r[1], r[2]])), "");
            }
            let can = self.ask(DPI, 1, &[0])?[2];
            if can & 1 != 0
                && let (Some(a), Some(b)) = (ranges.first(), ranges.last())
            {
                add("dpi_y", "Performance", "Vertical DPI", Kind::Range { min: a.0 as f64, max: b.2 as f64, step: 50.0, unit: "" }, json!(u16::from_be_bytes([r[5], r[6]])), "While it matches the DPI, it changes with it.");
            }
            if can & 2 != 0 {
                add("lod", "Performance", "Lift-off distance", Kind::Choice { options: vec![opt(0, "Low"), opt(1, "Medium"), opt(2, "High")] }, json!(r[9]), "");
            }
        }
        if self.has(RATE) {
            let options = self.rates()?;
            add("rate", "Performance", "Polling rate", Kind::Choice { options }, json!(self.ask(RATE, 2, &[self.link()])?[0]), "A higher rate uses more battery.");
        }
        if !self.has(DPI) && self.has(OLD_DPI) {
            let r = self.ask(OLD_DPI, 2, &[0])?;
            let ranges = self.old_dpi_ranges()?;
            if let (Some(a), Some(b)) = (ranges.first(), ranges.last()) {
                add("dpi", "Performance", "DPI", Kind::Range { min: a.0 as f64, max: b.2 as f64, step: a.1.max(50) as f64, unit: "" }, json!(u16::from_be_bytes([r[1], r[2]])), "");
            }
        }
        if !self.has(RATE) && self.has(OLD_RATE) {
            let options = self.rates()?;
            add("rate", "Performance", "Polling rate", Kind::Choice { options }, json!(self.ask(OLD_RATE, 1, &[])?[0]), "");
        }
        if self.has(EQ) {
            let (n, min, max) = self.eq()?;
            let mut labels = Vec::new();
            while labels.len() < n {
                let r = self.ask(EQ, 1, &[labels.len() as u8])?;
                labels.extend(r[1..15].chunks(2).take(n - labels.len()).map(|c| format!("{} Hz", u16::from_be_bytes([c[0], c[1]]))));
            }
            let gains: Vec<i8> = self.ask(EQ, 2, &[0])?[1..=n].iter().map(|b| *b as i8).collect();
            add("eq", "Sound", "Equalizer", Kind::Bands { labels, min, max }, json!(gains), "");
        }
        if self.has(SIDETONE) {
            add("sidetone", "Sound", "Sidetone", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, json!(self.ask(SIDETONE, 0, &[])?[0]), "");
        }
        if self.has(BATTERY) {
            let r = self.ask(BATTERY, 1, &[])?;
            add("battery", "Information", "Battery", Kind::Info, json!(format!("{} %{}", r[0], if r[2] != 0 { ", charging" } else { "" })), "");
        } else if self.has(OLD_BATTERY) {
            if let Some(text) = old_battery(&self.ask(OLD_BATTERY, 0, &[])?) {
                add("battery", "Information", "Battery", Kind::Info, json!(text), "");
            }
        } else if let Some((f, charging)) = [(OLD_VOLTAGE, 0x80), (VOLTAGE, 2)].into_iter().find(|(f, _)| self.has(*f)) {
            let r = self.ask(f, 0, &[])?;
            add("battery", "Information", "Battery", Kind::Info, json!(format!("{} % approx.{}", volts_to_percent(u16::from_be_bytes([r[0], r[1]])), if r[2] & charging != 0 { ", charging" } else { "" })), "");
        }
        out.extend(crate::logitech_extra::read(&|f, n, a| self.ask(f, n, a), &self.features));
        // While the app manages it, the mouse ignores its memory. Reading it all is slow: done once per connection.
        if !self.has(MODE) || self.managed()? || !(self.has(DPI) || self.has(OLD_DPI)) {
            self.memory = None;
        } else if self.memory.is_none() {
            self.memory = Memory::read(self)?;
        }
        if let Some(m) = &self.memory {
            let active = self.ask(MODE, 4, &[])?;
            let max = self.sensor()?.last().map_or(0, |r| r.2) as f64;
            out.extend(m.settings(active[1], self.link(), &self.rates()?, max));
        }
        Ok(out)
    }

    fn reconnected(&mut self) -> bool {
        self.port.reconnected()
    }

    fn stored(&self, id: &str) -> bool {
        id == "profile" || id.starts_with("memory_")
    }

    fn fit(&self, id: &str, v: &Value) -> Value {
        let dpi = matches!(id, "dpi" | "dpi_y") || id.starts_with("memory_") && id.contains("_dpi_");
        match v.as_u64().and_then(|n| u16::try_from(n).ok()).filter(|n| dpi && *n > 0) {
            Some(n) => self.sensor().map_or(v.clone(), |r| dpi_fit(&r, n).into()),
            None => v.clone(),
        }
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some(m) = self.memory.as_ref().filter(|_| id == "profile") {
            let n = v.as_u64().and_then(|n| u8::try_from(n).ok()).filter(|n| m.has(*n));
            let Some(n) = n else { return invalid("unknown profile") };
            return self.ask(MODE, 3, &[0, n]).map(drop);
        }
        if id.starts_with("memory_")
            && let Some(mut m) = self.memory.take()
        {
            let ranges = self.sensor()?;
            m.write(self, self.link(), &self.rates()?, id, v, |n| dpi_valid(&ranges, n))?;
            self.memory = Some(m);
            return Ok(());
        }
        if matches!(id, "dpi" | "dpi_y" | "lod" | "rate") && !self.managed()? {
            return invalid("turn on \"Managed by AllPeripheral\" first");
        }
        match id {
            "managed" if self.has(MODE) => {
                let Some(on) = v.as_bool() else { return invalid("expected true or false") };
                if on == self.managed()? {
                    return Ok(());
                }
                // Switching modes makes the mouse load other values: keep the ones it was using.
                let dpi = self.has(DPI).then(|| self.ask(DPI, 5, &[0])).transpose()?;
                let rate = self.has(RATE).then(|| self.ask(RATE, 2, &[self.link()])).transpose()?;
                self.ask(MODE, 1, &[if on { 2 } else { 1 }])?;
                if on {
                    if let Some(r) = dpi {
                        self.ask(DPI, 6, &[0, r[1], r[2], r[5], r[6], r[9]])?;
                    }
                    if let Some(r) = rate {
                        self.ask(RATE, 3, &[r[0]])?;
                    }
                }
            }
            "dpi" if !self.has(DPI) => {
                let n = number(v, 1.0, 65535.0)?;
                if n.fract() != 0.0 || !dpi_valid(&self.old_dpi_ranges()?, n as u16) {
                    return invalid("the sensor does not support that DPI");
                }
                let [hi, lo] = (n as u16).to_be_bytes();
                self.ask(OLD_DPI, 3, &[0, hi, lo])?;
            }
            "rate" if !self.has(RATE) => match v.as_u64() {
                Some(ms @ 1..=8) if self.ask(OLD_RATE, 0, &[])?[0] & (1 << (ms - 1)) != 0 => {
                    self.ask(OLD_RATE, 2, &[ms as u8])?;
                }
                _ => return invalid("unsupported rate"),
            },
            "dpi" | "dpi_y" | "lod" => {
                let r = self.ask(DPI, 5, &[0])?;
                let can = self.ask(DPI, 1, &[0])?[2];
                let (mut x, mut y, mut lod) = (u16::from_be_bytes([r[1], r[2]]), u16::from_be_bytes([r[5], r[6]]), r[9]);
                if id != "lod" {
                    let n = number(v, 1.0, 65535.0)?;
                    if n.fract() != 0.0 || !dpi_valid(&self.dpi_ranges()?, n as u16) {
                        return invalid("the sensor does not support that DPI");
                    }
                    let n = n as u16;
                    if id == "dpi_y" {
                        if can & 1 == 0 {
                            return invalid("unknown setting");
                        }
                        y = n;
                    } else {
                        (x, y) = (n, if can & 1 == 0 { n } else { crate::mice::vertical(x, y, n) });
                    }
                } else {
                    let Some(n @ 0..=2) = v.as_u64() else { return invalid("unknown lift-off distance") };
                    lod = n as u8;
                }
                let ([a, b], [c, d]) = (x.to_be_bytes(), y.to_be_bytes());
                self.ask(DPI, 6, &[0, a, b, c, d, lod])?;
            }
            "rate" => {
                let r = self.ask(RATE, 1, &[self.link()])?;
                let flags = u16::from_be_bytes([r[0], r[1]]);
                match v.as_u64() {
                    Some(n @ 0..=6) if flags & (1 << n) != 0 => self.ask(RATE, 3, &[n as u8])?,
                    _ => return invalid("unsupported rate"),
                };
            }
            "eq" => {
                let (n, min, max) = self.eq()?;
                let Some(a) = v.as_array().filter(|a| a.len() == n) else { return invalid("wrong number of bands") };
                let mut b = vec![2];
                for g in a {
                    b.push(number(g, min as f64, max as f64)?.round() as i8 as u8);
                }
                self.ask(EQ, 3, &b)?;
            }
            "sidetone" => {
                self.ask(SIDETONE, 1, &[number(v, 0.0, 100.0)?.round() as u8])?;
            }
            _ => return crate::logitech_extra::write(&|f, n, a| self.ask(f, n, a), &self.features, id, v),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_list() {
        let r = dpi_ranges(&[100, 0xe001, 200, 0xe002, 500, 0xe005, 1000, 0]);
        assert_eq!(r, [(100, 1, 200), (200, 2, 500), (500, 5, 1000)]);
        assert!(dpi_valid(&r, 101) && dpi_valid(&r, 202) && dpi_valid(&r, 1000));
        assert!(!dpi_valid(&r, 201) && !dpi_valid(&r, 1001) && !dpi_valid(&r, 99));
        // Real first page: the last byte is half of 1000.
        assert_eq!(words(&[0, 100, 0xe0, 1, 0, 200, 0xe0, 2, 1, 0xf4, 0xe0, 5, 3]), [100, 0xe001, 200, 0xe002, 500, 0xe005]);
        let high = dpi_ranges(&[100, 0xe001, 200, 0xe032, 10000, 0xe064, 20000, 0xe0c8, 44000, 0]);
        assert_eq!([150, 10060, 10040, 20150, 43950, 60000, 50].map(|n| dpi_fit(&high, n)), [150, 10100, 10000, 20200, 44000, 44000, 100]);
        assert_eq!((dpi_fit(&dpi_ranges(&[400, 800, 0]), 650), dpi_fit(&[], 650)), (800, 650));
        assert_eq!(dpi_ranges(&[400, 800, 0]), [(400, 1, 400), (800, 1, 800)]);
        assert_eq!(dpi_ranges(&[]), []);
    }

    #[test]
    fn battery() {
        assert_eq!(old_battery(&[50, 20, 0]), Some("50 %".into()));
        assert_eq!(old_battery(&[90, 0, 3]), Some("90 %, charging".into()));
        assert_eq!((old_battery(&[0, 0, 1]), old_battery(&[0, 0, 0])), (Some("Charging".into()), None));
        assert_eq!((volts_to_percent(5000), volts_to_percent(3811), volts_to_percent(0)), (100, 50, 0));
    }
}
