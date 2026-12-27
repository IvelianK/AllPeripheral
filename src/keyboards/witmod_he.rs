// SPDX-FileCopyrightText: 2026 vibudh007
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted in 2026. Origins and versions: THIRD_PARTY.md.
//! Keyboards with Witmod's program: Redragon K617M Fizz and those of other brands. Actuation, Rapid Trigger, lights and sleep. Protocol per
//! Dragon Driver, which only tried the K617M.
//!
//! Key functions and the color of each key can be sent but not read.

use super::{drunkdeer::changes, *};
use crate::keys::FN;
use serde_json::Map;
use std::time::{SystemTime, UNIX_EPOCH};

/// Those of Witmod's own library. The last three are the same keyboards when they are also a controller.
const IDS: [(u16, u16); 8] = [(0x0416, 0x7372), (0x0416, 0x7402), (0x1fc9, 0x0091), (0x4a4c, 0xe987), (0x4a4c, 0xe988), (0x0416, 0x7472), (0x0416, 0x7473), (0x0416, 0x7474)];
#[cfg(test)]
const NAME: &str = "Redragon K617M Fizz and other Witmod keyboards";
/// Names that the keyboard gives, with a plus sign if it has side lights, and the usage of each place of its matrix in the magnetic ones. Fn is 01.
const BOARDS: &str = include_str!("witmod_he.tsv");
const REDRAGON: &str = "7153_AUSHERGB";

mod op {
    pub const LINK: u8 = 0x01;
    pub const MODEL: u8 = 0x0d;
    pub const SLEEP: u8 = 0x14;
    pub const TRAVEL: u8 = 0x21;
}
/// Of `op::TRAVEL`.
const LIMIT: u8 = 4;
const KEY: u8 = 5;

#[cfg(test)]
const ROWS: usize = 6;
const COLUMNS: usize = 22;
/// Mode bits: press and release apart, and Rapid Trigger.
const APART: u8 = 1;
const RAPID: u8 = 0x0c;

const TRAVEL: &str = "witmod_travel";
const SLEEPS: [(&str, &str, usize); 2] = [("witmod_dim", "Turn off the lights when idle after", 9), ("witmod_sleep", "Sleep when idle after", 11)];
const MINUTES: [u16; 9] = [1, 2, 3, 5, 10, 15, 20, 30, 60];

/// Bytes of the light of a zone.
mod at {
    pub const MODE: usize = 6;
    /// Before the speed.
    pub const BRIGHT: usize = 7;
    pub const COLOR: usize = 9;
    pub const WAY: usize = 15;
    pub const RAINBOW: usize = 16;
    pub const END: usize = 18;
}

