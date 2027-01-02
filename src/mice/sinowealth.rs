// SPDX-FileCopyrightText: 2020 Marian Beermann
// SPDX-FileCopyrightText: 2022 Yaroslav Chvanov
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Mice with a SinoWealth chip: Glorious Model O and D and others. From libratbag.
//! Command 0x75 starts the firmware bootloader and is never used.

use super::*;

pub struct Known {
    pub pid: u16,
    /// Different mice share the same USB id.
    firmware: &'static [u8; 4],
    pub name: &'static str,
    buttons: usize,
    pub color: Order,
    /// How many profiles it has.
    pub profiles: u8,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Order {
    Rgb,
    Rbg,
    None,
}
use Order::{Rbg, Rgb};

const fn k(pid: u16, firmware: &'static [u8; 4], name: &'static str, buttons: usize, color: Order, profiles: u8) -> Known {
    Known { pid, firmware, name, buttons, color, profiles }
}

pub const KNOWN: [Known; 12] = [
    k(0x0033, b"V102", "Glorious Model D", 6, Rbg, 3),
    k(0xa000, b"1009", "Glorious Model O Eternal", 6, Rbg, 3),
    k(0x0036, b"V103", "Glorious Model O", 6, Rbg, 3),
    k(0x0027, b"3106", "DreamMachines DM5 Blink", 8, Rgb, 3),
    k(0x0027, b"V161", "G-Wolves Hati HT-M", 6, Order::None, 3),
    k(0x0027, b"3110", "Genesis Xenon 770", 14, Rgb, 3),
    k(0x0027, b"V102", "Glorious Model O, old firmware", 6, Rbg, 3),
    k(0x0029, b"V127", "Machenike M620", 6, Rgb, 3),
    k(0x0029, b"V287", "Mad Dog GM905", 14, Rgb, 3),
    k(0x0051, b"2642", "T-Dagger Imperial T-TGM310", 8, Rgb, 2),
    k(0x1007, b"2732", "T-Dagger Lieutenant T-TGM301", 7, Rgb, 1),
    k(0x1007, b"9677", "Marvo Scorpion G961", 6, Rgb, 3),
];

/// Sensor, maximum DPI and whether DPI is stored minus one unit.
const SENSORS: [(u8, u16, u16); 5] = [(6, 12000, 1), (8, 7200, 0), (0x0b, 8000, 1), (0x0e, 10200, 1), (0x0f, 16000, 0)];
const RATES: [u16; 4] = [125, 250, 500, 1000];
/// Size of the configuration report, even though only the start is used.
const BLOCK: usize = 520;
const MAP_LEN: usize = 88;

/// Effect, its number, where its mode is and where its color is.
const EFFECTS: [(EffectOpt, u8, usize, usize); 9] = [
    (OFF, 0, 0, 0),
    (fx("glorious", "Glorious", 0, true, true), 1, 54, 0),
    (STATIC, 2, 56, 57),
    (fx("breathing_7", "Seven-color breathing", 0, true, false), 3, 60, 0),
    (fx("tail", "Trail", 0, true, false), 4, 83, 0),
    (fx("breathing_rgb", "Color breathing", 0, true, false), 5, 84, 0),
    (fx("rave", "Rave", 2, true, false), 7, 116, 117),
    (fx("wave", "Tide", 0, true, false), 9, 124, 0),
    (fx("breathing", "Breathing", 1, true, false), 0x0a, 125, 126),
];

const LEFT: u32 = 0x1101_0000;
const CYCLE_PROFILE: u32 = 0x5006_0000;
/// Type and three data bytes.
const ACTIONS: [Act; 21] = [
    (LEFT, "Left click"), (0x1102_0000, "Right click"), (0x1104_0000, "Middle click"), (0x1110_0000, "Back"), (0x1108_0000, "Forward"), (0x1201_0000, "Scroll up"), (0x12ff_0000, "Scroll down"), (0x4100_0000, "Cycle DPI"), (0x4101_0000, "DPI up"),
    (0x4102_0000, "DPI down"), (CYCLE_PROFILE, "Cycle profile"), (0x5004_0000, "Cycle polling rate"), (0x5007_0000, "Cycle lighting"), (0x2208_0000, "Play/pause"), (0x2204_0000, "Stop"), (0x2201_0000, "Next track"),
    (0x2202_0000, "Previous track"), (0x2210_0000, "Mute"), (0x2240_0000, "Volume up"), (0x2280_0000, "Volume down"), (0x5001_0000, "Disabled"),
];
/// Keys carry modifiers in the second byte; in their code, in the third.
const COMBO: &str = "2100";
const KEY: u8 = 0x21;

fn query(d: &Dev, cmd: u8, min: usize) -> Result<Vec<u8>> {
    d.set(&[5, cmd], 6)?;
    let r = d.get(5, 6, min)?;
    if r[1] == cmd { Ok(r) } else { rejected("response to another command") }
}

/// Whole block; the response tells its real size.
fn block(d: &Dev, cmd: u8, valid: std::ops::RangeInclusive<usize>) -> Result<Vec<u8>> {
    d.set(&[5, cmd], 6)?;
    let id = if d.reports.contains(&4) { 4 } else { 6 };
    let r = d.get(id, BLOCK, *valid.start())?;
    if !valid.contains(&r.len()) || r[1] != cmd {
        return rejected("configuration of unknown size");
    }
    Ok(r)
}

fn config(d: &Dev, profile: u8) -> Result<Vec<u8>> {
    block(d, 0x11 + 0x10 * profile, 123..=167)
}

fn mapping(d: &Dev, profile: u8) -> Result<Vec<u8>> {
    block(d, 0x12 + 0x10 * profile, MAP_LEN..=MAP_LEN)
}

fn store(d: &Dev, mut b: Vec<u8>) -> Result<()> {
    b[3] = (b.len() - 8) as u8;
    d.set(&b, BLOCK)
}

fn model(d: &Dev, pid: u16) -> Result<&'static Known> {
    let r = query(d, 1, 6)?;
    match KNOWN.iter().find(|k| k.pid == pid && r[2..6] == *k.firmware) {
        Some(k) => Ok(k),
        None => Err(Error::Rejected(format!("untested firmware {}", String::from_utf8_lossy(&r[2..6]).escape_debug()))),
    }
}

