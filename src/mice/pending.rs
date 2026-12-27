// SPDX-FileCopyrightText: 2022 Kim Visscher
// SPDX-FileCopyrightText: 2023 Jing Kai Tan
// SPDX-FileCopyrightText: 2026 Fawaz Alghzawi
// SPDX-FileCopyrightText: 2026 Dkroka94, LuckSide and the libratbag contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Mice that libratbag has in pull requests: Microsoft IntelliMouse, Mionix Castor, Cougar Dualblader and Delux M800.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// Microsoft Classic IntelliMouse, that only has DPI.
    Classic,
    Pro,
    Castor,
    Dualblader,
    /// Whether it goes through the receiver.
    M800(bool),
}
use Variant::*;

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    match v {
        Classic => Ok(vec![known(span("dpi", PERFORMANCE, "DPI", 400, 3200, 200, ""), word(&microsoft::get(d, v, microsoft::DPI + 1, &[], 3)?, 1))]),
        Pro => microsoft::read(d),
        Castor => castor::read(d),
        Dualblader => cougar::read(d),
        M800(radio) => delux::read(d, radio),
    }
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    match v {
        Classic => {
            let [lo, hi] = i.n.to_le_bytes();
            microsoft::put(d, v, microsoft::DPI, &[0, lo, hi])
        }
        Pro => microsoft::write(d, id, i),
        Castor => castor::write(d, id, i),
        Dualblader => cougar::write(d, id, i),
        M800(radio) => delux::write(d, radio, id, i),
    }
}

pub(super) fn fit(v: Variant, n: u16) -> u16 {
    match (v, n) {
        // From 5000 up it goes in steps of 500, and 5500 has no code.
        (M800(_), 5001..5500) => 5000,
        (M800(_), 5500..5750) => 6000,
        (M800(_), 5750..) => round(n, 500),
        _ => n,
    }
}

const RATES: [u16; 4] = [125, 250, 500, 1000];

/// Keys without modifiers, with their number in the last byte.
fn keys() -> impl Iterator<Item = Action> {
    key_actions(0x0200).filter(|a| a.value.starts_with("020000"))
}

mod microsoft {
    use super::*;

    pub const DPI: u8 = 0x96;
    const RATE: u8 = 0x83;
    const COLOR: u8 = 0xb2;
    const LIFT: u8 = 0xb8;
    const BUTTON: u8 = 0x88;
    /// Position in the list and its number in the mouse. The other two cannot change.
    const FREE: [(usize, u8); 2] = [(2, 3), (3, 4)];
    const LEFT: u32 = 1;
    const ACTIONS: [Act; 6] = [
        (0x0900_0104, "Back"), (0x0900_0105, "Forward"), (0x0900_0103, "Middle click"), (0x0900_0204, "DPI shift"), (0x0900_0201, "DPI up"), (0x0900_0202, "DPI down"),
    ];

    pub fn put(d: &Dev, v: Variant, what: u8, data: &[u8]) -> Result<()> {
        let mut b = vec![0x24, what, data.len().max(1) as u8];
        b.extend_from_slice(data);
        d.set(&b, if v == Classic { 0x20 } else { 0x49 })?;
        d.port().pause(50);
        Ok(())
    }

    /// The answer waits in an input report, not in the `feature` one.
    pub fn get(d: &Dev, v: Variant, what: u8, data: &[u8], min: usize) -> Result<Vec<u8>> {
        put(d, v, what, data)?;
        let mut b = [0; 0x29];
        b[0] = 0x27;
        let len = if v == Classic { 0x20 } else { b.len() };
        let n = d.port().input(&mut b[..len])?.min(len);
        d.port().pause(50);
        if n < 4 + min || b[1] != what || (b[3] as usize) < min {
            return rejected("response to another command");
        }
        Ok(b[4..4 + min].to_vec())
    }

    fn codes(d: &Dev) -> Result<[Vec<u32>; 1]> {
        let mut all = vec![LEFT, 2, 0, 0];
        for (at, n) in FREE {
            let r = get(d, Pro, BUTTON + 1, &[n], 5)?;
            if r[0] != n {
                return rejected("response from another button");
            }
            all[at] = u32::from_be_bytes([r[1], r[2], r[3], r[4]]);
        }
        Ok([all])
    }

