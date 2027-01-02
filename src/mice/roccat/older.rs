// SPDX-FileCopyrightText: 2010-2019 Stefan Achatz
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! ROCCAT Savu, Kova, Pyra, Nyth and Kiro, per roccat-tools.
//! They store the same as the Kone, each one in its own place: a table says where.

use super::{aimo::{COMBO, FIRST, LEFT as CLICK}, *};

pub struct Table {
    /// Settings block, up to its sum and whole.
    sum: usize,
    len: usize,
    /// Length of the report with the active profile, if there are several.
    profile: Option<usize>,
    /// What asks for each block, and whether it is said when it is ready.
    asks: [u8; 2],
    waits: bool,
    ms: u64,
    /// Stages in use, one bit each.
    on: usize,
    dpi: Dpi,
    active: usize,
    rate: Option<usize>,
    light: Light,
    buttons: Buttons,
}

enum Dpi {
    /// Where the one in use is repeated, and the code of each.
    Fixed(&'static [usize], &'static [(u8, u16)]),
    /// Where the first stage is, bytes of each, value of a unit and limits.
    Stages(usize, usize, u16, [u16; 3]),
}

enum Light {
    Blocks(Lights),
    Savu,
    /// One byte turns it on and the next one makes it pulse. Its color has no name in the source.
    Switch(usize),
}

struct Buttons {
    /// Its own block, if it has one, and whether it ends with a sum.
    block: Option<(usize, bool)>,
    first: usize,
    /// One byte is only the function; three, also a key.
    size: usize,
    names: &'static [&'static str],
    layers: &'static [&'static str],
}

const LIT: Lights = Lights {
    status: 14, on: 0x33, off: 0x30, flow: 15, mode: 16, speed: 17, colors: (23, -4), count: 2, flows: &["No movement", "Color cycle"], modes: &KOVA,
    help: "The first color is for the wheel and the second for the strip.",
};