fn active(d: &Dev, k: &Known) -> Result<u8> {
    if k.profiles == 1 {
        return Ok(0);
    }
    match query(d, 2, 3)?[2] {
        n if (1..=k.profiles).contains(&n) => Ok(n - 1),
        _ => rejected("unknown profile"),
    }
}

/// Step and axes of the eight DPI stages, if the sensor is known.
struct Stages {
    max: u16,
    less: u16,
    axes: usize,
}

fn stages(c: &[u8]) -> Option<Stages> {
    let s = SENSORS.iter().find(|s| s.0 == c[9])?;
    Some(Stages { max: s.1, less: s.2, axes: 1 + (c[10] & 0x80 != 0) as usize })
}

fn swap(order: Order, c: [u8; 3]) -> [u8; 3] {
    if order == Rbg { [c[0], c[2], c[1]] } else { c }
}

type Effect = (EffectOpt, u8, usize, usize);
/// Number of colors of the seven-color breathing.
const COUNT: usize = 61;

/// Effects whose data fits in this mouse's configuration.
fn effects(k: &Known, len: usize) -> Vec<Effect> {
    let mut all = EFFECTS;
    // These have no breathing of a single color: the seven-color one does it.
    if [b"3106", b"3110"].contains(&k.firmware) {
        let e = all.last_mut().unwrap();
        (e.1, e.2, e.3) = (3, 60, 62);
    }
    all.into_iter().filter(|e| e.2 < len && e.3 + 3 * e.0.colors as usize <= len).collect()
}

fn current<'a>(all: &'a [Effect], c: &[u8]) -> Option<&'a Effect> {
    let mut found = all.iter().filter(|e| e.1 == c[53]);
    if c[53] == 3 && c[COUNT] == 1 { found.next_back() } else { found.next() }
}

fn code(b: &[u8]) -> u32 {
    u32::from_be_bytes(if b[0] == KEY && b[3] == 0 { [KEY, 0, b[1], b[2]] } else { [b[0], b[1], b[2], b[3]] })
}

fn raw(code: u32) -> [u8; 4] {
    match code.to_be_bytes() {
        [KEY, 0, mods, key] => [KEY, mods, key, 0],
        b => b,
    }
}

fn codes(m: &[u8], n: usize) -> [Vec<u32>; 1] {
    [m[8..].as_chunks::<4>().0.iter().take(n).map(|b| code(b)).collect()]
}

