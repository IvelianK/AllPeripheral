// SPDX-FileCopyrightText: 2026 Mert Cobanov
// SPDX-FileCopyrightText: 2026 evoziosk
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! ATK and VXE mice using the protocol ATK Hub calls "BitMouse".

use super::{compx::battery, *};

/// Command recipient: 0 the device itself, 1 the mouse behind the receiver.
pub(super) type Target = u8;

/// Command, declared length and data length.
type Cmd = (u8, u8, u8);
const CONFIG: Cmd = (9, 19, 17);
const MEMORY: Cmd = (0x17, 10, 13);
const IDENTITY: Cmd = (0x4a, 8, 6);
const SET_DPI: Cmd = (2, 12, 10);
const SET_LIGHT: Cmd = (0x14, 6, 3);
const SET_BUTTON: Cmd = (5, 8, 5);
const fn one(cmd: u8) -> Cmd {
    (cmd, 3, 1)
}
const fn query(cmd: u8) -> Cmd {
    (cmd, 2, 1)
}

/// Where each thing lives in memory.
const DPI_AT: u8 = 1;
const SENSOR_AT: u8 = 74;
const LIGHT_AT: u8 = 76;
const BUTTONS_AT: u8 = 82;

const RATES: [(u16, u8); 7] = [(125, 3), (250, 2), (500, 1), (1000, 0), (2000, 6), (4000, 5), (8000, 4)];
/// Toggles: position in the configuration and command that changes them.
const FLAGS: [(&str, &str, usize, u8); 3] = [("motion_sync", "Motion Sync", 6, 0x0d), ("angle_snap", "Angle snapping", 7, 0x0b), ("ripple", "Ripple control", 8, 0x0c)];
const LEFT: u32 = 0x0101_0000;
/// DPI functions are missing: the mouse does not report afterwards which one it was.
const ACTIONS: [Act; 9] = [
    (LEFT, "Left click"), (0x0102_0000, "Right click"), (0x0104_0000, "Middle click"), (0x0108_0000, "Back"), (0x0110_0000, "Forward"), (0x0a00_0000, "DPI lock"), (0x0900_0000, "Cycle profile"),
    (0x0700_0000, "Cycle polling rate"), (0x0800_0000, "Toggle light"),
];
const SLOTS: [&str; 5] = ["Left", "Right", "Wheel", "Back", "Forward"];

fn frame(to: Target, (cmd, params, len): Cmd, data: &[u8]) -> Vec<u8> {
    let mut b = padded(&[&[8, 0, 0x72, params, 0, to, cmd, len], data].concat(), 64);
    b[1] = b[2..].iter().fold(0, |s, x| s.wrapping_add(*x));
    b
}

/// Response data, at least `min` bytes.
fn ask(d: &Dev, to: Target, cmd: Cmd, data: &[u8], min: usize) -> Result<Vec<u8>> {
    let echo = if cmd == MEMORY { data } else { &[] };
    let r = d.io.ask(&frame(to, cmd, data), 64, 7, |r| r.len() > 7 && r[..2] == [8, 0x72] && r[2] != 0x73 && r[5] == cmd.0 && (r[2] == 0xff || r[7..].starts_with(echo)))?;
    if r[2] == 0xff {
        return rejected("command rejected");
    }
    let data = &r[7..];
    if data.len() < min { rejected("incomplete response") } else { Ok(data.to_vec()) }
}

fn memory(d: &Dev, to: Target, at: u8, len: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let n = (len - out.len()).min(10);
        let r = ask(d, to, MEMORY, &[at + out.len() as u8, 0, n as u8], 3 + n)?;
        out.extend_from_slice(&r[3..3 + n]);
    }
    Ok(out)
}

struct Stages {
    active: usize,
    /// Both axes and the color of each one.
    list: Vec<[u8; 7]>,
}

fn stages(d: &Dev, to: Target) -> Result<Stages> {
    let b = memory(d, to, DPI_AT, 66)?;
    let list = b[2..].as_chunks::<8>().0.iter().take_while(|s| s[..2] != [0, 0]).map(|s| [s[0], s[1], s[2], s[3], s[4], s[5], s[6]]).collect::<Vec<_>>();
    if b[1] > 8 || b[0] as usize >= list.len() { rejected("the DPI table does not have the expected format") } else { Ok(Stages { active: b[0] as usize, list }) }
}

