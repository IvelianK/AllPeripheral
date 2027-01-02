// SPDX-FileCopyrightText: 2015-2016 Red Hat, Inc.
// SPDX-FileCopyrightText: 2020 Pipat Saengow
// SPDX-FileCopyrightText: 2022-2024 libratbag contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Etekcity Scroll Alpha, G.Skill MX-780, Mars Gaming MM4 and Nubwo X7. From libratbag.

use super::*;

#[derive(Clone, Copy)]
pub enum Variant {
    Etekcity,
    GSkill,
    MarsGaming,
    Nubwo,
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    match v {
        Variant::Etekcity => etekcity::read(d),
        Variant::GSkill => gskill::read(d),
        Variant::MarsGaming => mars::read(d),
        Variant::Nubwo => Ok(nubwo::read()),
    }
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    match v {
        Variant::Etekcity => etekcity::write(d, id, i),
        Variant::GSkill => gskill::write(d, id, i),
        Variant::MarsGaming => mars::write(d, id, i),
        Variant::Nubwo => nubwo::write(d, id, i),
    }
}

const STEP: u16 = 50;

mod etekcity {
    use super::*;

    const STAGES_N: usize = 6;
    const BUTTONS_N: usize = 11;
    const RATES: [u16; 4] = [125, 250, 500, 1000];
    const LEFT: u32 = 1;
    const ACTIONS: [Act; 25] = [
        (LEFT, "Left click"), (2, "Right click"), (3, "Middle click"), (4, "Double click"), (7, "Back"), (8, "Forward"), (9, "Scroll up"), (10, "Scroll down"), (11, "Scroll left"), (12, "Scroll right"),
        (13, "Cycle DPI"), (14, "DPI up"), (15, "DPI down"), (18, "Cycle profile"), (19, "Next profile"), (20, "Previous profile"), (26, "Previous track"), (27, "Next track"), (28, "Play/pause"),
        (29, "Stop"), (30, "Mute"), (31, "Volume up"), (32, "Volume down"), (33, "Calculator"), (6, "Disabled"),
    ];

    fn active(d: &Dev) -> Result<u8> {
        match d.get(5, 3, 3)?[2] {
            p @ 0..=4 => Ok(p),
            _ => rejected("unknown profile"),
        }
    }

    fn select(d: &Dev, p: u8, what: u8) -> Result<()> {
        d.set(&[4, p, what], 3)?;
        d.port().pause(100);
        Ok(())
    }

    /// Settings (report 6) or buttons (report 7) of a profile.
    fn block(d: &Dev, p: u8, id: u8) -> Result<Vec<u8>> {
        let (what, len) = if id == 6 { (0x10, 40) } else { (0x20, 50) };
        select(d, p, what)?;
        let b = d.get(id, len, len)?;
        d.port().pause(10);
        if b[2] == p { Ok(b) } else { rejected("response from another profile") }
    }

    fn store(d: &Dev, p: u8, b: &[u8]) -> Result<()> {
        select(d, p, if b[0] == 6 { 0x10 } else { 0x20 })?;
        d.set(b, b.len())?;
        d.port().pause(100);
        Ok(())
    }

    fn slot(button: usize) -> usize {
        3 + 3 * if button < 8 { button } else { button + 5 }
    }

    pub fn read(d: &Dev) -> Result<Vec<Setting>> {
        let p = active(d)?;
        let (c, m) = (block(d, p, 6)?, block(d, p, 7)?);
        let hz = RATES.get(c[26] as usize).map_or("Unknown".into(), |r| format!("{r} Hz"));
        let mut s = vec![profile(5, p + 1), info("rate", "Polling rate", hz)];
        s.extend((0..STAGES_N).filter(|i| c[5] >> i & 1 != 0).map(|i| known(stage(i, STEP, 8200, STEP), c[6 + i] as u16 * STEP)));
        s.push(buttons(&NAMES[..BUTTONS_N], actions(&ACTIONS), ALONE, NO_COMBO, &[(0..BUTTONS_N).map(|i| m[slot(i)] as u32).collect()]));
        Ok(s)
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        if id == "profile" {
            d.set(&[5, 3, i.n as u8 - 1], 3)?;
            d.port().pause(100);
            return Ok(());
        }
        let p = active(d)?;
        if let Some(at) = place(&DPI[..STAGES_N], id) {
            let mut c = block(d, p, 6)?;
            (c[3], c[4]) = (0x0a, 0x0a);
            c[6 + at] = (i.n / STEP) as u8;
            c[12 + at] = c[6 + at];
            return store(d, p, &c);
        }
        if id != BUTTONS {
            return invalid("unknown setting");
        }
        let mut m = block(d, p, 7)?;
        remap(&mut [(0..BUTTONS_N).map(|b| m[slot(b)] as u32).collect()], i, LEFT)?;
        for (_, at, code) in &i.buttons {
            m[slot(*at)] = *code as u8;
        }
        store(d, p, &m)
    }
}

