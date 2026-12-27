// SPDX-FileCopyrightText: Microsoft Corporation
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Lights of the devices that follow the HID LampArray standard, the one of the dynamic lighting of Windows 11, and that have no
//! other driver here. Usages per the page Lighting and Illumination (0x59) of the HID Usage Tables; behavior of the device per
//! ArduinoHidForWindows (MIT).
//!
//! The colors last while the host is in charge: on closing, the device goes back to its own effect or to that of the system.

use crate::{device::*, keyboards::{self, Port}, keys};
use hidapi::{DeviceInfo, HidApi};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const PAGE: u16 = 0x59;
const LAMP_ARRAY: u16 = 1;

const LAMP_COUNT: u16 = 0x03;
const KIND: u16 = 0x07;
const MIN_INTERVAL: u16 = 0x08;
const LAMP_ID: u16 = 0x21;
const LEVELS: [u16; 4] = [0x28, 0x29, 0x2a, 0x2b];
const PROGRAMMABLE: u16 = 0x2c;
const BINDING: u16 = 0x2d;
const CHANNELS: [u16; 4] = [0x51, 0x52, 0x53, 0x54];
const FLAGS: u16 = 0x55;
const FIRST: u16 = 0x61;
const LAST: u16 = 0x62;
const AUTONOMOUS: u16 = 0x71;

/// Flag of the last report of a change.
const COMPLETE: u32 = 1;
const MAX_LAMPS: u32 = 2048;
const MAX_REPORT: usize = 4096;

#[derive(Clone, Copy)]
struct Field {
    usage: u16,
    /// First byte, counting the report number, and bytes.
    at: usize,
    size: usize,
}

/// A feature report, as the device declares it.
#[derive(Clone, Default)]
struct Report {
    id: u8,
    len: usize,
    fields: Vec<Field>,
}

impl Report {
    fn field(&self, usage: u16, n: usize) -> Option<Field> {
        self.fields.iter().filter(|f| f.usage == usage).nth(n).copied()
    }

    fn get(&self, data: &[u8], usage: u16) -> u32 {
        let Some(f) = self.field(usage, 0) else { return 0 };
        data.get(f.at..f.at + f.size).map_or(0, |b| b.iter().rev().fold(0, |n, b| n << 8 | *b as u32))
    }

    fn put(&self, data: &mut [u8], usage: u16, n: usize, value: u32) {
        if let Some(f) = self.field(usage, n) {
            data[f.at..f.at + f.size].copy_from_slice(&value.to_le_bytes()[..f.size]);
        }
    }

    fn empty(&self) -> Vec<u8> {
        let mut b = vec![0; self.len];
        b[0] = self.id;
        b
    }
}

