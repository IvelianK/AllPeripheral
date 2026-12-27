// SPDX-FileCopyrightText: 2026 dev-zetta
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Turtle Beach Command Series MC7 over the cable. Protocol from MC7 Studio (GPL-3.0-or-later).

use super::{compx::battery, *};

const LEN: usize = 64;
const SLEEP: u8 = 0x05;
const STATUS: u8 = 0x09;
/// What reads the sensor and writes the polling rate.
const SENSOR: u8 = 0x10;
const ANGLE: u8 = 0x11;
const PROFILES: u8 = 0x12;
const STAGE: u8 = 0x14;
/// Normal, and with Easy-Shift held.
const LAYERS: [u8; 2] = [0x15, 0x16];
const LIFT: u8 = 0x19;
const DEBOUNCE: u8 = 0x1a;
const HAPTIC: u8 = 0x24;
const ECO: u8 = 0x26;
const LAMP: u8 = 0x2a;
const SCREEN: u8 = 0x2b;

const HZ: [u16; 7] = [1000, 2000, 4000, 8000, 125, 250, 500];
/// Any other value is a calibration of the user, that cannot be written back.
const LIFTS: [u8; 2] = [0, 0x85];
const EFFECTS: [EffectOpt; 7] = [
    OFF, STATIC, fx("blink", "Blinking", 1, true, false), BREATHING, fx("heartbeat", "Heartbeat", 1, true, false), fx("aimo", "AIMO", 0, true, false), WAVE,
];
const LEFT: u32 = 0x0101;
const ACTIONS: [Act; 31] = [
    (LEFT, "Left click"), (0x0102, "Right click"), (0x0103, "Middle click"), (0x0104, "Double click"), (0x0105, "Forward"), (0x0106, "Back"),
    (0x0107, "Scroll left"), (0x0108, "Scroll right"), (0x0109, "Scroll up"), (0x010a, "Scroll down"), (0x0201, "Cycle DPI"), (0x0202, "DPI up"),
    (0x0203, "DPI down"), (0x020d, "DPI shift"), (0x0302, "Previous track"), (0x0303, "Next track"), (0x0304, "Play/pause"), (0x0305, "Stop"),
    (0x0306, "Mute"), (0x0307, "Volume up"), (0x0308, "Volume down"), (0x0309, "Browser"), (0x0311, "Calculator"), (0x0801, "Cycle profile"),
    (0x0802, "Next profile"), (0x0803, "Previous profile"), (0x0903, "Wheel: DPI"), (0x0904, "Wheel: volume"), (0x0a01, "Easy-Shift"),
    (0x0a03, "Easy-Shift, on and off"), (0, "Disabled"),
];
/// The tenth is not on the mouse.
const NAMES: [&str; 12] =
    ["Left", "Right", "Wheel", "Scroll up", "Scroll down", "Forward", "Back", "Top button", "Thumb paddle", "", "Scroll right", "Scroll left"];
const KEYS: u16 = 0x0c00;
const KEY: u32 = (KEYS as u32) << 16;
/// Keys that also have a code of another kind.
const ALSO: [u32; 11] = [0x49, 0x4c, 0x4a, 0x4d, 0x4b, 0x4e, 0x100, 0x200, 0x400, 0x800, 0x39];

/// The mouse says it took each message through its other interface.
fn send(d: &Dev, data: &[u8]) -> Result<()> {
    d.io.drain(0)?;
    d.set(data, LEN)?;
    let r = d.io.receive(2000, |r| r.len() >= 5 && r[0] == 0x10 && r[2..4] == [0xf2, data[1]] && !matches!(r[4], 1 | 2))?;
    if r[4] == 0 { Ok(()) } else { rejected("the mouse does not accept the change") }
}

fn ask(d: &Dev, what: u8, profile: Option<u8>, min: usize) -> Result<Vec<u8>> {
    send(d, &[0x10, 0x1c, 0, what, profile.unwrap_or(0)])?;
    d.port().pause(10);
    let mut b = vec![0; LEN];
    (b[0], b[1]) = (0x10, what);
    let n = d.port().get_feature(&mut b)?.min(LEN);
    b.truncate(n);
    if n < min || b[..3] != [0x10, what, 0] || profile.is_some_and(|p| b[3] != p) { rejected("response to another command") } else { Ok(b) }
}

