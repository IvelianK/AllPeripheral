// SPDX-FileCopyrightText: 2026 paulo sergio
// SPDX-FileCopyrightText: 2026 Ripariav
// SPDX-FileCopyrightText: 2026 Alexandre Frih
// SPDX-FileCopyrightText: 2026 Brayan Spagnol
// SPDX-FileCopyrightText: 2026 hadoooooouken
// SPDX-FileCopyrightText: 2026 Daniel
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! AJAZZ AJ139 V2 MC and other mice with a YJX chip.

use super::{compx::battery, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    Ajazz,
    /// Maximum DPI. The program of MCHOSE puts fixed numbers where the other one puts a sum.
    Mchose(u16),
    /// Maximum DPI, whether its sensor has switches, whether it has the high-speed mode and whether it goes through the receiver.
    /// The author of vgn-tools could not try these on a real one.
    Vgn { max: u16, sensor: bool, fast: bool, radio: bool },
}
use Variant::*;

const HZ: [u16; 4] = [125, 250, 500, 1000];
const SLOTS: [&str; 6] = ["Left", "Right", "Wheel", "Back", "Forward", "DPI button"];
/// The mouse ignores changes in the left one, and its program never changes the DPI one.
const FREE: [&str; 6] = ["", "Right", "Wheel", "Back", "Forward", ""];
/// What an unwritten button does. The last two are the wheel.
const DEFAULTS: [[u8; 4]; 8] = [[0x20, 1, 0, 0], [0x20, 2, 0, 0], [0x20, 4, 0, 0], [0x20, 8, 0, 0], [0x20, 16, 0, 0], [0x21, 0x55, 0, 0], [0x21, 0x38, 1, 0], [0x21, 0x38, 0xff, 0]];
/// What each one of VGN carries when it is off.
const NOTHING: [u8; 6] = [0, 2, 4, 8, 16, 85];
const OFF: u32 = 0x20_00_00;
const VGN_DPI: [Act; 2] = [(0xf0_01_01, "DPI up"), (0xf0_01_02, "DPI down")];
const LEFT: u32 = 0x20_01_00;
/// Type and two data bytes.
const ACTIONS: [Act; 22] = [
    (LEFT, "Left click"), (0x20_02_00, "Right click"), (0x20_04_00, "Middle click"), (0x20_08_00, "Back"), (0x20_10_00, "Forward"), (0x21_38_01, "Scroll up"), (0x21_38_ff, "Scroll down"), (0x21_55_00, "Cycle DPI"), (0x30_cd_00, "Play/pause"),
    (0x30_b7_00, "Stop"), (0x30_b6_00, "Previous track"), (0x30_b5_00, "Next track"), (0x30_e9_00, "Volume up"), (0x30_ea_00, "Volume down"), (0x30_e2_00, "Mute"), (0x30_6f_00, "Brightness up"), (0x30_70_00, "Brightness down"),
    (0x30_92_01, "Calculator"), (0x30_94_01, "My computer"), (0x30_23_02, "Browser"), (0x30_8a_01, "Mail"), (OFF, "Disabled"),
];
/// Keyboard type: modifiers and key.
const KEYS: u16 = 0x10;
/// A macro, which the vendor app writes.
const OTHER: u32 = 0xffff_ffff;
/// Id, name and bit.
const FLAGS: [(&str, &str, u8); 3] = [("ripple", "Ripple control", 1), ("angle_snap", "Angle snapping", 0x10), ("motion_sync", "Motion Sync", 0x20)];
const MCHOSE_FLAGS: [(&str, &str, u8); 3] = [("angle_snap", "Angle snapping", 1), ("ripple", "Ripple control", 0x10), ("motion_sync", "Motion Sync", 0x20)];
const FLAGS_AT: usize = 50;

fn vgn(v: Variant) -> bool {
    matches!(v, Vgn { .. })
}

fn ask(d: &Dev, v: Variant, cmd: u8, kind: u8, data: &[u8]) -> Result<Vec<u8>> {
    if vgn(v) {
        return d.io.ask(&[0, 0x55, cmd], 65, 64, |r| r.len() >= 64 && r[1] == cmd);
    }
    let sum = match (v, cmd) {
        (Ajazz, _) => data.iter().fold(0u8, |a, b| a.wrapping_add(*b)),
        (_, 9) => 0x22,
        (_, 0x0f) => 0x0a,
        _ => 0x0b,
    };
    d.io.ask(&[&[0, 0x55, cmd, kind, sum], data].concat(), 65, 64, |r| r.len() >= 3 && r[..3] == [0xaa, cmd, kind])
}

