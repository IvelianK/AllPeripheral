// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Every model of every table, against devices that answer anything, and the files made from those tables: `docs/devices.md` and the udev rules.

use crate::{decks, device::*, gamepads, headsets, keyboards, logitech_old, madlions, mice, razer_boards, razer_keyboard, razer_lights, razer_mice, razer_mouse, service, via, via_known};
use serde_json::{Map, Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
    sync::{Mutex, atomic::{AtomicUsize, Ordering}},
};

/// What a device answers.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Say {
    /// Noise shaped like the last command, so that part of it passes the drivers' checks.
    Noise,
    /// That byte, that many times.
    Fill(u8, usize),
    /// The start of the last command.
    Echo(usize),
    /// Noise that never stops, also when nobody waits for it.
    Endless,
}

/// What went through the cable.
#[derive(Default)]
pub(crate) struct Wire {
    pub sent: Cell<usize>,
    /// Milliseconds waited for nothing.
    pub time: Cell<u64>,
    /// It fell asleep.
    pub mute: Cell<bool>,
    /// Changes what an honest device has.
    pub salt: Cell<u64>,
    /// Answers since the last command.
    reads: Cell<u32>,
}

pub(crate) struct Hostile {
    pub wire: Rc<Wire>,
    say: Say,
    state: Cell<u64>,
    last: RefCell<Vec<u8>>,
    left: Cell<u32>,
    habit: Option<Habit>,
    /// The number a Royuan keyboard has to say.
    board: u32,
    /// In a healthy device, the limit of the values.
    fair: Option<usize>,
    /// Always answers the same to the same command.
    honest: Option<u64>,
}

/// What stays the same in every answer. Reading everything takes many in a row, which noise alone seldom gets right.
struct Habit {
    /// How much of the command comes back, and from which byte.
    head: usize,
    from: usize,
    /// A byte of it that says how it went.
    state: Option<(usize, u8)>,
    /// The rest is below this.
    top: usize,
}

impl Hostile {
    pub(crate) fn new(seed: u64) -> Self {
        Self::saying(Say::Noise, seed)
    }

    pub(crate) fn saying(say: Say, seed: u64) -> Self {
        Hostile { wire: Rc::default(), say, state: Cell::new(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1), last: RefCell::default(), left: Cell::new(400), habit: None, board: 0, fair: None, honest: None }
    }

    fn steady(seed: u64) -> Self {
        let mut p = Self::new(seed);
        p.dice(2);
        let state = (p.dice(3) > 0).then(|| (p.dice(4), [0, 0, 1, 2, 0xaa][p.dice(5)]));
        p.habit = Some(Habit { head: 1 + p.dice(8), from: p.dice(2), state, top: [2, 5, 16, 256][p.dice(4)] });
        p.left = Cell::new(2000);
        p
    }

    /// Answers right to the families it knows, with values below a limit.
    fn fair(seed: u64) -> Self {
        let mut p = Self::steady(seed);
        p.fair = Some([5, 16, 256][p.dice(3)]);
        p
    }

    fn honest(seed: u64) -> Self {
        Hostile { honest: Some(seed), ..Self::fair(seed) }
    }

    /// What a healthy device says to `last`, with noise for the values.
    fn healthy(&self, last: &[u8], buf: &mut [u8], top: usize) -> Option<usize> {
        let (report, len) = (buf[0], buf.len());
        let up_to = |n: usize| 1 + self.dice(n) as u8;
        buf.fill_with(|| self.dice(top) as u8);
        buf[0] = report;
        match *last {
            // Compx: in its memory every value goes with its complement, and the stages in groups of four.
            [8, cmd, _, high, low, n, ..] if last.len() == 17 && len >= 17 => {
                let at = u16::from_be_bytes([high, low]);
                buf[..6].copy_from_slice(&[8 + self.dice(2) as u8, cmd, 0, high, low, n]);
                let size = match at {
                    0x0c..0x4c | 0x60..0xa0 => 4,
                    0x1b00.. => 6,
                    _ => 2,
                };
                if cmd == 8 {
                    let first = if size == 4 { at as usize % 4 } else { 0 };
                    let n = up_to(8);
                    for (i, b) in buf[6..16].iter_mut().enumerate() {
                        *b = match (first + i) % size {
                            0 => n,
                            1 if size == 4 => n,
                            i if i == size - 1 => 0x55 - if size == 4 { 2 * n } else { n },
                            _ => 0,
                        };
                    }
                }
                seal(buf);
            }
            // BitMouse, and what the A9 Pro Max says it is.
            [8, _, 0x72, _, _, _, cmd, _, a, b, c, ..] if len >= 64 => {
                (buf[0], buf[1], buf[2], buf[5]) = (8, 0x72, 0, cmd);
                match cmd {
                    0x17 => buf[7..10].copy_from_slice(&[a, b, c]),
                    0x4a => buf[8..13].copy_from_slice(&[2, 1, 0, 0, 0]),
                    _ => {}
                }
            }
            // MCHOSE V3 and Realtek, which inverts every byte.
            [0x4d, _, _, n, low, high, ..] if len >= 64 => {
                (buf[0], buf[4], buf[5]) = (0x4d, low, high);
                buf[8..][..n as usize].copy_from_slice(&last[8..][..n as usize]);
                if low == 3 {
                    buf[10] = up_to(6);
                    buf[11] = self.dice(buf[10] as usize) as u8;
                }
            }
            [0x11 | 0x12, cmd, ..] if matches!(len, 21 | 65) => {
                buf[1] = !cmd;
                if len == 21 { buf[10] |= 8 } else { buf[18] = up_to(6) }
                buf[1..].iter_mut().for_each(|b| *b = !*b);
            }
            // The Yjx mice.
            [0, 0x55, cmd, kind, _, size, ..] if last.len() == 65 && len >= 64 => {
                (buf[0], buf[1], buf[2], buf[4], buf[11]) = (0xaa, cmd, kind, size, up_to(6));
                buf[12] = up_to(buf[11] as usize);
            }
            // The Rapoo mice with profiles.
            [6, 0xa5 | 0xff, _, _, _, _, macros, ..] if len == 33 => {
                buf[1] = 1;
                if macros > 0 {
                    buf[5..].fill(0);
                }
            }
            // Corsair, headsets and keyboards.
            [2, target @ (8 | 9), cmd, ..] if last.len() == 64 && len >= 8 => {
                buf[..4].copy_from_slice(&[1, (target == 9) as u8, cmd, 0]);
                (buf[6], buf[7]) = (0, 0);
            }
            [_, 8, cmd @ (1 | 2), _, ..] if last.len() > 64 && len == last.len() => {
                buf[..3].copy_from_slice(&[0, cmd, 0]);
                buf[4..7].fill(0);
            }
            // Razer: the first bytes say what it is about, and one of its commands answers with the onboard profile.
            [_, 0, _, _, _, _, _, class, cmd, ..] if last.len() == 91 && len >= 91 => {
                let head = if class == 2 { 12 } else { 11 };
                buf[..head].copy_from_slice(&last[..head]);
                buf[1] = 2;
                if (class, cmd) == (5, 0x84) {
                    buf[9] = up_to(5);
                }
                buf[89] = buf[3..89].iter().fold(0, |a, b| a ^ b);
            }
            // Endgame Gear.
            [0xa1, ..] if last.len() == 64 && report & 0xfe == 0xa0 => {
                buf[1] = 1;
                buf[30] = up_to(4);
                buf[29] = self.dice(buf[30] as usize) as u8;
            }
            // Keychron.
            [id @ (0x51 | 0x52), cmd, slot, ..] if report == id => {
                (buf[1], buf[17]) = (cmd, up_to(5));
                if id == 0x52 {
                    buf[2] = slot;
                } else if cmd == 7 {
                    for i in 0..5 {
                        buf[3 + i % 3] = self.dice(buf[17] as usize) as u8;
                        buf[6 + 2 * i] |= 0x40;
                    }
                }
            }
            // SteelSeries mice.
            [0, cmd @ (0xad | 0xab | 0xaa | 0xa9 | 0x92 | 0xd2), ..] if last.len() == 65 => {
                buf[0] = cmd;
                if cmd == 0xad {
                    buf[1] = up_to(5);
                    buf[2] = self.dice(buf[1] as usize) as u8;
                }
            }
            // The functions of the Arctis GameBuds, the same with both connections.
            [0, 0xb0, ..] if len >= 40 => {
                buf[0] = 0xb0;
                for at in [14, 17, 23, 26] {
                    let n = [0, 0xcd, 0xe9, 0xb5][self.dice(4)];
                    buf[at..at + 2].fill(n);
                }
            }
            // Glorious.
            [0, 0, 0, 2, 2, 0, 0x83, ..] if len == 65 => (buf[1], buf[6]) = (0xa1, 0x83),
            // AULA.
            [6, cmd @ 0x80..=0xff, ..] if len == 520 => {
                buf[..8].copy_from_slice(&last[..8]);
                if cmd == 0x84 {
                    buf[9] = up_to(3);
                    buf[134..136].copy_from_slice(&[0x5a, 0xa5]);
                }
            }
            // The memory of the DrunkDeer keyboards.
            [4, 0x55, area, _, _, n, low, high, ..] if len >= 64 => {
                buf[..7].copy_from_slice(&[0xaa, area, 0, 0, n, low, high]);
            }
            _ => return None,
        }
        Some(len)
    }

    /// Below `n`.
    fn dice(&self, n: usize) -> usize {
        let mut x = self.state.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state.set(x);
        (x >> 8) as usize % n
    }