    pub fn read(d: &Dev) -> Result<Vec<Setting>> {
        let ask = |what, min| get(d, Pro, what, &[], min);
        let hz = ask(RATE + 1, 1)?[0];
        Ok(vec![
            known(rate(&[125, 500, 1000]), match hz { 0 => 1000, 1 => 500, 2 => 125, _ => 0 }),
            known(span("dpi", PERFORMANCE, "DPI", 200, 16000, 50, ""), word(&ask(DPI + 1, 2)?, 0)),
            known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: vec![opt(0, "2 mm"), opt(1, "3 mm")] }, ""), ask(LIFT - 2, 1)?[0]),
            with(effect("light", "Effect", &[STATIC]), json!({"effect": "static", "colors": [hex(&ask(COLOR + 1, 3)?)]})),
            buttons(&["", "", "Wheel", "Back"], actions(&ACTIONS), ALONE, NO_COMBO, &codes(d)?),
        ])
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        match id {
            "rate" => put(d, Pro, RATE, &[match i.n { 125 => 2, 500 => 1, _ => 0 }]),
            "dpi" => put(d, Pro, DPI, &i.n.to_le_bytes()),
            "lod" => put(d, Pro, LIFT, &[i.n as u8]),
            "light" => put(d, Pro, COLOR, &i.color),
            BUTTONS => {
                remap(&mut codes(d)?, i, LEFT)?;
                for (_, at, code) in &i.buttons {
                    let Some(n) = FREE.iter().find(|f| f.0 == *at) else { return invalid("unknown button") };
                    let [a, b, c, e] = code.to_be_bytes();
                    put(d, Pro, BUTTON, &[n.1, a, b, c, e])?;
                }
                Ok(())
            }
            _ => invalid("unknown setting"),
        }
    }
}

mod castor {
    use super::*;

    const LEN: usize = 1041;
    const DPI_AT: [usize; 3] = [68, 77, 98];
    /// Color and mode. Only the first two have a light, and the mode of the first counts for both.
    const LIGHTS: [usize; 6] = [39, 43, 49, 53, 57, 61];
    const ZONES: [Zone; 2] = [("light_wheel", "Wheel"), ("light_logo", "Logo")];
    const LEFT: u32 = 0x0001_0000;
    const ACTIONS: [Act; 14] = [
        (LEFT, "Left click"), (0x0002_0000, "Right click"), (0x0004_0000, "Middle click"), (0x0008_0000, "Back"), (0x0010_0000, "Forward"), (0x0101_0000, "Scroll up"), (0x01ff_0000, "Scroll down"), (0x09f1_0000, "Cycle DPI"),
        (0x09f0_0000, "DPI up"), (0x09f2_0000, "DPI down"), (0x08f1_0000, "Cycle profile"), (0x08f0_0000, "Next profile"), (0x08f2_0000, "Previous profile"), (0xff00_0000, "Disabled"),
    ];

    fn command(d: &Dev, what: u8, p: u8) -> Result<()> {
        d.set(&[0x60, what, 0, 0, 0, p], 64)?;
        d.port().pause(50);
        Ok(())
    }

    fn block(d: &Dev, p: u8) -> Result<Vec<u8>> {
        command(d, 7, p)?;
        let b = d.get(0x61, LEN, LEN)?;
        // For some seconds after being plugged in it answers with zeros, that must never be stored.
        let sound = |at: usize| (100..=10000).contains(&word(&b, at));
        if b[34] != 8 || b[102] != 3 || !DPI_AT.iter().all(|at| sound(*at) && sound(at + 2)) {
            return Err(Error::Offline);
        }
        Ok(b)
    }

    /// The last byte of a key is its number.
    fn code(b: &[u8]) -> u32 {
        if b[0] == 2 { 0x0200_0000 | b[1] as u32 } else { (b[0] as u32) << 24 | (b[1] as u32) << 16 }
    }

    fn codes(b: &[u8]) -> [Vec<u32>; 1] {
        [(0..6).map(|i| code(&b[117 + 7 * i..])).collect()]
    }

