// SPDX-FileCopyrightText: 2026 deddroid
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origin, version and the original's MIT license: THIRD_PARTY.md.
//! BIGBIG WON Rainbow 2 Pro, per PadTune (MIT). What it does is a block of 280 bytes for each of its four configurations, and only
//! the controller itself changes from one to another. The lights of its strip cannot be read, so they are not offered.

use super::{eightbitdo::crc, *};
use crate::mice;

const VID: u16 = 0x413d;
const PID: u16 = 0x2104;
const PAGE: u16 = 0xff7a;
const NAME: &str = "BIGBIG WON Rainbow 2 Pro";
/// Others share the ids, and do not keep things in the same place.
const MARK: &[u8] = b"ZJ-C1pro";

const BATTERY: u8 = 4;
const MARKS: u8 = 0xe2;
const READ: u8 = 0xd6;
const SAVE: u8 = 0xd7;
const LOGO: u8 = 0xf5;
const RATE: u8 = 0xf6;
const BRIGHTNESS: u8 = 0x72;

const BLOCK: usize = 280;
const HAIR: usize = 4;
const TRIGGERS: usize = 5;
/// The first of its three sets, which is the one it uses unless another is chosen in the controller.
const STICKS: usize = 0x0e;
const GYRO: usize = 0x4c;
const MOTOR: usize = 0x7c;
const KEYS: usize = 0x98;

const RATES: [(u16, u8); 3] = [(1000, 0), (500, 1), (250, 2)];
const GYRO_AS: [(&str, u8); 3] = [("Off", 0), ("Left stick", 1), ("Right stick", 2)];
const HAIRS: [(&str, &str); 2] = [("trigger_left_hair", "Left trigger: hair trigger"), ("trigger_right_hair", "Right trigger: hair trigger")];

/// One more than its code, because there is no button zero.
#[rustfmt::skip]
const ROWS: [&[(u8, &str)]; 3] = [
    &[(9, "LT"), (7, "LB"), (24, "M1"), (25, "M2"), (8, "RB"), (10, "RT")],
    &[(17, "↑"), (18, "↓"), (19, "←"), (20, "→"), (1, "A"), (2, "B"), (4, "X"), (5, "Y")],
    &[(14, "L3"), (15, "R3"), (11, "View"), (12, "Menu")],
];
const PAD: u32 = 1 << 16;
const OFF: u32 = PAD | 0xff;
const KEY: u16 = 2;
const COMBO: &str = "0002";

const EFFECTS: [EffectOpt; 2] = [EffectOpt { value: "default", label: "Default", colors: 0, speed: false, direction: false, keys: false, exact: true }, EffectOpt { value: "static", label: "Static", colors: 1, speed: false, direction: false, keys: false, exact: true }];

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    all.iter().filter(|d| (d.vendor_id(), d.product_id(), d.usage_page()) == (VID, PID, PAGE)).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let pad = Pad { io: open_path(api, d)? };
    pad.check()?;
    Ok(vec![Box::new(pad)])
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, &'static str, Vec<&'static str>)> {
    [(VID, PID, NAME, vec!["battery rate buttons vibration_left stick_left_start trigger_left_start gyro_output effect"])].into_iter()
}

#[cfg(test)]
pub const COUNT: usize = 1;

#[cfg(test)]
pub fn fake(_: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Pad { io: port })
}

struct Pad<P: Port> {
    io: P,
}

/// A command and its data, with how long it is and the sum of everything, after the number of the report.
fn frame(kind: u8, command: u8, data: &[u8]) -> Vec<u8> {
    let mut b = [&[0, kind, data.len() as u8 + 4, command], data].concat();
    b.push(b.iter().fold(0, |n, v| n.wrapping_add(*v)));
    b.resize(65, 0);
    b
}

fn function(r: &[u8]) -> u32 {
    match r {
        [0, 0, 0, 0] => 0,
        [1, 0xff, ..] => OFF,
        [1, t, 0xff, 0xff] => PAD | (*t as u32 + 1),
        [2, mods, key, 0] if *key > 0 => (KEY as u32) << 16 | (*mods as u32) << 8 | *key as u32,
        // Several at once, or a macro.
        _ => u32::MAX,
    }
}