/// Those of VGN do not promise an answer, so what was written has to be read again.
fn put(d: &Dev, cmd: u8, head: [u8; 4], data: &[u8]) -> Result<()> {
    d.io.send(&[&[0, 0x55, cmd, 0, 0], &head[..], data].concat(), 65)?;
    d.port().pause(100);
    Ok(())
}

/// Size and place of the settings block.
fn head(v: Variant) -> [u8; 5] {
    if vgn(v) {
        return [0x2e, 1, 1, 0, 0];
    }
    if v == Ajazz { [0x2f, 1, 1, 0, 0] } else { [0x30, 1, 1, 1, 0] }
}

fn config(d: &Dev, v: Variant) -> Result<Vec<u8>> {
    if matches!(v, Vgn { radio: true, .. }) && ask(d, v, 0xed, 0, &[])?[8] <= 1 {
        return Err(Error::Offline);
    }
    let r = ask(d, v, 0x0e, 0xa5, &head(v))?;
    // Without the mouse, the receiver answers with a filler block.
    if v == Ajazz && r[4] != 0x2f || r[13..25].iter().all(|b| *b == 0xff) || r[13..25].iter().all(|b| *b == 0) {
        return Err(Error::Offline);
    }
    if (1..=6).contains(&r[11]) && (1..=r[11]).contains(&r[12]) { Ok(r) } else { rejected("the settings block does not have the expected format") }
}

fn table(d: &Dev, v: Variant) -> Result<[[u8; 4]; 8]> {
    let r = ask(d, v, 8, 0xa5, &[0x20])?;
    if r[4] != 0x20 && !vgn(v) {
        return rejected("the settings block does not have the expected format");
    }
    let mut t = DEFAULTS;
    for (t, b) in t.iter_mut().zip(r[8..40].chunks(4)) {
        if b[0] != 0xff && (b[0] != 0 || vgn(v)) {
            t.copy_from_slice(b);
        }
    }
    Ok(t)
}

fn code(b: &[u8; 4]) -> u32 {
    if b[0] == 0 { OFF } else if b[0] == 0x70 || b[3] != 0 { OTHER } else { u32::from_be_bytes([0, b[0], b[1], b[2]]) }
}

