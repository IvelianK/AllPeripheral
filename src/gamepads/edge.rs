// SPDX-FileCopyrightText: 2023 Xuezhou Dai (daidr)
// SPDX-FileCopyrightText: 2023 steffalon
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! Sony DualSense Edge: the three profiles that it keeps besides its own one, per dualsense-tester and DualSense Edge Profile Web
//! Application (both MIT). Only by cable. Each profile is three reports, together in one block here.

use super::*;
use crate::mice;
use std::{
    hash::{BuildHasher, Hasher, RandomState},
    time::{SystemTime, UNIX_EPOCH},
};

/// It is not the one in use, so it is not what a scene changes.
const PROFILE: &str = "edited_profile";

const VID: u16 = 0x054c;
const PID: u16 = 0x0df2;
const NAME: &str = "Sony DualSense Edge";
/// The buttons that choose each one with Fn, what writes it, and the first of the three that read it.
const SLOTS: [(&str, u8, u8); 3] = [("Fn + □", 0x60, 0x73), ("Fn + ✕", 0x61, 0x76), ("Fn + ○", 0x62, 0x79)];
/// Added to what writes it, says that it is done.
const DONE: u8 = 3;
const EMPTY: u8 = 16;

const PART: usize = 64;
const TITLE: usize = 6;
const ID: usize = PART + 28;
/// Of each stick, how many points its curve has. The points come after it, and the last one of the right stick is in the next report.
const CURVES: [usize; 2] = [PART + 44, PART + 53];
const LAST: usize = 2 * PART + 2;
const TRIGGERS: usize = 2 * PART + 4;
const VIBRATION: usize = 2 * PART + 8;
const EFFECT: usize = 2 * PART + 9;
const KEYS: usize = 2 * PART + 10;
/// A bit for each one that does nothing, in four bytes.
const DISABLED: usize = 2 * PART + 26;
const SWAP: u32 = 1 << 31;
const PRESETS: [usize; 2] = [2 * PART + 30, 2 * PART + 32];
/// The highest bit: both triggers have the same.
const TOGETHER: usize = 2 * PART + 31;
const TIME: usize = 2 * PART + 34;
const SUM: usize = 2 * PART + 56;

/// One more than its place, because there is no button zero.
#[rustfmt::skip]
const ROWS: [&[(u8, &str)]; 3] = [
    &[(13, "L2"), (12, "L1"), (15, "Left paddle"), (16, "Right paddle"), (9, "R1"), (10, "R2")],
    &[(1, "↑"), (3, "↓"), (2, "←"), (4, "→"), (6, "✕"), (5, "○"), (7, "□"), (8, "△")],
    &[(14, "L3"), (11, "R3")],
];
/// Which bit turns each one off. Two cannot be.
const BITS: [Option<u8>; 16] = [Some(0), Some(1), Some(2), Some(3), None, None, Some(6), Some(7), Some(16), Some(17), Some(18), Some(19), Some(20), Some(21), Some(22), Some(23)];
const PADDLE: usize = 14;
const PAD: u32 = 1 << 16;
const OFF: u32 = PAD | 0xff;

