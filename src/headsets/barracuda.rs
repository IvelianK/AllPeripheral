// SPDX-FileCopyrightText: 2026 Barracuda Status contributors
// SPDX-FileCopyrightText: 2026 AEmirhannn
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Razer Barracuda X (2022), through its receiver.
//!
//! Messages for the headset travel in pieces inside the reports, and only reach it while the receiver is told to pass them on.
use super::*;

const ACK: u8 = 1;
const SERVICE: u8 = 6;
const HEADSET: u8 = 8;
const RECEIVER: u8 = 0x0e;

const PASS_ON: u8 = 0xe1;
const PASSING: u8 = 0xe0;
const LINKED: u8 = 0xe3;

const PRESET: u8 = 0x13;
const EQ: u8 = 0x15;
const BATTERY: u8 = 0x21;
const CALLS: u8 = 0x27;
const CHARGING: u8 = 0x2a;
const IDLE: u8 = 0x2c;
/// Added to a register to write it.
const SET: u8 = 0x80;

const CUSTOM: u8 = 0xff;
/// The gains travel from 0 to 10.
const FLAT: i8 = 5;

struct Link<'a> {
    io: &'a Io,
    /// Receiver 1532:0550, which wraps the pieces another way.
    first: bool,
    seq: Cell<u8>,
}

pub fn read(io: &Io, first: bool) -> Result<Vec<Setting>> {
    remote(io, first, |l| {
        let level = match l.byte(BATTERY)? {
            p @ 0..=100 => Ok((Some(p as u32), l.byte(CHARGING)? == 1)),
            _ => rejected("battery level out of range"),
        };
        let mut s = vec![battery(level)?];
        if first {
            return Ok(s);
        }
        let gains = l.get(EQ)?;
        if gains.len() != 10 {
            return rejected("incomplete response");
        }
        let gains: Vec<i8> = gains.iter().map(|g| (*g as i8).wrapping_sub(FLAT)).collect();
        let presets = [(0, "Default"), (7, "Game"), (8, "Music"), (9, "Movie"), (CUSTOM, "Custom")].map(|(n, l)| opt(n, l)).into();
        // Before the preset: a profile is applied in this order, and the curve selects the custom one.
        s.push(known(Setting { help: "Changing it selects the custom preset.", ..eq(octaves(), FLAT) }, gains));
        s.push(known(unread("eq_preset", SOUND, "Preset", Kind::Choice { options: presets }, ""), l.byte(PRESET)?));
        s.push(known(idle_choice(&[0, 5, 15, 30, 45, 60]), l.byte(IDLE)?));
        s.push(with(toggle("bt_block", LINK, "Block Bluetooth calls while using the receiver"), l.byte(CALLS)? != 0));
        Ok(s)
    })
}

pub fn write(io: &Io, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    remote(io, false, |l| match id {
        "eq" => {
            l.set(PRESET, &[CUSTOM])?;
            l.set(EQ, &i.bands.iter().map(|g| (g.round() as i8 + FLAT) as u8).collect::<Vec<_>>())
        }
        "eq_preset" => l.set(PRESET, &[n]),
        "idle" => l.set(IDLE, &[n]),
        "bt_block" => l.set(CALLS, &[n]),
        _ => invalid("unknown setting"),
    })
}

/// Runs `f` with the messages going to the headset, and always leaves them as they were.
fn remote<T>(io: &Io, first: bool, f: impl Fn(&Link) -> Result<T>) -> Result<T> {
    let l = Link { io, first, seq: Cell::new(0) };
    if !first && l.receiver(LINKED)? != 1 {
        return Err(Error::Offline);
    }
    let r = l.pass_on(1).and_then(|_| {
        if !first {
            // The longest answer it may give; without this it does not answer the settings.
            l.order(SERVICE, &[0x25, 0x34, 0x12, 0x5a, 0x5a, 1, 0, 0, 0, 0xf0, 0, 0, 0])?;
        }
        f(&l)
    });
    let back = l.pass_on(0).or_else(|_| l.pass_on(0));
    let r = r?;
    back.map(|_| r)
}