/// Bits of the sensor byte, with their id and name.
fn flags(v: Variant) -> &'static [(&'static str, &'static str, u8)] {
    match v {
        Ajazz => &FLAGS,
        Mchose(26000) | Vgn { sensor: true, .. } => &MCHOSE_FLAGS,
        Mchose(_) => &MCHOSE_FLAGS[..1],
        Vgn { .. } => &[],
    }
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let r = config(d, v)?;
    let n = r[11];
    let hz = if matches!(v, Vgn { radio: false, .. }) { &HZ[3..] } else { &HZ[..] };
    let mut s = vec![
        HZ.get((r[10] as usize).wrapping_sub(1)).map_or(rate(hz), |h| known(rate(hz), *h)),
        with(span("stages", STAGES, "Number of stages", 1, 6, 1, ""), n),
        with(nth("dpi_stage", STAGES, "Active stage", n), r[12]),
    ];
    s.extend((0..n as usize).map(|i| known(match v { Mchose(max) => stage(i, 200, max, 50), Vgn { max, .. } => stage(i, 50, max, 50), Ajazz => stage(i, 50, 12000, 50) }, word(&r, 13 + 2 * i))));
    if vgn(v) {
        s.extend((0..n as usize).map(|i| stage_color(i, [r[25 + 3 * i], r[26 + 3 * i], r[27 + 3 * i]])));
    }
    let switches = !matches!(v, Vgn { sensor: false, .. });
    s.extend(switches.then(|| known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: vec![opt(1, "1 mm"), opt(2, "2 mm")] }, ""), r[49])));
    let flags = if r[FLAGS_AT] == 0xff { 0 } else { r[FLAGS_AT] };
    s.extend(self::flags(v).iter().map(|(id, label, bit)| with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), flags & bit != 0)));
    s.push(with(unread("invert_scroll", PERFORMANCE, "Invert scrolling", Kind::Toggle, ""), r[48] == 1));
    s.push(known(span("debounce", PERFORMANCE, "Debounce time", 0, if v == Ajazz { 30 } else { 20 }, 1, "ms"), r[51]));
    let sleeps = if vgn(v) { &[1, 2, 3, 5, 10, 15, 30][..] } else { &[0, 1, 3, 5, 10, 20, 30, 60][(v == Ajazz) as usize..] };
    let sleeps = sleeps.iter().map(|m| opt(*m, if *m == 0 { "Never".into() } else { format!("{m} min") })).collect();
    s.push(known(unread("sleep", "Power", "Sleep when idle after", Kind::Choice { options: sleeps }, ""), r[52]));
    if matches!(v, Mchose(_) | Vgn { fast: true, .. }) {
        s.push(with(unread("high_speed", PERFORMANCE, "High-speed mode", Kind::Toggle, ""), r[53] == 1));
    }
    let t = table(d, v)?;
    let mut o = actions(&ACTIONS);
    o.extend(key_actions(KEYS));
    if vgn(v) {
        o.extend(actions(&VGN_DPI));
    }
    s.push(buttons(if matches!(v, Mchose(_)) { &FREE } else { &SLOTS }, o, ALONE, "0010", &[t[..6].iter().map(code).collect()]));
    if matches!(v, Vgn { radio: false, .. }) {
        return Ok(s);
    }
    let b = ask(d, v, 0x30, 0xa5, &[0x2e, 1, 1, (v != Ajazz) as u8, 0, 0])?;
    s.push(battery(b[8], b[9] == 1));
    Ok(s)
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    if id == BUTTONS {
        // The table has no way to tell the filler of a receiver without mouse from buttons never written.
        config(d, v)?;
        let mut t = table(d, v)?;
        remap(&mut [t[..6].iter().map(code).collect()], i, LEFT)?;
        for (_, at, c) in &i.buttons {
            let [_, kind, x, y] = c.to_be_bytes();
            match t[..6].get_mut(*at) {
                Some(b) if vgn(v) && *c == OFF => *b = [0, NOTHING[*at], 0, 0],
                Some(b) => *b = [kind, x, y, 0],
                None => return invalid("unknown button"),
            }
        }
        if vgn(v) {
            put(d, 9, [0x20, 0, 0, 0], t.as_flattened())?;
            return if table(d, v)? == t { Ok(()) } else { rejected("the mouse did not store the change") };
        }
        return ask(d, v, 9, 0xa5, &[&[0x20, 0, 0, 0], t.as_flattened()].concat()).map(|_| ());
    }
    let mut r = config(d, v)?;
    if let Some((_, _, bit)) = flags(v).iter().find(|f| f.0 == id) {
        let now = if r[FLAGS_AT] == 0xff { 0 } else { r[FLAGS_AT] };
        r[FLAGS_AT] = if n != 0 { now | bit } else { now & !bit };
    } else {
        match (id, place(&DPI[..6], id).or(place(&COLORS[..6], id))) {
            ("rate", _) => {
                let Some(h) = HZ.iter().position(|h| *h == i.n) else { return invalid("unknown rate") };
                r[10] = h as u8 + 1;
            }
            ("stages", _) => {
                let used = r[11] as usize;
                fill(&mut r[13..25], 2, used, n as usize, |b| matches!(word(b, 0), 0 | 0xffff));
                (r[11], r[12]) = (n, r[12].min(n));
            }
            ("dpi_stage", _) => r[12] = n,
            ("invert_scroll", _) => r[48] = n,
            ("lod", _) => r[49] = n,
            ("debounce", _) => r[51] = n,
            ("sleep", _) => r[52] = n,
            ("high_speed", _) => r[53] = n,
            (_, Some(at)) if COLORS.contains(&id) => r[25 + 3 * at..28 + 3 * at].copy_from_slice(&i.color),
            (_, Some(at)) => r[13 + 2 * at..15 + 2 * at].copy_from_slice(&i.n.to_le_bytes()),
            _ => return invalid("unknown setting"),
        }
    }
    if vgn(v) {
        put(d, 0x0f, [0x2e, 1, 1, 0], &r[8..64])?;
        return if config(d, v)?[10..54] == r[10..54] { Ok(()) } else { rejected("the mouse did not store the change") };
    }
    r[4..9].copy_from_slice(&head(v));
    if v != Ajazz {
        // The program of the maker corrects what was never written and leaves the rest at zero.
        for (at, right, usual) in [(48, 0..=1, 0), (49, 1..=2, 1), (FLAGS_AT, 0..=0xfe, 0), (51, 0..=20, 8), (52, 0..=0xfe, 3), (53, 0..=1, 0)] {
            if !right.contains(&r[at]) {
                r[at] = usual;
            }
        }
        [9..10, 25..48, 54..55, 56..64].into_iter().for_each(|unused| r[unused].fill(0));
    }
    ask(d, v, 0x0f, 0xae, &r[4..64])?;
    if v != Ajazz {
        d.port().pause(60);
        if config(d, v)?[10..25] != r[10..25] {
            return rejected("the mouse did not store the change");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;

    /// Settings and buttons, as in the responses.
    type Mem = (Vec<u8>, Vec<u8>);

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 65 && b[..2] == [0, 0x55] && b[4] == b[5..].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
        let (cmd, kind, data) = (b[2], b[3], &b[5..]);
        let mut r = match (cmd, kind) {
            (0x0e, 0xa5) => return vec![m.0.clone()],
            (8, 0xa5) => m.1.clone(),
            (0x30, 0xa5) => vec![0x0a, 1, 1, 0, 0x59, 0],
            (0x0f, 0xae) => {
                m.0[4..].copy_from_slice(data);
                data.to_vec()
            }
            (9, 0xa5) => {
                assert_eq!(data[..4], [0x20, 0, 0, 0]);
                m.1 = data.to_vec();
                vec![]
            }
            _ => panic!("command {cmd:02x}"),
        };
        r.splice(..0, [0xaa, cmd, kind, 0]);
        vec![vec![0xaa, 0xfa, 0xae, 1, 0x0a], padded(&r, 64)]
    }

    fn mem() -> Mem {
        // Captured from a real mouse.
        let mut c = padded(&[0xaa, 0x0e, 0xa5, 0x44, 0x2f, 1, 1, 0, 0, 0, 4, 6, 2, 0x90, 1, 0x20, 3, 0xb0, 4, 0x40, 6, 0x60, 9, 0x80, 0x0c], 64);
        c[49..55].copy_from_slice(&[0xff, 1, 0x0a, 0x0a, 0xff, 0x51]);
        (c, [vec![0x20, 0, 0, 0], vec![0xff; 32]].concat())
    }

    #[test]
    fn reads_and_writes() {
        let mut m = Sim::new(mem(), answer).mouse(Proto::Yjx(Ajazz));
        for (id, v) in [("rate", json!(1000)), ("stages", json!(6)), ("dpi_stage", json!(2)), ("dpi_5", json!(2400)), ("lod", json!(null)), ("ripple", json!(true)), ("motion_sync", json!(false)), ("debounce", json!(10)), ("sleep", json!(10)), ("battery", json!("89 %"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        // Bytes that were not written keep their filler.
        let sent = m.set("rate", json!(500)).unwrap().pop().unwrap();
        assert_eq!((&sent[2..4], sent[11], sent[50], sent[54], sent[55]), (&[0x0f, 0xae][..], 3, 0xff, 0xff, 0x51));
        m.round(&[]);
        assert_eq!(m.val(BUTTONS)["6"]["n"], json!("00215500"));
        m.set(BUTTONS, json!({"4": {"n": "00100106"}, "5": {"n": "00309201"}})).unwrap();
        m.sim.edit(|s| assert_eq!((&s.1[16..24], &s.1[28..36]), (&[0x10, 1, 6, 0, 0x30, 0x92, 1, 0][..], &[0x21, 0x38, 1, 0, 0x21, 0x38, 0xff, 0][..])));
        assert!(m.set(BUTTONS, json!({"1": {"n": "00200200"}})).is_err());
        // A stage that was never written.
        m.sim.edit(|s| {
            *s = mem();
            s.0[11] = 3;
            s.0[19..25].copy_from_slice(&[0x60, 9, 0, 0, 0xff, 0xff]);
        });
        m.set("stages", json!(6)).unwrap();
        assert_eq!(["dpi_3", "dpi_4", "dpi_5", "dpi_6"].map(|id| m.val(id)), [1200, 2400, 1200, 1200].map(|n| json!(n)));
    }

    /// Unlike the other one, its frames carry fixed numbers.
    fn mchose(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 65 && b[..2] == [0, 0x55]);
        let r = match b[2..9] {
            [0x0e, 0xa5, 0x0b, 0x30, 1, 1, 1] => m.0.clone(),
            [8, 0xa5, 0x0b, 0x20, 0, 0, 0] => m.1.clone(),
            [0x30, 0xa5, 0x0b, 0x2e, 1, 1, 1] => vec![0xaa, 0x30, 0xa5, 0, 0x2e, 1, 1, 1, 77, 1],
            [0x0f, 0xae, 0x0a, 0x30, 1, 1, 1] => {
                m.0[10..].copy_from_slice(&b[11..]);
                vec![0xaa, 0x0f, 0xae]
            }
            [9, 0xa5, 0x22, 0x20, 0, 0, 0] => {
                m.1[8..].copy_from_slice(&b[9..]);
                vec![0xaa, 9, 0xa5, 0x41, 0x20]
            }
            _ => panic!("{b:02x?}"),
        };
        vec![vec![0xaa, 0xfa, 0xae, 1, 0x0a], padded(&r, 64)]
    }

    #[test]
    fn mchose_mice() {
        // Captured from a real G3 V2 by the author of mchose-linux.
        let mut c = padded(&[0xaa, 0x0e, 0xa5, 0xf5, 0x2e, 1, 1, 1, 0, 0, 2, 6, 3, 0x90, 1, 0x20, 3, 0x40, 6, 0x80, 0x0c, 0, 0x19, 0xe0, 0x2e], 64);
        c[49..55].copy_from_slice(&[0xff, 1, 0x0a, 3, 0xff, 0x64]);
        let keys = padded(&[0xaa, 8, 0xa5, 0x0b, 0x20], 64);
        let mut m = Sim::new((c.clone(), keys), mchose).mouse(Proto::Yjx(Mchose(12000)));
        for (id, v) in [("rate", json!(250)), ("dpi_stage", json!(3)), ("dpi_6", json!(12000)), ("lod", json!(null)), ("angle_snap", json!(true)), ("debounce", json!(10)), ("sleep", json!(3)), ("high_speed", json!(false)), ("battery", json!("77 %, charging"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert!(!m.has("motion_sync"));
        let sent = m.set("sleep", json!(0)).unwrap().into_iter().find(|b| b[2] == 0x0f).unwrap();
        assert_eq!((sent[11..26].to_vec(), &sent[49..57]), (c[10..25].to_vec(), &[0, 1, 1, 0x0a, 0, 0, 0, 0][..]));
        m.round(&[]);
        // The left button cannot change.
        assert!(m.set(BUTTONS, json!({"1": {"n": "00200200"}})).is_err());
        m.set(BUTTONS, json!({"4": {"n": "00200400"}})).unwrap();
        m.sim.edit(|s| assert_eq!(s.1[8..40], [0x20, 1, 0, 0, 0x20, 2, 0, 0, 0x20, 4, 0, 0, 0x20, 4, 0, 0, 0x20, 0x10, 0, 0, 0x21, 0x55, 0, 0, 0x21, 0x38, 1, 0, 0x21, 0x38, 0xff, 0]));
        m.sim.edit(|s| s.0[10..].fill(0xff));
        assert!(m.fails());
        let mut m = Sim::new((c, padded(&[0xaa, 8, 0xa5, 0x0b, 0x20], 64)), mchose).mouse(Proto::Yjx(Mchose(26000)));
        m.set("motion_sync", json!(true)).unwrap();
        m.sim.edit(|s| assert_eq!(s.0[50], 0x21));
    }

    /// What vgn-tools reads and sends.
    fn vgn_mouse(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 65 && b[..2] == [0, 0x55]);
        let r = match b[2..9] {
            [0x0e, 0, 0, 0, 0, 0, 0] => m.0.clone(),
            [8, 0, 0, 0, 0, 0, 0] => m.1.clone(),
            [0xed, 0, 0, 0, 0, 0, 0] => vec![0, 0xed, 0, 0, 0, 0, 0, 0, m.0[60]],
            [0x30, 0, 0, 0, 0, 0, 0] => vec![0, 0x30, 0, 0, 0, 0, 0, 0, 64, 0],
            [0x0f, 0, 0, 46, 1, 1, 0] => {
                m.0[8..].copy_from_slice(&b[9..]);
                return vec![];
            }
            [9, 0, 0, 32, 0, 0, 0] => {
                m.1[8..].copy_from_slice(&b[9..]);
                return vec![];
            }
            _ => panic!("{b:02x?}"),
        };
        vec![vec![0xaa, 0xfa, 0xae, 1, 0x0a], padded(&r, 64)]
    }

    #[test]
    fn vgn_mice() {
        // The factory settings that the source writes.
        let mut c = padded(&[0, 0x0e, 0, 0, 0, 0, 0, 0, 0, 1, 4, 6, 2, 144, 1, 32, 3, 64, 6, 128, 12, 0, 25, 0xa0, 0x8c, 144, 101], 64);
        c[49..53].copy_from_slice(&[1, 33, 8, 3]);
        c[60] = 2;
        let keys = padded(&[&[0, 8, 0, 0, 0, 0, 0, 0][..], DEFAULTS.as_flattened()].concat(), 64);
        for radio in [false, true] {
            let mut m = Sim::new((c.clone(), keys.clone()), vgn_mouse).mouse(Proto::Yjx(Vgn { max: 36000, sensor: true, fast: false, radio }));
            for (id, v) in [("rate", json!(1000)), ("dpi_6", json!(36000)), ("dpi_stage", json!(2)), ("lod", json!(1)), ("angle_snap", json!(true)), ("ripple", json!(false)), ("motion_sync", json!(true)), ("debounce", json!(8)), ("sleep", json!(3))] {
                assert_eq!(m.val(id), v, "{id}");
            }
            assert!(m.has("battery") == radio && !m.has("high_speed"));
            m.set("dpi_color_6", json!({"effect": "static", "colors": ["#2488fe"]})).unwrap();
            m.sim.edit(|s| assert_eq!((&s.0[23..25], &s.0[39..44]), (&[0xa0, 0x8c][..], &[0, 0x24, 0x88, 0xfe, 0][..])));
            m.set(BUTTONS, json!({"4": {"n": "00200000"}, "5": {"n": "00f00101"}})).unwrap();
            m.sim.edit(|s| assert_eq!(s.1[20..28], [0, 8, 0, 0, 0xf0, 1, 1, 0]));
            assert_eq!(m.val(BUTTONS)["4"]["n"], json!("00200000"));
            m.round(&COLORS);
            m.sim.edit(|s| s.0[60] = 1);
            assert_eq!(m.fails(), radio);
            // Asleep since the last read: the filler does not become the factory buttons.
            m.sim.edit(|s| s.0[60] = 2);
            m.all();
            m.sim.edit(|s| {
                s.0[60] = 1;
                s.1[8..].fill(0xff);
            });
            let i = Input { buttons: vec![(0, 3, 0x20_04_00)], ..Input::default() };
            assert_eq!(write(&m.sim.dev(), Vgn { max: 36000, sensor: true, fast: false, radio }, BUTTONS, &i).is_err(), radio);
            m.sim.edit(|s| assert_eq!(s.1[8] == 0xff, radio));
        }
        let mut m = Sim::new((c, keys), vgn_mouse).mouse(Proto::Yjx(Vgn { max: 12000, sensor: false, fast: false, radio: true }));
        assert!(!m.has("lod") && !m.has("motion_sync") && m.has("battery"));
    }

    #[test]
    fn refuses() {
        let mut m = Sim::new(mem(), answer).mouse(Proto::Yjx(Ajazz));
        let edits: [fn(&mut Mem); 4] = [|s| s.0[4] = 0x2e, |s| s.0[13..25].fill(0xff), |s| s.0[11] = 7, |s| s.1[0] = 0];
        for e in edits {
            m.sim.edit(|s| {
                *s = mem();
                e(s)
            });
            assert!(m.fails());
        }
        // A macro from the vendor app is left alone.
        m.sim.edit(|s| {
            *s = mem();
            s.1[16..20].copy_from_slice(&[0x70, 0, 1, 0]);
        });
        assert!(m.set(BUTTONS, json!({"4": {"n": "00200200"}})).is_err());
    }
}
