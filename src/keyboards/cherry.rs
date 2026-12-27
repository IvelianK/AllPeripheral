// SPDX-FileCopyrightText: 2026 justfaked
// SPDX-FileCopyrightText: 2026 0n113
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and cherryctl's MIT license: THIRD_PARTY.md.
//! CHERRY keyboards that are read before they are changed. Protocol per MX8.2ctl, whose author has the MX 8.2, and cherryctl.

use super::*;

const PART: usize = 56;
const WRITING: u8 = 0x55;

mod command {
    pub const BEGIN: u8 = 1;
    pub const END: u8 = 2;
    pub const CONFIG: u8 = 5;
    pub const SET_CONFIG: u8 = 6;
    pub const BATTERY: u8 = 0x1a;
    /// Added in the newer ones to all but those of the configuration.
    pub const NEW: u8 = 0x80;
}

/// Bytes of each profile. The first one of all is the profile in use.
mod at {
    pub const MODE: usize = 1;
    pub const BRIGHTNESS: usize = 2;
    pub const DELAY: usize = 3;
    pub const DIRECTION: usize = 4;
    pub const RANDOM: usize = 5;
    pub const COLOR: usize = 6;
    pub const DARK: usize = 0x15;
    pub const SLEEP: usize = 0x22;
    pub const DEEP: usize = 0x24;
    pub const RATE: usize = 0x35;
    pub const RADIO_RATE: usize = 0x36;
}
const PROFILES: u8 = 3;
const PROFILE_SIZE: u16 = 0x40;
/// The effect moves with the sound of the computer.
const AUDIO: u8 = 0x40;

#[derive(Clone, Copy, PartialEq)]
enum Set {
    Full,
    Xaga,
    Short,
    Lightning,
    Flame,
    /// Other numbers for the same effects.
    New,
    Pro,
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Cable,
    /// Has a battery. `true`: through its receiver.
    Radio(bool),
}
use Way::*;

struct Model {
    pid: u16,
    name: &'static str,
    set: Set,
    link: Way,
    profiles: bool,
    /// Polling rates, from 125 Hz up.
    rates: u8,
    /// Size of its reports.
    size: usize,
}

const fn m(pid: u16, name: &'static str, set: Set, link: Way) -> Model {
    let new = matches!(set, Set::New | Set::Pro);
    let receiver = matches!(link, Radio(true));
    let rates = if !new { 0 } else if receiver && matches!(set, Set::New) { 6 } else { 7 };
    Model { pid, name, set, link, profiles: new, rates, size: if receiver && matches!(set, Set::New) { 32 } else { 64 } }
}

const VID: u16 = 0x046a;
const MODELS: [Model; 27] = [
    m(0x00e9, "CHERRY G80-3000S RGB", Set::Short, Cable),
    m(0x01bc, "CHERRY MX BOARD 1.1 TKL", Set::Full, Cable),
    m(0x01b0, "CHERRY MX BOARD 3.0S TKL", Set::Full, Cable),
    m(0x01d7, "CHERRY MX BOARD 3.1", Set::Short, Cable),
    m(0x00e3, "CHERRY MX BOARD 3.0S Wireless", Set::Full, Radio(false)),
    m(0x00ea, "CHERRY MX BOARD 3.0S Wireless (receiver)", Set::Full, Radio(true)),
    m(0x01f3, "CHERRY MX BOARD 3.0S Wireless Charizard", Set::Flame, Radio(false)),
    m(0x01f5, "CHERRY MX BOARD 3.0S Wireless Charizard (receiver)", Set::Flame, Radio(true)),
    m(0x01ce, "CHERRY MX BOARD 3.0S Wireless Pikachu", Set::Lightning, Radio(false)),
    m(0x01cf, "CHERRY MX BOARD 3.0S Wireless Pikachu (receiver)", Set::Lightning, Radio(true)),
    m(0x00e5, "CHERRY MX 8.2 TKL Wireless", Set::Full, Radio(false)),
    m(0x00ec, "CHERRY MX 8.2 TKL Wireless (receiver)", Set::Full, Radio(true)),
    m(0x01c2, "CHERRY MX 8.2 TKL Wireless XAGA", Set::Xaga, Radio(false)),
    m(0x01c3, "CHERRY MX 8.2 TKL Wireless XAGA (receiver)", Set::Xaga, Radio(true)),
    m(0x01b1, "CHERRY MX LP 6.1 Compact Wireless", Set::Full, Radio(false)),
    m(0x01b4, "CHERRY MX LP 6.1 Compact Wireless (receiver)", Set::Full, Radio(true)),
    m(0x01b2, "CHERRY MX LP 2.1 Compact Wireless", Set::Full, Radio(false)),
    m(0x01b7, "CHERRY MX LP 2.1 Compact Wireless (receiver)", Set::Full, Radio(true)),
    Model { profiles: true, ..m(0x01e2, "CHERRY Pixiu 75", Set::Short, Radio(false)) },
    Model { profiles: true, size: 32, ..m(0x01e4, "CHERRY Pixiu 75 (receiver)", Set::Short, Radio(true)) },
    m(0x01ef, "CHERRY MX 10.1 Wireless", Set::New, Radio(false)),
    m(0x01f1, "CHERRY MX 10.1 Wireless (receiver)", Set::New, Radio(true)),
    m(0x01da, "CHERRY MX 8.3 TKL Wireless", Set::New, Radio(false)),
    m(0x01db, "CHERRY MX 8.3 TKL Wireless (receiver)", Set::New, Radio(true)),
    m(0x0309, "CHERRY MX 3.0S Pro", Set::Pro, Cable),
    m(0x0303, "CHERRY MX 3.0S Pro Wireless", Set::Pro, Radio(false)),
    m(0x0305, "CHERRY MX 3.0S Pro Wireless (receiver)", Set::Pro, Radio(true)),
];