/// Name, number of points, which value tells how much it is adjusted, and the three points: across and up, and what each step adds.
type Curve = (&'static str, u8, usize, [(f64, f64); 6]);
const fn fixed(v: f64) -> (f64, f64) {
    (v, 0.0)
}
#[rustfmt::skip]
const PRESET: [Curve; 6] = [
    ("Default", 3, 0, [fixed(128.0), fixed(128.0), fixed(196.0), fixed(196.0), fixed(225.0), fixed(225.0)]),
    ("Quick", 3, 4, [fixed(38.0), fixed(38.0), (107.0, -3.0), (167.0, 5.5), fixed(255.0), fixed(255.0)]),
    ("Precise", 4, 2, [(85.0, 3.0), (40.0, -3.5), (149.0, 3.0), (83.0, -6.5), (206.0, 2.0), (140.0, -7.5)]),
    ("Steady", 4, 4, [(57.0, -1.0), (57.0, -1.0), (100.0, -4.0), (127.0, -0.5), (210.0, 2.5), (152.0, -5.5)]),
    ("Digital", 3, 5, [fixed(38.0), fixed(38.0), fixed(38.0), (165.0, 18.0), fixed(255.0), fixed(255.0)]),
    ("Dynamic", 3, 5, [(82.0, 2.5), (40.0, -3.5), (161.0, -4.5), (213.0, 3.0), fixed(255.0), fixed(255.0)]),
];
const STICKS: [[(&str, &str); 2]; 2] = [
    [("stick_left_curve", "Left stick: curve"), ("stick_left_adjust", "Left stick: curve adjustment")],
    [("stick_right_curve", "Right stick: curve"), ("stick_right_adjust", "Right stick: curve adjustment")],
];
/// In percentages.
const MAX_START: u8 = 30;

const STRENGTHS: [&str; 4] = ["Off", "Weak", "Medium", "Strong"];
const FORCES: [(&str, &str, &str, usize, [u8; 4]); 2] = [
    ("vibration", "Vibration", "Vibration strength", VIBRATION, [0xff, 3, 2, 0]), ("trigger_effect", "Triggers", "Strength of the trigger effects", EFFECT, [0xff, 9, 6, 0]),
];

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    let ours = |d: &&DeviceInfo| (d.vendor_id(), d.product_id(), d.usage_page(), d.usage()) == (VID, PID, 1, 5) && matches!(d.bus_type(), hidapi::BusType::Usb);
    all.iter().filter(ours).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    Ok(vec![Box::new(Pad { io: open_path(api, d)?, slot: 0 })])
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, &'static str, Vec<&'static str>)> {
    [(VID, PID, NAME, vec!["profile buttons vibration stick_left_start trigger_left_start"])].into_iter()
}

#[cfg(test)]
pub const COUNT: usize = 1;

#[cfg(test)]
pub fn fake(_: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Pad { io: port, slot: 0 })
}

struct Pad<P: Port> {
    io: P,
    slot: usize,
}

/// CRC-32 of what the three carry, without their heads and their ends.
fn sum(b: &[u8]) -> [u8; 4] {
    let all = [&b[2..60], &b[PART + 2..PART + 60], &b[2 * PART + 2..SUM]].concat();
    let crc = all.iter().fold(!0u32, |c, v| (0..8).fold(c ^ *v as u32, |c, _| if c & 1 != 0 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }));
    (!crc).to_le_bytes()
}

/// The four points of a curve, across and up. `start`: percentage. `step`: from -5 to 5.
fn points(preset: usize, start: u8, step: i8) -> [u8; 8] {
    let (start, step) = (start as f64 / 100.0, step as f64);
    let round = |v: f64| (v + 0.5).floor();
    let mut out = [0; 8];
    out[0] = round(255.0 * start) as u8;
    for (i, (v, add)) in PRESET[preset].3.iter().enumerate() {
        out[2 + i] = if i % 2 == 0 { (round(v * (1.0 - start) + 255.0 * start) + add * step).floor() } else { round(v + add * step) } as u8;
    }
    out
}

/// Preset, start and step of a stick, if its curve is one of them and not one made by hand.
fn stick(b: &[u8], side: usize) -> Option<(usize, u8, i8)> {
    let now = curve(b, side);
    let preset = b[PRESETS[side]] as usize;
    let (.., tells, values) = PRESET.get(preset)?;
    let start = (now[0] as f64 / 2.55).round() as u8;
    let step = if *tells == 0 {
        0
    } else {
        let (v, add) = values[tells - 2];
        let (v, part) = (v, start as f64 / 100.0);
        let base = if tells % 2 == 0 { v * (1.0 - part) + 255.0 * part } else { v };
        ((now[*tells] as f64 - base) / add).round().clamp(-5.0, 5.0) as i8
    };
    // The console can round them in another way.
    let near = points(preset, start, step).iter().zip(now).all(|(a, b)| a.abs_diff(b) <= 2);
    (near && start <= MAX_START).then_some((preset, start, step))
}

