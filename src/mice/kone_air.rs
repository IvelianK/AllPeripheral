// SPDX-FileCopyrightText: 2026 Bl4ckspell7
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! ROCCAT Kone Pro Air. From konectl.
//! Pairing, the lift-off calibration and the factory reset exist and are never used.

use super::{compx::battery, *};

const RATES: [u16; 4] = [1000, 500, 250, 125];
const SENSOR: usize = 20;
const LIGHTS: usize = 11;
const CODES: usize = 28;
const ENTRIES: usize = 24;

const EFFECTS: [(EffectOpt, u8); 7] = [
    (OFF, 0), (fx("static", "Static", 2, false, false), 1), (fx("breathing", "Breathing", 2, true, false), 2), (fx("heartbeat", "Heartbeat", 2, true, false), 5), (WAVE, 6), (fx("blink", "Blink", 2, true, false), 8),
    (fx("aimo", "AIMO", 0, false, false), 9),
];
/// It goes from 1 to 11.
const SPEEDS: [u8; 3] = [3, 6, 9];

const LEFT: u32 = 0x4000_0100;
const RIGHT: u32 = 0x4000_0200;
const EASY_SHIFT: u32 = 0x4500_0000;
/// Function and the three bytes of its entry.
const ACTIONS: [Act; 26] = [
    (LEFT, "Left click"), (RIGHT, "Right click"), (0x4000_0300, "Middle click"), (0x4000_0600, "Double click"), (0x4000_0400, "Back"), (0x4000_0500, "Forward"), (0x4000_0700, "Scroll up"), (0x4000_0800, "Scroll down"), (0x4200_0000, "Cycle DPI"),
    (0x5200_0000, "DPI up"), (0x5300_0000, "DPI down"), (0x4100_0000, "Cycle profile"), (0x4600_0000, "Next profile"), (0x4700_0000, "Previous profile"), (EASY_SHIFT, "Easy-Shift"), (0x4002_cd00, "Play/pause"), (0x4002_b700, "Stop"),
    (0x4002_b500, "Next track"), (0x4002_b600, "Previous track"), (0x4002_e200, "Mute"), (0x4002_e900, "Volume up"), (0x4002_ea00, "Volume down"), (0x4002_2102, "Browser search"), (0x4002_2702, "Browser refresh"), (0x4002_2602, "Browser stop"),
    (0, "Disabled"),
];
const KEYS: u16 = 0x4001;
/// With what they do after a factory reset, when the mouse returns ones.
const SLOTS: [(&str, u32); 8] = [
    ("Left", LEFT), ("Right", RIGHT), ("Wheel", 0x4000_0300), ("Back", 0x4000_0400), ("Forward", 0x4000_0500), ("Profile button", 0x4100_0000), ("Scroll up", 0x4000_0700), ("Scroll down", 0x4000_0800),
];
const PROFILE_BUTTON: usize = 5;

fn call(d: &Dev, data: &[u8]) -> Result<Vec<u8>> {
    let ask = || d.io.ask(&[&[0], data].concat(), 65, 64, |r| r.starts_with(&data[..2]));
    // It sometimes drops a request, and all of them can be repeated.
    let r = match ask() {
        Err(Error::Offline) => ask()?,
        r => r?,
    };
    match (r[2..5] == [3, 0, 0xec], r[5], r[6]) {
        (true, 0xfa, 0x0d) => Err(Error::Offline),
        (true, 0xfa, _) => rejected("the mouse rejected the command"),
        _ => Ok(r),
    }
}

fn put(d: &Dev, data: &[u8]) -> Result<()> {
    let r = call(d, data)?;
    d.port().pause(40);
    if r[4..6] == [0xec, 0xac] { Ok(()) } else { rejected("the mouse rejected the command") }
}

fn block(d: &Dev, cmd: u8, len: usize) -> Result<Vec<u8>> {
    let r = call(d, &[0x90, cmd])?;
    if r[2] as usize == len { Ok(r[4..4 + len].to_vec()) } else { rejected("configuration of unknown size") }
}

