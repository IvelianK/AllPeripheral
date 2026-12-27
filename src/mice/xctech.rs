// SPDX-FileCopyrightText: 2026 Omar
// SPDX-FileCopyrightText: 2026 Khabarovsk6000
// SPDX-FileCopyrightText: 2026 Leandro A. Rodrigues
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! AJAZZ AJ179, AJ179 V2 Max and AJ159 with an XCTECH receiver. The cable and the receiver speak the same protocol.

use super::{compx::battery, *};

const INFO: u8 = 0x10;
const TABLE: u8 = 0x11;
const RATE: u8 = 0x12;
const STEPS: u8 = 0x13;
const TINTS: u8 = 0x14;
const LAMP: u8 = 0x15;
const SENSOR: u8 = 0x16;
const POWER: u8 = 0x17;
/// What `heard` keeps for the model that needs time between queries.
const AJ159: u8 = 1;
const HZ: [(u16, u8); 4] = [(125, 8), (250, 4), (500, 2), (1000, 1)];
const SLOTS: [&str; 6] = ["Left", "Right", "Wheel", "Back", "Forward", "DPI button"];
const LEFT: u32 = 0x10_01_00;
/// Type and two data bytes.
const ACTIONS: [Act; 17] = [
    (LEFT, "Left click"), (0x10_02_00, "Right click"), (0x10_04_00, "Middle click"), (0x10_08_00, "Back"), (0x10_10_00, "Forward"), (0x20_01_00, "Scroll up"), (0x20_ff_00, "Scroll down"), (0x40_01_00, "Cycle DPI"), (0x40_02_00, "DPI up"),
    (0x40_03_00, "DPI down"), (0x80_cd_00, "Play/pause"), (0x80_b7_00, "Stop"), (0x80_b6_00, "Previous track"), (0x80_b5_00, "Next track"), (0x80_e9_00, "Volume up"), (0x80_ea_00, "Volume down"), (0x80_e2_00, "Mute"),
];
/// Keyboard type: modifiers and key.
const KEYS: u16 = 0x70;
/// By their code in the mouse. The missing ones show nothing on these models.
const EFFECTS: [(u8, EffectOpt); 4] = [(0, OFF), (3, STATIC), (2, BREATHING_NONE), (4, SPECTRUM)];
const BREATHING_NONE: EffectOpt = fx("breathing_rgb", "Breathing, varied colors", 0, true, false);
/// Colors the vendor app sends for breathing.
const PALETTE: [u8; 21] = [0xff, 0, 0, 0, 0xff, 0, 0, 0, 0xff, 0, 0xff, 0xff, 0xff, 0xff, 0, 0xff, 0, 0xff, 0xff, 0xff, 0xff];

/// Through the receiver the mouse can take more than a second to answer.
fn ask(d: &Dev, data: &[u8]) -> Result<Vec<u8>> {
    d.io.drain(0)?;
    d.io.send(data, 33)?;
    let r = d.io.receive(3500, |r| r.len() == 32 && r[0] == data[1])?;
    if r[1] == 0 { Ok(r) } else { Err(Error::Offline) }
}

fn sum(b: &[u8]) -> u8 {
    b.iter().fold(0, |a, b| a.wrapping_add(*b))
}

/// Reads a block of at least `len` bytes. The result starts at its data.
fn get(d: &Dev, cmd: u8, len: usize) -> Result<Vec<u8>> {
    // The AJ159 drops the ones that come right after another.
    if cmd != INFO && d.heard.get().0 == AJ159 {
        d.port().pause(250);
    }
    let r = ask(d, &[0, cmd])?;
    // With the light off, the lighting block carries a wrong sum.
    let good = r[31] == sum(&r[4..31]) || cmd == LAMP && r[4] == 0;
    if good && r[3] as usize >= len { Ok(r[4..31].to_vec()) } else { rejected("the settings block does not have the expected format") }
}

fn put(d: &Dev, cmd: u8, len: u8, data: &[u8]) -> Result<()> {
    let mut b = padded(&[&[0, cmd, 0, 1, len], data].concat(), 33);
    b[32] = sum(&b[5..32]);
    ask(d, &b).map(|_| ())
}

