// SPDX-FileCopyrightText: 2022 Bitfocus AS
// SPDX-FileCopyrightText: 2026 Andrey Viktorov
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' licenses: THIRD_PARTY.md.
//! Screen keys made by Mirabox and sold by many brands. Commands per companion-surface-mirabox-stream-dock (MIT); models, images and
//! numbers of the keys per opendeck-akp153 and opendeck-akp03 (GPL-3.0). mirajazz says the same.

use super::{face::{Format::Jpeg, Turn}, *};
use Model::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Model {
    /// Fifteen keys. The three small screens beside them are not used: no source says that they can be pressed.
    Fifteen,
    FifteenV3,
    /// Six keys, three buttons and three dials.
    Six,
    SixV3,
}

pub const PAGE: u16 = 0xffa0;

/// Those that the sources describe in different ways (6603:1005) or only by halves (N1, N4, M18, XL) are not here.
#[rustfmt::skip]
pub const MODELS: [(u16, u16, &str, &Model); 33] = [
    (0x5548, 0x6670, "Mirabox HSV293S", &Fifteen),
    (0x5548, 0x6674, "Ajazz AKP153", &Fifteen),
    (0x0300, 0x1010, "Ajazz AKP153E", &Fifteen),
    (0x0300, 0x1020, "Ajazz AKP153R", &Fifteen),
    (0x0b00, 0x1000, "Mars Gaming MSD-ONE", &Fifteen),
    (0x0c00, 0x1000, "Mad Dog GK150K", &Fifteen),
    (0x0a00, 0x1001, "Risemode Vision 01", &Fifteen),
    (0x0500, 0x1001, "TMICE Stream Controller", &Fifteen),
    (0x0600, 0x1000, "Womier D15", &Fifteen),
    (0x0400, 0x1000, "Monstargear MonstarDeck TS115", &Fifteen),
    (0x6603, 0x1014, "Mirabox HSV293SV3", &FifteenV3),
    (0x0300, 0x3010, "Ajazz AKP153E (rev. 2)", &FifteenV3),
    (0x0300, 0x3011, "Ajazz AKP153R (rev. 2)", &FifteenV3),
    (0x1500, 0x3003, "Soomfon Stream Controller", &FifteenV3),
    (0x1500, 0x3004, "Exibel XF-A3503A", &FifteenV3),
    (0x1500, 0x3005, "Streonor Stream Controller S15", &FifteenV3),
    (0x0b00, 0x1005, "Mars Gaming MSD-ONE", &FifteenV3),
    (0x0100, 0x1008, "Anko Shortcut Dock (Kmart)", &FifteenV3),
    (0x1200, 0x2014, "Mad Dog GK150K (v3)", &FifteenV3),
    (0x1200, 0x2026, "Mad Dog GK150KN Neo", &FifteenV3),
    (0x0300, 0x1001, "Ajazz AKP03", &Six),
    (0x0300, 0x1002, "Ajazz AKP03E", &Six),
    (0x0300, 0x1003, "Ajazz AKP03R", &Six),
    (0x6602, 0x1000, "Mirabox N3", &Six),
    (0x6602, 0x1002, "Mirabox N3", &Six),
    (0x0b00, 0x1001, "Mars Gaming MSD-TWO", &Six),
    (0x6603, 0x1002, "Mirabox N3", &SixV3),
    (0x6603, 0x1003, "Mirabox N3", &SixV3),
    (0x0300, 0x3002, "Ajazz AKP03E (rev. 2)", &SixV3),
    (0x0300, 0x3003, "Ajazz AKP03R (rev. 2)", &SixV3),
    (0x1500, 0x3001, "Soomfon Stream Controller SE", &SixV3),
    (0x5548, 0x1001, "TreasLin N3", &SixV3),
    (0x0200, 0x2000, "Redragon Skyrider SS-551", &SixV3),
];

/// Number in the device of the fifteen keys, by rows.
const PLACES: [u8; 15] = [0x0d, 0x0a, 7, 4, 1, 0x0e, 0x0b, 8, 5, 2, 0x0f, 0x0c, 9, 6, 3];
/// What the rest of the N3 sends: its buttons and, for each dial, to the left, pressed and to the right.
const OTHERS: [u8; 12] = [0x25, 0x30, 0x31, 0x90, 0x33, 0x91, 0x50, 0x35, 0x51, 0x60, 0x34, 0x61];

