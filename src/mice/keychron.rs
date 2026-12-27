// SPDX-FileCopyrightText: 2026 CyberJody
// SPDX-FileCopyrightText: 2026 MeNotSanta
// SPDX-FileCopyrightText: 2026 Daniel
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Keychron M series. Two transports with nearly the same commands: feature reports up to 1000 Hz, numbered output reports on the 8K models.

use super::{compx::battery, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// The M1: also buttons and lighting.
    M1,
    /// Same vendor app and commands as the M1; its button list and effects may differ.
    Basic,
    EightK,
}
use Variant::*;

const SHORT: u8 = 0x51;
const LONG: u8 = 0x52;
const HZ: [u16; 6] = [125, 500, 1000, 2000, 4000, 8000];
const LEFT: u32 = 0x0101_0000;
/// Type and data. `Default` is what the button does from the factory.
const ACTIONS: [Act; 23] = [
    (LEFT, "Left click"), (0x0102_0000, "Right click"), (0x0104_0000, "Middle click"), (0x0108_0000, "Back"), (0x0110_0000, "Forward"), (0x0180_0000, "Double click"), (0x0100_0200, "Scroll up"), (0x0100_fe00, "Scroll down"),
    (0x0100_00fe, "Scroll left"), (0x0100_0002, "Scroll right"), (0x0501_0000, "Cycle DPI"), (0x0502_0000, "DPI up"), (0x0503_0000, "DPI down"), (0x03cd_0000, "Play/pause"), (0x03b5_0000, "Next track"), (0x03b6_0000, "Previous track"),
    (0x03b7_0000, "Stop"), (0x03e2_0000, "Mute"), (0x03e9_0000, "Volume up"), (0x03ea_0000, "Volume down"), (0x0900_0000, "Disabled"), (0, "Default"),
    // Only on the M1.
    (0x080c_9201, "Calculator"),
];
const KEYS: u16 = 0x0200;
const COMBO: &str = "0200";

/// Slot and name of each button. On the 8K models slots 10 and 11 repeat the side wheel.
fn slots(v: Variant) -> &'static [(u8, &'static str)] {
    match v {
        M1 => &[(0, "Left"), (1, "Right"), (2, "Wheel"), (3, NAMES[3]), (4, NAMES[4]), (5, NAMES[5]), (6, NAMES[6]), (7, "Scroll up"), (8, "Scroll down")],
        Basic => &[],
        EightK => &[(0, "Left"), (2, "Right"), (1, "Wheel"), (3, NAMES[3]), (4, NAMES[4]), (5, NAMES[5]), (6, NAMES[6]), (7, NAMES[7]), (8, NAMES[8]), (9, NAMES[9]), (12, NAMES[12]), (13, NAMES[13]), (14, NAMES[14]), (15, NAMES[15])],
    }
}

const EFFECTS: [EffectOpt; 7] = [
    OFF, fx("static", "Static", 1, false, false), BREATHING, fx("rainbow", "Rainbow", 0, true, false), fx("spiral", "Spiral", 0, true, false), fx("snake", "Snake", 1, true, false), fx("christmas", "Christmas", 0, true, false),
];
const SPEEDS: [u8; 3] = [0x14, 0x80, 0xff];

/// Response to a request, with its report number and command in front.
fn ask(d: &Dev, v: Variant, report: u8, cmd: u8, args: &[u8]) -> Result<Vec<u8>> {
    if v == EightK {
        let r = d.io.ask(&[&[0xb3, cmd], args].concat(), 64, 57, |r| r.starts_with(&[0xb4, cmd]) && r[2..].starts_with(args))?;
        return Ok(r);
    }
    let len = if report == LONG { 65 } else { 21 };
    d.set(&[&[report, cmd], args].concat(), len)?;
    let r = d.get(report, len, len)?;
    if r[1] == cmd && r[2..].starts_with(args) { Ok(r) } else { rejected("response to another command") }
}