/// Step between DPI values, first raw value and maximum. Above it these sensors use another scale.
fn scale_of(info: &[u8]) -> Option<(u16, u16, u16)> {
    // The sources do not agree on the scale of the AJ159.
    if info[..4] == *b"M620" {
        return None;
    }
    match info[6] {
        0x95 | 0x96 => Some((50, 0, 26000)),
        0x11 => Some((50, 1, 10000)),
        0x05 => Some((50, 1, 6400)),
        0x35 => Some((100, 1, 16000)),
        0x25 => Some((100, 1, 5000)),
        0x04 => Some((100, 1, 8000)),
        0x10 | 0x12 => Some((100, 1, 4800)),
        _ => None,
    }
}

/// The six buttons and what follows them, which is kept as is.
fn table(d: &Dev) -> Result<Vec<u8>> {
    let b = get(d, TABLE, 1)?;
    if b[..18].chunks(3).all(|b| matches!(b[0], 0x10 | 0x20 | 0x30 | 0x40 | 0x60 | 0x70 | 0x80 | 0x90)) { Ok(b) } else { rejected("the settings block does not have the expected format") }
}

fn codes(t: &[u8]) -> Vec<u32> {
    t[..18].chunks(3).map(|b| u32::from_be_bytes([0, b[0], b[1], b[2]])).collect()
}

fn steps(d: &Dev) -> Result<Vec<u8>> {
    let b = get(d, STEPS, 25)?;
    let (at, n) = (b[0] >> 4, b[0] & 15);
    if (1..=6).contains(&n) && at < n { Ok(b[..25].to_vec()) } else { rejected("the settings block does not have the expected format") }
}

fn info(d: &Dev) -> Result<Vec<u8>> {
    let i = get(d, INFO, 11)?;
    d.heard.set((if i[..4] == *b"M620" { AJ159 } else { 0 }, false));
    match &i[..4] {
        // A receiver answers for a mouse that is asleep.
        b"M179" | b"M603" | b"M620" | b"N625" if i[10] == 0 => Err(Error::Offline),
        b"M179" | b"M603" | b"M620" | b"N625" => Ok(i),
        _ => rejected("unknown mouse model"),
    }
}

pub(super) fn read(d: &Dev) -> Result<Vec<Setting>> {
    let i = info(d)?;
    let st = steps(d)?;
    let (at, n) = (st[0] >> 4, st[0] & 15);
    let hz = get(d, RATE, 1)?[0];
    let mut s = vec![
        HZ.iter().find(|h| h.1 == hz).map_or(rate(&HZ.map(|h| h.0)), |h| known(rate(&HZ.map(|h| h.0)), h.0)),
        with(span("stages", STAGES, "Number of stages", 1, 6, 1, ""), n),
        with(nth("dpi_stage", STAGES, "Active stage", n), at + 1),
    ];
    let tints = get(d, TINTS, 18)?;
    for i2 in 0..n as usize {
        if let Some((step, first, max)) = scale_of(&i) {
            let raw = word(&st, 1 + 4 * i2) as u32;
            s.push(known(stage(i2, step, max, step), (raw + 1 - first as u32) * step as u32));
        }
        s.push(stage_color(i2, [tints[3 * i2], tints[3 * i2 + 1], tints[3 * i2 + 2]]));
    }
    let b = get(d, SENSOR, 5)?;
    s.push(known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: vec![opt(1, "1 mm"), opt(2, "2 mm")] }, ""), b[0]));
    for (id, label, on) in [("motion_sync", "Motion Sync", b[1]), ("angle_snap", "Angle snapping", b[2])] {
        s.push(with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), on != 0));
    }
    let b = get(d, POWER, 4)?;
    s.push(known(span("debounce", PERFORMANCE, "Debounce time", 0, 20, 1, "ms"), b[3]));
    let sleeps = [(1, "10 s"), (3, "30 s"), (6, "1 min"), (12, "2 min"), (30, "5 min"), (60, "10 min"), (120, "20 min"), (180, "30 min")];
    s.push(known(unread("sleep", "Power", "Sleep when idle after", Kind::Choice { options: sleeps.map(|o| opt(o.0, o.1)).into() }, ""), b[0]));
    s.push(with(unread("wake", "Power", "Wake up when moved", Kind::Toggle, ""), b[1] != 0));
    s.push(with(unread("dark", LIGHT, "Lights off while moving", Kind::Toggle, ""), b[2] != 0));
    let mut o = actions(&ACTIONS);
    o.extend(key_actions(KEYS));
    s.push(buttons(&SLOTS, o, ALONE, "0070", &[codes(&table(d)?)]));
    // Only checked on the first AJ179.
    if matches!(&i[..4], b"M179" | b"M603") {
        let b = get(d, LAMP, 1)?;
        let mut light = effect("light", "Effect", &EFFECTS.map(|e| e.1));
        if let Some((mode, e)) = EFFECTS.iter().find(|e| e.0 == b[0]) {
            let colors = if *mode == 3 { vec![hex(&b[2..5])] } else { vec![] };
            light = with(light, json!({"effect": e.value, "colors": colors, "speed": (b[1] & 15).min(4) / 2 + 1}));
        }
        s.push(light);
        s.push(known(brightness(4), if b[0] == 0 { Value::Null } else { (b[1] >> 4).into() }));
    }
    s.push(battery(i[9], i[8] != 0));
    Ok(s)
}