pub(super) fn read(d: &Dev, pid: u16) -> Result<Vec<Setting>> {
    let k = model(d, pid)?;
    let p = active(d, k)?;
    let c = config(d, p)?;
    let mut s = vec![info("model", "Model", k.name)];
    if k.profiles > 1 {
        s.push(profile(k.profiles, p + 1));
    }
    s.push(known(rate(&RATES), RATES.get((c[10] & 15).wrapping_sub(1) as usize).copied().unwrap_or(0)));
    // Not all of them have it.
    if let Ok(r) = query(d, 0x1a, 3) {
        s.push(known(unread("debounce", PERFORMANCE, "Debounce time", Kind::Choice { options: (2..=8).map(|i| opt(i * 2, format!("{} ms", i * 2))).collect() }, ""), r[2] as u16 * 2));
    }
    if let Some(t) = stages(&c) {
        let on: Vec<usize> = (0..DPI.len()).filter(|i| c[12] & (1 << i) == 0).collect();
        let now = on.get((c[11] >> 4).wrapping_sub(1) as usize);
        s.push(known(unread("dpi_stage", STAGES, "Active stage", Kind::Choice { options: on.iter().map(|i| opt(i + 1, (i + 1).to_string())).collect() }, ""), now.map_or(0, |i| i + 1)));
        for i in on {
            s.push(known(stage(i, 100, t.max, 100), (c[13 + i * t.axes] as u16 + t.less) * 100));
        }
    }
    if k.color != Order::None {
        let all = effects(k, c.len());
        let o: Vec<EffectOpt> = all.iter().map(|e| e.0.clone()).collect();
        let now = current(&all, &c);
        let v = now.map_or(Value::Null, |e| {
            let colors: Vec<String> = (0..e.0.colors as usize).map(|i| hex(&swap(k.color, [c[e.3 + 3 * i], c[e.3 + 3 * i + 1], c[e.3 + 3 * i + 2]]))).collect();
            let mut v = json!({"effect": e.0.value, "colors": colors});
            if e.0.speed {
                v["speed"] = json!(c[e.2] & 15);
            }
            if e.0.direction {
                v["direction"] = json!(c[55] as u16 + 1);
            }
            v
        });
        s.push(known(effect("light", "Effect", &o), v));
        if let Some(e) = now.filter(|e| e.2 != 0) {
            s.push(known(span("brightness", LIGHT, "Brightness", 0, 4, 1, ""), c[e.2] >> 4));
        }
    }
    if let Ok(m) = mapping(d, p) {
        let mut o = actions(&ACTIONS);
        let now = codes(&m, k.buttons);
        // With one profile it does nothing, but a button that already has it must be able to change.
        if k.profiles == 1 && !now[0].contains(&CYCLE_PROFILE) {
            o.retain(|a| a.label != "Cycle profile");
        }
        o.extend(key_actions(0x2100));
        let mut names = NAMES;
        // The Lieutenant has its side buttons the other way round.
        let known = if k.buttons == 7 { ["Left", "Right", "Wheel", "Back", "Forward", "DPI up", "DPI down"] } else { ["Left", "Right", "Wheel", "Forward", "Back", "DPI button", NAMES[6]] };
        // Of the rest, only the first three are known.
        let sure = if k.color == Rbg || k.buttons == 7 { 7 } else { 3 };
        names[..sure].copy_from_slice(&known[..sure]);
        s.push(buttons(&names[..k.buttons], o, ALONE, COMBO, &now));
    }
    Ok(s)
}

