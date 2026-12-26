// SPDX-FileCopyrightText: 2026 The Keymotion contributors
// SPDX-FileCopyrightText: 2026 aula-s75-pro-web-driver contributors
// SPDX-FileCopyrightText: 2026 Vitaly (Aula F75 Max Driver)
// SPDX-FileCopyrightText: 2026 chudoyoodo (ajazz-ak820-max-he)
// SPDX-FileCopyrightText: 2026 Parsia Hakimian (f108-pro)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! Lights of the Ajazz and AULA keyboards with a screen and a SONiX chip, over the cable. Protocol per Keymotion,
//! checked against the AULA S75 Pro Web Driver, the Aula F75 Max Driver, f108-pro and ajazz-ak820-max-he (all MIT).
//!
//! The keyboard does not say what its keys do, its macros or its settings, and they are written whole: they are left out.

use super::{*, Step::*};

const BEGIN: u8 = 0x18;
const END: u8 = 2;
const APPLY: u8 = 0xf0;
const PER_KEY: u8 = 0x80;
const MARK: [u8; 2] = [0xaa, 0x55];

const EFFECTS: &[&[Fx]] = &[
    &[fx("off", "Off", 0, 0, 0), fx("static", "Static", 1, 1, 0), fx("static-varied", "Static, varied colors", 1, 0, 0), fx("keys", "Per key", PER_KEY, 0, KEYS)],
    &[fx("spectrum", "Spectrum", 8, 0, SPEED), fx("cycle", "Color shift", 6, 0, SPEED)],
    &both!("breathing", "Breathing", 7, SPEED),
    &both!("wave", "Wave", 11, SPEED | DIR),
    &both!("wave-vertical", "Vertical wave", 10, SPEED | DIR),
    &both!("wave-diagonal", "Diagonal wave", 18, SPEED | DIR),
    &both!("windmill", "Windmill", 12, SPEED | DIR),
    &both!("outward", "Center wave", 9, SPEED),
    &both!("shuttle", "Scan", 19, SPEED),
    &both!("snake", "Snake", 16, SPEED | DIR),
    &both!("starlight", "Starlight", 4, SPEED),
    &both!("raindrops", "Raindrops", 5, SPEED),
    &both!("pulse", "Pulse", 17, SPEED),
    &both!("reactive", "Reactive", 2, SPEED),
    &both!("reactive-off", "Reactive, turning off", 3, SPEED),
    &both!("line", "Reactive line", 14, SPEED),
    &both!("ripple", "Reactive ripple", 15, SPEED),
    &both!("explosion", "Reactive explosion", 13, SPEED),
];

/// The 16 bytes of an effect, with the least and the most brightness there is.
fn effect(l: &Look, (min, max): (u8, u8)) -> [u8; 16] {
    let mut b = [0; 16];
    b[0] = l.fx.code;
    if l.fx.code != PER_KEY && l.fx.code != 0 {
        b[1..4].copy_from_slice(&l.color());
        b[8] = (l.fx.colors == 0) as u8;
    }
    b[9..12].copy_from_slice(&[if l.fx.code == 0 { min } else { l.bright(min, max) }, l.pick([1, 3, 5]), l.way([0, 1])]);
    b[14..].copy_from_slice(&MARK);
    b
}

/// Every light with its number.
fn table(l: &Look, leds: &[(u8, u8)], n: usize) -> Vec<u8> {
    (0..).zip(l.cells(leds, n)).flat_map(|(i, [r, g, b])| [i, r, g, b]).collect()
}

pub const KEYBOARD: &Plain = &Plain {
    effects: EFFECTS,
    leds: leds::SONIX04,
    dims: true,
    encode: |l| encode(l, leds::SONIX04, MARK),
};

/// Its source ends the data with the mark the other way round, and it has more keys.
pub const F108: &Plain = &Plain { leds: leds::SONIX04_F108, encode: |l| encode(l, leds::SONIX04_F108, [MARK[1], MARK[0]]), ..*KEYBOARD };