/// Feature reports whose fields of the lighting page take whole bytes.
fn reports(mut d: &[u8]) -> Vec<Report> {
    #[derive(Clone, Copy, Default)]
    struct Global {
        page: u16,
        size: usize,
        count: usize,
        id: u8,
    }
    let mut now = Global::default();
    let mut stack = vec![];
    let (mut usages, mut low): (Vec<u32>, u32) = (vec![], 0);
    // Bits so far, and fields.
    let mut found = BTreeMap::<u8, (usize, Vec<Field>)>::new();
    let mut odd = vec![];
    while let [head, rest @ ..] = d {
        if *head == 0xfe {
            d = rest.get(2 + rest.first().map_or(0, |n| *n as usize)..).unwrap_or_default();
            continue;
        }
        let size = [0, 1, 2, 4][(head & 3) as usize];
        let Some(data) = rest.get(..size) else { break };
        d = &rest[size..];
        let value = data.iter().rev().fold(0u32, |n, b| n << 8 | *b as u32);
        // Without a page of its own, a usage is of the one in force.
        let usage = |v: u32| if size == 4 { v } else { (now.page as u32) << 16 | v };
        match head & 0xfc {
            0x04 => now.page = value as u16,
            0x74 => now.size = value.min(MAX_REPORT as u32) as usize,
            0x84 => now.id = value as u8,
            0x94 => now.count = value.min(MAX_REPORT as u32) as usize,
            0xa4 => stack.push(now),
            0xb4 => now = stack.pop().unwrap_or(now),
            0x08 if usages.len() < MAX_REPORT => usages.push(usage(value)),
            0x18 => low = usage(value),
            0x28 => usages.extend((low..=usage(value)).take(MAX_REPORT.saturating_sub(usages.len()))),
            tag @ (0x80 | 0x90 | 0xb0 | 0xa0 | 0xc0) => {
                // Without a size it would add fields forever.
                if tag == 0xb0 && now.size > 0 {
                    let (bits, fields) = found.entry(now.id).or_default();
                    for i in 0..now.count {
                        // The last usage is that of the fields left.
                        let usage = usages.get(i).or(usages.last()).copied().unwrap_or(0);
                        if usage >> 16 == PAGE as u32 {
                            if *bits % 8 != 0 || ![8, 16, 32].contains(&now.size) {
                                odd.push(now.id);
                            }
                            fields.push(Field { usage: usage as u16, at: 1 + *bits / 8, size: now.size / 8 });
                        }
                        *bits += now.size;
                        if *bits > MAX_REPORT * 8 {
                            return vec![];
                        }
                    }
                }
                usages.clear();
                low = 0;
            }
            _ => {}
        }
    }
    found.into_iter().filter(|(id, _)| *id != 0 && !odd.contains(id)).map(|(id, (bits, fields))| Report { id, len: 1 + bits.div_ceil(8), fields }).collect()
}

/// Those that a lamp array needs.
struct Reports {
    array: Report,
    request: Report,
    lamp: Report,
    multi: Report,
    range: Report,
    control: Report,
}

impl Reports {
    fn new(descriptor: &[u8]) -> Option<Self> {
        let all = reports(descriptor);
        let with = |usages: &[u16]| all.iter().find(|r| usages.iter().all(|u| r.field(*u, 0).is_some())).cloned();
        let of_colors = |r: &Report| CHANNELS.iter().all(|c| r.field(*c, 0).is_some());
        Some(Reports {
            array: with(&[LAMP_COUNT, KIND])?,
            request: all.iter().find(|r| matches!(r.fields[..], [Field { usage: LAMP_ID, .. }])).cloned()?,
            lamp: with(&[LAMP_ID, LEVELS[0], LEVELS[1], LEVELS[2], LEVELS[3], BINDING])?,
            multi: with(&[LAMP_COUNT, FLAGS, LAMP_ID]).filter(of_colors)?,
            range: with(&[FLAGS, FIRST, LAST]).filter(of_colors)?,
            control: with(&[AUTONOMOUS])?,
        })
    }
}

#[derive(Clone, Copy)]
struct Lamp {
    id: u16,
    /// Highest value of red, green, blue and intensity.
    top: [u32; 4],
    programmable: bool,
    /// Usage of the key it is under, or 0.
    key: u8,
}

struct Lamps<P: Port> {
    io: P,
    id: String,
    name: String,
    category: &'static str,
    reports: Reports,
    lamps: Vec<Lamp>,
    /// Keys with a light of their own, and which one.
    keys: Vec<(Key, usize)>,
    /// Milliseconds between one change and the next.
    pause: u64,
    last: Option<Value>,
    level: f64,
}

/// `other`: whether another driver takes the device that those interfaces are of.
pub fn links(all: &[DeviceInfo], other: impl Fn(&[DeviceInfo]) -> bool) -> Vec<Link> {
    let ours = all.iter().filter(|d| (d.usage_page(), d.usage()) == (PAGE, LAMP_ARRAY));
    ours.filter(|d| {
        let of_it: Vec<DeviceInfo> = all.iter().filter(|o| (o.vendor_id(), o.product_id()) == (d.vendor_id(), d.product_id())).cloned().collect();
        !other(&of_it)
    }).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open }).collect()
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let dev = crate::device::open(api, d).map_err(|e| Error::Io(e.to_string()))?;
    let mut b = [0; hidapi::MAX_REPORT_DESCRIPTOR_SIZE];
    let n = dev.get_report_descriptor(&mut b).map_err(|e| Error::Io(e.to_string()))?;
    let id = format!("{:04x}-{:04x}-lamps", d.vendor_id(), d.product_id());
    Ok(vec![Box::new(Lamps::new(dev, &b[..n.min(b.len())], id, d.product_string().unwrap_or_default().trim())?)])
}

