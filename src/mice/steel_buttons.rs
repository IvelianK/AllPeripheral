// SPDX-FileCopyrightText: 2016-2018 Thomas Hindoe Paaboel Andersen
// SPDX-FileCopyrightText: 2026 dsk1ra
// SPDX-FileCopyrightText: 2026 galdorork
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT AND WTFPL
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Buttons of SteelSeries mice. The table is written whole, and most mice do not let it be read.

use super::*;

pub const UNREAD: &str = "The mouse does not say what its buttons do: the ones not changed here get their factory function. At least one button must remain left click.";

#[derive(PartialEq)]
pub struct Table {
    pub cmd: &'static [u8],
    /// The last two slots, for the wheel, go in this other command.
    wheel: Option<u8>,
    /// Bytes per button.
    size: usize,
    /// Types of a key and of a media key.
    keys: [u8; 2],
    /// In the order of the mouse, with the factory function.
    slots: &'static [(&'static str, u32)],
}

pub const LEFT: u32 = 0x0100_0000;
const RIGHT: u32 = 0x0200_0000;
const MIDDLE: u32 = 0x0300_0000;
const BACK: u32 = 0x0400_0000;
const FORWARD: u32 = 0x0500_0000;
const CYCLE: u32 = 0x3000_0000;
const UP: u32 = 0x3100_0000;
const DOWN: u32 = 0x3200_0000;
const TILT_LEFT: u32 = 0x3300_0000;
const TILT_RIGHT: u32 = 0x3400_0000;
const PAGE_UP: u32 = 0x5100_004b;
const PAGE_DOWN: u32 = 0x5100_004e;

const ACTIONS: [Act; 20] = [
    (LEFT, "Left click"), (RIGHT, "Right click"), (MIDDLE, "Middle click"), (BACK, "Back"), (FORWARD, "Forward"), (0x0600_0000, "Button 6"), (0x0700_0000, "Button 7"), (0x0800_0000, "Button 8"), (CYCLE, "Cycle DPI"), (UP, "Scroll up"),
    (DOWN, "Scroll down"), (TILT_LEFT, "Scroll left"), (TILT_RIGHT, "Scroll right"), (0x6100_00cd, "Play/pause"), (0x6100_00b5, "Next track"), (0x6100_00b6, "Previous track"), (0x6100_00e2, "Mute"), (0x6100_00e9, "Volume up"),
    (0x6100_00ea, "Volume down"), (0, "Disabled"),
];
const KEYS: u16 = 0x5100;
/// Not offered: a function this program does not know.
const OTHER: u32 = 0xff00_0000;

const SIX: &[(&str, u32)] = &[("Left", LEFT), ("Right", RIGHT), ("Wheel", MIDDLE), ("Back", BACK), ("Forward", FORWARD), ("DPI button", CYCLE)];
const EIGHT: &[(&str, u32)] = &[("Left", LEFT), ("Right", RIGHT), ("Wheel", MIDDLE), ("Back", BACK), ("Forward", FORWARD), ("DPI button", CYCLE), ("Scroll up", UP), ("Scroll down", DOWN)];
const SEVEN: &[(&str, u32)] = &[("Left", LEFT), ("Right", RIGHT), ("Wheel", MIDDLE), ("Back", BACK), ("Forward", FORWARD), (NAMES[5], 0), ("DPI button", CYCLE)];

