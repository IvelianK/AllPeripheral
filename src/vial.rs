// SPDX-FileCopyrightText: 2020 Ilya Zhuravlev (Vial)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! What Vial adds to VIA: the keyboard carries its own definition, tap dance, combos, knobs, lights and firmware
//! settings. Protocol per vial-qmk's quantum/vial.c and vial-gui (GPL-2.0-or-later).
//!
//! Its answers do not repeat the request, so they are only sent to keyboards that identify themselves as Vial.

use crate::device::*;
use crate::via::{GET, Io, LEN, SET, UNHANDLED, Via};
use crate::via_layout;
use serde_json::{Value, json};
use std::io::{Error as IoError, Write};

/// Vial keyboards carry it in their serial number.
pub const SERIAL: &str = "vial:f64c2b3c";
pub const PREFIX: u8 = 0xfe;
pub const GET_ENCODER: u8 = 3;
pub const SET_ENCODER: u8 = 4;
const ID: u8 = 0;
const SIZE: u8 = 1;
const PAGE: u8 = 2;
const LOCK: u8 = 5;
const QMK_LIST: u8 = 9;
const QMK_GET: u8 = 0x0a;
const QMK_SET: u8 = 0x0b;
const ENTRY: u8 = 0x0d;
const LAST: u32 = 6;
/// Since this protocol there are tap dances, combos and firmware settings.
const DYNAMIC: u32 = 4;
const RGB_INFO: u8 = 0x40;
const RGB_MODE: u8 = 0x41;
const RGB_LIST: u8 = 0x42;
/// Limits for the definition, compressed and expanded.
/// The decoder holds all its output before writing it, and it can grow some 7000 times.
const MAX_XZ: u32 = 16 << 10;
const MAX_JSON: usize = 2 << 20;

pub struct Vial {
    pub protocol: u32,
    /// Tap dances and combos.
    pub entries: [u8; 2],
    /// Firmware settings it has.
    settings: Vec<u16>,
    /// Light effects and maximum brightness.
    lights: Option<(Vec<u16>, u8)>,
}