    fn sent(&self, data: &[u8]) {
        *self.last.borrow_mut() = data.to_vec();
        self.wire.sent.set(self.wire.sent.get() + 1);
        self.wire.reads.set(0);
        if let Some(seed) = self.honest {
            let all = data.iter().fold(seed ^ self.wire.salt.get() << 32 ^ 0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3));
            self.state.set(all | 1);
            self.left.set(2000);
        }
    }

    fn pass(&self, ms: u64) {
        self.wire.time.set(self.wire.time.get() + ms);
    }

    fn answer(&self, buf: &mut [u8], ms: i32) -> usize {
        if self.wire.mute.get() {
            self.pass(ms.max(0) as u64);
            return 0;
        }
        let reads = self.wire.reads.get() + 1;
        self.wire.reads.set(reads);
        assert!(reads < 100_000, "it never stops reading");
        let n = match self.say {
            Say::Noise if ms != 0 => self.fill(buf),
            Say::Endless if ms == 0 => buf.len(),
            // Whoever waits for the right answer gives up by the clock, which here would be the real one.
            _ if ms == 0 || reads > 300 => 0,
            Say::Fill(_, len) | Say::Echo(len) => len.min(buf.len()),
            _ => buf.len(),
        };
        match self.say {
            Say::Fill(b, _) => buf[..n].fill(b),
            Say::Echo(_) => {
                let last = self.last.borrow();
                buf[..n].iter_mut().enumerate().for_each(|(i, b)| *b = last.get(i).copied().unwrap_or(0));
            }
            Say::Endless => buf[..n].fill_with(|| self.dice(256) as u8),
            Say::Noise => {}
        }
        if n == 0 {
            self.pass(ms.max(0) as u64);
        }
        n
    }

    fn fill(&self, buf: &mut [u8]) -> usize {
        if self.left.get() == 0 || self.dice(40) == 0 {
            return 0;
        }
        self.left.set(self.left.get() - 1);
        let last = self.last.borrow();
        if let Some(top) = self.fair
            && let Some(n) = self.healthy(&last, buf, top)
        {
            return n;
        }
        // Before and after each request, a Royuan keyboard has to say its number. It answers with the command or with a bare page.
        if self.board != 0 && last.len() == 65 {
            let top = [2, 5, 256][self.dice(3)];
            buf.fill_with(|| self.dice(top) as u8);
            buf[1] = if last[1] == 0x8f || self.dice(2) == 0 { last[1] } else { 0 };
            if last[1] == 0x8f {
                buf[2..6].copy_from_slice(&self.board.to_le_bytes());
            }
            return buf.len();
        }
        if let Some(h) = &self.habit {
            for (i, b) in buf.iter_mut().enumerate() {
                *b = if i < h.head { last.get(i + h.from).copied().unwrap_or(0) } else { self.dice(h.top) as u8 };
            }
            if let Some((at, v)) = h.state
                && let Some(b) = buf.get_mut(at)
            {
                *b = v;
            }
            seal(buf);
            return buf.len();
        }
        let shape = self.dice(8);
        for (i, b) in buf.iter_mut().enumerate() {
            *b = match shape {
                0 => self.dice(256) as u8,
                1 => last.get(i + 1).copied().unwrap_or(0),
                2 => 0xff,
                _ => last.get(i).copied().unwrap_or(0),
            };
        }
        let from = [0, 4, 6, 8][self.dice(4)];
        // Wooting frames its answers and sends settings as protobuf.
        if let [1, 0xd1, 0xda, id, ..] = last[..]
            && self.dice(8) > 0
        {
            let mut inner = vec![];
            for field in 1..=self.dice(10) as u8 {
                inner.extend([field << 3, self.dice(128) as u8]);
            }
            let body = if id == 11 { vec![self.dice(5) as u8] } else { [&[0x0a, inner.len() as u8], &inner[..]].concat() };
            let frame = [&[2, 0xd1, 0xda, id, 0x88, body.len() as u8, 0], &body[..]].concat();
            if let Some(b) = buf.get_mut(..frame.len()) {
                b.copy_from_slice(&frame);
                return frame.len();
            }
        }
        for _ in 0..self.dice(24) {
            let value = [0xff, 0, self.dice(12) as u8, self.dice(256) as u8][self.dice(4)];
            if let Some(b) = buf.get_mut(from + self.dice(40)) {
                *b = value;
            }
        }
        // The key maps of NuPhy have the kind of function in the first byte of each entry.
        if buf.len() == 2047 && self.dice(8) > 0 {
            for e in buf[8..].chunks_mut(4) {
                e[0] = [0, 0, 1, 4, 6, 0x0c, 0x0e, 0x20][self.dice(8)];
                e[e.len() - 1] = self.dice(256) as u8;
            }
        }
        // HyperX accepts the command and then sends the profile.
        if last.len() == 65 && last[..2] == [0, 4] && self.dice(8) > 0 {
            buf[1..5].copy_from_slice(&if self.dice(2) == 0 { [4, last[2], 0, 1] } else { [self.dice(5) as u8, 0, 0, 0] });
            buf[5] = self.dice(2) as u8;
            buf[9] = self.dice(16) as u8;
            return 65;
        }
        // The Legion repeats the command and lists its lights and its effects.
        if last.len() == 960 && last[0] == 7 && self.dice(40) > 0 {
            buf.fill(0);
            buf[..2].copy_from_slice(&last[..2]);
            buf[4] = if last[1] == 0xcc { last[4] } else { self.dice(8) as u8 * (last[1] != 0xd1) as u8 };
            match last[1] {
                0xc4 => (buf[5], buf[6]) = (1 + self.dice(9) as u8, 1 + self.dice(22) as u8),
                0xc5 => buf[6..90].chunks_mut(3).for_each(|c| (c[1], c[2]) = [(self.dice(0xaa) as u8, 0), (0xdd, 5)][self.dice(8) / 7]),
                0xcc => {
                    for n in 0..self.dice(12) {
                        let group = [n as u8 + 1, 6, 1, self.dice(15) as u8, 2, self.dice(5) as u8, 3, self.dice(4) as u8, 4, self.dice(7) as u8, 5, self.dice(4) as u8, 6, 0, 1, 9, 8, 7, 2, self.dice(0xaa) as u8, 0, self.dice(0xaa) as u8, 0];
                        buf[7 + n * group.len()..][..group.len()].copy_from_slice(&group);
                    }
                }
                _ => {}
            }
            return buf.len();
        }
        // Razer repeats the request, with its checksum.
        if last.len() == 91 && last[1] == 0 && last[6] != 0 && self.dice(40) > 0 {
            buf[..91].copy_from_slice(&last);
            buf[1] = 2;
            for _ in 0..self.dice(6) {
                buf[9 + self.dice(80)] = [self.dice(6), self.dice(256)][self.dice(2)] as u8;
            }
            buf[89] = buf[3..89].iter().fold(0, |a, b| a ^ b);
            return 91;
        }
        // EVision repeats the head of the request.
        if let [4, _, _, command @ 1..=0x0b, ..] = last[..]
            && last.len() == 64
            && self.dice(40) > 0
        {
            buf[..8].copy_from_slice(&last[..8]);
            for b in &mut buf[8..64] {
                *b = if command == 5 { self.dice(6) as u8 } else { [0x20, 0x30, 0x40, 0, 1, self.dice(256) as u8][self.dice(6)] };
            }
            if command == 5 && last[5] == 0 {
                buf[8] /= 3;
            }
            if command == 3 {
                buf[8..15].copy_from_slice(&[0xaa, 0x55, 0, 0, 0, 128, 4]);
            }
            return 64;
        }
        // AULA ends its configuration with a mark and, over the air, splits everything into numbered packets.
        if buf.len() == 520 && self.dice(8) > 0 {
            buf[134..136].copy_from_slice(&[0x5a, 0xa5]);
        }
        if let [0x13, command, _, index, about, ..] = last[..]
            && let Some(b) = buf.get_mut(..20)
            && self.dice(80) > 0
        {
            let count = match command {
                0x44 => 10,
                0x41 => 36,
                0x42 => 27,
                0x43 => 37,
                0x49 => 35,
                _ => 1,
            };
            let index = if command & 0x40 != 0 { (self.left.get() % count) as u8 } else { index };
            b[..5].copy_from_slice(&[0x13, command, count as u8, index, about & 0xf0 | 14]);
            if (command, index) == (0x44, 9) {
                b[5..7].copy_from_slice(&[0x5a, 0xa5]);
            }
            b[19] = b[..19].iter().fold(0, |s, x| s.wrapping_add(*x));
            return 20;
        }
        // The two most common checksums.
        if buf.len() >= 17 && self.dice(2) == 0 {
            seal(buf);
        }
        if buf.len() >= 91 && self.dice(2) == 0 {
            buf[1] = 2;
            buf[89] = buf[3..89].iter().fold(0, |a, b| a ^ b);
        }
        match self.dice(6) {
            0 => self.dice(buf.len() + 1),
            1 => buf.len().min(17),
            2 => buf.len().min(20),
            _ => buf.len(),
        }
    }
}

/// The checksum of the Compx mice.
fn seal(buf: &mut [u8]) {
    if buf.len() >= 17 {
        buf[16] = buf[..16].iter().fold(0x55, |a: u8, b| a.wrapping_sub(*b));
    }
}

macro_rules! port {
    ($port:path, $($input:tt)*) => {
        impl $port for Hostile {
            fn write(&self, data: &[u8]) -> Result<()> {
                self.sent(data);
                Ok(())
            }
            fn feature(&self, data: &[u8]) -> Result<()> {
                self.sent(data);
                Ok(())
            }
            fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
                Ok(self.answer(buf, 1))
            }
            fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
                Ok(self.answer(buf, ms))
            }
            fn pause(&self, ms: u64) {
                self.pass(ms);
            }
            $($input)*
        }
    };
}
port!(headsets::Port, fn input(&self, buf: &mut [u8]) -> Result<usize> { Ok(self.answer(buf, 1)) });
port!(keyboards::Port,);

impl via::Io for Hostile {
    fn write(&self, data: &[u8]) -> Result<()> {
        // The answer does not carry the report number.
        self.sent(&data[1..]);
        Ok(())
    }
    fn read(&self, ms: i32) -> Result<Option<[u8; via::LEN]>> {
        let mut b = [0; via::LEN];
        if !matches!(self.say, Say::Noise) {
            return Ok((self.answer(&mut b, ms) > 0).then_some(b));
        }
        if ms == 0 || self.left.get() == 0 || self.dice(200) == 0 {
            return Ok(None);
        }
        self.left.set(self.left.get() - 1);
        // Reading everything takes many requests: only some answers fail to repeat the start of theirs.
        if self.fair.is_none() && self.dice(200) == 0 {
            self.fill(&mut b);
        } else {
            b.iter_mut().zip(&*self.last.borrow()).for_each(|(b, l)| *b = *l);
            // Vial's start with the result.
            let vial = b[0] == 0xfe;
            if vial {
                b[0] = (self.dice(200) == 0) as u8;
            }
            let bare = vial || b[1..4] == [0; 3];
            let (from, top) = (if bare || self.dice(200) == 0 { 1 + self.dice(3) } else { 4 }, [6, 12, 256][self.dice(3)]);
            b[from..].fill_with(|| self.dice(top) as u8);
            // The pairs of opposite keys of a Keychron.
            if self.fair.is_some() && b[0] == 0xa7 {
                b[2] = 0;
                match b[1] {
                    7 => b[3] = 1 + self.dice(12) as u8,
                    8 => b[3..30].fill_with(|| 4 + self.dice(20) as u8),
                    _ => {}
                }
            }
        }
        Ok(Some(b))
    }
}