const fn table(cmd: &'static [u8], slots: &'static [(&'static str, u32)]) -> Table {
    Table { cmd, wheel: None, size: 5, keys: [0x51, 0x61], slots }
}
/// Aerox 3, Prime Mini, wireless Prime and Rival 3 Gen 2.
pub static AIR: Table = table(&[0x2a], EIGHT);
pub static AEROX_5: Table = table(
    &[0x2a],
    &[("Left", LEFT), ("Right", RIGHT), ("Wheel", MIDDLE), ("Back", BACK), ("Forward", FORWARD), ("DPI button", CYCLE), (NAMES[6], 0), (NAMES[7], 0), (NAMES[8], 0), ("Scroll up", UP), ("Scroll down", DOWN)],
);
pub static RIVAL_5: Table = table(
    &[0x2a],
    &[("Left", LEFT), ("Right", RIGHT), ("Wheel", MIDDLE), ("Back", BACK), ("Forward", FORWARD), (NAMES[5], 0), (NAMES[6], 0), (NAMES[7], 0), ("DPI button", CYCLE), ("Scroll up", UP), ("Scroll down", DOWN)],
);
pub static PRIME: Table = table(&[0x5b], SIX);
/// Rival, Rival 300 and Rival 310.
pub static RIVAL_300: Table = table(&[0x31, 0], SIX);
/// Sensei 310 and TEN.
pub static SENSEI: Table = table(&[0x31, 0], &[("Left", LEFT), ("Right", RIGHT), ("Wheel", MIDDLE), ("Back", BACK), ("Forward", FORWARD), ("Right rear", PAGE_DOWN), ("Right front", PAGE_UP), ("DPI button", CYCLE)]);
pub static SENSEI_RAW: Table = Table {
    size: 3,
    keys: [0x10, 0x11],
    ..table(&[0x31, 0], &[("Left", LEFT), ("Right", RIGHT), ("Wheel", MIDDLE), ("Back", BACK), ("Forward", FORWARD), ("Right front", PAGE_UP), ("Right rear", PAGE_DOWN), ("DPI button", CYCLE)])
};
pub static RIVAL_3: Table = Table { size: 2, keys: [0x33, 0x34], ..table(&[7, 0], EIGHT) };
pub static RIVAL_3_WIRELESS: Table = Table { wheel: Some(0x1a), ..table(&[0x19], EIGHT) };
pub static RIVAL_3_WIRELESS_GEN2: Table = table(&[0x19], SIX);
pub static RIVAL_600: Table = table(&[0x31, 0], SEVEN);
pub static RIVAL_650: Table = table(&[0x19], SEVEN);
pub static RIVAL_500: Table = table(
    &[0x31, 0],
    &[
        ("Left", LEFT), ("Right", RIGHT), ("Wheel", MIDDLE), ("Back", BACK), ("Forward", FORWARD), (NAMES[5], 0x0600_0000), (NAMES[6], 0x0700_0000), (NAMES[8], 0), ("DPI button", CYCLE), (NAMES[10], 0), (NAMES[11], 0),
        ("Scroll left", TILT_LEFT), ("Scroll right", TILT_RIGHT), (NAMES[12], 0), (NAMES[7], 0x0800_0000),
    ],
);
/// The side buttons, with the number printed on them. It is read and written in pages.
pub static AEROX_9: Table = table(
    &[0x2a],
    &[
        ("Left", LEFT), ("Right", RIGHT), ("Wheel", MIDDLE), ("Scroll left", TILT_LEFT), ("Scroll right", TILT_RIGHT), ("DPI button", CYCLE), ("Side 3", 0x5100_0020), ("Side 6", 0x5100_0023), ("Side 9", 0x5100_0026), ("Side 12", 0x5100_002e),
        ("Side 2", 0x5100_001f), ("Side 5", 0x5100_0022), ("Side 8", 0x5100_0025), ("Side 11", 0x5100_002d), ("Side 1", 0x5100_001e), ("Side 4", 0x5100_0021), ("Side 7", 0x5100_0024), ("Side 10", 0x5100_0027), ("Scroll up", UP), ("Scroll down", DOWN),
    ],
);

/// The mouse holds up to two modifiers before the key. What follows a mouse function means nothing.
pub fn code(f: &[u8; 5]) -> u32 {
    if f[0] != 0x51 {
        let c = (f[0] as u32) << 24 | if f[0] == 0x61 { u32::from_be_bytes([0, f[3], f[2], f[1]]) } else { 0 };
        return if ACTIONS.iter().any(|a| a.0 == c) { c } else { OTHER };
    }
    let used = &f[1..1 + f[1..].iter().position(|b| *b == 0).unwrap_or(4)];
    match used.split_last() {
        Some((key, mods)) if *key < usages::MODIFIERS && mods.iter().all(|m| *m >= usages::MODIFIERS && *m < usages::MODIFIERS + 8) => {
            let mask = mods.iter().fold(0, |a, m| a | 1u32 << (m - usages::MODIFIERS));
            (KEYS as u32) << 16 | mask << 8 | *key as u32
        }
        _ => OTHER,
    }
}

impl Table {
    pub fn field(&self, code: u32) -> Result<Vec<u8>> {
        let [kind, _, mask, key] = code.to_be_bytes();
        let mut f = match kind {
            0x51 if mask.count_ones() > 2 || key == 0 => return invalid("this mouse accepts one key with up to two modifiers"),
            0x51 if self.size < 5 && mask != 0 => return invalid("this mouse only accepts keys without modifiers"),
            0x51 => [self.keys[0]].into_iter().chain((0..8).filter(|b| mask >> b & 1 != 0).map(|b| usages::MODIFIERS + b)).chain([key]).collect(),
            0x61 => vec![self.keys[1], key],
            _ => vec![kind],
        };
        f.resize(self.size, 0);
        Ok(f)
    }

    /// `now`: what the mouse says, if it can be asked.
    pub fn setting(&self, now: Option<Vec<u32>>) -> Setting {
        let has = |c: u32| self.slots.iter().any(|s| s.1 == c);
        // Those numbers mean something else, or nothing, on a mouse without them.
        let offered = |c: u32| match c {
            UP | DOWN => has(c) || self.size == 5,
            0x0600_0000..=0x0800_0000 | TILT_LEFT | TILT_RIGHT => has(c),
            _ => true,
        };
        let list: Vec<Act> = ACTIONS.into_iter().filter(|a| offered(a.0)).collect();
        let mut o = actions(&list);
        o.extend(key_actions(KEYS).filter(|a| !a.value.ends_with("00")));
        let names: Vec<_> = self.slots.iter().map(|s| s.0).collect();
        let codes = now.clone().unwrap_or_else(|| self.factory());
        let s = buttons(&names, o, ALONE, if self.size == 5 { "5100" } else { NO_COMBO }, &[codes]);
        if now.is_some() { s } else { Setting { value: Value::Null, help: UNREAD, ..s } }
    }

    fn factory(&self) -> Vec<u32> {
        self.slots.iter().map(|s| s.1).collect()
    }

    /// The reports that leave the factory table with these changes.
    pub fn reports(&self, i: &Input) -> Result<Vec<Vec<u8>>> {
        let mut now = [self.factory()];
        remap(&mut now, i, LEFT)?;
        let fields = now[0].iter().map(|c| self.field(*c)).collect::<Result<Vec<_>>>()?;
        let Some(wheel) = self.wheel else { return Ok(vec![[self.cmd, &fields.concat()].concat()]) };
        // Between both there is a slot without a button.
        let (main, last) = fields.split_at(fields.len() - 2);
        Ok(vec![[self.cmd, &main.concat(), &[0; 5]].concat(), [&[wheel], &last.concat()[..]].concat()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::{aerox, steelseries::{Dpi, Old, Variant}, tests::{Sim, Test, ok, val}};
    use crate::service::tests::Bench;

    fn change(t: &Test, n: u8, code: &str, want: &[(&[u8], usize)]) {
        ok(t, "buttons", json!({n.to_string(): {"n": code}}), want);
    }

    #[test]
    fn whole_table() {
        // Defaults of rivalcfg, with button 4 on Ctrl+C.
        let t = Test::new(Proto::Aerox(aerox::MUTE_AEROX_3), []);
        assert_eq!(val(&t, "buttons"), Value::Null);
        let m = [&[0, 0x2a, 1, 0, 0, 0, 0, 2, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0x51, 0xe0, 6, 0, 0, 5, 0, 0, 0, 0, 0x30, 0, 0, 0, 0, 0x31, 0, 0, 0, 0, 0x32, 0, 0, 0, 0][..]].concat();
        change(&t, 4, "51000106", &[(&m, 65), (&[0, 0x11, 0], 65)]);

        let t = Test::new(Proto::Aerox(aerox::MUTE_RIVAL_3), []);
        change(&t, 6, "610000cd", &[(&[0, 7, 0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 0x34, 0xcd, 0x31, 0, 0x32, 0], 65), (&[0, 9, 0], 65)]);

        let t = Test::new(Proto::SteelSeries(Variant::V1(Dpi::Steps(90, 5670), Old::SenseiRaw)), []);
        let m = [0, 0x31, 0, 1, 0, 0, 2, 0, 0, 3, 0, 0, 4, 0, 0, 5, 0, 0, 0x10, 0x4b, 0, 0x10, 0x4e, 0, 0, 0, 0];
        change(&t, 8, "00000000", &[(&m, 32), (&[0, 9], 32)]);
    }

    #[test]
    fn back_to_factory() {
        let answer = |table: &mut Vec<u8>, b: &[u8]| {
            if b[1] == 0x2a {
                *table = b[2..42].to_vec();
            }
            vec![]
        };
        let mut m = Sim::new(vec![], answer).mouse(Proto::Aerox(aerox::MUTE_AEROX_3));
        let factory = AIR.reports(&Input::default()).unwrap()[0][1..].to_vec();
        let b = Bench::new("blind_buttons");
        for back in [Bench::undo, Bench::reset] {
            b.set(m.driver(), BUTTONS, json!({"4": {"n": "51000106"}})).unwrap();
            m.sim.edit(|t| assert_ne!(*t, factory));
            back(&b, m.driver()).unwrap();
            m.sim.edit(|t| assert_eq!(*t, factory));
        }
    }

    #[test]
    fn wheel_apart() {
        let i = Input { buttons: vec![(0, 7, UP)], ..Input::default() };
        let r = RIVAL_3_WIRELESS.reports(&i).unwrap();
        assert_eq!(r[1], [0x1a, 0x31, 0, 0, 0, 0, 0x31, 0, 0, 0, 0]);
        assert_eq!((r.len(), r[0].len(), r[0][26]), (2, 36, 0x30));
    }

    #[test]
    fn limits() {
        let one = |t: &Table, at, code| t.reports(&Input { buttons: vec![(0, at, code)], ..Input::default() });
        assert!(one(&AIR, 0, 0).is_err(), "no left click");
        assert!(one(&AIR, 3, 0x5100_0706).is_err(), "three modifiers");
        assert!(one(&RIVAL_3, 3, 0x5100_0106).is_err(), "no room for a modifier");
        assert_eq!(one(&RIVAL_3, 3, 0x5100_0006).unwrap()[0][8..10], [0x33, 6]);
        // Offsets given by rivalcfg for the Rival 500: tilt at 0x37 and 0x3c, button 8 at 0x46.
        let r = one(&RIVAL_500, 3, BACK).unwrap().remove(0);
        assert_eq!((r[2 + 0x28], r[2 + 0x37], r[2 + 0x3c], r[2 + 0x46], r.len()), (0x30, 0x33, 0x34, 8, 2 + 0x4b));
        for f in [[0x51, 0xe0, 0xe1, 6, 0], [0x61, 0xcd, 0, 0, 0], [0x34, 0, 0, 0, 0]] {
            assert_eq!(AEROX_9.field(code(&f)).unwrap(), f);
        }
        assert_eq!(code(&[0x61, 0xcd, 1, 0, 0]), OTHER);
    }
}