impl<P: Port> Lamps<P> {
    fn new(io: P, descriptor: &[u8], id: String, name: &str) -> Result<Self> {
        let reports = Reports::new(descriptor).ok_or_else(|| Error::Rejected("its lights do not follow the standard".into()))?;
        let r = &reports.array;
        let data = get(&io, r)?;
        let count = r.get(&data, LAMP_COUNT);
        let category = match r.get(&data, KIND) {
            1 => "keyboard",
            2 => "mouse",
            _ => return Err(Error::Rejected("not a keyboard or a mouse".into())),
        };
        if !(1..=MAX_LAMPS).contains(&count) {
            return Err(Error::Rejected("its lights do not follow the standard".into()));
        }
        let pause = (r.get(&data, MIN_INTERVAL) as u64).div_ceil(1000).min(100);
        let lamps = (0..count as u16).map(|id| lamp(&io, &reports, id)).collect::<Result<Vec<_>>>()?;
        let keys = if category == "keyboard" {
            let under = |k: &Key| lamps.iter().position(|l| l.programmable && l.key != 0 && keyboards::usages(k.id).contains(&l.key));
            keys::arranged(keys::all().into_iter().filter_map(|k| Some((under(&k)?, k))).map(|(at, k)| (k, at)).collect(), None)
        } else {
            vec![]
        };
        let name = if name.is_empty() { if category == "mouse" { "Mouse with dynamic lighting" } else { "Keyboard with dynamic lighting" } } else { name };
        Ok(Lamps { io, id, name: name.into(), category, reports, lamps, keys, pause, last: None, level: 100.0 })
    }

    /// Who is in charge of the lights: the device, or whoever writes to it.
    fn autonomous(&self, on: bool) -> Result<()> {
        let r = &self.reports.control;
        let mut b = r.empty();
        r.put(&mut b, AUTONOMOUS, 0, on as u32);
        self.io.feature(&b)
    }

    fn channels(&self, l: &Lamp, c: [u8; 3], level: f64) -> [u32; 4] {
        let scale = |i: usize| (c[i] as f64 * level / 100.0 * l.top[i] as f64 / 255.0).round() as u32;
        [scale(0), scale(1), scale(2), l.top[3]]
    }

    fn paint(&self, colors: &[[u8; 3]], level: f64) -> Result<()> {
        self.autonomous(false)?;
        let all: Vec<_> = self.lamps.iter().zip(colors).map(|(l, c)| (l.id, self.channels(l, *c, level), l.programmable)).collect();
        if all.iter().all(|l| l.1 == all[0].1) {
            let r = &self.reports.range;
            let mut b = r.empty();
            r.put(&mut b, FLAGS, 0, COMPLETE);
            r.put(&mut b, LAST, 0, self.lamps.len() as u32 - 1);
            CHANNELS.iter().zip(all[0].1).for_each(|(c, v)| r.put(&mut b, *c, 0, v));
            self.io.feature(&b)?;
        } else {
            let r = &self.reports.multi;
            let room = |usage| r.fields.iter().filter(|f| f.usage == usage).count();
            let size = CHANNELS.iter().map(|c| room(*c)).fold(room(LAMP_ID), usize::min);
            // Those that cannot be colored are left alone.
            let colored: Vec<_> = all.into_iter().filter(|l| l.2).collect();
            let parts = colored.chunks(size);
            let last = parts.len().saturating_sub(1);
            for (n, part) in parts.enumerate() {
                let mut b = r.empty();
                r.put(&mut b, LAMP_COUNT, 0, part.len() as u32);
                r.put(&mut b, FLAGS, 0, if n == last { COMPLETE } else { 0 });
                for (i, (id, channels, _)) in part.iter().enumerate() {
                    r.put(&mut b, LAMP_ID, i, *id as u32);
                    CHANNELS.iter().zip(channels).for_each(|(c, v)| r.put(&mut b, *c, i, *v));
                }
                self.io.feature(&b)?;
            }
        }
        self.io.pause(self.pause);
        Ok(())
    }