impl crate::logitech::Wire for Hostile {
    fn request(&self, _: u8, _: u8, _: u8, _: &[u8], _: bool) -> std::result::Result<Vec<u8>, crate::hidpp::Error> {
        if self.left.get() == 0 {
            return Err(crate::hidpp::Error::NoReply);
        }
        self.left.set(self.left.get() - 1);
        let top = [3, 8, 256][self.dice(3)];
        Ok((0..60).map(|_| self.dice(top) as u8).collect())
    }
    fn register(&self, addr: u8, sub: u8, register: u8, args: &[u8]) -> std::result::Result<Vec<u8>, crate::hidpp::Error> {
        self.sent(&[&[addr, sub, register], args].concat());
        if self.wire.mute.get() {
            return Err(crate::hidpp::Error::NoReply);
        }
        self.request(addr, 0, 0, args, true)
    }
    fn reconnected(&self) -> bool {
        false
    }
}

pub(crate) type Open = fn(usize, Hostile) -> Box<dyn Driver>;

/// Each table: how many models it has and how to open one.
pub(crate) fn tables() -> [(usize, Open); 10] {
    [
        (mice::models::MODELS.len(), |i, p| mice::fake(i, Box::new(p))),
        (headsets::models::MODELS.len(), |i, p| headsets::fake(i, Box::new(p))),
        (keyboards::count(), |i, p| keyboards::fake(i, p)),
        (razer_keyboard::count(), |i, p| razer_keyboard::fake(i, p)),
        (razer_lights::count(), |i, p| razer_lights::fake(i, p)),
        (via::count(), |i, p| via::fake(i, p)),
        (razer_mice::MODELS.len(), |i, p| razer_mouse::fake(i, p)),
        (gamepads::count(), |i, p| gamepads::fake(i, p)),
        (decks::count(), |i, p| decks::fake(i, p)),
        (logitech_old::MODELS.len(), |i, p| logitech_old::fake(i, p)),
    ]
}

fn extremes(s: &Setting) -> Vec<Value> {
    let mut out = vec![s.value.clone(), json!(null), json!(-1), json!(1e300), json!({}), json!([[]])];
    match &s.kind {
        Kind::Range { min, max, .. } => out.extend([json!(min), json!(max)]),
        Kind::Choice { options } => out.extend(options.iter().map(|o| o.value.clone())),
        Kind::Toggle => out.extend([json!(true), json!(false)]),
        Kind::Effect { options, .. } => out.extend(options.iter().map(|o| json!({"effect": o.value, "colors": vec!["#ff80ff"; o.colors as usize], "speed": 3, "direction": 2}))),
        _ => {}
    }
    out
}