    pub fn read(d: &Dev) -> Result<Vec<Setting>> {
        let (p, chosen) = d.heard.get();
        let mut s = vec![Setting { help: "The mouse does not say which one it is using: choose one to use it and see its settings.", ..nth("profile", PROFILE, "Active profile", 5) }];
        if !chosen {
            return Ok(s);
        }
        s[0].value = json!(p + 1);
        let b = block(d, p)?;
        s.push(known(rate(&RATES), 1000u16.checked_div(b[37] as u16).unwrap_or(0)));
        s.extend((0..3).map(|i| known(stage(i, 400, 9150, STEP), word(&b, DPI_AT[i]))));
        s.push(known(span("lod", PERFORMANCE, "Lift-off distance", 1, 31, 1, ""), b[86]));
        s.push(known(span("angle_snap", PERFORMANCE, "Angle snapping", 0, 15, 1, ""), b[88]));
        s.push(known(unread("rotation", PERFORMANCE, "Sensor rotation", Kind::Range { min: -30.0, max: 30.0, step: 1.0, unit: "" }, ""), b[104] as i8));
        s.extend((0..2).map(|i| with(effect(ZONES[i].0, ZONES[i].1, &[STATIC]), json!({"effect": "static", "colors": [hex(&b[LIGHTS[i]..LIGHTS[i] + 3])]}))));
        let mode = b[LIGHTS[0] + 3];
        let kinds = ["Always on", "Blinking", "Pulse", "Breathing"];
        s.push(known(unread("light_mode", LIGHT, "Mode", Kind::Choice { options: kinds.iter().zip(1..).map(|(l, n)| opt(n, *l)).collect() }, ""), mode & 15));
        s.push(with(unread("light_rainbow", LIGHT, "Rainbow", Kind::Toggle, ""), mode >> 4 == 1));
        let mut o = actions(&ACTIONS);
        o.extend(keys());
        s.push(buttons(&["Left", "Right", "Wheel", "Forward", "Back", "DPI button"], o, ALONE, NO_COMBO, &codes(&b)));
        Ok(s)
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        let n = i.n as u8;
        if id == "profile" {
            command(d, 4, n - 1)?;
            d.heard.set((n - 1, true));
            return Ok(());
        }
        let (p, true) = d.heard.get() else { return invalid("unknown profile") };
        let mut b = block(d, p)?;
        match id {
            "rate" => b[37] = (1000 / i.n) as u8,
            "lod" => b[86] = n,
            "angle_snap" => b[88] = n,
            "rotation" => b[104] = n,
            "light_mode" => for at in LIGHTS { b[at + 3] = b[at + 3] & 0xf0 | n },
            "light_rainbow" => for at in LIGHTS { b[at + 3] = b[at + 3] & 15 | n << 4 },
            BUTTONS => {
                remap(&mut codes(&b), i, LEFT)?;
                for (_, at, code) in &i.buttons {
                    let [kind, what, _, key] = code.to_be_bytes();
                    b[117 + 7 * at..119 + 7 * at].copy_from_slice(&[kind, if kind == 2 { key } else { what }]);
                }
            }
            _ => match (place(&DPI[..3], id), ZONES.iter().position(|z| z.0 == id)) {
                (Some(at), _) => {
                    let at = DPI_AT[at];
                    let y = vertical(word(&b, at), word(&b, at + 2), i.n);
                    b[at..at + 2].copy_from_slice(&i.n.to_le_bytes());
                    b[at + 2..at + 4].copy_from_slice(&y.to_le_bytes());
                }
                (_, Some(z)) => b[LIGHTS[z]..LIGHTS[z] + 3].copy_from_slice(&i.color),
                _ => return invalid("unknown setting"),
            },
        }
        (b[0], b[1], b[5], b[6], b[16]) = (0x61, 8, p, 0, p);
        d.set(&b, LEN)?;
        d.port().pause(50);
        d.set(&[0x61, 8, 0, 0, 0, p, 1], LEN)?;
        d.port().pause(50);
        // Puts it into use, and that profile with it.
        command(d, 4, p)
    }

    const STEP: u16 = 50;
}

mod cougar {
    use super::*;