const PROFILE: &str = "cherry_profile";
const EFFECT: &str = "cherry_effect";
const BRIGHTNESS: &str = "cherry_brightness";
const PACE: &str = "cherry_speed";
const RATE: &str = "cherry_rate";
const SLEEP: &str = "cherry_sleep";
const DEEP: &str = "cherry_deep_sleep";
const HZ: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
/// Seconds, and minutes with their own way of saying never.
const SLEEPS: [u16; 6] = [0, 30, 60, 120, 180, 300];
const DEEPS: [u16; 6] = [15, 30, 60, 120, 300, NEVER];
const NEVER: u16 = 4320;

/// Numbers in `Set::New` of those the others also have.
const NEW: [(u8, u8); 10] = [(0x12, 0), (0x13, 1), (0x15, 2), (3, 3), (0, 6), (1, 7), (2, 8), (0x0a, 9), (0x0c, 0x0a), (0x0f, 0x0b)];
/// How they behave with one color is not known.
const PRO: [Fx; 14] = [
    fx("flowing", "Flowing light", 0, 0, 0), fx("neon", "Neon", 0x0a, 0, 0), fx("flow", "Flow", 0x0c, 0, 0), fx("radiant", "Radiant", 0x12, 0, 0), fx("water", "Water ripple", 0x13, 0, 0),
    fx("shadow", "Shadows", 0x15, 0, 0), fx("dots", "Star dots", 0x20, 0, 0), fx("layers", "Layers", 0x21, 0, 0), fx("sine", "Sine wave", 0x22, 0, 0), fx("spring", "Color spring", 0x23, 0, 0),
    fx("silent-snow", "Silent snow", 0x24, 0, 0), fx("loop", "Loop", 0x25, 0, 0), fx("grid", "Color grid", 0x26, 0, 0), fx("snowfall", "Snowfall", 0x27, 0, 0),
];

/// Without those that need the color of each key, which cannot be read.
fn effects(set: Set) -> Vec<Fx> {
    let mut all: Vec<Fx> = sonix::cherry_effects(true).into_iter().filter(|f| f.flags & KEYS == 0).map(|f| if f.code == 0 { Fx { flags: DIR, ..f } } else { f }).collect();
    let code = |f: &Fx| NEW.iter().find(|n| n.0 == f.code).map(|n| n.1);
    match set {
        Set::Full | Set::Xaga => all.extend([fx("sine", "Sine wave", 9, 0, 0), fx("metal", "Red hot metal", 0x0d, 0, 0)]),
        Set::New => all = all.into_iter().filter_map(|f| code(&f).map(|code| Fx { code, ..f })).chain([fx("rainbow", "Rainbow", 5, 0, 0)]).collect(),
        Set::Pro => {
            all.retain(|f| (1..=3).contains(&f.code));
            all.extend(PRO);
            all.push(fx("meteor", "Meteor", 0x28, 0, 0));
        }
        _ => all.retain(|f| code(f).is_some()),
    }
    match set {
        Set::Xaga => all.push(fx("xaga", "XAGA", 0x16, 0, 0)),
        Set::Lightning => all.push(fx("lightning", "Lightning", 0x17, 0, 0)),
        Set::Flame => all.push(fx("flame", "Flame", 0x18, 0, 0)),
        _ => {}
    }
    all.push(fx("off", "Off", 0, 0, 0));
    all
}

