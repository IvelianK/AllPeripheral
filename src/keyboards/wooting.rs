// SPDX-FileCopyrightText: 2026 The Hubless contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the original's MIT license: THIRD_PARTY.md.
//! Wooting with ARM firmware: profiles, actuation, Rapid Trigger and brightness. Protocol follows Hubless (MIT).
//!
//! Commands are 8-byte feature reports and settings are protobuf: unknown data is written back untouched.

use super::*;

const VID: u16 = 0x31e3;
/// Models with the older processor lack this page.
const PAGE: u16 = 0xff55;
const RAM: u8 = 0;

mod cmd {
    pub const SAVE_RGB: u8 = 8;
    pub const CURRENT_PROFILE: u8 = 11;
    pub const ACTIVATE: u8 = 23;
    pub const RGB_ROWS: [u8; 2] = [35, 36];
    pub const RELOAD: u8 = 38;
    pub const PROFILE: u8 = 39;
    pub const RGB_CORE: u8 = 50;
    pub const METADATA: u8 = 55;
    pub const RT_KEYS: u8 = 61;
}
mod report {
    pub const RGB_ROWS: [u8; 2] = [0x0e, 0x0f];
    pub const PROFILE: u8 = 0x11;
    pub const RGB_CORE: u8 = 0x16;
    pub const RT_KEYS: u8 = 0x1d;
}
/// ID and size of the output reports.
const SIZES: [(u8, usize); 6] = [(1, 32), (2, 62), (3, 254), (4, 510), (5, 1022), (6, 2046)];

macro_rules! ids {
    ($($slot:literal)*) => {
        [$([concat!("actuation_", $slot), concat!("rapid_trigger_", $slot), concat!("rt_press_", $slot), concat!("rt_release_", $slot), concat!("rt_continuous_", $slot), concat!("tachyon_", $slot), concat!("brightness_", $slot)]),*]
    };
}
/// One ID per profile, so what was saved for one is never written to another.
const IDS: [[&str; 7]; 4] = ids!(1 2 3 4);

#[derive(Clone, Debug, PartialEq)]
enum Data {
    Num(u64),
    Bytes(Vec<u8>),
}
type Msg = Vec<(u64, Data)>;

fn broken<T>() -> Result<T> {
    Err(Error::Rejected("unknown response".into()))
}

fn varint(b: &mut &[u8]) -> Result<u64> {
    let mut v = 0;
    for shift in (0..63).step_by(7) {
        let Some((x, rest)) = b.split_first() else { return broken() };
        *b = rest;
        v |= ((x & 0x7f) as u64) << shift;
        if x & 0x80 == 0 {
            return Ok(v);
        }
    }
    broken()
}

fn decode(mut b: &[u8]) -> Result<Msg> {
    let mut out = vec![];
    while !b.is_empty() {
        let key = varint(&mut b)?;
        out.push((key >> 3, match key & 7 {
            0 => Data::Num(varint(&mut b)?),
            2 => {
                let n = varint(&mut b)?;
                let Some((data, rest)) = usize::try_from(n).ok().and_then(|n| b.split_at_checked(n)) else { return broken() };
                b = rest;
                Data::Bytes(data.to_vec())
            }
            _ => return broken(),
        }));
    }
    Ok(out)
}