struct Zone {
    group: &'static str,
    /// Effect, brightness and speed.
    ids: [&'static str; 3],
    light: u8,
    modes: u8,
    len: u8,
}
const ZONES: [Zone; 2] = [
    Zone { group: "Lighting", ids: ["witmod_effect", "witmod_brightness", "witmod_speed"], light: 7, modes: 0x0a, len: 14 },
    Zone { group: "Side lights", ids: ["witmod_side_effect", "witmod_side_brightness", "witmod_side_speed"], light: 8, modes: 2, len: 13 },
];

fn effects(zone: usize) -> Vec<Fx> {
    let mut all = vec![fx("static", "Static", 0, 1, 0)];
    all.extend(if zone == 0 {
        [
            both!("breathing", "Breathing", 1, 0), both!("wave", "Wave", 2, DIR), both!("neon", "Neon", 3, 0), both!("radar", "Radar", 4, DIR), both!("snake", "Snake", 5, DIR), both!("reactive", "Reactive", 6, 0),
            both!("aurora", "Aurora", 7, DIR), both!("ripple", "Ripple", 8, 0), both!("twinkle", "Twinkle", 9, 0), both!("cross", "Cross", 11, 0), both!("typing", "Typing", 12, DIR), both!("ripples", "Automatic ripples", 14, 0),
            both!("stripes", "Stripes", 15, DIR), both!("fireworks", "Fireworks", 16, 0),
        ].concat()
    } else {
        let mut side = [both!("breathing", "Breathing", 1, 0), both!("wave", "Wave", 2, 0), both!("collision", "Collision", 3, 0), both!("neon", "Neon", 4, 0)].concat();
        side.push(fx("off", "Off", 5, 0, 0));
        side
    });
    all
}

/// The two directions of an effect, or their two other numbers.
fn ways(mode: u8) -> [u8; 2] {
    match mode {
        7 => [4, 5],
        12 => [2, 3],
        2 => [0, 1],
        _ => [6, 7],
    }
}

fn known(d: &DeviceInfo) -> bool {
    let id = (d.vendor_id(), d.product_id());
    let interface = if matches!(id, (0x0416, 0x7473 | 0x7474)) { 3 } else { 2 };
    IDS.contains(&id) && fits((interface, 0xff1b, 0x91), (d.interface_number(), d.usage_page(), d.usage()))
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    known(d).then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let io = crate::device::open(api, d).map_err(io)?;
    let mut b = [0; 4096];
    let ids = io.get_report_descriptor(&mut b).map(|n| crate::mice::report_ids(&b[..n.min(b.len())])).unwrap_or_default();
    let report = if ids.contains(&6) && !ids.contains(&1) { 6 } else { 1 };
    Ok(vec![Box::new(Witmod::new(io, report)?)])
}

#[cfg(test)]
pub fn count() -> usize {
    IDS.len()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    IDS.into_iter().map(|(v, p)| (v, p, NAME.into(), vec!["travel", "rapid", "light", "sleep", "battery"]))
}

#[cfg(test)]
pub fn fake(port: impl Port + 'static) -> Box<dyn Driver> {
    let (family, side, keys) = board("K980HERGB").unwrap();
    Box::new(Witmod { io: port, report: 1, family, side, keys })
}

type Board = (&'static str, bool, Vec<(Key, usize)>);

fn board(family: &str) -> Option<Board> {
    BOARDS.lines().filter_map(|l| l.split_once('\t')).find_map(|(names, matrix)| {
        let name = names.split(',').find(|n| n.trim_end_matches('+') == family)?;
        let place = |usage: u8| matrix.as_bytes().chunks(2).position(|c| c == format!("{usage:02x}").as_bytes());
        let found = keys::all().into_iter().filter_map(|k| {
            let at = if k.id == FN { place(1) } else { usages(k.id).iter().filter(|u| **u != 0).find_map(|u| place(*u)) };
            Some((k, at?))
        });
        Some((name.trim_end_matches('+'), name.ends_with('+'), keys::arranged(found.collect(), None)))
    })
}

struct Witmod<P: Port> {
    io: P,
    /// Of its messages, both ways.
    report: u8,
    family: &'static str,
    side: bool,
    /// With their place in the matrix.
    keys: Vec<(Key, usize)>,
}

fn unknown<T>() -> Result<T> {
    Err(Error::Rejected("unknown response".into()))
}

fn stays<T>() -> Result<T> {
    Err(Error::Rejected("it did not store the change".into()))
}

/// Mode, press, release, and the same two of Rapid Trigger, in tenths of a millimeter.
type Point = [u8; 5];

impl<P: Port> Witmod<P> {
    fn new(io: P, report: u8) -> Result<Self> {
        let mut k = Witmod { io, report, family: "", side: false, keys: vec![] };
        // Its date can arrive first, from another program's question.
        let r = k.ask(&[op::MODEL], |r| r[1] == op::MODEL && !r[6..].split(|b| *b == 0).next().unwrap_or_default().contains(&b':'))?;
        let text = r[6..].split(|b| *b == 0).next().unwrap_or_default();
        let family = text.split(|b| *b == b',').filter(|f| !f.is_empty()).nth(4).and_then(|f| std::str::from_utf8(f).ok()).unwrap_or_default();
        let Some(board) = board(family) else { return Err(Error::Rejected("unknown model".into())) };
        (k.family, k.side, k.keys) = board;
        Ok(k)
    }

    fn send(&self, data: &[u8]) -> Result<()> {
        self.io.write(&packet(64, &[(0, &[self.report]), (1, data)]))
    }

    fn once(&self, data: &[u8], mine: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
        drain(&self.io)?;
        self.send(data)?;
        for _ in 0..64 {
            let mut r = [0; 65];
            let n = self.io.read(&mut r, 1000)?;
            if n == 0 {
                break;
            }
            if n >= at::END && r[0] == self.report && mine(&r[..n]) {
                return Ok(r[..64].to_vec());
            }
        }
        Err(Error::Offline)
    }

    fn ask(&self, data: &[u8], mine: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
        self.once(data, &mine).or_else(|_| self.once(data, &mine))
    }

    /// It does not answer to some changes, and it can take a moment to store them.
    fn stored<T>(&self, read: impl Fn() -> Result<T>, done: impl Fn(&T) -> bool) -> Result<()> {
        for _ in 0..5 {
            if done(&read()?) {
                return Ok(());
            }
            self.io.pause(50);
        }
        stays()
    }

    fn limit(&self) -> Result<u8> {
        match self.ask(&[op::TRAVEL, 0, 0, 0, 0x18, LIMIT], |r| r[1] == op::TRAVEL && r[6] == LIMIT)?[7] {
            0 => unknown(),
            n => Ok(n),
        }
    }

    fn point(&self, place: usize) -> Result<Point> {
        let ask = || self.once(&[op::TRAVEL, 0, 0, 0, 0x18, KEY, (place / COLUMNS) as u8, (place % COLUMNS) as u8], |r| r[1] == op::TRAVEL && r[6] == KEY);
        // The answer does not say which key it is from: another question in between takes away the late one.
        let r = ask().or_else(|_| self.limit().and_then(|_| ask()))?;
        let p = [r[7], r[8], r[9], r[10], r[11]];
        if matches!(p[0] & !APART, 0 | RAPID) { Ok(p) } else { unknown() }
    }

    fn read_travel(&self) -> Result<Setting> {
        let max = self.limit()? as f64 / 10.0;
        let mut value = Map::new();
        for (k, place) in &self.keys {
            let p = self.point(*place)?;
            let mm = |n: u8| n.max(1) as f64 / 10.0;
            value.insert(k.id.to_string(), json!({ "act": mm(p[1]), "rt": p[0] & RAPID != 0, "down": mm(p[3]), "up": mm(p[4]) }));
        }
        Ok(Setting { id: TRAVEL, group: "Keys", label: "Actuation and Rapid Trigger".into(), kind: Kind::KeyTravel { keys: self.keys.iter().map(|k| k.0.clone()).collect(), max }, value: value.into(), help: "" })
    }

    fn put_travel(&self, v: &Value) -> Result<()> {
        let max = self.limit()? as f64 / 10.0;
        let tenths = |v: &Value| number(v, 0.1, max).map(|n| (n * 10.0).round() as u8);
        let mut wanted: Vec<(Point, Vec<usize>)> = vec![];
        for (place, fields) in changes(&self.keys, v)? {
            let old = self.point(place)?;
            let mut p = old.map(|n| n.max(1));
            p[0] = old[0] & RAPID;
            for (f, v) in fields {
                match f.as_str() {
                    "act" => (p[1], p[2]) = (tenths(v)?, tenths(v)?),
                    "down" => p[3] = tenths(v)?,
                    "up" => p[4] = tenths(v)?,
                    "rt" => p[0] = if v.as_bool().map_or_else(|| invalid("rt must be true or false"), Ok)? { RAPID } else { 0 },
                    _ => return invalid("unknown field"),
                }
            }
            if p[1] != p[2] || p[0] != 0 && p[3] != p[4] {
                p[0] |= APART;
            }
            if (p[0] & RAPID, &p[1..]) == (old[0] & RAPID, &old[1..]) {
                continue;
            }
            match wanted.iter_mut().find(|w| w.0 == p) {
                Some(w) => w.1.push(place),
                None => wanted.push((p, vec![place])),
            }
        }
        for (p, places) in wanted {
            let mut b = packet(32, &[(0, &[op::TRAVEL, 0, 0, 0, 0x18, p[0]]), (28, &p[1..])]);
            for place in &places {
                b[6 + place % COLUMNS] |= 1 << (place / COLUMNS);
            }
            self.send(&b)?;
            for place in places {
                self.stored(|| self.point(place), |now| *now == p)?;
            }
        }
        Ok(())
    }

    fn zones(&self) -> impl Iterator<Item = (usize, &'static Zone)> {
        ZONES.iter().enumerate().take(1 + self.side as usize)
    }

    fn light(&self, z: &Zone) -> Result<Vec<u8>> {
        self.ask(&[z.light, 1], |r| r[1] == z.light)
    }

    /// The effects that it has, and the most that its brightness and speed reach.
    fn modes(&self, z: &Zone) -> Result<(Vec<u8>, [u8; 2])> {
        let r = self.ask(&[z.modes], |r| r[1] == z.modes)?;
        let mark = |b: &u8| matches!(b, 0xa5 | 0x5a);
        let Some(end) = r[6..].iter().position(mark) else { return unknown() };
        let mut rest = r[6 + end..].iter().copied().skip_while(mark);
        let (Some(bright), Some(fast)) = (rest.next(), rest.next()) else { return unknown() };
        Ok((r[6..6 + end].to_vec(), [bright, fast]))
    }

    fn put_light(&self, z: &Zone, b: &[u8]) -> Result<()> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as u16);
        let mut new = packet(63, &[(0, &[z.light, 0, 0, 0, z.len]), (5, &b[at::MODE..at::END]), (61, &now.to_be_bytes())]);
        if b[at::MODE] == 0 {
            new[at::RAINBOW - 1] = 0;
        }
        self.send(&new)?;
        // An effect without colors or direction may not keep those.
        let len = if b[at::MODE] == 0 || b[at::RAINBOW] == 0 { at::COLOR + 3 } else { at::COLOR };
        self.stored(|| self.light(z), |r| r[at::MODE..len] == b[at::MODE..len])
    }