pub static SAVU: Table = Table {
    sum: 14, len: 16, profile: Some(3), asks: [0x80, 0x90], waits: true, ms: 300, on: 6, dpi: Dpi::Fixed(&[7], &[(0, 400), (1, 800), (2, 1600), (3, 4000)]), active: 7, rate: Some(8), light: Light::Savu,
    buttons: Buttons { block: Some((47, true)), first: 3, size: 3, names: &["Left", "Right", "Wheel", "Forward", "Back", "Scroll up", "Scroll down"], layers: LAYERS },
};
pub static KOVA_PLUS: Table = Table {
    sum: 14, len: 16, profile: Some(3), asks: [0x10, 0x20], waits: false, ms: 110, on: 6, dpi: Dpi::Fixed(&[7], &[(1, 400), (2, 800), (4, 1600), (7, 3200)]), active: 7, rate: Some(8), light: Light::Switch(9),
    buttons: Buttons {
        block: Some((23, true)), first: 3, size: 1, layers: LAYERS,
        names: &["Left", "Right", "Wheel", "Forward, left side", "Back, left side", "Forward, right side", "Back, right side", "Scroll up", "Scroll down"],
    },
};
pub static PYRA: Table = Table {
    sum: 11, len: 13, profile: Some(3), asks: [0x10, 0x20], waits: false, ms: 110, on: 0, dpi: Dpi::Fixed(&[6, 7], &[(1, 400), (2, 800), (4, 1600)]), active: 6, rate: None, light: Light::Switch(8),
    // The two sides come after the other buttons and what those do with Easy-Shift.
    buttons: Buttons { block: Some((19, true)), first: 3, size: 1, names: &["Left", "Right", "Wheel", "Scroll up", "Scroll down", "", "", "", "", "", "Left side", "Right side"], layers: ALONE },
};
pub static KOVA_2016: Table = Table {
    sum: 26, len: 28, profile: Some(4), asks: [0x80, 0x90], waits: true, ms: 150, on: 6, dpi: Dpi::Stages(7, 1, 50, [250, 7000, 50]), active: 12, rate: Some(13), light: Light::Blocks(LIT),
    buttons: Buttons {
        block: Some((75, false)), first: 3, size: 3, layers: LAYERS,
        names: &[
            "Left", "Right", "Wheel", "Smart Cast, left side", "Forward, left side", "Back, left side", "Smart Cast, right side", "Forward, right side", "Back, right side", "Top button", "Scroll up", "Scroll down",
        ],
    },
};
pub static NYTH: Table = Table {
    sum: 31, len: 33, profile: Some(4), asks: [0x80, 0x90], waits: true, ms: 150, on: 6, dpi: Dpi::Stages(7, 2, 1, [200, 12000, 10]), active: 17, rate: Some(18),
    light: Light::Blocks(Lights {
        status: 19, flow: 20, mode: 21, speed: 22, colors: (24, 4), flows: &["No movement", "All together", "Up", "Down"], modes: &NYTH_MODES,
        help: "The first color is for the logo and the second for the base.", ..LIT
    }),
    buttons: Buttons {
        block: Some((123, false)), first: 3, size: 3, layers: LAYERS,
        names: &[
            "Left", "Right", "Wheel", "Scroll up", "Scroll down", "Top button", "Fin left", "Fin right", "Side 1", "Side 2", "Side 3", "Side 4", "Side 5", "Side 6", "Side 7", "Side 8", "Side 9", "Side 10", "Side 11", "Side 12",
        ],
    },
};
pub static KIRO: Table = Table {
    sum: 50, len: 65, profile: None, asks: [0; 2], waits: true, ms: 150, on: 3, dpi: Dpi::Stages(4, 1, 50, [250, 4000, 50]), active: 9, rate: Some(10),
    light: Light::Blocks(Lights { status: 11, on: 5, off: 4, flow: 12, mode: 13, speed: 14, colors: (16, 4), count: 1, modes: &[NONE, FIXED, BLINK, BREATH], help: "", ..LIT }),
    buttons: Buttons {
        block: None, first: 20, size: 3, layers: ALONE,
        names: &["Left", "Right", "Wheel", "Forward, left side", "Back, left side", "Forward, right side", "Back, right side", "Top button", "Scroll up", "Scroll down"],
    },
};
const NYTH_MODES: [Mode; 5] = {
    let [off, fixed, blink, breathing] = KOVA;
    [off, fixed, blink, breathing, (fx("heartbeat", "Heartbeat", 2, true, false), 4)]
};

/// By the bits that say it is lit, that it pulses and that it goes through the colors.
const SAVU_MODES: [Mode; 4] = [NONE, FIXED, (BREATHING_PLAIN, 3), (SPECTRUM_PLAIN, 5)];
const SAVU_MASK: usize = 9;
/// Before the color, its place in a palette.
const OWN_COLOR: u8 = 0x10;
const SWITCH: [EffectOpt; 3] = [OFF, fx("static", "Static", 0, false, false), fx("breathing", "Breathing", 0, false, false)];

impl PartialEq for Table {
    fn eq(&self, other: &Table) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Table {
    #[cfg(test)]
    pub(crate) fn offers(&self) -> Vec<&'static str> {
        vec![if self.profile.is_some() { "profile" } else { "" }, if self.rate.is_some() { "rate" } else { "" }, if matches!(self.dpi, Dpi::Fixed(..)) { "dpi" } else { "dpi_1" }, "light buttons"]
    }

    fn get(&self, d: &Dev, id: u8) -> Result<Vec<u8>> {
        let p = self.profile.map(|len| active(d, len)).transpose()?;
        if let Some(p) = p {
            d.set(&[4, p, self.asks[id as usize - 6]], 3)?;
            if self.waits {
                ready(d, 3, 10, self.ms)?;
            }
        }
        let (len, sum) = if id == 6 { (self.len, Some(self.sum)) } else { self.buttons.block.map_or((0, None), |(len, sum)| (len, sum.then_some(len - 2))) };
        let b = d.get(id, len, len)?;
        let size = sum.map_or(len, |s| s + 2);
        if b[1] as usize != size || p.is_some_and(|p| b[2] != p) || sum.is_some_and(|s| b[s..s + 2] != super::sum(&b[..s + 2])) {
            return rejected("the configuration did not arrive complete");
        }
        Ok(b)
    }