mod gskill {
    use super::*;

    const LEN: usize = 644;
    const RATES: [u16; 4] = [1000, 500, 250, 125];

    fn send(d: &Dev, data: &[u8]) -> Result<()> {
        d.set(&[&[0x0c, 0xc4], data].concat(), 9)
    }

    fn command(d: &Dev, data: &[u8]) -> Result<Vec<u8>> {
        send(d, data)?;
        for _ in 0..10 {
            d.port().pause(20);
            let r = d.get(0, 9, 4)?;
            match r[1] {
                0xb0 | 0 => return Ok(r),
                0xb1 => {}
                _ => return rejected("command not completed"),
            }
        }
        rejected("the mouse is still busy")
    }

    /// Two's complement of the data sum.
    fn sum(b: &[u8]) -> u8 {
        b[4..].iter().fold(0u8, |s, x| s.wrapping_add(*x)).wrapping_neg()
    }

    fn block(d: &Dev, p: u8) -> Result<Vec<u8>> {
        for _ in 0..3 {
            // Asking how this one went spoils the reading.
            send(d, &[0x0c, p, 0])?;
            d.port().pause(100);
            let b = d.get(5, LEN, LEN)?;
            // Sometimes it sends another profile.
            if b[2] == p && b[3] == sum(&b) {
                return Ok(b);
            }
        }
        rejected("the configuration did not arrive complete")
    }

    fn active(d: &Dev) -> Result<(u8, u8)> {
        let n = command(d, &[0x12, 0, 1])?[3];
        let p = command(d, &[7, 0, 1])?[3];
        if (1..=5).contains(&n) && p < n { Ok((n, p)) } else { rejected("unknown profile") }
    }

    pub fn read(d: &Dev) -> Result<Vec<Setting>> {
        let (n, p) = active(d)?;
        let b = block(d, p)?;
        let stages = ((b[7] >> 4) as usize).min(5);
        let mut s = vec![profile(n, p + 1), known(rate(&RATES), 1000 / ((b[4] & 15) as u16 + 1))];
        s.push(known(nth("dpi_stage", STAGES, "Active stage", stages as u8), (b[7] & 15) + 1));
        s.extend((0..stages).map(|i| known(stage(i, 100, 8200, STEP), b[8 + 2 * i] as u16 * STEP)));
        Ok(s)
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        if id == "profile" {
            return command(d, &[7, i.n as u8 - 1, 0]).map(drop);
        }
        let (_, p) = active(d)?;
        let mut b = block(d, p)?;
        match id {
            "rate" => b[4] = b[4] & 0xf0 | (1000 / i.n - 1) as u8,
            "dpi_stage" => b[7] = b[7] & 0xf0 | (i.n as u8 - 1),
            _ => match place(&DPI[..5], id) {
                Some(at) => b[8 + 2 * at..10 + 2 * at].fill((i.n / STEP) as u8),
                None => return invalid("unknown setting"),
            },
        }
        b[3] = sum(&b);
        send(d, &[0x0c, p, 1])?;
        d.port().pause(200);
        d.set(&b, LEN)?;
        // Puts what was stored into use.
        command(d, &[0]).map(drop)
    }
}

mod mars {
    use super::*;

    const RATES: [u16; 4] = [125, 250, 500, 1000];
    const SLOTS: [&str; 19] = [
        "Left", "Right", "Wheel", "Side 1", "Side 2", "Side 3", "Fire button", "DPI down", "DPI up", NAMES[9], "Side 4", "Side 5", "Side 6", "Side 7", "Side 8", "Side 9", "Side 10", "Side 11", "Side 12",
    ];
    const LEFT: u32 = 0x0100_0000;
    const COMBO: &str = "0f00";
    /// Function and three data bytes.
    const ACTIONS: [Act; 10] = [
        (LEFT, "Left click"), (0x0200_0000, "Right click"), (0x0300_0000, "Middle click"), (0x0400_0000, "Back"), (0x0500_0000, "Forward"), (0x0800_0000, "Cycle DPI"), (0x0900_0000, "DPI down"), (0x0a00_0000, "DPI up"),
        (0x0d00_0000, "Cycle profile"), (0x0e00_0000, "Disabled"),
    ];
    const LIGHTS: [EffectOpt; 2] = [STATIC, BREATHING];