    fn put_effect(&self, zone: usize, z: &Zone, v: &Value) -> Result<()> {
        let all = effects(zone);
        let Some(f) = all.iter().find(|f| v["effect"] == f.id) else { return invalid("unknown effect") };
        if !self.modes(z)?.0.contains(&f.code) {
            return invalid("unknown effect");
        }
        let colors = match &v["colors"] {
            Value::Null => vec![],
            Value::Array(a) => a.iter().map(color).collect::<Result<Vec<_>>>()?,
            _ => return invalid("colors must be a list"),
        };
        if colors.len() != f.colors as usize {
            return invalid("wrong number of colors for this effect");
        }
        let mut b = self.light(z)?;
        if f.flags & DIR != 0 {
            let back = match &v["direction"] {
                Value::Null => false,
                d if *d == 1 => false,
                d if *d == 2 => true,
                _ => return invalid("unknown effect"),
            };
            if b[at::MODE] != f.code || back != backwards(&b) {
                b[at::WAY] = ways(f.code)[back as usize];
            }
        }
        b[at::MODE] = f.code;
        b[at::RAINBOW] = (f.colors == 0) as u8;
        if let [c] = colors[..] {
            b[at::COLOR..at::COLOR + 3].copy_from_slice(&c);
        }
        self.put_light(z, &b)
    }

