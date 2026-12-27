// SPDX-FileCopyrightText: 2021 Julian Waller
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' licenses: THIRD_PARTY.md.
//! Elgato Stream Deck, as node-elgato-stream-deck (MIT) drives them. python-elgato-streamdeck and elgato-streamdeck say the same.

use super::{face::{Format::*, Turn}, *};
use Model::*;

pub const VID: u16 = 0x0fd9;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Model {
    Original,
    Mini,
    Fifteen,
    Xl,
    Neo,
    Pedal,
    Plus,
}

pub const MODELS: [(u16, &str, &Model); 16] = [
    (0x0060, "Elgato Stream Deck", &Original),
    (0x006d, "Elgato Stream Deck V2", &Fifteen),
    (0x0080, "Elgato Stream Deck MK.2", &Fifteen),
    (0x00a5, "Elgato Stream Deck MK.2 Scissor Keys", &Fifteen),
    (0x0063, "Elgato Stream Deck Mini", &Mini),
    (0x0090, "Elgato Stream Deck Mini", &Mini),
    (0x00b3, "Elgato Stream Deck Mini", &Mini),
    (0x006c, "Elgato Stream Deck XL", &Xl),
    (0x008f, "Elgato Stream Deck XL", &Xl),
    (0x009a, "Elgato Stream Deck Neo", &Neo),
    (0x0086, "Elgato Stream Deck Pedal", &Pedal),
    (0x0084, "Elgato Stream Deck +", &Plus),
    (0x00b8, "Elgato Stream Deck Module 6", &Mini),
    (0x00b9, "Elgato Stream Deck Module 15", &Fifteen),
    (0x00e4, "Elgato Stream Deck Module 15 Scissor Keys", &Fifteen),
    (0x00ba, "Elgato Stream Deck Module 32", &Xl),
];

/// Each dial of the + has three numbers from here on, and its part of the long screen.
const DIALS: u8 = 9;
const STRIP: Screen = Screen { w: 200, h: 100, format: Jpeg, turn: Turn::None };

impl Model {
    fn grid(self) -> (u8, u8) {
        match self {
            Original | Fifteen => (3, 5),
            Mini => (2, 3),
            Xl => (4, 8),
            Neo | Plus => (2, 4),
            Pedal => (1, 3),
        }
    }

    fn screen(self) -> Option<Screen> {
        let square = |n, format, turn| Some(Screen { w: n, h: n, format, turn });
        match self {
            Original => square(72, Bmp, Turn::Half),
            Mini => square(80, Bmp, Turn::Swapped),
            Fifteen => square(72, Jpeg, Turn::Half),
            Xl | Neo => square(96, Jpeg, Turn::Half),
            Plus => square(120, Jpeg, Turn::None),
            Pedal => None,
        }
    }

    /// Those from before the V2.
    fn old(self) -> bool {
        matches!(self, Original | Mini)
    }

    /// Number of a key in the device, from zero. The first one counts each row from the right.
    fn place(self, id: u8) -> u8 {
        let n = id - 1;
        if self == Original { n / 5 * 5 + 4 - n % 5 } else { n }
    }

    fn feature(self, port: &dyn Port, data: &[u8]) -> Result<()> {
        let mut b = data.to_vec();
        b.resize(if self.old() { 17 } else { 32 }, 0);
        port.feature(&b)
    }

    fn report(self) -> usize {
        if self == Original { 8191 } else { 1024 }
    }

    /// Sends it in pieces. `head` receives which one it is, whether it is the last one and its size.
    fn pieces(self, port: &dyn Port, data: &[u8], room: usize, head: impl Fn([u8; 2], u8, [u8; 2]) -> Vec<u8>) -> Result<()> {
        let count = data.len().div_ceil(room);
        for (i, part) in data.chunks(room).enumerate() {
            let mut b = head((i as u16).to_le_bytes(), (i + 1 == count).into(), (part.len() as u16).to_le_bytes());
            b.extend(part);
            b.resize(self.report(), 0);
            port.write(&b)?;
        }
        Ok(())
    }
}

/// Which ones of a row of states have just gone down. `None` if the report is too short.
fn pressed(states: Option<&[u8]>, first: u8, down: &mut BTreeSet<u8>) -> Vec<u8> {
    let mut new = vec![];
    for (id, state) in (first..).zip(states.unwrap_or_default()) {
        if *state == 0 {
            down.remove(&id);
        } else if down.insert(id) {
            new.push(id);
        }
    }
    new
}