fn curve(b: &[u8], side: usize) -> [u8; 8] {
    let at = CURVES[side] + 1;
    let mut out: [u8; 8] = b[at..at + 8].try_into().unwrap();
    if side == 1 {
        out[6..].copy_from_slice(&b[LAST..LAST + 2]);
    }
    out
}

fn set_curve(b: &mut [u8], side: usize, (preset, start, step): (usize, u8, i8)) {
    let new = points(preset, start, step);
    let at = CURVES[side];
    b[PRESETS[side]] = preset as u8;
    b[at] = PRESET[preset].1;
    let here = if side == 0 { 8 } else { 6 };
    b[at + 1..at + 1 + here].copy_from_slice(&new[..here]);
    if side == 1 {
        b[LAST..LAST + 2].copy_from_slice(&new[6..]);
    }
}

fn disabled(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[DISABLED..DISABLED + 4].try_into().unwrap())
}

/// A profile that is not there yet, as the original program makes it.
fn fresh(slot: usize) -> Vec<u8> {
    let mut b = vec![0; 3 * PART];
    b[2] = 1;
    for (i, c) in format!("Profile {}", slot + 1).encode_utf16().enumerate() {
        b[TITLE + 2 * i..][..2].copy_from_slice(&c.to_le_bytes());
    }
    for half in b[ID..ID + 16].as_chunks_mut::<8>().0 {
        half.copy_from_slice(&RandomState::new().build_hasher().finish().to_le_bytes());
    }
    set_curve(&mut b, 0, (0, 0, 0));
    set_curve(&mut b, 1, (0, 0, 0));
    b[TRIGGERS..TRIGGERS + 4].copy_from_slice(&[0, 255, 0, 255]);
    (0..16).for_each(|i| b[KEYS + i] = i as u8);
    b[DISABLED..DISABLED + 4].copy_from_slice(&0x00c0_0000u32.to_le_bytes());
    b
}

fn assignments_of(b: &[u8]) -> Setting {
    let mut actions = vec![action("Special", "Default", 0), action("Special", "Off", OFF)];
    actions.extend(ROWS.iter().copied().flatten().filter(|b| b.0 as usize <= PADDLE).map(|b| action("Buttons", b.1, PAD | b.0 as u32)));
    actions.extend([action("Buttons", "Options", PAD | 0x11), action("Buttons", "Touchpad", PAD | 0x12)]);
    let offered = actions.clone();
    let off = disabled(b);
    let now = |id: u8| {
        let i = id as usize - 1;
        let code = match b[KEYS + i] {
            _ if BITS[i].is_some_and(|n| off >> n & 1 != 0) => OFF,
            to if to as usize == i => 0,
            to => PAD | (to as u32 + 1),
        };
        // A paddle cannot do what a paddle does.
        Some(code).filter(|c| (*c != 0 || i < PADDLE) && mice::offered(&offered, "none", &mice::text(*c)))
    };
    assignments(&ROWS, actions, "none", now)
}

impl<P: Port> Pad<P> {
    /// The profile and whether it is there.
    fn block(&self) -> Result<(Vec<u8>, bool)> {
        let mut out = Vec::with_capacity(3 * PART);
        for i in 0..3 {
            let mut b = [0; PART];
            b[0] = SLOTS[self.slot].2 + i;
            let id = b[0];
            // One that is not there would be filled with the usual values.
            if self.io.get_feature(&mut b)? < PART || b[0] != id {
                return Err(Error::Rejected("unknown response".into()));
            }
            out.extend(b);
        }
        if out[1] == EMPTY {
            return Ok((fresh(self.slot), false));
        }
        if out[SUM..SUM + 4] != sum(&out) { Err(Error::Rejected("unknown response".into())) } else { Ok((out, true)) }
    }

    fn send(&self, b: &[u8]) -> Result<()> {
        let code = SLOTS[self.slot].1;
        for i in 0..3 {
            let mut part = b[i * PART..][..PART].to_vec();
            part[..2].copy_from_slice(&[code, i as u8]);
            part[60..].fill(0);
            self.io.feature(&part)?;
        }
        let mut done = [0; PART];
        done[0] = code + DONE;
        self.io.get_feature(&mut done).map(drop)
    }

