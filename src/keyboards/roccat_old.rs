// SPDX-FileCopyrightText: 2010-2019 Stefan Achatz
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! ROCCAT Arvo, Isku, Ryos, Sova, Skeltr and Suora: profile, lights and the keys that game mode turns off, per roccat-tools.
//! Each profile keeps its blocks, which are read whole and written back with a single field changed.

use super::*;
use crate::headsets::{Input, check};

const VID: u16 = 0x1e7d;

struct Board {
    pid: u16,
    name: &'static str,
    link: Talk,
    light: Option<&'static Light>,
}

#[derive(Clone, Copy, PartialEq)]
enum Talk {
    /// Length of the report with the profile, and the report and the request of the keys turned off.
    Blocks(usize, [u8; 2]),
    /// Reports of a single byte.
    Arvo,
    /// Everything through one report, without profiles.
    Suora,
}

struct Light {
    report: u8,
    ask: u8,
    len: usize,
    bright: usize,
    /// Brightness once idle, where there is one.
    dim: Option<usize>,
    /// Minutes.
    idle: usize,
    effect: Option<Effect>,
}

struct Effect {
    at: usize,
    /// On some the second byte says that it pulses.
    codes: &'static [(EffectOpt, &'static [u8])],
    /// And what the slowest is.
    speed: Option<(usize, u8)>,
    /// First light and how many there are, and what goes before its color so that it is not one of a palette.
    colors: Option<(usize, usize, u8)>,
    /// What says that the color is not one of a palette.
    own: Option<usize>,
}

const fn opt_of(value: &'static str, label: &'static str, colors: u8, speed: bool) -> EffectOpt {
    EffectOpt { value, label, colors, speed, direction: false, keys: false, exact: false }
}

static ISKU: Light = Light { report: 0x10, ask: 0x70, len: 10, bright: 5, dim: Some(6), idle: 7, effect: None };
static RYOS: Light = Light { report: 0x0d, ask: 0xb1, len: 16, bright: 3, dim: Some(4), idle: 5, effect: None };
static ISKU_FX: Light = Light {
    report: 0x10, ask: 0x70, len: 16, bright: 10, dim: Some(11), idle: 12,
    effect: Some(Effect {
        at: 3, speed: None, colors: Some((6, 1, 0)), own: Some(5),
        codes: &[(opt_of("off", "Off", 0, false), &[0]), (opt_of("static", "Static", 1, false), &[1, 0]), (opt_of("breathing", "Breathing", 1, false), &[1, 1])],
    }),
};
/// Its color goes through a table of its own calibration.
static RYOS_FX: Light = Light {
    report: 0x0d, ask: 0xb1, len: 32, bright: 3, dim: Some(4), idle: 5,
    effect: Some(Effect {
        at: 7, speed: Some((9, 1)), colors: None, own: None,
        codes: &[
            (opt_of("off", "Off", 0, false), &[0]), (opt_of("static", "Static", 0, false), &[1]), (opt_of("blink", "Blink", 0, true), &[2]), (opt_of("breathing", "Breathing", 0, true), &[3]),
            (opt_of("heartbeat", "Heartbeat", 0, true), &[4]), (opt_of("fade", "Fade", 0, true), &[0x0a]),
        ],
    }),
};
static SOVA: Light = Light {
    report: 0x0d, ask: 0xb1, len: 160, bright: 11, dim: None, idle: 13,
    effect: Some(Effect {
        at: 4, speed: Some((5, 0)), colors: None, own: None,
        codes: &[
            (opt_of("off", "Off", 0, false), &[0]), (opt_of("static", "Static", 0, false), &[1]), (opt_of("blink", "Blink", 0, true), &[2]), (opt_of("breathing", "Breathing", 0, true), &[3]),
            (opt_of("heartbeat", "Heartbeat", 0, true), &[4]), (opt_of("pulse", "Pulse", 0, true), &[5]), (opt_of("heatmap", "Heatmap", 0, true), &[6]),
        ],
    }),
};
static SKELTR: Light = Light {
    report: 0x10, ask: 0x70, len: 36, bright: 31, dim: None, idle: 33,
    effect: Some(Effect {
        at: 4, speed: Some((5, 0)), colors: Some((11, 5, 30)), own: None,
        codes: &[
            (opt_of("off", "Off", 0, false), &[0]), (opt_of("static", "Static", 1, false), &[1]), (opt_of("blink", "Blink", 1, true), &[2]), (opt_of("breathing", "Breathing", 1, true), &[4]),
            (opt_of("pulse", "Pulse", 1, true), &[5]), (opt_of("heartbeat", "Heartbeat", 1, true), &[6]), (opt_of("fade", "Fade", 1, true), &[7]), (opt_of("heatmap", "Heatmap", 1, true), &[8]),
        ],
    }),
};