fn send(d: &Dev, v: Variant, report: u8, cmd: u8, args: &[u8]) -> Result<()> {
    let body = [&[cmd], args].concat();
    if v != EightK {
        d.set(&[&[report], &body[..]].concat(), if report == LONG { 65 } else { 21 })?;
        d.port().pause(6);
        return Ok(());
    }
    let (id, len) = if report == LONG { (0xb3, 64) } else { (0xb5, 21) };
    let r = d.io.ask(&[&[id], &body[..]].concat(), len, 4, |r| r.len() > 3 && r[0] == 0xb6 && (r[1] == cmd || r[1] == 0xe4 && r[3] == cmd))?;
    if r[1] == 0xe4 && r[2] != 0 { rejected("the mouse rejected the command") } else { Ok(()) }
}

/// Settings block: profile, active stage and rate of each connection, five stages, sensor, number of stages, debounce and, on the 8K models, much more.
fn block(d: &Dev, v: Variant) -> Result<Vec<u8>> {
    let r = ask(d, v, SHORT, if v == EightK { 6 } else { 7 }, &[])?;
    let n = r[17] as usize;
    let ok = (1..=5).contains(&n) && r[3..6].iter().all(|s| ((s & 15) as usize) < n) && (0..n).all(|i| word(&r, 6 + 2 * i) >= 50);
    if ok { Ok(r) } else { rejected("the settings block does not have the expected format") }
}

/// On and off as the mouse wants them. 0 would leave the value alone.
fn two(on: bool) -> u8 {
    if on { 1 } else { 2 }
}

const FLAGS: [(&str, &str, u8); 4] = [("ripple", "Ripple control", 4), ("angle_snap", "Angle snapping", 8), ("motion_sync", "Motion Sync", 16), ("wheel_invert", "Invert scrolling", 64)];

/// Each connection has its own rate and stage: cable, receiver and Bluetooth.
fn link(pid: u16) -> usize {
    matches!(pid, 0xd028 | 0xd030 | 0xd031) as usize
}

/// The default of the first button is read as the left click.
pub(super) fn fit(v: &Value) -> Value {
    let mut v = v.clone();
    if v["1"]["n"] == "00000000" {
        v["1"]["n"] = format!("{LEFT:08x}").into();
    }
    v
}

/// Name and function of each slot. An 8K slot with nothing in it is a button that model does not have: it goes without a name.
fn functions(d: &Dev, v: Variant) -> Result<Vec<(&'static str, u32)>> {
    let mut out = vec![];
    for &(slot, name) in slots(v) {
        let r = ask(d, v, LONG, 0x62, &[slot])?;
        let (kind, x) = (r[4], &r[5..8]);
        let code = match (kind, slot, v) {
            (0, 0, _) => LEFT,
            (0, _, EightK) if slot > 2 && x == [0; 3] => {
                out.push(("", 0));
                continue;
            }
            (0, ..) => 0,
            // The byte after a media code means nothing.
            (3, ..) => u32::from_be_bytes([3, x[0], x[1], 0]),
            (2, _, M1) => u32::from_be_bytes([2, 0, x[0], x[1]]),
            // Its keys are not documented.
            (2, ..) => 0xff00_0000,
            _ => u32::from_be_bytes([kind, x[0], x[1], x[2]]),
        };
        out.push((name, code));
    }
    Ok(out)
}