/// Sensor settings of the active profile, which start with its number.
fn sensor(d: &Dev) -> Result<Vec<u8>> {
    let r = call(d, &[0x90, 0, 4, 0, 0x18, 0x25, 0x51, 0x32])?;
    match (r[2], r[10]) {
        (0x26, 1..=5) => Ok([&r[10..29], &r[41..42]].concat()),
        // The receiver, while the mouse sleeps.
        (0x39, _) => Err(Error::Offline),
        _ => rejected("unknown profile"),
    }
}

fn dpi(b: &[u8], i: usize) -> u16 {
    word(b, 4 + 2 * i).saturating_mul(50)
}

/// Functions, and what the ones that need it send in each layer.
struct Map {
    codes: Vec<u8>,
    entries: [Vec<u8>; 2],
}

impl Map {
    fn read(d: &Dev) -> Result<Map> {
        Ok(Map { codes: block(d, 2, CODES)?, entries: [block(d, 4, ENTRIES)?, block(d, 5, ENTRIES)?] })
    }

    fn code(&self, layer: usize, at: usize) -> u32 {
        let e = &self.entries[layer][3 * at..3 * at + 3];
        match (self.codes[8 * layer + at], e) {
            (0xff, [0xff, 0xff, 0xff]) => if layer == 0 { SLOTS[at].1 } else { 0 },
            (code, [0xff, 0xff, 0xff]) if code != 0x40 => (code as u32) << 24,
            (code, e) => u32::from_be_bytes([code, e[0], e[1], e[2]]),
        }
    }

    fn all(&self) -> [Vec<u32>; 2] {
        std::array::from_fn(|layer| (0..8).map(|at| self.code(layer, at)).collect())
    }

    fn assign(&mut self, layer: usize, at: usize, code: u32) {
        // A macro that is no longer used loses its way of repeating.
        if let old @ 1..=12 = self.codes[8 * layer + at] {
            self.codes[15 + old as usize] = 0;
        }
        let [code, entry @ ..] = code.to_be_bytes();
        self.codes[8 * layer + at] = code;
        self.entries[layer][3 * at..3 * at + 3].copy_from_slice(&entry);
    }
}

pub(super) fn read(d: &Dev) -> Result<Vec<Setting>> {
    let b = sensor(d)?;
    let used = block(d, 0x11, 25)?.chunks(5).filter(|p| p[0] == 1).count();
    let mut s = vec![profile(used as u8, b[0]), known(rate(&RATES), RATES.get(b[1] as usize).copied().unwrap_or(0))];
    let on: Vec<usize> = (0..5).filter(|i| dpi(&b, *i) != 0).collect();
    s.push(known(unread("dpi_stage", STAGES, "Active stage", Kind::Choice { options: on.iter().map(|i| opt(i + 1, (i + 1).to_string())).collect() }, ""), b[3] as u16 + 1));
    s.extend(on.into_iter().map(|i| known(stage(i, 50, 19000, 50), dpi(&b, i))));
    s.push(with(unread("angle_snap", PERFORMANCE, "Angle snapping", Kind::Toggle, "Straightens nearly straight strokes."), b[2] != 0));
    s.push(known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: vec![opt(6, "Very low"), opt(7, "Low")] }, ""), b[14]));
    s.push(known(span("debounce", PERFORMANCE, "Debounce time", 0, 10, 1, "ms"), b[19]));

    let l = block(d, 1, LIGHTS)?;
    let light = Setting { help: "The first color is for the left side and the second for the right side.", ..effect("light", "Effect", &EFFECTS.map(|e| e.0)) };
    let now = EFFECTS.iter().find(|e| e.1 == l[0]).map_or(Value::Null, |(e, _)| {
        let colors = [hex(&l[5..8]), hex(&l[8..11])];
        let mut v = json!({"effect": e.value, "colors": colors[..e.colors as usize]});
        if e.speed {
            v["speed"] = json!(match l[4] {
                0..=4 => 1,
                5..=7 => 2,
                _ => 3,
            });
        }
        v
    });
    s.push(known(light, now));
    s.push(known(brightness(100), l[3]));
    s.push(with(unread("light_dim", LIGHT, "Dim the lights while moving", Kind::Toggle, ""), block(d, 0x72, 1)?[0] == 0xaa));
    let mut o = vec![opt(0, "Never")];
    o.extend([1, 2, 5, 10, 15, 30, 60].map(|m| opt(m, format!("{m} min"))));
    // It can also switch to another effect, which is kept.
    let idle = match (b[17], b[18]) {
        (_, 0xff) => json!(0),
        (m, 0) => json!(m),
        _ => Value::Null,
    };
    s.push(known(unread("light_idle", LIGHT, "Turn off the lights when idle after", Kind::Choice { options: o }, ""), idle));

    let mut o = actions(&ACTIONS);
    o.extend(key_actions(KEYS));
    s.push(buttons(&SLOTS.map(|s| s.0), o, &["Normal", "With Easy-Shift held"], "4001", &Map::read(d)?.all()));
    let p = call(d, &[0x90, 0x0a])?;
    s.push(battery(p[10], p[6] == 1));
    Ok(s)
}