fn record(code: u32) -> Result<[u8; 4]> {
    Ok(match code.to_be_bytes() {
        [_, 0, ..] => [0; 4],
        [_, 1, _, 0xff] => [1, 0xff, 0xff, 0xff],
        [_, 1, _, t] => [1, t - 1, 0xff, 0xff],
        [_, _, _, 0] => return invalid("choose a key besides the modifiers"),
        [_, _, mods, key] => [2, mods, key, 0],
    })
}

fn assignments_of(b: &[u8]) -> Setting {
    let mut actions = vec![action("Special", "Default", 0), action("Special", "Off", OFF)];
    actions.extend(ROWS.iter().copied().flatten().filter(|b| b.0 < 24).map(|b| action("Buttons", b.1, PAD | b.0 as u32)));
    // A modifier alone has nowhere to go.
    actions.extend(mice::key_actions(KEY).filter(|a| !a.value.ends_with("00")));
    let offered = actions.clone();
    let now = |id: u8| Some(function(&b[KEYS + 4 * (id as usize - 1)..][..4])).filter(|c| c & 0xff != 0 || *c == 0).filter(|c| mice::offered(&offered, COMBO, &mice::text(*c)));
    assignments(&ROWS, actions, COMBO, now)
}

impl<P: Port> Pad<P> {
    /// The next answer to that command, whole and with its sum checked.
    fn next(&self, command: u8) -> Result<Option<Vec<u8>>> {
        for _ in 0..200 {
            let mut r = [0; 65];
            if self.io.read(&mut r, 1000)? == 0 {
                return Ok(None);
            }
            let r = &r[(r[0] == 0) as usize..];
            let len = r[1] as usize;
            if matches!(r[0], 0xa4 | 0xa5) && r[2] == command && (5..=64).contains(&len) && r[len - 1] == r[..len - 1].iter().fold(0, |n: u8, v| n.wrapping_add(*v)) {
                return Ok(Some(r[..len - 1].to_vec()));
            }
        }
        Ok(None)
    }

    /// What comes after the command, which is at least that long.
    fn ask(&self, command: u8, data: &[u8], least: usize) -> Result<Vec<u8>> {
        for _ in 0..3 {
            drain(&self.io)?;
            self.io.write(&frame(0xa5, command, data))?;
            if let Some(r) = self.next(command)?.filter(|r| r[0] == 0xa5 && r.len() >= 3 + least) {
                return Ok(r[3..].to_vec());
            }
        }
        Err(Error::Offline)
    }

    fn check(&self) -> Result<()> {
        let r = self.ask(MARKS, &[], 3)?;
        let mark = r[3..].split(|b| *b == 0).next().unwrap_or_default();
        if mark == MARK { Ok(()) } else { Err(Error::Rejected("unknown device version".into())) }
    }

    fn block(&self) -> Result<Vec<u8>> {
        for _ in 0..3 {
            // Pieces of one before would get mixed in.
            drain(&self.io)?;
            self.io.write(&frame(0xa5, READ, &[]))?;
            let mut b = Vec::new();
            for n in 1..=5 {
                let Some(r) = self.next(READ)?.filter(|r| r[0] == 0xa4 && r[3] == n) else { break };
                b.extend_from_slice(&r[4..]);
            }
            if b.len() == BLOCK && b[2..4] == (BLOCK as u16).to_be_bytes() && b[..2] == crc(&b[2..]).to_be_bytes() {
                return Ok(b);
            }
            // What was left of the one that failed.
            while self.next(READ)?.is_some() {}
        }
        Err(Error::Offline)
    }

    fn send(&self, b: &[u8]) -> Result<()> {
        for (piece, n) in b.chunks(59).zip(1..) {
            self.io.write(&frame(0xa4, SAVE, &[&[n], piece].concat()))?;
        }
        match self.next(SAVE)? {
            Some(r) if r[0] == 0xa5 && r[3] == 0 => Ok(()),
            Some(_) => Err(Error::Rejected("it did not save the change".into())),
            None => Err(Error::Offline),
        }
    }

