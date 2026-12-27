// SPDX-FileCopyrightText: 2026 dokutan
// SPDX-FileCopyrightText: 2026 DankFrappa
// SPDX-FileCopyrightText: 2026 redragon-gui contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Redragon mice whose settings memory is read and written by address.

use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    M711,
    M719,
    M908,
    ImpactSe,
    /// Its buttons and scroll speed are not known.
    M721Pro,
}
use Variant::*;

const PROFILES: [u16; 5] = [0x40, 0x100, 0x1b0, 0x260, 0x310];
/// Scroll speed, active profile and polling rate of every profile.
const GLOBAL: u16 = 0x20;
const ACTIVE: usize = 0x0c;
const RATES: usize = 0x12;
/// Color, first effect byte, speed, second effect byte and brightness of each profile.
const LIGHTS: u16 = 0x449;
/// In a profile: starting stage, the 5 stages and the buttons.
const START: usize = 2;
const STAGE: usize = 4;
const KEYMAP: usize = 0x42;
const CHUNK: usize = 0x20;

/// Codes of the sensor every 100 DPI, from 100 and from 200. The second byte doubles the DPI.
const CODES: [u8; 50] = [
    2, 4, 6, 8, 11, 13, 15, 18, 20, 22, 25, 27, 29, 32, 34, 36, 39, 41, 43, 46, 48, 50, 52, 55, 57, 59, 62, 64, 66, 69, 71, 73, 76, 78, 80, 83, 85, 87, 90, 92, 94, 97, 99, 101, 104, 106, 108, 111, 113, 115,
];
const CODES_M908: [u8; 61] = [
    4, 6, 9, 11, 13, 15, 18, 20, 22, 24, 27, 29, 31, 33, 36, 38, 40, 43, 45, 47, 49, 52, 54, 56, 58, 61, 63, 65, 67, 70, 72, 74, 77, 79, 81, 83, 86, 88, 90, 92, 95, 97, 99, 102, 104, 106, 108, 111, 113, 115, 117, 120, 122, 124, 127, 129,
    131, 133, 135, 138, 140,
];
/// Every 100 DPI up to 16000 and every 200 after, with the second byte at 1. Of two alike, the last one is the good one.
const CODES_M721: [u8; 240] = [
    0, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 16, 17, 18, 19, 20, 22, 23, 24, 25, 26, 27, 29, 30, 31, 32, 33, 35, 37, 38, 39, 40, 41, 42, 44, 45,
    46, 47, 48, 50, 51, 52, 53, 54, 56, 57, 58, 59, 60, 62, 63, 64, 65, 66, 68, 69, 70, 71, 72, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 86, 87, 88,
    89, 90, 92, 93, 94, 95, 96, 98, 99, 100, 101, 102, 104, 105, 106, 107, 108, 110, 111, 112, 113, 114, 116, 117, 118, 119, 120, 122, 123, 124, 125,
    126, 128, 129, 130, 131, 132, 134, 135, 136, 137, 138, 140, 141, 142, 143, 144, 146, 147, 148, 149, 150, 152, 153, 154, 155, 156, 158, 159, 160,
    161, 162, 164, 165, 166, 167, 168, 170, 171, 172, 173, 174, 176, 177, 178, 179, 180, 181, 182, 183, 184, 185, 186, 187, 188, 188, 144, 146, 147,
    148, 149, 150, 152, 153, 154, 155, 156, 158, 159, 160, 161, 162, 164, 165, 166, 167, 168, 170, 171, 172, 173, 174, 176, 177, 178, 179, 180, 181,
    182, 183, 184, 185, 186, 187, 188, 188, 4, 6, 9, 11, 14, 16, 18, 21, 23, 25, 27, 29, 32, 34, 36, 39, 41, 43, 46, 48, 50, 52, 55, 57, 59, 62, 64,
    66, 69, 72, 74, 77, 78, 81, 84, 85, 88, 91, 93, 95,
];