pub(super) fn read(d: &Dev, v: Variant, pid: u16) -> Result<Vec<Setting>> {
    let b = block(d, v)?;
    let (n, now) = (b[17], b[3 + link(pid)]);
    let mut s = vec![];
    if v == EightK {
        s.push(profile(b[51].clamp(1, 5), b[2].saturating_add(1)));
    }
    let hz = &HZ[..if v == EightK && (1..=6).contains(&b[50]) { b[50] as usize } else if v == EightK { 6 } else { 3 }];
    // Up to 1000 Hz the next bit only says the setting is still the factory one.
    s.push(HZ.get((now >> 4 & if v == EightK { 7 } else { 3 }) as usize).map_or(rate(hz), |h| known(rate(hz), *h)));
    s.push(known(nth("dpi_stage", STAGES, "Active stage", n), (now & 15) + 1));
    s.extend((0..n as usize).map(|i| known(stage(i, 100, 26000, 50), word(&b, 6 + 2 * i))));
    s.push(known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: vec![opt(1, "1 mm"), opt(2, "2 mm")] }, ""), b[16] & 3));
    s.extend(FLAGS.map(|(id, label, bit)| with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), b[16] & bit != 0)));
    s.push(known(span("debounce", PERFORMANCE, "Debounce time", 1, 30, 1, "ms"), b[18]));
    if v == EightK {
        s.push(known(choice("sensor", PERFORMANCE, "Sensor mode", &["Basic", "Competitive"]), b[53] & 1));
        s.push(known(span("sleep", "Power", "Sleep when idle after", 1, 240, 1, "min"), b[19]));
        s.push(battery(b[20] & 127, b[20] > 127));
    } else {
        s.push(battery(ask(d, v, SHORT, 6, &[])?[11], false));
    }
    if v != Basic {
        let b = functions(d, v)?;
        let names: Vec<_> = b.iter().map(|b| b.0).collect();
        let mut o = actions(&ACTIONS[..if v == M1 { 23 } else { 22 }]);
        if v == M1 {
            o.extend(key_actions(KEYS));
        }
        s.push(buttons(&names, o, ALONE, if v == M1 { COMBO } else { NO_COMBO }, &[b.iter().map(|b| b.1).collect()]));
    }
    if v == M1 {
        let id = ask(d, v, SHORT, 0x12, &[])?[4] as usize;
        let mut light = effect("light", "Effect", &EFFECTS);
        let mut bright = brightness(100);
        if id == 0 {
            light = with(light, json!({"effect": "off"}));
        } else if let Some(e) = EFFECTS.get(id) {
            // One byte per effect and command: brightness, red, green, blue and speed.
            let t = [0x13, 0x14, 0x15, 0x16, 0x17].map(|c| ask(d, v, SHORT, c, &[]).map(|r| r[1 + id]));
            let [now, r, g, b, speed] = t;
            let speed = match speed? {
                0..0x4e => 1,
                0x4e..0xc3 => 2,
                _ => 3,
            };
            light = with(light, json!({"effect": e.value, "colors": vec![hex(&[r?, g?, b?]); e.colors as usize], "speed": speed}));
            bright = with(bright, (now? as u32 * 100 + 127) / 255);
        }
        s.extend([light, bright]);
    }
    Ok(s)
}

/// The battery alone, asked as in `read`, after what says there that the mouse is awake. Empty if there is nothing to save.
pub(super) fn charge(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    if v == Basic {
        return Ok(vec![]);
    }
    let b = block(d, v)?;
    if v == EightK {
        return Ok(vec![profile(b[51].clamp(1, 5), b[2].saturating_add(1)), battery(b[20] & 127, b[20] > 127)]);
    }
    Ok(vec![battery(ask(d, v, SHORT, 6, &[])?[11], false)])
}