const fn board(pid: u16, name: &'static str, profile: usize, mask: [u8; 2], light: &'static Light) -> Board {
    Board { pid, name, link: Talk::Blocks(profile, mask), light: Some(light) }
}
static BOARDS: [Board; 13] = [
    Board { pid: 0x30d4, name: "ROCCAT Arvo", link: Talk::Arvo, light: None },
    board(0x319c, "ROCCAT Isku", 3, [7, 0x50], &ISKU),
    board(0x3264, "ROCCAT Isku FX", 3, [7, 0x50], &ISKU_FX),
    board(0x3138, "ROCCAT Ryos MK", 3, [0x0c, 0xb0], &RYOS),
    board(0x31ce, "ROCCAT Ryos MK Glow", 3, [0x0c, 0xb0], &RYOS),
    board(0x3232, "ROCCAT Ryos MK Pro", 3, [0x0c, 0xb0], &RYOS),
    board(0x3106, "ROCCAT Ryos TKL", 3, [0x0c, 0xb0], &RYOS),
    board(0x316a, "ROCCAT Ryos TKL Pro", 3, [0x0c, 0xb0], &RYOS),
    board(0x2fda, "ROCCAT Ryos MK FX", 3, [0x0c, 0xb0], &RYOS_FX),
    board(0x2f76, "ROCCAT Sova", 4, [0x0c, 0xb0], &SOVA),
    board(0x2f94, "ROCCAT Sova MK", 4, [0x0c, 0xb0], &SOVA),
    board(0x2fc6, "ROCCAT Skeltr", 4, [7, 0x50], &SKELTR),
    Board { pid: 0x2fa8, name: "ROCCAT Suora", link: Talk::Suora, light: None },
];

const MODE: &str = "roccat_game_mode";
const DIM: &str = "roccat_dim";
const IDLE: &str = "roccat_idle";
/// Id, text, and its bit on the Arvo and on the others.
const OFF_KEYS: [(&str, &str, Option<u8>, u8); 6] = [
    ("roccat_no_tab", "Disable Tab", Some(4), 0),
    ("roccat_no_caps", "Disable Caps Lock", Some(3), 1),
    ("roccat_no_left_win", "Disable the left Windows key", Some(0), 2),
    ("roccat_no_right_win", "Disable the right Windows key", Some(1), 3),
    ("roccat_no_menu", "Disable the Menu key", Some(2), 4),
    ("roccat_no_shift", "Disable the left Shift", None, 5),
];
/// Effect and brightness of the Suora.
const SUORA: [EffectOpt; 3] = [opt_of("off", "Off", 0, false), opt_of("static", "Static", 0, false), opt_of("breathing", "Breathing", 0, false)];
const SUORA_PULSE: u8 = 0x0b;

pub fn link(d: &DeviceInfo) -> Option<Link> {
    (d.vendor_id() == VID && BOARDS.iter().any(|b| b.pid == d.product_id()) && d.interface_number() == if d.product_id() == 0x2fa8 { 2 } else { 0 })
        .then(|| Link { key: format!("{VID:04x}:{:04x}:{}", d.product_id(), d.serial_number().unwrap_or_default()), open })
}