/// Light, sensor mode, profiles and buttons are only known for the ATK A9 Pro Max 2.0.
fn full(d: &Dev, to: Target) -> bool {
    ask(d, to, IDENTITY, &[], 6).is_ok_and(|r| matches!(r[1..6], [2, 1 | 14 | 27, 0, 0, 0]))
}

fn codes(d: &Dev, to: Target) -> Result<Vec<u32>> {
    let b = memory(d, to, BUTTONS_AT, 25)?;
    Ok(b.as_chunks::<5>().0.iter().enumerate().map(|(i, b)| if b[0] == 0 { ACTIONS[i].0 } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) }).collect())
}

fn pick(id: &'static str, group: &'static str, label: &str, list: &[(u16, &str)], now: impl Into<Value>) -> Setting {
    known(unread(id, group, label, Kind::Choice { options: list.iter().map(|o| opt(o.0, o.1)).collect() }, ""), now)
}

pub(super) fn read(d: &Dev, to: Target) -> Result<Vec<Setting>> {
    let c = ask(d, to, CONFIG, &[], 12)?;
    let mut s = vec![known(rate(&RATES.map(|r| r.0)), RATES.iter().find(|r| r.1 == c[2]).map_or(0, |r| r.0))];
    if let Ok(t) = stages(d, to) {
        s.push(known(nth("dpi_stage", STAGES, "Active stage", t.list.len() as u8), t.active + 1));
        s.extend(t.list.iter().enumerate().map(|(i, b)| known(stage(i, 50, 26000, 50), word(b, 0))));
    }
    s.push(Setting { help: "1 to 11. On most mice it ranges from 0.7 to 1.7 mm.", ..known(span("lod", PERFORMANCE, "Lift-off distance level", 1, 11, 1, ""), c[5] as u16 + 1) });
    s.push(pick("debounce", PERFORMANCE, "Debounce time", &[(0, "0 ms"), (1, "1 ms"), (2, "2 ms"), (4, "4 ms"), (8, "8 ms"), (15, "15 ms"), (20, "20 ms")], c[11]));
    s.extend(FLAGS.map(|(id, label, at, _)| known(unread(id, PERFORMANCE, label, Kind::Toggle, ""), match c[at] { 0 => json!(false), 1 => json!(true), _ => Value::Null })));
    let sleeps = [(30, "30 s"), (60, "1 min"), (120, "2 min"), (180, "3 min"), (300, "5 min"), (1200, "20 min"), (1500, "25 min"), (1800, "30 min")];
    s.push(pick("sleep", "Power", "Sleep when idle after", &sleeps, word(&c, 9)));
    if full(d, to) {
        s.insert(0, profile(4, c[0].saturating_add(1)));
        s.push(pick("sensor", PERFORMANCE, "Sensor mode", &[(0, "Basic"), (4, "Competitive"), (5, "Max competitive")], memory(d, to, SENSOR_AT, 1)?[0]));
        let l = memory(d, to, LIGHT_AT, 3)?;
        s.push(pick("led", LIGHT, "DPI light", &[(0, "Off"), (2, "Static"), (1, "Breathing")], l[0]));
        if l[0] != 0 {
            s.push(pick("led_brightness", LIGHT, "DPI light brightness", &[(85, "Low"), (170, "Medium"), (255, "High")], l[1]));
            s.push(pick("led_speed", LIGHT, "Breathing speed", &[(10, "1"), (15, "2"), (20, "3")], l[2]));
        }
        s.push(buttons(&SLOTS, actions(&ACTIONS), ALONE, NO_COMBO, &[codes(d, to)?]));
    }
    let level = ask(d, to, query(7), &[], 1).map_or(255, |r| r[0]);
    s.push(battery(level, ask(d, to, query(0x0f), &[], 1).is_ok_and(|r| r[0] == 1)));
    Ok(s)
}

/// The battery alone, asked as in `read`, after what says there that the mouse is awake.
pub(super) fn charge(d: &Dev, to: Target, last: &[Setting]) -> Result<Vec<Setting>> {
    let c = ask(d, to, CONFIG, &[], 12)?;
    let level = ask(d, to, query(7), &[], 1).map_or(255, |r| r[0]);
    let mut s = vec![battery(level, ask(d, to, query(0x0f), &[], 1).is_ok_and(|r| r[0] == 1))];
    s.extend(last.iter().any(|s| s.id == "profile").then(|| profile(4, c[0].saturating_add(1))));
    Ok(s)
}