    fn change(&self, f: impl FnOnce(&mut [u8]) -> Result<()>) -> Result<()> {
        self.check()?;
        let old = self.block()?;
        let mut new = old.clone();
        f(&mut new)?;
        if new == old {
            return Ok(());
        }
        let sum = crc(&new[2..]).to_be_bytes();
        new[..2].copy_from_slice(&sum);
        let sent = self.send(&new).and_then(|_| self.block());
        if sent.as_ref().is_ok_and(|b| *b == new) {
            return Ok(());
        }
        self.send(&old)?;
        sent.and(Err(Error::Rejected("it did not save the change".into())))
    }

    /// Changes one of those that have their own command, and looks at whether it stayed.
    fn set(&self, command: u8, data: &[u8], now: impl Fn(&[u8]) -> bool, least: usize) -> Result<()> {
        self.check()?;
        self.ask(command, data, 1)?;
        if now(&self.ask(command, &[], least)?) { Ok(()) } else { Err(Error::Rejected("it did not save the change".into())) }
    }
}

impl<P: Port> Driver for Pad<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{PID:04x}")
    }
    fn name(&self) -> String {
        NAME.into()
    }
    fn category(&self) -> &'static str {
        CATEGORY
    }
    fn stored(&self, _: &str) -> bool {
        true
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        self.check()?;
        let b = self.block()?;
        let mut out = vec![setting("battery", "Information", "Battery", Kind::Info, json!(format!("{} %", self.ask(BATTERY, &[], 1)?[0].min(100))))];
        let rate = self.ask(RATE, &[], 2)?[1];
        let rates = RATES.iter().map(|r| opt(r.0, format!("{} Hz", r.0))).collect();
        out.push(setting("rate", "Performance", "Polling rate", Kind::Choice { options: rates }, json!(RATES.iter().find(|r| r.1 == rate).map(|r| r.0))));
        out.push(assignments_of(&b));
        for i in 0..2 {
            let (ids, labels, group) = ZONES[i];
            let s = &b[STICKS + 10 * i..];
            out.extend([s[2], s[8], s[3]].iter().enumerate().map(|(n, v)| percent(ids[n], group, labels[n], json!((*v).min(100)))));
            let (ids, labels, group) = ZONES[2 + i];
            let t = &b[TRIGGERS + 2 * i..];
            out.push(percent(ids[0], group, labels[0], json!(t[0].min(100))));
            out.push(percent(ids[1], group, labels[1], json!(100 - t[1].min(100))));
            out.push(setting(HAIRS[i].0, group, HAIRS[i].1, Kind::Toggle, json!(b[HAIR] >> i & 1 != 0)));
            let max = b[MOTOR + 4 + i];
            out.push(percent(MOTORS[i].0, "Vibration", MOTORS[i].1, json!(if max < 2 { 0 } else { (max as f64 / 2.55).round() as u8 })));
        }
        let gyro = GYRO_AS.iter().find(|o| o.1 == b[GYRO] & 15).map(|o| o.1);
        out.push(setting("gyro_output", "Gyroscope", "What it moves", Kind::Choice { options: GYRO_AS.iter().map(|o| opt(o.1, o.0)).collect() }, json!(gyro)));
        let level = self.ask(BRIGHTNESS, &[], 1)?[0];
        out.push(percent("brightness", "Lighting", "Brightness", json!((level as f64 / 2.55).round())));
        let logo = &self.ask(LOGO, &[], 9)?[6..9];
        let logo = if *logo == [0; 3] { json!({ "effect": "default" }) } else { json!({ "effect": "static", "colors": [hex(logo)] }) };
        out.push(setting("effect", "Lighting", "Logo", Kind::Effect { options: EFFECTS.to_vec(), keys: vec![] }, logo));
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some((zone, n)) = zone(id).filter(|(z, n)| *z < 2 || *n < 2) {
            let new = number(v, 0.0, 100.0)?.round() as u8;
            return self.change(|b| {
                let (start, end) = if zone < 2 {
                    let s = &mut b[STICKS + 10 * zone..][..10];
                    s[[2, 8, 3][n]] = new;
                    (s[2], s[8])
                } else {
                    let t = &mut b[TRIGGERS + 2 * (zone - 2)..][..2];
                    t[n] = if n == 0 { new } else { 100 - new };
                    (t[0], 100 - t[1].min(100))
                };
                if n == 2 || start < end { Ok(()) } else { invalid("the start must be below the end") }
            });
        }
        if let Some(i) = HAIRS.iter().position(|h| h.0 == id) {
            let on = toggle(v)?;
            return self.change(|b| {
                b[HAIR] = b[HAIR] & !(1 << i) | (on as u8) << i;
                Ok(())
            });
        }
        if let Some(i) = MOTORS.iter().position(|m| m.0 == id) {
            let new = number(v, 0.0, 100.0)?.round();
            return self.change(|b| {
                // It ignores them unless the most is above the least, and this is how the manufacturer turns it off.
                let max = ((new * 2.55).round() as u8).max(1);
                let min = if b[MOTOR + 4 + i] < 2 { 0x50 } else { b[MOTOR + i] };
                b[MOTOR + i] = min.min(max - 1);
                b[MOTOR + 4 + i] = max;
                Ok(())
            });
        }
        match id {
            "rate" => {
                let Some(code) = RATES.iter().find(|r| *v == json!(r.0)).map(|r| r.1) else { return invalid("unknown value") };
                self.set(RATE, &[code], |r| r[1] == code, 2)
            }
            "brightness" => {
                let level = (number(v, 0.0, 100.0)?.round() * 2.55).round() as u8;
                self.set(BRIGHTNESS, &[level], |r| r[0] == level, 1)
            }
            "effect" => {
                let (effect, colors) = look(&EFFECTS, v)?;
                // Black is what leaves the color of the mode.
                let color = colors.first().copied().unwrap_or_default();
                if effect == "static" && color == [0; 3] {
                    return invalid("choose a color other than black");
                }
                self.check()?;
                let mut all = self.ask(LOGO, &[], 9)?[..9].to_vec();
                all[6..].copy_from_slice(&color);
                self.set(LOGO, &all, |r| r[..9] == all, 9)
            }
            "gyro_output" => {
                let Some(new) = GYRO_AS.iter().find(|o| *v == json!(o.1)).map(|o| o.1) else { return invalid("unknown value") };
                self.change(|b| {
                    b[GYRO] = b[GYRO] & 0xf0 | new;
                    Ok(())
                })
            }
            BUTTONS => self.change(|b| {
                for (_, i, code) in mice::changes(&assignments_of(b), v)? {
                    b[KEYS + 4 * i..][..4].copy_from_slice(&record(code)?);
                }
                Ok(())
            }),
            _ => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::{BTreeMap, VecDeque}};

    /// The one that a Rainbow 2 Pro comes with, from the source.
    fn factory() -> Vec<u8> {
        let mut b = vec![0; BLOCK];
        b[..14].copy_from_slice(&[0x87, 0x8d, 1, 0x18, 0, 5, 10, 5, 10, 0, 0, 0, 0x66, 0]);
        for i in 0..6 {
            b[STICKS + 10 * i..][..10].copy_from_slice(&[1, 0x20, 12, 0, 30, 30, 70, 70, 95, 100]);
        }
        b[0x51..0x53].fill(0x20);
        for i in 0..3 {
            b[0x57 + 8 * i..][..4].copy_from_slice(&[10, 60, 60, 42]);
        }
        b[MOTOR..MOTOR + 9].copy_from_slice(&[0x50, 0x50, 0x50, 0x50, 255, 255, 255, 255, 0x33]);
        b
    }

    struct State {
        mark: Vec<u8>,
        block: Vec<u8>,
        coming: Vec<u8>,
        logo: Vec<u8>,
        level: u8,
        rate: u8,
        out: VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
        deaf: bool,
        /// How many of its pieces get lost.
        lost: usize,
        asleep: bool,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (65, 0));
            if s.asleep {
                return Ok(());
            }
            let len = d[2] as usize;
            assert_eq!(d[len], d[..len].iter().fold(0, |n: u8, v| n.wrapping_add(*v)));
            let (command, a) = (d[3], &d[4..len]);
            let mut reply = |data: &[u8]| s.out.push_back(frame(0xa5, command, data)[1..].to_vec());
            if !a.is_empty() && d[1] == 0xa5 {
                s.sent.push(d[1..=len].to_vec());
            }
            match (command, a) {
                (MARKS, _) => reply(&[&[0x56, 0x51, 1], &s.mark[..], &[0]].concat()),
                (BATTERY, _) => reply(&[100, 0]),
                (RATE, _) => {
                    s.rate = a.first().copied().unwrap_or(s.rate);
                    reply(&[0, s.rate]);
                }
                (BRIGHTNESS, _) => {
                    s.level = a.first().copied().unwrap_or(s.level);
                    reply(&[s.level]);
                }
                (LOGO, _) => {
                    if a.len() == 9 {
                        s.logo = a.to_vec();
                    }
                    reply(&s.logo);
                }
                (READ, _) => {
                    for (p, n) in s.block.chunks(59).zip(1..) {
                        if n == 5 && s.lost > 0 {
                            s.lost -= 1;
                            continue;
                        }
                        s.out.push_back(frame(0xa4, READ, &[&[n], p].concat())[1..].to_vec());
                    }
                }
                (SAVE, _) => {
                    if a[0] == 1 {
                        s.coming.clear();
                    }
                    s.coming.extend(&a[1..]);
                    if s.coming.len() == BLOCK {
                        assert_eq!(s.coming[..2], crc(&s.coming[2..]).to_be_bytes());
                        if !s.deaf {
                            s.block = s.coming.clone();
                        }
                        reply(&[0]);
                        s.out.push_back(vec![0xa5, 5, 0xff, 0xd7, 0x80]);
                    }
                }
                _ => unreachable!(),
            }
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

    fn fake() -> Fake {
        Fake(RefCell::new(State { mark: MARK.to_vec(), block: factory(), coming: vec![], logo: vec![0; 9], level: 255, rate: 0, out: VecDeque::new(), sent: vec![], deaf: false, lost: 0, asleep: false }))
    }

    #[test]
    fn on_a_bad_day() {
        fn memory(f: &Fake) -> Vec<u8> {
            let s = f.0.borrow();
            [&s.block[2..], &s.logo, &[s.level, s.rate]].concat()
        }
        fn poke(f: &Fake, at: usize, b: u8) {
            let s = &mut *f.0.borrow_mut();
            match at + 2 {
                n if n < BLOCK => s.block[n] = b,
                n if n < BLOCK + 9 => s.logo[n - BLOCK] = b,
                n if n == BLOCK + 9 => s.level = b,
                _ => s.rate = b,
            }
            let sum = crc(&s.block[2..]).to_be_bytes();
            s.block[..2].copy_from_slice(&sum);
        }
        crate::fuzz::contract(&mut Pad { io: &fake() }, &[]);
        // The logo is a single color for its three lights.
        crate::fuzz::ordeal(fake, |io| Box::new(Pad { io }), memory, &[]);
        crate::fuzz::strangers(fake, |f| Box::new(Pad { io: f }), memory, poke, |at| at + 2 >= BLOCK);
        crate::fuzz::erased(fake, |f| Box::new(Pad { io: f }), |f| f.0.borrow().block.clone(), |f, b| f.0.borrow_mut().block.fill(b), &[]);
    }

    fn all(d: &mut dyn Driver) -> BTreeMap<&'static str, Value> {
        d.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect()
    }

    /// The bytes that are not like in the factory, besides the sum.
    fn changed(f: &Fake) -> Vec<(usize, u8)> {
        f.0.borrow().block.iter().zip(factory()).enumerate().skip(2).filter(|(_, (a, b))| **a != *b).map(|(i, (a, _))| (i, *a)).collect()
    }

    #[test]
    fn reads_and_changes_each_thing() {
        assert_eq!(crc(&factory()[2..]).to_be_bytes(), [0x87, 0x8d]);
        assert_eq!(frame(0xa5, READ, &[])[1..5], [0xa5, 4, 0xd6, 0x7f]);
        assert_eq!(frame(0xa5, BRIGHTNESS, &[0x80])[1..6], [0xa5, 5, 0x72, 0x80, 0x9c]);
        let f = fake();
        let d = &mut Pad { io: &f };
        f.0.borrow_mut().lost = 1;
        let now = all(d);
        for (id, v) in [
            ("battery", json!("100 %")), ("rate", json!(1000)), ("stick_left_start", json!(12)), ("stick_left_end", json!(95)), ("stick_right_least", json!(0)), ("trigger_left_start", json!(5)), ("trigger_right_end", json!(90)),
            ("trigger_left_hair", json!(false)), ("vibration_left", json!(100)), ("gyro_output", json!(0)), ("brightness", json!(100.0)), ("effect", json!({ "effect": "default" })),
        ] {
            assert_eq!(now[id], v, "{id}");
        }
        for (id, v, want) in [
            // The same ones that the source writes in its test.
            ("trigger_left_start", json!(2), &[(5, 2)][..]), ("trigger_left_end", json!(98), &[(6, 2)]), ("trigger_left_hair", json!(true), &[(4, 1)]), ("stick_right_start", json!(3), &[(0x1a, 3)]), ("stick_right_least", json!(7), &[(0x1b, 7)]),
            ("stick_left_end", json!(80), &[(0x16, 80)]), ("gyro_output", json!(1), &[(0x4c, 1)]), ("vibration_right", json!(0), &[(0x7d, 0), (0x81, 1)]), ("vibration_left", json!(50), &[(0x80, 127)]),
            (BUTTONS, json!({ "1": { "n": "00010002" } }), &[(0x98, 1), (0x99, 1), (0x9a, 255), (0x9b, 255)]), (BUTTONS, json!({ "24": { "n": "00020104" } }), &[(0xf4, 2), (0xf5, 1), (0xf6, 4)]),
            (BUTTONS, json!({ "25": { "n": "000100ff" } }), &[(0xf8, 1), (0xf9, 255), (0xfa, 255), (0xfb, 255)]),
        ] {
            f.0.borrow_mut().block = factory();
            d.write(id, &v).unwrap();
            assert_eq!(changed(&f), want, "{id}");
            let now = all(d);
            match v.as_object() {
                Some(v) => assert!(v.iter().all(|(k, v)| now[id][k] == *v), "{id}"),
                None => assert_eq!(now[id], v, "{id}"),
            }
        }
        f.0.borrow_mut().sent.clear();
        d.write("rate", &json!(500)).unwrap();
        d.write("brightness", &json!(50)).unwrap();
        d.write("effect", &json!({ "effect": "static", "colors": ["#070809"] })).unwrap();
        assert_eq!(f.0.borrow().sent, [vec![0xa5, 5, 0xf6, 1, 0xa1], vec![0xa5, 5, 0x72, 127, 0x9b], vec![0xa5, 13, 0xf5, 0, 0, 0, 0, 0, 0, 7, 8, 9, 0xbf]]);
        assert_eq!(all(d)["effect"], json!({ "effect": "static", "colors": ["#070809"] }));
    }

    #[test]
    fn what_it_refuses() {
        let f = fake();
        let d = &mut Pad { io: &f };
        // Two buttons at once stay as they are and are not offered.
        f.0.borrow_mut().block[KEYS..KEYS + 4].copy_from_slice(&[1, 0, 1, 255]);
        let sum = crc(&f.0.borrow().block[2..]).to_be_bytes();
        f.0.borrow_mut().block[..2].copy_from_slice(&sum);
        let before = f.0.borrow().block.clone();
        assert_eq!(all(d)[BUTTONS]["1"], json!({}));
        for (id, v) in [
            ("rate", json!(2000)), ("brightness", json!(101)), ("effect", json!({ "effect": "static", "colors": ["#000000"] })), ("trigger_left_start", json!(90)), ("stick_left_end", json!(12)), ("trigger_left_least", json!(1)), ("trigger_left_hair", json!(1)),
            ("vibration_left", json!(-1)), ("gyro_output", json!(3)), ("other", json!(1)), (BUTTONS, json!({ "1": { "n": "00010002" } })), (BUTTONS, json!({ "2": { "n": "00020100" } })), (BUTTONS, json!({ "2": { "n": "00010018" } })),
        ] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        f.0.borrow_mut().deaf = true;
        assert_eq!(d.write("trigger_left_start", &json!(1)), Err(Error::Rejected("it did not save the change".into())));
        assert_eq!(f.0.borrow().block, before);
        f.0.borrow_mut().mark = b"ZJ-other".to_vec();
        assert!(matches!(d.read(), Err(Error::Rejected(_))) && matches!(d.write("rate", &json!(500)), Err(Error::Rejected(_))));
        f.0.borrow_mut().asleep = true;
        assert_eq!(d.read().unwrap_err(), Error::Offline);
    }
}