    const LEN: usize = 2053;
    const HZ: [(u16, u8); 5] = [(125, 8), (250, 4), (500, 2), (1000, 1), (2000, 0)];
    const COUNT: usize = 14;
    /// Where the buttons start, five bytes each, counting the four of the header.
    const MAP: usize = 4 + 0x41;
    const LEFT: u32 = 0x0101_0000;
    const ACTIONS: [Act; 9] = [
        (LEFT, "Left click"), (0x0102_0000, "Right click"), (0x0104_0000, "Middle click"), (0x0108_0000, "Back"), (0x0110_0000, "Forward"), (0, "Scroll up"), (0x0001_0000, "Scroll down"), (0x0b00_0000, "Cycle DPI"), (0xff00_0000, "Disabled"),
    ];
    /// It stands for what is not known, which is kept.
    const OTHER: u32 = u32::MAX;

    fn block(d: &Dev) -> Result<Vec<u8>> {
        d.set(&[0x0c, 0xc4, 0x0c], 5)?;
        d.port().pause(250);
        let mut b = d.get(5, LEN, LEN - 1)?;
        if b[1] != 0xb0 {
            return rejected("the configuration did not arrive complete");
        }
        // Erased, it is not one to be stored.
        if b[4..].iter().all(|x| *x == b[4]) {
            return rejected("configuration of unknown format");
        }
        b.resize(LEN, 0);
        Ok(b)
    }

    fn codes(b: &[u8]) -> [Vec<u32>; 1] {
        let code = |r: &[u8; 5]| match *r {
            [2, 0, key, 0, 0] => 0x0200_0000 | key as u32,
            [2, ..] => OTHER,
            [kind, what, 0, 0, 0] => (kind as u32) << 24 | (what as u32) << 16,
            _ => OTHER,
        };
        [b[MAP..].as_chunks::<5>().0[..COUNT].iter().map(code).collect()]
    }

    pub fn read(d: &Dev) -> Result<Vec<Setting>> {
        let b = block(d)?;
        let mut o = actions(&ACTIONS);
        o.extend(keys());
        Ok(vec![known(rate(&HZ.map(|r| r.0)), HZ.iter().find(|r| r.1 == b[4]).map_or(0, |r| r.0)), buttons(&NAMES[..COUNT], o, ALONE, NO_COMBO, &codes(&b))])
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        let mut b = block(d)?;
        match (id, HZ.iter().find(|r| r.0 == i.n)) {
            ("rate", Some(r)) => b[4] = r.1,
            (BUTTONS, _) => {
                remap(&mut codes(&b), i, LEFT)?;
                for (_, at, code) in &i.buttons {
                    let [kind, what, _, key] = code.to_be_bytes();
                    b[MAP + 5 * at..MAP + 5 * (at + 1)].copy_from_slice(&[kind, what, key, 0, 0]);
                }
            }
            _ => return invalid("unknown setting"),
        }
        (b[1], b[2]) = (0, 0);
        b[3] = b[4..].iter().fold(0u8, |s, x| s.wrapping_add(*x)).wrapping_neg();
        d.set(&b, LEN)?;
        d.port().pause(350);
        // Puts what was stored into use.
        d.set(&[0x0c, 0xc4], LEN)?;
        d.port().pause(400);
        Ok(())
    }
}

mod delux {
    use super::*;

    const FIRMWARE: &[u8] = b"2800";
    const EFFECTS: [(EffectOpt, u8); 4] = [(OFF, 0), (STATIC, 2), (BREATHING_PLAIN, 3), (SPECTRUM_PLAIN, 5)];

    fn query(d: &Dev, cmd: u8) -> Result<Vec<u8>> {
        d.set(&[5, cmd], 8)?;
        let r = d.get(5, 8, 6)?;
        if r[1] == cmd { Ok(r) } else { rejected("response to another command") }
    }

    /// The receiver has to be told each time to pass on what follows.
    fn link(d: &Dev, radio: bool) -> Result<()> {
        if radio && query(d, 0x80)?[2] != 1 {
            return Err(Error::Offline);
        }
        d.port().pause(30);
        Ok(())
    }

