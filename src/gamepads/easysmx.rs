// SPDX-FileCopyrightText: 2026 EasySMX D10 Studio Contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origin, version and the original's MIT license: THIRD_PARTY.md.
//! EasySMX D10, per EasySMX D10 Studio (MIT). Only by cable and in its DirectInput mode; what it saves is there in the others.
//! Each change is in use right away, and another command saves everything.

use super::*;
use crate::mice;
use std::cell::Cell;

const VID: u16 = 0x11c0;
const PID: u16 = 0x5505;
const PAGE: u16 = 0xffa0;
const NAME: &str = "EasySMX D10";

const VERSION: u8 = 0x09;
const STATUS: u8 = 0x31;
const SAVE: u8 = 0x34;
const MOTOR: u8 = 0x35;
const TRIGGER: u8 = 0x39;
const REMAP: u8 = 0x3d;
const STICK: u8 = 0x3f;
const READ_LIGHT: u8 = 0x4a;
const COLOR: u8 = 0x4b;
const LIGHT: u8 = 0x4c;
const READ_REMAPS: u8 = 0x50;
const READ_ALL: u8 = 0x77;
const READ_MACROS: u8 = 0x79;

#[rustfmt::skip]
const ROWS: [&[(u8, &str)]; 3] = [
    &[(0xa5, "LT"), (0xa4, "LB"), (2, "M2"), (1, "M1"), (0xa7, "RB"), (0xa8, "RT")],
    &[(0xd3, "↑"), (0xd4, "↓"), (0xd1, "←"), (0xd2, "→"), (0xa0, "A"), (0xa1, "B"), (0xa2, "X"), (0xa3, "Y")],
    &[(0xa6, "L3"), (0xa9, "R3"), (0xaa, "Select"), (0xab, "Start")],
];
const PAD: u32 = 1 << 16;
const BACK: u8 = 2;

const INVERTS: [(&str, &str); 4] = [
    ("stick_left_invert_x", "Left stick: invert horizontally"), ("stick_left_invert_y", "Left stick: invert vertically"), ("stick_right_invert_x", "Right stick: invert horizontally"),
    ("stick_right_invert_y", "Right stick: invert vertically"),
];

const fn effect(value: &'static str, label: &'static str, colors: u8, speed: bool) -> EffectOpt {
    EffectOpt { value, label, colors, speed, direction: false, keys: false, exact: true }
}
/// In the order of their codes, and off after them.
const EFFECTS: [EffectOpt; 5] = [effect("static", "Static", 1, false), effect("breathing", "Breathing", 1, true), effect("rainbow", "Rainbow", 0, true), effect("waterfall", "Waterfall", 0, true), effect("off", "Off", 0, false)];
const SPEEDS: [u8; 3] = [20, 50, 80];

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    all.iter().filter(|d| (d.vendor_id(), d.product_id(), d.usage_page()) == (VID, PID, PAGE)).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let pad = Pad { io: open_path(api, d)?, turn: Cell::new(0) };
    pad.state()?;
    Ok(vec![Box::new(pad)])
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, &'static str, Vec<&'static str>)> {
    [(VID, PID, NAME, vec!["battery buttons vibration_left stick_left_start trigger_left_start effect"])].into_iter()
}

#[cfg(test)]
pub const COUNT: usize = 1;

#[cfg(test)]
pub fn fake(_: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Pad { io: port, turn: Cell::new(0) })
}

struct Pad<P: Port> {
    io: P,
    /// Each answer carries the number of its question.
    turn: Cell<u8>,
}

#[derive(Clone, PartialEq, Debug)]
struct State {
    /// Dead zone, end and what the rest of the program does not touch.
    triggers: [[u8; 9]; 2],
    /// Which one is which, four of each axis (start, end, end, reversed) and ten of each curve.
    sticks: [u8; 37],
    motors: [u8; 2],
    /// What each button does.
    remaps: Vec<(u8, u8)>,
    /// The ones of the back that have a macro.
    macros: Vec<u8>,
    /// On, brightness, speed and mode.
    light: [u8; 4],
    /// It only says it in the modes that use it.
    color: Option<[u8; 3]>,
}

impl State {
    fn stick(&self, side: usize) -> Vec<u8> {
        let (x, c) = (&self.sticks[1 + 8 * side..], &self.sticks[17 + 10 * side..]);
        vec![side as u8, x[0], x[1], c[6], c[8], x[3], x[4], x[5], c[7], c[9], x[7]]
    }