struct Qmk {
    id: &'static str,
    qsid: u16,
    /// Bytes.
    size: usize,
    /// A bit, or a number up to that maximum.
    kind: Field,
    group: &'static str,
    label: &'static str,
}
enum Field {
    Bit(u8),
    Number(u32, &'static str),
}
use Field::*;

const fn q(id: &'static str, qsid: u16, size: usize, kind: Field, group: &'static str, label: &'static str) -> Qmk {
    Qmk { id, qsid, size, kind, group, label }
}
const QMK: &[Qmk] = &[
    q("qmk_21_7", 21, 4, Bit(7), "Keys", "N-key rollover"),
    q("qmk_21_4", 21, 4, Bit(4), "Keys", "Disable the Windows keys"),
    q("qmk_21_0", 21, 4, Bit(0), "Keys", "Swap Caps Lock and left Ctrl"),
    q("qmk_21_1", 21, 4, Bit(1), "Keys", "Caps Lock works as Ctrl"),
    q("qmk_21_2", 21, 4, Bit(2), "Keys", "Swap left Alt and Windows"),
    q("qmk_21_3", 21, 4, Bit(3), "Keys", "Swap right Alt and Windows"),
    q("qmk_21_8", 21, 4, Bit(8), "Keys", "Swap left Ctrl and Windows"),
    q("qmk_21_9", 21, 4, Bit(9), "Keys", "Swap right Ctrl and Windows"),
    q("qmk_21_5", 21, 4, Bit(5), "Keys", "Swap ` and Esc"),
    q("qmk_21_6", 21, 4, Bit(6), "Keys", "Swap \\ and Backspace"),
    q("qmk_1_0", 1, 1, Bit(0), "Grave Escape", "Always send Esc with Alt held"),
    q("qmk_1_1", 1, 1, Bit(1), "Grave Escape", "Always send Esc with Ctrl held"),
    q("qmk_1_2", 1, 1, Bit(2), "Grave Escape", "Always send Esc with Windows held"),
    q("qmk_1_3", 1, 1, Bit(3), "Grave Escape", "Always send Esc with Shift held"),
    q("qmk_7", 7, 2, Number(10_000, "ms"), "Tap and hold", "Time to count as held"),
    q("qmk_8_0", 8, 1, Bit(0), "Tap and hold", "Permissive hold"),
    q("qmk_8_1", 8, 1, Bit(1), "Tap and hold", "Ignore mod-tap interrupt"),
    q("qmk_8_2", 8, 1, Bit(2), "Tap and hold", "Force hold after a tap"),
    q("qmk_8_3", 8, 1, Bit(3), "Tap and hold", "Retro tapping"),
    q("qmk_22", 22, 1, Bit(0), "Tap and hold", "Permissive hold"),
    q("qmk_23", 23, 1, Bit(0), "Tap and hold", "Hold when another key is pressed"),
    q("qmk_24", 24, 1, Bit(0), "Tap and hold", "Retro tapping"),
    q("qmk_26", 26, 1, Bit(0), "Tap and hold", "Hold only with the opposite hand"),
    q("qmk_25", 25, 2, Number(10_000, "ms"), "Tap and hold", "Time to repeat a tap"),
    q("qmk_27", 27, 2, Number(10_000, "ms"), "Tap and hold", "Time that counts as fast typing"),
    q("qmk_18", 18, 2, Number(1000, "ms"), "Tap and hold", "Duration of a sent tap"),
    q("qmk_19", 19, 2, Number(1000, "ms"), "Tap and hold", "Duration of a sent Caps Lock tap"),
    q("qmk_20", 20, 1, Number(100, ""), "Tap and hold", "Taps to toggle a layer"),
    q("qmk_3_0", 3, 1, Bit(0), "Auto Shift", "Enabled"),
    q("qmk_3_1", 3, 1, Bit(1), "Auto Shift", "Also with modifiers"),
    q("qmk_4", 4, 2, Number(1000, "ms"), "Auto Shift", "Time to count as held"),
    q("qmk_3_2", 3, 1, Bit(2), "Auto Shift", "Skip special keys"),
    q("qmk_3_3", 3, 1, Bit(3), "Auto Shift", "Skip number keys"),
    q("qmk_3_4", 3, 1, Bit(4), "Auto Shift", "Skip letter keys"),
    q("qmk_3_5", 3, 1, Bit(5), "Auto Shift", "Repeat while held"),
    q("qmk_3_6", 3, 1, Bit(6), "Auto Shift", "Do not repeat after the time runs out"),
    q("qmk_2", 2, 2, Number(10_000, "ms"), "Combos", "Time to press all the keys"),
    q("qmk_5", 5, 1, Number(50, ""), "One-shot keys", "Taps to keep it held"),
    q("qmk_6", 6, 2, Number(60_000, "ms"), "One-shot keys", "Time until it is released"),
    q("qmk_9", 9, 2, Number(10_000, "ms"), "Mouse keys", "Delay before moving"),
    q("qmk_10", 10, 2, Number(10_000, "ms"), "Mouse keys", "Time between movements"),
    q("qmk_11", 11, 2, Number(1000, ""), "Mouse keys", "Step size"),
    q("qmk_12", 12, 2, Number(1000, ""), "Mouse keys", "Maximum speed"),
    q("qmk_13", 13, 2, Number(1000, ""), "Mouse keys", "Time to reach maximum speed"),
    q("qmk_14", 14, 2, Number(10_000, "ms"), "Mouse keys", "Delay before scrolling"),
    q("qmk_15", 15, 2, Number(10_000, "ms"), "Mouse keys", "Time between scrolls"),
    q("qmk_16", 16, 2, Number(1000, ""), "Mouse keys", "Maximum scroll steps"),
    q("qmk_17", 17, 2, Number(1000, ""), "Mouse keys", "Time to reach maximum scroll speed"),
];

/// The position is the number sent.
const EFFECTS: [&str; 45] = [
    "Off", "Direct control", "Solid Color", "Alphas Mods", "Gradient Up Down", "Gradient Left Right", "Breathing", "Band Sat", "Band Val", "Band Pinwheel Sat", "Band Pinwheel Val", "Band Spiral Sat",
    "Band Spiral Val", "Cycle All", "Cycle Left Right", "Cycle Up Down", "Rainbow Moving Chevron", "Cycle Out In", "Cycle Out In Dual", "Cycle Pinwheel", "Cycle Spiral", "Dual Beacon", "Rainbow Beacon",
    "Rainbow Pinwheels", "Raindrops", "Jellybean Raindrops", "Hue Breathing", "Hue Pendulum", "Hue Wave", "Typing Heatmap", "Digital Rain", "Solid Reactive Simple", "Solid Reactive", "Solid Reactive Wide",
    "Solid Reactive Multiwide", "Solid Reactive Cross", "Solid Reactive Multicross", "Solid Reactive Nexus", "Solid Reactive Multinexus", "Splash", "Multisplash", "Solid Splash", "Solid Multisplash", "Pixel Rain",
    "Pixel Fractal",
];
/// It only shows what a program keeps sending.
const DIRECT: u16 = 1;

const EFFECT: &str = "vialrgb_effect";
/// Setting, position among the values and label.
const LIGHTS: [(&str, usize, &str); 4] = [("vialrgb_brightness", 3, "Brightness"), ("vialrgb_speed", 0, "Speed"), ("vialrgb_hue", 1, "Hue"), ("vialrgb_saturation", 2, "Saturation")];
const TERM: &str = "tap_dance_time_";

pub fn owns(id: &str) -> bool {
    id.starts_with("vialrgb_") || stored(id) && !matches!(id, "tap_dance" | "tap_dance_2")
}

/// Lights stay in RAM; the rest is saved by the firmware.
pub fn stored(id: &str) -> bool {
    id.starts_with("qmk_") || id.starts_with("tap_dance")
}

#[cfg(test)]
impl Vial {
    /// With everything there is.
    pub fn full() -> Self {
        Vial { protocol: LAST, entries: [2; 2], settings: QMK.iter().map(|q| q.qsid).collect(), lights: Some(((0..EFFECTS.len() as u16).collect(), 200)) }
    }
}

/// Refuses to expand beyond `MAX_JSON`.
struct Limited(Vec<u8>);
impl Write for Limited {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.0.len() + b.len() > MAX_JSON {
            return Err(IoError::other("too large"));
        }
        self.0.extend(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn expand(xz: &[u8]) -> Option<Value> {
    let mut out = Limited(vec![]);
    lzma_rs::xz_decompress(&mut &xz[..], &mut out).ok()?;
    serde_json::from_slice(&out.0).ok()
}

fn word(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

impl<I: Io> Via<I> {
    fn vial_ask(&self, req: &[u8]) -> Result<[u8; LEN]> {
        self.blind(&[&[PREFIX], req].concat())
    }

    pub fn open_vial(&mut self) -> Result<()> {
        let r = self.vial_ask(&[ID])?;
        let protocol = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
        if protocol > LAST {
            return Ok(());
        }
        let r = self.vial_ask(&[SIZE])?;
        let size = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
        if size > MAX_XZ {
            return Ok(());
        }
        let mut xz = vec![];
        for page in 0..size.div_ceil(LEN as u32) {
            xz.extend(self.vial_ask(&[&[PAGE][..], &page.to_le_bytes()].concat())?);
        }
        xz.truncate(size as usize);
        // Without a usable definition the user can still import one.
        let definition = expand(&xz).unwrap_or_default();
        self.layout = via_layout::parse(&definition).ok();
        self.builtin = self.layout.is_some();
        let mut vial = Vial { protocol, entries: [0; 2], settings: vec![], lights: None };
        if protocol >= DYNAMIC {
            let r = self.vial_ask(&[ENTRY, 0])?;
            // The UI numbers them from 1.
            vial.entries = [r[0], r[1]].map(|n| if n == UNHANDLED { 0 } else { n });
            vial.settings = self.vial_list(&[PREFIX, QMK_LIST], 0)?;
        }
        if definition["lighting"] == "vialrgb" {
            let r = self.exchange(&[GET, RGB_INFO], 2)?;
            if r[0] != UNHANDLED && word(&r[2..]) == 1 && r[4] > 0 {
                let modes = self.vial_list(&[GET, RGB_LIST], 2)?;
                vial.lights = Some(([0].into_iter().chain(modes).collect(), r[4]));
            }
        }
        self.vial = Some(vial);
        Ok(())
    }

    /// Ascending numbers, requested in parts: each request asks for those after the last one received.
    fn vial_list(&self, req: &[u8], at: usize) -> Result<Vec<u16>> {
        let mut out: Vec<u16> = vec![];
        loop {
            let last = out.last().copied().unwrap_or(0);
            let r = self.blind(&[req, &last.to_le_bytes()].concat())?;
            for b in r[at..].as_chunks::<2>().0 {
                let n = u16::from_le_bytes(*b);
                if n == u16::MAX || n <= out.last().copied().unwrap_or(0) {
                    return Ok(out);
                }
                out.push(n);
            }
        }
    }

    /// Fails if the keyboard ignores macros until it is unlocked.
    pub fn unlocked(&self) -> Result<()> {
        if self.vial.is_some() && self.vial_ask(&[LOCK])?[0] != 1 {
            return Err(Error::Rejected("it is locked: unlock it with the Vial program to change its macros".into()));
        }
        Ok(())
    }

    /// A late answer could pass for the current one. What is going to be written back must come twice in a row.
    fn twice<T: PartialEq>(read: impl Fn() -> Result<T>) -> Result<T> {
        let mut last = read()?;
        for _ in 0..3 {
            let now = read()?;
            if now == last {
                return Ok(now);
            }
            last = now;
        }
        Err(Error::Rejected("unknown response".into()))
    }

    /// An entry that is going to be changed.
    pub fn sure_entry(&self, combo: bool, n: u8) -> Result<[u16; 5]> {
        Self::twice(|| self.entry(combo, n))
    }

    /// Four functions and a time for a tap dance; four keys and a result for a combo.
    pub fn entry(&self, combo: bool, n: u8) -> Result<[u16; 5]> {
        let r = self.vial_ask(&[ENTRY, 1 + 2 * combo as u8, n])?;
        if r[0] != 0 {
            return Err(Error::Rejected("unknown response".into()));
        }
        Ok(std::array::from_fn(|i| word(&r[1 + i * 2..])))
    }

    pub fn set_entry(&self, combo: bool, n: u8, e: &[u16; 5]) -> Result<()> {
        let r = self.vial_ask(&[&[ENTRY, 2 + 2 * combo as u8, n][..], &e.map(u16::to_le_bytes).concat()].concat())?;
        if r[0] != 0 { Err(Error::Rejected("unsupported command".into())) } else { Ok(()) }
    }

    fn qmk(&self, q: &Qmk) -> Result<u32> {
        let r = self.vial_ask(&[&[QMK_GET][..], &q.qsid.to_le_bytes()].concat())?;
        if r[0] != 0 {
            return Err(Error::Rejected("unknown response".into()));
        }
        Ok((0..q.size).fold(0, |n, i| n | (r[1 + i] as u32) << (8 * i)))
    }

    /// Effect, speed, hue, saturation and brightness.
    fn vial_lights(&self) -> Result<(u16, [u8; 4])> {
        let r = self.exchange(&[GET, RGB_MODE], 2)?;
        if r[0] == UNHANDLED { Err(Error::Rejected("unsupported command".into())) } else { Ok((word(&r[2..]), [r[4], r[5], r[6], r[7]])) }
    }

    pub fn read_vial(&mut self, out: &mut Vec<Setting>) -> Result<()> {
        let Some(vial) = &self.vial else { return Ok(()) };
        if let Some((modes, top)) = &vial.lights {
            let (mode, values) = self.vial_lights()?;
            let options = modes.iter().filter(|m| **m != DIRECT).map(|m| opt(*m, EFFECTS.get(*m as usize).map_or_else(|| format!("Effect {m}"), |e| e.to_string()))).collect();
            out.push(Setting { id: EFFECT, group: "Key lights", label: "Effect".into(), kind: Kind::Choice { options }, value: json!(mode), help: "" });
            for (id, at, label) in LIGHTS {
                let max = if at == 3 { *top } else { 255 };
                let (max, unit, value) = if label == "Hue" { (255.0, "", values[at] as f64) } else { (100.0, "%", (values[at] as f64 * 100.0 / max as f64).round().min(100.0)) };
                out.push(Setting { id, group: "Key lights", label: label.into(), kind: Kind::Range { min: 0.0, max, step: 1.0, unit }, value: json!(value), help: "" });
            }
        }
        for n in 0..vial.entries[0] {
            let e = self.entry(false, n)?;
            if e[..4] != [0; 4] {
                out.push(Setting { id: intern(&format!("{TERM}{}", n + 1)), group: "Tap and hold", label: format!("Tap dance {}: time between taps", n + 1), kind: Kind::Range { min: 0.0, max: 10_000.0, step: 10.0, unit: "ms" }, value: json!(e[4]), help: "" });
            }
        }
        for q in QMK.iter().filter(|q| vial.settings.contains(&q.qsid)) {
            let n = self.qmk(q)?;
            let (kind, value) = match q.kind {
                Bit(b) => (Kind::Toggle, json!(n >> b & 1 == 1)),
                Number(max, unit) => (Kind::Range { min: 0.0, max: max as f64, step: 1.0, unit }, json!(n)),
            };
            out.push(Setting { id: q.id, group: q.group, label: q.label.into(), kind, value, help: "" });
        }
        Ok(())
    }

    pub fn write_vial(&mut self, id: &str, v: &Value) -> Result<()> {
        let missing = || invalid("this keyboard does not have that setting");
        let Some(vial) = &self.vial else { return missing() };
        if let Some(n) = id.strip_prefix(TERM) {
            let Some(n) = n.parse::<u8>().ok().filter(|n| (1..=vial.entries[0]).contains(n)) else { return missing() };
            let mut e = self.sure_entry(false, n - 1)?;
            e[4] = number(v, 0.0, 10_000.0)?.round() as u16;
            return self.set_entry(false, n - 1, &e);
        }
        if let Some(q) = QMK.iter().find(|q| q.id == id && vial.settings.contains(&q.qsid)) {
            let n = match q.kind {
                Bit(b) => {
                    let Some(on) = v.as_bool() else { return invalid("expected true or false") };
                    Self::twice(|| self.qmk(q))? & !(1 << b) | (on as u32) << b
                }
                Number(max, _) => number(v, 0.0, max as f64)?.round() as u32,
            };
            let r = self.vial_ask(&[&[QMK_SET][..], &q.qsid.to_le_bytes(), &n.to_le_bytes()[..q.size]].concat())?;
            return if r[0] != 0 { Err(Error::Rejected("unsupported command".into())) } else { Ok(()) };
        }
        let Some((modes, top)) = &vial.lights else { return missing() };
        let (mut mode, mut values) = Self::twice(|| self.vial_lights())?;
        if id == EFFECT {
            let Some(m) = modes.iter().find(|m| **m != DIRECT && v.as_u64() == Some(**m as u64)) else { return invalid("unknown effect") };
            mode = *m;
        } else {
            let Some((_, at, label)) = LIGHTS.iter().find(|l| l.0 == id) else { return missing() };
            values[*at] = match *label {
                "Hue" => number(v, 0.0, 255.0)?.round() as u8,
                _ => (number(v, 0.0, 100.0)? * if *at == 3 { *top } else { 255 } as f64 / 100.0).round() as u8,
            };
        }
        self.exchange(&[&[SET, RGB_MODE][..], &mode.to_le_bytes(), &values].concat(), 2).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// `{"matrix": {"rows": 1, "cols": 2}, "lighting": "vialrgb", "layouts": {"keymap": [["0,0", "0,1", knob 0]]}}`
    fn definition() -> Vec<u8> {
        let json = br#"{"matrix": {"rows": 1, "cols": 2}, "lighting": "vialrgb", "layouts": {"keymap": [["0,0", "0,1", "0,0\n\n\n\n\n\n\n\n\ne"]]}}"#;
        let mut out = vec![];
        lzma_rs::xz_compress(&mut &json[..], &mut out).unwrap();
        out
    }

    struct State {
        definition: Vec<u8>,
        keys: [u16; 4],
        knobs: [u16; 4],
        entries: [[[u16; 5]; 3]; 2],
        qmk: Vec<(u16, u32)>,
        rgb: [u8; 6],
        inbox: Vec<[u8; LEN]>,
        /// Arrives after the next request, ahead of its answer.
        late: Option<[u8; LEN]>,
        locked: bool,
        buffer: [u8; 40],
    }
    /// Fake firmware with two layers, three tap dances and three combos.
    struct Fake(RefCell<State>);
    impl Io for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            let mut r: [u8; LEN] = b[1..].try_into().unwrap();
            let q = r;
            let put = |r: &mut [u8; LEN], at: usize, w: u16| r[at..at + 2].copy_from_slice(&w.to_le_bytes());
            match q {
                [1, ..] => r[2] = 9,
                [0x11, ..] => r[1] = 2,
                [0x0c, ..] => r[1] = 4,
                [0x0d, ..] => r[1..3].copy_from_slice(&[0, 40]),
                [0x0e, _, at, n, ..] => r[4..4 + n as usize].copy_from_slice(&s.buffer[at as usize..][..n as usize]),
                [0x0f, _, at, n, ..] if !s.locked => s.buffer[at as usize..][..n as usize].copy_from_slice(&q[4..4 + n as usize]),
                [0x0f, ..] => {}
                [0x12, _, at, n, ..] => {
                    let bytes: Vec<u8> = s.keys.iter().flat_map(|k| k.to_be_bytes()).collect();
                    r[4..4 + n as usize].copy_from_slice(&bytes[at as usize..][..n as usize]);
                }
                [8, 0x40, ..] => r[2..5].copy_from_slice(&[1, 0, 120]),
                [8, 0x41, ..] => r[2..8].copy_from_slice(&s.rgb),
                [7, 0x41, ..] => s.rgb.copy_from_slice(&q[2..8]),
                [8, 0x42, lo, hi, ..] => {
                    r[2..].fill(0xff);
                    for (i, m) in [1, 2, 6].iter().filter(|m| **m > word(&[lo, hi])).enumerate() {
                        put(&mut r, 2 + i * 2, *m);
                    }
                }
                [PREFIX, 0, ..] => r[..4].copy_from_slice(&[6, 0, 0, 0]),
                [PREFIX, 1, ..] => r[..4].copy_from_slice(&(s.definition.len() as u32).to_le_bytes()),
                [PREFIX, 2, page, ..] => {
                    r = [0; LEN];
                    s.definition.chunks(LEN).nth(page as usize).unwrap().iter().zip(&mut r).for_each(|(a, b)| *b = *a);
                }
                [PREFIX, 3, layer, 0, ..] => {
                    for d in 0..2 {
                        r[d * 2..d * 2 + 2].copy_from_slice(&s.knobs[layer as usize * 2 + d].to_be_bytes());
                    }
                }
                [PREFIX, 4, layer, 0, d, hi, lo, ..] => s.knobs[(layer * 2 + d) as usize] = u16::from_be_bytes([hi, lo]),
                [PREFIX, 5, ..] => r = [!s.locked as u8; LEN],
                [PREFIX, 9, lo, hi, ..] => {
                    r = [0xff; LEN];
                    for (i, (id, _)) in s.qmk.iter().filter(|(id, _)| *id > word(&[lo, hi])).take(16).enumerate() {
                        put(&mut r, i * 2, *id);
                    }
                }
                [PREFIX, 0x0a, lo, hi, ..] => match s.qmk.iter().find(|(id, _)| *id == word(&[lo, hi])) {
                    Some((_, v)) => {
                        r[0] = 0;
                        r[1..5].copy_from_slice(&v.to_le_bytes());
                    }
                    None => r[0] = 1,
                },
                [PREFIX, 0x0b, lo, hi, ..] => {
                    s.qmk.iter_mut().find(|(id, _)| *id == word(&[lo, hi])).unwrap().1 = u32::from_le_bytes([q[4], q[5], q[6], q[7]]);
                    r[0] = 0;
                }
                [PREFIX, 0x0d, 0, ..] => r = [3; LEN],
                [PREFIX, 0x0d, op @ 1..=4, n, ..] => {
                    let e = &mut s.entries[(op as usize - 1) / 2][n as usize];
                    r[0] = 0;
                    for (i, w) in e.iter_mut().enumerate() {
                        if op % 2 == 1 { put(&mut r, 1 + i * 2, *w) } else { *w = word(&q[4 + i * 2..]) }
                    }
                }
                _ => r[0] = UNHANDLED,
            }
            s.inbox.push(r);
            Ok(())
        }
        fn read(&self, ms: i32) -> Result<Option<[u8; LEN]>> {
            let s = &mut *self.0.borrow_mut();
            Ok(s.late.take_if(|_| ms > 0).or_else(|| s.inbox.pop()))
        }
    }

    fn keyboard() -> Via<Fake> {
        let mut entries = [[[0; 5]; 3]; 2];
        entries[0][1] = [4, 0xe0, 0, 0, 200];
        // Seventeen settings: they do not fit in one reply. 99 is unknown to this app.
        let qmk = (1..=16).chain([21, 99]).map(|n| (n, if n == 21 { 0x80 } else { 1 })).collect();
        // Something left over from another program.
        let mut k = Via::new(Fake(RefCell::new(State { definition: definition(), keys: [4, 5, 1, 0x5701], knobs: [0xa9, 0xaa, 1, 1], entries, qmk, rgb: [2, 0, 128, 10, 255, 60], inbox: vec![[9; LEN]], late: None, locked: false, buffer: [0; 40] })), (1, 2), "x".into());
        k.version = 9;
        k.open_vial().unwrap();
        k
    }

    fn value(k: &mut Via<Fake>, id: &str) -> Option<Value> {
        k.read().unwrap().into_iter().find(|s| s.id == id).map(|s| s.value)
    }

    #[test]
    fn reads_everything() {
        let mut k = keyboard();
        let all = k.read().unwrap();
        let ids: Vec<&str> = all.iter().map(|s| s.id).filter(|i| !i.starts_with("qmk_")).collect();
        assert_eq!(ids, ["keymap", "knobs", "tap_dance", "tap_dance_2", "combos", "combos_2", "combos_3", "macros", "macro_memory", EFFECT, "vialrgb_brightness", "vialrgb_speed", "vialrgb_hue", "vialrgb_saturation", "tap_dance_time_2", "protocol"], "no definition to import");
        assert_eq!(value(&mut k, "keymap"), Some(json!({"1": {"n": "00000004", "f": "00010001"}, "2": {"n": "00000005", "f": "00015701"}})));
        assert_eq!(value(&mut k, "knobs"), Some(json!({"1": {"n": "000100a9", "f": "00010001"}, "2": {"n": "000100aa", "f": "00010001"}})));
        assert_eq!(value(&mut k, "tap_dance").unwrap()["2"], json!({"n": "00000004", "f": "000000e0"}));
        let Kind::KeyMap { actions, .. } = &all[0].kind else { panic!() };
        assert!(actions.iter().any(|a| a.label == "Tap dance 3" && a.value == "00015702"), "new keycodes despite the old VIA version");
        assert_eq!([value(&mut k, "qmk_21_7"), value(&mut k, "qmk_4"), value(&mut k, "qmk_22"), value(&mut k, "vialrgb_brightness")], [Some(json!(true)), Some(json!(1)), None, Some(json!(50.0))]);
    }

    #[test]
    fn writes() {
        let mut k = keyboard();
        for (id, v) in [
            ("knobs", json!({"2": {"f": "00000004"}})), ("tap_dance", json!({"3": {"n": "00000004", "f": "00015221"}})), ("tap_dance_2", json!({"3": {"f": "00000005"}})), ("combos_2", json!({"1": {"n": "00000004"}})), ("combos_3", json!({"1": {"n": "00000029"}})),
            ("tap_dance_time_3", json!(170)), ("qmk_21_0", json!(true)), ("qmk_7", json!(9999)), (EFFECT, json!(6)), ("vialrgb_brightness", json!(75)), ("vialrgb_hue", json!(200)),
            ("macros", json!([{"id": 2, "name": "Two", "events": [{"t": "down", "key": 4}, {"t": "wait", "ms": 255}, {"t": "up", "key": 4}]}])),
        ] {
            k.write(id, &v).unwrap();
            let got = value(&mut k, id).unwrap();
            let same = v.as_object().map_or(got == v || got.as_f64() == v.as_f64() && got.is_number(), |o| o.iter().all(|(k, f)| f.as_object().unwrap().iter().all(|(l, c)| got[k][l] == *c)));
            assert!(same, "{id}: {got}");
        }
        let s = k.io.0.borrow();
        assert_eq!((s.knobs, s.entries[0][2], s.entries[1][0]), ([0xa9, 0xaa, 1, 4], [4, 0x5221, 0, 5, 170], [0, 0, 4, 0, 0x29]));
        assert_eq!((s.rgb, s.qmk[16]), ([6, 0, 128, 200, 255, 90], (21, 0x81)));
        assert_eq!(s.buffer[..12], [0, 1, 2, 4, 1, 4, 1, 2, 1, 3, 4, 0]);
    }

    #[test]
    fn a_late_answer_is_not_written_back() {
        let mut k = keyboard();
        let late = Some([0; LEN]);
        k.io.0.borrow_mut().late = late;
        k.write_vial("tap_dance_time_2", &json!(300)).unwrap();
        k.io.0.borrow_mut().late = late;
        k.write_vial("qmk_21_0", &json!(true)).unwrap();
        assert_eq!((k.io.0.borrow().entries[0][1], k.io.0.borrow().qmk[16]), ([4, 0xe0, 0, 0, 300], (21, 0x81)));
        k.io.0.borrow_mut().late = late;
        assert_eq!(k.sure_entry(false, 1).unwrap(), [4, 0xe0, 0, 0, 300]);
    }

    #[test]
    fn refuses() {
        let mut k = keyboard();
        for (id, v) in [("qmk_22", json!(true)), ("qmk_7", json!(10_001)), ("qmk_21_0", json!(1)), (EFFECT, json!(1)), (EFFECT, json!(3)), ("vialrgb_x", json!(1)), ("tap_dance_time_4", json!(1)), ("tap_dance_time_0", json!(1)), ("tap_dance", json!({"4": {"n": "00000004"}})), ("combos_3", json!({"1": {"f": "00000004"}}))] {
            assert!(matches!(k.write(id, &v), Err(Error::Invalid(_))), "{id}");
        }
        k.io.0.borrow_mut().locked = true;
        assert!(matches!(k.write("macros", &json!([])), Err(Error::Rejected(e)) if e.contains("unlock")));
    }

    #[test]
    fn expands_with_a_limit() {
        let mut big = vec![];
        lzma_rs::xz_compress(&mut &vec![b' '; MAX_JSON + 1][..], &mut big).unwrap();
        assert!(expand(&big).is_none() && expand(b"no").is_none() && expand(&[]).is_none());
        assert!(expand(&definition()).is_some());
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut keyboard(), &["keymap"]); // Assigning keys is tried in `via`.
    }
}