pub(super) fn write(d: &Dev, v: Variant, pid: u16, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let put = |cmd, args: &[u8]| send(d, v, SHORT, cmd, args);
    if let Some((_, _, bit)) = FLAGS.iter().find(|f| f.0 == id) {
        let mut b = block(d, v)?;
        b[16] = if n != 0 { b[16] | bit } else { b[16] & !bit };
        return sensor(d, v, &b);
    }
    match id {
        "profile" => put(0x0e, &[n - 1, block(d, v)?[51].clamp(1, 5)]),
        "rate" => {
            let Some(r) = HZ.iter().position(|h| *h == i.n) else { return invalid("unknown rate") };
            let b = block(d, v)?;
            let mut now = [3, 4, 5].map(|at| b[at] >> 4 & if v == EightK { 7 } else { 3 });
            now[link(pid)] = r as u8;
            // After the connections, the list of rates. The 8K models do not send the one of Bluetooth.
            if v == EightK { put(0x41, &[now[0], now[1], 0, 1, 2, 3, 4, 5, 6]) } else { put(0x41, &[&now[..], &[125, 0, 0xf4, 1, 0xe8, 3]].concat()) }
        }
        "lod" => {
            let mut b = block(d, v)?;
            b[16] = b[16] & !3 | n;
            sensor(d, v, &b)
        }
        "sensor" => {
            let mut b = block(d, v)?;
            b[53] = n;
            sensor(d, v, &b)
        }
        "debounce" => put(0x43, &[n]),
        "sleep" => put(0x0a, &[1, n]),
        BUTTONS => {
            let order = remap(&mut [functions(d, v)?.iter().map(|b| b.1).collect()], i, LEFT)?;
            for (_, at, code) in &order {
                let [kind, x, y, z] = code.to_be_bytes();
                let (Some(slot), x) = (slots(v).get(*at), if kind == 2 { [y, z, 0] } else { [x, y, z] }) else { return invalid("unknown button") };
                // For the default function the 8K mouse replaces these zeros with what the button does.
                send(d, v, LONG, 0x52, &[slot.0, 0, kind, x[0], x[1], x[2]])?;
            }
            Ok(())
        }
        "light" => {
            let Some(e) = EFFECTS.iter().position(|e| e.value == i.effect) else { return invalid("unknown effect") };
            let e = e as u8;
            if e != 0 {
                let bright = ask(d, v, SHORT, 0x13, &[])?[1 + e as usize].max(0x0c);
                put(0x22, &[1, e])?;
                put(0x23, &[1, e, bright])?;
                put(0x27, &[1, e, if EFFECTS[e as usize].speed { pace(i, SPEEDS) } else { SPEEDS[1] }])?;
                if EFFECTS[e as usize].colors > 0 {
                    put(0x28, &[1, e, i.color[0], i.color[1], i.color[2]])?;
                }
                return Ok(());
            }
            put(0x22, &[1, 0])
        }
        "brightness" => {
            let e = ask(d, v, SHORT, 0x12, &[])?[4];
            if !(1..=6).contains(&e) {
                return invalid("choose a light effect first");
            }
            // The vendor app never goes below this.
            put(0x23, &[1, e, scale(n, 255).max(0x0c)])
        }
        _ => {
            let mut b = block(d, v)?;
            b[3..6].iter_mut().for_each(|s| *s &= 15);
            if let Some(at) = place(&DPI[..5], id) {
                b[6 + 2 * at..8 + 2 * at].copy_from_slice(&i.n.to_le_bytes());
            } else if id == "dpi_stage" {
                b[3 + link(pid)] = n - 1;
            } else {
                return invalid("unknown setting");
            }
            put(0x40, &[&b[3..16], &b[17..18]].concat())
        }
    }
}