fn model(d: &DeviceInfo) -> Option<&'static Model> {
    MODELS.iter().find(|m| (VID, m.pid) == (d.vendor_id(), d.product_id()) && fits((-1, 0xff1c, 0x92), (d.interface_number(), d.usage_page(), d.usage())))
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    model(d).map(|_| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = model(d).ok_or(Error::Offline)?;
    let k = Cherry { io: crate::device::open(api, d).map_err(io)?, model };
    k.config()?;
    Ok(vec![Box::new(k)])
}

#[cfg(test)]
pub fn count() -> usize {
    MODELS.len()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    MODELS.iter().map(|m| {
        let mut what = vec!["light"];
        what.extend(m.profiles.then_some("profile"));
        what.extend((m.rates > 0).then_some("rate"));
        what.extend(m.sleeps().then_some("sleep"));
        what.extend((m.link != Cable).then_some("battery"));
        (VID, m.pid, m.name.into(), what)
    })
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Cherry { io: port, model: &MODELS[i] })
}

impl Model {
    /// Only seen in these.
    fn sleeps(&self) -> bool {
        matches!(self.pid, 0x00e5 | 0x00ec | 0x01c2 | 0x01c3)
    }

    fn rate_at(&self) -> usize {
        if self.link == Radio(true) { at::RADIO_RATE } else { at::RATE }
    }
}

struct Cherry<P: Port> {
    io: P,
    model: &'static Model,
}

impl<P: Port> Cherry<P> {
    fn newer(&self) -> u8 {
        if self.model.set == Set::Pro { command::NEW } else { 0 }
    }

    /// The reply repeats the command, the size and the offset.
    fn ask(&self, command: u8, offset: u16, size: usize, data: &[u8]) -> Result<Vec<u8>> {
        let [low, high] = offset.to_le_bytes();
        let mark = if data.is_empty() || self.model.set == Set::Pro { 0 } else { WRITING };
        let mut b = packet(self.model.size, &[(0, &[4, 0, 0, command, size as u8, low, high, mark]), (8, data)]);
        let sum = b[3..].iter().map(|b| *b as u16).sum::<u16>().to_le_bytes();
        b[1..3].copy_from_slice(&sum);
        drain(&self.io)?;
        self.io.write(&b)?;
        // What is typed also arrives here on Linux.
        for _ in 0..64 {
            let mut r = [0; 65];
            let n = self.io.read(&mut r, 1000)?;
            if n == 0 {
                break;
            }
            if n >= 8 + size && r[0] == 4 && r[3..7] == b[3..7] {
                let refused = if data.is_empty() { r[7] != 0 } else { r[7] == 0xff };
                return if refused { Err(Error::Rejected("the keyboard rejected the command".into())) } else { Ok(r[8..8 + size].to_vec()) };
            }
        }
        Err(Error::Offline)
    }

    fn part(&self) -> usize {
        PART.min(self.model.size - 8)
    }

    fn put(&self, offset: u16, data: &[u8]) -> Result<()> {
        self.ask(command::SET_CONFIG, offset, data.len(), data).map(drop)
    }

    /// `parts`: offset and data.
    fn store(&self, parts: &[(u16, &[u8])]) -> Result<()> {
        self.ask(self.newer() | command::BEGIN, 0, 0, &[])?;
        let sent = parts.iter().try_for_each(|(at, data)| self.put(*at, data));
        let ended = self.ask(self.newer() | command::END, 0, 0, &[]).map(drop);
        sent.and(ended)
    }

    /// Where the profile in use starts, and what is known of it.
    fn config(&self) -> Result<(u16, Vec<u8>)> {
        let unknown = || Err(Error::Rejected("unknown response".into()));
        let base = match self.model.profiles {
            true => match self.ask(command::CONFIG, 0, 1, &[])?[0] {
                p if p < PROFILES => p as u16 * PROFILE_SIZE,
                _ => return unknown(),
            },
            false => 0,
        };
        let len = if self.model.rates > 0 { at::RADIO_RATE + 1 } else { at::DEEP + 2 };
        let mut c = vec![];
        while c.len() < len {
            let size = (len - c.len()).min(self.part());
            c.extend(self.ask(command::CONFIG, base + c.len() as u16, size, &[])?);
        }
        if c[at::BRIGHTNESS] <= 4 && c[at::DELAY] <= 4 && c[at::DARK] <= 1 { Ok((base, c)) } else { unknown() }
    }