fn sums(b: &[u8]) -> bool {
    b[2..].iter().fold(0u8, |s, x| s.wrapping_add(*x)) == 0
}

/// Active one, how many there are and whether it saves energy.
fn profiles(d: &Dev) -> Result<(u8, u8, bool)> {
    let b = ask(d, PROFILES, None, 6)?;
    let (n, flags) = (b[4] & 15, b[4] & 0xf0);
    if !sums(&b[..6]) || !(1..=5).contains(&n) || b[3] >= n || !matches!(flags, 0 | 0x10 | 0xf0) {
        return rejected("unknown profile");
    }
    Ok((b[3], n, flags != 0))
}

fn sensor(d: &Dev, p: u8) -> Result<Vec<u8>> {
    let b = ask(d, SENSOR, Some(p), 48)?;
    let ends = |i: usize| b[10 + 7 * i] <= 1 && b[16 + 7 * i] == b[16];
    if b[9] > 4 || b[16] > 1 || !(0..5).all(ends) || [b[6], b[8], b[46]].iter().any(|v| *v > 1) || b[4] as usize >= HZ.len() {
        return rejected("configuration of unknown format");
    }
    Ok(b)
}

fn dpi(b: &[u8], i: usize) -> u32 {
    (word(b, 11 + 7 * i) as u32 + 1) * 50
}

/// Newer firmware puts a switch before the rest. What it sends does not end in the same place either.
fn lamp(d: &Dev, p: u8) -> Result<(Vec<u8>, usize)> {
    let mut b = ask(d, LAMP, Some(p), 12)?;
    let new = b.len() == 13 || b.len() > 13 && b[12] != 0;
    // Padded with zeros and without the last one, it could be either.
    if !new && b.len() > 12 && b[4] <= 1 || b.get(13..).is_some_and(|r| r.iter().any(|x| *x != 0)) {
        return rejected("configuration of unknown format");
    }
    b.truncate(12 + new as usize);
    if !sums(&b) || new && b[4] > 1 { rejected("configuration of unknown format") } else { Ok((b, new as usize)) }
}

fn pace_of(raw: u8) -> u8 {
    match raw {
        ..=3 => 1,
        4..=7 => 2,
        _ => 3,
    }
}

fn percent(raw: u8) -> u16 {
    (raw as u16 * 100 + 127) / 255
}

fn code(r: &[u8]) -> u32 {
    match *r {
        [0, 0, k @ 0xe0..=0xe3, 0x0c] => KEY | 0x100 << (k - 0xe0),
        [0, 0, k @ ..0xe0, 0x0c] => KEY | k as u32,
        [0, 0, k @ 1..=11, 4] => KEY | ALSO[k as usize - 1],
        [0, k @ 1..0xe0, m @ 1..=15, 6] => KEY | (m as u32) << 8 | k as u32,
        [0, 0, id, kind] if !matches!(kind, 4 | 6 | 0x0c) => (kind as u32) << 8 | id as u32,
        // None of those offered.
        _ => 0xee00_0000 | (r[2] as u32) << 8 | r[3] as u32,
    }
}

fn record(code: u32) -> Result<[u8; 4]> {
    let [top, _, mods, key] = code.to_be_bytes();
    Ok(match (top, mods, key) {
        (0, kind, id) => [0, 0, id, kind],
        (_, 0, k) => [0, 0, k, 0x0c],
        (_, 1 | 2 | 4 | 8, 0) => [0, 0, 0xe0 + mods.trailing_zeros() as u8, 0x0c],
        (_, 1..=15, 1..) => [0, key, mods, 6],
        _ => return invalid("that combination of keys does not fit"),
    })
}

fn known_key(a: &Action) -> bool {
    let low = u32::from_str_radix(&a.value, 16).unwrap_or(0) & 0xffff;
    matches!(low, 0x04..=0x31 | 0x33..=0x39 | 0x3a..=0x53 | 0x59..=0x62 | 0x65 | 0x68..=0x73 | 0x100 | 0x200 | 0x400 | 0x800)
}

fn codes(b: &[u8]) -> Vec<u32> {
    b[4..52].chunks(4).map(code).collect()
}

