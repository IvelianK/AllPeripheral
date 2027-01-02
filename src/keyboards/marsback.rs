// SPDX-FileCopyrightText: 2026 Kasper24
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Marsback M1: lights of the keys and below the keyboard. Protocol per OpenRGB (GPL-2.0-or-later).

use super::{*, Step::Write, plain::Plain};

const UNDERGLOW: &str = "underglow";
const SENT: [u8; 20] = [0x8e, 0x96, 0xce, 0x6a, 0xf2, 0x72, 0x99, 0x48, 0x58, 0x61, 0x27, 0x58, 0xe8, 0x9a, 0x7f, 0x01, 0x95, 0xee, 0xed, 0x2f];
const RECEIVED: [u8; 20] = [0x62, 0x6d, 0x64, 0x66, 0x3f, 0x2e, 0xf0, 0x43, 0x0a, 0x41, 0xea, 0x8f, 0x2b, 0xfc, 0xe0, 0xe7, 0xd5, 0x52, 0x7b, 0xa5];

/// Layers of light.
const MODES: u8 = 1;
const CUSTOM: u8 = 2;
const BELOW: u8 = 8;

/// Positions in the settings.
mod at {
    pub const LEVEL: usize = 2;
    pub const BELOW_DIVIDER: usize = 4;
    pub const LAYERS: usize = 6;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Of these layers, which ones are left on, and the brightness of the keys.
    Layers(u8, u8, Option<u8>),
    Save,
}

fn sealed(data: &[u8]) -> Vec<u8> {
    let mut b = packet(21, &[(0, &[4]), (1, data)]);
    b[1..].iter_mut().zip(SENT).for_each(|(b, m)| *b ^= m);
    b
}

/// Skips what is not it.
fn received(io: &impl Port, ms: i32, good: impl Fn(&[u8]) -> bool) -> Result<[u8; 20]> {
    for _ in 0..4 {
        let mut b = [0; 21];
        let n = io.read(&mut b, ms)?;
        if n == 0 {
            break;
        }
        let r = std::array::from_fn(|i| b[i + 1] ^ RECEIVED[i]);
        if n == b.len() && b[0] == 4 && good(&r) {
            return Ok(r);
        }
    }
    Err(Error::Offline)
}

fn settings(io: &impl Port) -> Result<[u8; 16]> {
    drain(io)?;
    io.write(&sealed(&[8, 0, 1]))?;
    let mut all = [0; 24];
    for (part, n) in all.chunks_mut(12).zip(1..) {
        part.copy_from_slice(&received(io, 100, |r| r[2] == 1 && r[5] == n)?[8..]);
        io.write(&sealed(&[4]))?;
    }
    Ok(std::array::from_fn(|i| all[i]))
}

pub fn run(io: &impl Port, order: &Order) -> Result<()> {
    // An answer may be lost.
    let old = settings(io).or_else(|_| settings(io))?;
    match order {
        Order::Layers(mask, on, level) => {
            let mut new = old;
            new[at::LAYERS] = new[at::LAYERS] & !mask | on;
            new[at::LEVEL] = level.unwrap_or(new[at::LEVEL]);
            if on & BELOW != 0 && new[at::BELOW_DIVIDER] == 0 {
                new[at::BELOW_DIVIDER] = 1;
            }
            if new == old { Ok(()) } else { io.write(&sealed(&[&[8, 2][..], &new].concat())) }
        }
        Order::Save => {
            io.write(&sealed(&[&[8, 0xf2][..], &old].concat()))?;
            received(io, 1000, |r| r[..2] == [8, 0xfe]).map(drop)
        }
    }
}

/// From slow to fast.
fn pace(l: &Look, speeds: &[(u8, [u32; 2])]) -> u32 {
    let Some((_, [slow, fast])) = speeds.iter().find(|s| s.0 == l.fx.code) else { return 0 };
    [*slow, (slow + fast) / 2, *fast][l.speed]
}

fn saved(layers: Order, lights: Vec<Step>) -> Vec<Step> {
    [vec![Step::Marsback(layers)], lights, vec![Step::Marsback(Order::Save)]].concat()
}

const OFF: Fx = fx("off", "Off", 0, 0, 0);