/// Windows shows an interface as several devices, and only one has the reports.
fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    for d in all.iter().filter(|d| link(d).is_some_and(|l| l.key == key)) {
        let board = BOARDS.iter().find(|b| b.pid == d.product_id()).ok_or(Error::Offline)?;
        let Ok(io) = crate::device::open(api, d) else { continue };
        let k = Old { io, board, offers: vec![] };
        if k.probe().is_ok() {
            return Ok(vec![Box::new(k)]);
        }
    }
    Err(Error::Offline)
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    BOARDS.iter().map(|b| (VID, b.pid, b.name.into(), match b.link {
        Talk::Blocks(..) => vec!["profile light game"],
        Talk::Arvo => vec!["profile game"],
        Talk::Suora => vec!["light game"],
    })).collect::<Vec<_>>().into_iter()
}

#[cfg(test)]
pub fn count() -> usize {
    BOARDS.len()
}

#[cfg(test)]
pub fn fake(i: usize, io: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Old { io, board: &BOARDS[i], offers: vec![] })
}

struct Old<P: Port> {
    io: P,
    board: &'static Board,
    /// What the last read offered, to refuse a wrong value without asking the keyboard.
    offers: Vec<(&'static str, Kind)>,
}

fn sum(b: &[u8]) -> [u8; 2] {
    b[..b.len() - 2].iter().fold(0u16, |s, x| s.wrapping_add(*x as u16)).to_le_bytes()
}

fn range(max: u8, unit: &'static str) -> Kind {
    Kind::Range { min: 0.0, max: max as f64, step: 1.0, unit }
}

impl<P: Port> Old<P> {
    fn get(&self, report: u8, len: usize) -> Result<Vec<u8>> {
        let mut b = packet(len.max(64), &[(0, &[report])]);
        let n = self.io.get_feature(&mut b)?;
        if n < len || b[0] != report {
            return Err(Error::Rejected("unknown response".into()));
        }
        b.truncate(len);
        Ok(b)
    }

    /// Waits until the keyboard has done what it was told.
    fn done(&self) -> Result<()> {
        for _ in 0..10 {
            self.io.pause(150);
            match self.get(4, 3)?[1] {
                1 => return Ok(()),
                3 => {}
                _ => return Err(Error::Rejected("the keyboard rejected the command".into())),
            }
        }
        Err(Error::Rejected("the device is still busy".into()))
    }

    fn probe(&self) -> Result<()> {
        match self.board.link {
            Talk::Suora => self.suora(0x82, &[0; 6]).map(drop),
            _ => self.profile().map(drop),
        }
    }

    /// From 1.
    fn profile(&self) -> Result<u8> {
        let p = match self.board.link {
            Talk::Blocks(len, _) => self.get(5, len)?[2].wrapping_add(1),
            _ => self.get(7, 2)?[1],
        };
        if (1..=5).contains(&p) { Ok(p) } else { Err(Error::Rejected("unknown profile".into())) }
    }

    fn block(&self, [report, ask]: [u8; 2], len: usize) -> Result<Vec<u8>> {
        let p = self.profile()? - 1;
        self.io.feature(&[4, p, ask])?;
        self.done()?;
        let b = self.get(report, len)?;
        if b[1] as usize != len || b[2] != p || b[len - 2..] != sum(&b) {
            return Err(Error::Rejected("the configuration did not arrive complete".into()));
        }
        Ok(b)
    }

    fn put(&self, mut b: Vec<u8>) -> Result<()> {
        let (s, n) = (sum(&b), b.len());
        b[n - 2..].copy_from_slice(&s);
        self.io.feature(&b)?;
        self.done()
    }

    fn suora(&self, action: u8, data: &[u8; 6]) -> Result<[u8; 6]> {
        let mut b = [0; 9];
        b[1] = action;
        b[2..8].copy_from_slice(data);
        b[8] = b.iter().fold(0u8, |s, x| s.wrapping_add(*x)) ^ 0x8b;
        self.io.feature(&b)?;
        if action & 0x80 == 0 {
            return Ok(*data);
        }
        self.io.pause(100);
        let b = self.get(0, 9)?;
        // Without this it did not understand the question.
        if b[1] == 0 { Err(Error::Rejected("unknown response".into())) } else { Ok(b[2..8].try_into().unwrap()) }
    }