/// Effects with their two bytes.
const EFFECTS: [(EffectOpt, [u8; 2]); 10] = [
    (OFF, [0, 0]),
    (STATIC, [1, 2]),
    (BREATHING_PLAIN, [1, 4]),
    (fx("breathing_rgb", "Color breathing", 0, false, false), [1, 1]),
    (fx("rainbow", "Rainbow", 0, false, false), [1, 8]),
    (fx("flash", "Flash", 1, false, false), [1, 0x10]),
    (fx("wave", "Tide", 0, false, false), [2, 0]),
    (fx("random", "Random colors", 0, false, false), [4, 0]),
    (fx("alternating", "Alternating", 1, false, false), [6, 0]),
    (REACTIVE_PLAIN, [7, 0]),
];

const LEFT: u32 = 0x81_00_00_00;
/// The four bytes of the button. The last two are only known in the Impact SE.
const ACTIONS: [Act; 28] = [
    (LEFT, "Left click"), (0x82_00_00_00, "Right click"), (0x83_00_00_00, "Middle click"), (0x84_00_00_00, "Back"), (0x85_00_00_00, "Forward"), (0x8b_00_00_00, "Scroll up"), (0x8c_00_00_00, "Scroll down"), (0x88_00_00_00, "Cycle DPI"),
    (0x8a_00_00_00, "DPI up"), (0x89_00_00_00, "DPI down"), (0x8d_00_00_00, "Cycle profile"), (0x94_00_00_00, "Next profile"), (0x95_00_00_00, "Previous profile"), (0x97_00_00_00, "Polling rate up"), (0x98_00_00_00, "Polling rate down"),
    (0x9b_04_00_00, "Change light effect"), (0x99_81_03_00, "Triple click"), (0x99_81_03_0a, "Slower triple click"), (0x8e_01_cd_00, "Play/pause"), (0x8e_01_b7_00, "Stop"), (0x8e_01_b6_00, "Previous track"), (0x8e_01_b5_00, "Next track"), (0x8e_01_e9_00, "Volume up"),
    (0x8e_01_ea_00, "Volume down"), (0x8e_01_e2_00, "Mute"), (0, "Disabled"), (0x86_00_00_00, "Scroll left"), (0x87_00_00_00, "Scroll right"),
];
/// Not a device code: the third byte holds the modifiers and the fourth the key.
const KEYS: u16 = 0x0090;

const HZ: [u16; 4] = [125, 250, 500, 1000];

/// Those that the source does not have for the M721 Pro.
fn effects(v: Variant) -> Vec<(EffectOpt, [u8; 2])> {
    EFFECTS.into_iter().filter(|e| v != M721Pro || !matches!(e.1, [1, 1] | [4, 0])).collect()
}

/// Buttons with their place in memory.
fn slots(v: Variant) -> Vec<(usize, &'static str)> {
    const FIRST: [&str; 3] = ["Left", "Right", "Wheel"];
    const SIDE: [&str; 12] = ["Side 1", "Side 2", "Side 3", "Side 4", "Side 5", "Side 6", "Side 7", "Side 8", "Side 9", "Side 10", "Side 11", "Side 12"];
    let mut s: Vec<_> = FIRST.into_iter().enumerate().collect();
    match v {
        M711 => s.extend([(3, "Forward"), (4, "Back"), (5, "DPI up"), (6, "DPI down"), (7, "Light button"), (10, "Scroll up"), (11, "Scroll down")]),
        // The source is not consistent about which one is Back and which one is DPI.
        M719 => s.extend([(3, "Forward"), (4, "Button 5"), (5, "Fire button"), (6, "Light button"), (7, "Button 8"), (10, "Scroll up"), (11, "Scroll down")]),
        M908 | ImpactSe => {
            s.extend([(3, if v == M908 { "Fire button" } else { "Back" }), (4, "DPI up"), (5, "DPI down")]);
            s.extend(SIDE.into_iter().enumerate().map(|(i, n)| (6 + i, n)));
            s.extend([(22, "Scroll up"), (23, "Scroll down")]);
        }
        M721Pro => s.clear(),
    }
    s
}