pub const KEYS_LIGHT: &Plain = &Plain {
    effects: &[&[
        OFF,
        fx("static", "Static", 2, 1, 0),
        fx("keys", "Per key", 0, 0, KEYS),
        fx("breathing", "Breathing", 3, 1, SPEED),
        fx("gradient", "Gradient", 4, 0, SPEED),
        fx("stream", "Stream", 5, 0, SPEED),
        fx("star", "Star", 6, 0, SPEED),
        fx("roll", "Roll", 7, 0, SPEED),
        fx("ripple", "Ripple", 8, 0, SPEED),
        fx("wind", "Wind", 9, 0, SPEED),
    ]],
    leds: leds::MARSBACK,
    dims: true,
    encode: |l| {
        if l.fx.id == OFF.id {
            return saved(Order::Layers(0, 0, Some(0)), vec![]);
        }
        let level = Some(l.bright(0, 255));
        if l.fx.flags & KEYS != 0 {
            let cells = l.cells(leds::MARSBACK, 96);
            let keys = leds::MARSBACK.iter().map(|(_, at)| {
                let [r, g, b] = cells[*at as usize];
                Write(sealed(&[8, 8, at % 16, at / 16, 1, 1, 1, r, g, b]))
            });
            return saved(Order::Layers(MODES | CUSTOM, CUSTOM, level), keys.collect());
        }
        let speeds = [(3, [14000, 6000]), (4, [50000, 10000]), (5, [12000, 4000]), (6, [5000, 3000]), (7, [12000, 4000]), (8, [6000, 3000]), (9, [8000, 4500])];
        let [low, high, ..] = pace(l, &speeds).to_le_bytes();
        let [r, g, b] = l.color();
        saved(Order::Layers(MODES | CUSTOM, MODES, level), vec![Write(sealed(&[8, 5, l.fx.code, low, high, 0, 0, l.fx.colors, r, g, b]))])
    },
};

const BELOW_LIGHT: &Plain = &Plain {
    effects: &[&[
        OFF,
        fx("static", "Static", 7, 1, 0),
        fx("breathing", "Breathing", 3, 1, SPEED),
        fx("gradient", "Gradient", 4, 0, SPEED),
        fx("stream", "Stream", 5, 0, SPEED),
        fx("star", "Star", 6, 0, SPEED),
        fx("blink", "Blink", 8, 1, SPEED),
    ]],
    leds: &[],
    dims: false,
    encode: |l| {
        if l.fx.id == OFF.id {
            return saved(Order::Layers(BELOW, 0, None), vec![]);
        }
        let [s0, s1, s2, s3] = pace(l, &[(3, [160, 40]), (4, [500, 100]), (5, [130, 30]), (6, [60, 20]), (8, [10, 3])]).to_le_bytes();
        let [r, g, b] = l.color();
        // The source does not ask for a color of its own in the static one.
        let own = (l.fx.colors > 0 && l.fx.id != "static") as u8;
        saved(Order::Layers(BELOW, BELOW, None), vec![Write(sealed(&[8, 0x0b, 0, l.fx.code, s0, s1, s2, s3, own, r, g, b]))])
    },
};
/// Only to look up the effects of the light below.
const BELOW_MODEL: Model = Model { vid: 0x31d6, pid: 0x006e, name: "", at: (2, 0, 0), size: Size::NoPad, proto: Proto::Plain(BELOW_LIGHT) };

pub fn known(m: &Model) -> bool {
    (m.vid, m.pid) == (0x31d6, 0x006e)
}

pub struct Marsback<P: Port>(pub Lights<P>);

impl<P: Port> Driver for Marsback<P> {
    fn id(&self) -> String {
        self.0.id()
    }
    fn name(&self) -> String {
        self.0.name()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = self.0.read()?;
        let options = BELOW_MODEL.proto.effects().iter().map(Fx::option).collect();
        out.push(Setting { id: UNDERGLOW, group: "Lighting", label: "Underglow".into(), kind: Kind::Effect { options, keys: vec![] }, value: Value::Null, help: "The keyboard does not let you read the current effect." });
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if id != UNDERGLOW {
            return self.0.write(id, v);
        }
        super::run(&self.0.io, &BELOW_MODEL.proto.encode(&BELOW_MODEL.look(v, 100.0)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    #[derive(Default)]
    struct State {
        settings: [u8; 16],
        kept: [u8; 16],
        answers: VecDeque<Vec<u8>>,
        /// Orders other than reading.
        got: Vec<Vec<u8>>,
        deaf: bool,
    }
    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<State>>);

    fn answer(data: &[u8]) -> Vec<u8> {
        let mut b = packet(21, &[(0, &[4]), (1, data)]);
        b[1..].iter_mut().zip(RECEIVED).for_each(|(b, m)| *b ^= m);
        b
    }

    impl Port for Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (21, 4));
            let b: Vec<u8> = d[1..].iter().zip(SENT).map(|(b, m)| b ^ m).collect();
            match b[..2] {
                _ if s.deaf => {}
                [4, 0] => {}
                [8, 0] => {
                    assert_eq!(b[2], 1);
                    // Something else first, which has to be skipped.
                    s.answers.push_back(answer(&[8, 0x77]));
                    for (part, n) in s.settings.chunks(12).zip(1..) {
                        s.answers.push_back(answer(&[&[8, 0, 1, 2, 0, n, 0, part.len() as u8][..], part].concat()));
                    }
                }
                [8, 2] => {
                    s.settings.copy_from_slice(&b[2..18]);
                    s.got.push(b);
                }
                [8, 0xf2] => {
                    s.kept.copy_from_slice(&b[2..18]);
                    s.answers.push_back(answer(&[8, 0xfe]));
                }
                [8, 5 | 8 | 0x0b] => s.got.push(b),
                _ => panic!("{b:02x?}"),
            }
            Ok(())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            let Some(r) = self.0.borrow_mut().answers.pop_front().filter(|_| ms > 0) else { return Ok(0) };
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
    }

