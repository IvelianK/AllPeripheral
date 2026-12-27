// SPDX-FileCopyrightText: 2023-2026 Nikola Jurkovic
// SPDX-FileCopyrightText: 2026 Emlynix s.r.o.
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Corsair "Bragi" keyboards: polling rate, brightness, game mode and battery. The protocol is the one of the mice.
//!
//! The keyboard stays in hardware mode, with the lights and functions it keeps. In software mode, where the originals change
//! functions and effects, a program has to do the work of every key and keep running.

use super::*;

pub struct Model {
    pid: u16,
    name: &'static str,
    /// Bytes of each report.
    size: usize,
}

const fn m(pid: u16, name: &'static str, size: usize) -> Model {
    Model { pid, name, size }
}

const MODELS: [Model; 33] = [
    m(0x1b6e, "Corsair K57 RGB Wireless", 64),
    m(0x1b73, "Corsair K70 RGB TKL", 1024),
    m(0x1b7c, "Corsair K100 RGB", 1024),
    m(0x1b7d, "Corsair K100 RGB", 1024),
    m(0x1b89, "Corsair K95 RGB PLATINUM XT", 64),
    m(0x1ba0, "Corsair K60 RGB PRO", 64),
    m(0x1ba4, "Corsair K55 RGB PRO", 64),
    m(0x1bab, "Corsair K100 AIR Wireless", 1024),
    m(0x1bad, "Corsair K60 RGB PRO Low Profile", 64),
    m(0x1baf, "Corsair K65 RGB MINI", 1024),
    m(0x1bb3, "Corsair K70 PRO", 1024),
    m(0x1bb6, "Corsair K70 PRO MINI Wireless", 1024),
    m(0x1bb9, "Corsair K70 RGB TKL Champion Series", 1024),
    m(0x1bc0, "Corsair K70 MAX", 128),
    m(0x1bc3, "Corsair K65 RGB MINI", 1024),
    m(0x1bc4, "Corsair K70 PRO", 128),
    m(0x1bc5, "Corsair K100 RGB", 1024),
    m(0x1bcf, "Corsair K65 RGB MINI", 1024),
    m(0x1bd3, "Corsair K70 PRO MINI Wireless", 1024),
    m(0x1bd4, "Corsair K70 PRO", 1024),
    m(0x1bd7, "Corsair K65 PRO MINI", 128),
    m(0x1bfd, "Corsair K70 CORE RGB", 64),
    m(0x1bfe, "Corsair K55 CORE RGB", 64),
    m(0x1bff, "Corsair K70 CORE RGB", 64),
    m(0x2b01, "Corsair K70 CORE RGB TKL", 64),
    m(0x2b02, "Corsair K70 CORE RGB TKL Wireless", 64),
    m(0x2b04, "Corsair MAKR 75", 512),
    m(0x2b05, "Corsair K55 CORE RGB", 64),
    m(0x2b0a, "Corsair K70 CORE RGB", 64),
    m(0x2b10, "Corsair K65 PLUS Wireless", 64),
    m(0x2b11, "Corsair K65 PLUS Wireless", 64),
    m(0x2b14, "Corsair K70 PRO TKL", 256),
    m(0x2b20, "Corsair K55 CORE RGB TKL", 64),
];

const VID: u16 = 0x1b1c;
const SET: u8 = 1;
const GET: u8 = 2;
mod property {
    pub const RATE: u8 = 1;
    pub const BRIGHTNESS: u8 = 2;
    pub const BATTERY: u8 = 0x0f;
    pub const CHARGING: u8 = 0x10;
    pub const GAME: u8 = 0x45;
    pub const LOCKS: u8 = 0x4a;
}
const RATE: &str = "bragi_rate";
const BRIGHTNESS: &str = "bragi_brightness";
const GAME: &str = "bragi_game";
/// What the game mode blocks, with its bit.
const LOCKS: [(&str, &str, u8); 4] = [("bragi_win_lock", "Lock the Windows key", 1), ("bragi_alt_tab", "Lock Alt+Tab", 2), ("bragi_alt_f4", "Lock Alt+F4", 4), ("bragi_shift_tab", "Lock Shift+Tab", 8)];
/// The code is the position, from 1.
const RATES: [&str; 7] = ["125 Hz", "250 Hz", "500 Hz", "1000 Hz", "2000 Hz", "4000 Hz", "8000 Hz"];