impl Link<'_> {
    fn pass_on(&self, on: u8) -> Result<()> {
        self.order(RECEIVER, &[PASS_ON, on])?;
        if !self.first && self.receiver(PASSING)? != on { rejected("the headset does not confirm the change") } else { Ok(()) }
    }

    fn order(&self, family: u8, data: &[u8]) -> Result<()> {
        self.talk(family, data, |m, acked| acked.then(|| m.to_vec())).map(drop)
    }

    /// Something of the receiver itself, which answers after confirming.
    fn receiver(&self, command: u8) -> Result<u8> {
        let mut confirmed = false;
        self.talk(RECEIVER, &[command], |m, acked| {
            confirmed |= acked;
            (confirmed && m.len() == 12 && m[2] == RECEIVER && m[8..11] == [2, 0, command]).then(|| m[11])
        })
    }

    fn get(&self, reg: u8) -> Result<Vec<u8>> {
        self.headset(reg, &[])
    }

    fn byte(&self, reg: u8) -> Result<u8> {
        self.get(reg)?.first().copied().ok_or(Error::Rejected("incomplete response".into()))
    }

    fn set(&self, reg: u8, data: &[u8]) -> Result<()> {
        if self.headset(reg | SET, data)? != [0] || self.get(reg)? != data {
            return rejected("the headset does not confirm the change");
        }
        Ok(())
    }

    fn headset(&self, reg: u8, data: &[u8]) -> Result<Vec<u8>> {
        self.talk(HEADSET, &[&[reg, 0, data.len() as u8], data].concat(), |m, _| {
            (m[2] == HEADSET && m.len() > 12 && m[10..12] == [reg, 1] && m.len() == 13 + m[12] as usize).then(|| m[13..].to_vec())
        })
    }

    /// Hands every message that arrives to `take`, and whether it confirms this one, until it returns something.
    fn talk<T>(&self, family: u8, data: &[u8], mut take: impl FnMut(&[u8], bool) -> Option<T>) -> Result<T> {
        let seq = 0x60 | self.seq.get();
        self.seq.set((seq + 1) & 0x1f);
        let size = data.len() as u8;
        let message = [&[0x50, 0x41, family, seq, size][..], if family == SERVICE { &[0] } else { &[] }, data].concat();
        self.io.drain(0)?;
        self.send(&message)?;
        let (id, head) = if self.first { (2, 2) } else { (1, 3) };
        let mut got = vec![];
        for _ in 0..32 {
            let r = self.io.receive(2000, |r| r.len() > head && r[0] == id && (self.first || r[1] == 0x80))?;
            match r.get(head..head + r[head - 1] as usize) {
                Some(piece) => got.extend_from_slice(piece),
                None => got.clear(),
            }
            while !got.is_empty() {
                let end = if got.len() < 10 { 10 } else { 10 + u16::from_le_bytes([got[8], got[9]]) as usize };
                // What was cut before it started listening is left out.
                if got[0] != 0x50 || got.get(1).is_some_and(|b| *b != 0x49) || end > 256 {
                    got.clear();
                } else if got.len() < end || got.len() < 10 {
                    break;
                } else {
                    let m: Vec<u8> = got.drain(..end).collect();
                    let acked = m.len() > 12 && m[2] == ACK && m[10..12] == [family, seq | 0x80];
                    if acked && m[12] != 0 {
                        return Err(Error::Offline);
                    }
                    if let Some(r) = take(&m, acked) {
                        return Ok(r);
                    }
                }
            }
        }
        Err(Error::Offline)
    }

    fn send(&self, message: &[u8]) -> Result<()> {
        let size = message.len() as u8;
        if !self.first {
            return self.io.send(&[&[1, 0x80, size], message].concat(), 64);
        }
        let mut f = padded(&[&[2, 0x80, size, 0, 0], message].concat(), 64);
        let sum = crate::logitech_memory::crc(0, &f);
        f[3..5].copy_from_slice(&sum.to_le_bytes());
        for _ in 0..5 {
            self.io.send(&f, 64)?;
            let mut b = [0; 64];
            b[0] = 2;
            self.io.main.input(&mut b)?;
            match b[1] {
                b'O' => return Ok(()),
                b'F' => self.io.main.pause(50),
                _ => return rejected("unknown response"),
            }
        }
        Err(Error::Offline)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};
    use std::rc::Rc;

    struct State {
        first: bool,
        linked: u8,
        passing: u8,
        regs: Vec<(u8, Vec<u8>)>,
        out: std::collections::VecDeque<Vec<u8>>,
        seen: Vec<Vec<u8>>,
    }

    /// Answers like the receiver and the headset behind it.
    #[derive(Clone)]
    struct Receiver(Rc<RefCell<State>>);

    impl State {
        /// In pieces of 20 bytes, to join them again.
        fn say(&mut self, family: u8, data: &[u8]) {
            let m = [&[0x50, 0x49, family, 0xf5, 0, 0, 0, 0, data.len() as u8, 0], data].concat();
            for p in m.chunks(20) {
                let head: &[u8] = if self.first { &[2] } else { &[1, 0x80] };
                self.out.push_back(padded(&[head, &[p.len() as u8], p].concat(), 64));
            }
        }
    }

    impl Port for Receiver {
        fn write(&self, f: &[u8]) -> Result<()> {
            let mut s = self.0.borrow_mut();
            let at = if s.first { 5 } else { 3 };
            assert_eq!((f.len(), f[0], f[1]), (64, 1 + s.first as u8, 0x80));
            let m = &f[at..at + f[2] as usize];
            s.seen.push(m[2..].to_vec());
            let (family, seq) = (m[2], m[3]);
            let data = &m[if family == SERVICE { 6 } else { 5 }..];
            assert_eq!(data.len(), m[4] as usize);
            if family != HEADSET {
                s.say(ACK, &[family, seq | 0x80, 0]);
            }
            match (family, data) {
                (RECEIVER, [PASS_ON, on]) => s.passing = *on,
                (RECEIVER, [c]) => {
                    let v = if *c == LINKED { s.linked } else { s.passing };
                    s.say(RECEIVER, &[*c, v]);
                }
                (HEADSET, [reg, 0, n, new @ ..]) if s.passing == 1 => {
                    let now = s.regs.iter_mut().find(|r| r.0 == reg & 0x7f).unwrap();
                    let reply = if reg & SET != 0 {
                        assert_eq!(*n as usize, new.len());
                        now.1 = new.to_vec();
                        vec![0]
                    } else {
                        now.1.clone()
                    };
                    s.say(HEADSET, &[&[*reg, 1, reply.len() as u8], &reply[..]].concat());
                }
                _ => {}
            }
            Ok(())
        }
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms > 5 { self.0.borrow_mut().out.pop_front() } else { None }.unwrap_or_default();
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn input(&self, b: &mut [u8]) -> Result<usize> {
            b[1] = b'O';
            Ok(64)
        }
        fn pause(&self, _: u64) {}
    }

    fn open(first: bool, linked: u8) -> (Receiver, Io) {
        let regs = vec![(BATTERY, vec![58]), (CHARGING, vec![1]), (EQ, vec![5, 5, 0, 10, 5, 5, 5, 5, 5, 6]), (PRESET, vec![7]), (IDLE, vec![15]), (CALLS, vec![0])];
        let r = Receiver(Rc::new(RefCell::new(State { first, linked, passing: 0, regs, out: Default::default(), seen: vec![] })));
        (r.clone(), Io::new(Box::new(r), None))
    }

    #[test]
    fn everything_comes_back() {
        let model = models::MODELS.iter().find(|m| m.pid == 0x0552).unwrap();
        crate::fuzz::contract(&mut Headset::new(model, open(false, 1).1), &[]);
    }

    #[test]
    fn settings() {
        let (r, io) = open(false, 1);
        // The end of something cut before.
        r.0.borrow_mut().out.push_back(vec![1, 0x80, 2, 0x50, 0]);
        let s = read(&io, false).unwrap();
        assert_eq!((text(&s, "battery"), text(&s, "eq"), text(&s, "eq_preset")), (json!("58 %, charging"), json!([0, 0, -5, 5, 0, 0, 0, 0, 0, 1]), json!(7)));
        assert_eq!((text(&s, "idle"), text(&s, "bt_block")), (json!(15), json!(false)));
        assert_eq!(r.0.borrow().seen[..2], [vec![RECEIVER, 0x60, 1, LINKED], vec![RECEIVER, 0x61, 2, PASS_ON, 1]]);
        writable(&s, |id, i| write(&io, id, i));
        r.0.borrow_mut().seen.clear();
        write(&io, "eq", &gains(vec![-5., 0., 0., 0., 0., 0., 0., 0., 0., 5.])).unwrap();
        let sent: Vec<_> = r.0.borrow().seen.iter().filter(|m| m[0] == HEADSET && m[3] & SET != 0).map(|m| m[3..].to_vec()).collect();
        assert_eq!(sent, [vec![0x93, 0, 1, 255], vec![0x95, 0, 10, 0, 5, 5, 5, 5, 5, 5, 5, 5, 10]]);
        assert_eq!(r.0.borrow().passing, 0);
        // A failure in the middle does not leave the messages going to the headset.
        r.0.borrow_mut().regs[0].1 = vec![200];
        assert!(read(&io, false).is_ok_and(|s| text(&s, "battery") != "58 %"));
        assert_eq!(r.0.borrow().passing, 0);
        r.0.borrow_mut().regs[2].1 = vec![5; 3];
        assert!(matches!(read(&io, false), Err(Error::Rejected(_))));
        assert_eq!(r.0.borrow().passing, 0);
        assert_eq!(read(&open(false, 0).1, false).err(), Some(Error::Offline));
    }

    #[test]
    fn first_receiver() {
        let (r, io) = open(true, 1);
        let s = read(&io, true).unwrap();
        assert_eq!((s.len(), text(&s, "battery"), r.0.borrow().passing), (1, json!("58 %, charging"), 0));
        let f = Fake::new([&[2, b'O']]);
        let l = Link { io: &f.io(), first: true, seq: Cell::new(1) };
        assert_eq!(l.get(BATTERY), Err(Error::Offline));
        // Checksum as the source computes it.
        assert_eq!(f.sent()[0], (vec![2, 0x80, 8, 0xa7, 0x74, 0x50, 0x41, 8, 0x61, 3, 0x21], 64));
    }
}