/// What the catalog says that a model of a table offers.
fn listed(boards: &[(u16, u16, String, Vec<&'static str>)], table: usize, i: usize) -> Option<Vec<&'static str>> {
    (table < 2 || table == 2 && i < keyboards::plain() || table == 4 || table >= 6).then(|| match table {
        0 => mouse(&mice::models::MODELS[i]),
        1 => headset(&headsets::models::MODELS[i]),
        4 => razer_lights::offers(&razer_boards::MODELS[i]),
        6 => razer_mouse::offers(&razer_mice::MODELS[i]),
        7 => gamepads::listed()[i].3.clone(),
        8 => decks::listed()[i].3.clone(),
        9 => logitech_old::MODELS[i].says().2,
        _ => boards.get(i).map(|b| b.3.clone()).unwrap_or_default(),
    })
}

/// A broken or malicious device can make a driver fail, not bring it down.
#[test]
fn nothing_a_device_answers_brings_a_driver_down() {
    let rounds: u64 = std::env::var("ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(4);
    let (mut read, mut seen) = (0, BTreeMap::<String, u32>::new());
    let boards = keyboards::listed();
    for (table, (count, open)) in tables().into_iter().enumerate() {
        for i in 0..count {
            let listed = listed(&boards, table, i).map(words);
            for round in 0..rounds {
                let seed = (table as u64) << 40 | (i as u64) << 20 | round;
                let run = || {
                    let mut d = open(i, Hostile::new(seed + 1));
                    let settings = d.read().unwrap_or_default();
                    for s in &settings {
                        for v in extremes(s) {
                            let _ = d.write(s.id, &v);
                        }
                    }
                    // The onboard profile goes before what is saved in it.
                    assert!(!settings.iter().skip(1).any(|s| d.reloads(s.id)), "the profile is not the first setting");
                    // The way the service writes, saves and restores.
                    let mut d = open(i, Hostile::new(seed + 1));
                    if let Ok(now) = d.read() {
                        let mut original: Map<String, Value> = now.iter().map(|s| (s.id.into(), s.value.clone())).collect();
                        assert!(service::apply(&mut *d, now.clone(), &original).is_ok(), "what it already has is not a change");
                        let want = now.iter().filter_map(|s| Some((s.id.into(), extremes(s).pop()?))).collect();
                        if let Ok(mut now) = service::apply(&mut *d, now, &want) {
                            let _ = service::undo(&mut *d, &mut now, &mut original);
                        }
                    }
                    settings
                };
                let settings = catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| panic!("table {table}, model {i}, round {round}"));
                read += !settings.is_empty() as u32;
                for s in settings {
                    let found = shown(&s).map(word);
                    // Only the wireless ones have a battery to answer about.
                    // Some Logitech headsets say by themselves which extras they have, so the list does not promise them.
                    let says = table == 1 && matches!(headsets::models::MODELS[i].proto, headsets::Proto::Logitech(headsets::logitech::Variant::ProX2 | headsets::logitech::Variant::ProX3 | headsets::logitech::Variant::G522 | headsets::logitech::Variant::G325));
                    let known = says || found.is_none_or(|w| listed.as_ref().is_none_or(|listed| listed.contains(w) || w == "DPI stages" && listed.contains("DPI") || w == "Battery level" && table == 0 && mice::models::MODELS[i].vid == 0x1b1c));
                    assert!(known, "table {table}, model {i}: {found:?} is not in its list, {listed:?}");
                    *seen.entry(format!("{table} {} | {}", s.group, s.id)).or_default() += 1;
                }
            }
        }
    }
    println!("read {read}");
    for (k, n) in &seen {
        println!("SEEN {n} {k}");
    }
    assert!(read > 100, "the noise has to get past the first checks: {read}");
}

/// Every model, awake, changed meanwhile and asleep: what is seen after asking for the battery alone is what a whole reading would show.
#[test]
fn the_battery_alone_is_the_one_of_a_whole_reading() {
    let show = |r: &Result<Vec<Setting>>| r.as_ref().map(|s| json!(s)).map_err(Clone::clone);
    let is_battery = |id: &str| matches!(id, "battery" | "battery_left" | "battery_right" | "battery_case" | "battery_spare");
    let (mut alone, mut wrong) = (0, vec![]);
    for (table, (count, open)) in tables().into_iter().enumerate() {
        for (i, round) in (0..count).flat_map(|i| (0..6).map(move |round| (i, round))) {
            let port = Hostile::honest((table as u64) << 40 | (i as u64) << 20 | round);
            let wire = port.wire.clone();
            let mut d = open(i, port);
            let _ = d.read();
            let before = wire.sent.get();
            let Ok(last) = d.read() else { continue };
            let whole = wire.sent.get() - before;
            // With a level, and one that says the same twice.
            if !last.iter().any(|s| is_battery(s.id) && s.value.as_str().is_some_and(|v| v.contains(" %"))) || show(&d.read()) != show(&Ok(last.clone())) {
                continue;
            }
            let mut fail = |what: String| wrong.push(format!("table {table}, model {i}, round {round}: {what}"));
            let before = wire.sent.get();
            let now = d.read_battery(&last);
            let few = wire.sent.get() - before;
            match now {
                Ok(None) => {}
                Ok(Some(now)) if json!(now) == json!(last) && few <= whole => alone += 1,
                now => fail(format!("{few} orders of {whole}, {:?}", now.map(|_| ()))),
            }
            for salt in 1..4 {
                wire.salt.set(salt);
                let after = d.read();
                wire.salt.set(0);
                let _ = d.read();
                wire.salt.set(salt);
                let has = |s: &[Setting]| s.iter().any(|s| s.id == "profile");
                let pick = |s: &[Setting]| s.iter().filter(|s| is_battery(s.id) || s.id == "profile" && has(&last)).map(|s| (s.id, s.value.clone())).collect::<Vec<_>>();
                match (d.read_battery(&last), &after) {
                    // Another mouse on the other side of the receiver.
                    (Ok(Some(_)), Ok(after)) if has(&last) && !has(after) => {}
                    (Ok(Some(now)), Ok(after)) if pick(&now) != pick(after) => fail(format!("{:?} and not {:?}", pick(&now), pick(after))),
                    (Err(e @ (Error::Offline | Error::Io(_))), Ok(_)) => fail(format!("{e:?}, but it answers")),
                    _ => {}
                }
            }
            wire.salt.set(0);
            let _ = d.read();
            wire.mute.set(true);
            let asleep = d.read_battery(&last);
            let full = d.read();
            let asleep = match asleep {
                Ok(Some(s)) => Ok(s),
                Err(e @ (Error::Offline | Error::Io(_))) => Err(e),
                _ => full.clone(),
            };
            if show(&asleep) != show(&full) {
                fail(format!("asleep, {:?} and not {:?}", asleep.map(|_| ()), full.map(|_| ())));
            }
        }
    }
    assert!(wrong.is_empty(), "{} {:#?}", wrong.len(), wrong);
    assert!(alone > 500, "{alone}");
}

/// Id of a setting, if it can be changed or says something about the device.
fn shown(s: &Setting) -> Option<&'static str> {
    match &s.kind {
        Kind::Info if !READ_ONLY.contains(&word(s.id)) => None,
        Kind::Effect { keys, .. } if !keys.is_empty() => Some("keys"),
        _ => Some(s.id),
    }
}

const READ_ONLY: [&str; 3] = ["Battery level", "Chat mix level", "Microphone state"];

/// The few words the list uses for each setting.
fn word(id: &str) -> &'static str {
    match id {
        "battery" | "battery_left" | "battery_right" | "battery_case" | "battery_spare" => "Battery level",
        "chatmix" => "Chat mix level",
        "mic_state" => "Microphone state",
        "keys" => "Per-key lighting",
        "deck_keys" => "Keys",
        "stages" | "dpi_stage" => "DPI stages",
        "rate" | "rate_air" => "Polling rate",
        "keymap" | "apex_keymap" | "assign" => "Key assignments",
        "travel" => "Actuation",
        "rapid" => "Rapid Trigger",
        "pair" => "Opposite keys",
        "deer_turbo" => "Key repeat",
        "game" => "Game mode",
        "switches" => "Switch response",
        "macros" => "Macros",
        "profile" | "edited_profile" => "Profiles",
        "lod" | "motion_sync" | "angle_snap" | "ripple" | "sensor" | "max_fps" | "lift" | "landing" | "rotation" | "mode" | "glass" | "scan" | "acceleration" | "deceleration" => "Sensor",
        "debounce" | "debounce_up" | "wheel_debounce" | "button_response" | "slamclick" => "Debounce",
        "scroll_speed" | "wheel" | "wheel_mode" | "wheel_accel" | "wheel_accel_level" | "wheel_smart" | "wheel_smart_level" | "wheel_feel" | "wheel_invert" | "wheel_tilt" | "invert_scroll" | "hires_scroll" => "Scroll wheel",
        "turbo" | "turbo_time" | "high_speed" | "low_latency" | "tachyon" => "Performance mode",
        "fan" => "Fan",
        "saver" => "Battery saver",
        "long_range" | "full_power" | "lan" => "Wireless range",
        "idle" | "sleep" | "deep_sleep" | "sleep_bt" | "auto_sleep" | "wake" | "wake_motion" => "Sleep",
        "low_battery" | "low_power" => "Low battery threshold",
        "eq" | "eq_on" | "eq_preset" | "preset" | "enhancement" => "Equalizer",
        "volume" | "gain" | "wheel_left" | "wheel_right" => "Volume",
        "limiter" | "volume_limit" | "drc" => "Volume limit",
        "sidetone" | "sidetone_ear" | "sidetone_level" => "Sidetone",
        "line_out" => "Line output",
        "in_ear" => "Ear detection",
        "chat_mix" | "stream" | "stream_mic" | "stream_chat" | "stream_game" | "stream_aux" | "stream_main" => "Chat mix",
        "anc" | "anc_level" | "anc_adaptive" | "anc_startup" | "anc_button" | "anc_ambient" | "anc_voice" => "Noise canceling",
        "spatial" | "dirac" => "Spatial sound",
        "hearing" | "hearing_mode" | "hearing_level" => "Sound detail",
        "voice" | "voice_language" | "prompts" | "prompts_volume" | "prompts_buttons" => "Voice prompts",
        "noise" | "rotate_mute" => "Microphone",
        "effect" | "brightness" | "dark" | "hand_detection" | "underglow" => "Lighting",
        "fn_swap" => "Fn keys",
        _ if id.starts_with("stick_") => "Sticks",
        _ if id.starts_with("trigger_") => "Triggers",
        _ if id.starts_with("vibration") => "Vibration",
        _ if id.starts_with("gyro") => "Gyroscope",
        _ if id.starts_with("lever_") => "Key assignments",
        _ if id.starts_with("buttons") => "Buttons",
        _ if id.starts_with("dpi") => "DPI",
        _ if id.starts_with("color_") => "DPI stages",
        _ if id.starts_with("eq_") => "Equalizer",
        _ if id.starts_with("mic_") => "Microphone",
        _ if id.starts_with("click_") => "Actuation",
        _ if id.starts_with("bt_") => "Bluetooth",
        _ if ["light", "led", "boot_", "rest_", "bright_", "mute_light", "dongle_", "dock_", "low_light"].iter().any(|p| id.starts_with(p)) => "Lighting",
        _ => "",
    }
}

fn words(ids: Vec<&'static str>) -> BTreeSet<&'static str> {
    let mut out: BTreeSet<_> = ids.iter().flat_map(|i| i.split(' ')).map(word).collect();
    assert!(!out.contains(""), "a setting without a word in {ids:?}");
    if out.contains("DPI") {
        out.remove("DPI stages");
    }
    out
}

/// What a mouse offers, read from each driver. For a receiver, what any of its mice does.
fn mouse(m: &mice::Model) -> Vec<&'static str> {
    use mice::{Proto::*, aerox::Variant as A, asus, aurora, compx::{self, Buttons, Id}, endgame::{Gen, Variant as G}, esports::Variant as E, fusion::Variant as F, gseries, hyperx, keychron::Variant as K, kludge, mchose, others::Variant as O, pending::Variant as P, rapoo, roccat::Variant as R, shark, steelseries::{Dpi, Old, Variant as S}, cherry};
    let optional = |on: bool, id| if on { id } else { "" };
    let ids = match m.proto {
        Aerox(v) => match v {
            A::Aerox9(_) => vec!["rate dpi_1 buttons light sleep battery"],
            A::Air(.., t) => vec!["rate dpi_1 light sleep battery", optional(t.is_some(), "buttons")],
            A::RivalPro => vec!["rate dpi buttons sleep debounce motion_sync turbo lan led battery"],
            A::Rival3Wireless => vec!["rate dpi_1 light debounce sleep battery buttons"],
            A::Mute(v) => vec!["rate dpi buttons", if v.battery { "battery" } else { "light" }],
        },
        Asus(asus::Variant { conf: None, .. }) => vec!["light"],
        Asus(asus::Variant { conf: Some(c), lights, .. }) => vec![
            "profile rate angle_snap dpi_1 buttons", optional(!lights.zones.is_empty(), "light"), optional(c.debounce, "debounce"), optional(c.battery != asus::Battery::No, "battery"),
            optional(c.sleep, "sleep"), optional(c.low, "low_battery"), optional(c.lift != asus::Lift::No, "lod"),
        ],
        Aula(_) => vec!["rate dpi_1 stages lod motion_sync angle_snap rotation debounce sleep battery", optional(!m.name.starts_with("AULA X9"), "light")],
        Aurora(v) => vec!["profile rate dpi_1 lod debounce sleep turbo rotation buttons battery", optional(matches!(v, aurora::Variant::WlReceiver(_)), "light")],
        SteelSeries(S::V1(d, o)) => vec![optional(d != Dpi::No, "rate dpi_1"), optional(o != Old::Dark, "light"), optional(matches!(o, Old::Rival300 | Old::SenseiRaw), "buttons")],
        SteelSeries(S::V2(None) | S::V3(false)) => vec!["light"],
        SteelSeries(S::V2(_) | S::V3(_)) => vec!["light rate dpi_1 buttons"],
        SteelSeries(S::V3Extra(l)) => vec!["rate dpi_1", if l.is_some() { "light" } else { "buttons" }],
        SteelSeries(S::V4) => vec!["rate dpi_1 light battery buttons"],
        Shark(v) => [vec!["profile rate dpi_1 debounce angle_snap ripple sleep battery"], shark::offers(v)].concat(),
        SinoWealth => vec!["profile rate debounce dpi_1 buttons light"],
        Roccat(R::KoneXtd | R::KoneXtdOptical | R::KonePlus) => vec!["profile rate dpi_1 light buttons macros"],
        Roccat(R::KonePure) => vec!["profile rate dpi_1 buttons macros"],
        Roccat(R::KoneEmp) => vec!["profile rate dpi_1 light buttons"],
        Roccat(R::Older(t)) => t.offers(),
        Roccat(R::Tyon) => vec!["profile rate dpi_1 light buttons"],
        Roccat(R::KoneXp) => vec!["profile light buttons"],
        Roccat(R::Aimo) => vec!["dpi_1 light buttons"],
        Roccat(R::AimoRemastered) => vec!["profile rate dpi_1 angle_snap light buttons"],
        KoneAir => vec!["profile rate dpi_1 angle_snap lod debounce light buttons battery"],
        Roccat(_) | Light(_) | Mat(_) | Evga(_) => vec!["light"],
        Cherry(v) => vec![if v == cherry::Variant::Stream { "dpi_stage wheel_feel wheel_tilt" } else { "rate dpi_1 dpi_stage light brightness" }],
        Glorious => vec!["profile rate dpi_1 dpi_color_1 stages dpi_stage lod motion_sync debounce light brightness buttons"],
        Bykc(air) => vec!["profile rate dpi_1 light angle_snap lod ripple wake low_latency saver", optional(air, "battery")],
        Other(O::Etekcity) => vec!["profile dpi_1 buttons"],
        Other(O::GSkill) => vec!["profile rate dpi_1"],
        Other(O::MarsGaming) => vec!["profile rate dpi_1 light buttons"],
        Other(O::Nubwo) => vec!["dpi rate light"],
        Rat8 => vec!["light"],
        G3m => vec!["battery rate dpi_1 dpi_stage angle_snap ripple debounce lod"],
        M3 => vec!["rate dpi_1 stages lod ripple angle_snap motion_sync debounce"],
        Mc7 => vec!["profile rate dpi_1 lod motion_sync angle_snap rotation debounce sleep saver vibration bright_screen light buttons battery"],
        Pending(P::Classic) => vec!["dpi"],
        Pending(P::Pro) => vec!["dpi rate lod light buttons"],
        Pending(P::Castor) => vec!["profile rate dpi_1 lod angle_snap rotation light buttons"],
        Pending(P::Dualblader) => vec!["rate buttons"],
        Pending(P::M800(_)) => vec!["rate dpi_1 light"],
        Compx(v) => match (v.id, v.conf) {
            (Id::AttackShark, _) => vec!["profile rate dpi_1 lod debounce motion_sync angle_snap ripple sensor sleep led buttons macros battery"],
            (Id::Areson, _) => vec!["profile rate dpi_1 lod debounce angle_snap ripple sleep light buttons macros battery"],
            (_, None) => vec!["battery"],
            (_, Some(c)) => {
                let mut out = vec!["rate battery", if matches!(c.dpi, compx::Dpi::Unknown) && !matches!(v.id, Id::Atk | Id::Common) { "stages" } else { "dpi_1" }, optional(v.reply == 8, "profile"), optional(c.buttons != Buttons::None, "buttons"), optional(c.buttons == Buttons::Macros, "macros")];
                out.extend(c.fields.iter().map(|f| f.id));
                out
            }
        },
        Corsair(v) => {
            let radio = ["Wireless", "Dark Core", "receiver"].iter().any(|w| m.name.contains(w));
            vec!["dpi rate angle_snap button_response", optional(v.spec.is_none_or(|s| !s.lift.is_empty()), "lod"), optional(radio, "battery")]
        }
        CorsairLegacy(v) => vec![optional(v.rate, "rate"), "dpi_1 angle_snap", optional(v.lift, "lod"), optional(!v.zones.is_empty(), "light"), optional(v.dark, "battery")],
        Endgame(v) => vec![
            "rate dpi_1 lod angle_snap slamclick",
            optional(!matches!(v, G::Wired(Gen::V1)), "buttons"),
            optional(v == G::Receiver, "battery"),
        ],
        Esports(E::NinjutsoReceiver | E::Ten | E::SoraV3) => vec!["rate dpi_1 lod battery"],
        Esports(E::Finalmouse(out, _)) => vec!["dpi rate lod battery", optional(out == 4, "led")],
        Esports(E::Vaxee(_)) => vec!["rate mode battery"],
        Esports(E::Glorious) => vec!["rate bright_wired battery"],
        Esports(E::Darmoshark(_) | E::Ajazz | E::Zowie) => vec!["battery"],
        Fusion(v) => vec!["profile rate dpi_1 lod debounce buttons", optional(!matches!(v, F::Wired(b) if !b.power), "sleep battery")],
        GSeries(gseries::Variant::G300 | gseries::Variant::G600) => vec!["profile rate dpi_1 light buttons"],
        HyperX(hyperx::Variant::SagaPro(_)) => vec!["rate dpi_1 light battery"],
        HyperX(hyperx::Variant::Dart) => vec!["rate dpi_1 light buttons battery"],
        HyperX(v) => vec!["rate dpi_1 lod light buttons battery", optional(v == hyperx::Variant::Haste, "low_battery")],
        Incott(_) if m.name.starts_with("AULA") => vec!["rate dpi_1 stages lod sensor debounce sleep buttons"],
        Incott(air) => vec!["rate dpi_1 stages lod sensor debounce sleep buttons", if air { "led" } else { "battery" }],
        Kludge(kludge::Variant::Mg5(_)) => vec!["rate dpi_1 stages lod sensor debounce sleep buttons light battery"],
        Kludge(kludge::Variant::M30) => vec!["rate dpi_1 stages lod debounce sleep buttons light"],
        Keychron(v) => vec!["rate dpi_1 lod wheel_invert debounce battery", match v { K::M1 => "buttons light", K::Basic => "", K::EightK => "profile sleep buttons" }],
        Rapoo(v) if v.full() => vec!["profile rate mode lod debounce sleep dpi_1 dpi_stage buttons macros battery"],
        Rapoo(rapoo::Variant::Vt3s) => vec!["rate mode lod sleep battery"],
        Rapoo(rapoo::Variant::Vt2Rt) => vec!["rate mode lod sleep click_left_point click_left_rapid battery"],
        Rapoo(_) => vec!["rate dpi_1 lod debounce sleep battery"],
        Redragon(mice::redragon::Variant::M721Pro) => vec!["profile rate dpi_1 light"],
        Redragon(_) => vec!["profile rate scroll_speed dpi_1 buttons light"],
        Royuan(v) => {
            let yari = v.model == crate::mice::royuan::Brand::Yari;
            vec!["rate dpi_1 debounce lod sleep buttons", optional(yari, "profile"), optional(v.radio || !yari, "battery")]
        }
        Xctech => vec!["rate dpi_1 lod debounce sleep light buttons battery"],
        Yjx(crate::mice::yjx::Variant::Vgn { sensor, radio, .. }) => vec!["rate dpi_1 invert_scroll debounce sleep buttons", optional(sensor, "lod"), optional(radio, "battery")],
        Yjx(_) => vec!["rate dpi_1 lod invert_scroll debounce sleep buttons battery"],
        Mchose(mchose::Variant::Realtek(..)) => vec!["rate dpi_1 ripple debounce sleep buttons battery"],
        Mchose(_) => vec!["profile rate dpi_1 lod debounce sleep battery"],
        BitMouse(_) => vec!["rate dpi_1 lod debounce sleep battery", optional(m.name.contains("A9 Pro Max 2.0") || m.name.contains("receiver"), "profile led buttons")],
    };
    ids.into_iter().filter(|i| !i.is_empty()).collect()
}

/// What a headset offers, read from each driver.
fn headset(m: &headsets::Model) -> Vec<&'static str> {
    use headsets::{Proto::*, blackshark::Family, corsair::Variant::*, hyperx::Variant::*, jbl::Variant::*, logitech::Variant as L, asus::Variant as Rog, mchose::Variant as H, others::{Mic, Variant as O}, razer::Variant as R, sony::Variant as S, steelseries::Variant::*, turtle::Variant as T};
    let ids = match m.proto {
        SteelSeries(v) => match v {
            Arctis1 => "battery sidetone idle mic_volume mic_state",
            Arctis5 { lights } => if lights { "sidetone mic_noise drc light" } else { "sidetone mic_noise drc" },
            ArctisPro => "battery sidetone idle",
            GameDac => "sidetone gain mic_agc line_out stream_game bright_screen",
            Siberia350 => "effect",
            Arctis7 => "battery chatmix sidetone idle lights mic_volume",
            Arctis7Plus => "battery chatmix sidetone eq idle mic_volume",
            Nova4 => "battery chatmix sidetone eq limiter mic_volume idle",
            Arctis9 => "battery chatmix sidetone idle",
            GameBuds => "battery anc eq limiter sidetone mic_volume in_ear idle buttons",
            Nova3 => "sidetone eq mic_volume light",
            Nova3P => "battery sidetone eq limiter mic_volume idle long_range",
            Nova5 => "battery chatmix sidetone eq limiter mic_volume idle long_range",
            Nova7 { mix: false, .. } => "battery eq limiter mic_volume idle bt_on",
            Nova7 { .. } => "battery chatmix sidetone eq limiter mic_volume idle bt_on",
            Nova7Gen2 { mix: false } => "battery eq limiter mic_volume mic_state idle bt_on",
            Nova7Gen2 { .. } => "battery chatmix sidetone eq limiter mic_volume mic_state idle bt_on",
            NovaPro => "battery chatmix sidetone eq gain anc mic_volume mic_state line_out stream_main idle lights bt_on long_range",
            NovaProWired => "chatmix sidetone eq gain mic_volume line_out stream_main bright_screen",
            NovaElite | NovaProOmni => "battery sidetone eq anc limiter mic_volume mic_state line_out idle bright_screen bt_on",
        },
        HyperX(v) => match v {
            Cloud2 => "battery idle",
            Cloud2Kingston => "battery sidetone idle",
            Cloud3 => "sidetone",
            Cloud3Wireless => "battery sidetone idle mic_state",
            Cloud3S => "battery sidetone eq idle voice mic_state",
            CloudAlpha => "battery sidetone idle voice mic_state",
            CloudAlpha2 => "battery chatmix sidetone eq_preset",
            CloudAlphaS => "sidetone chatmix mic_state",
            Cloud2Core => "battery sidetone mic_gate idle mic_state",
            Stinger2 => "battery sidetone idle mic_state",
            CloudFlight | CloudFlight2 => "battery",
            QuadCastS | QuadCast2S => "effect",
            QuadCast2 => "brightness",
            QuadCast2Mic => "mic_pattern",
        },
        Corsair(v) => match v {
            Void { .. } => "battery mic_state lights sidetone",
            V2 { max: true } => "battery mic_state sidetone idle anc wheel_left mic_light",
            V2 { .. } => "battery mic_state sidetone idle",
            Virtuoso { sidetone: true, .. } => "battery lights idle sidetone mic_state",
            Virtuoso { .. } => "battery lights idle",
        },
        Dac(_) => "eq",
        Sony(v) => match v {
            S::InzoneH5 => "battery chatmix sidetone mic_volume",
            S::InzoneH9Ii => "battery chat_mix volume sidetone mic_state anc idle voice bt_on",
            S::InzoneBuds => "battery chat_mix volume sidetone mic_mute anc idle voice",
            S::Pulse3D => "battery",
        },
        Audeze { first: true } => "battery mic_state chatmix sidetone eq_preset mic_noise limiter voice idle",
        Audeze { .. } => "battery mic_state chatmix sidetone eq_preset mic_noise voice idle",
        Barracuda { first: true } => "battery",
        Barracuda { .. } => "battery eq idle bt_block",
        BlackSharkX { all: true } => "battery eq eq_preset sidetone mic_noise idle",
        BlackSharkX { .. } => "battery",
        BlackShark(v) => match v.family {
            Family::V2 if v.dongle => "battery mic_state sidetone idle eq bt_block dongle_light",
            Family::V2 => "battery mic_state sidetone idle eq bt_block",
            Family::V3 => "battery mic_state sidetone idle",
            Family::Chroma => "battery sidetone eq_preset effect",
            Family::V3Pro => "battery mic_state sidetone idle anc eq",
        },
        Jbl(Q360) => "battery",
        Jbl(Q610) => "battery mic_state chatmix sidetone idle light",
        Jbl(Q650) => "battery mic_mute sidetone",
        Jbl(Q810) => "battery mic_state chatmix anc sidetone idle light",
        Jbl(Q950) => "battery mic_state anc spatial chat_mix",
        Logitech(v) => match v {
            L::ProX2 => "battery sidetone idle eq",
            L::ProX3 => "battery sidetone idle eq voice noise",
            L::G522 => "battery sidetone idle eq voice effect saver mic_gain",
            L::G325 => "battery sidetone idle eq voice noise volume_limit",
            L::A20x { .. } => "battery",
            L::A50X => "battery",
            L::A50Gen5 => "battery chatmix volume sidetone noise eq light",
            L::A50Gen4 => "battery chatmix sidetone mic_volume stream eq prompts idle",
            L::MixAmp => "sidetone mic_volume stream eq",
            L::G535 => "battery sidetone idle",
            L::G930 => "battery sidetone",
            L::Zone => "sidetone voice rotate_mute",
        },
        Asus(v) => match v {
            Rog::DeltaII | Rog::Pelta => "battery idle low_battery sidetone mic_noise eq voice effect",
            Rog::SpeedNova => "battery anc eq voice effect dirac",
            Rog::Clavis | Rog::DeltaS => "mic_noise effect",
            Rog::CetraRgb => "effect",
        },
        Mchose(v) => match v {
            H::Plain { lights: true } => "battery eq_preset effect",
            H::Plain { .. } => "battery eq_preset",
            H::Turbo => "battery eq_preset idle prompts",
            H::Framed => "battery eq idle prompts",
            H::Dock => "effect",
        },
        Razer(R::V4 { wireless: true, .. }) => "light battery",
        Scape { .. } => "battery mic_state eq_preset eq mic_noise light sidetone",
        Shokz => "battery eq_preset prompts mic_reminder light bt_focus idle",
        Shure => "mic_mute sidetone volume effect",
        Razer(R::V2Pro) => "battery sidetone idle",
        Razer(_) => "light",
        Turtle(T::Stealth600 { .. }) => "battery sidetone prompts eq_preset",
        Turtle(T::Stealth700) => "battery",
        Turtle(T::StealthPro2) => "battery eq_preset eq hearing hearing_mode hearing_level anc anc_level sidetone prompts mic_gate mic_gate_level mic_ai mic_preset mic_eq buttons_wheel buttons_mode idle wake_motion",
        Other(v) => match v {
            O::Epos { .. } => "battery sidetone mic_noise",
            O::Jabra { .. } => "battery sidetone limiter voice idle lights",
            O::Poly { .. } => "battery sidetone limiter voice lights",
            O::Lenovo => "battery sidetone eq_preset limiter voice mic_rotate idle",
            O::Fifine => "battery idle effect",
            O::FifineMic(Mic::Am8Pro | Mic::Am68) => "mic_mute volume lights",
            O::FifineMic(_) => "mic_mute lights",
            O::Atk => "battery sidetone eq_preset idle",
            O::RoccatEloAir => "lights idle",
            O::RoccatEloUsb => "lights",
            O::Moondrop => "battery voice lights",
            O::RogDelta | O::Alienware => "battery",
            O::CreativeG6 | O::EdifierHalo => "effect",
        },
    };
    vec![ids]
}