pub(super) fn write(d: &Dev, pid: u16, id: &str, i: &Input) -> Result<()> {
    let k = model(d, pid)?;
    let n = i.n as u8;
    match id {
        "profile" => return d.set(&[5, 2, n], 6),
        "debounce" => return d.set(&[5, 0x1a, n / 2], 6),
        _ => {}
    }
    let p = active(d, k)?;
    if id == BUTTONS {
        let mut m = mapping(d, p)?;
        remap(&mut codes(&m, k.buttons), i, LEFT)?;
        for (_, at, code) in &i.buttons {
            if code >> 16 == 0x2100 && code & 0xf000 != 0 {
                return invalid("this mouse only stores the modifiers of the left side");
            }
            m[8 + 4 * at..12 + 4 * at].copy_from_slice(&raw(*code));
        }
        return store(d, m);
    }
    let mut c = config(d, p)?;
    let all = effects(k, c.len());
    match id {
        "rate" => c[10] = c[10] & 0xf0 | (RATES.iter().position(|r| *r == i.n).unwrap_or(3) as u8 + 1),
        "dpi_stage" => c[11] = c[11] & 15 | ((0..n).filter(|b| c[12] & (1 << b) == 0).count() as u8) << 4,
        "brightness" => match current(&all, &c).filter(|e| e.2 != 0) {
            Some(e) => c[e.2] = c[e.2] & 15 | n << 4,
            None => return invalid("the current effect has no brightness"),
        },
        "light" => {
            let Some(e) = all.iter().find(|e| e.0.value == i.effect) else { return invalid("unknown effect") };
            // The previous effect's brightness is kept.
            let bright = current(&all, &c).filter(|e| e.2 != 0).map_or(4, |e| (c[e.2] >> 4).min(4));
            if e.1 == 3 && (e.3 != 0 || c[COUNT] == 1) {
                c[COUNT] = if e.3 != 0 { 1 } else { 7 };
            }
            c[53] = e.1;
            if e.2 != 0 {
                c[e.2] = bright << 4 | if e.0.speed { i.speed } else { c[e.2] & 15 };
            }
            if e.0.direction {
                c[55] = i.direction - 1;
            }
            for (j, rgb) in [i.color, i.color2].into_iter().take(e.0.colors as usize).enumerate() {
                c[e.3 + 3 * j..e.3 + 3 * j + 3].copy_from_slice(&swap(k.color, rgb));
            }
        }
        _ => match (place(&DPI, id), stages(&c)) {
            (Some(at), Some(t)) => c[13 + at * t.axes..13 + (at + 1) * t.axes].fill((i.n / 100 - t.less) as u8),
            _ => return invalid("unknown setting"),
        },
    }
    store(d, c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Test, ok, val};

    /// Model O configuration: profile 1, 1000 Hz polling and six stages, with 5 and 6 turned off.
    fn config() -> Vec<u8> {
        let mut c = vec![0; 131];
        (c[0], c[1], c[9], c[10], c[11], c[12]) = (4, 0x11, 6, 4, 0x24, 0xf0);
        c[13..17].copy_from_slice(&[3, 7, 15, 31]);
        (c[53], c[56]) = (2, 0x40);
        c[57..60].copy_from_slice(&[1, 3, 2]);
        (c[125], c[129]) = (0x42, 0xff);
        c
    }
    fn map() -> Vec<u8> {
        let mut m = vec![0; 88];
        (m[0], m[1]) = (4, 0x12);
        for (i, b) in [[0x11, 1, 0, 0], [0x11, 2, 0, 0], [0x11, 4, 0, 0], [0x11, 0x10, 0, 0], [0x70, 1, 2, 3], [0x21, 0, 4, 0]].iter().enumerate() {
            m[8 + 4 * i..12 + 4 * i].copy_from_slice(b);
        }
        m
    }
    const FIRMWARE: &[u8] = b"\x05\x01V103";

    #[test]
    fn all_that_is_offered() {
        type Memory = (Vec<u8>, Vec<u8>, u8, u8);
        let sim = crate::mice::tests::Sim::new((config(), map(), 1, 5), |(c, m, profile, ms): &mut Memory, b| {
            match b {
                [5, 1, ..] => return vec![FIRMWARE.to_vec()],
                [5, 2, 0, ..] => return vec![vec![5, 2, *profile, 0, 0, 0]],
                [5, 0x1a, 0, ..] => return vec![vec![5, 0x1a, *ms, 0, 0, 0]],
                [5, 2, n, ..] => *profile = *n,
                [5, 0x1a, n, ..] => *ms = *n,
                [5, of, ..] => return vec![[&[4, *of], &if of & 15 == 1 { &*c } else { &*m }[2..]].concat()],
                [4, of, ..] if of & 15 == 1 => *c = b[..131].to_vec(),
                [4, ..] => *m = b[..88].to_vec(),
                _ => panic!("{b:02x?}"),
            }
            vec![]
        });
        crate::fuzz::contract(sim.mouse_of(0x0036, Proto::SinoWealth, sim.dev()).driver(), &[BUTTONS]); // Not all the modifiers fit.
    }

    #[test]
    fn model_o() {
        let (c, m) = (config(), map());
        let t = Test::pid(Proto::SinoWealth, 0x0036, [FIRMWARE, &[5, 2, 1, 0, 0, 0], &c, &[5, 0x1a, 5, 0, 0, 0], &m]);
        for (id, v) in [("dpi_1", json!(400)), ("dpi_4", json!(3200)), ("dpi_stage", json!(2)), ("rate", json!(1000)), ("debounce", json!(10)), ("brightness", json!(4))] {
            assert_eq!(val(&t, id), v, "{id}");
        }
        assert_eq!(val(&t, "light"), json!({"effect": "static", "colors": ["#010203"]}));
        let b = val(&t, "buttons");
        assert_eq!([&b["1"]["n"], &b["5"]["n"], &b["6"]["n"]], ["11010000", "70010203", "21000004"]);

        // Only the requested value changes; the rest of the block goes back as it was.
        let mut want = c.clone();
        (want[3], want[14]) = (123, 15);
        t.replies([FIRMWARE, &[5, 2, 1, 0, 0, 0], &c]);
        ok(&t, "dpi_2", json!(1600), &[(&[5, 1], 6), (&[5, 2], 6), (&[5, 0x11], 6), (&want, 520)]);

        let mut want = c.clone();
        (want[3], want[53], want[125]) = (123, 0x0a, 0x43);
        want[126..129].copy_from_slice(&[9, 7, 8]);
        t.replies([FIRMWARE, &[5, 2, 1, 0, 0, 0], &c]);
        ok(&t, "light", json!({"effect": "breathing", "colors": ["#090807"], "speed": 3}), &[(&[5, 1], 6), (&[5, 2], 6), (&[5, 0x11], 6), (&want, 520)]);

        let mut want = m.clone();
        want[3] = 80;
        want[20..24].copy_from_slice(&[0x22, 0x10, 0, 0]);
        want[28..32].copy_from_slice(&[0x21, 3, 0x3a, 0]);
        t.replies([FIRMWARE, &[5, 2, 1, 0, 0, 0], &m]);
        ok(&t, "buttons", json!({"4": {"n": "22100000"}, "6": {"n": "2100033a"}}), &[(&[5, 1], 6), (&[5, 2], 6), (&[5, 0x12], 6), (&want, 520)]);

        // The only left click cannot be removed.
        t.replies([FIRMWARE, &[5, 2, 1, 0, 0, 0], &m]);
        t.refuses("buttons", json!({"1": {"n": "11020000"}}), 520);
        // Nor can another program's macro, which cannot be read, be overwritten.
        t.refuses("buttons", json!({"5": {"n": "11020000"}}), 520);
        // A read of another size is not written back.
        t.replies([FIRMWARE, &[5, 2, 1, 0, 0, 0], &[4, 0x11, 0, 0]]);
        t.refuses("rate", json!(500), 520);
        // Nor is one from unknown firmware.
        t.replies([b"\x05\x01V999", &[5, 2, 1, 0, 0, 0], &c]);
        t.refuses("rate", json!(500), 520);
        // Nor are the modifiers of the right side.
        t.replies([FIRMWARE, &[5, 2, 1, 0, 0, 0], &m]);
        t.refuses("buttons", json!({"4": {"n": "2100103a"}}), 520);
    }

    #[test]
    fn a_button_that_cycles_the_only_profile() {
        let mut m = map();
        for (code, offered) in [([0x50, 6, 0, 0], true), ([0x50, 7, 0, 0], false)] {
            m[24..28].copy_from_slice(&code);
            let t = Test::pid(Proto::SinoWealth, 0x1007, [b"\x05\x012732", &config(), &[5, 0x1a, 5, 0, 0, 0], &m]);
            assert_eq!(json!(t.seen).to_string().contains("Cycle profile"), offered);
        }
    }

    #[test]
    fn dm5_blink() {
        let mut c = config();
        (c[10], c[11], c[12], c[53], c[60], c[61]) = (0x84, 0x55, 0xe0, 3, 0x32, 7);
        c[21..23].copy_from_slice(&[9, 9]);
        let (fw, one): (&[u8], &[u8]) = (b"\x05\x013106", &[5, 2, 1, 0, 0, 0]);
        let t = Test::pid(Proto::SinoWealth, 0x0027, [fw, one, &c]);
        assert_eq!((val(&t, "light"), val(&t, "dpi_5"), val(&t, "dpi_stage")), (json!({"effect": "breathing_7", "colors": [], "speed": 2}), json!(1000), json!(5)));

        let mut want = c.clone();
        (want[3], want[60], want[61]) = (123, 0x33, 1);
        want[62..65].copy_from_slice(&[9, 8, 7]);
        let ask: [(&[u8], usize); 3] = [(&[5, 1], 6), (&[5, 2], 6), (&[5, 0x11], 6)];
        let one_color = json!({"effect": "breathing", "colors": ["#090807"], "speed": 3});
        t.replies([fw, one, &c]);
        ok(&t, "light", one_color.clone(), &[&ask[..], &[(&want, 520)]].concat());
        let t = Test::pid(Proto::SinoWealth, 0x0027, [fw, one, &want]);
        assert_eq!(val(&t, "light"), one_color);
        t.replies([fw, one, &want]);
        (want[60], want[61]) = (0x32, 7);
        ok(&t, "light", json!({"effect": "breathing_7", "speed": 2}), &[&ask[..], &[(&want, 520)]].concat());
    }
}