    fn block(d: &Dev, radio: bool) -> Result<Vec<u8>> {
        link(d, radio)?;
        if query(d, 1)?[2..6] != *FIRMWARE {
            return rejected("untested firmware");
        }
        d.set(&[5, if radio { 0x21 } else { 0x11 }], 8)?;
        d.port().pause(30);
        let b = d.get(8, 520, 150)?;
        // Sensor and polling rate.
        if b.len() > 160 || b[9] != 0x0b || !(1..=4).contains(&(b[10] & 15)) {
            return rejected("configuration of unknown size");
        }
        Ok(b)
    }

    fn stages(b: &[u8]) -> usize {
        (b[11] as usize & 15).min(5)
    }

    pub fn read(d: &Dev, radio: bool) -> Result<Vec<Setting>> {
        let b = block(d, radio)?;
        let mut s = vec![known(rate(&RATES), RATES[(b[10] & 15) as usize - 1]), known(nth("dpi_stage", STAGES, "Active stage", stages(&b) as u8), b[11] >> 4)];
        s.extend((0..stages(&b)).map(|i| {
            let code = word(&b, 13 + 2 * i).min(99);
            known(stage(i, 100, 10000, 100), if code <= 50 { code * 100 } else { (code - 39) * 500 })
        }));
        let v = EFFECTS.iter().find(|e| e.1 == b[69]).map_or(Value::Null, |(e, _)| if e.colors == 0 { json!({"effect": e.value, "colors": []}) } else { json!({"effect": e.value, "colors": [hex(&b[73..76])]}) });
        s.push(known(effect("light", "Effect", &EFFECTS.map(|e| e.0)), v));
        Ok(s)
    }

    pub fn write(d: &Dev, radio: bool, id: &str, i: &Input) -> Result<()> {
        let mut b = block(d, radio)?;
        match id {
            "rate" => b[10] = b[10] & 0xf0 | (RATES.iter().position(|r| *r == i.n).unwrap_or(3) as u8 + 1),
            "dpi_stage" => b[11] = b[11] & 15 | (i.n as u8) << 4,
            "light" => {
                let Some((e, n)) = EFFECTS.iter().find(|e| e.0.value == i.effect) else { return invalid("unknown effect") };
                b[69] = *n;
                if e.colors > 0 {
                    b[73..76].copy_from_slice(&i.color);
                }
            }
            _ => match place(&DPI, id) {
                Some(at) if at < stages(&b) => {
                    let n = fit(M800(radio), i.n);
                    b[13 + 2 * at..15 + 2 * at].copy_from_slice(&if n <= 5000 { n / 100 } else { 39 + n / 500 }.to_le_bytes());
                }
                _ => return invalid("unknown setting"),
            },
        }
        (b[0], b[1], b[3]) = (8, if radio { 0x21 } else { 0x11 }, 146);
        link(d, radio)?;
        d.set(&b, 520)?;
        // Refreshes the light; the rest is already stored.
        let _ = query(d, 0x90);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, Test, ok, val};