pub(super) fn read(d: &Dev) -> Result<Vec<Setting>> {
    let (p, n, _) = profiles(d)?;
    let status = ask(d, STATUS, None, 12)?;
    let b = sensor(d, p)?;
    let one = |what, at: usize| Ok::<_, Error>(ask(d, what, None, at + 1)?[at]);
    let on: Vec<usize> = (0..5).filter(|i| b[10 + 7 * i] == 1).collect();
    let active = on.iter().map(|i| opt(*i, (i + 1).to_string())).collect();
    let mut s = vec![
        profile(n, p + 1),
        battery(status[9], status[10] == 1),
        known(rate(&HZ), HZ[b[4] as usize]),
        known(unread("dpi_stage", STAGES, "Active stage", Kind::Choice { options: active }, ""), b[9]),
    ];
    for i in on {
        s.push(known(stage(i, 50, 30000, 50), dpi(&b, i)));
        s.push(stage_color(i, [b[13 + 7 * i], b[14 + 7 * i], b[15 + 7 * i]]));
    }
    let lods = |i| ["Very low", "Low"][i];
    s.extend([
        known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: (0..2).map(|i| opt(i, lods(i))).collect() }, ""), json!(LIFTS.iter().position(|l| *l == b[45]))),
        with(unread("motion_sync", PERFORMANCE, "Motion Sync", Kind::Toggle, ""), b[46] == 1),
        with(unread("angle_snap", PERFORMANCE, "Angle snapping", Kind::Toggle, ""), b[6] == 1),
        known(unread("rotation", PERFORMANCE, "Sensor rotation", Kind::Range { min: -30.0, max: 30.0, step: 1.0, unit: "" }, ""), if b[8] == 1 { b[7] as i8 } else { 0 }),
        known(span("debounce", PERFORMANCE, "Debounce time", 0, 10, 1, "ms"), one(DEBOUNCE, 3)?),
        known(span("sleep", "Power", "Sleep when idle after", 1, 30, 1, "min"), one(SLEEP, 3)?),
        with(unread("saver", "Power", "Battery saver", Kind::Toggle, ""), one(ECO, 3)? == 1),
        known(unread("vibration", PERFORMANCE, "Vibration", Kind::Choice { options: (0..4).zip(["Off", "Low", "Medium", "High"]).map(|(i, l)| opt(i, l)).collect() }, ""), one(HAPTIC, 3)?),
        known(span("bright_screen", LIGHT, "Screen brightness", 20, 100, 20, "%"), one(SCREEN, 3)?),
    ]);
    let light = match lamp(d, p) {
        Ok((l, at)) => {
            let e = if at == 1 && l[4] == 0 { Some(&OFF) } else { EFFECTS.get(l[6 + at] as usize) };
            let v = e.map(|e| match (e.colors, e.speed) {
                (0, false) => json!({"effect": e.value, "colors": []}),
                (0, true) => json!({"effect": e.value, "colors": [], "speed": pace_of(l[7 + at])}),
                (_, false) => json!({"effect": e.value, "colors": [hex(&l[8 + at..11 + at])]}),
                (_, true) => json!({"effect": e.value, "colors": [hex(&l[8 + at..11 + at])], "speed": pace_of(l[7 + at])}),
            });
            Some((v, percent(l[5 + at])))
        }
        Err(Error::Rejected(_)) => None,
        Err(e) => return Err(e),
    };
    if let Some((v, bright)) = light {
        s.push(known(effect("light", "Effect", &EFFECTS), json!(v)));
        s.push(known(brightness(100), bright));
    }
    let layers = [codes(&ask(d, LAYERS[0], Some(p), LEN)?), codes(&ask(d, LAYERS[1], Some(p), LEN)?)];
    let mut o = actions(&ACTIONS);
    o.extend(key_actions(KEYS).filter(known_key));
    s.push(buttons(&NAMES, o, &["Normal", "With Easy-Shift held"], "0c00", &layers));
    Ok(s)
}