fn encode(l: &Look, leds: &[(u8, u8)], mark: [u8; 2]) -> Vec<Step> {
    let mut b = [0; 64];
    b[..16].copy_from_slice(&effect(l, (0, 5)));
    b[14..16].copy_from_slice(&mark);
    // This start would be an order of the chip's loader. One step of green is not seen.
    if matches!(b[..3], [1 | 5 | 7, 0xaa, 0x55]) {
        b[2] = 0x56;
    }
    let mut out = session(0x13, &b);
    if l.fx.code == PER_KEY {
        // A light without its number keeps the old color.
        let mut table = table(l, leds, 144);
        table[..4].fill(0);
        table[572..574].fill(0);
        table[574..].copy_from_slice(&mark);
        out.extend(session(0x23, &table));
    }
    out
}

/// Newer firmware. It checks no address and a write past a table erases its own code: only these two whole tables are
/// written, from their start.
const NEWER: &Plain = &Plain {
    effects: EFFECTS,
    leds: leds::SONIX_AA,
    dims: true,
    encode: |l| {
        let mut out = vec![];
        if l.fx.code == PER_KEY {
            out = blocks(0x24, &table(l, leds::SONIX_AA, 128));
        }
        let mut b = effect(l, (1, 5));
        b[4] = 0xff;
        b[10] = b[10].max(1);
        out.extend(blocks(0x23, &b));
        out
    },
};

pub const AK980: &Plain = &Plain { leds: &leds::without::<96>(leds::SONIX_AA, &[(0x49, 0x49), (0x4d, 0x4d), (0xe6, 0xe6)]), ..*NEWER };
pub const AK820_MAX: &Plain = &Plain { leds: &leds::without::<81>(leds::SONIX_AA, &[(0x49, 0x49), (0x53, 0x63)]), ..*NEWER };
pub const IO_68: &Plain = &Plain { leds: &leds::without::<67>(leds::SONIX_AA, &[(0x35, 0x35), (0x3a, 0x45), (0x4a, 0x4a), (0x4d, 0x4d), (0x53, 0x63)]), ..*NEWER };

fn blocks(op: u8, data: &[u8]) -> Vec<Step> {
    let last = (data.len() - 1) / 56;
    let block = |(i, part): (usize, &[u8])| {
        let [low, high] = (i as u16 * 56).to_le_bytes();
        [Drain, Write(packet(65, &[(1, &[0xaa, op, part.len() as u8, low, high, 0, (i == last) as u8]), (9, part)])), Acknowledged(500)]
    };
    data.chunks(56).enumerate().flat_map(block).collect()
}

fn session(op: u8, data: &[u8]) -> Vec<Step> {
    let sum = data.iter().fold(0u16, |s, b| s.wrapping_add(*b as u16));
    let mut out = vec![Order(BEGIN, 0, 0), Order(op, (data.len() / 64) as u8, 0)];
    for part in data.chunks(64) {
        out.extend([Wait(35), Feature(packet(65, &[(1, part)]))]);
    }
    out.extend([Order(END, 0, sum), Order(APPLY, 0, 0)]);
    out
}