/// A change of mode brings back what that mode had saved; sending it again applies the rest.
fn lamp(d: &Dev, was: u8, mode: u8, level: u8, color: &[u8]) -> Result<()> {
    let data = match mode {
        2 => [&[2, level, 7], &PALETTE[..]].concat(),
        3 => [&[3, level], color].concat(),
        _ => vec![mode, level],
    };
    for _ in 0..if was == mode { 1 } else { 2 } {
        put(d, 5, data.len() as u8, &data)?;
    }
    Ok(())
}

pub(super) fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let model = info(d)?;
    match id {
        "rate" => {
            let Some(r) = HZ.iter().find(|h| h.0 == i.n) else { return invalid("unknown rate") };
            put(d, 2, 1, &[r.1])
        }
        "lod" | "motion_sync" | "angle_snap" => {
            let mut b = get(d, SENSOR, 5)?;
            b[["lod", "motion_sync", "angle_snap"].iter().position(|s| *s == id).unwrap_or(0)] = n;
            put(d, 6, 5, &b[..5])
        }
        "sleep" | "wake" | "dark" | "debounce" => {
            let mut b = get(d, POWER, 4)?;
            b[["sleep", "wake", "dark", "debounce"].iter().position(|s| *s == id).unwrap_or(0)] = n;
            put(d, 7, 4, &b[..4])
        }
        "light" => {
            let Some(e) = EFFECTS.iter().find(|e| e.1.value == i.effect) else { return invalid("unknown effect") };
            let b = get(d, LAMP, 1)?;
            // Off keeps no brightness.
            let bright = if b[1] >> 4 == 0 { 4 } else { b[1] >> 4 };
            lamp(d, b[0], e.0, bright << 4 | pace(i, [0, 2, 4]), &i.color)
        }
        "brightness" => {
            let b = get(d, LAMP, 1)?;
            if !(1..=5).contains(&b[0]) {
                return invalid("choose a light effect first");
            }
            lamp(d, b[0], b[0], n << 4 | b[1] & 15, &b[2..5])
        }
        BUTTONS => {
            let mut t = table(d)?;
            remap(&mut [codes(&t)], i, LEFT)?;
            for (_, at, code) in &i.buttons {
                match t[..18].get_mut(3 * at..3 * at + 3) {
                    Some(b) => b.copy_from_slice(&code.to_be_bytes()[1..]),
                    None => return invalid("unknown button"),
                }
            }
            // The vendor app declares 15 bytes, although it sends them all.
            put(d, 9, 15, &t)
        }
        _ => {
            if let Some(at) = place(&COLORS[..6], id) {
                let mut b = get(d, TINTS, 18)?;
                b[3 * at..3 * at + 3].copy_from_slice(&i.color);
                return put(d, 4, 18, &b[..18]);
            }
            let mut b = steps(d)?;
            match (id, place(&DPI[..6], id), scale_of(&model)) {
                ("stages", ..) => {
                    let used = (b[0] & 15) as usize;
                    fill(&mut b[1..], 4, used, n as usize, |b| [word(b, 0), word(b, 2)].iter().any(|v| matches!(v, 0 | 0xffff)));
                    b[0] = (b[0] >> 4).min(n - 1) << 4 | n;
                }
                ("dpi_stage", ..) => b[0] = (n - 1) << 4 | b[0] & 15,
                (_, Some(at), Some((step, first, _))) => {
                    let raw = (i.n / step + first).saturating_sub(1);
                    let y = vertical(word(&b, 1 + 4 * at), word(&b, 3 + 4 * at), raw);
                    b[1 + 4 * at..5 + 4 * at].copy_from_slice(&[raw.to_le_bytes(), y.to_le_bytes()].concat());
                }
                _ => return invalid("unknown setting"),
            }
            // Not the length: every program sends 0x25 for these 25 bytes, and OpenAjazz checked it on the mouse.
            put(d, 3, 0x25, &b)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;
    use std::collections::BTreeMap;

    #[derive(Clone)]
    struct Mem {
        info: Vec<u8>,
        blocks: BTreeMap<u8, Vec<u8>>,
        saved: BTreeMap<u8, Vec<u8>>,
        status: u8,
    }

    fn reply(cmd: u8, status: u8, len: u8, data: &[u8]) -> Vec<Vec<u8>> {
        let mut r = padded(&[&[cmd, status, 1, len], data].concat(), 32);
        r[31] = sum(&r[4..31]);
        vec![vec![0xc0, 1, 90], r]
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 33 && b[0] == 0 && b[2] == 0);
        let (cmd, data) = (b[1], &b[5..32]);
        if m.status != 0 {
            return reply(cmd, m.status, 0, &[0xff]);
        }
        if cmd == INFO {
            return reply(cmd, 0, 11, &m.info);
        }
        if cmd > INFO {
            return reply(cmd, 0, m.blocks[&cmd].len() as u8, &m.blocks[&cmd]);
        }
        assert_eq!((b[3], b[32]), (1, sum(data)));
        let (to, len) = [(RATE, 1), (STEPS, 25), (TINTS, 18), (LAMP, b[4] as usize), (SENSOR, 5), (POWER, 4), (0, 0), (TABLE, 27)][cmd as usize - 2];
        let new = data[..len].to_vec();
        if to == LAMP && m.blocks[&LAMP][0] != new[0] {
            m.saved.insert(m.blocks[&LAMP][0], m.blocks[&LAMP].clone());
            let old = m.saved.get(&new[0]).cloned().unwrap_or(vec![new[0], 0x20, 0, 255, 255]);
            m.blocks.insert(LAMP, old);
        } else {
            m.blocks.insert(to, new);
        }
        reply(cmd, 0, 0, &[])
    }

    fn mem(id: &[u8; 4], sensor: u8) -> Mem {
        let dpi = [24u8, 44, 76, 82, 81, 86].iter().flat_map(|d| [*d, 0, *d, 0]);
        let blocks = [
            (TABLE, vec![0x10, 1, 0, 0x10, 2, 0, 0x10, 4, 0, 0x70, 1, 6, 0x70, 1, 0x19, 0x40, 1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
            (RATE, vec![4]),
            (STEPS, [3].into_iter().chain(dpi).collect()),
            (TINTS, vec![0xe6, 0x16, 0xe6, 0xe0, 0x1d, 0, 0xff, 0xff, 0, 0xf7, 0xf7, 0xff, 0xff, 0xff, 0, 0xff, 0, 0xff]),
            (LAMP, vec![3, 0x42, 1, 2, 3]),
            (SENSOR, vec![2, 0, 0, 1, 0]),
            (POWER, vec![0x1e, 1, 0, 8, 0]),
        ];
        Mem { info: [&id[..], &[0x21, 3, sensor, 1, 1, 100, 1]].concat(), blocks: blocks.into(), saved: BTreeMap::new(), status: 0 }
    }

    #[test]
    fn reads_and_writes() {
        let mut m = Sim::new(mem(b"N625", 0x11), answer).mouse(Proto::Xctech);
        for (id, v) in [("rate", json!(250)), ("stages", json!(3)), ("dpi_stage", json!(1)), ("dpi_1", json!(1200)), ("lod", json!(2)), ("debounce", json!(8)), ("sleep", json!(30)), ("wake", json!(true)), ("dark", json!(false))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!(m.val(BUTTONS)["4"]["n"], json!("00700106"));
        assert!(!m.has("light") && !m.has("dpi_4"));
        m.round(&COLORS);
        m.sim.edit(|s| *s = mem(b"N625", 0x11));
        // The rest of each block travels unchanged.
        assert_eq!(m.set("lod", json!(1)).unwrap().last().unwrap()[1..11], [6, 0, 1, 5, 1, 0, 0, 1, 0, 0]);
        m.set(BUTTONS, json!({"4": {"n": "00100800"}, "6": {"n": "0070032a"}})).unwrap();
        m.sim.edit(|s| assert_eq!(s.blocks[&TABLE][9..], [0x10, 8, 0, 0x70, 1, 0x19, 0x70, 3, 0x2a, 1, 2, 3, 4, 5, 6, 7, 8, 9]));
        assert!(m.set(BUTTONS, json!({"1": {"n": "00100800"}})).is_err());
        // The vertical axis set apart stays; a stage that was never written takes the last one in use.
        m.sim.edit(|s| s.blocks.get_mut(&STEPS).unwrap()[11..25].copy_from_slice(&[70, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 86, 0, 86, 0]));
        assert_eq!(m.set("dpi_3", json!(2000)).unwrap().last().unwrap()[1..5], [3, 0, 1, 0x25]);
        m.set("stages", json!(6)).unwrap();
        m.sim.edit(|s| assert_eq!(s.blocks[&STEPS][9..], [40, 0, 70, 0, 40, 0, 70, 0, 40, 0, 70, 0, 86, 0, 86, 0]));
        // Fewer stages than the active one.
        m.set("dpi_stage", json!(3)).unwrap();
        m.set("stages", json!(2)).unwrap();
        assert_eq!(m.val("dpi_stage"), json!(2));
    }

    #[test]
    fn lights() {
        let mut m = Sim::new(mem(b"M179", 0x95), answer).mouse(Proto::Xctech);
        assert_eq!((m.val("dpi_1"), m.val("brightness")), (json!(1250), json!(4)));
        assert_eq!(m.val("light"), json!({"effect": "static", "colors": ["#010203"], "speed": 2}));
        m.round(&[&COLORS[..], &["light", "brightness"]].concat());
        for (e, colors) in [("off", json!([])), ("breathing_rgb", json!([])), ("static", json!(["#0a0b0c"]))] {
            m.set("light", json!({"effect": e, "colors": colors, "speed": 3})).unwrap();
            let v = m.val("light");
            assert_eq!((&v["effect"], &v["colors"], v["speed"] == 3), (&json!(e), &colors, e == "breathing_rgb"));
        }
        m.set("brightness", json!(1)).unwrap();
        m.sim.edit(|s| assert_eq!(s.blocks[&LAMP], [3, 0x10, 10, 11, 12]));
        // It depends on the effect, so the service can try again.
        m.set("light", json!({"effect": "off", "colors": [], "speed": 1})).unwrap();
        assert!(matches!(m.set("brightness", json!(1)), Err(Error::Invalid(_))));
    }

    #[test]
    fn refuses() {
        let mut m = Sim::new(mem(b"M620", 0x95), answer).mouse(Proto::Xctech);
        assert!(!m.has("dpi_1") && m.has("dpi_color_1"));
        // Six blocks after the information, twice.
        assert_eq!(m.sim.paused(), 2 * 6 * 250);
        m.sim.edit(|s| s.info[10] = 0);
        assert!(m.fails());
        for bad in [mem(b"XXXX", 0x95), Mem { status: 1, ..mem(b"M179", 0x95) }, Mem { status: 2, ..mem(b"M179", 0x95) }] {
            m.sim.edit(|s| *s = bad);
            assert!(m.fails());
        }
        for (at, b) in [(STEPS, vec![0x33; 25]), (STEPS, vec![0; 25]), (TABLE, vec![0; 27]), (SENSOR, vec![1])] {
            m.sim.edit(|s| {
                *s = mem(b"M179", 0x95);
                s.blocks.insert(at, b);
            });
            assert!(m.fails());
        }
    }
}