pub(super) fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let (p, count, saving) = profiles(d)?;
    match id {
        "profile" => {
            let (to, count) = ((n - 1) | 0x80, count | (saving as u8) << 4);
            return send(d, &[0x10, PROFILES, to, count, 0u8.wrapping_sub(PROFILES).wrapping_sub(to).wrapping_sub(count)]);
        }
        "debounce" => return send(d, &[0x10, DEBOUNCE, n, n]),
        "sleep" => return send(d, &[0x10, SLEEP, n]),
        "saver" => return send(d, &[0x10, ECO, n]),
        "vibration" => return send(d, &[0x10, HAPTIC, n]),
        "bright_screen" => return send(d, &[0x10, SCREEN, n, ask(d, SCREEN, None, 5)?[4]]),
        "light" | "brightness" => {
            let (b, at) = lamp(d, p)?;
            let mut m = [&[0x10, LAMP, p, 1], &b[4..11 + at]].concat();
            if id == "brightness" {
                if percent(m[5 + at]) != i.n {
                    m[5 + at] = scale(n, 255);
                }
                return send(d, &m);
            }
            let Some(e) = EFFECTS.iter().position(|e| e.value == i.effect) else { return invalid("unknown effect") };
            if at == 1 {
                m[4] = (e > 0) as u8;
            }
            // The switch turns it off, and what it had stays for later.
            if at == 0 || e > 0 {
                m[6 + at] = e as u8;
            }
            if EFFECTS[e].speed && pace_of(m[7 + at]) != i.speed {
                m[7 + at] = pace(i, [2, 5, 9]);
            }
            if EFFECTS[e].colors > 0 {
                m[8 + at..11 + at].copy_from_slice(&i.color);
            }
            return send(d, &m);
        }
        BUTTONS => {
            let mut raw = [ask(d, LAYERS[0], Some(p), LEN)?, ask(d, LAYERS[1], Some(p), LEN)?];
            remap(&mut raw.each_ref().map(|b| codes(b)), i, LEFT)?;
            for (layer, at, code) in &i.buttons {
                raw[*layer][4 + 4 * at..][..4].copy_from_slice(&record(*code)?);
            }
            for (layer, b) in raw.iter().enumerate().filter(|(l, _)| i.buttons.iter().any(|x| x.0 == *l)) {
                send(d, &[&[0x10, LAYERS[layer], p], &b[4..52]].concat())?;
            }
            return Ok(());
        }
        _ => {}
    }
    let b = sensor(d, p)?;
    match id {
        "rate" | "motion_sync" => {
            let hz = if id == "rate" { HZ.iter().position(|h| *h == i.n).unwrap_or(0) as u8 } else { b[4] };
            let sync = if id == "rate" { b[46] } else { n };
            send(d, &[0x10, SENSOR, p, hz | sync << 4])
        }
        "angle_snap" => send(d, &[0x10, ANGLE, p | if b[8] == 1 { 0 } else { 0xa0 }, b[7], n]),
        "rotation" => send(d, &[0x10, ANGLE, p | if n != 0 { 0 } else { 0xa0 }, n, b[6]]),
        "lod" => {
            let Some(lift) = LIFTS.get(n as usize) else { return invalid("unknown option") };
            if !LIFTS.contains(&b[45]) {
                return invalid("that comes from another program and could not be restored");
            }
            send(d, &[0x10, LIFT, 0x93])?;
            send(d, &[0x10, LIFT, *lift])
        }
        _ => {
            let mut b = b;
            match (place(&DPI, id), place(&COLORS, id)) {
                (Some(at), _) if at < 5 => b[11 + 7 * at..13 + 7 * at].copy_from_slice(&(round(i.n, 50).max(50) / 50 - 1).to_le_bytes()),
                (_, Some(at)) if at < 5 => b[13 + 7 * at..16 + 7 * at].copy_from_slice(&i.color),
                _ if id == "dpi_stage" => b[9] = n,
                _ => return invalid("unknown setting"),
            }
            let flags = (0..5).fold(b[16] << 7, |f, i| f | b[10 + 7 * i] << i);
            let mut m = vec![0x10, STAGE, p << 4 | b[9], flags];
            m.extend((0..5).flat_map(|i| [b[11 + 7 * i], b[12 + 7 * i]]));
            m.extend((0..5).flat_map(|i| [b[13 + 7 * i], b[14 + 7 * i], b[15 + 7 * i]]));
            send(d, &m)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;
    use std::collections::BTreeMap;

    fn hexed(t: &str) -> Vec<u8> {
        t.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect()
    }

    /// Answers of a real mouse, from the tests of MC7 Studio, by what was asked.
    fn mouse() -> BTreeMap<u8, Vec<u8>> {
        [
            "1009000405204019ff63011b", "10100000020200000004010700ff000001010f0000ff000101170000646401011f000000ff01013f00e320ca0185014b", "1012000005fb", "102a00000fff0505000000e8",
            "101500000000010100000201000003010000090100000a010000050100000601000001020000010a0000060300000801000007010000000000000000000000ad",
            "1016000000000101000002010000040300000703000008030000060400000504000001080000010a0000000000000303000002030000000000000000000000ad",
            "10240002fe", "102b00640a92", "10050003fd", "101a000505f6", "1026000000",
        ].map(hexed).into_iter().map(|b| (b[1], b)).collect()
    }

    fn sim() -> Sim<BTreeMap<u8, Vec<u8>>> {
        Sim::new(mouse(), |all, sent| {
            let took = vec![0x10, 0, 0xf2, sent[1], 0, 0, 0, 0];
            if sent[1] == 0x1c { vec![took, all[&sent[3]].clone()] } else { vec![took] }
        })
    }

    /// Keeps what it is sent, where the reads of the source find it.
    #[test]
    fn everything_comes_back() {
        fn seal(b: &mut [u8]) {
            let last = b.len() - 1;
            b[last] = b[2..last].iter().fold(0u8, |s, x| s.wrapping_sub(*x));
        }
        let sim = Sim::new(mouse(), |all, sent| {
            let took = vec![0x10, 0, 0xf2, sent[1], 0, 0, 0, 0];
            if sent[1] == 0x1c {
                let mut r = all[&sent[3]].clone();
                if matches!(sent[3], SENSOR | 0x15 | 0x16 | LAMP) {
                    r[3] = sent[4];
                    seal(&mut r);
                }
                return vec![took, r];
            }
            let mut put = |what: u8, at: usize, data: &[u8]| {
                let b = all.get_mut(&what).unwrap();
                b[at..at + data.len()].copy_from_slice(data);
                if matches!(what, PROFILES | LAMP) {
                    seal(b);
                }
            };
            match sent[1] {
                PROFILES => put(PROFILES, 3, &[sent[2] & 0x7f, sent[3]]),
                SENSOR => {
                    put(SENSOR, 4, &[sent[3] & 15]);
                    put(SENSOR, 46, &[sent[3] >> 4]);
                }
                ANGLE => put(SENSOR, 6, &[sent[4], sent[3], (sent[2] < 0xa0) as u8]),
                LIFT if sent[2] == 0x93 => {}
                LIFT => put(SENSOR, 45, &sent[2..3]),
                STAGE => {
                    put(SENSOR, 9, &[sent[2] & 15]);
                    for i in 0..5 {
                        put(SENSOR, 10 + 7 * i, &[sent[3] >> i & 1, sent[4 + 2 * i], sent[5 + 2 * i], sent[14 + 3 * i], sent[15 + 3 * i], sent[16 + 3 * i]]);
                    }
                }
                LAMP => put(LAMP, 4, &sent[4..11]),
                what @ (0x15 | 0x16) => put(what, 4, &sent[3..51]),
                SCREEN => put(SCREEN, 3, &sent[2..4]),
                what => put(what, 3, &sent[2..3]),
            }
            vec![took]
        });
        crate::fuzz::contract(sim.mouse(Proto::Mc7).driver(), &[]);
    }

    fn val_of(s: &[Setting], id: &str) -> Value {
        s.iter().find(|s| s.id == id).unwrap_or_else(|| panic!("missing {id}")).value.clone()
    }

    #[test]
    fn reading() {
        let s = sim().mouse(Proto::Mc7).all();
        let want = [
            ("profile", json!(1)), ("battery", json!("99 %, charging")), ("rate", json!(4000)), ("dpi_stage", json!(4)), ("dpi_1", json!(400)), ("dpi_2", json!(800)), ("dpi_5", json!(3200)),
            ("dpi_color_2", json!({"effect": "static", "colors": ["#00ff00"]})), ("lod", json!(1)), ("motion_sync", json!(true)), ("angle_snap", json!(false)), ("rotation", json!(0)),
            ("debounce", json!(5)), ("sleep", json!(3)), ("saver", json!(false)), ("vibration", json!(2)), ("bright_screen", json!(100)),
            ("light", json!({"effect": "aimo", "colors": [], "speed": 2})), ("brightness", json!(100)),
        ];
        for (id, v) in want {
            assert_eq!(val_of(&s, id), v, "{id}");
        }
        let b = val_of(&s, "buttons");
        assert_eq!((&b["9"], &b["6"]["f"]), (&json!({"n": "00000a01", "f": "00000a01"}), &json!("0c00004e")));
        assert!(b["10"].is_null());
    }

    #[test]
    fn writing() {
        let sim = sim();
        let mut m = sim.mouse(Proto::Mc7);
        let mut sent = |id: &str, v: Value| {
            let all: Vec<_> = m.set(id, v).unwrap().into_iter().filter(|b| b[1] != 0x1c).collect();
            assert!(all.iter().all(|b| b.len() == LEN));
            all.iter().map(|b| b.iter().map(|x| format!("{x:02x}")).collect::<String>().trim_end_matches("00").to_string()).collect::<Vec<_>>()
        };
        assert_eq!(sent("profile", json!(3)), ["1012820567"]);
        assert_eq!(sent("rate", json!(1000)), ["10100010"]);
        assert_eq!(sent("motion_sync", json!(false)), ["10100002"]);
        assert_eq!(sent("angle_snap", json!(true)), ["1011a00001"]);
        assert_eq!(sent("rotation", json!(-30)), ["101100e2"]);
        assert_eq!(sent("lod", json!(0)), ["101993", "1019"]);
        assert_eq!(sent("debounce", json!(10)), ["101a0a0a"]);
        assert_eq!(sent("sleep", json!(30)), ["10051e"]);
        assert_eq!(sent("saver", json!(true)), ["102601"]);
        assert_eq!(sent("vibration", json!(3)), ["102403"]);
        assert_eq!(sent("bright_screen", json!(60)), ["102b3c0a"]);
        assert_eq!(sent("dpi_1", json!(30000)), ["1014049f57020f0017001f003f00ff000000ff000064640000ffe320ca"]);
        assert_eq!(sent("brightness", json!(50)), ["102a00010f800505"]);
        assert_eq!(sent("light", json!({"effect": "static", "colors": ["#010203"]})), ["102a00010fff0105010203"]);
        assert_eq!(sent("buttons", json!({"6": {"n": "00000304"}})), ["1015000000010100000201000003010000090100000a010000040300000601000001020000010a000006030000080100000701"]);
        assert_eq!(sent("buttons", json!({"11": {"f": "0c000316"}}))[0][6 + 80..][..8], *"00160306");
        // With the newer firmware, off is a switch of its own.
        sim.edit(|all| drop(all.insert(LAMP, hexed("102a0000010fff0505000000e7"))));
        assert_eq!(sent("light", json!({"effect": "off"})), ["102a0001000fff0505"]);
    }

    #[test]
    fn what_it_leaves_alone() {
        let sim = sim();
        // A calibration of the surface, a button from another program and a layout that could be two.
        sim.edit(|all| {
            all.get_mut(&SENSOR).unwrap()[45] = 0x92;
            all.get_mut(&0x15).unwrap()[36..40].copy_from_slice(&[0x7a, 0x12, 0x34, 0x7e]);
            let mut b = padded(&hexed("102a000001ff0505000000f6"), LEN);
            b[3] = 0;
            all.insert(LAMP, b);
        });
        let mut m = sim.mouse(Proto::Mc7);
        let s = m.all();
        assert!(val_of(&s, "lod").is_null() && s.iter().all(|s| s.id != "light"));
        sim.sent();
        for (id, v) in [("lod", json!(0)), ("buttons", json!({"9": {"n": "00000105"}})), ("buttons", json!({"1": {"n": "00000105"}})), ("buttons", json!({"2": {"n": "0c001004"}}))] {
            assert!(m.set(id, v).is_err());
        }
        assert!(sim.sent().iter().all(|b| b[1] == 0x1c));
    }
}