impl Protocol for Model {
    fn parts(&self) -> Vec<Part> {
        if *self == Pedal {
            return [("Left pedal", 0.0, 1.5), ("Middle pedal", 1.5, 3.0), ("Right pedal", 4.5, 1.5)].into_iter().zip(1..).map(|((label, x, w), id)| Part { key: Key::new(id, label, 0u8, x, w), skin: Skin::None }).collect();
        }
        let (rows, cols) = self.grid();
        let mut out = grid(rows, cols, self.screen().map_or(Skin::None, Skin::Screen));
        match self {
            Neo => out.extend([(9, "Left touch key", 0.0), (10, "Right touch key", 3.0)].map(|(id, label, x)| Part { key: Key::new(id, label, 2u8, x, 1.0), skin: Skin::Light })),
            Plus => out.extend((0..4).flat_map(|i| dial(i, DIALS + 3 * i, 2.0, f32::from(i), Skin::Screen(STRIP)))),
            _ => {}
        }
        out
    }

    fn hello(&self, port: &dyn Port) -> Result<()> {
        if *self == Pedal {
            return Ok(());
        }
        // An image that another program left halfway would mix with the next one.
        let mut b = vec![0; self.report()];
        b[0] = 2;
        port.write(&b)
    }

    /// It shows its logo again.
    fn bye(&self, port: &dyn Port) -> Result<()> {
        match self {
            Pedal => Ok(()),
            _ if self.old() => self.feature(port, &[0x0b, 0x63]),
            _ => self.feature(port, &[3, 2]),
        }
    }

    fn level(&self, port: &dyn Port, percent: u8) -> Result<()> {
        if self.old() { self.feature(port, &[5, 0x55, 0xaa, 0xd1, 1, percent]) } else { self.feature(port, &[3, 8, percent]) }
    }

    fn image(&self, port: &dyn Port, id: u8, data: &[u8]) -> Result<()> {
        if *self == Plus && id >= DIALS {
            let [x, w, h] = [u16::from((id - DIALS) / 3) * 200, 200, 100].map(u16::to_le_bytes);
            return self.pieces(port, data, 1008, |n, last, len| vec![2, 0x0c, x[0], x[1], 0, 0, w[0], w[1], h[0], h[1], last, n[0], n[1], len[0], len[1], 0]);
        }
        let key = self.place(id);
        if self.old() {
            // The first one takes two halves, numbered from one.
            let (room, first) = if *self == Original { (data.len().div_ceil(2), 1) } else { (1008, 0) };
            return self.pieces(port, data, room, |n, last, _| {
                let mut b = vec![2, 1, n[0] + first, 0, last, key + 1];
                b.resize(16, 0);
                b
            });
        }
        self.pieces(port, data, 1016, |n, last, len| vec![2, 7, key, last, len[0], len[1], n[0], n[1]])
    }

    fn light(&self, port: &dyn Port, id: u8, [r, g, b]: [u8; 3]) -> Result<()> {
        self.feature(port, &[3, 6, self.place(id), r, g, b])
    }

    fn heard(&self, r: &[u8], down: &mut BTreeSet<u8>) -> Vec<u8> {
        let (rows, cols) = self.grid();
        let keys = (rows * cols) as usize;
        if r.first() != Some(&1) {
            return vec![];
        }
        if self.old() {
            let states: Option<Vec<u8>> = r.get(1..1 + keys).map(|s| (1..=keys as u8).map(|id| s[self.place(id) as usize]).collect());
            return pressed(states.as_deref(), 1, down);
        }
        match (r.get(1), r.get(4)) {
            // The touch keys of the Neo come after the rest.
            (Some(0), _) => pressed(r.get(4..4 + keys + if *self == Neo { 2 } else { 0 }), 1, down),
            // The buttons of the dials, one of every three.
            (Some(3), Some(0)) if *self == Plus => {
                let states: Option<Vec<u8>> = r.get(5..9).map(|s| s.iter().flat_map(|v| [0, *v, 0]).collect());
                pressed(states.as_deref(), DIALS, down)
            }
            (Some(3), Some(1)) if *self == Plus => (0..).zip(r.get(5..9).unwrap_or_default()).filter(|(_, n)| **n != 0).map(|(i, n)| DIALS + 3 * i + if *n < 128 { 2 } else { 0 }).collect(),
            _ => vec![],
        }
    }
}