    fn assignments(&self) -> Setting {
        let mut actions = vec![action("Special", "Default", 0)];
        actions.extend(ROWS.iter().copied().flatten().filter(|b| b.0 > BACK).map(|b| action("Buttons", b.1, PAD | b.0 as u32)));
        let offered = actions.clone();
        let now = |id: u8| {
            let to = self.remaps.iter().find(|r| r.0 == id).filter(|_| !self.macros.contains(&id))?.1;
            Some(if to == id { 0 } else { PAD | to as u32 }).filter(|c| mice::offered(&offered, "none", &mice::text(*c)))
        };
        assignments(&ROWS, actions, "none", now)
    }
}

/// The parts of an answer, each one after how long it is.
fn parts(mut b: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    while let Some((n, rest)) = b.split_first().filter(|(n, rest)| **n as usize <= rest.len()) {
        let (part, rest) = rest.split_at(*n as usize);
        out.push(part);
        b = rest;
    }
    out
}

/// Which ones have a macro with something in it.
fn macros(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = 0;
    for button in 1..=BACK {
        let head = b.get(at..at + 7).filter(|h| h[0] == button)?;
        at += 7;
        for _ in 0..head[6] {
            let keys = b.get(at..at + 6)?[5];
            at += 6 + keys as usize;
            if keys > 0 {
                out.push(button);
            }
        }
    }
    (at <= b.len()).then_some(out)
}

impl<P: Port> Pad<P> {
    fn next(&self, command: u8) -> Result<Option<Vec<u8>>> {
        for _ in 0..500 {
            let mut r = [0; 64];
            if self.io.read(&mut r, 800)? == 0 {
                return Ok(None);
            }
            let len = r[1] as usize;
            // How the buttons are arrives all the time.
            if r[0] == 4 && (4..64).contains(&len) && r[2] == command && r[len] == self.turn.get() {
                return Ok(Some(r[3..len].to_vec()));
            }
        }
        Ok(None)
    }

    fn send(&self, command: u8, data: &[u8]) -> Result<()> {
        self.turn.set(self.turn.get() % 250 + 1);
        let mut b = [&[5, data.len() as u8 + 3, command], data, &[self.turn.get()]].concat();
        b.resize(64, 0);
        self.io.write(&b)
    }

    fn ask(&self, command: u8, data: &[u8]) -> Result<Vec<u8>> {
        for _ in 0..3 {
            self.send(command, data)?;
            if let Some(r) = self.next(command)? {
                return Ok(r);
            }
        }
        Err(Error::Offline)
    }

    /// One in several pieces, with `skip` bytes before how many there are and which one it is.
    fn whole(&self, command: u8, data: u8, skip: usize) -> Result<Vec<u8>> {
        for _ in 0..3 {
            self.send(command, &[data])?;
            let mut all: Vec<Option<Vec<u8>>> = Vec::new();
            while let Some(r) = self.next(command)?.filter(|r| r.len() >= skip + 2) {
                all.resize(all.len().max(r[skip] as usize), None);
                if let Some(p) = all.get_mut((r[skip + 1] as usize).wrapping_sub(1)) {
                    *p = Some(r[skip + 2..].to_vec());
                }
                if let Some(all) = all.iter().cloned().collect::<Option<Vec<_>>>().filter(|a| !a.is_empty()) {
                    return Ok(all.concat());
                }
            }
        }
        Err(Error::Offline)
    }

    fn state(&self) -> Result<State> {
        let odd = || Error::Rejected("unknown device version".into());
        // The number of its firmware starts like this; others with the same ids may not keep things in the same place.
        if self.ask(VERSION, &[0])?.first() != Some(&0x56) {
            return Err(odd());
        }
        let all = self.whole(READ_ALL, 3, 1)?;
        let all = parts(&all);
        let [_, t, s, m, ..] = all[..] else { return Err(odd()) };
        let (t, sticks, motors) = (<[u8; 18]>::try_from(t), s.try_into(), m.try_into());
        let (Ok(t), Ok(sticks), Ok(motors)) = (t, sticks, motors) else { return Err(odd()) };
        let remaps = self.whole(READ_REMAPS, 0, 0)?;
        let remaps = *parts(&remaps).first().filter(|r| r.len() == 54).ok_or_else(odd)?;
        let macros = macros(&self.whole(READ_MACROS, 1, 1)?).ok_or_else(odd)?;
        let l = self.whole(READ_LIGHT, 0, 0)?;
        let end = |n: usize| l.len().checked_sub(n + 1).map(|at| &l[at..]).filter(|l| l[0] as usize == n);
        let (light, color) = match (end(9).filter(|l| l[4] < 2 && l[6] == 1), end(6)) {
            (Some(l), _) => ([l[1], l[2], l[3], l[4]], Some([l[7], l[8], l[9]])),
            (_, Some(l)) => ([l[1], l[2], l[3], l[4]], None),
            _ => return Err(odd()),
        };
        Ok(State {
            triggers: [t[..9].try_into().unwrap(), t[9..].try_into().unwrap()],
            sticks,
            motors,
            remaps: remaps.as_chunks::<3>().0.iter().map(|r| (r[1], r[2])).collect(),
            macros,
            light,
            color,
        })
    }

