// SPDX-FileCopyrightText: 2026 AntVenom
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Glorious Model O2 Mini, wired. From GloryMouseUnlock.
//!
//! Commands 0x25, 0x26, 0x30 and 0x88 reach its sensor, its flash or its bootloader: only those below are sent.

use super::*;

const REPORT: u8 = 7;
const PICK: u8 = 1;
const LIGHTS: u8 = 2;
const KEYS: u8 = 3;
const PERF: u8 = 4;
/// Added to a command, it asks for what is stored. With the first one, for the profile in use.
const ASK: u8 = 0x80;

const HZ: [u16; 4] = [125, 250, 500, 1000];
const RAINBOW: EffectOpt = fx("rainbow", "Rainbow", 0, true, false);
/// Code, and place of its colors in the table.
const EFFECTS: [(EffectOpt, u8, usize); 8] = [
    (OFF, 0, 0), (RAINBOW, 1, 0), (fx("breathing_rgb", "Breathing, varied colors", 0, true, false), 2, 0), (STATIC, 4, 6), (BREATHING, 5, 7),
    (fx("tail", "Trail", 0, true, false), 6, 0), (fx("rave", "Rave", 2, true, false), 7, 8), (WAVE, 8, 0),
];
const TABLE: usize = 16;

const NAMES: [&str; 6] = ["Left", "Right", "Middle", "Back", "Forward", "DPI button"];
const LEFT: u32 = 0x0101_0000;
const ACTIONS: [Act; 22] = [
    (LEFT, "Left click"), (0x0102_0000, "Right click"), (0x0103_0000, "Middle click"), (0x0104_0000, "Back"), (0x0105_0000, "Forward"), (0x01a0_0000, "Scroll up"), (0x01a1_0000, "Scroll down"),
    (0x01b0_0000, "Next profile"), (0x01b1_0000, "Previous profile"), (0x6601_0000, "DPI up"), (0x6602_0000, "DPI down"), (0x6603_0000, "Cycle DPI"),
    (0x03cd_0000, "Play/pause"), (0x03b7_0000, "Stop"), (0x03e2_0000, "Mute"), (0x03e9_0000, "Volume up"), (0x03ea_0000, "Volume down"), (0x03b5_0000, "Next track"), (0x03b6_0000, "Previous track"),
    (0x0392_0100, "Calculator"), (0x038a_0100, "Mail"), (0, "Disabled"),
];
const COMBO: &str = "0002";

/// Asking for the profile empties the answer, so what comes next is never an old one.
fn ask(d: &Dev, cmd: u8, slot: u8) -> Result<Vec<u8>> {
    for again in 0..30 {
        if again % 10 == 0 {
            d.set(&[REPORT, ASK | cmd, slot], 64)?;
        }
        d.port().pause(30);
        let b = d.get(REPORT, 520, 64)?;
        if b[1] == ASK | cmd && (cmd == PICK || b[2] == slot) {
            return Ok(b[..64].to_vec());
        }
    }
    Err(Error::Offline)
}

fn active(d: &Dev) -> Result<u8> {
    match ask(d, PICK, 0)?[2] {
        n @ 1..=3 => Ok(n),
        _ => rejected("unknown profile"),
    }
}

fn valid(cmd: u8, b: &[u8]) -> bool {
    match cmd {
        PERF => (1..=6).contains(&b[4]) && (1..=b[4]).contains(&b[3]) && (1..=2).contains(&b[5]) && b[6] <= 16 && (1..=4).contains(&b[7]) && b[8] <= 1,
        LIGHTS => b[3] <= 8 && b[4] <= 20 && b[5] <= 20,
        _ => b[8..32].as_chunks::<4>().0.iter().all(|k| matches!(k[0], 0..=4 | 0x20..=0x25 | 0x66)),
    }
}

fn load(d: &Dev, cmd: u8, slot: u8) -> Result<Vec<u8>> {
    let b = ask(d, cmd, slot)?;
    if valid(cmd, &b) { Ok(b) } else { rejected("the settings block does not have the expected format") }
}