fn assign(d: &Dev, i: &Input) -> Result<[Vec<u8>; 3]> {
    let mut m = Map::read(d)?;
    let mut now = m.all();
    remap(&mut now, i, LEFT)?;
    if !now[0].contains(&RIGHT) {
        return invalid("no button would be right click");
    }
    for &(layer, at, code) in &i.buttons {
        let own = matches!(code >> 24, 0x41 | 0x42 | 0x46 | 0x47 | 0x52 | 0x53);
        if at == PROFILE_BUTTON && (layer != 0 || !own) {
            return invalid("this button only accepts DPI and profile functions, and nothing with Easy-Shift");
        }
        if code == EASY_SHIFT && (layer != 0 || at > PROFILE_BUTTON) {
            return invalid("Easy-Shift needs a button that can be held, in the normal layer");
        }
        m.assign(layer, at, code);
    }
    for at in 0..8 {
        if i.buttons.contains(&(0, at, EASY_SHIFT)) {
            m.assign(1, at, 0);
        }
    }
    Ok([m.codes, m.entries[0].clone(), m.entries[1].clone()])
}

pub(super) fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match id {
        "profile" => return put(d, &[0x10, 3, 1, 0, n]),
        "light_dim" => return put(d, &[0x10, 0x72, 1, 0, if n == 0 { 0 } else { 0xaa }]),
        _ => {}
    }
    let mut b = sensor(d)?;
    let table = block(d, 0x11, 25)?;
    let mut rest: Vec<(u8, Vec<u8>)> = vec![];
    match id {
        "rate" => b[1] = RATES.iter().position(|r| *r == i.n).unwrap_or(0) as u8,
        "angle_snap" => b[2] = n,
        "dpi_stage" => b[3] = n - 1,
        "lod" => b[14] = n,
        "debounce" => b[19] = n,
        "light_idle" => (b[17], b[18]) = (n, if n == 0 { 0xff } else { 0 }),
        "light" | "brightness" => {
            let mut l = block(d, 1, LIGHTS)?;
            if id == "brightness" {
                l[3] = n;
            } else {
                let Some((e, code)) = EFFECTS.iter().find(|e| e.0.value == i.effect) else { return invalid("unknown effect") };
                l[0] = *code;
                if e.speed {
                    l[4] = pace(i, SPEEDS);
                }
                if e.colors == 2 {
                    l[5..].copy_from_slice(&[i.color, i.color2].concat());
                }
            }
            rest.push((1, l));
        }
        BUTTONS => rest.extend((2..).zip(assign(d, i)?)),
        _ => match place(&DPI[..5], id) {
            Some(at) => b[4 + 2 * at..6 + 2 * at].copy_from_slice(&(i.n / 50).to_le_bytes()),
            None => return invalid("unknown setting"),
        },
    }
    // The blocks go to the profile of the last sensor block received.
    b[16] &= 0x7f;
    let p = b[0];
    let entry = &table[5 * (p as usize - 1)..5 * p as usize];
    put(d, &[&[0x10, 0x11, 6, 0, p], entry].concat())?;
    put(d, &[&[0x10, 0x50, SENSOR as u8, 0], &b[..]].concat())?;
    for (at, data) in rest {
        put(d, &[&[0x10, 0x50, data.len() as u8, at], &data[..]].concat())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mice::tests::Sim, service::tests::Bench};

    #[derive(Clone)]
    struct Mem {
        awake: bool,
        profile: u8,
        dim: u8,
        /// Sensor, lights, functions and entries.
        blocks: [Vec<u8>; 5],
        order: Vec<u8>,
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!((b.len(), b[0]), (65, 0));
        let b = &b[1..];
        let data = &b[4..4 + b[2] as usize];
        let echo = |x: &[u8]| [&[b[0], b[1], x.len() as u8, 0], x].concat();
        let r = match (b[0], b[1]) {
            (0x90, 0) if !m.awake => vec![0x90, 0, 0x39],
            // Captured by konectl.
            (0x90, 0) => {
                assert_eq!(data, [0x18, 0x25, 0x51, 0x32]);
                let s = &m.blocks[0];
                let mut r = [&[0x90, 0, 0x26, 0, 0, 4, 0x20, 0, 0x92, 0x2c], &s[..19]].concat();
                r.extend([0, 4, 0x13, 0, 0, 1, 4, 0, 0, 1, 2, 0, s[19]]);
                r
            }
            (0x90, 0x0a) => vec![0x90, 0x0a, 4, 0, 1, 0x32, 1, 0, 0x32, 0x0b, 0x32],
            (0x90, 0x11) => echo(&[1, 0x64, 0, 0, 0, 1, 0x64, 0, 0, 0, 1, 0x64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            (0x90, 0x72) => echo(&[m.dim]),
            (0x90, n @ (1 | 2)) => echo(&m.blocks[n as usize]),
            (0x90, n @ (4 | 5)) => echo(&m.blocks[n as usize - 1]),
            (0x10, op) => {
                match op {
                    3 => (m.profile, m.blocks[0][0]) = (data[0], data[0]),
                    0x11 => assert_eq!(data[1..], [1, 0x64, 0, 0, 0]),
                    0x72 => m.dim = data[0],
                    0x50 => m.blocks[b[3] as usize] = data.to_vec(),
                    _ => panic!("command {b:02x?}"),
                }
                m.order.push(if op == 0x50 { b[3] } else { op });
                vec![0x10, op, 3, 0, 0xec, 0xac]
            }
            c => panic!("command {c:02x?}"),
        };
        vec![padded(&[0x90, 7, 4, 0, 0x46, 0, 0, 5], 64), padded(&r, 64)]
    }

    fn mem() -> Mem {
        let sensor = vec![1, 0, 0, 1, 0, 0, 0x0c, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0x86, 0x0f, 0, 2];
        let lights = vec![6, 0x64, 0x64, 0x46, 4, 0, 0xff, 0, 0, 0xff, 0x64];
        let mut codes = vec![0x40, 0x40, 0x40, 0x40, 0x45, 0x46, 0x40, 0x40, 0x40, 0x40, 0x40, 0, 0, 0, 0x40, 0x40];
        codes.resize(CODES, 0);
        let mut normal = vec![0, 1, 0, 0, 2, 0, 0, 3, 0, 1, 0, 0x34];
        normal.extend([0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 8, 0]);
        let mut shift = vec![1, 0, 0x24, 1, 0, 0x25, 2, 0xe2, 0];
        shift.extend([0; 9]);
        shift.extend([2, 0xe9, 0, 2, 0xea, 0]);
        Mem { awake: true, profile: 1, dim: 0xaa, blocks: [sensor, lights, codes, normal, shift], order: vec![] }
    }

    #[test]
    fn kone_pro_air() {
        let mut m = Sim::new(mem(), answer).mouse(Proto::KoneAir);
        for (id, v) in [("profile", json!(1)), ("rate", json!(1000)), ("dpi_stage", json!(2)), ("dpi_2", json!(600)), ("lod", json!(7)), ("debounce", json!(2)), ("angle_snap", json!(false)), ("light", json!({"effect": "wave", "colors": [], "speed": 1})), ("brightness", json!(70)), ("light_idle", json!(15)), ("light_dim", json!(true)), ("battery", json!("50 %, charging"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert!(!m.has("dpi_1"));
        let b = m.val(BUTTONS);
        assert_eq!([&b["1"]["n"], &b["4"]["n"], &b["5"]["n"], &b["6"]["n"], &b["3"]["f"], &b["8"]["f"]], ["40000100", "40010034", "45000000", "46000000", "4002e200", "4002ea00"]);

        // As the maker's program does it: the profile, the sensor and then the rest.
        m.set("dpi_2", json!(900)).unwrap();
        m.sim.edit(|m| assert_eq!((&m.order[..], &m.blocks[0][..]), (&[0x11, 0][..], &[1, 0, 0, 1, 0, 0, 0x12, 0, 0, 0, 0, 0, 0, 0, 7, 0, 6, 0x0f, 0, 2][..])));
        m.sim.edit(|m| m.order.clear());
        m.set(BUTTONS, json!({"4": {"n": "4001013a"}, "5": {"n": "40000500", "f": "4002b700"}})).unwrap();
        m.sim.edit(|m| {
            assert_eq!(m.order, [0x11, 0, 2, 3, 4]);
            assert_eq!((&m.blocks[2][..8], &m.blocks[3][9..15], &m.blocks[4][12..15]), (&[0x40, 0x40, 0x40, 0x40, 0x40, 0x46, 0x40, 0x40][..], &[1, 1, 0x3a, 0, 5, 0][..], &[2, 0xb7, 0][..]));
        });
        for v in [json!({"1": {"n": "00000000"}}), json!({"2": {"n": "00000000"}}), json!({"6": {"n": "40000300"}}), json!({"6": {"f": "41000000"}}), json!({"7": {"n": "45000000"}}), json!({"3": {"f": "45000000"}})] {
            assert!(m.set(BUTTONS, v).is_err() && m.sim.sent().iter().all(|b| b[1] == 0x90));
        }
        // A button that starts holding Easy-Shift does nothing with it, and a macro leaves no trace.
        m.sim.edit(|m| (m.blocks[2][12], m.blocks[2][26]) = (11, 1));
        m.set(BUTTONS, json!({"5": {"n": "45000000"}})).unwrap();
        m.sim.edit(|m| assert_eq!((m.blocks[2][4], m.blocks[2][12], m.blocks[2][26]), (0x45, 0, 0)));

        m.set("light_idle", json!(0)).unwrap();
        m.sim.edit(|m| assert_eq!(m.blocks[0][17..19], [0, 0xff]));
        m.set("light", json!({"effect": "static", "colors": ["#010203", "#040506"]})).unwrap();
        m.sim.edit(|m| assert_eq!(m.blocks[1], [1, 0x64, 0x64, 0x46, 4, 1, 2, 3, 4, 5, 6]));
        m.round(&["light"]);

        // After a factory reset everything reads as ones.
        m.sim.edit(|m| {
            m.blocks[2] = vec![0xff; CODES];
            m.blocks[3] = vec![0xff; ENTRIES];
            m.blocks[4] = vec![0xff; ENTRIES];
        });
        assert_eq!(m.val(BUTTONS)["6"]["n"], "41000000");
        m.set(BUTTONS, json!({"4": {"n": "42000000"}})).unwrap();
        m.sim.edit(|m| assert_eq!((m.blocks[2][..5].to_vec(), &m.blocks[3][9..15]), (vec![0xff, 0xff, 0xff, 0x42, 0xff], &[0, 0, 0, 0xff, 0xff, 0xff][..])));
        m.sim.edit(|m| m.awake = false);
        assert!(m.fails());
    }

    #[test]
    fn easy_shift_can_be_undone() {
        let b = Bench::new("kone_air");
        // With the Easy-Shift it comes with, and after a factory reset.
        for (ones, change) in [(false, json!({"5": {"n": "40000500"}})), (true, json!({"4": {"n": "45000000"}, "5": {"f": "4002b700"}}))] {
            let mut m = Sim::new(mem(), answer).mouse(Proto::KoneAir);
            if ones {
                m.sim.edit(|m| m.blocks[2..].iter_mut().for_each(|b| b.fill(0xff)));
            }
            let was = m.val(BUTTONS);
            b.set(m.driver(), BUTTONS, change).unwrap();
            assert_ne!(m.val(BUTTONS), was);
            assert_eq!(b.reset(m.driver()), Ok(()));
            assert_eq!(m.val(BUTTONS), was);
        }
    }
}