    fn commands(old: &State, new: &State) -> Vec<(u8, Vec<u8>)> {
        let mut out = Vec::new();
        out.extend(old.remaps.iter().zip(&new.remaps).filter(|(a, b)| a != b).map(|(_, b)| (REMAP, vec![b.0, b.1])));
        if old.triggers != new.triggers {
            out.push((TRIGGER, new.triggers.iter().flat_map(|t| [t[0], t[1]]).collect()));
        }
        out.extend((0..2).filter(|i| old.stick(*i) != new.stick(*i)).map(|i| (STICK, new.stick(i))));
        if old.motors != new.motors {
            out.push((MOTOR, new.motors.to_vec()));
        }
        if let Some(c) = new.color.filter(|_| old.color != new.color) {
            out.push((COLOR, vec![1, 1, c[0], c[1], c[2]]));
        }
        if old.light != new.light {
            let l = new.light;
            out.push((LIGHT, vec![1, l[0], l[1], l[2], l[3], 0]));
        }
        out
    }

    fn change(&self, f: impl FnOnce(&mut State) -> Result<()>) -> Result<()> {
        let old = self.state()?;
        let mut new = old.clone();
        f(&mut new)?;
        let send = |from: &State, to: &State| Self::commands(from, to).iter().try_for_each(|(c, d)| self.ask(*c, d).map(drop));
        if new == old {
            return Ok(());
        }
        let sent = send(&old, &new).and_then(|_| self.state());
        // There can be more that it changes on its own; what was asked for is what has to be there.
        if !sent.as_ref().is_ok_and(|now| Self::commands(now, &new).is_empty()) {
            self.state().and_then(|now| send(&now, &old))?;
            return sent.and(Err(Error::Rejected("it did not save the change".into())));
        }
        self.ask(SAVE, &[0]).map(drop)
    }
}

fn range(id: &'static str, group: &'static str, label: &str, (min, max): (u8, u8), v: u8) -> Setting {
    setting(id, group, label, Kind::Range { min: min as f64, max: max as f64, step: 1.0, unit: "%" }, json!(v.clamp(min, max)))
}