    /// They keep what they are sent, and say it when asked.
    #[test]
    fn everything_comes_back() {
        use crate::fuzz::contract;
        for v in [Classic, Pro] {
            let all = if v == Classic { vec![(0x96, vec![0, 0x40, 6])] } else { vec![(0x83, vec![1]), (0x96, vec![0x5e, 1]), (0xb8, vec![1]), (0xb2, vec![255, 128, 0]), (3, vec![3, 9, 0, 1, 3]), (4, vec![4, 9, 0, 1, 4])] };
            let sim = Sim::new(all, |all: &mut Vec<(u8, Vec<u8>)>, sent| {
                let (what, data) = (sent[1], &sent[3..3 + sent[2] as usize]);
                let ask = matches!(what, 0x97 | 0x84 | 0xb6 | 0xb3 | 0x89);
                let key = match what {
                    0x88 | 0x89 => data[0],
                    // The lift-off distance is read with another number.
                    0xb6 => 0xb8,
                    _ if ask => what - 1,
                    _ => what,
                };
                let now = &mut all.iter_mut().find(|r| r.0 == key).unwrap().1;
                if ask {
                    return vec![[&[0x27, what, 2, now.len() as u8], &now[..], &[0; 32]].concat()];
                }
                now.copy_from_slice(data);
                vec![]
            });
            contract(sim.mouse(Proto::Pending(v)).driver(), &[]);
        }
        let sim = Sim::new(vec![profile(); 5], |all, sent| match (sent[0], sent[1], sent.len()) {
            (0x60, 7, _) => vec![all[sent[5] as usize].clone()],
            (0x61, 8, 1041) if sent[6] == 0 => {
                all[sent[5] as usize][2..].copy_from_slice(&sent[2..]);
                vec![]
            }
            _ => vec![],
        });
        contract(sim.mouse(Proto::Pending(Castor)).driver(), &[]);
        let mut b = vec![0; 2053];
        (b[0], b[4]) = (5, 1);
        for (i, r) in b[0x45..].chunks_mut(5).take(14).enumerate() {
            r[..2].copy_from_slice(&[1, 1 << (i % 5)]);
        }
        let sim = Sim::new(b, |b, sent| match *sent {
            [0x0c, 0xc4, 0x0c, ..] => {
                let mut r = b[..2052].to_vec();
                r[1] = 0xb0;
                vec![r]
            }
            [5, ..] => {
                assert_eq!(sent[3], sent[4..].iter().fold(0u8, |s, x| s.wrapping_sub(*x)));
                b.copy_from_slice(sent);
                vec![]
            }
            _ => vec![],
        });
        contract(sim.mouse(Proto::Pending(Dualblader)).driver(), &[]);
        let mut c = vec![0; 154];
        (c[0], c[9], c[10], c[11], c[69]) = (8, 0x0b, 4, 0x25, 2);
        for (i, n) in [8, 16, 50, 51, 59].into_iter().enumerate() {
            c[13 + 2 * i] = n;
        }
        for radio in [false, true] {
            let sim = Sim::new(c.clone(), |c, sent| match *sent {
                [5, 1, ..] => vec![b"\x05\x012800\0\0".to_vec()],
                [5, 0x11 | 0x21, ..] => vec![c.clone()],
                [5, what, ..] => vec![vec![5, what, 1, 0, 0, 0, 0, 0]],
                _ => {
                    assert_eq!((sent.len(), sent[3]), (520, 146));
                    c.copy_from_slice(&sent[..154]);
                    vec![]
                }
            });
            contract(sim.mouse(Proto::Pending(M800(radio))).driver(), &[]);
        }
    }