    fn change(&self, f: impl FnOnce(&mut [u8]) -> Result<()>) -> Result<()> {
        let (old, there) = self.block()?;
        let mut new = old.clone();
        f(&mut new)?;
        if new == old && there {
            return Ok(());
        }
        // When it was changed, in milliseconds.
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64);
        new[TIME..TIME + 6].copy_from_slice(&now.to_le_bytes()[..6]);
        let crc = sum(&new);
        new[SUM..SUM + 4].copy_from_slice(&crc);
        // Its sum covers all of it, also if one of its parts does not arrive.
        let mut last = self.send(&new);
        for _ in 0..10 {
            self.io.pause(100);
            match self.block() {
                Ok((b, true)) if b[SUM..SUM + 4] == crc => return Ok(()),
                r => last = r.map(drop),
            }
        }
        if there {
            self.send(&old)?;
        }
        last.and(Err(Error::Rejected("it did not save the change".into())))
    }
}

fn percent_of(v: u8) -> u8 {
    (v as f64 / 2.55).round() as u8
}

impl<P: Port> Driver for Pad<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{PID:04x}")
    }
    fn name(&self) -> String {
        NAME.into()
    }
    fn category(&self) -> &'static str {
        CATEGORY
    }
    fn stored(&self, _: &str) -> bool {
        true
    }
    fn fit(&self, id: &str, v: &Value) -> Value {
        if id == BUTTONS { itself(v) } else { v.clone() }
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let (b, _) = self.block()?;
        let options = SLOTS.iter().zip(1..).map(|(s, n)| opt(n, s.0)).collect();
        let help = "This only chooses which one is changed here. The button of the controller chooses the one in use. Changing something in an empty profile fills the rest with the usual values.";
        let mut out = vec![Setting { help, ..setting(PROFILE, mice::PROFILE, "Profile to edit", Kind::Choice { options }, json!(self.slot + 1)) }, assignments_of(&b)];
        for i in 0..2 {
            let now = stick(&b, i);
            let (ids, labels, group) = ZONES[i];
            out.push(setting(ids[0], group, labels[0], Kind::Range { min: 0.0, max: MAX_START as f64, step: 1.0, unit: "%" }, json!(now.map(|n| n.1))));
            let presets = PRESET.iter().zip(0..).map(|(p, n)| opt(n, p.0)).collect();
            out.push(setting(STICKS[i][0].0, group, STICKS[i][0].1, Kind::Choice { options: presets }, json!(now.map(|n| n.0))));
            out.push(setting(STICKS[i][1].0, group, STICKS[i][1].1, Kind::Range { min: -5.0, max: 5.0, step: 1.0, unit: "" }, json!(now.map(|n| n.2))));
            let (ids, labels, group) = ZONES[2 + i];
            out.extend((0..2).map(|n| percent(ids[n], group, labels[n], json!(percent_of(b[TRIGGERS + 2 * i + n])))));
        }
        out.push(setting("stick_swap", "Sticks", "Swap the sticks", Kind::Toggle, json!(disabled(&b) & SWAP != 0)));
        for (id, group, label, at, codes) in FORCES {
            let options = STRENGTHS.iter().zip(0..).map(|(s, n)| opt(n, *s)).collect();
            out.push(setting(id, group, label, Kind::Choice { options }, json!(codes.iter().position(|c| *c == b[at]))));
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let index = |n: usize| (0..n).find(|i| *v == json!(i)).map_or_else(|| invalid("unknown value"), Ok);
        if id == PROFILE {
            let Some(slot) = (0..3).find(|i| *v == json!(i + 1)) else { return invalid("unknown value") };
            self.slot = slot;
            return Ok(());
        }
        let side = STICKS.iter().position(|s| s.iter().any(|s| s.0 == id)).or(zone(id).filter(|z| z.0 < 2 && z.1 == 0).map(|z| z.0));
        if let Some(side) = side {
            let [curve, adjust] = STICKS[side].map(|s| s.0 == id);
            let new = if curve {
                index(PRESET.len())? as i8
            } else {
                let (min, max) = if adjust { (-5.0, 5.0) } else { (0.0, MAX_START as f64) };
                number(v, min, max)?.round() as i8
            };
            return self.change(|b| {
                let Some(mut s) = stick(b, side) else { return invalid(OTHERS) };
                if curve {
                    s.0 = new as usize;
                } else if adjust {
                    s.2 = new;
                } else {
                    s.1 = new as u8;
                }
                if PRESET[s.0].2 == 0 && s.2 != 0 {
                    if adjust {
                        return invalid("this curve has no adjustment");
                    }
                    s.2 = 0;
                }
                if stick(b, side) != Some(s) {
                    set_curve(b, side, s);
                }
                Ok(())
            });
        }
        if let Some((side, n)) = zone(id).filter(|z| z.0 > 1 && z.1 < 2).map(|z| (z.0 - 2, z.1)) {
            let new = number(v, 0.0, 100.0)?.round() as u8;
            return self.change(|b| {
                let t = &mut b[TRIGGERS + 2 * side..][..2];
                if percent_of(t[n]) != new {
                    t[n] = (new as f64 * 2.55).round() as u8;
                }
                if t[0] >= t[1] {
                    return invalid("the start must be below the end");
                }
                if b[TRIGGERS..TRIGGERS + 2] != b[TRIGGERS + 2..TRIGGERS + 4] {
                    b[TOGETHER] &= 0x7f;
                }
                Ok(())
            });
        }
        if let Some((.., at, codes)) = FORCES.iter().find(|f| f.0 == id) {
            let new = codes[index(codes.len())?];
            return self.change(|b| {
                b[*at] = new;
                Ok(())
            });
        }
        match id {
            "stick_swap" => {
                let on = toggle(v)?;
                self.change(|b| {
                    let all = if on { disabled(b) | SWAP } else { disabled(b) & !SWAP };
                    b[DISABLED..DISABLED + 4].copy_from_slice(&all.to_le_bytes());
                    Ok(())
                })
            }
            BUTTONS => self.change(|b| {
                for (_, i, code) in mice::changes(&assignments_of(b), v)? {
                    let mut off = disabled(b);
                    match (code, BITS[i]) {
                        (OFF, None) => return invalid("this button cannot be turned off"),
                        (OFF, Some(bit)) => off |= 1 << bit,
                        (0, _) if i >= PADDLE => return invalid("choose what this button does"),
                        (code, bit) => {
                            b[KEYS + i] = if code == 0 { i as u8 } else { code as u8 - 1 };
                            off &= !bit.map_or(0, |bit| 1 << bit);
                        }
                    }
                    b[DISABLED..DISABLED + 4].copy_from_slice(&off.to_le_bytes());
                }
                Ok(())
            }),
            _ => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::BTreeMap};

    struct Fake {
        slots: RefCell<[Vec<u8>; 3]>,
        coming: RefCell<Vec<u8>>,
        deaf: bool,
    }

    impl Port for &Fake {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn feature(&self, d: &[u8]) -> Result<()> {
            let c = &mut *self.coming.borrow_mut();
            assert_eq!(d.len(), PART);
            // One that does not follow the one before is of no use. The source does not say what it does with it.
            if d[1] == 0 {
                c.clear();
            } else if d[1] as usize != c.len() / PART {
                return Ok(());
            }
            c.extend(d);
            if c.len() == 3 * PART {
                let mut b = std::mem::take(c);
                assert_eq!(b[SUM..SUM + 4], sum(&b));
                b[1] = 0;
                if !self.deaf {
                    self.slots.borrow_mut()[d[0] as usize - 0x60] = b;
                }
            }
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let id = b[0];
            if id >= 0x73 {
                let (slot, part) = ((id - 0x73) as usize / 3, (id - 0x73) as usize % 3);
                b.copy_from_slice(&self.slots.borrow()[slot][part * PART..][..PART]);
                b[0] = id;
            }
            Ok(b.len())
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    /// Two profiles and one that is not there.
    fn fake() -> Fake {
        let slot = |i| {
            let mut b = fresh(i);
            let crc = sum(&b);
            b[SUM..SUM + 4].copy_from_slice(&crc);
            b
        };
        let mut none = vec![0; 3 * PART];
        none[1] = EMPTY;
        Fake { slots: RefCell::new([slot(0), slot(1), none]), coming: RefCell::default(), deaf: false }
    }

    #[test]
    fn on_a_bad_day() {
        fn memory(f: &Fake) -> Vec<u8> {
            f.slots.borrow().concat()
        }
        // The report number, the time, the sum and the id, which is drawn by lot in a new one.
        let own = |at: usize| at % PART < 2 || (ID..ID + 16).contains(&(at % (3 * PART))) || (TIME..TIME + 6).contains(&(at % (3 * PART))) || at % (3 * PART) >= SUM;
        let kept = |f: &Fake| memory(f).into_iter().enumerate().map(|(i, b)| if own(i) { 0 } else { b }).collect::<Vec<_>>();
        for slot in 0..3 {
            crate::fuzz::contract(&mut Pad { io: &fake(), slot }, &[]);
            crate::fuzz::ordeal(fake, |io| Box::new(Pad { io, slot }), kept, &[]);
            crate::fuzz::erased(fake, |f| Box::new(Pad { io: f, slot }), memory, |f, b| f.slots.borrow_mut().iter_mut().for_each(|s| s.fill(b)), &[]);
        }
        // A curve is changed whole, and so is what says that both triggers go together.
        crate::fuzz::strangers(fake, |f| Box::new(Pad { io: f, slot: 0 }), memory, |f, at, b| {
            let s = &mut f.slots.borrow_mut()[at / (3 * PART)];
            s[at % (3 * PART)] = b;
            let crc = sum(s);
            s[SUM..SUM + 4].copy_from_slice(&crc);
        }, |at| at % PART >= 60 || CURVES.contains(&at) || at == TOGETHER || own(at) && !(ID..ID + 16).contains(&(at % (3 * PART))));
    }

    fn all(d: &mut dyn Driver) -> BTreeMap<&'static str, Value> {
        d.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect()
    }

    #[test]
    fn curves() {
        // What the source works out for the middle of each one, and at both ends of one that is adjusted.
        assert_eq!(points(0, 0, 0), [0, 0, 128, 128, 196, 196, 225, 225]);
        assert_eq!((points(1, 0, 5), points(1, 0, -5)), ([0, 0, 38, 38, 92, 195, 255, 255], [0, 0, 38, 38, 122, 140, 255, 255]));
        assert_eq!(points(2, 10, 0), [26, 0, 102, 40, 160, 83, 211, 140]);
        let mut b = fresh(0);
        for preset in 0..PRESET.len() {
            for start in 0..=MAX_START {
                for step in -5..=5 {
                    let step = if preset == 0 { 0 } else { step };
                    for side in 0..2 {
                        set_curve(&mut b, side, (preset, start, step));
                        assert_eq!(stick(&b, side), Some((preset, start, step)));
                    }
                }
            }
        }
        // What zlib gives for as many zeros.
        assert_eq!(sum(&[0; 3 * PART]), 0x7b9b_2f8fu32.to_le_bytes());
    }

    #[test]
    fn reads_and_changes_each_thing() {
        let f = fake();
        let d = &mut Pad { io: &f, slot: 0 };
        let now = all(d);
        for (id, v) in [
            (PROFILE, json!(1)), ("stick_left_start", json!(0)), ("stick_left_curve", json!(0)), ("stick_right_adjust", json!(0)), ("trigger_left_end", json!(100)), ("stick_swap", json!(false)), ("vibration", json!(3)), ("trigger_effect", json!(3)),
        ] {
            assert_eq!(now[id], v, "{id}");
        }
        assert_eq!((&now[BUTTONS]["15"]["n"], &now[BUTTONS]["1"]["n"]), (&json!("000100ff"), &json!("00000000")));
        for (id, v, want) in [
            ("stick_right_curve", json!(1), &[(PART + 58, 107), (PART + 59, 167), (LAST, 255), (LAST + 1, 255), (2 * PART + 32, 1)][..]), ("stick_right_adjust", json!(2), &[(PART + 58, 101), (PART + 59, 178)]),
            ("trigger_left_start", json!(20), &[(2 * PART + 4, 51)]), ("trigger_right_end", json!(50), &[(2 * PART + 7, 127)]), ("vibration", json!(1), &[(2 * PART + 8, 3)]), ("trigger_effect", json!(0), &[(2 * PART + 9, 255)]),
            ("stick_swap", json!(true), &[(2 * PART + 29, 0x80)]), ("stick_left_start", json!(10), &[(PART + 45, 26), (PART + 47, 141)]),
            // The left paddle does what the cross does, so it is not off any more.
            (BUTTONS, json!({ "15": { "n": "00010006" } }), &[(2 * PART + 24, 5), (2 * PART + 28, 0x80)]), (BUTTONS, json!({ "8": { "n": "000100ff" } }), &[(2 * PART + 26, 0x80)]),
        ] {
            d.write(id, &v).unwrap();
            let slots = f.slots.borrow();
            assert!(want.iter().all(|(at, w)| slots[0][*at] == *w), "{id}");
            drop(slots);
            let now = all(d);
            match v.as_object() {
                Some(v) => assert!(v.iter().all(|(k, v)| now[id][k] == *v)),
                None => assert_eq!(now[id], v, "{id}"),
            }
        }
        let time = u64::from_le_bytes([&f.slots.borrow()[0][TIME..TIME + 6], &[0, 0]].concat().try_into().unwrap());
        assert!(time > 1_700_000_000_000);
        // The one that is not there is made with its first change, and the second one stays as it was.
        let second = f.slots.borrow()[1].clone();
        d.write(PROFILE, &json!(3)).unwrap();
        d.write("vibration", &json!(2)).unwrap();
        assert_eq!((all(d)["vibration"].clone(), f.slots.borrow()[2][1], &f.slots.borrow()[2][TITLE..TITLE + 4]), (json!(2), 0, &[b'P', 0, b'r', 0][..]));
        assert_eq!(f.slots.borrow()[1], second);
    }

    #[test]
    fn what_it_refuses() {
        let mut f = fake();
        {
            // A curve made by hand, and both triggers together.
            let b = &mut f.slots.borrow_mut()[0];
            b[PART + 47] = 90;
            b[TOGETHER] = 0x80;
            let crc = sum(b);
            b[SUM..SUM + 4].copy_from_slice(&crc);
        }
        let before = f.slots.borrow().clone();
        let d = &mut Pad { io: &f, slot: 0 };
        assert_eq!(all(d)["stick_left_curve"], Value::Null);
        for (id, v) in [
            (PROFILE, json!(4)), ("stick_left_curve", json!(1)), ("stick_right_curve", json!(6)), ("stick_right_adjust", json!(1)), ("stick_right_start", json!(31)), ("trigger_left_start", json!(100)), ("trigger_left_end", json!(0)), ("trigger_left_least", json!(1)),
            ("vibration", json!(4)), ("stick_swap", json!(0)), ("other", json!(1)), (BUTTONS, json!({ "5": { "n": "000100ff" } })), (BUTTONS, json!({ "15": { "n": "00000000" } })), (BUTTONS, json!({ "1": { "n": "0001000f" } })),
        ] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert_eq!(*f.slots.borrow(), before);
        d.write("trigger_left_start", &json!(10)).unwrap();
        assert_eq!(f.slots.borrow()[0][TOGETHER], 0);
        f.deaf = true;
        let d = &mut Pad { io: &f, slot: 0 };
        assert_eq!(d.write("vibration", &json!(0)), Err(Error::Rejected("it did not save the change".into())));
        f.slots.borrow_mut()[0][20] ^= 1;
        assert!(matches!(Pad { io: &f, slot: 0 }.read(), Err(Error::Rejected(_))));
    }
}