    fn request(d: &Dev, kind: u8, what: u8, p: u8, len: u8, data: &[u8]) -> Result<()> {
        let mut c = vec![2, kind, what, p, len, 0, 0xfa, 0xfa];
        c.extend_from_slice(data);
        d.set(&c, 16)
    }

    fn block(d: &Dev, what: u8, p: u8, len: u8, id: u8, size: usize) -> Result<Vec<u8>> {
        request(d, 3, what, p, len, &[])?;
        let b = d.get(id, size, size)?;
        if b[2] == what { Ok(b) } else { rejected("response to another command") }
    }

    fn active(d: &Dev) -> Result<u8> {
        request(d, 3, 0x43, 0, 1, &[])?;
        match d.get(2, 16, 16)?[8] {
            p @ 0..=4 => Ok(p),
            _ => rejected("unknown profile"),
        }
    }

    fn stages(b: &[u8]) -> usize {
        (b[8] as usize).min(6)
    }

    fn store(d: &Dev, mut b: Vec<u8>) -> Result<()> {
        (b[1], b[6], b[7]) = (2, 0xfa, 0xfa);
        d.set(&b, b.len())
    }

    /// A single key and a combination use different numbers and mean the same. In the code, modifiers go in the third byte.
    fn code(b: &[u8; 4]) -> u32 {
        u32::from_be_bytes(match *b {
            [0x0f, mods, key, 0] => [0x0f, 0, mods, key],
            [0x10, 0, key, 0] => [0x0f, 0, 0, key],
            b => b,
        })
    }

    fn raw(code: u32) -> [u8; 4] {
        match code.to_be_bytes() {
            [0x0f, 0, mods, key] => [0x0f, mods, key, 0],
            b => b,
        }
    }

    fn codes(m: &[u8]) -> [Vec<u32>; 1] {
        [m[9..].as_chunks::<4>().0.iter().take((m[8] as usize).min(SLOTS.len())).map(code).collect()]
    }

    pub fn read(d: &Dev) -> Result<Vec<Setting>> {
        let p = active(d)?;
        request(d, 3, 0x48 | p, 0, 1, &[])?;
        let ms = d.get(2, 16, 16)?[8];
        let c = block(d, 0x4f, p, 0x2a, 3, 64)?;
        let l = block(d, 0xf1, p, 6, 4, 16)?;
        let m = block(d, 0x90, p, 0x4d, 4, 1024)?;
        let mut s = vec![profile(5, p + 1), known(rate(&RATES), 1000u16.checked_div(ms as u16).unwrap_or(0))];
        s.push(known(nth("dpi_stage", STAGES, "Active stage", stages(&c) as u8), c[9] as u16 + 1));
        s.extend((0..stages(&c)).map(|i| known(stage(i, 50, 16400, STEP), word(&c, 11 + 8 * i).saturating_mul(STEP))));
        let color = hex(&[255 - l[8], 255 - l[9], 255 - l[10]]);
        s.push(with(effect("light", "Effect", &LIGHTS), match l[12] {
            0 | 10.. => json!({"effect": "static", "colors": [color]}),
            n => json!({"effect": "breathing", "colors": [color], "speed": match n { 1..=2 => 3, 3..=5 => 2, _ => 1 }}),
        }));
        s.push(known(span("brightness", LIGHT, "Brightness", 0, 3, 1, ""), l[11]));
        let now = codes(&m);
        let mut o = actions(&ACTIONS);
        o.extend(key_actions(0x0f00));
        s.push(buttons(&SLOTS[..now[0].len()], o, ALONE, COMBO, &now));
        Ok(s)
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        let n = i.n as u8;
        if id == "profile" {
            return request(d, 2, 0x43, 0, 1, &[n - 1]);
        }
        let p = active(d)?;
        if id == "rate" {
            return request(d, 2, 0x48 | p, 0, 1, &[(1000 / i.n) as u8]);
        }
        if id == BUTTONS {
            let mut m = block(d, 0x90, p, 0x4d, 4, 1024)?;
            remap(&mut codes(&m), i, LEFT)?;
            for (_, at, code) in &i.buttons {
                m[9 + 4 * at..13 + 4 * at].copy_from_slice(&raw(*code));
            }
            return store(d, m);
        }
        if matches!(id, "light" | "brightness") {
            let mut l = block(d, 0xf1, p, 6, 4, 16)?;
            if id == "light" {
                let [r, g, b] = i.color;
                // Each unit is two seconds; 10 means no breathing.
                l[8..11].copy_from_slice(&[255 - r, 255 - g, 255 - b]);
                l[12] = if i.effect == "breathing" { pace(i, [6, 3, 1]) } else { 10 };
            } else {
                l[11] = n;
            }
            let data = [l[8], l[9], l[10], l[11], l[12]];
            // What is shown right now is sent apart from what is stored.
            let mut now = vec![2, 4];
            now.extend_from_slice(&data);
            now.push(1);
            d.set(&now, 16)?;
            return request(d, 2, 0xf1, p, 6, &data);
        }
        let mut c = block(d, 0x4f, p, 0x2a, 3, 64)?;
        match (id, place(&DPI, id)) {
            ("dpi_stage", _) => c[9] = n - 1,
            (_, Some(at)) if at < stages(&c) => {
                let [a, b] = (i.n / STEP).to_le_bytes();
                // The first one puts the stage in use.
                c[10 + 8 * at..15 + 8 * at].copy_from_slice(&[1, a, b, a, b]);
            }
            _ => return invalid("unknown setting"),
        }
        store(d, c)
    }
}