    fn settings(&self) -> Result<Vec<Setting>> {
        let toggle = |id, group, label: &str, on: Option<bool>| Setting { id, group, label: label.into(), kind: Kind::Toggle, value: json!(on), help: "" };
        let mode = |state: u8| toggle(MODE, "Game mode", "Game mode", [Some(false), Some(true)].get(state as usize).copied().flatten());
        let mut out = vec![];
        let (Talk::Blocks(..) | Talk::Arvo) = self.board.link else {
            let b = self.suora(0x88, &[0; 6])?;
            let options = Kind::Effect { options: SUORA.to_vec(), keys: vec![] };
            let value = SUORA.get(b[1] as usize).map(|e| json!({"effect": e.value, "colors": []}));
            out.push(Setting { id: "light", group: "Lighting", label: "Effect".into(), kind: options, value: json!(value), help: "" });
            // While it pulses it holds a number of its own.
            out.push(Setting { id: "brightness", group: "Lighting", label: "Brightness".into(), kind: range(10, ""), value: json!(Some(b[3]).filter(|n| *n <= 10)), help: "" });
            out.push(mode(self.suora(0x82, &[0; 6])?[0]));
            return Ok(out);
        };
        let options = (1..=5).map(|i| opt(i, i.to_string())).collect();
        out.push(Setting { id: "profile", group: "Profile", label: "Active profile".into(), kind: Kind::Choice { options }, value: json!(self.profile()?), help: crate::mice::OF_PROFILE });
        if let Some(l) = self.board.light {
            out.extend(l.read(&self.block([l.report, l.ask], l.len)?));
        }
        let mask = match self.board.link {
            Talk::Blocks(_, mask) => self.mask(mask)?[3],
            _ => {
                out.push(mode(self.get(3, 2)?[1]));
                self.mask([0; 2])?[1]
            }
        };
        out.extend(OFF_KEYS.iter().filter_map(|k| Some(toggle(k.0, "Game mode", k.1, Some(mask & 1 << self.bit(k)? != 0)))));
        Ok(out)
    }

    /// Keys that are off, one bit each.
    fn mask(&self, block: [u8; 2]) -> Result<Vec<u8>> {
        if self.board.link == Talk::Arvo { self.get(6, 2) } else { self.block(block, 6) }
    }

    fn bit(&self, k: &(&str, &str, Option<u8>, u8)) -> Option<u8> {
        if self.board.link == Talk::Arvo { k.2 } else { Some(k.3).filter(|b| !(*b == 1 && matches!(self.board.pid, 0x319c | 0x3264))) }
    }
}

impl Light {
    fn read(&self, b: &[u8]) -> Vec<Setting> {
        let s = |id, label: &str, kind: Kind, v: Value| Setting { id, group: "Lighting", label: label.into(), value: if check(&kind, &v).is_ok() { v } else { Value::Null }, kind, help: "" };
        let mut out = vec![];
        if let Some(e) = &self.effect {
            let value = e.codes.iter().find(|c| b[e.at..].starts_with(c.1)).map_or(Value::Null, |(o, _)| {
                let mut v = json!({"effect": o.value, "colors": []});
                if let Some((at, n, _)) = e.colors.filter(|_| o.colors == 1) {
                    let all: Vec<_> = (0..n).map(|i| &b[at + 1 + 4 * i..][..3]).collect();
                    // Each light has its own color: a single one cannot describe it.
                    if all.iter().any(|c| *c != all[0]) || e.own.is_some_and(|at| b[at] > 1) {
                        return Value::Null;
                    }
                    v["colors"] = json!([format!("#{:02x}{:02x}{:02x}", all[0][0], all[0][1], all[0][2])]);
                }
                if let Some((at, slow)) = e.speed.filter(|_| o.speed) {
                    v["speed"] = json!(b[at].wrapping_sub(slow).wrapping_add(1));
                }
                v
            });
            out.push(s("light", "Effect", Kind::Effect { options: e.codes.iter().map(|c| c.0.clone()).collect(), keys: vec![] }, value));
        }
        out.push(s("brightness", "Brightness", range(5, ""), json!(b[self.bright])));
        if let Some(at) = self.dim {
            out.push(s(DIM, "Brightness when idle", range(5, ""), json!(b[at])));
        }
        out.push(s(IDLE, if self.dim.is_some() { "Dim the lights when idle after" } else { "Turn off the lights when idle after" }, range(255, "min"), json!(b[self.idle])));
        out
    }