fn change(d: &Dev, cmd: u8, edit: impl FnOnce(&mut [u8]) -> Result<()>) -> Result<()> {
    let slot = active(d)?;
    let old = load(d, cmd, slot)?;
    let mut new = old.clone();
    edit(&mut new)?;
    if new == old {
        return Ok(());
    }
    // What is stored after these is not part of the command.
    match cmd {
        LIGHTS => new[46..].fill(0),
        KEYS => new[44..].fill(0),
        _ => {}
    }
    new[1] = cmd;
    d.set(&new, 64)?;
    d.port().pause(50);
    active(d)?;
    let used = if cmd == PERF { 64 } else { 44 };
    // It keeps its own time to turn off the lights.
    let same = ask(d, cmd, slot)?[3..used].iter().zip(&new[3..used]).enumerate().all(|(i, (a, b))| a == b || cmd == PERF && i == 6);
    if same { Ok(()) } else { rejected("the mouse did not store the change") }
}

fn code(b: &[u8]) -> u32 {
    match *b {
        [2, mods, key, 0] => 0x0002_0000 | (mods as u32) << 8 | key as u32,
        // Would look like one of the above.
        [0, a, b, c] if (a, b, c) != (0, 0, 0) => u32::from_be_bytes([0xfe, a, b, c]),
        _ => word32(b),
    }
}

fn word32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn record(code: u32) -> [u8; 4] {
    match code.to_be_bytes() {
        [0, 2, mods, key] => [2, mods, key, 0],
        b => b,
    }
}

fn speed(n: u8) -> u8 {
    match n {
        ..=6 => 1,
        7..=14 => 2,
        _ => 3,
    }
}

fn keys_of(b: &[u8]) -> Vec<u32> {
    b[8..8 + 4 * NAMES.len()].as_chunks::<4>().0.iter().map(|k| code(k)).collect()
}

pub(super) fn read(d: &Dev) -> Result<Vec<Setting>> {
    let slot = active(d)?;
    let (p, l, k) = (load(d, PERF, slot)?, load(d, LIGHTS, slot)?, load(d, KEYS, slot)?);
    let mut s = vec![profile(3, slot), known(rate(&HZ), HZ[p[7] as usize - 1])];
    s.push(with(span("stages", STAGES, "Number of stages", 1, 6, 1, ""), p[4]));
    s.push(with(nth("dpi_stage", STAGES, "Active stage", p[4]), p[3]));
    for (i, t) in p[16..].as_chunks::<8>().0.iter().take(p[4] as usize).enumerate() {
        s.push(known(stage(i, 100, 26000, 50), u16::from_be_bytes([t[0], t[1]]).saturating_mul(50)));
        s.push(stage_color(i, [t[2], t[3], t[4]]));
    }
    s.push(with(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: vec![opt(1, "1 mm"), opt(2, "2 mm")] }, ""), p[5]));
    s.push(with(span("debounce", PERFORMANCE, "Debounce time", 0, 16, 1, "ms"), p[6]));
    s.push(with(unread("motion_sync", PERFORMANCE, "Motion Sync", Kind::Toggle, ""), p[8] == 1));
    let light = effect("light", "Effect", &EFFECTS.map(|e| e.0));
    s.push(match EFFECTS.iter().find(|e| e.1 == l[3]) {
        Some((e, _, at)) => {
            let colors: Vec<_> = l[TABLE + 3 * at..].chunks(3).take(e.colors as usize).map(hex).collect();
            with(light, json!({ "effect": e.value, "colors": colors, "speed": speed(l[4]), "direction": 1 }))
        }
        None => light,
    });
    s.push(with(brightness(20), l[5]));
    let mut o = actions(&ACTIONS);
    // Only the modifiers of the left are known.
    o.extend(key_actions(2).filter(|a| !matches!(a.value.as_bytes(), [_, _, _, _, b'1'..=b'9', b'0', ..])));
    s.push(buttons(&NAMES, o, ALONE, COMBO, &[keys_of(&k)]));
    Ok(s)
}