mod nubwo {
    use super::*;

    /// Rate and its code.
    const RATES: [(u16, u8); 5] = [(125, 8), (250, 4), (333, 3), (500, 2), (1000, 1)];
    const DPIS: [(u16, u8); 5] = [(1000, 4), (2000, 3), (3000, 2), (5000, 1), (15000, 0)];
    const EFFECTS: [(EffectOpt, u8); 6] = [
        (OFF, 0), (STATIC, 1), (BREATHING, 2), (fx("shift", "Color shift", 0, true, false), 3), (SPECTRUM, 4), (fx("marquee", "Marquee", 0, true, false), 5),
    ];

    pub fn read() -> Vec<Setting> {
        let hz: Vec<u16> = RATES.iter().map(|r| r.0).collect();
        let dpi = Kind::Choice { options: DPIS.iter().map(|n| opt(n.0, n.0.to_string())).collect() };
        let mut s = vec![unread("dpi", PERFORMANCE, "DPI", dpi, ""), rate(&hz)];
        s.extend(light_settings(WHOLE, &EFFECTS.map(|e| e.0), true));
        s
    }

    pub fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
        let pick = |list: &[(u16, u8)], what: u8| match list.iter().find(|n| n.0 == i.n) {
            Some(n) => d.set(&[2, 6, 0xbb, 0xaa, what, 0, 1, 0, n.1], 16),
            None => invalid("unknown value"),
        };
        match id {
            "rate" => pick(&RATES, 0x28),
            "dpi" => pick(&DPIS, 0x32),
            _ => d.light(WHOLE, id, i, |_, i, bright| {
                let mode = EFFECTS.iter().find(|e| e.0.value == i.effect).map_or(0, |e| e.1);
                let [r, g, b] = i.color;
                d.set(&[3, 6, 0xbb, 0xaa, 0x2a, 0, 0x0a, 0, r, g, b, mode, 0, scale(bright, 3).max(1), pace(i, [5, 3, 1])], 64)
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Test, ok, val};

    #[test]
    fn scroll_alpha() {
        let now: &[u8] = &[5, 3, 1];
        let mut c = vec![0; 40];
        (c[0], c[2], c[5], c[6], c[12], c[26]) = (6, 1, 0x1f, 16, 16, 3);
        let mut m = vec![0; 50];
        (m[0], m[2], m[3], m[6], m[42]) = (7, 1, 1, 2, 13);
        let t = Test::new(Proto::Other(Variant::Etekcity), [now, &c, &m]);
        assert_eq!((val(&t, "dpi_1"), val(&t, "profile"), val(&t, "rate")), (json!(800), json!(2), json!("1000 Hz")));
        assert_eq!(val(&t, "buttons")["9"]["n"], "0000000d");
        // The sixth stage is not in use.
        assert!(t.has("dpi_5") && !t.has("dpi_6"));
        let mut want = c.clone();
        (want[3], want[4], want[7], want[13]) = (10, 10, 32, 32);
        t.replies([now, &c]);
        ok(&t, "dpi_2", json!(1600), &[(&[4, 1, 0x10], 3), (&[4, 1, 0x10], 3), (&want, 40)]);
        let mut want = m.clone();
        want[6] = 30;
        t.replies([now, &m]);
        ok(&t, "buttons", json!({"2": {"n": "0000001e"}}), &[(&[4, 1, 0x20], 3), (&[4, 1, 0x20], 3), (&want, 50)]);
        ok(&t, "profile", json!(5), &[(&[5, 3, 4], 3)]);
        // Another profile answers.
        m[2] = 0;
        t.replies([now, &m]);
        t.refuses("buttons", json!({"2": {"n": "0000001e"}}), 50);
    }

    #[test]
    fn mx780() {
        let mut b = vec![0; 644];
        (b[0], b[2], b[4], b[7], b[8], b[9], b[10], b[11]) = (5, 1, 0x50, 0x21, 16, 16, 32, 32);
        b[3] = b[4..].iter().fold(0u8, |s, x| s.wrapping_sub(*x));
        let (count, active, done): (&[u8], &[u8], &[u8]) = (&[0, 0xb0, 0, 3], &[0, 0xb0, 0, 1], &[0, 0xb0, 0, 0]);
        let t = Test::new(Proto::Other(Variant::GSkill), [count, active, &b]);
        assert_eq!((val(&t, "dpi_2"), val(&t, "dpi_stage"), val(&t, "rate"), val(&t, "profile")), (json!(1600), json!(2), json!(1000), json!(2)));
        let mut want = b.clone();
        (want[8], want[9]) = (64, 64);
        want[3] = want[3].wrapping_sub(96);
        let reads: [(&[u8], usize); 3] = [(&[0x0c, 0xc4, 0x12, 0, 1], 9), (&[0x0c, 0xc4, 7, 0, 1], 9), (&[0x0c, 0xc4, 0x0c, 1], 9)];
        let mut other = b.clone();
        other[2] = 0;
        t.replies([count, active, &other, &b, &[0, 0xb1, 0, 0], done]);
        ok(&t, "dpi_1", json!(3200), &[reads[0], reads[1], reads[2], reads[2], (&[0x0c, 0xc4, 0x0c, 1, 1], 9), (&want, 644), (&[0x0c, 0xc4], 9)]);
        b[9] ^= 1;
        t.replies([count, active, &b, done]);
        t.refuses("dpi_1", json!(3200), 644);
    }

    #[test]
    fn mm4() {
        let short = |what: u8, v: u8| { let mut b = vec![2, 3, what, 0, 1, 0, 0, 0, v]; b.resize(16, 0); b };
        let (now, poll) = (short(0x43, 2), short(0x4a, 2));
        let mut c = vec![0; 64];
        (c[0], c[1], c[2], c[3], c[8], c[9], c[10], c[11], c[13], c[19]) = (3, 3, 0x4f, 2, 2, 1, 1, 16, 16, 32);
        let mut l = vec![4, 3, 0xf1, 2, 6, 0, 0, 0, 254, 253, 252, 3, 10];
        l.resize(16, 0);
        let mut m = vec![0; 1024];
        (m[0], m[1], m[2], m[8], m[9], m[13], m[17], m[19]) = (4, 3, 0x90, 3, 1, 2, 0x10, 4);
        let t = Test::new(Proto::Other(Variant::MarsGaming), [&now, &poll, &c, &l, &m]);
        for (id, v) in [("profile", json!(3)), ("rate", json!(500)), ("dpi_1", json!(800)), ("dpi_2", json!(1600)), ("dpi_stage", json!(2)), ("light", json!({"effect": "static", "colors": ["#010203"]})), ("brightness", json!(3)), ("buttons", json!({"1": {"n": "01000000"}, "2": {"n": "02000000"}, "3": {"n": "0f000004"}}))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        let ask: (&[u8], usize) = (&[2, 3, 0x43, 0, 1, 0, 0xfa, 0xfa], 16);
        let mut want = m.clone();
        (want[1], want[6], want[7]) = (2, 0xfa, 0xfa);
        want[13..17].copy_from_slice(&[0x0f, 1, 6, 0]);
        t.replies([&now, &m]);
        ok(&t, "buttons", json!({"2": {"n": "0f000106"}}), &[ask, (&[2, 3, 0x90, 2, 0x4d, 0, 0xfa, 0xfa], 16), (&want, 1024)]);
        t.replies([&now]);
        ok(&t, "rate", json!(125), &[ask, (&[2, 2, 0x4a, 0, 1, 0, 0xfa, 0xfa, 8], 16)]);
        let mut want = c.clone();
        (want[1], want[6], want[7]) = (2, 0xfa, 0xfa);
        want[11..15].copy_from_slice(&[0x48, 1, 0x48, 1]);
        c[10] = 0;
        t.replies([&now, &c]);
        ok(&t, "dpi_1", json!(16400), &[ask, (&[2, 3, 0x4f, 2, 0x2a, 0, 0xfa, 0xfa], 16), (&want, 64)]);
        t.replies([&now, &l]);
        ok(&t, "light", json!({"effect": "breathing", "colors": ["#ff0000"], "speed": 3}), &[ask, (&[2, 3, 0xf1, 2, 6, 0, 0xfa, 0xfa], 16), (&[2, 4, 0, 255, 255, 3, 1, 1], 16), (&[2, 2, 0xf1, 2, 6, 0, 0xfa, 0xfa, 0, 255, 255, 3, 1], 16)]);
    }

    #[test]
    fn all_that_is_offered() {
        use crate::mice::tests::Sim;
        /// Profile, rate, stages, light and buttons.
        type Memory = (u8, u8, Vec<u8>, Vec<u8>, Vec<u8>);
        let mut c = vec![0; 64];
        (c[0], c[2], c[8], c[9], c[10], c[11], c[13], c[19]) = (3, 0x4f, 2, 1, 1, 16, 16, 32);
        let l = vec![4, 3, 0xf1, 2, 6, 0, 0, 0, 254, 253, 252, 3, 10, 0, 0, 0];
        let mut m = vec![0; 1024];
        (m[0], m[2], m[8], m[9], m[13], m[17], m[19]) = (4, 0x90, 3, 1, 2, 0x10, 4);
        let sim = Sim::new((2, 2, c, l, m), |(p, ms, c, l, m): &mut Memory, b| {
            let short = |what: u8, v: u8| padded(&[2, 3, what, 0, 1, 0, 0, 0, v], 16);
            match b {
                [2, 3, 0x43, ..] => return vec![short(0x43, *p)],
                [2, 3, 0x48..=0x4c, ..] => return vec![short(b[2], *ms)],
                [2, 3, 0x4f, ..] => return vec![c.clone()],
                [2, 3, 0xf1, ..] => return vec![l.clone()],
                [2, 3, 0x90, ..] => return vec![m.clone()],
                [2, 2, 0x43, ..] => *p = b[8],
                [2, 2, 0x48..=0x4c, ..] => *ms = b[8],
                [2, 2, 0xf1, ..] => l[8..13].copy_from_slice(&b[8..13]),
                [2, 4, ..] => {}
                [3, 2, 0x4f, ..] => *c = b.to_vec(),
                [4, 2, 0x90, ..] => *m = b.to_vec(),
                _ => panic!("{b:02x?}"),
            }
            vec![]
        });
        crate::fuzz::contract(sim.mouse(Proto::Other(Variant::MarsGaming)).driver(), &[]);
        crate::fuzz::contract(Sim::new((), |_, _| vec![]).mouse(Proto::Other(Variant::Nubwo)).driver(), &[]);
    }

    #[test]
    fn x7() {
        let t = Test::new(Proto::Other(Variant::Nubwo), []);
        ok(&t, "rate", json!(333), &[(&[2, 6, 0xbb, 0xaa, 0x28, 0, 1, 0, 3], 16)]);
        ok(&t, "dpi", json!(5000), &[(&[2, 6, 0xbb, 0xaa, 0x32, 0, 1, 0, 1], 16)]);
        ok(&t, "light", json!({"effect": "breathing", "colors": ["#010203"], "speed": 1}), &[(&[3, 6, 0xbb, 0xaa, 0x2a, 0, 0x0a, 0, 1, 2, 3, 2, 0, 3, 5], 64)]);
    }
}