    fn sleep(&self) -> Result<Vec<u8>> {
        self.ask(&[op::SLEEP, 2, 0, 0, 1], |r| r[1..3] == [op::SLEEP, 2])
    }
}

/// The second direction, or its other number.
fn backwards(b: &[u8]) -> bool {
    let [first, second] = ways(b[at::MODE]);
    b[at::WAY] == second || first == 6 && b[at::WAY] == 1
}

fn shown(zone: usize, b: &[u8]) -> Value {
    let one = b[at::MODE] == 0 || b[at::RAINBOW] == 0;
    let Some(f) = effects(zone).into_iter().find(|f| f.code == b[at::MODE] && (f.id == "off" || (f.colors == 1) == one)) else { return Value::Null };
    let mut v = json!({ "effect": f.id });
    if f.colors == 1 {
        v["colors"] = json!([hex(&[b[at::COLOR], b[at::COLOR + 1], b[at::COLOR + 2]])]);
    }
    if f.flags & DIR != 0 {
        v["direction"] = json!(if backwards(b) { 2 } else { 1 });
    }
    v
}

impl<P: Port> Driver for Witmod<P> {
    fn id(&self) -> String {
        format!("witmod-{}", self.family.to_lowercase())
    }
    fn name(&self) -> String {
        if self.family == REDRAGON { "Redragon K617M Fizz".into() } else { format!("Witmod keyboard {}", self.family) }
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = vec![];
        if !self.keys.is_empty() {
            out.push(self.read_travel()?);
        }
        let mut s = |id, group, label: &str, kind, value| out.push(Setting { id, group, label: label.into(), kind, value, help: "" });
        for (zone, z) in self.zones() {
            let (modes, most) = self.modes(z)?;
            let b = self.light(z)?;
            let options: Vec<_> = effects(zone).iter().filter(|f| modes.contains(&f.code)).map(|f| EffectOpt { value: f.id, label: f.label, colors: f.colors, speed: false, direction: f.flags & DIR != 0, keys: false, exact: false }).collect();
            if options.is_empty() {
                return unknown();
            }
            s(z.ids[0], z.group, "Effect", Kind::Effect { options, keys: vec![] }, shown(zone, &b));
            for (n, label) in ["Brightness", "Speed"].into_iter().enumerate().filter(|(n, _)| most[*n] > 0) {
                let max = most[n].max(b[at::BRIGHT + n]) as f64 + 1.0;
                s(z.ids[1 + n], z.group, label, Kind::Range { min: 1.0, max, step: 1.0, unit: "" }, json!(b[at::BRIGHT + n] as u16 + 1));
            }
        }
        let b = self.sleep()?;
        for (id, label, at) in SLEEPS {
            let now = u16::from_be_bytes([b[at], b[at + 1]]);
            s(id, "Power", label, Kind::Choice { options: MINUTES.map(|n| opt(n, format!("{n} min"))).to_vec() }, json!(MINUTES.iter().find(|n| **n * 60 == now)));
        }
        let b = self.ask(&[op::LINK, 0, 0, 0, 1], |r| r[1] == op::LINK && r[5] != 0)?;
        // By cable it is not the one of the battery.
        if b[11] != 0 && b[10] <= 100 {
            s("battery", "Information", "Battery", Kind::Info, json!(format!("{} %", b[10])));
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some((zone, z, what)) = self.zones().find_map(|(n, z)| Some((n, z, z.ids.iter().position(|i| *i == id)?))) {
            let Some(what) = what.checked_sub(1) else { return self.put_effect(zone, z, v) };
            let mut b = self.light(z)?;
            let most = self.modes(z)?.1[what].max(b[at::BRIGHT + what]);
            let n = number(v, 1.0, most as f64 + 1.0)?;
            if n.fract() != 0.0 {
                return invalid("must be a whole number");
            }
            b[at::BRIGHT + what] = (n - 1.0) as u8;
            return self.put_light(z, &b);
        }
        if id == TRAVEL && !self.keys.is_empty() {
            return self.put_travel(v);
        }
        let Some((.., at)) = SLEEPS.iter().find(|s| s.0 == id) else { return invalid("unknown setting") };
        let Some(n) = MINUTES.iter().find(|n| *v == **n) else { return invalid("unknown time") };
        let mut b = self.sleep()?;
        b[*at..at + 2].copy_from_slice(&(n * 60).to_be_bytes());
        self.ask(&[&[op::SLEEP, 1, 0, 0, 1, 0, 0, 0], &b[9..14]].concat(), |r| r[1..3] == [op::SLEEP, 0])?;
        self.stored(|| self.sleep(), |r| r[9..14] == b[9..14])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque};

    struct State {
        family: &'static str,
        keys: Vec<Point>,
        lights: [Vec<u8>; 2],
        sleep: [u8; 5],
        radio: u8,
        replies: VecDeque<Vec<u8>>,
        writes: Vec<Vec<u8>>,
        stuck: bool,
        /// Answer of a key that arrives after the wait is over, with the next one.
        late: Option<Vec<Vec<u8>>>,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (64, 1));
            let mut r = |parts: &[(usize, &[u8])]| s.replies.extend([packet(64, &[(0, &[1, 0x99])]), packet(64, &[(0, &[1, d[1]])]), packet(64, parts)][..].iter().filter(|p| p[1] == 0x99 || p[2..] != [0; 62]).cloned());
            match (d[1], d[2]) {
                (0x0d, 0) => {
                    r(&[(0, &[1, 0x0d]), (6, b"Apr 9 2024,11:08:13")]);
                    r(&[(0, &[1, 0x0d]), (6, format!("M484,20,KB,FR,{},V1_11_27", s.family).as_bytes())]);
                }
                (1, 0) => r(&[(0, &[1, 1, 0, 0, 0, 8, 1, 0, 0, 2, 100, s.radio, 4])]),
                // The list of the source's test.
                (0x0a, 0) => r(&[(0, &[1, 0x0a]), (6, &[2, 1, 3, 9, 4, 0, 14, 15, 6, 7, 11, 12, 16, 8, 10, 0xa5, 0x5a, 4, 4])]),
                (2, 0) => r(&[(0, &[1, 2]), (6, &[0, 1, 2, 3, 4, 5, 0xa5, 0x5a, 4, 4])]),
                (7 | 8, 1) => r(&[(0, &[1, d[1]]), (6, &s.lights[d[1] as usize - 7])]),
                (0x14, 2) => r(&[(0, &[1, 0x14, 2]), (9, &s.sleep)]),
                (0x14, 1) => {
                    s.writes.push(d[..14].to_vec());
                    s.sleep.copy_from_slice(&d[9..14]);
                    s.replies.push_back(packet(64, &[(0, &[1, 0x14, 0])]));
                }
                (0x21, 0) => {
                    assert_eq!(d[3..6], [0, 0, 0x18]);
                    match d[6] {
                        4 => r(&[(0, &[1, 0x21]), (6, &[4, 38])]),
                        5 => r(&[(0, &[1, 0x21]), (6, &[5]), (7, &s.keys[d[7] as usize * COLUMNS + d[8] as usize])]),
                        mode @ (0 | 1 | 0x0c | 0x0d) => {
                            s.writes.push(d[..33].to_vec());
                            for place in (0..ROWS * COLUMNS).filter(|p| !s.stuck && d[7 + p % COLUMNS] & 1 << (p / COLUMNS) != 0) {
                                s.keys[place] = [mode, d[29], d[30], d[31], d[32]];
                            }
                        }
                        n => panic!("{n}"),
                    }
                }
                (7 | 8, 0) => {
                    s.writes.push(d[..18].to_vec());
                    s.lights[d[1] as usize - 7] = d[6..18].to_vec();
                }
                c => panic!("{c:?}"),
            }
            match &mut s.late {
                Some(late) if late.is_empty() && (d[1], d[6]) == (0x21, 5) => late.extend(s.replies.drain(..)),
                Some(late) if !late.is_empty() => {
                    late.drain(..).rev().for_each(|r| s.replies.push_front(r));
                    s.late = None;
                }
                _ => {}
            }
            Ok(())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            let r = self.0.borrow_mut().replies.pop_front().unwrap_or_default();
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn device(family: &'static str) -> Fake {
        // The key, the light and the sleep of the source's tests.
        let lights = [vec![3, 3, 1, 1, 2, 3, 4, 5, 6, 7, 8, 9], vec![2, 3, 1, 1, 2, 3, 4, 5, 6, 0, 0, 9]];
        Fake(RefCell::new(State { family, keys: vec![[13, 31, 30, 2, 3]; ROWS * COLUMNS], lights, sleep: [2, 0x58, 0, 30, 1], radio: 0, replies: VecDeque::new(), writes: vec![], stuck: false, late: None }))
    }

    fn value(k: &mut Witmod<&Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn boards() {
        let (name, side, keys) = board(REDRAGON).unwrap();
        assert_eq!((name, side, keys.len()), (REDRAGON, false, 61));
        // Escape, backslash and Fn, where the source says.
        for (id, place) in [(110, COLUMNS), (42, 2 * COLUMNS + 14), (FN, 5 * COLUMNS + 10)] {
            assert_eq!(keys.iter().find(|k| k.0.id == id).unwrap().1, place, "{id}");
        }
        assert!(board("K980HERGB").unwrap().1 && board("GK310").unwrap().2.is_empty() && board("").is_none() && board("K980").is_none());
        for l in BOARDS.lines() {
            let (names, matrix) = l.split_once('\t').unwrap();
            assert!(matches!(matrix.len(), 0 | 264), "{names}");
            for n in names.split(',') {
                let mut places: Vec<_> = board(n.trim_end_matches('+')).unwrap().2.iter().map(|k| k.1).collect();
                places.sort_unstable();
                assert!((matrix.is_empty() || places.len() > 15) && places.windows(2).all(|w| w[0] != w[1]), "{n}");
            }
        }
        assert!(Witmod::new(&device("OTHER"), 1).is_err());
    }

    #[test]
    fn travel() {
        let f = device(REDRAGON);
        let mut k = Witmod::new(&f, 1).unwrap();
        // Escape, Tab and right Control, as in the source: 1.5 mm, and Rapid Trigger with 0.2 and 0.3.
        assert_eq!(value(&mut k, TRAVEL)["110"], json!({ "act": 3.1, "rt": true, "down": 0.2, "up": 0.3 }));
        k.write(TRAVEL, &json!({ "110": { "act": 1.5 }, "16": { "act": 1.5 }, "64": { "act": 1.5 } })).unwrap();
        let mut sent = vec![1, 0x21, 0, 0, 0, 0x18, 0x0d];
        sent.resize(33, 0);
        (sent[7], sent[19]) = (0b110, 0b100000);
        sent[29..].copy_from_slice(&[15, 15, 2, 3]);
        assert_eq!(f.0.borrow().writes, [sent]);
        k.write(TRAVEL, &json!({ "110": { "rt": false } })).unwrap();
        k.write(TRAVEL, &json!({ "16": { "up": 0.2 } })).unwrap();
        assert_eq!((f.0.borrow().keys[COLUMNS], f.0.borrow().keys[2 * COLUMNS]), ([0, 15, 15, 2, 3], [0x0c, 15, 15, 2, 2]));
        // Press and release stay apart if they were.
        k.write(TRAVEL, &json!({ "17": { "rt": false } })).unwrap();
        assert_eq!(f.0.borrow().keys[2 * COLUMNS + 1], [1, 31, 30, 2, 3]);
        for bad in [json!({ "act": 3.9 }), json!({ "up": 0 }), json!({ "rt": 1 }), json!({ "x": 1 })] {
            assert!(k.write(TRAVEL, &json!({ "17": bad })).is_err());
        }
        f.0.borrow_mut().stuck = true;
        assert!(matches!(k.write(TRAVEL, &json!({ "17": { "act": 1.0 } })), Err(Error::Rejected(_))));
        f.0.borrow_mut().keys[COLUMNS] = [2, 1, 1, 1, 1];
        assert!(k.read().is_err());
    }

    #[test]
    fn an_answer_that_arrives_late_is_not_of_another_key() {
        let f = device(REDRAGON);
        let mut k = Witmod::new(&f, 1).unwrap();
        f.0.borrow_mut().keys[COLUMNS] = [0, 9, 9, 1, 1];
        let right = value(&mut k, TRAVEL);
        f.0.borrow_mut().late = Some(vec![]);
        assert_eq!(value(&mut k, TRAVEL), right);
        assert!(f.0.borrow().late.is_none());
    }

    #[test]
    fn lights_and_sleep() {
        let f = device("K980HERGB");
        let mut k = Witmod::new(&f, 1).unwrap();
        assert_eq!((value(&mut k, "witmod_effect"), value(&mut k, "witmod_brightness"), value(&mut k, "witmod_speed")), (json!({ "effect": "neon" }), json!(4), json!(2)));
        assert_eq!(value(&mut k, "witmod_side_effect"), json!({ "effect": "wave-color", "colors": ["#010203"] }));
        assert_eq!((value(&mut k, "witmod_dim"), value(&mut k, "witmod_sleep")), (json!(10), json!(null)));
        k.write("witmod_brightness", &json!(5)).unwrap();
        k.write("witmod_effect", &json!({ "effect": "radar-color", "colors": ["#0a0b0c"], "direction": 2 })).unwrap();
        k.write("witmod_side_effect", &json!({ "effect": "off" })).unwrap();
        k.write("witmod_sleep", &json!(5)).unwrap();
        assert_eq!(f.0.borrow().writes, [
            vec![1, 7, 0, 0, 0, 14, 3, 4, 1, 1, 2, 3, 4, 5, 6, 7, 8, 9], vec![1, 7, 0, 0, 0, 14, 4, 4, 1, 10, 11, 12, 4, 5, 6, 7, 0, 9],
            vec![1, 8, 0, 0, 0, 13, 5, 3, 1, 1, 2, 3, 4, 5, 6, 0, 1, 9], vec![1, 0x14, 1, 0, 0, 1, 0, 0, 0, 2, 0x58, 1, 0x2c, 1],
        ]);
        for v in [json!({ "effect": "wave", "direction": 2 }), json!({ "effect": "static", "colors": ["#0a0b0c"] }), json!({ "effect": "aurora", "direction": 1 })] {
            k.write("witmod_effect", &v).unwrap();
            assert_eq!(value(&mut k, "witmod_effect"), v);
        }
        // It does not say that it has this one, and nobody can read the colors of the custom one.
        assert!(k.write("witmod_effect", &json!({ "effect": "snake" })).is_err() && k.write("witmod_brightness", &json!(6)).is_err());
        f.0.borrow_mut().lights[0][0] = 10;
        assert_eq!(value(&mut k, "witmod_effect"), json!(null));
        f.0.borrow_mut().radio = 1;
        assert_eq!(value(&mut k, "battery"), json!("100 %"));
        assert!(!Witmod::new(&device("GK310"), 1).unwrap().read().unwrap().iter().any(|s| s.id == TRAVEL));
    }

    #[test]
    fn what_is_offered_and_only_that() {
        for family in ["K980HERGB", "GK310"] {
            crate::fuzz::contract(&mut Witmod::new(&device(family), 1).unwrap(), &[]);
        }
    }
}