/// Codes and the hundreds of DPI of the first one.
fn codes(v: Variant) -> (&'static [u8], usize) {
    if v == M908 { (&CODES_M908, 2) } else { (&CODES, 1) }
}

fn to_dpi(v: Variant, raw: u16) -> Option<u16> {
    if v == ImpactSe {
        return (raw <= 125).then(|| (4 * raw + 2) / 5 * 100);
    }
    let [code, double] = raw.to_le_bytes();
    if v == M721Pro {
        let (first, last) = CODES_M721.split_at(160);
        return match double {
            0 => Some((first.iter().rposition(|c| *c == code)? as u16 + 1) * 100),
            1 => Some(16000 + (last.iter().rposition(|c| *c == code)? as u16 + 1) * 200),
            _ => None,
        };
    }
    let (t, first) = codes(v);
    let dpi = (t.iter().position(|c| *c == code)? + first) as u16 * 100;
    match double {
        0 => Some(dpi),
        1 => Some(dpi * 2),
        _ => None,
    }
}

fn from_dpi(v: Variant, dpi: u16) -> Option<u16> {
    if !dpi.is_multiple_of(100) {
        return None;
    }
    let n = dpi as usize / 100;
    if v == ImpactSe {
        return (2..=100).contains(&n).then(|| (5 * n as u16 + 2) / 4);
    }
    if v == M721Pro {
        let at = if n <= 160 { n } else { 160 + (n - 160).div_ceil(2) };
        let raw = u16::from_le_bytes([*CODES_M721.get(at.checked_sub(1)?)?, (n > 160) as u8]);
        return Some(raw).filter(|r| to_dpi(v, *r) == Some(dpi));
    }
    let (t, first) = codes(v);
    let code = |n: usize, double| n.checked_sub(first).and_then(|i| t.get(i)).map(|c| u16::from_le_bytes([*c, double]));
    code(n, 0).or_else(|| n.is_multiple_of(2).then(|| code(n / 2, 1)).flatten())
}

/// At the high end only every other hundred exists, and in the M721 Pro one of those is missing.
pub(super) fn fit(v: Variant, dpi: u16) -> u16 {
    if dpi == 0 || from_dpi(v, dpi).is_some() { dpi } else { [100, 200, 300].into_iter().filter_map(|n| dpi.checked_add(n)).find(|n| from_dpi(v, *n).is_some()).unwrap_or(dpi) }
}

fn unpack(b: &[u8]) -> u32 {
    match *b {
        [0x90, 0, key, 0] => u32::from_be_bytes([0, 0x90, 0, key]),
        [0x8f, mods, key, 0] => u32::from_be_bytes([0, 0x90, mods, key]),
        _ => u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
    }
}

fn pack(code: u32) -> [u8; 4] {
    match code.to_be_bytes() {
        [0, 0x90, 0, key] => [0x90, 0, key, 0],
        [0, 0x90, mods, key] => [0x8f, mods, key, 0],
        b => b,
    }
}

/// Outside a session the memory reads as zeros.
fn session<T>(d: &Dev, work: impl FnOnce() -> Result<T>) -> Result<T> {
    let send = |state| {
        d.set(&[2, 0xf5, state], 16)?;
        d.port().pause(50);
        Ok(())
    };
    send(0)?;
    let r = work();
    send(1).and(r)
}

fn load(d: &Dev, at: u16, len: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let n = CHUNK.min(len - out.len());
        let [lo, hi] = (at + out.len() as u16).to_le_bytes();
        d.set(&[3, 0xf2, lo, hi, n as u8], 64)?;
        d.port().pause(10);
        let r = d.get(3, 64, 8 + n)?;
        if r[1..5] != [8, lo, hi, n as u8] {
            return rejected("response from another memory address");
        }
        out.extend_from_slice(&r[8..8 + n]);
    }
    Ok(out)
}