    fn send(&self, v: &Value, level: f64) -> Result<()> {
        let first = || color(&v["colors"][0]);
        let whole = |c| self.paint(&vec![c; self.lamps.len()], level);
        match v["effect"].as_str() {
            Some("default") => self.autonomous(true),
            Some("off") => whole([0; 3]),
            Some("static") => whole(first()?),
            Some("keys") if !self.keys.is_empty() => {
                let none = Map::new();
                let of_keys = match &v["keys"] {
                    Value::Object(m) => m,
                    Value::Null => &none,
                    _ => return invalid("expected one color per key"),
                };
                // The lights that are not of a key, such as a strip, follow the first color.
                let mut colors = vec![if v["colors"][0].is_null() { [0; 3] } else { first()? }; self.lamps.len()];
                for (l, c) in self.lamps.iter().zip(&mut colors) {
                    if l.key != 0 {
                        *c = [0; 3];
                    }
                }
                for (id, c) in of_keys {
                    let Some((k, _)) = self.keys.iter().find(|(k, _)| k.id.to_string() == *id) else { return invalid("unknown key") };
                    let c = color(c)?;
                    // The same key can have several.
                    self.lamps.iter().zip(&mut colors).filter(|(l, _)| l.key != 0 && keyboards::usages(k.id).contains(&l.key)).for_each(|(_, o)| *o = c);
                }
                self.paint(&colors, level)
            }
            _ => invalid("unknown effect"),
        }
    }
}

fn get(io: &impl Port, r: &Report) -> Result<Vec<u8>> {
    let mut b = r.empty();
    let n = io.get_feature(&mut b)?;
    if n < r.len || b[0] != r.id { Err(Error::Offline) } else { Ok(b) }
}

/// Each answer moves the device on to the next lamp, but some ask for each one.
fn lamp(io: &impl Port, reports: &Reports, id: u16) -> Result<Lamp> {
    let r = &reports.lamp;
    let ask = || {
        let mut b = reports.request.empty();
        reports.request.put(&mut b, LAMP_ID, 0, id as u32);
        io.feature(&b)
    };
    if id == 0 {
        ask()?;
    }
    let mut data = get(io, r)?;
    if r.get(&data, LAMP_ID) != id as u32 {
        ask()?;
        data = get(io, r)?;
        if r.get(&data, LAMP_ID) != id as u32 {
            return Err(Error::Rejected("its lights do not follow the standard".into()));
        }
    }
    Ok(Lamp {
        id,
        top: LEVELS.map(|l| r.get(&data, l)),
        programmable: r.field(PROGRAMMABLE, 0).is_none() || r.get(&data, PROGRAMMABLE) != 0,
        key: u8::try_from(r.get(&data, BINDING)).unwrap_or(0),
    })
}

impl<P: Port> Driver for Lamps<P> {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn category(&self) -> &'static str {
        self.category
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        get(&self.io, &self.reports.array)?;
        let e = |value, label, colors, keys| EffectOpt { value, label, colors, keys, ..Default::default() };
        let mut options = vec![e("off", "Off", 0, false), e("static", "Static", 1, false)];
        if !self.keys.is_empty() {
            options.push(e("keys", "Per key", 0, true));
        }
        options.push(e("default", "Default", 0, false));
        let keys = self.keys.iter().map(|k| k.0.clone()).collect();
        let s = |id, label: &str, kind, value, help| Setting { id, group: "Lighting", label: label.into(), kind, value, help };
        Ok(vec![
            s("effect", "Effect", Kind::Effect { options, keys }, self.last.clone().unwrap_or_default(), "If they do not change, turn off the dynamic lighting of Windows for this device: Settings, Personalization, Dynamic Lighting."),
            s("brightness", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, if self.last.is_some() { json!(self.level) } else { Value::Null }, "Sent along with the effect: choose one first."),
        ])
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match id {
            "effect" => {
                self.send(v, self.level)?;
                self.last = Some(v.clone());
            }
            "brightness" => {
                let level = number(v, 0.0, 100.0)?;
                let Some(last) = &self.last else { return invalid("choose an effect first: brightness is sent with it") };
                self.send(last, level)?;
                self.level = level;
            }
            _ => return invalid("unknown setting"),
        }
        Ok(())
    }
}