    #[test]
    fn intellimouse() {
        let r = |what: u8, data: &[u8]| [&[0x27, what, 2, data.len() as u8], data, &[0; 32]].concat();
        let t = Test::new(Proto::Pending(Classic), [&r(0x97, &[0, 0x40, 6])]);
        assert_eq!(val(&t, "dpi"), json!(1600));
        ok(&t, "dpi", json!(800), &[(&[0x24, 0x96, 3, 0, 0x20, 3], 0x20)]);
        t.refuses("dpi", json!(900), 0x20);

        // The answer to 0x89 is from a capture, and the DPI values too.
        let (wheel, back) = (r(0x89, &[3, 9, 0, 1, 3]), r(0x89, &[4, 9, 0, 1, 4]));
        let all = [&r(0x84, &[1])[..], &r(0x97, &[0x5e, 1]), &r(0xb6, &[1]), &r(0xb3, &[255, 128, 0]), &wheel, &back];
        let t = Test::new(Proto::Pending(Pro), all);
        for (id, v) in [("rate", json!(500)), ("dpi", json!(350)), ("lod", json!(1)), ("light", json!({"effect": "static", "colors": ["#ff8000"]}))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        assert_eq!(val(&t, "buttons"), json!({"3": {"n": "09000103"}, "4": {"n": "09000104"}}));
        ok(&t, "dpi", json!(16000), &[(&[0x24, 0x96, 2, 0x80, 0x3e], 0x49)]);
        ok(&t, "rate", json!(125), &[(&[0x24, 0x83, 1, 2], 0x49)]);
        ok(&t, "lod", json!(0), &[(&[0x24, 0xb8, 1], 0x49)]);
        ok(&t, "light", json!({"effect": "static", "colors": ["#010203"]}), &[(&[0x24, 0xb2, 3, 1, 2, 3], 0x49)]);
        t.replies([&wheel, &back]);
        ok(&t, "buttons", json!({"4": {"n": "09000204"}}), &[(&[0x24, 0x89, 1, 3], 0x49), (&[0x24, 0x89, 1, 4], 0x49), (&[0x24, 0x88, 5, 4, 9, 0, 2, 4], 0x49)]);
        // One of a program of its own, that is not known, is left alone.
        let own = r(0x89, &[4, 7, 0, 0x28, 0]);
        let t = Test::new(Proto::Pending(Pro), [all[0], all[1], all[2], all[3], &wheel, &own]);
        t.refuses("buttons", json!({"4": {"n": "09000104"}}), 0x49);
    }

    fn profile() -> Vec<u8> {
        let mut b = vec![0; 1041];
        (b[1], b[34], b[37], b[66], b[86], b[102], b[104]) = (1, 8, 1, 2, 12, 3, 0xe2);
        for (at, n) in [(68, 850u16), (70, 3200), (77, 1600), (79, 1600), (98, 5000), (100, 5000)] {
            b[at..at + 2].copy_from_slice(&n.to_le_bytes());
        }
        for at in [39, 43, 49, 53, 57, 61] {
            b[at..at + 4].copy_from_slice(&[0xc9, 0xff, 0, 0x14]);
        }
        for (i, e) in [[0, 1], [0, 2], [0, 4], [0, 0x10], [3, 9], [9, 0xf1]].iter().enumerate() {
            b[117 + 7 * i..119 + 7 * i].copy_from_slice(e);
            b[123 + 7 * i] = 15;
        }
        b
    }

    #[test]
    fn mionix() {
        let b = profile();
        let t = Test::new(Proto::Pending(Castor), []);
        // Until one is chosen nothing is known.
        assert!(val(&t, "profile").is_null() && !t.has("rate"));
        ok(&t, "profile", json!(3), &[(&[0x60, 4, 0, 0, 0, 2], 64)]);
        t.replies([&b]);
        let s = t.again();
        let val = |id: &str| s.iter().find(|s| s.id == id).unwrap().value.clone();
        for (id, v) in [("profile", json!(3)), ("rate", json!(1000)), ("dpi_1", json!(850)), ("lod", json!(12)), ("angle_snap", json!(0)), ("rotation", json!(-30)), ("light_mode", json!(4)), ("light_rainbow", json!(true)), ("light_logo", json!({"effect": "static", "colors": ["#c9ff00"]}))] {
            assert_eq!(val(id), v, "{id}");
        }
        assert_eq!(val("buttons")["6"]["n"], "09f10000");
        let check = |id: &str, v: Value, edit: &dyn Fn(&mut Vec<u8>)| {
            let mut want = b.clone();
            (want[0], want[1], want[5], want[16]) = (0x61, 8, 2, 2);
            edit(&mut want);
            t.replies([&b]);
            ok(&t, id, v, &[(&[0x60, 7, 0, 0, 0, 2], 64), (&want, 1041), (&[0x61, 8, 0, 0, 0, 2, 1], 1041), (&[0x60, 4, 0, 0, 0, 2], 64)]);
        };
        check("rate", json!(125), &|w| w[37] = 8);
        // The other axis was set apart.
        check("dpi_1", json!(400), &|w| w[68..70].copy_from_slice(&[0x90, 1]));
        check("dpi_2", json!(400), &|w| w[77..81].copy_from_slice(&[0x90, 1, 0x90, 1]));
        check("rotation", json!(-15), &|w| w[104] = 0xf1);
        check("light_rainbow", json!(false), &|w| for at in [39, 43, 49, 53, 57, 61] { w[at + 3] = 4 });
        check("light_mode", json!(1), &|w| for at in [39, 43, 49, 53, 57, 61] { w[at + 3] = 0x11 });
        check("light_wheel", json!({"effect": "static", "colors": ["#010203"]}), &|w| w[39..42].copy_from_slice(&[1, 2, 3]));
        check("buttons", json!({"4": {"n": "0200001a"}}), &|w| w[138..140].copy_from_slice(&[2, 0x1a]));
        // A macro is kept, and the zeros of the first seconds are not stored.
        t.refuses("buttons", json!({"5": {"n": "ff000000"}}), 1041);
        t.replies([&[0; 1041]]);
        t.refuses("rate", json!(500), 1041);
    }

    #[test]
    fn dualblader() {
        let mut b = vec![0; 2053];
        (b[0], b[1], b[4]) = (5, 0xb0, 1);
        for (i, r) in [[1, 1, 0, 0, 0], [1, 2, 0, 0, 0], [2, 0, 4, 0, 0], [3, 0, 0, 0, 1], [0xff, 0, 0, 0, 0], [0, 1, 0, 0, 0]].iter().enumerate() {
            b[0x45 + 5 * i..0x4a + 5 * i].copy_from_slice(r);
        }
        let t = Test::new(Proto::Pending(Dualblader), [&b[..2052]]);
        assert_eq!(val(&t, "rate"), json!(1000));
        let m = val(&t, "buttons");
        assert_eq!([&m["1"]["n"], &m["3"]["n"], &m["4"]["n"], &m["6"]["n"]], ["01010000", "02000004", "ffffffff", "00010000"]);
        let check = |id: &str, v: Value, edit: &dyn Fn(&mut Vec<u8>)| {
            let mut want = b.clone();
            want[1] = 0;
            edit(&mut want);
            want[3] = (256 - want[4..].iter().map(|x| *x as u32).sum::<u32>() % 256) as u8;
            t.replies([&b]);
            ok(&t, id, v, &[(&[0x0c, 0xc4, 0x0c], 5), (&want, 2053), (&[0x0c, 0xc4], 2053)]);
        };
        check("rate", json!(2000), &|w| w[4] = 0);
        check("buttons", json!({"2": {"n": "0200001a"}, "5": {"n": "0b000000"}}), &|w| {
            w[0x4a..0x4f].copy_from_slice(&[2, 0, 0x1a, 0, 0]);
            w[0x59] = 0x0b;
        });
        t.refuses("buttons", json!({"4": {"n": "01010000"}}), 2053);
        t.replies([&[5; 2053]]);
        t.refuses("rate", json!(500), 2053);
    }

    #[test]
    fn m800() {
        let mut c = vec![0; 154];
        (c[0], c[1], c[9], c[10], c[11], c[69]) = (8, 0x11, 0x0b, 4, 0x25, 2);
        for (i, n) in [8, 16, 50, 51, 59].into_iter().enumerate() {
            c[13 + 2 * i] = n;
        }
        c[73..76].copy_from_slice(&[255, 128, 0]);
        let (v, air) = (&b"\x05\x012800\0\0"[..], &[5, 0x80, 1, 0, 0, 0, 0, 0][..]);
        let t = Test::new(Proto::Pending(M800(false)), [v, &c]);
        for (id, v) in [("rate", json!(1000)), ("dpi_stage", json!(2)), ("dpi_1", json!(800)), ("dpi_3", json!(5000)), ("dpi_4", json!(6000)), ("dpi_5", json!(10000)), ("light", json!({"effect": "static", "colors": ["#ff8000"]}))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        let mut want = c.clone();
        (want[3], want[13]) = (146, 55);
        t.replies([v, &c]);
        ok(&t, "dpi_1", json!(8000), &[(&[5, 1], 8), (&[5, 0x11], 8), (&want, 520), (&[5, 0x90], 8)]);
        assert_eq!([5000, 5400, 5500, 5700, 5800, 9900].map(|n| fit(M800(false), n)), [5000, 5000, 6000, 6000, 6000, 10000]);

        let t = Test::new(Proto::Pending(M800(true)), [air, v, &c]);
        let mut want = c.clone();
        (want[1], want[3], want[69]) = (0x21, 146, 5);
        t.replies([air, v, &c, air]);
        ok(&t, "light", json!({"effect": "spectrum", "colors": []}), &[(&[5, 0x80], 8), (&[5, 1], 8), (&[5, 0x21], 8), (&[5, 0x80], 8), (&want, 520), (&[5, 0x90], 8)]);
        // Switched off, and another firmware.
        t.replies([&[5, 0x80, 0, 0, 0, 0, 0, 0], v, &c]);
        t.refuses("rate", json!(500), 520);
        t.replies([air, b"\x05\x01V102\0\0", &c]);
        t.refuses("rate", json!(500), 520);
    }
}