/// Sensor options always go together.
fn sensor(d: &Dev, v: Variant, b: &[u8]) -> Result<()> {
    let on = |bit| two(b[16] & bit != 0);
    let mut x = vec![b[16] & 3, on(4), on(8), on(16), 0, 1 + (b[16] >> 6 & 1)];
    if v == EightK {
        x.extend([0, 1 + (b[53] & 1), 0, 0]);
    }
    send(d, v, SHORT, 0x42, &x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    #[derive(Clone)]
    struct Mem {
        block: Vec<u8>,
        buttons: Vec<[u8; 5]>,
        effect: u8,
        table: [[u8; 6]; 5],
        refuse: bool,
    }

    fn settings(m: &mut Mem, x: &[u8]) {
        match x[0] {
            0x0a if x[1] == 1 => m.block[19] = x[2],
            0x0e => m.block[2] = x[1],
            0x22 => m.effect = x[2],
            0x23 => m.table[0][x[2] as usize - 1] = x[3],
            0x27 => m.table[4][x[2] as usize - 1] = x[3],
            0x28 => (1..4).for_each(|c| m.table[c][x[2] as usize - 1] = x[2 + c]),
            0x40 => {
                for i in 0..3 {
                    m.block[3 + i] = m.block[3 + i] & 0x70 | x[1 + i];
                }
                m.block[6..16].copy_from_slice(&x[4..14]);
                assert_eq!(x[14], 5);
            }
            0x41 => (0..2).for_each(|i| m.block[3 + i] = m.block[3 + i] & 15 | x[1 + i] << 4),
            0x42 => {
                let on = |b: u8, bit: u8| if b == 1 { bit } else { 0 };
                m.block[16] = x[1] | on(x[2], 4) | on(x[3], 8) | on(x[4], 16) | (x[6] - 1) << 6;
                m.block[53] = x[8].saturating_sub(1);
            }
            0x43 => m.block[18] = x[1],
            0x52 => m.buttons[x[1] as usize].copy_from_slice(&[&[0], &x[3..7]].concat()),
            c => panic!("command {c:02x}"),
        }
    }

    fn m1(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!(b.len(), if b[0] == 0x52 { 65 } else { 21 });
        let r = match b[1] {
            6 => vec![0x51, 6, 1, 0, 0x34, 0x34, 0x35, 0xd0, 0, 1, 0, 100, 2],
            7 => m.block.clone(),
            0x12 => vec![0x51, 0x12, 1, 6, m.effect, 0xff, 0xff, 0xcf],
            c @ 0x13..=0x17 => [&[0x51, c], &m.table[c as usize - 0x13][..]].concat(),
            0x62 => [&b[..3], &m.buttons[b[2] as usize][..]].concat(),
            _ => {
                settings(m, &b[1..]);
                return vec![];
            }
        };
        vec![padded(&r, b.len())]
    }

    fn eight(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        let r = match (b[0], b[1]) {
            (0xb3, 6) => [&[0xb4], &m.block[1..]].concat(),
            (0xb3, 0x62) => [&[0xb4, 0x62, b[2]], &m.buttons[b[2] as usize][..]].concat(),
            (id, c) => {
                assert_eq!((id, b.len()), if c == 0x52 { (0xb3, 64) } else { (0xb5, 21) });
                if !m.refuse {
                    settings(m, &b[1..]);
                }
                return vec![vec![1, 0, 0, 0], padded(&[0xb6, 0xe4, if m.refuse { 7 } else { 0 }, c], 21)];
            }
        };
        vec![padded(&r, 64)]
    }

    fn mem(cmd: u8) -> Mem {
        // Factory block of the M1.
        let mut block = padded(&[0x51, cmd, 0, 0x60, 0x60, 0x40, 0x90, 1, 0x20, 3, 0x40, 6, 0x80, 0x0c, 0x88, 0x13, 0x35, 5, 8], 64);
        if cmd == 6 {
            block[19..21].copy_from_slice(&[30, 0x80 | 85]);
            block[3..6].copy_from_slice(&[0x33, 0x33, 0]);
            (block[50], block[51]) = (6, 5);
        }
        Mem { block, buttons: vec![[0, 0, 0xff, 0xff, 0xff]; 16], effect: 3, table: [[0xff; 6], [0xff; 6], [0; 6], [0; 6], [0x80; 6]], refuse: false }
    }

    fn mouse(v: Variant) -> SimMouse<Mem> {
        let mut mem = mem(if v == EightK { 6 } else { 7 });
        if v == EightK {
            mem.buttons[9] = [0; 5];
            mem.buttons[5] = [0, 3, 0xe9, 0, 0xff];
        }
        Sim::new(mem, if v == EightK { eight } else { m1 }).mouse(Proto::Keychron(v))
    }

    #[test]
    fn wired_m1() {
        let mut m = mouse(M1);
        // The factory rate index is 2, 1000 Hz, with the unwritten flag on top.
        for (id, v) in [("rate", json!(1000)), ("dpi_stage", json!(1)), ("dpi_5", json!(5000)), ("lod", json!(1)), ("ripple", json!(true)), ("angle_snap", json!(false)), ("motion_sync", json!(true)), ("debounce", json!(8)), ("battery", json!("100 %")), ("light", json!({"effect": "rainbow", "colors": [], "speed": 2})), ("brightness", json!(100))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        // Frames captured from the vendor app.
        let one = |s: Result<Vec<Vec<u8>>>, n: usize| s.unwrap().pop().unwrap()[..n].to_vec();
        assert_eq!(one(m.set("dpi_stage", json!(3)), 16), [0x51, 0x40, 2, 0, 0, 0x90, 1, 0x20, 3, 0x40, 6, 0x80, 0x0c, 0x88, 0x13, 5]);
        assert_eq!(one(m.set("rate", json!(500)), 12), [0x51, 0x41, 1, 2, 0, 0x7d, 0, 0xf4, 1, 0xe8, 3, 0]);
        assert_eq!(one(m.set("lod", json!(2)), 8), [0x51, 0x42, 2, 1, 2, 1, 0, 1]);
        assert_eq!(one(m.set("debounce", json!(11)), 3), [0x51, 0x43, 11]);
        let light = m.set("light", json!({"effect": "breathing", "colors": ["#123456"], "speed": 3})).unwrap();
        assert_eq!(light[1..].iter().map(|b| b[..7].to_vec()).collect::<Vec<_>>(), [[0x51, 0x22, 1, 2, 0, 0, 0], [0x51, 0x23, 1, 2, 0xff, 0, 0], [0x51, 0x27, 1, 2, 0xff, 0, 0], [0x51, 0x28, 1, 2, 0x12, 0x34, 0x56]]);
        assert_eq!(one(m.set(BUTTONS, json!({"4": {"n": "0200030e"}})), 7), [0x52, 0x52, 3, 0, 2, 3, 0x0e]);
        assert_eq!(m.val(BUTTONS)["4"], json!({"n": "0200030e"}));
        assert_eq!(one(m.set(BUTTONS, json!({"5": {"n": "080c9201"}})), 8), [0x52, 0x52, 4, 0, 8, 0x0c, 0x92, 1]);
        assert!(m.set(BUTTONS, json!({"1": {"n": "01020000"}})).is_err());
        m.round(&["light", "brightness"]);
        m.set("light", json!({"effect": "off", "colors": [], "speed": 1})).unwrap();
        assert!(matches!(m.set("brightness", json!(50)), Err(Error::Invalid(_))));
    }

    #[test]
    fn eight_thousand() {
        let mut m = mouse(EightK);
        for (id, v) in [("profile", json!(1)), ("rate", json!(2000)), ("dpi_stage", json!(4)), ("sleep", json!(30)), ("sensor", json!(0)), ("battery", json!("85 %, charging"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        let b = m.val(BUTTONS);
        assert_eq!((b.as_object().unwrap().len(), &b["6"]["n"]), (13, &json!("03e90000")));
        assert_eq!(m.set("profile", json!(4)).unwrap().pop().unwrap()[..4], [0xb5, 0x0e, 3, 5]);
        assert_eq!(m.set("rate", json!(8000)).unwrap().pop().unwrap()[..11], [0xb5, 0x41, 5, 3, 0, 1, 2, 3, 4, 5, 6]);
        // A button that reads as missing does not move the numbers of the rest.
        assert!(b.get("10").is_none() && b.get("11").is_some());
        for n in ["01020000", "00000000"] {
            assert_eq!(m.set(BUTTONS, json!({"11": {"n": n}})).unwrap().pop().unwrap()[..5], [0xb3, 0x52, 12, 0, (n != "00000000") as u8]);
        }
        // Through the receiver, its own rate and stage.
        let (d, set) = (m.sim.dev(), |n| Input { n, ..Default::default() });
        write(&d, EightK, 0xd028, "rate", &set(500)).unwrap();
        write(&d, EightK, 0xd028, "dpi_stage", &set(2)).unwrap();
        m.sim.edit(|m| assert_eq!(m.block[3..6], [0x53, 0x11, 0]));
        // Slots go in the order of the mouse: the wheel before the right button.
        assert_eq!(m.set(BUTTONS, json!({"3": {"n": "01010000"}})).unwrap().pop().unwrap()[..8], [0xb3, 0x52, 1, 0, 1, 1, 0, 0]);
        // Of a default it says what the button does, which only the mouse knows.
        m.round(&["buttons"]);
        m.sim.edit(|m| m.refuse = true);
        assert!(m.set("sleep", json!(20)).is_err());
        m.sim.edit(|m| m.block[17] = 9);
        assert!(m.fails());
    }

    #[test]
    fn models_not_tested_by_the_source() {
        let mut m = mouse(Basic);
        assert!(!m.has(BUTTONS) && !m.has("light"));
        m.round(&[]);
    }
}