    fn put(&self, d: &Dev, mut b: Vec<u8>) -> Result<()> {
        let size = b[1] as usize;
        if b[0] == 6 || self.buttons.block.is_some_and(|b| b.1) {
            let s = sum(&b[..size]);
            b[size - 2..size].copy_from_slice(&s);
        }
        d.set(&b, b.len())?;
        ready(d, 3, 10, self.ms)
    }

    fn map(&self, d: &Dev) -> Result<Vec<u8>> {
        self.get(d, if self.buttons.block.is_some() { 7 } else { 6 })
    }

    fn codes(&self, b: &[u8]) -> Vec<Vec<u32>> {
        let m = &self.buttons;
        let one = |i: usize| match b[m.first + i * m.size..][..m.size] {
            [f, mods, key] => FIRST.code(&[f, mods, key]),
            ref f => (f[0] as u32) << 24,
        };
        (0..m.layers.len()).map(|l| (0..m.names.len()).map(|i| one(l * m.names.len() + i)).collect()).collect()
    }

    fn actions(&self) -> Vec<Action> {
        let old = self.buttons.block.is_some_and(|b| b.1);
        let mut o = actions(&ACTIONS.iter().filter(|a| match a.0 {
            6 => old,
            26 => old && self.rate.is_some(),
            16..=18 | 65 => self.profile.is_some(),
            _ => true,
        }).map(|a| (a.0 << 24, a.1)).collect::<Vec<_>>());
        if !old {
            o.extend(actions(&[(0, "Disabled")]));
        }
        if self.buttons.size == 3 {
            o.extend(FIRST.keys());
        }
        o
    }
}

pub fn read(d: &Dev, t: &Table) -> Result<Vec<Setting>> {
    let b = t.get(d, 6)?;
    let mut s = vec![];
    if t.profile.is_some() {
        s.push(profile(5, b[2] + 1));
    }
    if let Some(at) = t.rate {
        s.push(known(rate(&RATES), RATES.get((b[at] & 0x0f) as usize).copied().unwrap_or(0)));
    }
    match &t.dpi {
        Dpi::Fixed(at, all) => {
            let now = all.iter().find(|a| at.iter().all(|at| b[*at] == a.0)).map_or(0, |a| a.1);
            s.push(known(unread("dpi", PERFORMANCE, "DPI", Kind::Choice { options: all.iter().map(|a| opt(a.1, a.1.to_string())).collect() }, ""), now));
        }
        Dpi::Stages(at, size, unit, [min, max, step]) => {
            let on: Vec<usize> = (0..SLOTS).filter(|i| b[t.on] & (1 << i) != 0).collect();
            s.push(known(unread("dpi_stage", STAGES, "Active stage", Kind::Choice { options: on.iter().map(|i| opt(i + 1, (i + 1).to_string())).collect() }, ""), b[t.active] as u16 + 1));
            let raw = |i: usize| if *size == 2 { word(&b, at + 2 * i) } else { b[at + i] as u16 };
            s.extend(on.into_iter().map(|i| known(stage(i, *min, *max, *step), raw(i).saturating_mul(*unit))));
        }
    }
    match &t.light {
        Light::Blocks(l) => light_read(l, &b, &mut s),
        Light::Savu => {
            let lit = b[SAVU_MASK] & 7;
            let now = SAVU_MODES.iter().find(|m| m.1 == if lit & 1 == 0 { 0 } else { lit }).map_or(Value::Null, |(e, _)| match e.colors {
                0 => json!({"effect": e.value, "colors": []}),
                _ if b[10] == OWN_COLOR => json!({"effect": e.value, "colors": [hex(&b[11..14])]}),
                _ => Value::Null,
            });
            s.push(known(effect("light", "Effect", &SAVU_MODES.map(|m| m.0)), now));
        }
        Light::Switch(at) => {
            let now = match b[*at..at + 2] {
                [0, _] => 0,
                [1, kind @ (0 | 1)] => 1 + kind as usize,
                _ => SWITCH.len(),
            };
            s.push(known(effect("light", "Effect", &SWITCH), SWITCH.get(now).map_or(Value::Null, |e| json!({"effect": e.value, "colors": []}))));
        }
    }
    let map = if t.buttons.block.is_some() { t.map(d)? } else { b };
    s.push(buttons(t.buttons.names, t.actions(), t.buttons.layers, if t.buttons.size == 3 { COMBO } else { NO_COMBO }, &t.codes(&map)));
    Ok(s)
}