pub(super) fn write(d: &Dev, to: Target, id: &str, i: &Input) -> Result<()> {
    let send = |cmd, data: &[u8]| ask(d, to, cmd, data, 0).map(drop);
    let n = i.n as u8;
    let put = |t: &Stages, at: usize, dpi: [u8; 4], active: bool| send(SET_DPI, &[&[at as u8][..], &dpi, &t.list[at][4..], &[0, active as u8]].concat());
    if let Some(at) = place(&DPI, id) {
        let t = stages(d, to)?;
        if at >= t.list.len() {
            return rejected("that stage is no longer in use");
        }
        let [a, b] = i.n.to_le_bytes();
        return put(&t, at, [a, b, a, b], at == t.active);
    }
    if let Some(f) = FLAGS.iter().find(|f| f.0 == id) {
        return send(one(f.3), &[n]);
    }
    match id {
        "profile" => send(one(0x0a), &[n - 1]),
        "rate" => match RATES.iter().find(|r| r.0 == i.n) {
            Some(r) => send(one(1), &[r.1]),
            None => invalid("unknown rate"),
        },
        "dpi_stage" => {
            let (t, at) = (stages(d, to)?, i.n as usize - 1);
            match t.list.get(at) {
                Some(s) => put(&t, at, [s[0], s[1], s[2], s[3]], true),
                None => rejected("that stage is no longer in use"),
            }
        }
        "lod" => send((3, 4, 2), &[0, n - 1]),
        "debounce" => send(one(0x16), &[n]),
        "sleep" => send((0x15, 5, 2), &i.n.to_le_bytes()),
        "sensor" => send(one(0x1f), &[n]),
        "led" | "led_brightness" | "led_speed" => {
            let l = memory(d, to, LIGHT_AT, 3)?;
            let or = |v: u8, v2| if v == 0 { v2 } else { v };
            send(SET_LIGHT, &match id {
                "led" if n == 0 => [0; 3],
                "led" => [n, or(l[1], 255), or(l[2], 15)],
                _ if l[0] == 0 => return invalid("turn on the DPI light first"),
                "led_brightness" => [l[0], n, l[2]],
                _ => [l[0], l[1], n],
            })
        }
        BUTTONS => {
            let order = remap(&mut [codes(d, to)?], i, LEFT)?;
            order.iter().try_for_each(|(_, at, code)| send(SET_BUTTON, &[&[*at as u8][..], &code.to_be_bytes()].concat()))
        }
        _ => invalid("unknown setting"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    #[derive(Clone)]
    struct Nk {
        config: [u8; 17],
        mem: [u8; 128],
        ident: [u8; 6],
        to: u8,
        fail: bool,
    }

    fn answer(m: &mut Nk, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 64 && b[0] == 8 && b[2] == 0x72 && b[5] == m.to && b[1] == b[2..].iter().fold(0u8, |s, x| s.wrapping_add(*x)));
        let reply = |status: u8, data: &[u8]| padded(&[&[8, 0x72, status, 0, b[5], b[6], b[7]], data].concat(), 64);
        if m.fail {
            return vec![reply(0xff, &[])];
        }
        let p = &b[8..];
        let r = match b[6] {
            1 => { m.config[2] = p[0]; vec![] }
            2 => {
                let at = 3 + 8 * p[0] as usize;
                m.mem[at..at + 7].copy_from_slice(&p[1..8]);
                if p[9] == 1 { m.mem[1] = p[0]; }
                vec![]
            }
            3 => { m.config[5] = p[1]; vec![] }
            5 => { let at = 82 + 5 * p[0] as usize; m.mem[at..at + 4].copy_from_slice(&p[1..5]); vec![] }
            7 => vec![100],
            9 => m.config.to_vec(),
            0x0a => { m.config[0] = p[0]; vec![] }
            0x0b => { m.config[7] = p[0]; vec![] }
            0x0c => { m.config[8] = p[0]; vec![] }
            0x0d => { m.config[6] = p[0]; vec![] }
            0x0f => vec![1],
            0x14 => { m.mem[76..79].copy_from_slice(&p[..3]); vec![] }
            0x15 => { m.config[9..11].copy_from_slice(&p[..2]); vec![] }
            0x16 => { m.config[11] = p[0]; vec![] }
            0x17 => [&p[..3], &m.mem[p[0] as usize..][..p[2] as usize]].concat(),
            0x1f => { m.mem[74] = p[0]; vec![] }
            0x4a => m.ident.to_vec(),
            c => panic!("command {c:02x}"),
        };
        // The notice of a change made with the DPI button arrives on the same queue.
        vec![reply(0x73, &[9, 9]), reply(0, &r)]
    }

    fn mouse(to: u8, ident: [u8; 6]) -> SimMouse<Nk> {
        let mut mem = [0; 128];
        mem[1..3].copy_from_slice(&[1, 8]);
        for (i, dpi) in [800u16, 1600, 3200].iter().enumerate() {
            let [a, b] = dpi.to_le_bytes();
            mem[3 + 8 * i..10 + 8 * i].copy_from_slice(&[a, b, a, b, 3, 2, 1]);
        }
        mem[92] = 0;
        // Configuration of an A9 Plus NK captured by atkctl.
        let config = [0, 0, 0, 1, 0, 5, 1, 0, 0, 0x78, 0, 4, 0, 0, 0, 0, 0];
        Sim::new(Nk { config, mem, ident, to, fail: false }, answer).mouse(Proto::BitMouse(to))
    }

    #[test]
    fn read_values() {
        let mut m = mouse(1, [0, 2, 13, 0, 0, 0]);
        for (id, v) in [("rate", json!(1000)), ("dpi_stage", json!(2)), ("dpi_3", json!(3200)), ("lod", json!(6)), ("motion_sync", json!(true)), ("sleep", json!(120)), ("debounce", json!(4)), ("battery", json!("100 %, charging"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert!(["profile", "led", "sensor", BUTTONS, "dpi_4"].iter().all(|id| !m.has(id)));
        m.round(&[]);
        let mut m = mouse(0, [0, 2, 14, 0, 0, 0]);
        assert!(m.has("profile") && !m.has("led_speed"));
        m.round(&[]);
        assert!(m.set("led", json!(1)).is_ok() && m.has("led_speed"));
        m.round(&["led"]);
    }

    #[test]
    fn frames() {
        // The atkctl examples: 120 s sleep through the receiver, and rate.
        let b = frame(1, (0x15, 5, 2), &[0x78, 0]);
        assert_eq!((b.len(), &b[..10]), (64, &[8, 0x07, 0x72, 5, 0, 1, 0x15, 2, 0x78, 0][..]));
        let mut m = mouse(0, [0, 2, 1, 0, 0, 0]);
        let mut last = |id: &str, v: Value| m.set(id, v).unwrap().pop().unwrap()[3..20].to_vec();
        assert_eq!(last("rate", json!(8000))[..6], [3, 0, 0, 1, 1, 4]);
        assert_eq!(last("dpi_2", json!(26000))[..15], [12, 0, 0, 2, 10, 1, 0x90, 0x65, 0x90, 0x65, 3, 2, 1, 0, 1]);
        assert_eq!(last("dpi_stage", json!(1))[..15], [12, 0, 0, 2, 10, 0, 0x20, 3, 0x20, 3, 3, 2, 1, 0, 1]);
        assert_eq!(last("lod", json!(11))[..7], [4, 0, 0, 3, 2, 0, 10]);
        assert_eq!(last("led", json!(2))[..8], [6, 0, 0, 0x14, 3, 2, 255, 15]);
        assert_eq!(last("led", json!(0))[..8], [6, 0, 0, 0x14, 3, 0, 0, 0]);
        assert_eq!(last(BUTTONS, json!({"4": {"n": "0a000000"}}))[..10], [8, 0, 0, 5, 5, 3, 0x0a, 0, 0, 0]);
        assert!(m.set(BUTTONS, json!({"1": {"n": "01020000"}})).is_err());
    }

    #[test]
    fn doubtful_data() {
        let mut m = mouse(0, [0, 2, 1, 0, 0, 0]);
        m.sim.edit(|m| m.mem[1] = 3);
        assert!(!m.has("dpi_1"));
        assert!(write(&m.sim.dev(), 0, "dpi_1", &Input { n: 800, ..Default::default() }).is_err());
        assert!(write(&m.sim.dev(), 0, "led_speed", &Input { n: 10, ..Default::default() }).is_err());
        m.all();
        m.sim.edit(|m| m.fail = true);
        assert!(read(&m.sim.dev(), 0).is_err());
    }
}