struct Memory {
    global: Vec<u8>,
    active: usize,
    profile: Vec<u8>,
    light: Vec<u8>,
}

impl Memory {
    fn load(d: &Dev) -> Result<Self> {
        let global = load(d, GLOBAL, CHUNK)?;
        let active = global[ACTIVE] as usize;
        let Some(base) = PROFILES.get(active) else { return rejected("the onboard profile does not read correctly") };
        let m = Memory { profile: load(d, *base, KEYMAP + 24 * 4)?, light: load(d, LIGHTS + 8 * active as u16, 7)?, global, active };
        let stages = (0..5).all(|i| m.stage(i)[0] <= 1);
        if m.profile[START] < 5 && stages && matches!(m.global[RATES + 2 * active], 1 | 2 | 4 | 8) { Ok(m) } else { rejected("the profile does not have the expected format") }
    }

    fn stage(&self, i: usize) -> &[u8] {
        &self.profile[STAGE + 6 * i..][..5]
    }

    fn keys(&self, v: Variant) -> Vec<u32> {
        slots(v).iter().map(|(at, _)| unpack(&self.profile[KEYMAP + 4 * at..][..4])).collect()
    }
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let m = session(d, || Memory::load(d))?;
    let max = match v {
        M908 => 12400,
        M721Pro => 32000,
        _ => 10000,
    };
    let mut s = vec![
        profile(5, m.active as u8 + 1),
        with(rate(&HZ), 1000 / m.global[RATES + 2 * m.active] as u16),
        with(nth("dpi_stage", STAGES, "Active stage", 5), m.profile[START] + 1),
    ];
    if v != M721Pro {
        s.insert(2, known(span("scroll_speed", PERFORMANCE, "Scroll speed", 1, 0x3f, 1, ""), m.global[2 * m.active]));
    }
    s.extend((0..5).map(|i| {
        let b = m.stage(i);
        let s = Setting { help: "0 means the stage is not used.", ..stage(i, 0, max, 100) };
        match (b[0], to_dpi(v, word(b, 1))) {
            (0, _) => with(s, 0),
            (_, Some(dpi)) => known(s, dpi),
            _ => s,
        }
    }));
    let mut o = actions(if v == ImpactSe { &ACTIONS } else { &ACTIONS[..26] });
    o.extend(key_actions(KEYS));
    if v != M721Pro {
        s.push(buttons(&slots(v).iter().map(|s| s.1).collect::<Vec<_>>(), o, ALONE, "0090", &[m.keys(v)]));
    }
    let l = &m.light;
    let light = effect("light", "Effect", &effects(v).into_iter().map(|e| e.0).collect::<Vec<_>>());
    s.push(match effects(v).iter().find(|e| e.1 == [l[3], l[5]]) {
        Some((e, _)) => with(light, json!({"effect": e.value, "colors": vec![hex(&l[..3]); e.colors as usize]})),
        None => light,
    });
    s.push(known(span("light_speed", LIGHT, "Speed", 1, 8, 1, ""), pace_of(v, l[4])));
    s.push(known(span("brightness", LIGHT, "Brightness", 1, 3, 1, ""), l[6]));
    Ok(s)
}

/// In the M721 Pro the highest is the slowest.
fn pace_of(v: Variant, n: u8) -> u8 {
    if v == M721Pro && n != 0 { 9u8.saturating_sub(n) } else { n }
}