impl Model {
    fn fifteen(self) -> bool {
        matches!(self, Fifteen | FifteenV3)
    }

    /// It also says when a key is let go.
    fn releases(self) -> bool {
        matches!(self, FifteenV3 | SixV3)
    }

    fn screen(self) -> Screen {
        let (n, turn) = match self {
            Fifteen => (85, Turn::ThreeQuarters),
            FifteenV3 => (95, Turn::ThreeQuarters),
            Six => (60, Turn::None),
            SixV3 => (64, Turn::Quarter),
        };
        Screen { w: n, h: n, format: Jpeg, turn }
    }

    /// Size of a report without its number, which is always zero.
    fn room(self) -> usize {
        if self == Fifteen { 512 } else { 1024 }
    }

    fn write(self, port: &dyn Port, data: &[u8]) -> Result<()> {
        let mut b = [&[0][..], data].concat();
        b.resize(1 + self.room(), 0);
        port.write(&b)
    }

    fn order(self, port: &dyn Port, name: &[u8], data: &[u8]) -> Result<()> {
        self.write(port, &[b"CRT\0\0", name, data].concat())
    }

    fn place(self, id: u8) -> u8 {
        if self.fifteen() { PLACES[id as usize - 1] } else { id }
    }
}

impl Protocol for Model {
    fn parts(&self) -> Vec<Part> {
        let skin = Skin::Screen(self.screen());
        if self.fifteen() {
            return grid(3, 5, skin);
        }
        let mut out = grid(2, 3, skin);
        out.extend([(7, "Button 1"), (8, "Button 2"), (9, "Button 3")].map(|(id, label)| Part { key: Key::new(id, label, 2u8, f32::from(id - 7), 1.0), skin: Skin::None }));
        out.extend((0..3).flat_map(|i| dial(i, 10 + 3 * i, 3.0, f32::from(i), Skin::None)));
        out
    }

    /// Without it, the N3 goes back to its own screen after a while.
    fn beat(&self) -> Option<Duration> {
        (!self.fifteen()).then_some(Duration::from_secs(8))
    }

    fn keep(&self, port: &dyn Port) -> Result<()> {
        self.order(port, b"CONNECT", &[])
    }

    fn hello(&self, port: &dyn Port) -> Result<()> {
        self.order(port, b"DIS", &[])?;
        self.order(port, b"LIG", &[0; 4])
    }

    fn clear(&self, port: &dyn Port) -> Result<()> {
        self.order(port, b"CLE", &[0, 0, 0, 0xff])?;
        // The first ones clear at once.
        if *self == Fifteen { Ok(()) } else { self.done(port) }
    }

    fn bye(&self, port: &dyn Port) -> Result<()> {
        self.order(port, b"CLE", b"\0\0DC")?;
        self.order(port, b"HAN", &[])
    }

    fn level(&self, port: &dyn Port, percent: u8) -> Result<()> {
        self.order(port, b"LIG", &[0, 0, percent])
    }

    fn image(&self, port: &dyn Port, id: u8, data: &[u8]) -> Result<()> {
        let [high, low] = (data.len() as u16).to_be_bytes();
        self.order(port, b"BAT", &[0, 0, high, low, self.place(id)])?;
        data.chunks(self.room()).try_for_each(|part| self.write(port, part))
    }

    fn done(&self, port: &dyn Port) -> Result<()> {
        self.order(port, b"STP", &[])
    }

    fn heard(&self, r: &[u8], down: &mut BTreeSet<u8>) -> Vec<u8> {
        let (Some(code), Some(state)) = (r.get(9), r.get(10)) else { return vec![] };
        if !r.starts_with(b"ACK") {
            return vec![];
        }
        let id = match OTHERS.iter().position(|c| c == code).filter(|_| !self.fifteen()) {
            Some(i) => 7 + i as u8,
            None if self.fifteen() => match PLACES.iter().position(|c| c == code) {
                Some(i) => 1 + i as u8,
                None => return vec![],
            },
            None if (1..=6).contains(code) => *code,
            None => return vec![],
        };
        // Turning a dial is never held.
        let turns = !self.fifteen() && id >= 10 && id % 3 != 2;
        if turns || !self.releases() {
            return vec![id];
        }
        if *state == 0 {
            down.remove(&id);
            return vec![];
        }
        if down.insert(id) { vec![id] } else { vec![] }
    }
}