    fn change(&self, at: usize, v: &[u8]) -> Result<()> {
        let (base, c) = self.config()?;
        if c[at..].starts_with(v) { Ok(()) } else { self.store(&[(base + at as u16, v)]) }
    }

    fn effect_value(&self, c: &[u8]) -> Value {
        if c[at::DARK] == 1 {
            return json!({ "effect": "off" });
        }
        let all = effects(self.model.set);
        let code = c[at::MODE] & !AUDIO;
        let same = |f: &&Fx| f.code == code && f.id != "off";
        let one = c[at::RANDOM] == 0;
        let Some(f) = all.iter().filter(same).find(|f| (f.colors == 1) == one).or(all.iter().find(same)) else { return Value::Null };
        let mut v = json!({ "effect": f.id });
        if f.colors == 1 {
            v["colors"] = json!([hex(&[c[at::COLOR], c[at::COLOR + 1], c[at::COLOR + 2]])]);
        }
        if f.flags & DIR != 0 {
            v["direction"] = json!(1 + (c[at::DIRECTION] & 1));
        }
        v
    }

    fn put_effect(&self, v: &Value) -> Result<()> {
        let all = effects(self.model.set);
        let Some(f) = all.iter().find(|f| v["effect"] == f.id) else { return invalid("unknown effect") };
        let colors = match &v["colors"] {
            Value::Null => vec![],
            Value::Array(a) => a.iter().map(color).collect::<Result<Vec<_>>>()?,
            _ => return invalid("colors must be a list"),
        };
        if colors.len() != f.colors as usize {
            return invalid("wrong number of colors for this effect");
        }
        let way = whole(v.get("direction").filter(|_| f.flags & DIR != 0).unwrap_or(&json!(1)), 1, 2)? - 1;
        if f.id == "off" {
            return self.change(at::DARK, &[1]);
        }
        let (base, old) = self.config()?;
        let mut new = old.clone();
        (new[at::MODE], new[at::DIRECTION], new[at::RANDOM]) = (f.code, way, (f.colors == 0) as u8);
        if let [c] = colors[..] {
            new[at::COLOR..at::COLOR + 3].copy_from_slice(&c);
        }
        let mut parts: Vec<(u16, &[u8])> = vec![];
        if old[at::DARK] == 1 {
            parts.push((base + at::DARK as u16, &[0]));
        }
        if new != old || !parts.is_empty() {
            parts.push((base + at::MODE as u16, &new[at::MODE..at::COLOR + 3]));
        }
        if parts.is_empty() { Ok(()) } else { self.store(&parts) }
    }

    /// Percentage and whether it charges. Nothing while the keyboard sleeps.
    fn battery(&self) -> Option<(u8, bool)> {
        let b = self.ask(self.newer() | command::BATTERY, 0, 6, &[]).ok()?;
        (1..=100).contains(&b[0]).then_some((b[0], b[1] != 0))
    }
}

/// The time of `v` among those offered.
fn time(v: &Value, all: &[u16]) -> Result<[u8; 2]> {
    let n = number(v, 0.0, NEVER as f64)?;
    match all.iter().find(|t| **t as f64 == n) {
        Some(t) => Ok(t.to_le_bytes()),
        None => invalid("unknown time"),
    }
}