fn encode(m: &Msg) -> Vec<u8> {
    fn put(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push(v as u8 | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }
    let mut out = vec![];
    for (f, d) in m {
        match d {
            Data::Num(v) => {
                put(&mut out, f << 3);
                put(&mut out, *v);
            }
            Data::Bytes(b) => {
                put(&mut out, f << 3 | 2);
                put(&mut out, b.len() as u64);
                out.extend(b);
            }
        }
    }
    out
}

fn num(m: &Msg, field: u64) -> Option<u64> {
    m.iter().find_map(|(f, d)| match d {
        Data::Num(v) if *f == field => Some(*v),
        _ => None,
    })
}

fn sub(m: &Msg, field: u64) -> Option<&[u8]> {
    m.iter().find_map(|(f, d)| match d {
        Data::Bytes(b) if *f == field => Some(&b[..]),
        _ => None,
    })
}

fn set(m: &mut Msg, field: u64, d: Data) {
    match m.iter_mut().find(|(f, _)| *f == field) {
        Some(x) => x.1 = d,
        None => m.push((field, d)),
    }
    m.sort_by_key(|(f, _)| *f);
}

/// Edits the message in field 1, where the settings live, and leaves the rest alone.
fn edit(raw: &[u8], f: impl FnOnce(&mut Msg)) -> Result<Vec<u8>> {
    let mut top = decode(raw)?;
    let Some(inner) = sub(&top, 1) else { return broken() };
    let mut m = decode(inner)?;
    f(&mut m);
    set(&mut top, 1, Data::Bytes(encode(&m)));
    Ok(encode(&top))
}

fn to_code(mm: f64) -> u64 {
    0x4000 | (mm / 4.0 * 16383.0).round() as u64
}

fn to_mm(code: u64) -> f64 {
    ((code & 0x3fff) as f64 / 16383.0 * 400.0).round() / 100.0
}

#[derive(Debug, PartialEq)]
struct Travel {
    actuation: f64,
    rapid: bool,
    press: f64,
    release: f64,
    continuous: bool,
    tachyon: bool,
}

impl Travel {
    fn parse(raw: &[u8]) -> Result<Self> {
        let top = decode(raw)?;
        let Some(inner) = sub(&top, 1) else { return broken() };
        let m = decode(inner)?;
        let mm = |f, default: f64| num(&m, f).map_or(default, to_mm);
        let press = mm(4, 0.15);
        Ok(Travel { actuation: mm(1, 2.0), rapid: num(&m, 3) == Some(1), press, release: mm(8, press), continuous: num(&m, 7) == Some(0), tachyon: num(&m, 5) == Some(1) })
    }
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    ((d.vendor_id(), d.usage_page()) == (VID, PAGE)).then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let name = d.product_string().map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Wooting keyboard").to_string();
    // The last digit changes with the kind of gamepad it emulates.
    Ok(vec![Box::new(Wooting { io: d.open_device(api).map_err(io)?, pid: d.product_id() & 0xfff0, name })])
}

#[cfg(test)]
pub fn fake(io: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Wooting { io, pid: 0, name: String::new() })
}

struct Wooting<P: Port> {
    io: P,
    pid: u16,
    name: String,
}

impl<P: Port> Wooting<P> {
    fn command(&self, id: u8, slot: u8) -> Result<Vec<u8>> {
        drain(&self.io)?;
        self.io.feature(&[1, 0xd1, 0xda, id, slot, 0, 0, 0])?;
        let mut b = vec![0; 2048];
        // Other notifications arrive on the same interface.
        for _ in 0..32 {
            let n = self.io.read(&mut b, 1500)?.min(b.len());
            match &b[..n] {
                [] => return Err(Error::Offline),
                [_, 0xd1, 0xda, echo, status, lo, hi, data @ ..] if *echo == id => {
                    if *status != 0x88 {
                        return Err(Error::Rejected(format!("the keyboard rejected command {id}: {status:#04x}")));
                    }
                    return data.get(..u16::from_le_bytes([*lo, *hi]) as usize).map_or_else(broken, |d| Ok(d.to_vec()));
                }
                _ => {}
            }
        }
        Err(Error::Offline)
    }

    fn send(&self, kind: u8, flags: u8, data: &[u8]) -> Result<()> {
        let [lo, hi] = (data.len() as u16).to_le_bytes();
        let body = [&[0xd1, 0xda, kind, flags, lo, hi], data].concat();
        let Some((id, size)) = SIZES.iter().find(|(_, s)| *s >= body.len()) else { return invalid("the settings do not fit in a report") };
        self.io.write(&packet(size + 1, &[(0, &[*id]), (1, &body)]))
    }

    fn slot(&self) -> Result<u8> {
        match self.command(cmd::CURRENT_PROFILE, 0)?[..] {
            [s, ..] if (s as usize) < IDS.len() => Ok(s),
            _ => broken(),
        }
    }

    /// Changes go to the live memory and to the profile's.
    fn store_travel(&self, slot: u8, data: &[u8]) -> Result<()> {
        let keys = self.command(cmd::RT_KEYS, slot)?;
        for flags in [RAM, slot << 1 | 1] {
            // The key list goes before each profile, as the original does.
            self.send(report::RT_KEYS, flags, &keys)?;
            self.send(report::PROFILE, flags, data)?;
        }
        self.io.pause(25);
        Ok(())
    }

    /// All lighting memory gets saved, so it has to be filled completely first.
    fn store_brightness(&self, slot: u8, level: u8) -> Result<()> {
        let core = edit(&self.command(cmd::RGB_CORE, slot)?, |m| set(m, 1, Data::Num(level as u64)))?;
        let rows = [self.command(cmd::RGB_ROWS[0], slot)?, self.command(cmd::RGB_ROWS[1], slot)?];
        for (kind, data) in report::RGB_ROWS.iter().zip(&rows) {
            self.send(*kind, RAM, data)?;
        }
        self.send(report::RGB_CORE, RAM, &core)?;
        self.command(cmd::SAVE_RGB, slot)?;
        self.io.pause(25);
        Ok(())
    }
}