fn model(d: &DeviceInfo) -> Option<&'static Model> {
    MODELS.iter().find(|m| (VID, m.pid) == (d.vendor_id(), d.product_id()) && fits((1, 0xff42, 0), (d.interface_number(), d.usage_page(), d.usage())))
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    model(d).map(|_| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = model(d).ok_or(Error::Offline)?;
    Ok(vec![Box::new(Bragi { io: crate::device::open(api, d).map_err(io)?, model })])
}

#[cfg(test)]
pub fn count() -> usize {
    MODELS.len()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    MODELS.iter().map(|m| (VID, m.pid, m.name.into(), if m.name.contains("Wireless") || m.pid == 0x2b04 { vec!["rate", "game", "battery"] } else { vec!["rate", "game"] }))
}

#[cfg(test)]
pub fn fake(i: usize, io: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Bragi { io, model: &MODELS[i] })
}

struct Bragi<P: Port> {
    io: P,
    model: &'static Model,
}

impl<P: Port> Bragi<P> {
    /// `None` if the keyboard does not have that property.
    fn call(&self, cmd: u8, prop: u8, value: u16) -> Result<Option<u32>> {
        let [a, b] = value.to_le_bytes();
        drain(&self.io)?;
        self.io.write(&packet(self.model.size + 1, &[(1, &[8, cmd, prop, 0, a, b])]))?;
        let mut r = vec![0; self.model.size + 1];
        // Notices of pressed keys arrive in between, and start with another number.
        for _ in 0..16 {
            match self.io.read(&mut r, 700)? {
                0 => break,
                7.. if r[..2] == [0, cmd] => return Ok((r[2] == 0).then(|| u32::from_le_bytes([r[3], r[4], r[5], r[6]]))),
                _ => {}
            }
        }
        Err(Error::Offline)
    }

    fn get(&self, prop: u8) -> Result<Option<u32>> {
        self.call(GET, prop, 0)
    }

    fn put(&self, prop: u8, value: u16) -> Result<()> {
        self.call(SET, prop, value)?.map(drop).ok_or(Error::Rejected("the keyboard does not support the change".into()))
    }
}