impl<P: Port> Drop for Lamps<P> {
    fn drop(&mut self) {
        if self.last.is_some() {
            let _ = self.autonomous(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    /// The one of ArduinoHidForWindows, whose channels are here with counts and ranges to the same effect.
    #[rustfmt::skip]
    const DESCRIPTOR: &[u8] = &[
        0x05, 0x59, 0x09, 0x01, 0xa1, 0x01,
        0x85, 1, 0x09, 0x02, 0xa1, 0x02, 0x09, 0x03, 0x15, 0, 0x27, 0xff, 0xff, 0, 0, 0x95, 1, 0x75, 16, 0xb1, 3,
            0x09, 0x04, 0x09, 0x05, 0x09, 0x06, 0x09, 0x07, 0x09, 0x08, 0x27, 0xff, 0xff, 0xff, 0x7f, 0x95, 5, 0x75, 32, 0xb1, 3, 0xc0,
        0x85, 2, 0x09, 0x20, 0xa1, 0x02, 0x09, 0x21, 0x27, 0xff, 0xff, 0, 0, 0x95, 1, 0x75, 16, 0xb1, 2, 0xc0,
        0x85, 3, 0x09, 0x22, 0xa1, 0x02, 0x09, 0x21, 0xb1, 2, 0x09, 0x23, 0x09, 0x24, 0x09, 0x25, 0x09, 0x27, 0x09, 0x26, 0x27, 0xff, 0xff, 0xff, 0x7f, 0x95, 5, 0x75, 32, 0xb1, 2,
            0x09, 0x28, 0x09, 0x29, 0x09, 0x2a, 0x09, 0x2b, 0x09, 0x2c, 0x09, 0x2d, 0x26, 0xff, 0, 0x95, 6, 0x75, 8, 0xb1, 2, 0xc0,
        0x85, 4, 0x09, 0x50, 0xa1, 0x02, 0x09, 0x03, 0x25, 8, 0x95, 1, 0xb1, 2, 0x09, 0x55, 0x25, 1, 0xb1, 2, 0x09, 0x21, 0x27, 0xff, 0xff, 0, 0, 0x95, 8, 0x75, 16, 0xb1, 2,
            0x26, 0xff, 0, 0x95, 4, 0x75, 8,
            0x19, 0x51, 0x29, 0x54, 0xb1, 2, 0x19, 0x51, 0x29, 0x54, 0xb1, 2, 0x19, 0x51, 0x29, 0x54, 0xb1, 2, 0x19, 0x51, 0x29, 0x54, 0xb1, 2,
            0x19, 0x51, 0x29, 0x54, 0xb1, 2, 0x19, 0x51, 0x29, 0x54, 0xb1, 2, 0x19, 0x51, 0x29, 0x54, 0xb1, 2, 0x19, 0x51, 0x29, 0x54, 0xb1, 2, 0xc0,
        0x85, 5, 0x09, 0x60, 0xa1, 0x02, 0x09, 0x55, 0x25, 1, 0x95, 1, 0xb1, 2, 0x09, 0x61, 0x09, 0x62, 0x27, 0xff, 0xff, 0, 0, 0x95, 2, 0x75, 16, 0xb1, 2,
            0x09, 0x51, 0x09, 0x52, 0x09, 0x53, 0x09, 0x54, 0x26, 0xff, 0, 0x95, 4, 0x75, 8, 0xb1, 2, 0xc0,
        0x85, 6, 0x09, 0x70, 0xa1, 0x02, 0x09, 0x71, 0x25, 1, 0x95, 1, 0xb1, 2, 0xc0,
        0xc0,
    ];

    /// Behaves like the example of the source: it moves on to the next lamp with each answer and shows nothing until a change is complete.
    #[derive(Default)]
    struct State {
        kind: u32,
        keys: Vec<u8>,
        next: usize,
        autonomous: bool,
        draft: Vec<[u8; 4]>,
        shown: Vec<[u8; 4]>,
        sent: Vec<Vec<u8>>,
        stuck: bool,
        off: bool,
    }

    #[derive(Clone)]
    struct Fake(Rc<RefCell<State>>);

    impl Port for Fake {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
        fn feature(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            s.sent.push(d.to_vec());
            let id = |at: usize| u16::from_le_bytes([d[at], d[at + 1]]) as usize;
            let count = s.keys.len();
            match (d[0], d.len()) {
                (2, 3) => s.next = if id(1) < count { id(1) } else { 0 },
                (4, 51) => (0..d[1] as usize).for_each(|i| s.draft[id(3 + 2 * i)] = d[19 + 4 * i..][..4].try_into().unwrap()),
                (5, 10) if id(2) <= id(4) && id(4) < count => s.draft[id(2)..=id(4)].fill(d[6..].try_into().unwrap()),
                (6, 2) => s.autonomous = d[1] == 1,
                _ => panic!("{d:02x?}"),
            }
            if (d[0] == 4 && d[2] == 1) || (d[0] == 5 && d[1] == 1) {
                s.shown = s.draft.clone();
            }
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let s = &mut *self.0.borrow_mut();
            if s.off {
                return Ok(0);
            }
            let out = match b[0] {
                1 => [&[1][..], &(s.keys.len() as u16).to_le_bytes(), &[0; 12], &s.kind.to_le_bytes(), &33_000u32.to_le_bytes()].concat(),
                3 => {
                    let lamp = s.next;
                    if !s.stuck {
                        s.next = (lamp + 1) % s.keys.len();
                    }
                    [&[3][..], &(lamp as u16).to_le_bytes(), &[0; 20], &[255, 255, 127, 1, 1, s.keys[lamp]]].concat()
                }
                r => panic!("{r}"),
            };
            assert_eq!(b.len(), out.len());
            b.copy_from_slice(&out);
            Ok(out.len())
        }
    }

    fn fake(kind: u32, keys: &[u8]) -> Fake {
        Fake(Rc::new(RefCell::new(State { kind, keys: keys.into(), autonomous: true, draft: vec![[0; 4]; keys.len()], shown: vec![[0; 4]; keys.len()], ..Default::default() })))
    }

    fn lamps(f: &Fake) -> Result<Lamps<Fake>> {
        Lamps::new(f.clone(), DESCRIPTOR, "test".into(), "")
    }

    #[test]
    fn descriptor() {
        let r = Reports::new(DESCRIPTOR).unwrap();
        assert_eq!([&r.array, &r.request, &r.lamp, &r.multi, &r.range, &r.control].map(|r| (r.id, r.len)), [(1, 23), (2, 3), (3, 29), (4, 51), (5, 10), (6, 2)]);
        assert_eq!((r.multi.field(LAMP_ID, 7).unwrap().at, r.multi.field(0x54, 7).unwrap().at), (17, 50));
        // Cut short anywhere, it is not one, and it does not bring anything down.
        for n in 0..DESCRIPTOR.len() - 3 {
            assert!(Reports::new(&DESCRIPTOR[..n]).is_none(), "{n}");
        }
        // Fields of no size, over and over: nothing piles up.
        let none = [&[0x05, 0x59, 0x85, 1, 0x75, 0, 0x96, 0, 0x10][..], &[0x09, 0x71, 0xb1, 2].repeat(1000), &[0x19, 0, 0x2a, 0xff, 0xff].repeat(1000)].concat();
        assert!(reports(&none).is_empty());
        // Fields that do not take whole bytes, and sizes that no report has.
        assert!(reports(&[0x05, 0x59, 0x85, 1, 0x75, 1, 0x95, 1, 0x09, 0x71, 0xb1, 2]).is_empty());
        assert!(reports(&[0x05, 0x59, 0x85, 1, 0x77, 255, 255, 255, 255, 0x97, 255, 255, 255, 255, 0x1b, 0, 0, 0, 0, 0x2b, 255, 255, 255, 255, 0xb1, 2]).is_empty());
    }

    #[test]
    fn one_color() {
        let f = fake(2, &[0; 3]);
        let mut d = lamps(&f).unwrap();
        assert_eq!((d.category(), d.name().as_str(), d.pause), ("mouse", "Mouse with dynamic lighting", 33));
        let s = d.read().unwrap();
        let Kind::Effect { options, keys } = &s[0].kind else { panic!() };
        assert!(options.iter().map(|o| o.value).eq(["off", "static", "default"]) && keys.is_empty() && s[0].value.is_null());
        assert!(d.write("brightness", &json!(50)).is_err());
        f.0.borrow_mut().sent.clear();
        d.write("effect", &json!({ "effect": "static", "colors": ["#ff8000"] })).unwrap();
        assert_eq!(f.0.borrow().sent, [vec![6, 0], vec![5, 1, 0, 0, 2, 0, 255, 128, 0, 1]]);
        d.write("brightness", &json!(50)).unwrap();
        assert_eq!(f.0.borrow().shown[2], [128, 64, 0, 1]);
        assert_eq!(d.read().unwrap()[1].value, json!(50.0));
        d.write("effect", &json!({ "effect": "off" })).unwrap();
        assert!(f.0.borrow().shown.iter().all(|c| c[..3] == [0; 3]) && !f.0.borrow().autonomous);
        for bad in [json!({ "effect": "static" }), json!({ "effect": "keys", "keys": {} }), json!({ "effect": "wave" }), json!(null)] {
            f.0.borrow_mut().sent.clear();
            assert!(d.write("effect", &bad).is_err() && f.0.borrow().sent.is_empty(), "{bad}");
        }
        d.write("effect", &json!({ "effect": "default" })).unwrap();
        assert!(f.0.borrow().autonomous);
        d.write("effect", &json!({ "effect": "off" })).unwrap();
        drop(d);
        assert!(f.0.borrow().autonomous);
    }

    #[test]
    fn color_per_key() {
        // Letters A to J, two lights under the space bar and one of no key.
        let f = fake(1, &[4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 0x2c, 0x2c, 0]);
        let mut d = lamps(&f).unwrap();
        assert_eq!(d.keys.len(), 11);
        let id = |d: &Lamps<Fake>, label: &str| d.keys.iter().find(|k| k.0.label == label).unwrap().0.id.to_string();
        let (a, space) = (id(&d, "A"), id(&d, "Space"));
        f.0.borrow_mut().sent.clear();
        d.write("effect", &json!({ "effect": "keys", "colors": ["#00ff00"], "keys": { a: "#ff0000", space: "#0000ff" } })).unwrap();
        let s = f.0.borrow();
        assert_eq!((s.shown[0], s.shown[1], s.shown[10], s.shown[11], s.shown[12]), ([255, 0, 0, 1], [0, 0, 0, 1], [0, 0, 127, 1], [0, 0, 127, 1], [0, 255, 0, 1]));
        // Eight at a time, and only the last one completes the change.
        assert_eq!(s.sent[1..].iter().map(|b| b[..3].to_vec()).collect::<Vec<_>>(), [vec![4, 8, 0], vec![4, 5, 1]]);
        drop(s);
        assert!(d.write("effect", &json!({ "effect": "keys", "keys": { "250": "#ff0000" } })).is_err());
    }

    #[test]
    fn only_what_follows_the_standard() {
        assert!(lamps(&fake(7, &[0])).is_err() && lamps(&fake(1, &[])).is_err());
        let f = fake(1, &[4, 5]);
        f.0.borrow_mut().stuck = true;
        // It does not move on by itself: each lamp is asked for.
        assert_eq!(lamps(&f).unwrap().lamps.iter().map(|l| l.key).collect::<Vec<_>>(), [4, 5]);
        let mut d = lamps(&f).unwrap();
        f.0.borrow_mut().off = true;
        assert_eq!(d.read().unwrap_err(), Error::Offline);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut lamps(&fake(1, &[4, 5])).unwrap(), &[]);
    }
}