pub fn write(d: &Dev, t: &Table, id: &str, i: &Input) -> Result<()> {
    if let Some(len) = t.profile.filter(|_| id == "profile") {
        let mut b = vec![5, len as u8, i.n as u8 - 1];
        if len == 4 {
            // How many profiles there are.
            b.push(d.get(5, 4, 4)?[3]);
        }
        d.set(&b, len)?;
        return ready(d, 3, 10, t.ms);
    }
    if id == BUTTONS {
        let mut b = t.map(d)?;
        remap(&mut t.codes(&b), i, CLICK)?;
        let m = &t.buttons;
        for (layer, at, code) in &i.buttons {
            let to = m.first + m.size * (m.names.len() * layer + at);
            b[to..to + m.size].copy_from_slice(&FIRST.raw(*code)?[..m.size]);
        }
        return t.put(d, b);
    }
    let mut b = t.get(d, 6)?;
    match (id, &t.dpi, &t.light) {
        ("rate", ..) => {
            let (Some(at), Some(n)) = (t.rate, RATES.iter().position(|r| *r == i.n)) else { return invalid("unknown rate") };
            b[at] = b[at] & 0xf0 | n as u8;
        }
        ("dpi", Dpi::Fixed(at, all), _) => {
            let Some((n, a)) = all.iter().enumerate().find(|a| a.1.1 == i.n) else { return invalid("unknown value") };
            at.iter().for_each(|at| b[*at] = a.0);
            if t.on != 0 {
                b[t.on] |= 1 << n;
            }
        }
        ("dpi_stage", Dpi::Stages(..), _) => b[t.active] = i.n as u8 - 1,
        ("light", _, Light::Savu) => {
            let Some((e, lit)) = SAVU_MODES.iter().find(|m| m.0.value == i.effect) else { return invalid("unknown effect") };
            b[SAVU_MASK] = b[SAVU_MASK] & !7 | lit;
            if e.colors == 1 {
                b[10] = OWN_COLOR;
                b[11..14].copy_from_slice(&i.color);
            }
        }
        ("light", _, Light::Switch(at)) => match SWITCH.iter().position(|e| e.value == i.effect) {
            Some(0) => b[*at] = 0,
            Some(n) => b[*at..at + 2].copy_from_slice(&[1, n as u8 - 1]),
            None => return invalid("unknown effect"),
        },
        ("light" | "light_flow", _, Light::Blocks(l)) => light_write(l, &mut b, id, i)?,
        (_, Dpi::Stages(at, size, unit, _), _) => {
            let Some(n) = place(&DPI[..SLOTS], id) else { return invalid("unknown setting") };
            b[at + size * n..][..*size].copy_from_slice(&(i.n / unit).to_le_bytes()[..*size]);
        }
        _ => return invalid("unknown setting"),
    }
    t.put(d, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Test, ok, val};

    const OK: &[u8] = &[4, 1, 0];
    const FIRST_OF_4: &[u8] = &[5, 4, 0, 5];
    const FIRST_OF_3: &[u8] = &[5, 3, 0];

    fn sealed(mut b: Vec<u8>) -> Vec<u8> {
        let (s, n) = (sum(&b), b.len());
        b[n - 2..].copy_from_slice(&s);
        b
    }

    /// The default blocks of the source.
    #[test]
    fn nyth_and_kova() {
        let b = [
            6, 0x21, 0, 0, 6, 6, 0x1f, 0x20, 3, 0x40, 6, 0x80, 0x0c, 0, 0x19, 0xe0, 0x2e, 0, 3, 3, 1, 3, 2, 1, 0, 0x64, 0xfa, 1, 0, 0x64, 0xfa, 0x64, 5,
        ];
        // Its sum is of other values.
        let b = sealed(b.to_vec());
        let mut m = vec![7, 0x7b, 0, 1, 0, 0, 2, 0, 0, 3, 0, 0, 0x0d, 0, 0, 0x0e, 0, 0, 0x41, 0, 0, 9, 0, 0, 0x0a, 0, 0, 5, 0, 0x1e];
        m.resize(123, 0);
        m[87..90].copy_from_slice(&[5, 2, 0x1e]);
        let t = Test::new(Proto::Roccat(Older(&NYTH)), [FIRST_OF_4, OK, &b, FIRST_OF_4, OK, &m]);
        for (id, v) in [("profile", json!(1)), ("rate", json!(1000)), ("dpi_stage", json!(1)), ("dpi_1", json!(800)), ("dpi_5", json!(12000)), ("light_flow", json!(1)), ("light", json!({"effect": "breathing", "colors": ["#0064fa", "#0064fa"], "speed": 2}))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        let now = val(&t, BUTTONS);
        assert_eq!((&now["6"]["n"], &now["9"]), (&json!("41000000"), &json!({"n": "0500001e", "f": "0500021e"})));
        let mut want = b.clone();
        want[9] = 0x4a;
        t.replies([FIRST_OF_4, OK, &b, OK]);
        ok(&t, "dpi_2", json!(1610), &[(&[4, 0, 0x80], 3), (&sealed(want), 33)]);
        t.replies([FIRST_OF_4, OK]);
        ok(&t, "profile", json!(3), &[(&[5, 4, 2, 5], 4)]);

        let b = [6, 0x1c, 0, 0, 6, 0xff, 0x1f, 8, 0x10, 0x20, 0x46, 0x8c, 1, 3, 3, 1, 3, 2, 0, 5, 0x90, 0xfe, 0, 5, 0x90, 0xfe, 0x83, 5];
        let mut m = vec![7, 0x4b, 0, 1, 0, 0, 2, 0, 0];
        m.resize(75, 0);
        let t = Test::new(Proto::Roccat(Older(&KOVA_2016)), [FIRST_OF_4, OK, &b, FIRST_OF_4, OK, &m]);
        for (id, v) in [("dpi_1", json!(400)), ("dpi_5", json!(7000)), ("dpi_stage", json!(2)), ("light", json!({"effect": "breathing", "colors": ["#0590fe", "#0590fe"], "speed": 2}))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        let mut want = b.to_vec();
        (want[14], want[16]) = (0x33, 1);
        want[23..26].copy_from_slice(&[1, 2, 3]);
        want[19..22].copy_from_slice(&[4, 5, 6]);
        t.replies([FIRST_OF_4, OK, &b, OK]);
        ok(&t, "light", json!({"effect": "static", "colors": ["#010203", "#040506"]}), &[(&[4, 0, 0x80], 3), (&sealed(want), 28)]);
        let mut want = m.clone();
        want[12..15].copy_from_slice(&[5, 4, 6]);
        t.replies([FIRST_OF_4, OK, &m, OK]);
        ok(&t, BUTTONS, json!({"4": {"n": "05000106"}}), &[(&[4, 0, 0x90], 3), (&want, 75)]);
        let mut bad = b;
        bad[7] ^= 1;
        t.replies([FIRST_OF_4, OK, &bad, OK]);
        t.refuses("dpi_2", json!(1600), 28);
    }

    #[test]
    fn kiro() {
        let mut b = vec![
            6, 0x34, 6, 0x1f, 8, 0x10, 0x20, 0x30, 0x50, 1, 0x33, 1, 0, 3, 2, 0x0d, 0, 0, 0, 0, 1, 0, 0, 2, 0, 0, 3, 0, 0, 7, 0, 0, 8, 0, 0, 0x64, 0, 0, 0x65, 0, 0, 0x14, 0, 0, 0x0d, 0, 0, 0x0e, 0, 0, 0x6b, 2,
        ];
        b.resize(65, 0);
        let t = Test::new(Proto::Roccat(Older(&KIRO)), [&b]);
        for (id, v) in [("rate", json!(1000)), ("dpi_5", json!(4000)), ("light", json!({"effect": "breathing", "colors": ["#000000"], "speed": 2}))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        assert_eq!((t.has("profile"), &val(&t, BUTTONS)["8"]["n"]), (false, &json!("14000000")));
        let seal = |mut b: Vec<u8>| {
            let s = sum(&b[..52]);
            b[50..52].copy_from_slice(&s);
            b
        };
        for (id, v, edit) in [
            ("rate", json!(500), &[(10, 0x32)][..]),
            ("light", json!({"effect": "static", "colors": ["#010203"]}), &[(11, 5), (13, 1), (15, 0), (16, 1), (17, 2), (18, 3)]),
            (BUTTONS, json!({"8": {"n": "27000000"}}), &[(41, 0x27)]),
        ] {
            let mut want = b.clone();
            edit.iter().for_each(|(at, v)| want[*at] = *v);
            t.replies([&b, OK]);
            ok(&t, id, v, &[(&seal(want), 65)]);
        }
    }

    #[test]
    fn savu_kova_plus_and_pyra() {
        let b = sealed(vec![6, 16, 0, 0, 6, 6, 3, 1, 3, 3, 0x10, 1, 2, 3, 0, 0]);
        let mut m = vec![7, 47, 0, 1, 0, 0, 2, 0, 0];
        m.resize(47, 0);
        let m = sealed(m);
        let t = Test::new(Proto::Roccat(Older(&SAVU)), [FIRST_OF_3, OK, &b, FIRST_OF_3, OK, &m]);
        for (id, v) in [("dpi", json!(800)), ("rate", json!(1000)), ("light", json!({"effect": "breathing", "colors": ["#010203"]}))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        for (id, v, edit) in [("dpi", json!(4000), [(6, 0x0b), (7, 3)]), ("light", json!({"effect": "spectrum"}), [(9, 5), (9, 5)])] {
            let mut want = b.clone();
            edit.iter().for_each(|(at, v)| want[*at] = *v);
            t.replies([FIRST_OF_3, OK, &b, OK]);
            ok(&t, id, v, &[(&[4, 0, 0x80], 3), (&sealed(want), 16)]);
        }

        // These two do not say when a block is ready to be read.
        let b = sealed(vec![6, 16, 0, 0, 6, 6, 0x0f, 7, 3, 1, 0, 2, 3, 0, 0, 0]);
        let mut m = vec![7, 23, 0, 1, 2, 3];
        m.resize(23, 0x22);
        let m = sealed(m);
        let t = Test::new(Proto::Roccat(Older(&KOVA_PLUS)), [FIRST_OF_3, &b, FIRST_OF_3, &m]);
        assert_eq!((val(&t, "dpi"), val(&t, "light")), (json!(3200), json!({"effect": "static", "colors": []})));
        let mut want = m.clone();
        (want[7], want[12]) = (0x41, 0x23);
        t.replies([FIRST_OF_3, &m, OK]);
        ok(&t, BUTTONS, json!({"5": {"n": "41000000"}, "1": {"f": "23000000"}}), &[(&[4, 0, 0x20], 3), (&sealed(want), 23)]);

        let b = sealed(vec![6, 13, 0, 1, 6, 6, 2, 2, 1, 1, 0, 0, 0]);
        let mut m = vec![7, 19, 0, 1, 2, 3];
        m.resize(19, 0);
        m[13] = 8;
        let m = sealed(m);
        let t = Test::new(Proto::Roccat(Older(&PYRA)), [FIRST_OF_3, &b, FIRST_OF_3, &m]);
        assert_eq!((val(&t, "dpi"), val(&t, "light"), &val(&t, BUTTONS)["11"]["n"]), (json!(800), json!({"effect": "breathing", "colors": []}), &json!("08000000")));
        let mut want = b.clone();
        (want[6], want[7]) = (4, 4);
        t.replies([FIRST_OF_3, &b, OK]);
        ok(&t, "dpi", json!(1600), &[(&[4, 0, 0x10], 3), (&sealed(want), 13)]);
    }
}