pub(super) fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let perf = |edit: &dyn Fn(&mut [u8])| {
        change(d, PERF, |b| {
            edit(b);
            Ok(())
        })
    };
    if let Some(at) = place(&DPI[..6], id) {
        return perf(&|b| b[16 + 8 * at..][..2].copy_from_slice(&(i.n / 50).to_be_bytes()));
    }
    if let Some(at) = place(&COLORS[..6], id) {
        return perf(&|b| b[18 + 8 * at..][..3].copy_from_slice(&i.color));
    }
    match id {
        "profile" => {
            d.set(&[REPORT, PICK, n], 64)?;
            d.port().pause(50);
            if active(d)? == n { Ok(()) } else { rejected("the mouse did not store the change") }
        }
        "rate" => perf(&|b| b[7] = HZ.iter().position(|h| *h == i.n).map_or(4, |p| p as u8 + 1)),
        "stages" => perf(&|b| {
            let used = b[4] as usize;
            fill(&mut b[16..], 8, used, n as usize, |t| !(2..=520).contains(&u16::from_be_bytes([t[0], t[1]])));
            (b[3], b[4]) = (b[3].min(n), n);
        }),
        "dpi_stage" => perf(&|b| b[3] = n),
        "lod" => perf(&|b| b[5] = n),
        "debounce" => perf(&|b| b[6] = n),
        "motion_sync" => perf(&|b| b[8] = n),
        "brightness" => change(d, LIGHTS, |b| {
            b[5] = n;
            Ok(())
        }),
        "light" => {
            let Some((e, code, at)) = EFFECTS.iter().find(|e| e.0.value == i.effect) else { return invalid("unknown effect") };
            change(d, LIGHTS, |b| {
                b[3] = *code;
                if e.speed && speed(b[4]) != i.speed {
                    b[4] = pace(i, [4, 10, 20]);
                }
                for (c, color) in b[TABLE + 3 * at..].chunks_mut(3).zip([i.color, i.color2]).take(e.colors as usize) {
                    c.copy_from_slice(&color);
                }
                Ok(())
            })
        }
        BUTTONS => change(d, KEYS, |b| {
            for (_, at, code) in remap(&mut [keys_of(b)], i, LEFT)? {
                let r = record(code);
                if r[0] == 2 && r[1] > 0x0f {
                    return invalid("this mouse only stores the modifiers of the left side");
                }
                b[8 + 4 * at..][..4].copy_from_slice(&r);
            }
            Ok(())
        }),
        _ => invalid("unknown setting"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    #[derive(Clone)]
    struct Mem {
        slot: u8,
        /// Of each profile: lights, buttons and performance.
        blocks: Vec<Vec<u8>>,
        reply: Vec<u8>,
        keeps: bool,
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 64 && b[0] == 7);
        let at = |cmd: u8, slot: u8| 3 * (slot as usize - 1) + cmd as usize - 2;
        let old = std::mem::take(&mut m.reply);
        m.reply = match b[1] {
            1 => {
                m.slot = b[2];
                return vec![];
            }
            c @ 2..=4 => {
                if m.keeps {
                    let time = m.blocks[at(4, b[2])][9];
                    m.blocks[at(c, b[2])] = b.to_vec();
                    m.blocks[at(4, b[2])][9] = time;
                }
                return vec![];
            }
            0x81 => padded(&[7, 0x81, m.slot], 520),
            c @ 0x82..=0x84 => padded(&[&[7, c, b[2]], &m.blocks[at(c & 0x7f, b[2])][3..]].concat(), 520),
            c => panic!("command {c:02x}"),
        };
        // The previous one stays until the new one is ready.
        vec![padded(&old, 520), m.reply.clone()]
    }

    fn mouse() -> SimMouse<Mem> {
        let mut light = padded(&[7, 2, 1, 4, 10, 20], 64);
        light[34..37].copy_from_slice(&[0xff, 0, 0]);
        let keys = padded(&[&[7, 3, 1, 0, 0, 0, 0, 0][..], &[1, 1, 0, 0, 1, 2, 0, 0, 1, 3, 0, 0, 2, 0, 0x4e, 0, 3, 0xcd, 0, 0, 0x66, 3, 0, 0, 1, 160, 0, 0, 1, 161]].concat(), 64);
        let mut perf = padded(&[7, 4, 1, 3, 4, 1, 2, 4, 0, 0xff], 64);
        for (i, dpi) in [8u8, 16, 32, 64].into_iter().enumerate() {
            perf[16 + 8 * i..][..5].copy_from_slice(&[0, dpi, 0xff, 0xa4, i as u8]);
        }
        Sim::new(Mem { slot: 1, blocks: [light, keys, perf].into_iter().cycle().take(9).collect(), reply: vec![], keeps: true }, answer).mouse(Proto::Glorious)
    }

    #[test]
    fn glorious() {
        mouse().round(&[&["light"], &COLORS[..]].concat());
        let mut m = mouse();
        for (id, v) in [("rate", json!(1000)), ("stages", json!(4)), ("dpi_stage", json!(3)), ("dpi_3", json!(1600)), ("lod", json!(1)), ("debounce", json!(2)), ("motion_sync", json!(false)), ("brightness", json!(20))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!(m.val("light"), json!({ "effect": "static", "colors": ["#ff0000"], "speed": 2, "direction": 1 }));
        assert_eq!((&m.val(BUTTONS)["4"]["n"], &m.val(BUTTONS)["6"]["n"]), (&json!("0002004e"), &json!("66030000")));
        let write = |s: Vec<Vec<u8>>| s.into_iter().find(|b| b[1] < 0x80).unwrap();
        // The example of the source: solid red with all the brightness, in green.
        let b = write(m.set("light", json!({ "effect": "static", "colors": ["#00ff00"], "speed": 2, "direction": 1 })).unwrap());
        assert_eq!((&b[..8], &b[34..38]), (&[7, 2, 1, 4, 10, 20, 0, 0][..], &[0, 0xff, 0, 0][..]));
        let b = write(m.set("light", json!({ "effect": "rave", "colors": ["#010203", "#040506"], "speed": 3, "direction": 1 })).unwrap());
        assert_eq!((&b[3..6], &b[40..47]), (&[7, 20, 20][..], &[1, 2, 3, 4, 5, 6, 0][..]));
        let b = write(m.set("dpi_2", json!(26000)).unwrap());
        assert_eq!((&b[..10], &b[24..29]), (&[7, 4, 1, 3, 4, 1, 2, 4, 0, 0xff][..], &[2, 8, 0xff, 0xa4, 1][..]));
        let b = write(m.set("stages", json!(6)).unwrap());
        assert_eq!((b[4], &b[56..61]), (6, &[0, 64, 0xff, 0xa4, 3][..]));
        let b = write(m.set(BUTTONS, json!({ "5": { "n": "0002033e" } })).unwrap());
        assert_eq!(b[8..40], [1, 1, 0, 0, 1, 2, 0, 0, 1, 3, 0, 0, 2, 0, 0x4e, 0, 2, 3, 0x3e, 0, 0x66, 3, 0, 0, 1, 160, 0, 0, 1, 161, 0, 0]);
        assert!(m.set(BUTTONS, json!({ "5": { "n": "0002103e" } })).is_err() && m.set(BUTTONS, json!({ "1": { "n": "00000000" } })).is_err());
        m.set("profile", json!(3)).unwrap();
        assert_eq!((m.val("profile"), m.val("dpi_2")), (json!(3), json!(800)));
        m.sim.edit(|s| s.keeps = false);
        assert!(m.set("debounce", json!(9)).is_err());
        m.sim.edit(|s| s.blocks[8][7] = 9);
        assert!(m.fails());
    }
}