struct Entry {
    kind: &'static str,
    name: String,
    /// Vendor and product; without the second, any product.
    ids: Vec<(u16, Option<u16>)>,
    what: BTreeSet<&'static str>,
    tested: bool,
}

/// Every model with its own code. The same name can appear several times.
fn entries() -> Vec<Entry> {
    let mut out = vec![];
    let mut add = |kind, vid, pid, name: String, what| out.push(Entry { kind, tested: TESTED.contains(&name.as_str()), name, ids: vec![(vid, pid)], what: words(what) });
    for m in mice::models::MODELS {
        if let mice::Proto::SinoWealth = m.proto {
            let known: Vec<_> = mice::sinowealth::KNOWN.iter().filter(|k| k.pid == m.pid).collect();
            assert!(!known.is_empty(), "{}", m.name);
            for k in known {
                let extra = [(k.profiles > 1, "profile"), (k.color != mice::sinowealth::Order::None, "light")];
                let what = ["rate", "debounce", "dpi_1", "buttons"].into_iter().chain(extra.into_iter().filter(|e| e.0).map(|e| e.1)).collect();
                add("Mouse", m.vid, Some(m.pid), k.name.into(), what);
            }
        } else {
            let kind = if let mice::Proto::Mat(_) = m.proto { mice::mats::kind(m.name) } else { "Mouse" };
            add(kind, m.vid, Some(m.pid), m.name.into(), mouse(m));
        }
    }
    for m in razer_mice::MODELS {
        add("Mouse", 0x1532, Some(m.pid), m.name.into(), razer_mouse::offers(m));
    }
    for (vid, pid, name, what) in keyboards::listed() {
        add("Keyboard", vid, Some(pid), name, what);
    }
    for m in razer_boards::MODELS {
        add("Keyboard", 0x1532, Some(m.pid), m.name.into(), razer_lights::offers(m));
    }
    for m in razer_keyboard::MODELS {
        add("Keyboard", 0x1532, Some(m.pid), m.name.into(), vec!["profile macros light keys keymap travel rapid pair"]);
    }
    for (pid, name, _) in madlions::BOARDS {
        add("Keyboard", 0x373b, Some(*pid), name.to_string(), vec!["travel rapid game light keymap macros"]);
    }
    add("Keyboard", 0x31e3, None, "Wooting, any with a current firmware".into(), vec!["profile travel rapid tachyon keymap pair light"]);
    for m in headsets::models::MODELS {
        let kind = [("Seiren", "Microphone"), ("Cast", "Microphone"), ("BlasterX", "Sound card"), ("PixelBar", "Speaker"), ("MixAmp", "Mixer"), ("Buds", "Earbuds"), ("MV7", "Microphone"), ("FIFINE A", "Microphone")].into_iter().find(|k| m.name.contains(k.0));
        add(kind.map_or("Headset", |k| k.1), m.vid, Some(m.pid), m.name.into(), headset(m));
    }
    for (vid, pid, name, what) in gamepads::listed() {
        add("Controller", vid, Some(pid), name.into(), what);
    }
    for (vid, pid, name, what) in decks::listed() {
        add(DECK, vid, Some(pid), name.into(), what);
    }
    for (pid, m) in logitech_old::listed() {
        let (kind, name, what) = m.says();
        add(kind, 0x046d, pid, name.into(), what);
    }
    // It names itself.
    add("Mouse", 0x046d, None, "Logitech PRO X SUPERLIGHT 2c".into(), vec!["dpi rate lod buttons macros profile battery"]);
    out
}