/// Where the dead zone and the end can be, of a stick and of a trigger, and how far apart.
const LIMITS: [([(u8, u8); 2], u8); 2] = [([(0, 50), (50, 100)], 10), ([(0, 80), (20, 100)], 5)];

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
    fn fit(&self, id: &str, v: &Value) -> Value {
        if id == BUTTONS { itself(v) } else { v.clone() }
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let s = self.state()?;
        let battery = *self.ask(STATUS, &[0])?.get(3).ok_or(Error::Offline)?;
        let mut out = vec![setting("battery", "Information", "Battery", Kind::Info, json!(format!("{} %", battery.min(100)))), s.assignments()];
        for i in 0..4 {
            let (ids, labels, group) = ZONES[i];
            let v = if i < 2 { &s.sticks[1 + 8 * i..][..2] } else { &s.triggers[i - 2][..2] };
            out.extend((0..2).map(|n| range(ids[n], group, labels[n], LIMITS[i / 2].0[n], v[n])));
        }
        out.extend(INVERTS.iter().enumerate().map(|(i, (id, label))| setting(id, "Sticks", label, Kind::Toggle, json!(s.sticks[4 + 4 * i] != 0))));
        out.extend((0..2).map(|i| percent(MOTORS[i].0, "Vibration", MOTORS[i].1, json!(s.motors[i].min(100)))));
        let [on, level, speed, mode] = s.light;
        let now = EFFECTS.get(if on == 0 { 4 } else { mode as usize }).map(|e| {
            let mut v = json!({ "effect": e.value });
            if e.colors > 0 {
                v["colors"] = json!([hex(&s.color.unwrap_or_default())]);
            }
            if e.speed {
                v["speed"] = json!(1 + SPEEDS.iter().enumerate().min_by_key(|p| p.1.abs_diff(speed)).map_or(1, |p| p.0));
            }
            v
        });
        out.push(setting("effect", "Lighting", "Effect", Kind::Effect { options: EFFECTS.to_vec(), keys: vec![] }, json!(now)));
        out.push(percent("brightness", "Lighting", "Brightness", json!(level.min(100))));
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some((zone, n)) = zone(id).filter(|z| z.1 < 2) {
            let (limits, apart) = LIMITS[zone / 2];
            let new = number(v, limits[n].0 as f64, limits[n].1 as f64)?.round() as u8;
            return self.change(|s| {
                let (start, end) = if zone < 2 {
                    let x = &mut s.sticks[1 + 8 * zone..][..8];
                    // Both axes, and the end is there twice.
                    for x in x.as_chunks_mut::<4>().0 {
                        x[n] = new;
                    }
                    (x[0].max(x[4]), x[1].min(x[5]))
                } else {
                    let t = &mut s.triggers[zone - 2];
                    t[n] = new;
                    (t[0], t[1])
                };
                if start.saturating_add(apart) <= end { Ok(()) } else { invalid("the start must be below the end") }
            });
        }
        if let Some(i) = INVERTS.iter().position(|x| x.0 == id) {
            let on = toggle(v)?;
            return self.change(|s| {
                s.sticks[4 + 4 * i] = on as u8;
                Ok(())
            });
        }
        if let Some(i) = MOTORS.iter().position(|m| m.0 == id) {
            let new = number(v, 0.0, 100.0)?.round() as u8;
            return self.change(|s| {
                s.motors[i] = new;
                Ok(())
            });
        }
        match id {
            "brightness" => {
                let new = number(v, 0.0, 100.0)?.round() as u8;
                self.change(|s| {
                    s.light[1] = new;
                    Ok(())
                })
            }
            "effect" => {
                let (effect, colors) = look(&EFFECTS, v)?;
                let speed = pace(v, SPEEDS)?;
                let i = EFFECTS.iter().position(|e| e.value == effect).unwrap_or(0);
                self.change(|s| {
                    if s.light[0] != 0 && s.light[3] > 3 {
                        return invalid(OTHERS);
                    }
                    s.light[0] = (effect != "off") as u8;
                    if effect != "off" {
                        s.light[3] = i as u8;
                    }
                    if EFFECTS[i].speed {
                        s.light[2] = speed;
                    }
                    // The others do not say which one there was.
                    s.color = if i == 2 || i == 3 { None } else { colors.first().copied().or(s.color) };
                    Ok(())
                })
            }
            BUTTONS => self.change(|s| {
                for (_, i, code) in mice::changes(&s.assignments(), v)? {
                    let id = i as u8 + 1;
                    if let Some(r) = s.remaps.iter_mut().find(|r| r.0 == id) {
                        r.1 = if code == 0 { id } else { code as u8 };
                    }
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

    /// All of them from the source.
    const ALL: &str = "18a1020ca0020ca3020ca2020ca4020ca7020ca5020ca8020c12085f0000021e1e4646085f0000021e1e464625000a646400\
        0a6464000a6464000a646400006400a800021e1e4646006400a800021e1e464602646409000000000000a50000";
    const REMAPS: &str = "3600a1a100a0a000a3a300a2a200a4a400a7a700a5a500a8a800d2d200d4d400d3d300d1d100a6a600a9a900abab00aaaa0001a60002a1";
    const MACROS: &str = "0101000000000100000000000002010000000001000000000000";
    const RAINBOW: &str = "010101010101010601643202 0000";

    fn bytes(s: &str) -> Vec<u8> {
        let s: Vec<u8> = s.bytes().filter(|b| *b != b' ').collect();
        s.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect()
    }

    struct Memory {
        version: u8,
        all: Vec<u8>,
        remaps: Vec<u8>,
        macros: Vec<u8>,
        light: Vec<u8>,
        out: VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
        deaf: bool,
        asleep: bool,
    }
    struct Fake(RefCell<Memory>);

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (64, 5));
            if s.asleep {
                return Ok(());
            }
            let len = d[1] as usize;
            let (command, a, turn) = (d[2], &d[3..len], d[len]);
            s.out_live();
            let mut say = |body: &[u8]| {
                let mut r = [&[4, body.len() as u8 + 3, command], body, &[turn]].concat();
                r.resize(64, 0);
                s.out.push_back(r);
            };
            let pieces = |all: &[u8], own: &[u8]| -> Vec<Vec<u8>> {
                let n = all.chunks(50).len() as u8;
                all.chunks(50).zip(1..).map(|(p, i)| [own, &[n, i], p].concat()).collect()
            };
            match command {
                VERSION => say(&[s.version, 6, 0x52]),
                STATUS => say(&[1, 1, 1, 0x55, 0]),
                READ_ALL => pieces(&s.all, &[3]).iter().rev().for_each(|p| say(p)),
                READ_MACROS => pieces(&s.macros, &[1]).iter().for_each(|p| say(p)),
                READ_REMAPS => pieces(&s.remaps, &[]).iter().for_each(|p| say(p)),
                READ_LIGHT => pieces(&s.light, &[]).iter().for_each(|p| say(p)),
                _ => {
                    say(&[0]);
                    s.sent.push(d[2..len].to_vec());
                    if s.deaf {
                        return Ok(());
                    }
                    match command {
                        REMAP => s.remaps[1..].chunks_mut(3).find(|r| r[1] == a[0]).unwrap()[2] = a[1],
                        TRIGGER => (0..4).for_each(|i| s.all[26 + 9 * (i / 2) + i % 2] = a[i]),
                        STICK => {
                            let (x, c) = (46 + 8 * a[0] as usize, 62 + 10 * a[0] as usize);
                            for (to, from) in [(x, 1), (x + 1, 2), (x + 2, 2), (x + 3, 5), (x + 4, 6), (x + 5, 7), (x + 6, 7), (x + 7, 10), (c + 6, 3), (c + 7, 8), (c + 8, 4), (c + 9, 9)] {
                                s.all[to] = a[from];
                            }
                        }
                        MOTOR => s.all[83..85].copy_from_slice(a),
                        COLOR => s.light.splice(7.., [&[9], &s.light[8..13], &[1], &a[2..5]].concat()).for_each(drop),
                        LIGHT => {
                            s.light[8..12].copy_from_slice(&a[1..5]);
                            if a[4] > 1 {
                                s.light.truncate(14);
                                s.light[7] = 6;
                            }
                        }
                        SAVE => {}
                        _ => unreachable!(),
                    }
                }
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

    impl Memory {
        /// What it says all the time.
        fn out_live(&mut self) {
            let mut r = bytes("041b740600100100008040c0ff2080d600d3ff200d08000b00feff00");
            r.resize(64, 0);
            self.out.push_back(r);
        }
    }

    fn fake() -> Fake {
        Fake(RefCell::new(Memory { version: 0x56, all: bytes(ALL), remaps: bytes(REMAPS), macros: bytes(MACROS), light: bytes(RAINBOW), out: VecDeque::new(), sent: vec![], deaf: false, asleep: false }))
    }

    fn pad(f: &Fake) -> Pad<&Fake> {
        Pad { io: f, turn: Cell::new(0) }
    }

    #[test]
    fn on_a_bad_day() {
        fn memory(f: &Fake) -> Vec<u8> {
            let s = f.0.borrow();
            [&s.all[..], &s.remaps, &s.macros, &s.light].concat()
        }
        crate::fuzz::contract(&mut pad(&fake()), &[]);
        // A trigger or a stick is a single order, but the lights are two.
        crate::fuzz::ordeal(fake, |io| Box::new(Pad { io, turn: Cell::new(0) }), memory, &["~effect"]);
        crate::fuzz::erased(fake, |f| Box::new(pad(f)), memory, |f, b| {
            let s = &mut *f.0.borrow_mut();
            [&mut s.all, &mut s.remaps, &mut s.macros, &mut s.light].into_iter().for_each(|m| m.fill(b));
        }, &[]);
    }

    fn all(d: &mut dyn Driver) -> BTreeMap<&'static str, Value> {
        d.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect()
    }

    #[test]
    fn reads_and_changes_each_thing() {
        let f = fake();
        let d = &mut pad(&f);
        d.send(STATUS, &[0]).unwrap();
        assert_eq!(d.next(STATUS).unwrap().unwrap(), [1, 1, 1, 0x55, 0]);
        let now = all(d);
        for (id, v) in [
            ("battery", json!("85 %")), ("stick_left_start", json!(10)), ("stick_right_end", json!(100)), ("trigger_left_start", json!(8)), ("trigger_right_end", json!(95)), ("stick_left_invert_x", json!(false)), ("vibration_right", json!(100)),
            ("effect", json!({ "effect": "rainbow", "speed": 2 })), ("brightness", json!(100)),
        ] {
            assert_eq!(now[id], v, "{id}");
        }
        assert_eq!((&now[BUTTONS]["160"]["n"], &now[BUTTONS]["1"]["n"]), (&json!("00000000"), &json!("000100a6")));
        for (id, v, want) in [
            ("stick_left_start", json!(5), vec![vec![0x3f, 0, 5, 100, 30, 70, 0, 5, 100, 30, 70, 0]]), ("stick_right_end", json!(90), vec![vec![0x3f, 1, 10, 90, 30, 70, 0, 10, 90, 30, 70, 0]]),
            ("stick_right_invert_y", json!(true), vec![vec![0x3f, 1, 10, 90, 30, 70, 0, 10, 90, 30, 70, 1]]), ("trigger_right_start", json!(20), vec![vec![0x39, 8, 95, 20, 95]]), ("vibration_left", json!(40), vec![vec![0x35, 40, 100]]),
            (BUTTONS, json!({ "160": { "n": "000100a1" }, "1": { "n": "00000000" } }), vec![vec![0x3d, 0xa0, 0xa1], vec![0x3d, 1, 1]]),
            ("effect", json!({ "effect": "static", "colors": ["#123456"] }), vec![vec![0x4b, 1, 1, 0x12, 0x34, 0x56], vec![0x4c, 1, 1, 100, 50, 0, 0]]), ("brightness", json!(80), vec![vec![0x4c, 1, 1, 80, 50, 0, 0]]),
            ("effect", json!({ "effect": "breathing", "colors": ["#123456"], "speed": 3 }), vec![vec![0x4c, 1, 1, 80, 80, 1, 0]]), ("effect", json!({ "effect": "off" }), vec![vec![0x4c, 1, 0, 80, 80, 1, 0]]),
            ("effect", json!({ "effect": "waterfall", "speed": 1 }), vec![vec![0x4c, 1, 1, 80, 20, 3, 0]]),
        ] {
            f.0.borrow_mut().sent.clear();
            d.write(id, &v).unwrap();
            assert_eq!(f.0.borrow().sent, [want, vec![vec![0x34, 0]]].concat(), "{id}");
            let now = all(d);
            match (id, v.as_object()) {
                (BUTTONS, Some(v)) => assert!(v.iter().all(|(k, v)| now[id][k] == *v)),
                _ => assert_eq!(now[id], v, "{id}"),
            }
        }
    }

    #[test]
    fn what_it_refuses() {
        let f = fake();
        let d = &mut pad(&f);
        // M1 with a macro of two buttons, per the source.
        f.0.borrow_mut().macros = bytes("0102000000000100003200 1402a0a4 02010000000001000000000000");
        assert_eq!(all(d)[BUTTONS]["1"], json!({}));
        for (id, v) in [
            ("stick_left_start", json!(51)), ("stick_left_end", json!(49)), ("trigger_left_start", json!(91)), ("trigger_left_end", json!(12)), ("stick_left_least", json!(1)), ("stick_left_invert_x", json!(1)), ("vibration_left", json!(101)),
            ("effect", json!({ "effect": "static" })), ("effect", json!({ "effect": "other" })), ("brightness", json!(-1)), ("other", json!(1)), (BUTTONS, json!({ "1": { "n": "000100a0" } })), (BUTTONS, json!({ "160": { "n": "00010001" } })),
        ] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert!(f.0.borrow().sent.is_empty());
        f.0.borrow_mut().deaf = true;
        assert_eq!(d.write("vibration_left", &json!(10)), Err(Error::Rejected("it did not save the change".into())));
        assert!(f.0.borrow().sent.iter().all(|s| s[0] != SAVE));
        f.0.borrow_mut().version = 0x76;
        assert!(matches!(d.read(), Err(Error::Rejected(_))) && matches!(d.write("vibration_left", &json!(10)), Err(Error::Rejected(_))));
        f.0.borrow_mut().asleep = true;
        assert_eq!(d.read().unwrap_err(), Error::Offline);
    }
}