    fn write(&self, b: &mut [u8], id: &str, i: &Input) -> Result<()> {
        let at = match (id, &self.effect) {
            ("light", Some(e)) => {
                let Some((o, code)) = e.codes.iter().find(|c| c.0.value == i.effect) else { return invalid("unknown effect") };
                b[e.at..e.at + code.len()].copy_from_slice(code);
                if let Some((at, slow)) = e.speed.filter(|_| o.speed) {
                    b[at] = slow + i.speed - 1;
                }
                if let Some((at, n, index)) = e.colors.filter(|_| o.colors == 1) {
                    for light in b[at..at + 4 * n].chunks_mut(4) {
                        light.copy_from_slice(&[index, i.color[0], i.color[1], i.color[2]]);
                    }
                    if let Some(own) = e.own {
                        b[own] = 1;
                    }
                }
                return Ok(());
            }
            ("brightness", _) => self.bright,
            (DIM, _) => self.dim.unwrap_or(self.bright),
            (IDLE, _) => self.idle,
            _ => return invalid("unknown setting"),
        };
        b[at] = i.n as u8;
        Ok(())
    }
}

impl<P: Port> Driver for Old<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.board.pid)
    }
    fn name(&self) -> String {
        self.board.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }
    fn stored(&self, _: &str) -> bool {
        true
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let out = self.settings()?;
        self.offers = out.iter().map(|s| (s.id, s.kind.clone())).collect();
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if self.offers.is_empty() {
            self.read()?;
        }
        let Some((_, kind)) = self.offers.iter().find(|s| s.0 == id) else { return invalid("unknown setting") };
        let i = check(kind, v)?;
        let n = i.n as u8;
        match (self.board.link, id) {
            (Talk::Suora, MODE) => self.suora(2, &[n, 0, 0, 0, 0, 0]).map(drop),
            (Talk::Suora, _) => {
                let mut b = self.suora(0x88, &[0; 6])?;
                if id == "brightness" {
                    if b[1] == 2 {
                        return invalid("the current effect has no brightness");
                    }
                    b[3] = n;
                } else {
                    b[1] = SUORA.iter().position(|e| e.value == i.effect).unwrap_or(1) as u8;
                    b[3] = if b[1] == 2 { SUORA_PULSE } else { b[3].min(10) };
                }
                self.suora(8, &b).map(drop)
            }
            (Talk::Arvo, "profile") => self.io.feature(&[7, n]),
            (Talk::Arvo, MODE) => self.io.feature(&[3, n]),
            (Talk::Blocks(len, _), "profile") => {
                let mut b = self.get(5, len)?;
                b[2] = n - 1;
                self.io.feature(&b)?;
                self.done()
            }
            (link, _) => {
                if let Some(bit) = OFF_KEYS.iter().find(|k| k.0 == id).and_then(|k| self.bit(k)) {
                    let (block, at) = if let Talk::Blocks(_, b) = link { (b, 3) } else { ([0; 2], 1) };
                    let mut b = self.mask(block)?;
                    b[at] = b[at] & !(1 << bit) | n << bit;
                    return if link == Talk::Arvo { self.io.feature(&b) } else { self.put(b) };
                }
                let Some(l) = self.board.light else { return invalid("unknown setting") };
                let mut b = self.block([l.report, l.ask], l.len)?;
                l.write(&mut b, id, &i)?;
                self.put(b)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap};

    /// Keeps what it is told, by report. Profiles share their blocks, which say that they are of the one asked for.
    struct Fake {
        held: RefCell<HashMap<u8, Vec<u8>>>,
        sent: RefCell<Vec<Vec<u8>>>,
    }

    impl Port for &Fake {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn feature(&self, d: &[u8]) -> Result<()> {
            let mut held = self.held.borrow_mut();
            self.sent.borrow_mut().push(d.to_vec());
            match *d {
                [4, p, _] => held.iter_mut().filter(|b| b.1.len() > 4).for_each(|(_, b)| {
                    b[2] = p;
                    let (s, n) = (sum(b), b.len());
                    b[n - 2..].copy_from_slice(&s);
                }),
                [0, action, ..] => {
                    assert_eq!(d[8], d[..8].iter().fold(0u8, |s, x| s.wrapping_add(*x)) ^ 0x8b);
                    if action & 0x80 != 0 {
                        let b = held[&(0x40 | action)].clone();
                        held.insert(0, b);
                    } else {
                        held.insert(0xc0 | action, d.to_vec());
                    }
                }
                _ => {
                    held.insert(d[0], d.to_vec());
                }
            }
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let held = self.held.borrow();
            let r = if b[0] == 4 { vec![4, 1, 0] } else { held.get(&b[0]).cloned().ok_or(Error::Offline)? };
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn pause(&self, _: u64) {}
    }

    fn with(blocks: &[&[u8]]) -> Fake {
        Fake { held: RefCell::new(blocks.iter().map(|b| (b[0], b.to_vec())).collect()), sent: RefCell::default() }
    }

    fn value(d: &mut dyn Driver, id: &str) -> Value {
        d.read().unwrap().into_iter().find(|s| s.id == id).map_or(Value::Null, |s| s.value)
    }

    fn of(pid: u16) -> &'static Board {
        BOARDS.iter().find(|b| b.pid == pid).unwrap()
    }

    /// The default blocks of the source.
    #[test]
    fn blocks() {
        let mask: &[u8] = &[0x0c, 6, 0, 0x0c, 0x1e, 0];
        let ryos: &[u8] = &[0x0d, 0x10, 0, 3, 1, 0x0f, 0xf4, 1, 0, 0, 0, 0, 1, 0, 0x26, 1];
        let fx: &[u8] = &[0x0d, 0x20, 0, 4, 1, 0x0f, 0, 1, 0, 2, 0, 0, 1, 0x1e, 0x1e, 0, 0x1e, 0x0b, 0x3c, 0x0b, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xf1, 0];
        let skeltr: &[u8] = &[
            0x10, 0x24, 0, 0, 4, 1, 4, 1, 1, 3, 0, 0x14, 5, 0x9c, 0xfd, 0x14, 5, 0x9c, 0xfd, 0x14, 5, 0x9c, 0xfd, 0x14, 5, 0x9c, 0xfd, 0x14, 5, 0x9c, 0xfd, 4, 1, 0x0f, 0x19, 7,
        ];
        let mut sova = vec![0x0d, 0xa0, 0, 0, 3, 1, 2, 0, 2, 1, 0, 3, 1, 0x0f];
        sova.resize(160, 0);
        sova[158] = 0xc9;
        // The sum of the Skeltr's is of other values.
        for b in [ryos, fx, &sova] {
            assert_eq!(b[b.len() - 2..], sum(b));
        }
        let f = with(&[&[5, 3, 1], mask, ryos]);
        let mut d = Old { io: &f, board: of(0x3232), offers: vec![] };
        for (id, v) in [("profile", json!(2)), ("brightness", json!(3)), (DIM, json!(1)), (IDLE, json!(15)), ("roccat_no_left_win", json!(true)), ("roccat_no_caps", json!(false))] {
            assert_eq!(value(&mut d, id), v, "{id}");
        }
        f.sent.borrow_mut().clear();
        d.write("roccat_no_shift", &json!(true)).unwrap();
        assert_eq!(f.sent.borrow().last().unwrap(), &[0x0c, 6, 1, 0x2c, 0x3f, 0]);
        d.write("brightness", &json!(5)).unwrap();
        assert_eq!(f.sent.borrow().last().unwrap(), &[0x0d, 0x10, 1, 5, 1, 0x0f, 0xf4, 1, 0, 0, 0, 0, 1, 0, 0x29, 1]);
        crate::fuzz::contract(&mut d, &[]);

        let f = with(&[&[5, 4, 0, 5], &[7, 6, 0, 0, 0x0d, 0], skeltr]);
        let mut d = Old { io: &f, board: of(0x2fc6), offers: vec![] };
        assert_eq!(value(&mut d, "light"), json!({"effect": "breathing", "colors": ["#059cfd"], "speed": 2}));
        d.write("light", &json!({"effect": "static", "colors": ["#010203"]})).unwrap();
        let sent = f.sent.borrow().last().unwrap().clone();
        assert_eq!((sent[4], &sent[11..19]), (1, &[30, 1, 2, 3, 30, 1, 2, 3][..]));
        d.write("profile", &json!(3)).unwrap();
        assert_eq!(f.sent.borrow().last().unwrap(), &[5, 4, 2, 5]);
        crate::fuzz::contract(&mut d, &[]);

        for (pid, profile, light) in [(0x2fda, &[5, 3, 0][..], fx), (0x2f94, &[5, 4, 0, 5], &sova)] {
            let f = with(&[profile, mask, light]);
            let mut d = Old { io: &f, board: of(pid), offers: vec![] };
            assert_eq!(value(&mut d, "light")["effect"], if pid == 0x2fda { "static" } else { "breathing" });
            crate::fuzz::contract(&mut d, &[]);
        }
        let f = with(&[&[5, 3, 0], &[7, 6, 0, 0, 0x0d, 0], &[0x10, 0x10, 0, 1, 1, 1, 0, 1, 2, 3, 4, 1, 5, 0, 0, 0]]);
        let mut d = Old { io: &f, board: of(0x3264), offers: vec![] };
        assert_eq!((value(&mut d, "light"), value(&mut d, "roccat_no_caps")), (json!({"effect": "breathing", "colors": ["#010203"]}), Value::Null));
        crate::fuzz::contract(&mut d, &[]);
    }

    #[test]
    fn arvo_and_suora() {
        let f = with(&[&[7, 2], &[3, 0], &[6, 3]]);
        let mut d = Old { io: &f, board: of(0x30d4), offers: vec![] };
        assert_eq!((value(&mut d, "profile"), value(&mut d, "roccat_no_right_win"), value(&mut d, "roccat_no_tab")), (json!(2), json!(true), json!(false)));
        d.write("roccat_no_tab", &json!(true)).unwrap();
        assert_eq!(f.sent.borrow().last().unwrap(), &[6, 0x13]);
        crate::fuzz::contract(&mut d, &[]);

        let f = with(&[]);
        f.held.borrow_mut().extend([(0xc8, vec![0, 8, 0, 2, 0, 0x0b, 0, 0, 0]), (0xc2, vec![0, 2, 0, 0, 0, 0, 0, 0, 0])]);
        let mut d = Old { io: &f, board: of(0x2fa8), offers: vec![] };
        assert_eq!((value(&mut d, "light"), value(&mut d, "brightness"), value(&mut d, MODE)), (json!({"effect": "breathing", "colors": []}), Value::Null, json!(false)));
        assert!(matches!(d.write("brightness", &json!(4)), Err(Error::Invalid(_))));
        d.write("light", &json!({"effect": "static"})).unwrap();
        d.write("brightness", &json!(4)).unwrap();
        assert_eq!(f.sent.borrow().last().unwrap(), &[0, 8, 0, 1, 0, 4, 0, 0, 0x0d ^ 0x8b]);
        crate::fuzz::contract(&mut d, &["brightness"]);
    }
}