/// Sends an order with the packets that will follow it, and waits for its reply. `sum` is that of the bytes sent before.
pub fn order(io: &impl Port, op: u8, count: u8, sum: u16) -> Result<()> {
    // The keyboard can still be busy with the previous change.
    for _ in 0..if op == BEGIN { 10 } else { 1 } {
        io.pause(35);
        io.feature(&packet(65, &[(1, &[4, op]), (9, &[count])]))?;
        io.pause(35);
        if op == APPLY {
            return Ok(());
        }
        for _ in 0..30 {
            let mut b = [0; 65];
            // It refuses a request now and then.
            let n = io.get_feature(&mut b).unwrap_or(0);
            if n < 7 || b[1..3] != [4, op] {
                io.pause(4);
                continue;
            }
            let got = u16::from_le_bytes([b[5], b[6]]);
            if op == END && b[4] == 1 && got != 0 && got != sum {
                return Err(Error::Rejected("the keyboard did not receive the data correctly".into()));
            }
            if b[4] != 0xff {
                return Ok(());
            }
            break;
        }
        if op == BEGIN {
            io.pause(300);
        }
    }
    Err(Error::Rejected("the keyboard did not confirm the change".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct State {
        orders: Vec<(u8, u8)>,
        data: Vec<u8>,
        left: u8,
        reply: Vec<u8>,
        busy: usize,
        stalls: usize,
        lose: bool,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn feature(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (65, 0));
            if s.left > 0 {
                s.left -= 1;
                s.data.extend(&d[1..]);
                return Ok(());
            }
            assert_eq!((d[1], &d[3..9], &d[10..]), (4, &[0; 6][..], &[0; 55][..]));
            let refused = d[2] == BEGIN && s.busy > 0;
            s.busy -= refused as usize;
            if !refused {
                s.orders.push((d[2], d[9]));
                s.left = d[9];
            }
            let sum = s.data.iter().fold(0u16, |n, b| n.wrapping_add(*b as u16)).wrapping_add(s.lose as u16);
            s.reply = packet(65, &[(1, &[4, d[2], 0, if refused { 0xff } else { 1 }])]);
            if d[2] == END {
                s.reply[5..7].copy_from_slice(&sum.to_le_bytes());
                s.data.clear();
            }
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let s = &mut *self.0.borrow_mut();
            if s.stalls > 0 {
                s.stalls -= 1;
                return Err(Error::Offline);
            }
            b.copy_from_slice(&s.reply);
            Ok(65)
        }
        fn pause(&self, _: u64) {}
    }

    fn steps(v: Value, level: f64) -> Vec<Step> {
        let m = MODELS.iter().find(|m| (m.vid, m.pid) == (0x0c45, 0x8009)).unwrap();
        m.proto.encode(&m.look(&v, level).unwrap())
    }

    fn data(s: &[Step]) -> Vec<&[u8]> {
        s.iter().filter_map(|s| if let Feature(b) = s { Some(&b[1..]) } else { None }).collect()
    }

    #[test]
    fn bytes_of_the_effects() {
        let s = steps(json!({ "effect": "wave-color", "colors": ["#010203"], "speed": 3, "direction": 2 }), 100.0);
        assert_eq!(data(&s), [packet(64, &[(0, &[11, 1, 2, 3, 0, 0, 0, 0, 0, 5, 5, 1, 0, 0, 0xaa, 0x55])])]);
        let s = steps(json!({ "effect": "breathing" }), 40.0);
        assert_eq!(data(&s), [packet(64, &[(0, &[7, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 0, 0, 0, 0xaa, 0x55])])]);
        assert_eq!(data(&steps(json!({ "effect": "off" }), 100.0)), [packet(64, &[(14, &MARK)])]);
        // Would be an order for the loader.
        assert_eq!(data(&steps(json!({ "effect": "static", "colors": ["#aa5501"] }), 100.0))[0][..4], [1, 0xaa, 0x56, 1]);
    }

    #[test]
    fn a_color_per_key() {
        let s = steps(json!({ "effect": "keys", "keys": { "110": "#010203", "17": "#aa5509" } }), 100.0);
        let d = data(&s);
        assert_eq!(d[0], packet(64, &[(0, &[0x80, 0, 0, 0, 0, 0, 0, 0, 0, 5]), (14, &MARK)]));
        let table = d[1..].concat();
        assert_eq!((d.len(), &table[..12], &table[38 * 4..39 * 4], &table[142 * 4..]), (10, &[0, 0, 0, 0, 1, 1, 2, 3, 2, 0, 0, 0][..], &[38, 0xaa, 0x55, 9][..], &[142, 0, 0, 0, 0, 0, 0xaa, 0x55][..]));
        let f = Fake(RefCell::new(State { busy: 3, stalls: 5, ..Default::default() }));
        run(&&f, &s).unwrap();
        assert_eq!(f.0.borrow().orders, [(BEGIN, 0), (0x13, 1), (END, 0), (APPLY, 0), (BEGIN, 0), (0x23, 9), (END, 0), (APPLY, 0)]);
    }

    #[test]
    fn f108_pro() {
        let name = |product| {
            let f = Fake(RefCell::default());
            let mut k = Lights::new(MODELS.iter().find(|m| m.pid == 0x800a).unwrap(), &f, 0);
            k.identify(product).unwrap();
            (k.name(), k.model.keys().len())
        };
        assert_eq!((name("AULA F75Max").0, name("AULA F108Pro")), ("AULA F75 Max / F108 Pro / S75 Pro".to_string(), ("AULA F108 Pro".to_string(), 103)));
        let s = models::F108.proto.encode(&models::F108.look(&json!({ "effect": "keys", "keys": { "124": "#010203" } }), 100.0).unwrap());
        let d = data(&s);
        assert_eq!((&d[0][14..16], &d[1..].concat()[112 * 4..113 * 4], &d[9][62..]), (&[0x55, 0xaa][..], &[112, 1, 2, 3][..], &[0x55, 0xaa][..]));
    }

    fn newer(pid: u16, v: Value, level: f64) -> Vec<Vec<u8>> {
        let m = MODELS.iter().find(|m| (m.vid, m.pid) == (0x0c45, pid)).unwrap();
        m.proto.encode(&m.look(&v, level).unwrap()).into_iter().filter_map(|s| if let Write(b) = s { Some(b) } else { None }).collect()
    }

    #[test]
    fn newer_firmware() {
        let head: (usize, &[u8]) = (1, &[0xaa, 0x23, 16, 0, 0, 0, 1, 0]);
        let sent = newer(0x80b1, json!({ "effect": "wave", "colors": [], "speed": 2 }), 100.0);
        assert_eq!(sent, [packet(65, &[head, (9, &[11, 0, 0, 0, 0xff, 0, 0, 0, 1, 5, 3, 0, 0, 0, 0xaa, 0x55])])]);
        let sent = newer(0x8039, json!({ "effect": "off" }), 100.0);
        assert_eq!(sent, [packet(65, &[head, (9, &[0, 0, 0, 0, 0xff, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0xaa, 0x55])])]);

        let sent = newer(0x8802, json!({ "effect": "keys", "keys": { "17": "#010203" } }), 0.0);
        assert_eq!(sent.len(), 11);
        let mut table: Vec<u8> = vec![];
        for (i, b) in sent[..10].iter().enumerate() {
            let len = if i == 9 { 8 } else { 56 };
            assert_eq!(b[..9], [0, 0xaa, 0x24, len, (i * 56) as u8, ((i * 56) >> 8) as u8, 0, (i == 9) as u8, 0]);
            table.extend(&b[9..9 + len as usize]);
        }
        assert!(table.len() == 512 && table.chunks(4).enumerate().all(|(i, c)| c == [i as u8, (i == 33) as u8, 2 * (i == 33) as u8, 3 * (i == 33) as u8]));
        assert_eq!(sent[10], packet(65, &[head, (9, &[0x80, 0, 0, 0, 0xff, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0xaa, 0x55])]));
    }

    #[test]
    fn failures_are_told() {
        let s = steps(json!({ "effect": "spectrum" }), 100.0);
        for state in [State { busy: 99, ..Default::default() }, State { stalls: 999, ..Default::default() }, State { lose: true, ..Default::default() }] {
            let lost = state.lose;
            let f = Fake(RefCell::new(state));
            assert!(matches!(run(&&f, &s), Err(Error::Rejected(_))));
            assert_eq!(f.0.borrow().orders.iter().any(|o| o.0 == 0x13), lost);
        }
    }
}