fn save(d: &Dev, (report, size): (u8, usize), all: Vec<(u16, Vec<u8>)>) -> Result<()> {
    for (at, data) in all {
        let [lo, hi] = at.to_le_bytes();
        d.set(&[&[report, 0xf3, lo, hi, data.len() as u8, 0, 0, 0], &data[..]].concat(), size)?;
        d.port().pause(10);
    }
    for part in [4, 1, 2, 8, 0x10] {
        d.set(&[2, 0xf1, 2, part], 16)?;
        d.port().pause(50);
    }
    Ok(())
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let (report, size) = if v == ImpactSe { (3, 64) } else { (2, 16) };
    session(d, || {
        save(d, (report, size), edits(&Memory::load(d)?, v, id, i)?)?;
        if v == M721Pro && id == "profile" {
            // Without this its lights can stay as they were.
            let m = Memory::load(d)?;
            save(d, (report, size), vec![(LIGHTS + 8 * m.active as u16, m.light)])?;
        }
        Ok(())
    })
}

/// Address and new bytes, at most 8 in a row.
fn edits(m: &Memory, v: Variant, id: &str, i: &Input) -> Result<Vec<(u16, Vec<u8>)>> {
    let n = i.n as u8;
    let (base, light, own) = (PROFILES[m.active], LIGHTS + 8 * m.active as u16, GLOBAL + 2 * m.active as u16);
    if id == BUTTONS {
        let order = remap(&mut [m.keys(v)], i, LEFT)?;
        let s = slots(v);
        return Ok(order.iter().map(|(_, at, c)| (base + (KEYMAP + 4 * s[*at].0) as u16, pack(*c).to_vec())).collect());
    }
    if let Some(at) = place(&DPI[..5], id) {
        let to = base + (STAGE + 6 * at) as u16;
        if i.n == 0 {
            return if m.profile[START] as usize == at { invalid("this stage is used at power-on; pick another before removing it") } else { Ok(vec![(to, vec![0])]) };
        }
        let Some(raw) = from_dpi(v, i.n) else { return invalid("the sensor does not support that DPI") };
        let mut b = vec![1];
        b.extend(raw.to_le_bytes());
        // The software of some models leaves the vertical axis at zero, and one set apart stays as it was.
        let now = m.stage(at);
        if now[3..] != [0, 0] && now[1..3] == now[3..] {
            b.extend(raw.to_le_bytes());
        }
        return Ok(vec![(to, b)]);
    }
    let edit = match id {
        "profile" => (GLOBAL + ACTIVE as u16, vec![n - 1]),
        "rate" => (own + RATES as u16, vec![(1000 / i.n) as u8]),
        "scroll_speed" => (own, vec![n]),
        "dpi_stage" if m.stage(n as usize - 1)[0] == 0 => return invalid("that stage is not used"),
        "dpi_stage" => (base + START as u16, vec![n - 1]),
        "light" => {
            let all = effects(v);
            let Some((e, [a, b])) = all.iter().find(|e| e.0.value == i.effect) else { return invalid("unknown effect") };
            let [r, g, blue] = if e.colors == 0 { [m.light[0], m.light[1], m.light[2]] } else { i.color };
            let speed = match m.light[4] {
                // An effect that did not move keeps none. This is the one it comes with.
                0 if v == M721Pro && !matches!([*a, *b], [0, 0] | [1, 2]) => 4,
                n => n,
            };
            (light, vec![r, g, blue, *a, speed, *b])
        }
        "light_speed" => (light + 4, vec![pace_of(v, n)]),
        "brightness" => (light + 6, vec![n]),
        _ => return invalid("unknown setting"),
    };
    Ok(vec![edit])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;

    #[derive(Clone)]
    struct Mem {
        data: Vec<u8>,
        open: bool,
        applied: Vec<u8>,
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        let at = u16::from_le_bytes([b[2], b[3]]) as usize;
        match b[..2] {
            [2, 0xf5] => m.open = b[2] == 0,
            [3, 0xf2] => {
                assert!(m.open && b.len() == 64 && b[4] <= 0x20);
                return vec![padded(&[&[3, 8, b[2], b[3], b[4], 0, 0xfa, 0xfa], &m.data[at..at + b[4] as usize]].concat(), 64)];
            }
            [2 | 3, 0xf3] => {
                assert!(m.open && b.len() == if b[0] == 2 { 16 } else { 64 } && b[4] <= 8 && b[5..8] == [0; 3]);
                m.data[at..at + b[4] as usize].copy_from_slice(&b[8..8 + b[4] as usize]);
            }
            [2, 0xf1] => m.applied.push(b[3]),
            _ => panic!("{b:02x?}"),
        }
        vec![]
    }

    /// Dump of a real Impact SE.
    fn mem() -> Mem {
        let mut data = vec![0; 0x480];
        let mut put = |at: usize, b: &[u8]| data[at..at + b.len()].copy_from_slice(b);
        put(0x20, &[1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 2, 0, 0, 0, 3, 0xdc, 5, 0x80, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 0x1f]);
        put(0x40, &[5, 0, 1, 0, 0, 5, 0, 5, 0, 0, 1, 10, 0, 10, 0, 0, 0, 20, 0, 20, 0, 0, 0, 30, 0, 30, 0, 0, 0, 40, 0, 40]);
        put(0x80, &[6, 0, 0x81, 0, 0, 0, 0x82, 0, 0, 0, 0x83, 0, 0, 0, 0x84, 0, 0, 0, 0x8a, 0, 0, 0, 0x89, 0, 0, 0, 0x90, 0, 0x1e, 0, 0x90, 0]);
        put(0xa0, &[0x1f, 0, 0x90, 0, 0x20, 0]);
        put(0x100, &[5, 0, 1, 0, 1, 5, 0, 5, 0, 0, 1, 10, 0, 10]);
        put(0x142, &[0x81, 0, 0, 0, 0x82, 0, 0, 0, 0x83, 0, 0, 0, 0x99, 0x81, 3, 10]);
        put(0x448, &[0x80, 0xfc, 0x6f, 3, 1, 0, 2, 3, 0x80, 0, 0, 0xff, 2, 8, 0, 2]);
        Mem { data, open: false, applied: vec![] }
    }

    #[test]
    fn reads_and_writes() {
        let mut m = Sim::new(mem(), answer).mouse(Proto::Redragon(ImpactSe));
        let light = json!({"effect": "static", "colors": ["#fc6f03"]});
        for (id, v) in [("profile", json!(1)), ("rate", json!(1000)), ("scroll_speed", json!(1)), ("dpi_stage", json!(2)), ("dpi_1", json!(0)), ("dpi_2", json!(800)), ("light", light), ("light_speed", json!(null)), ("brightness", json!(3))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!((&m.val(BUTTONS)["4"]["n"], &m.val(BUTTONS)["7"]["n"]), (&json!("84000000"), &json!("0090001e")));
        let sent = m.set("dpi_3", json!(900)).unwrap();
        assert!(sent.contains(&padded(&[3, 0xf3, 0x50, 0, 5, 0, 0, 0, 1, 11, 0, 11, 0], 64)));
        m.sim.edit(|s| assert_eq!((&s.data[0x50..0x55], &s.applied[..], s.open), (&[1, 11, 0, 11, 0][..], &[4, 1, 2, 8, 0x10][..], false)));
        // They depend on another setting, so the service can try again.
        for (id, n) in [("dpi_2", 0), ("dpi_stage", 4)] {
            assert!(matches!(m.set(id, json!(n)), Err(Error::Invalid(_))));
        }
        m.sim.edit(|s| s.data[0x53] = 20);
        m.set("dpi_3", json!(1000)).unwrap();
        m.sim.edit(|s| assert_eq!((word(&s.data, 0x51), word(&s.data, 0x53)), (from_dpi(ImpactSe, 1000).unwrap(), 20)));
        m.set(BUTTONS, json!({"7": {"n": "00900106"}, "19": {"n": "00900004"}})).unwrap();
        m.sim.edit(|s| assert_eq!((&s.data[0x9a..0x9e], &s.data[0xda..0xde]), (&[0x8f, 1, 6, 0][..], &[0x90, 0, 4, 0][..])));
        assert!(m.set(BUTTONS, json!({"1": {"n": "00000000"}})).is_err());
        m.set("light_speed", json!(4)).unwrap();
        m.set("light", json!({"effect": "wave", "colors": []})).unwrap();
        m.sim.edit(|s| assert_eq!(s.data[0x449..0x450], [0xfc, 0x6f, 3, 2, 4, 0, 3]));
        m.set("profile", json!(2)).unwrap();
        m.set("light", json!({"effect": "static", "colors": ["#010203"]})).unwrap();
        m.sim.edit(|s| assert_eq!((s.data[0x2c], &s.data[0x451..0x458]), (1, &[1, 2, 3, 1, 8, 2, 2][..])));
        // A macro from the vendor app is left alone.
        m.sim.edit(|s| s.data[0x14e] = 0x91);
        assert!(m.set(BUTTONS, json!({"4": {"n": "84000000"}})).is_err());
    }

    #[test]
    fn what_is_offered_and_only_that() {
        // The stage in use cannot be removed, nor one that is not there chosen.
        let stages = ["dpi_stage", "dpi_1", "dpi_2", "dpi_3", "dpi_4", "dpi_5"];
        crate::fuzz::contract(Sim::new(mem(), answer).mouse(Proto::Redragon(ImpactSe)).driver(), &stages);
        for v in [ImpactSe, M721Pro] {
            for filler in [0, 0xff] {
                let mut m = Sim::new(Mem { data: vec![filler; 0x480], ..mem() }, answer).mouse(Proto::Redragon(v));
                assert!(m.fails());
            }
        }
    }

    #[test]
    fn dpi_codes() {
        for v in [M711, M719, M908, ImpactSe] {
            for n in 1..=130 {
                if let Some(raw) = from_dpi(v, n * 100) {
                    assert_eq!(to_dpi(v, raw), Some(n * 100), "{n}");
                }
            }
        }
        assert_eq!((from_dpi(M711, 5000), from_dpi(M711, 5200), from_dpi(M711, 10000)), (Some(0x73), Some(0x013b), Some(0x0173)));
        assert_eq!((from_dpi(M908, 200), from_dpi(M908, 800), from_dpi(M908, 12400)), (Some(4), Some(0x12), Some(0x018c)));
        for (v, max) in [(M711, 10000), (M719, 10000), (M908, 12400), (ImpactSe, 10000)] {
            for n in (100..=max).step_by(100) {
                assert!(from_dpi(v, fit(v, n)).is_some() && fit(v, n) <= max && fit(v, n) - n <= 100, "{n}");
            }
        }
        assert_eq!((fit(M711, 0), fit(M711, 5000), fit(M711, 5100)), (0, 5000, 5200));
        assert_eq!((from_dpi(M711, 5100), from_dpi(M711, 10200), from_dpi(M908, 100), from_dpi(ImpactSe, 100), from_dpi(M711, 150)), (None, None, None, None, None));
        // The software of the M908 writes only the horizontal axis.
        let mut m = Sim::new(mem(), answer).mouse(Proto::Redragon(M908));
        m.sim.edit(|s| s.data[0x4a..0x4f].copy_from_slice(&[1, 0x12, 0, 0, 0]));
        assert_eq!(m.val("dpi_2"), 800);
        let sent = m.set("dpi_2", json!(12400)).unwrap();
        assert!(sent.contains(&padded(&[2, 0xf3, 0x4a, 0, 3, 0, 0, 0, 1, 0x8c, 1], 16)));
        m.sim.edit(|s| assert_eq!(s.data[0x4a..0x4f], [1, 0x8c, 1, 0, 0]));
    }

    /// Dump of a real one, and the bytes of its software, both from redragon-mouse-linux.
    #[test]
    fn m721_pro() {
        let mut data = vec![0; 0x480];
        let mut put = |at: usize, b: &[u8]| data[at..at + b.len()].copy_from_slice(b);
        put(0x32, &[1, 0, 2, 0, 2, 0, 8, 0, 2, 0, 0x1f]);
        for (at, now) in [(0x42, 3), (0x102, 1), (0x1b2, 2), (0x262, 3), (0x312, 4)] {
            put(at, &[now, 0, 1, 0x0b, 0, 0, 0, 0, 1, 0x17, 0, 0, 0, 0, 1, 0x2f, 0, 0, 0, 0, 1, 0x5f, 0, 0, 0, 0, 1, 0xbc, 0, 0, 0, 0]);
        }
        put(0x449, &[0, 0, 0, 1, 0, 2, 2, 0, 0xff, 0, 0, 2, 4, 0, 2]);
        let mut m = Sim::new(Mem { data, open: false, applied: vec![] }, answer).mouse(Proto::Redragon(M721Pro));
        assert_eq!([1, 2, 3, 4, 5].map(|n| m.val(&format!("dpi_{n}"))), [1000, 2000, 4000, 8000, 16000].map(|n| json!(n)));
        assert_eq!((m.val("dpi_stage"), m.val("rate"), m.val("light")), (json!(4), json!(1000), json!({ "effect": "static", "colors": ["#000000"] })));
        assert!(!m.has(BUTTONS) && !m.has("scroll_speed"));
        m.set("light", json!({ "effect": "breathing", "colors": ["#00ff00"] })).unwrap();
        m.set("brightness", json!(3)).unwrap();
        m.set("dpi_2", json!(1600)).unwrap();
        m.set("dpi_stage", json!(2)).unwrap();
        m.sim.edit(|s| assert_eq!((&s.data[0x449..0x450], &s.data[0x4a..0x4f], s.data[0x42]), (&[0, 0xff, 0, 1, 4, 4, 3][..], &[1, 0x12, 0, 0, 0][..], 1)));
        assert_eq!(m.val("light_speed"), json!(5));
        m.set("light_speed", json!(8)).unwrap();
        m.sim.edit(|s| {
            assert_eq!(s.data[0x44d], 1);
            s.applied.clear();
        });
        let sent = m.set("profile", json!(2)).unwrap();
        // The lights of the new profile, again.
        assert!(sent.contains(&vec![2, 0xf3, 0x51, 4, 7, 0, 0, 0, 0xff, 0, 0, 2, 4, 0, 2, 0]), "{sent:02x?}");
        m.sim.edit(|s| assert_eq!((&s.applied[..], s.open), (&[4, 1, 2, 8, 0x10, 4, 1, 2, 8, 0x10][..], false)));
        for (dpi, raw) in [(100, 0), (15800, 187), (16000, 188), (16200, 400), (24000, 444), (24200, 260), (32000, 351)] {
            assert_eq!((from_dpi(M721Pro, dpi), to_dpi(M721Pro, raw)), (Some(raw), Some(dpi)));
        }
        assert_eq!([15900, 16100, 23800, 32100, 0].map(|n| from_dpi(M721Pro, n)), [None; 5]);
        assert!((100..=32000).step_by(100).all(|n| from_dpi(M721Pro, fit(M721Pro, n)).is_some()));
        crate::fuzz::contract(m.driver(), &["dpi_stage", "dpi_1", "dpi_2", "dpi_3", "dpi_4", "dpi_5"]);
    }

    #[test]
    fn refuses() {
        let mut m = Sim::new(mem(), answer).mouse(Proto::Redragon(ImpactSe));
        for (at, b) in [(0x2c, 5), (0x32, 3), (0x42, 5), (0x44, 7)] {
            m.sim.edit(|s| {
                *s = mem();
                s.data[at] = b;
            });
            assert!(m.fails(), "{at:x}");
        }
    }
}