/// Name without the way it is connected, which is of no interest when all of them offer the same.
fn plain(name: &str) -> &str {
    [", wired", " (wired)", " (Wired)", " (Wireless)", " (Receiver)", " (receiver)", " (Bluetooth)", " (2.4 GHz)"].iter().find_map(|s| name.strip_suffix(s)).unwrap_or(name)
}

/// One row for each name and set of functions, in order.
fn rows() -> Vec<Entry> {
    let all = entries();
    // A receiver on its own can be for several mice.
    let without = |name| plain(name).strip_suffix(", receiver").filter(|n| all.iter().any(|e| plain(&e.name) == *n)).unwrap_or(plain(name));
    let mut same: BTreeMap<(&str, String), BTreeSet<_>> = BTreeMap::new();
    for e in &all {
        same.entry((e.kind, without(&e.name).to_string())).or_default().insert((e.what.clone(), e.tested));
    }
    let mut out: Vec<Entry> = vec![];
    for e in &all {
        let short = without(&e.name);
        let name = if same[&(e.kind, short.to_string())].len() == 1 { short } else { &e.name };
        match out.iter_mut().find(|o| (o.kind, &o.name[..], &o.what, o.tested) == (e.kind, name, &e.what, e.tested)) {
            Some(o) if !o.ids.contains(&e.ids[0]) => o.ids.extend(&e.ids),
            Some(_) => {}
            None => out.push(Entry { name: name.into(), ids: e.ids.clone(), what: e.what.clone(), ..*e }),
        }
    }
    out.sort_by_key(|e| (["Mouse", "Keyboard"].iter().position(|k| *k == e.kind).unwrap_or(2), e.name.to_lowercase()));
    out
}

const DECK: &str = "Stream controller";

fn brand(name: &str) -> &str {
    const LONG: [&str; 23] = [
        "Anne Pro", "Ant Esports", "Ardor Gaming", "Attack Shark", "BIGBIG WON", "Cooler Master", "Dark Project", "Das Keyboard", "Deadly Inputor", "Endgame Gear", "Evie Studio", "FL ESPORTS", "Fire Phoenix", "Force One", "Fractal Design", "Hawk Gaming", "KiiBoom", "Luminkey", "Mad Catz", "Mad Dog", "Mars Gaming", "Red Square", "Turtle Beach",
    ];
    if let Some(b) = LONG.iter().find(|b| name.starts_with(**b)) {
        return b;
    }
    match name.split([' ', ',']).next().unwrap_or_default() {
        "ASTRO" => "Logitech",
        "Plantronics" => "Poly",
        "Cherry" => "CHERRY",
        "Holtek" | "N5312A" | "Keyboard" | "AGK75" | "AGK87" | "E7" | "Mi60" | "H60" | "SK61HE" | "SUPER68" | "SUPER75" => "Other",
        b => b,
    }
}

type Brands = BTreeMap<(bool, String), Vec<Entry>>;

/// By name, with the nameless ones at the end.
fn brands() -> Brands {
    let mut out = Brands::new();
    for e in rows() {
        let b = brand(&e.name).to_string();
        out.entry((b == "Other", b.to_lowercase())).or_default().push(e);
    }
    out
}

/// Mice, keyboards, headsets and audio, controllers, stream controllers, and mats and docks.
fn counts(all: &[Entry]) -> [usize; 6] {
    let of = |f: fn(&str) -> bool| all.iter().filter(|e| f(e.kind)).count();
    [of(|k| k == "Mouse"), of(|k| k == "Keyboard"), of(|k| !matches!(k, "Mouse" | "Keyboard" | "Controller" | DECK | "Mouse mat" | "Dock or stand")), of(|k| k == "Controller"), of(|k| k == DECK), of(|k| matches!(k, "Mouse mat" | "Dock or stand"))]
}

/// The keyboards with a published VIA definition that no table has, by name, with their ids.
fn published() -> BTreeMap<String, Vec<(u16, u16)>> {
    let listed: BTreeSet<_> = entries().into_iter().flat_map(|e| e.ids).collect();
    let mut out = BTreeMap::<String, Vec<_>>::new();
    for (id, definitions) in via_known::all().iter().filter(|(id, _)| !listed.contains(&(id.0, Some(id.1)))) {
        out.entry(definitions.last().unwrap()["name"].as_str().unwrap().into()).or_default().push(*id);
    }
    out
}

fn list() -> String {
    let brands = brands();
    let published = published();
    let rows: usize = brands.values().map(Vec::len).sum();
    let number = |n: usize| if n == 0 { String::new() } else { n.to_string() };
    let mut out = format!("{}\n{rows} models of {} brands, and {} keyboards with VIA in [a list of their own](#keyboards-with-a-built-in-definition). A row can cover several versions of the same device.\n\n| Brand | Mice | Keyboards | Headsets and audio | Controllers | Stream controllers | Mats and docks |\n|---|---|---|---|---|---|---|\n", INTRO.trim_start(), brands.len() - 1, published.len());
    for all in brands.values() {
        let b = brand(&all[0].name);
        let anchor: String = b.to_lowercase().replace(' ', "-").chars().filter(|c| c.is_alphanumeric() || *c == '-').collect();
        let [m, k, h, c, d, a] = counts(all).map(number);
        out += &format!("| [{b}](#{anchor}) | {m} | {k} | {h} | {c} | {d} | {a} |\n");
    }
    out += OPEN;
    let ids: usize = published.values().map(Vec::len).sum();
    out += &format!("\n### Keyboards with a built-in definition\n\n{} keyboards, with {ids} USB ids, whose definition is published by the [VIA project](https://github.com/the-via/keyboards). None has been tested.\n\n| Keyboard | USB ids |\n|---|---|\n", published.len());
    let mut names: Vec<_> = published.iter().collect();
    names.sort_by_key(|(name, _)| name.to_lowercase());
    for (name, ids) in names {
        out += &format!("| {name} | {} |\n", ids.iter().map(|(v, p)| format!("`{v:04x}:{p:04x}`")).collect::<Vec<_>>().join(" "));
    }
    for all in brands.values() {
        out += &format!("\n## {}\n\n| Model | Type | What you can change | USB ids | Tested |\n|---|---|---|---|---|\n", brand(&all[0].name));
        for e in all {
            let (read, change): (Vec<_>, Vec<_>) = e.what.iter().copied().partition(|w| READ_ONLY.contains(w));
            let what = if change.is_empty() { format!("{}, read only", read.join(", ")) } else { [change, read].concat().join(", ") };
            let ids: Vec<_> = e.ids.iter().map(|(v, p)| p.map_or(format!("`{v:04x}`"), |p| format!("`{v:04x}:{p:04x}`"))).collect();
            out += &format!("| {} | {} | {what} | {} | {} |\n", e.name, e.kind, ids.join(" "), if e.tested { "Yes" } else { "No" });
        }
    }
    out
}

const INTRO: &str = "
<!-- Made from the device tables by src/catalog.rs. Do not edit: CONTRIBUTING.md says how to update it. -->
# Supported devices

Press Ctrl+F and type your model. If you know its USB id, search for that: it is what the program goes by.