impl<P: Port> Driver for Bragi<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.model.pid)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = vec![];
        let mut s = |id, group, label: &str, kind, value| out.push(Setting { id, group, label: label.into(), kind, value, help: "" });
        // The source gives those with the shortest reports 1000 Hz at most.
        if let Some(now) = self.get(property::RATE)? {
            let top = if self.model.size > 64 { RATES.len() } else { 4 };
            let value = if (1..=top as u32).contains(&now) { json!(now) } else { Value::Null };
            s(RATE, "Performance", "Polling rate", Kind::Choice { options: (1u8..).zip(&RATES[..top]).map(|(n, l)| opt(n, *l)).collect() }, value);
        }
        if let Some(now @ 0..=1000) = self.get(property::BRIGHTNESS)? {
            s(BRIGHTNESS, "Lighting", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, json!((now as f64 / 10.0).round()));
        }
        if let (Some(on @ 0..=1), Some(locks @ 0..=0x0f)) = (self.get(property::GAME)?, self.get(property::LOCKS)?) {
            s(GAME, "Performance", "Game mode", Kind::Toggle, json!(on == 1));
            for (id, label, bit) in LOCKS {
                s(id, "Performance", label, Kind::Toggle, json!(locks & bit as u32 != 0));
            }
        }
        if let Some(level @ 0..=1000) = self.get(property::BATTERY)? {
            let charging = if self.get(property::CHARGING)? == Some(1) { ", charging" } else { "" };
            s("battery", "Information", "Battery", Kind::Info, json!(format!("{} %{charging}", (level + 5) / 10)));
        }
        if out.is_empty() { Err(Error::Rejected("unknown response".into())) } else { Ok(out) }
    }

    fn read_battery(&mut self, last: &[Setting]) -> Result<Option<Vec<Setting>>> {
        self.get(property::RATE)?;
        let Some(level @ 0..=1000) = self.get(property::BATTERY)? else { return Ok(None) };
        let charging = if self.get(property::CHARGING)? == Some(1) { ", charging" } else { "" };
        Ok(recharged(last, [("battery", json!(format!("{} %{charging}", (level + 5) / 10)))]))
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let on = || v.as_bool().ok_or(Error::Invalid("expected true or false".into()));
        match id {
            RATE => self.put(property::RATE, whole(v, 1, if self.model.size > 64 { RATES.len() as u8 } else { 4 })?.into()),
            BRIGHTNESS => self.put(property::BRIGHTNESS, whole(v, 0, 100)? as u16 * 10),
            GAME => self.put(property::GAME, on()?.into()),
            _ => {
                let Some((_, _, bit)) = LOCKS.iter().find(|l| l.0 == id) else { return invalid("unknown setting") };
                let on = on()?;
                let Some(now @ 0..=0x0f) = self.get(property::LOCKS)? else { return Err(Error::Rejected("unknown response".into())) };
                self.put(property::LOCKS, now as u16 & !(*bit as u16) | if on { *bit as u16 } else { 0 })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

    #[derive(Default)]
    struct State {
        properties: BTreeMap<u8, u32>,
        replies: Vec<Vec<u8>>,
        writes: Vec<Vec<u8>>,
    }
    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<State>>);

    impl Port for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert!(b[..2] == [0, 8] && b[4] == 0);
            let reply = |status: u8, v: u32| [&[0, b[2], status], &v.to_le_bytes()[..], &[0; 57]].concat();
            let r = match (b[2], s.properties.get_mut(&b[3])) {
                (_, None) => reply(5, 0),
                (GET, Some(v)) => reply(0, *v),
                (_, Some(v)) => {
                    *v = u16::from_le_bytes([b[5], b[6]]).into();
                    s.writes.push(b.to_vec());
                    reply(0, 0)
                }
            };
            // Taken from the end: a key is pressed before the reply.
            s.replies = vec![r, vec![3, b[2], 0, 0, 0, 0, 0, 0]];
            Ok(())
        }
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms == 0 { None } else { self.0.borrow_mut().replies.pop() }.unwrap_or_default();
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn keyboard(pid: u16, properties: &[(u8, u32)]) -> (Bragi<Fake>, Fake) {
        let f = Fake::default();
        f.0.borrow_mut().properties = properties.iter().copied().collect();
        (Bragi { io: f.clone(), model: MODELS.iter().find(|m| m.pid == pid).unwrap() }, f)
    }

    fn values(k: &mut Bragi<Fake>) -> Vec<(&'static str, Value)> {
        k.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect()
    }

    #[test]
    fn properties() {
        let (mut k, f) = keyboard(0x1bb6, &[(1, 4), (2, 1000), (0x0f, 854), (0x10, 1), (0x45, 0), (0x4a, 1)]);
        assert_eq!(values(&mut k), [(RATE, json!(4)), (BRIGHTNESS, json!(100.0)), (GAME, json!(false)), ("bragi_win_lock", json!(true)), ("bragi_alt_tab", json!(false)), ("bragi_alt_f4", json!(false)), ("bragi_shift_tab", json!(false)), ("battery", json!("85 %, charging"))]);
        for (id, v) in [(RATE, json!(7)), (BRIGHTNESS, json!(33)), (GAME, json!(true)), ("bragi_alt_f4", json!(true)), ("bragi_win_lock", json!(false))] {
            k.write(id, &v).unwrap();
        }
        let s = f.0.borrow();
        assert_eq!(s.writes.iter().map(|w| w[..7].to_vec()).collect::<Vec<_>>(), [[0, 8, 1, 1, 0, 7, 0], [0, 8, 1, 2, 0, 0x4a, 1], [0, 8, 1, 0x45, 0, 1, 0], [0, 8, 1, 0x4a, 0, 5, 0], [0, 8, 1, 0x4a, 0, 4, 0]]);
        assert!(s.writes.iter().all(|w| w.len() == 1025));
    }

    #[test]
    fn what_it_lacks() {
        // A 1000 Hz keyboard without battery or brightness, and with a game mode this app does not know.
        let (mut k, f) = keyboard(0x1bfe, &[(1, 7), (0x45, 1), (0x4a, 0x13)]);
        assert_eq!(values(&mut k), [(RATE, Value::Null)]);
        for (id, v) in [(RATE, json!(5)), (RATE, json!(0)), (BRIGHTNESS, json!(50)), (BRIGHTNESS, json!(101)), ("bragi_win_lock", json!(true)), (GAME, json!(1)), ("x", json!(1))] {
            assert!(k.write(id, &v).is_err(), "{id} {v}");
        }
        assert!(f.0.borrow().writes.is_empty() && keyboard(0x1bfe, &[]).0.read().is_err());
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut keyboard(0x1bb6, &[(1, 4), (2, 1000), (0x0f, 854), (0x10, 1), (0x45, 0), (0x4a, 1)]).0, &[]);
    }
}