fn millimetres(v: &Value) -> Result<f64> {
    let n = number(v, 0.1, 4.0)?;
    if ((n * 100.0).round() - n * 100.0).abs() > 1e-6 { invalid("at most two decimals") } else { Ok(n) }
}

impl<P: Port> Driver for Wooting<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.pid)
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }
    fn stored(&self, _id: &str) -> bool {
        true
    }
    fn reloads(&self, id: &str) -> bool {
        id == "profile"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let slot = self.slot()?;
        let mut profiles = vec![];
        for s in 0..IDS.len() as u8 {
            let name = match self.command(cmd::METADATA, s) {
                Ok(b) if !b.is_empty() => sub(&decode(&b)?, 1).map(|n| String::from_utf8_lossy(n).trim().to_string()),
                Ok(_) | Err(Error::Rejected(_)) if s != slot => continue,
                Ok(_) | Err(Error::Rejected(_)) => None,
                Err(e) => return Err(e),
            };
            profiles.push(opt(s, name.filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Profile {}", s + 1))));
        }
        let t = Travel::parse(&self.command(cmd::PROFILE, slot)?)?;
        let core = decode(&self.command(cmd::RGB_CORE, slot)?)?;
        let level = num(&decode(sub(&core, 1).unwrap_or_default())?, 1).unwrap_or(255).min(255);
        let [actuation, rapid, press, release, continuous, tachyon, bright] = IDS[slot as usize];
        let mm = || Kind::Range { min: 0.1, max: 4.0, step: 0.05, unit: "mm" };
        let s = |id, group, label: &str, kind, value, help| Setting { id, group, label: label.into(), kind, value, help };
        Ok(vec![
            s("profile", "Profile", "Profile", Kind::Choice { options: profiles }, json!(slot), "Everything else is saved to the selected profile."),
            s(actuation, "Keys", "Actuation", mm(), json!(t.actuation), "Keys with their own value keep it."),
            s(rapid, "Keys", "Rapid Trigger", Kind::Toggle, json!(t.rapid), ""),
            s(press, "Keys", "Rapid Trigger on press", mm(), json!(t.press), ""),
            s(release, "Keys", "Rapid Trigger on release", mm(), json!(t.release), ""),
            s(continuous, "Keys", "Continuous Rapid Trigger", Kind::Toggle, json!(t.continuous), "Stays active until the key is fully released."),
            s(tachyon, "Keys", "Tachyon mode", Kind::Toggle, json!(t.tachyon), "Lower latency in exchange for simpler lighting effects."),
            s(bright, "Lighting", "Brightness", Kind::Range { min: 0.0, max: 255.0, step: 1.0, unit: "" }, json!(level), ""),
        ])
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if id == "profile" {
            let slot = whole(v, 0, IDS.len() as u8 - 1)?;
            if self.command(cmd::METADATA, slot)?.is_empty() {
                return invalid("that profile does not exist");
            }
            for order in [cmd::ACTIVATE, cmd::RELOAD] {
                self.command(order, slot)?;
                self.io.pause(100);
            }
            return Ok(());
        }
        let Some((slot, n)) = IDS.iter().enumerate().find_map(|(s, ids)| ids.iter().position(|i| *i == id).map(|n| (s as u8, n))) else { return invalid("unknown setting") };
        let on = || v.as_bool().map_or_else(|| invalid("expected true or false"), |b| Ok(b as u64));
        let changes = match n {
            0 => vec![(1, to_code(millimetres(v)?))],
            1 => vec![(3, on()?)],
            2 => vec![(4, to_code(millimetres(v)?))],
            3 => vec![(8, to_code(millimetres(v)?))],
            4 => vec![(7, 1 - on()?)],
            5 => vec![(5, on()?), (9, on()?)],
            _ => vec![(1, whole(v, 0, 255)? as u64)],
        };
        if self.slot()? != slot {
            return invalid("that profile is not the active one");
        }
        if n == 6 {
            return self.store_brightness(slot, changes[0].1 as u8);
        }
        let old = self.command(cmd::PROFILE, slot)?;
        let now = Travel::parse(&old)?;
        let data = edit(&old, |m| {
            // The firmware needs every field: missing ones get the value they are read as.
            let full = [(1, to_code(now.actuation)), (2, 1), (3, now.rapid as u64), (4, to_code(now.press)), (5, now.tachyon as u64), (6, 2), (7, !now.continuous as u64), (9, now.tachyon as u64)];
            for (f, v) in full {
                if num(m, f).is_none() {
                    set(m, f, Data::Num(v));
                }
            }
            for (f, v) in changes {
                set(m, f, Data::Num(v));
            }
        })?;
        self.store_travel(slot, &data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap, rc::Rc};

    #[derive(Default)]
    struct State {
        flash: HashMap<(u8, u8), Vec<u8>>,
        slot: u8,
        inbox: Vec<Vec<u8>>,
        reports: Vec<Vec<u8>>,
        orders: Vec<[u8; 8]>,
    }

    /// Fake firmware: answers reads from each profile's memory and stores what it receives there.
    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<State>>);

    impl Port for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            let mut s = self.0.borrow_mut();
            assert!(SIZES.contains(&(b[0], b.len() - 1)) && b[1..3] == [0xd1, 0xda]);
            s.reports.push(b.to_vec());
            let data = b[7..7 + u16::from_le_bytes([b[5], b[6]]) as usize].to_vec();
            let read = [(0x0e, 35), (0x0f, 36), (0x11, 39), (0x16, 50), (0x1d, 61)].iter().find(|(k, _)| *k == b[3]).unwrap().1;
            let slot = if b[4] == RAM { 0xff } else { b[4] >> 1 };
            s.flash.insert((read, slot), data);
            Ok(())
        }
        fn feature(&self, b: &[u8]) -> Result<()> {
            let mut s = self.0.borrow_mut();
            s.orders.push(b.try_into().unwrap());
            let (id, slot) = (b[3], b[4]);
            let data = match id {
                cmd::CURRENT_PROFILE => vec![s.slot],
                cmd::ACTIVATE => {
                    s.slot = slot;
                    vec![]
                }
                cmd::SAVE_RGB => {
                    for c in [35, 36, 50] {
                        let ram = s.flash[&(c, 0xff)].clone();
                        s.flash.insert((c, slot), ram);
                    }
                    vec![]
                }
                _ => s.flash.get(&(id, slot)).cloned().unwrap_or_default(),
            };
            let [lo, hi] = (data.len() as u16).to_le_bytes();
            let reply = [&[2, 0xd1, 0xda, id, 0x88, lo, hi], &data[..], &[0; 9]].concat();
            s.inbox = vec![reply, vec![9; 20], vec![1]];
            Ok(())
        }
        fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms == 0 { vec![] } else { self.0.borrow_mut().inbox.pop().unwrap_or_default() };
            buf[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    /// Profile with an unknown field, 42, and lights with an effect.
    fn keyboard() -> (Wooting<Fake>, Fake) {
        let f = Fake::default();
        let profile = encode(&vec![(1, Data::Bytes(encode(&vec![(1, Data::Num(0x5800)), (3, Data::Num(1)), (42, Data::Num(300))]))), (7, Data::Bytes(vec![1, 2]))]);
        let core = encode(&vec![(1, Data::Bytes(vec![8, 0x80, 1])), (4, Data::Bytes(vec![10, 1, 5]))]);
        let mut s = f.0.borrow_mut();
        for slot in 0..2 {
            s.flash.extend([((39, slot), profile.clone()), ((50, slot), core.clone()), ((35, slot), vec![10, 0]), ((36, slot), vec![10, 1, 7]), ((61, slot), vec![10, 1, 9])]);
        }
        s.flash.insert((55, 0), b"\x0a\x04Game".to_vec());
        s.flash.insert((55, 1), b"\x10\x01".to_vec());
        drop(s);
        (Wooting { io: f.clone(), pid: 0x1310, name: "x".into() }, f)
    }

    fn values(k: &mut Wooting<Fake>) -> Vec<(&'static str, Value)> {
        k.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect()
    }

    #[test]
    fn travel() {
        assert_eq!((to_code(1.5), to_code(4.0), to_mm(0x6020)), (0x5800, 0x7fff, 2.01));
        for n in 10..=400 {
            assert_eq!(to_mm(to_code(n as f64 / 100.0)), n as f64 / 100.0);
        }
    }

    #[test]
    fn protobuf() {
        for b in [&[8][..], &[0x80], &[10, 5, 1], &[9, 0], &[0xff; 12], &[10, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f]] {
            assert!(decode(b).is_err(), "{b:x?}");
        }
        let m = vec![(1, Data::Num(300)), (300, Data::Bytes(vec![0; 200]))];
        assert_eq!(encode(&m)[..3], [8, 0xac, 2]);
        assert_eq!(decode(&encode(&m)), Ok(m));
        assert!(edit(&[8, 1], |_| ()).is_err());
    }

    #[test]
    fn read_and_write() {
        let (mut k, f) = keyboard();
        let v = values(&mut k);
        assert_eq!(v, [("profile", json!(0)), ("actuation_1", json!(1.5)), ("rapid_trigger_1", json!(true)), ("rt_press_1", json!(0.15)), ("rt_release_1", json!(0.15)), ("rt_continuous_1", json!(false)), ("tachyon_1", json!(false)), ("brightness_1", json!(128))]);
        let Kind::Choice { options } = &k.read().unwrap()[0].kind else { panic!() };
        assert_eq!(options.iter().map(|o| &o.label[..]).collect::<Vec<_>>(), ["Game", "Profile 2"]);
        assert_eq!(f.0.borrow().orders[0], [1, 0xd1, 0xda, 11, 0, 0, 0, 0]);

        k.write("actuation_1", &json!(0.8)).unwrap();
        let s = f.0.borrow();
        // Key list and profile, live and in profile 0's memory.
        assert_eq!(s.reports.iter().map(|r| (r[3], r[4])).collect::<Vec<_>>(), [(0x1d, 0), (0x11, 0), (0x1d, 1), (0x11, 1)]);
        assert_eq!(s.reports[0][..10], [1, 0xd1, 0xda, 0x1d, 0, 3, 0, 10, 1, 9]);
        let top = decode(&s.flash[&(39, 0)]).unwrap();
        let m = decode(sub(&top, 1).unwrap()).unwrap();
        assert_eq!((num(&m, 1), num(&m, 42), sub(&top, 7)), (Some(0x4ccd), Some(300), Some(&[1, 2][..])));
        assert_eq!([2, 3, 4, 5, 6, 7, 8, 9].map(|f| num(&m, f)), [Some(1), Some(1), Some(to_code(0.15)), Some(0), Some(2), Some(1), None, Some(0)]);
        drop(s);

        for (id, v) in [("rapid_trigger_1", json!(false)), ("rt_press_1", json!(0.3)), ("rt_release_1", json!(4)), ("rt_continuous_1", json!(true)), ("tachyon_1", json!(true)), ("brightness_1", json!(0))] {
            k.write(id, &v).unwrap();
            let got = values(&mut k).into_iter().find(|s| s.0 == id).unwrap().1;
            assert_eq!((got.as_f64(), got.as_bool()), (v.as_f64(), v.as_bool()), "{id}");
        }
        assert_eq!(sub(&decode(&f.0.borrow().flash[&(50, 0)]).unwrap(), 4), Some(&[10, 1, 5][..]), "the effect is kept");

        k.write("profile", &json!(1)).unwrap();
        assert_eq!(values(&mut k)[1], ("actuation_2", json!(1.5)));
    }

    #[test]
    fn invalid_input() {
        let (mut k, f) = keyboard();
        for (id, v) in [("actuation_1", json!(0)), ("actuation_1", json!(4.01)), ("rt_press_1", json!(0.123)), ("rapid_trigger_1", json!(1)), ("brightness_1", json!(256)), ("profile", json!(2)), ("profile", json!(4)), ("profile", json!(null)), ("actuation_2", json!(1)), ("x", json!(1))] {
            assert!(matches!(k.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert!(f.0.borrow().reports.is_empty());
        f.0.borrow_mut().flash.insert((39, 0), vec![]);
        assert!(k.write("actuation_1", &json!(1)).is_err() && f.0.borrow().reports.is_empty(), "nothing is written without a profile to keep");
    }

    #[test]
    fn odd_replies() {
        struct Raw(Vec<u8>);
        impl Port for Raw {
            fn write(&self, _: &[u8]) -> Result<()> {
                Ok(())
            }
            fn feature(&self, _: &[u8]) -> Result<()> {
                Ok(())
            }
            fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
                let n = if ms == 0 { 0 } else { self.0.len() };
                buf[..n].copy_from_slice(&self.0[..n]);
                Ok(n)
            }
            fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
                Ok(0)
            }
            fn pause(&self, _: u64) {}
        }
        for r in [vec![], vec![2, 0xd1, 0xda, 11], vec![2, 0xd1, 0xda, 11, 0x88, 9, 0, 1], vec![2, 0xd1, 0xda, 11, 0x88, 1, 0, 9], vec![2, 0xd1, 0xda, 11, 0x88, 0, 0], vec![2, 0xd1, 0xda, 11, 0x11, 1, 0, 0], vec![2, 0xd1, 0xda, 12, 0x88, 1, 0, 0]] {
            let k = Wooting { io: Raw(r), pid: 0, name: String::new() };
            assert!(k.slot().is_err());
        }
    }
}