- **Tested** means that we have used it on the real device. Everything else comes from the work of other free projects ([which ones](../THIRD_PARTY.md)) and waits for someone who owns it. The program marks those as untested and asks before the first change. [Tell us how yours works](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml).
- **What you can change** is what the program can do for that model. Your device may offer less if its firmware is older or if it is asleep or connected another way. The key functions of the first SteelSeries Apex Pro need firmware 4.16.8.
- The battery level, the chat mix level and the microphone state are shown, not changed. \"Read only\" means that there is nothing else.
- \"Opposite keys\" is what some brands call Snap Tap, Rapid Tap or SOCD. \"Sensor\" is lift-off distance, Motion Sync, angle snapping and the like.
- If yours is missing, look first at [Logitech HID++](#logitech-hid) and [QMK, VIA and Vial](#qmk-via-and-vial), which work without a list. If it is not there either, [ask for it](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml).
";

const OPEN: &str = "
## Logitech HID++

Current Logitech devices say which functions they have, so models that are not in this list also work, by cable or through their receiver. What you can change depends on what yours declares: DPI, polling rate, lift-off distance, buttons and the force or travel they need, macros and onboard profiles, scroll wheel, lighting, per-key lighting, backlight, equalizer, sidetone, special functions, keys turned off, vibration, sleep and battery level.

## QMK, VIA and Vial

Keyboards of any brand with Vial, or with VIA protocol 7 or later, should work, though this has not been tested on real hardware: key assignments, layers, macros, lighting and the menus of its VIA definition. The ones in the list below come with their definition; for any other, load the VIA file of your keyboard. Vial adds tap dance, combos, key overrides and its own settings. Keychron keyboards also offer polling rate, debounce and per-key lighting and, on the magnetic ones, actuation, Rapid Trigger and opposite keys. On Linux, those that are not in the list may need [a udev rule of their own](packaging.md#keyboards-with-via-or-vial).
";

/// Vendor ids of chip makers, used by many brands, and of companies that make much more than peripherals.
const SHARED: [u16; 74] = [
    0x0100, 0x0200, 0x0300, 0x0400, 0x0500, 0x0600, 0x0a00, 0x0b00, 0x0c00, 0x0fd9, 0x1200, 0x1500, 0x5548, 0x6602, 0x6603, // Elgato and the makers of decks
    0x03f0, 0x0416, 0x045e, 0x048d, 0x04d8, 0x04d9, 0x04f2, 0x054c, 0x05ac, 0x060b, 0x093a, 0x0a12, 0x0c45, 0x0db0, 0x1189, 0x11c0, 0x125f, 0x12cf, 0x1462, 0x17ef, 0x1915, 0x195d, 0x19f5, 0x1a2c, 0x1ca3, 0x1ea7, 0x1fc9, 0x22d4, 0x248a, 0x249a,
    0x258a, 0x25a7, 0x2dc8, 0x2ea8, 0x30fa, 0x3151, 0x320f, 0x32c2, 0x3511, 0x3554, 0x36b7, 0x36bc, 0x372e, 0x3938, 0x413c, 0x413d, 0x4a4c, 0x4e53, 0x514c, 0xa8a4, 0xa8a5, // Those of ROYUAN
    0x0461, 0x14a5, 0x3121, 0x331a, 0x38a9, 0x39a8, 0x39ab, 0x54ab,
];

fn rules() -> String {
    let mut vendors: BTreeMap<u16, BTreeSet<Option<u16>>> = BTreeMap::new();
    for (vid, pid) in entries().into_iter().flat_map(|e| e.ids) {
        vendors.entry(vid).or_default().insert(pid);
    }
    // Who made a keyboard with VIA often chose its vendor id, so only the known products.
    let whole: BTreeSet<u16> = vendors.keys().copied().filter(|v| !SHARED.contains(v)).collect();
    for (vid, pid) in published().into_values().flatten().filter(|id| !whole.contains(&id.0)) {
        vendors.entry(vid).or_default().insert(Some(pid));
    }
    let mut out = String::from(
        "# Gives the logged-in user access to supported devices, without administrator rights.\n\
         # sudo cp 60-allperipheral.rules /etc/udev/rules.d/ && sudo udevadm control --reload && sudo udevadm trigger\n\
         # Made from the device tables by src/catalog.rs. Vendor ids shared by many brands are limited to the supported products.\n",
    );
    // Acer's keyboard, below.
    vendors.remove(&0x0cf2);
    for (vid, pids) in vendors {
        // The HID device itself: idVendor would also match a hub of that brand with somebody else's keyboard in it.
        let ids: Vec<_> = if !whole.contains(&vid) { pids.into_iter().flatten().map(|p| format!("0003:{vid:04X}:{p:04X}.*")).collect() } else { vec![format!("0003:{vid:04X}:*")] };
        out += &format!("KERNEL==\"hidraw*\", KERNELS==\"{}\", TAG+=\"uaccess\"\n", ids.join("|"));
    }
    out += "# Game controllers, over the cable or Bluetooth.\n";
    for vid in [0x054c, 0x057e] {
        let ids: Vec<_> = (0..=u16::MAX).filter(|p| crate::controllers::pads::proto(vid, *p).is_some()).flat_map(|p| ["0003", "0005"].map(|bus| format!("{bus}:{vid:04X}:{p:04X}.*"))).collect();
        out += &format!("KERNEL==\"hidraw*\", KERNELS==\"{}\", TAG+=\"uaccess\"\n", ids.join("|"));
    }
    out + "# Acer Nitro laptops: the keyboard is on I2C, with no idVendor.\n\
           KERNEL==\"hidraw*\", KERNELS==\"0018:0CF2:5130.*\", TAG+=\"uaccess\"\n\
           # A QMK or VIA keyboard has whatever vendor id its author chose: docs/packaging.md says how to add yours, if it is not here, in a file of its own.\n"
}

/// With `UPDATE` in the environment, writes them.
#[test]
fn files_made_from_the_tables() {
    for (file, text) in [("docs/devices.md", list()), ("linux/60-allperipheral.rules", rules())] {
        assert!(!text.contains(['\u{2013}', '\u{2014}']), "{file}");
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
        if std::env::var_os("UPDATE").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let now = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(now == text, "{file} is out of date. CONTRIBUTING.md, \"Add a model\", says how to update it");
    }
}

/// The id of each setting and the kind of value it has.
type Ids = BTreeSet<String>;

/// The kind of a setting that is known from the catalog and not from the driver.
const OFFERED: &str = "offered";

/// Enough for the list not to grow with more.
const ROUNDS: u64 = 1000;

/// What was offered by mistake and is not any more, on purpose. Nothing else may leave the list.
const RETIRED: [(&str, &[&str]); 2] = [
    // They had the commands of the wireless Arctis 7, as in HeadsetControl, on a page (0xff43) that they do not seem to have. SteelSeries' own
    // specification, as read by Arctis Sound Manager and Linux Arctis Manager, says that the Arctis Pro is an Arctis 5, and in HeadsetControl's
    // issue 265 the sidetone of a real one does not change. Both are wired and do not sleep. `sidetone` is still there, with four levels.
    ("1038-1252", &["idle:range", "lights:choice-bool", "mic_volume:range", "sidetone:range"]),
    // The GameDAC has a specification of its own. The microphone volume is in it, but not its unit nor its limits.
    ("1038-1280", &["idle:range", "lights:choice-bool", "mic_volume:range", "sidetone:range"]),
];

fn ids(settings: &[Setting]) -> Ids {
    let one = |s: &Setting| match &s.kind {
        Kind::Info => vec![],
        Kind::Choice { options } => options.iter().map(|o| format!("{}:choice-{}", s.id, if o.value.is_string() { "string" } else if o.value.is_boolean() { "bool" } else { "number" })).collect(),
        k => vec![format!("{}:{}", s.id, json!(k)["type"].as_str().unwrap())],
    };
    settings.iter().flat_map(one).collect()
}

/// The same for a model whatever is before it in its table. Those that share the id differ in the name.
fn seed(d: &dyn Driver) -> u64 {
    (d.id() + &d.name()).bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// What a model offers in one round.
fn offered(id: &str, seed: u64, model: usize, open: Open, round: u64) -> Ids {
    let seed = seed.wrapping_add(round / 3);
    let mut port = [Hostile::new, Hostile::steady, Hostile::fair][round as usize % 3](seed);
    port.board = id.strip_prefix("royuan-").and_then(|b| b.parse().ok()).unwrap_or(0);
    ids(&open(model, port).read().unwrap_or_default())
}

/// Every text of a setting that a person reads.
fn texts(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Array(all) => all.iter().for_each(|v| texts(v, out)),
        Value::Object(all) => {
            for (k, v) in all {
                match (k.as_str(), v) {
                    ("label" | "group" | "help" | "unit", Value::String(s)) => _ = out.insert(s.clone()),
                    ("layers", Value::Array(l)) => out.extend(l.iter().filter_map(|l| l.as_str().map(String::from))),
                    ("value", Value::String(s)) if all.get("type").is_some_and(|t| t == "info") => _ = out.insert(s.clone()),
                    ("options" | "keys" | "actions", _) => texts(v, out),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// Whether the interface has a translation for it, looking for it like `t` in `ui/app.js`. What is not a word needs none.
fn translated(dict: &BTreeMap<String, String>, text: &str) -> bool {
    let code = text.len() <= 3 && text.contains(|c: char| c.is_ascii_digit());
    if code || dict.contains_key(text) || ENGLISH.contains(&text) || !text.contains(|c: char| c.is_alphabetic()) || text.chars().count() == 1 {
        return true;
    }
    dict.keys().filter(|k| k.contains("{}")).any(|k| {
        let (first, parts) = k.split_once("{}").unwrap();
        let Some(mut rest) = text.strip_prefix(first) else { return false };
        let parts: Vec<_> = parts.split("{}").collect();
        parts.iter().enumerate().all(|(i, part)| {
            let at = if i + 1 == parts.len() { rest.strip_suffix(part).map(str::len) } else { rest.find(part) };
            let Some(at) = at.filter(|at| *at > 0) else { return false };
            let (value, after) = rest.split_at(at);
            rest = &after[part.len()..];
            value.chars().all(|c| c.is_ascii_hexdigit()) || value.contains(|c: char| c.is_ascii_digit()) || value == "{}" || translated(dict, value)
        })
    })
}

/// What a driver writes between quotes that looks like a text for people: a capital letter first, or several words.
fn written(code: &str, brands: &BTreeSet<String>, out: &mut BTreeSet<String>) {
    const SKIP: [&str; 10] = ["expect(", "#[", "include_str!", "println!", "panic!", "assert", "starts_with", "strip_prefix", "contains(", "concat!"];
    // How far in is what is only for tests.
    let mut test = None;
    for line in code.lines() {
        let far = line.len() - line.trim_start().len();
        if line.trim() == "#[cfg(test)]" {
            test = Some(far);
        }
        if let Some(from) = test {
            if far == from && line.ends_with(['}', ';', ',']) {
                test = None;
            }
            continue;
        }
        if line.trim_start().starts_with("//") || SKIP.iter().any(|s| line.contains(s)) {
            continue;
        }
        let line = line.replace("\\\\", "\u{1}").replace("\\\"", "\u{2}").replace("'\"'", "");
        for text in line.split(" // ").next().unwrap().split('"').skip(1).step_by(2) {
            let mut plain = String::new();
            for (i, piece) in text.replace('\u{1}', "\\").replace('\u{2}', "\"").split('{').enumerate() {
                plain += &if i == 0 { piece.to_string() } else { piece.split_once('}').map_or(format!("{{{piece}"), |(_, after)| format!("{{}}{after}")) };
            }
            let words: Vec<_> = plain.split(' ').collect();
            let two: Vec<_> = plain.chars().take(2).collect();
            let title = matches!(two[..], [a, b] if a.is_ascii_uppercase() && b.is_ascii_lowercase()) && !plain[1..].split([' ', '-']).next().unwrap().contains(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || "_|:{".contains(c));
            let phrase = words.len() > 1 && words.iter().all(|w| !w.is_empty()) && plain.starts_with(|c: char| c.is_ascii_lowercase()) && !words.iter().all(|w| !word(w).is_empty());
            if (title || phrase) && !plain.contains('|') && !brands.iter().any(|b| plain.to_lowercase().starts_with(b)) {
                out.insert(plain);
            }
        }
    }
}

/// Texts that stay in English: names of effects of QMK, of games and of keys, and parts of names of models.
#[rustfmt::skip]
const ENGLISH: &[&str] = &[
    "Alphas Mods", "AltGr", "Apex Legends", "Azoth", "Baldur's Gate 3", "Band Pinwheel Sat", "Band Pinwheel Val", "Band Sat", "Band Spiral Sat", "Band Spiral Val", "Band Val", "CoD MWII", "CoD Warzone 2",
    "Cycle All", "Cycle Left Right", "Cycle Out In", "Cycle Out In Dual", "Cycle Pinwheel", "Cycle Spiral", "Cycle Up Down", "DPI", "Destiny 2", "Diablo IV", "Digital Rain", "Dual Beacon", "Fortnite",
    "GTA V", "Gaming Keyboard Pro", "Gradient Left Right", "Gradient Up Down", "Grave Escape", "Hue Breathing", "Hue Pendulum", "Hue Wave", "Jellybean Raindrops", "Legion, ISO {}", "Minecraft",
    "Multisplash", "Overwatch 2", "PUBG", "Pixel Fractal", "Pixel Rain", "Rainbow Beacon", "Rainbow Moving Chevron", "Rainbow Pinwheels", "Rainbow Six Siege", "Rocket League", "Solid Color",
    "Solid Multisplash", "Solid Reactive", "Solid Reactive Cross", "Solid Reactive Multicross", "Solid Reactive Multinexus", "Solid Reactive Multiwide", "Solid Reactive Nexus", "Solid Reactive Simple",
    "Solid Reactive Wide", "Solid Splash", "Splash", "Typing Heatmap", "\\ (US)",
];

/// `translations_are_complete` sees to it that every language has what Spanish has.
#[test]
fn translations_of_what_the_drivers_say() {
    let dict: BTreeMap<String, String> = serde_json::from_str(include_str!("../ui/lang/es.json")).unwrap();
    let mut all = BTreeSet::new();
    let brands: BTreeSet<_> = brands().into_keys().filter(|b| !b.0).map(|b| b.1).chain(["holtek".into(), "plantronics".into()]).collect();
    let logitech: Open = |i, p| Box::new(crate::logitech::fake(i == 1, p));
    for (table, (count, open)) in (0u64..).zip(tables().into_iter().chain([(2, logitech)])) {
        for i in 0..count {
            for n in 0..10 {
                let port = Hostile::steady((table << 40 | (i as u64) << 20) + n);
                texts(&json!(open(i, port).read().unwrap_or_default()), &mut all);
            }
        }
    }
    // Noise as the name of something.
    all.retain(|t| !t.contains(char::is_control));
    let models: BTreeSet<_> = include_str!("mice/compx.tsv").lines().filter_map(|l| l.split('\t').nth(2)).collect();
    all.retain(|t| !models.contains(t.as_str()));
    // The noise does not get to read every model, and errors are not in what is read.
    let mut left = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    const DRIVERS: [&str; 18] = ["buttons", "decks", "device", "gamepads", "headsets", "hidpp", "keyboards", "keychron", "keymap", "keys", "lamps", "logitech", "macros", "madlions", "mice", "razer", "usages", "via"];
    while let Some(dir) = left.pop() {
        let top = dir.ends_with("src");
        for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            let name = path.file_stem().unwrap().to_str().unwrap();
            if top && !DRIVERS.iter().any(|d| name.starts_with(d)) {
                continue;
            }
            if path.is_dir() {
                left.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                written(&std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n"), &brands, &mut all);
            }
        }
    }
    assert!(all.len() > 1500, "{}", all.len());
    let missing: Vec<_> = all.iter().filter(|t| !translated(&dict, t)).collect();
    assert!(missing.is_empty(), "{} of {} without a translation: {missing:#?}", missing.len(), all.len());
}

/// The settings file goes by these: one that disappears or changes its kind leaves without them whoever had saved it.
/// With `UPDATE` in the environment the new ones are added. None leaves the file: the ones no longer offered go in `RETIRED`.
/// Each line ends with the rounds in which its settings are seen, so as not to look for them in all.
#[test]
fn ids_of_the_files_made_from_the_tables() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/store/saved/ids.txt");
    let mut known = BTreeMap::<String, Ids>::new();
    let mut seen = BTreeMap::<String, BTreeSet<u64>>::new();
    for l in std::fs::read_to_string(&path).unwrap_or_default().lines() {
        let mut all = l.split(' ').map(String::from);
        let id = all.next().unwrap();
        let (rounds, all): (Vec<_>, Vec<_>) = all.partition(|s| s.starts_with('@'));
        seen.insert(id.clone(), rounds.iter().flat_map(|r| r[1..].split(',')).map(|n| n.parse().unwrap()).collect());
        known.insert(id, all.into_iter().collect());
    }
    let mut retired = BTreeSet::new();
    for (id, s) in RETIRED.iter().flat_map(|(id, all)| all.iter().map(move |s| (*id, *s))) {
        assert!(known.get_mut(id).is_some_and(|k| k.remove(s)), "{id} never had {s}");
        retired.insert((id.to_string(), s.to_string()));
    }
    let update = std::env::var_os("UPDATE").is_some();
    // Some only know their id once they are really opened.
    let named = |d: &dyn Driver| Some(d.id()).filter(|id| !id.is_empty()).unwrap_or_else(|| "-".into());
    let logitech: Open = |i, p| Box::new(crate::logitech::fake(i == 1, p));
    let boards = keyboards::listed();
    let mut offers = BTreeMap::<String, Ids>::new();
    let mut models: BTreeMap<String, Vec<(u64, usize, Open)>> = BTreeMap::new();
    for (table, (count, open)) in tables().into_iter().chain([(2, logitech)]).enumerate() {
        for i in 0..count {
            let d = open(i, Hostile::new(1));
            let id = named(&*d);
            let all = listed(&boards, table, i).filter(|_| id != "-").unwrap_or_default();
            offers.entry(id.clone()).or_default().extend(all.iter().flat_map(|w| w.split(' ')).filter(|w| !READ_ONLY.contains(&word(w))).map(|w| format!("{w}:{OFFERED}")));
            models.entry(id).or_default().push((seed(&*d), i, open));
        }
    }
    let mut remembered = crate::logitech::tests::remembered();
    let now = Mutex::new(BTreeMap::from([(remembered.id(), ids(&remembered.read().unwrap()))]));
    let (models, next, rounds) = (models.into_iter().collect::<Vec<_>>(), AtomicUsize::new(0), Mutex::new(BTreeMap::new()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()) {
            s.spawn(|| {
                while let Some((id, list)) = models.get(next.fetch_add(1, Ordering::Relaxed)) {
                    // Several models can have the same id, and then each one offers a part.
                    let round = |n| list.iter().flat_map(|(seed, i, open)| offered(id, *seed, *i, *open, n)).collect::<Ids>();
                    let want: Ids = known.get(id).into_iter().flatten().filter(|s| !s.ends_with(OFFERED)).cloned().collect();
                    let (mut found, mut good) = (now.lock().unwrap().get(id).cloned().unwrap_or_default(), vec![]);
                    for n in seen.get(id).into_iter().flatten().copied().filter(|_| !update).chain(0..ROUNDS) {
                        // After the ones that are known, the others are for when the driver has changed the way it reads.
                        if !update && want.is_subset(&found) {
                            break;
                        }
                        let all = round(n);
                        if !all.is_subset(&found) {
                            good.push(n.to_string());
                            found.extend(all);
                        }
                    }
                    now.lock().unwrap().entry(id.clone()).or_default().extend(found);
                    rounds.lock().unwrap().insert(id, good);
                }
            });
        }
    });
    let (mut now, rounds) = (now.into_inner().unwrap(), rounds.into_inner().unwrap());
    // The noise does not get to read every model. Of the others, at least what the catalog says.
    let name = |s: &str| s.split(':').next().unwrap_or_default().to_string();
    for (id, all) in offers {
        let n = now.entry(id).or_default();
        let seen: BTreeSet<_> = n.iter().map(|s| name(s)).collect();
        n.extend(all.into_iter().filter(|s| !seen.contains(&name(s))));
    }
    let kept = |n: &Ids, s: &String| n.contains(s) || s.ends_with(OFFERED) && n.iter().any(|n| name(n) == name(s));
    let missing: Vec<_> = known.iter().flat_map(|(id, all)| match now.get(id) {
        Some(n) => all.iter().filter(|s| !kept(n, s)).map(|s| format!("{id} {s}")).collect(),
        None => vec![id.clone()],
    }).collect();
    assert!(missing.is_empty(), "no longer there, or of another kind: {missing:?}");
    for (id, s) in retired {
        assert!(now.entry(id.clone()).or_default().insert(s.clone()), "{id} offers {s} again");
        known.entry(id).or_default().insert(s);
    }
    if update {
        let line = |(id, all): (&String, &Ids)| {
            let at = rounds.get(id).filter(|r| !r.is_empty()).map(|r| format!("@{}", r.join(",")));
            [id].into_iter().chain(all).chain(&at).map(String::as_str).collect::<Vec<_>>().join(" ") + "\n"
        };
        std::fs::write(&path, now.iter().map(line).collect::<String>()).unwrap();
    } else {
        let new: Vec<_> = now.iter().filter(|(id, all)| known.get(*id).is_none_or(|k| !all.iter().all(|s| kept(k, s)))).map(|n| n.0).collect();
        assert!(new.is_empty(), "there are new settings. CONTRIBUTING.md, \"Add a model\", says how to add them to the list: {new:?}");
    }
}