    fn keyboard() -> (Fake, Marsback<Fake>) {
        let f = Fake::default();
        f.0.borrow_mut().settings = [0x0f, 1, 200, 3, 0, 5, 0x41, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let m = MODELS.iter().find(|m| known(m)).unwrap();
        (f.clone(), Marsback(Lights::new(m, f, 0)))
    }

    fn got(f: &Fake) -> Vec<Vec<u8>> {
        let s = &mut *f.0.borrow_mut();
        assert_eq!(s.kept, s.settings);
        std::mem::take(&mut s.got)
    }

    #[test]
    fn effects_and_layers() {
        let (f, mut k) = keyboard();
        k.write("effect", &json!({ "effect": "breathing", "colors": ["#010203"], "speed": 1 })).unwrap();
        let g = got(&f);
        // Only the brightness and the layers of the keys change.
        assert_eq!(g[0], [8, 2, 0x0f, 1, 255, 3, 0, 5, 0x41, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0, 0]);
        assert_eq!(g[1..], [packet(20, &[(0, &[8, 5, 3, 0xb0, 0x36, 0, 0, 1, 1, 2, 3])])]);
        k.write("brightness", &json!(0)).unwrap();
        assert_eq!(got(&f)[0][4], 0);
        k.write("effect", &json!({ "effect": "gradient", "speed": 3 })).unwrap();
        assert_eq!(got(&f).pop().unwrap()[..8], [8, 5, 4, 0x10, 0x27, 0, 0, 0]);
        k.write(UNDERGLOW, &json!({ "effect": "static", "colors": ["#010203"] })).unwrap();
        let g = got(&f);
        assert_eq!((g[0][6], g[0][8]), (1, 0x49));
        assert_eq!(g[1][..12], [8, 0x0b, 0, 7, 0, 0, 0, 0, 0, 1, 2, 3]);
        k.write(UNDERGLOW, &json!({ "effect": "gradient", "speed": 1 })).unwrap();
        assert_eq!(got(&f)[0][..9], [8, 0x0b, 0, 4, 0xf4, 1, 0, 0, 0]);
        k.write(UNDERGLOW, &json!({ "effect": "off" })).unwrap();
        assert_eq!(got(&f)[0][8], 0x41);
    }

    #[test]
    fn each_key() {
        let (f, mut k) = keyboard();
        k.write("effect", &json!({ "effect": "keys", "keys": { "110": "#010203", "61": "#040506" } })).unwrap();
        let g = got(&f);
        assert_eq!((g[0][8], g.len()), (0x42, 87));
        let lit: Vec<_> = g[1..].iter().filter(|b| b[7..10] != [0; 3]).map(|b| &b[..10]).collect();
        // Escape, and the three lights of the space bar.
        assert_eq!(lit, [[8, 8, 0, 0, 1, 1, 1, 1, 2, 3], [8, 8, 4, 5, 1, 1, 1, 4, 5, 6], [8, 8, 5, 5, 1, 1, 1, 4, 5, 6], [8, 8, 6, 5, 1, 1, 1, 4, 5, 6]]);
    }

    #[test]
    fn nothing_is_written_without_an_answer() {
        let (f, mut k) = keyboard();
        f.0.borrow_mut().deaf = true;
        assert!(matches!(k.write("effect", &json!({ "effect": "off" })), Err(Error::Offline)));
        assert!(f.0.borrow().got.is_empty());
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut keyboard().1, &["brightness"]);
    }
}