impl<P: Port> Driver for Cherry<P> {
    fn id(&self) -> String {
        format!("cherry-{:04x}", self.model.pid)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let (base, c) = self.config()?;
        let mut out = vec![];
        let mut s = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        if self.model.profiles {
            let options = (0..PROFILES).map(|n| opt(n, format!("Profile {}", n + 1))).collect();
            s(PROFILE, "Profile", "Profile", Kind::Choice { options }, json!(base / PROFILE_SIZE), "Everything else is saved to the selected profile.");
        }
        let options = effects(self.model.set).iter().map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, speed: false, direction: f.flags & DIR != 0, keys: false, exact: false }).collect();
        s(EFFECT, "Lighting", "Effect", Kind::Effect { options, keys: vec![] }, self.effect_value(&c), "");
        let range = || Kind::Range { min: 0.0, max: 4.0, step: 1.0, unit: "" };
        s(BRIGHTNESS, "Lighting", "Brightness", range(), json!(c[at::BRIGHTNESS]), "");
        // The keyboard counts from the fastest.
        s(PACE, "Lighting", "Speed", range(), json!(4 - c[at::DELAY]), "");
        if let Some(n) = c.get(self.model.rate_at()).filter(|n| **n < self.model.rates) {
            let options = HZ[..self.model.rates as usize].iter().enumerate().map(|(i, h)| opt(i, format!("{h} Hz"))).collect();
            s(RATE, "Performance", "Polling rate", Kind::Choice { options }, json!(n), "");
        }
        if self.model.sleeps() {
            let word = |at: usize| u16::from_le_bytes([c[at], c[at + 1]]);
            let (sleep, deep) = (word(at::SLEEP), word(at::DEEP));
            // Any other number is not a time.
            if matches!(sleep, 0 | 30..=300) && matches!(deep, NEVER | 15..=300) {
                let name = |n: u16, unit| if matches!(n, 0 | NEVER) { "Never".into() } else { format!("{n} {unit}") };
                s(SLEEP, "Power", "Sleep when idle after", Kind::Choice { options: SLEEPS.map(|n| opt(n, name(n, "s"))).to_vec() }, json!(sleep), "");
                s(DEEP, "Power", "Deep sleep when idle after", Kind::Choice { options: DEEPS.map(|n| opt(n, name(n, "min"))).to_vec() }, json!(deep), "");
            }
        }
        if self.model.link != Cable
            && let Some((n, charging)) = self.battery()
        {
            s("battery", "Information", "Battery", Kind::Info, json!(format!("{n} %{}", if charging { ", charging" } else { "" })), "");
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match id {
            PROFILE if self.model.profiles => self.put(0, &[whole(v, 0, PROFILES - 1)?]),
            EFFECT => self.put_effect(v),
            BRIGHTNESS => self.change(at::BRIGHTNESS, &[whole(v, 0, 4)?]),
            PACE => self.change(at::DELAY, &[4 - whole(v, 0, 4)?]),
            RATE if self.model.rates > 0 => {
                let n = whole(v, 0, self.model.rates - 1)?;
                self.put(self.config()?.0 + self.model.rate_at() as u16, &[n])
            }
            SLEEP if self.model.sleeps() => self.change(at::SLEEP, &time(v, &SLEEPS)?),
            DEEP if self.model.sleeps() => self.change(at::DEEP, &time(v, &DEEPS)?),
            _ => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct State {
        config: Vec<u8>,
        replies: VecDeque<Vec<u8>>,
        log: Vec<Vec<u8>>,
        size: usize,
        asleep: bool,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (s.size, 4));
            assert_eq!(u16::from_le_bytes([d[1], d[2]]), d[3..].iter().map(|b| *b as u16).sum::<u16>());
            let (size, offset) = (d[4] as usize, u16::from_le_bytes([d[5], d[6]]) as usize);
            let mut r = d.to_vec();
            match d[3] & 0x7f {
                1 | 2 => s.log.push(d.to_vec()),
                5 => r[8..8 + size].copy_from_slice(&s.config[offset..offset + size]),
                6 => {
                    s.log.push(d.to_vec());
                    s.config[offset..offset + size].copy_from_slice(&d[8..8 + size]);
                }
                0x1a if s.asleep => r[7] = 0xff,
                0x1a => r[8..10].copy_from_slice(&[64, 1]),
                c => panic!("{c}"),
            }
            // A key pressed meanwhile.
            s.replies.extend([vec![1, 0, 0, 4, 0, 0, 0, 0, 0], r]);
            Ok(())
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            let Some(r) = self.0.borrow_mut().replies.pop_front() else { return Ok(0) };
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

    fn of(pid: u16) -> &'static Model {
        MODELS.iter().find(|m| m.pid == pid).unwrap()
    }

    fn fake(m: &Model) -> Fake {
        let mut config = vec![0; 0xc0];
        for p in config.chunks_mut(0x40) {
            p[1..9].copy_from_slice(&[3, 4, 2, 0, 0, 0xff, 0x80, 1]);
            p[0x22..0x26].copy_from_slice(&[60, 0, 0xe0, 0x10]);
            p[0x35..0x37].copy_from_slice(&[3, 4]);
        }
        Fake(RefCell::new(State { config, size: m.size, ..Default::default() }))
    }

    fn value(k: &mut Cherry<&Fake>, id: &str) -> Option<Value> {
        k.read().unwrap().into_iter().find(|s| s.id == id).map(|s| s.value)
    }

    #[test]
    fn mx_8_2() {
        let f = fake(of(0x01c3));
        let mut k = Cherry { io: &f, model: of(0x01c3) };
        for (id, v) in [(EFFECT, json!({ "effect": "static", "colors": ["#ff8001"] })), (BRIGHTNESS, json!(4)), (PACE, json!(2)), (SLEEP, json!(60)), (DEEP, json!(4320)), ("battery", json!("64 %, charging"))] {
            assert_eq!(value(&mut k, id), Some(v), "{id}");
        }
        k.write(SLEEP, &json!(30)).unwrap();
        k.write(DEEP, &json!(15)).unwrap();
        // The example of MX8.2ctl.
        let log = std::mem::take(&mut f.0.borrow_mut().log);
        assert_eq!(log.iter().map(|b| &b[..10]).collect::<Vec<_>>(), [
            &[4, 1, 0, 1, 0, 0, 0, 0, 0, 0], &[4, 0x9d, 0, 6, 2, 0x22, 0, 0x55, 0x1e, 0], &[4, 2, 0, 2, 0, 0, 0, 0, 0, 0],
            &[4, 1, 0, 1, 0, 0, 0, 0, 0, 0], &[4, 0x90, 0, 6, 2, 0x24, 0, 0x55, 0x0f, 0], &[4, 2, 0, 2, 0, 0, 0, 0, 0, 0],
        ]);
        k.write(EFFECT, &json!({ "effect": "off" })).unwrap();
        assert_eq!((value(&mut k, EFFECT), f.0.borrow().config[0x15]), (Some(json!({ "effect": "off" })), 1));
        k.write(EFFECT, &json!({ "effect": "wave", "direction": 2 })).unwrap();
        assert_eq!((f.0.borrow().config[..9].to_vec(), f.0.borrow().config[0x15]), (vec![0, 0, 4, 2, 1, 1, 0xff, 0x80, 1], 0));
        // The sound of the computer moves it: still the same effect.
        f.0.borrow_mut().config[1] = 0x56;
        assert_eq!(value(&mut k, EFFECT), Some(json!({ "effect": "xaga" })));
        f.0.borrow_mut().asleep = true;
        assert_eq!(value(&mut k, "battery"), None);
        f.0.borrow_mut().config[2] = 9;
        assert!(k.read().is_err() && k.write(BRIGHTNESS, &json!(1)).is_err());
    }

    #[test]
    fn profiles_and_rates() {
        // In pieces that fit in its reports.
        let f = fake(of(0x01f1));
        let mut k = Cherry { io: &f, model: of(0x01f1) };
        k.write(PROFILE, &json!(1)).unwrap();
        k.write(RATE, &json!(5)).unwrap();
        assert!(k.write(RATE, &json!(6)).is_err());
        k.write(EFFECT, &json!({ "effect": "rolling" })).unwrap();
        assert_eq!((value(&mut k, PROFILE), value(&mut k, RATE)), (Some(json!(1)), Some(json!(5))));
        assert_eq!((&f.0.borrow().config[0x41..0x49], f.0.borrow().config[0x76]), (&[9, 4, 2, 0, 1, 0xff, 0x80, 1][..], 5));
        assert_eq!(f.0.borrow().config[1], 3);
        let f = fake(of(0x0309));
        let mut k = Cherry { io: &f, model: of(0x0309) };
        k.write(EFFECT, &json!({ "effect": "meteor" })).unwrap();
        let log = &f.0.borrow().log;
        assert_eq!(log.iter().map(|b| &b[3..9]).collect::<Vec<_>>(), [&[0x81, 0, 0, 0, 0, 0], &[6, 8, 1, 0, 0, 0x28], &[0x82, 0, 0, 0, 0, 0]]);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        for m in &MODELS {
            crate::fuzz::contract(&mut Cherry { io: &fake(m), model: m }, &[]);
            let codes: std::collections::BTreeSet<_> = effects(m.set).iter().map(|f| f.code).collect();
            let known = match m.set {
                Set::Full => 18,
                Set::Xaga => 19,
                Set::Short => 10,
                Set::Lightning | Set::Flame | Set::New => 11,
                Set::Pro => 18,
            };
            assert_eq!(codes.len(), known, "{}", m.name);
        }
    }
}
