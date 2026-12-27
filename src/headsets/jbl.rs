// SPDX-FileCopyrightText: 2026 umarabdullah23
// SPDX-FileCopyrightText: 2026 eternalthiago-netizen
// SPDX-FileCopyrightText: 2026 Holger Milz
// SPDX-FileCopyrightText: 2026 Thiago Vespa
// SPDX-FileCopyrightText: 2026 Matheus Nicéas
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-FileCopyrightText: 2026 Cluxnei
// SPDX-FileCopyrightText: 2026 Visner-org
// SPDX-FileCopyrightText: 2026 MertBak
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! JBL Quantum 350, 360, 610, 650, 800, 810, 910 and 950.
//!
//! The colors of the 610 and 810 are left out: a wrong number of segments damages the lighting controller of the 810.
use super::*;

#[derive(Clone, Copy)]
pub enum Variant {
    /// One report for each setting.
    Q610,
    Q810,
    /// Like the 610, but only its battery is known. Also the 350, 800 and 910.
    Q360,
    /// Numbered settings inside a single report.
    Q650,
    Q950,
}
use Variant::*;

const BATTERY: u16 = 0x0d;
const MUTE: u16 = 0x0c03;
const MIX: u16 = 0x14;
const ANC: u16 = 0x18;
const AMBIENT: u16 = 0x19;
const SPATIAL: u16 = 0x21;
const SIDETONE: u16 = 0x23;
const LINKED: u16 = 0x35;
const ON: u8 = 0x80;
const SPACES: [u8; 3] = [0, 0x81, 0x82];

fn tone() -> Setting {
    choice("sidetone", SOUND, "Sidetone", &["Off", "Low", "Medium", "High"])
}

fn anc() -> Setting {
    choice("anc", SOUND, "Noise cancellation", &["Off", "On", "Ambient sound"])
}

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    match v {
        Q360 | Q610 | Q810 => {
            if !matches!(v, Q810) && report(io, 0x68)? == 0 {
                return Err(Error::Offline);
            }
            let level = match report(io, 0x49)? {
                0 if matches!(v, Q810) => return Err(Error::Offline),
                p @ 0..=100 => Ok((Some(p as u32), false)),
                _ => rejected("battery level out of range"),
            };
            if matches!(v, Q360) {
                return Ok(vec![battery(level)?]);
            }
            let mut s = vec![battery(level)?, mic_state(report(io, 0x67)? == 0)];
            let mix = report(io, 0x62)? as u32;
            if mix <= 16 {
                s.push(chatmix((mix * 25 / 2).min(100), ((16 - mix) * 25 / 2).min(100)));
            }
            if matches!(v, Q810) {
                s.push(with(anc(), report(io, 0x45)?));
            }
            s.push(with(tone(), report(io, 0x5c)?));
            s.push(with(idle_choice(&[0, 30, 60, 120]), report(io, 0x75)? as u16 * 5));
            s.push(with(toggle("light", LIGHT, "Lights"), report(io, 0x4a)? != 0));
            Ok(s)
        }
        Q650 => {
            if value(io, LINKED)? & ON == 0 {
                return Err(Error::Offline);
            }
            let level = value(io, BATTERY)?;
            let side = value(io, SIDETONE)?;
            Ok(vec![
                battery(if level & 0x7f <= 100 { Ok((Some(level as u32 & 0x7f), level & ON != 0)) } else { rejected("battery level out of range") })?,
                with(toggle("mic_mute", MIC, "Microphone muted"), value(io, MUTE)? & ON != 0),
                known(tone(), if side & ON != 0 { side & 0x7f } else { 0 }),
            ])
        }
        Q950 => {
            // The base station answers the rest from memory even if the headset is off.
            if value(io, LINKED)? != ON {
                return Err(Error::Offline);
            }
            let level = value(io, BATTERY)?;
            let mix = value(io, MIX)?;
            let mode = if value(io, AMBIENT)? == ON { 2 } else { (value(io, ANC)? == ON) as u8 };
            let space = value(io, SPATIAL)?;
            Ok(vec![
                battery(if level <= 100 { Ok((Some(level as u32), false)) } else { rejected("battery level out of range") })?,
                mic_state(value(io, MUTE)? == ON),
                with(anc(), mode),
                with(choice("spatial", SOUND, "Spatial sound", &["Off", "Fixed", "With head tracking"]), SPACES.iter().position(|s| *s == space)),
                with(range("chat_mix", SOUND, "Chat share in the game/chat mix", 100), mix.checked_sub(128).filter(|m| *m <= 100)),
            ])
        }
    }
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let (to, now, value) = match (v, id) {
        (Q810, "anc") => (0x46, 0x45, n),
        (Q610 | Q810, "sidetone") => (0x5d, 0x5c, n),
        (Q610 | Q810, "idle") => (0x75, 0x75, (i.n / 5) as u8),
        (Q610 | Q810, "light") => (0x4b, 0x4a, n),
        // Only the first bit counts: it reads back 0xff or 0x7f.
        (Q650, "mic_mute") => return set(io, MUTE, n << 7, ON),
        // Turning it off keeps the level.
        (Q650, "sidetone") => {
            let v = if n > 0 { ON | n } else { value(io, SIDETONE)? & 0x7f };
            return set(io, SIDETONE, v, 0xff);
        }
        // Off and On also turn the ambient sound off: the headset does it.
        (Q950, "anc") => return set(io, if n == 2 { AMBIENT } else { ANC }, if n > 0 { ON } else { 0 }, 0xff),
        (Q950, "spatial") => return set(io, SPATIAL, SPACES[n.min(2) as usize], 0xff),
        (Q950, "chat_mix") => return set(io, MIX, 128 + n, 0xff),
        _ => return invalid("unknown setting"),
    };
    if matches!(v, Q610) {
        io.main.feature(&[to, value])?;
        for _ in 0..10 {
            io.main.pause(50);
            if report(io, now)? == value {
                return Ok(());
            }
        }
        return rejected("the headset does not confirm the change");
    }
    // It ignores some writes, unless what the official program reads on connecting is read before.
    for _ in 0..4 {
        for id in [0x68, 0x67, 0x62, 0x5c, 0x75, 0x49, 0x51, 0x47, 0x4a, 0x45] {
            let _ = report(io, id);
        }
        io.main.feature(&[to, value, 2][..if to == 0x75 { 3 } else { 2 }])?;
        io.main.pause(400);
        if report(io, now)? == value {
            return Ok(());
        }
    }
    rejected("the headset does not confirm the change")
}

fn report(io: &Io, id: u8) -> Result<u8> {
    let mut b = [0; 64];
    b[0] = id;
    let n = io.main.get_feature(&mut b)?;
    // It answers with another report to those it does not know.
    if n < 2 || b[0] != id { rejected("unknown response") } else { Ok(b[1]) }
}

fn frame(io: &Io, kind: u8, id: u16, data: &[u8]) -> Result<()> {
    let [lo, hi] = id.to_le_bytes();
    io.main.feature(&padded(&[&[0x88, 0, 0xdd, kind, 0, 1, 0, 2 + data.len() as u8, 0, lo, hi], data].concat(), 64))
}

fn value(io: &Io, id: u16) -> Result<u8> {
    io.drain(0)?;
    frame(io, 1, id, &[])?;
    let r = io.receive(WAIT, |r| r.len() > 15 && r[..4] == [0x86, 0, 0xdd, 1] && r[11..13] == id.to_le_bytes())?;
    Ok(r[15])
}

fn set(io: &Io, id: u16, v: u8, mask: u8) -> Result<()> {
    for _ in 0..2 {
        frame(io, 2, id, &[1, 0, v])?;
        io.main.pause(150);
        if (value(io, id)? ^ v) & mask == 0 {
            return Ok(());
        }
    }
    rejected("the headset does not confirm the change")
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    #[test]
    fn q810() {
        let f = Fake::new([&[0x49, 95], &[0x67, 0], &[0x62, 8], &[0x45, 2], &[0x5c, 3], &[0x75, 12, 2], &[0x4a, 1]]);
        let s = read_all(&f, |io| read(io, Q810));
        assert_eq!((text(&s, "battery"), text(&s, "mic_state"), text(&s, "chatmix")), (json!("95 %"), json!("Muted"), json!("Game 100 %, chat 100 %")));
        assert_eq!((text(&s, "anc"), text(&s, "sidetone"), text(&s, "idle"), text(&s, "light")), (json!(2), json!(3), json!(60), json!(true)));
        let mut replies = vec![vec![0x68, 1]; 10];
        replies.push(vec![0x75, 24, 2]);
        f.0.borrow_mut().replies = replies.into();
        write(&f.io(), Q810, "idle", &n(120)).unwrap();
        assert_eq!(f.sent(), [(vec![0x75, 24, 2], 3)]);
        assert_eq!(read(&Fake::new([&[0x49, 0]]).io(), Q810).err(), Some(Error::Offline));
        // The nearest report it knows.
        assert!(matches!(read(&Fake::new([&[0x47, 95]]).io(), Q810), Err(Error::Rejected(_))));
    }

    #[test]
    fn q610() {
        let f = Fake::new([&[0x68, 1], &[0x49, 60], &[0x67, 1], &[0x62, 16], &[0x5c, 2], &[0x75, 6], &[0x4a, 0]]);
        let s = read_all(&f, |io| read(io, Q610));
        assert_eq!((text(&s, "battery"), text(&s, "mic_state"), text(&s, "chatmix")), (json!("60 %"), json!("Active"), json!("Game 100 %, chat 0 %")));
        assert_eq!((text(&s, "sidetone"), text(&s, "idle"), text(&s, "light")), (json!(2), json!(30), json!(false)));
        assert!(s.iter().all(|s| s.id != "anc"));
        // It takes a moment to answer with the new value.
        f.0.borrow_mut().replies = [vec![0x75, 6], vec![0x75, 24]].into();
        write(&f.io(), Q610, "idle", &n(120)).unwrap();
        assert_eq!(f.sent(), [(vec![0x75, 24], 2)]);
        assert_eq!(read(&Fake::new([&[0x68, 0]]).io(), Q610).err(), Some(Error::Offline));
    }

    #[test]
    fn only_the_battery() {
        let s = read(&Fake::new([&[0x68, 1], &[0x49, 85]]).io(), Q360).unwrap();
        assert_eq!((s.len(), text(&s, "battery")), (1, json!("85 %")));
        assert_eq!(read(&Fake::new([&[0x68, 0], &[0x49, 85]]).io(), Q360).err(), Some(Error::Offline));
    }

    fn r(kind: u8, id: u16, v: u8) -> Vec<u8> {
        [&[0x86, 0, 0xdd, kind, 0, 1, 0, 7, 0, 0, 0], &id.to_le_bytes()[..], &[1, 0, v]].concat()
    }

    #[test]
    fn everything_comes_back() {
        use std::collections::BTreeMap;
        let each = |kind: fn(&Variant) -> bool, sim: &dyn Fn() -> Box<dyn Port>| {
            for m in models::MODELS.iter().filter(|m| matches!(&m.proto, Proto::Jbl(v) if kind(v))) {
                crate::fuzz::contract(&mut Headset::new(m, Io::new(sim(), None)), &[]);
            }
        };
        each(|v| matches!(v, Q610 | Q810), &|| {
            crate::fuzz::Kept::new(BTreeMap::from([(0x68, 1), (0x49, 60), (0x67, 1), (0x62, 16), (0x45, 2), (0x5c, 2), (0x75, 6), (0x4a, 0)]), |all: &mut BTreeMap<u8, u8>, d| match *d {
                [id] => vec![vec![id, all.get(&id).copied().unwrap_or(0)]],
                [id, v, ..] => {
                    all.insert(if id == 0x75 { id } else { id - 1 }, v);
                    vec![]
                }
                _ => unreachable!(),
            })
        });
        each(|v| matches!(v, Q650 | Q950), &|| {
            let all = [(LINKED, 0x80), (BATTERY, 45), (SIDETONE, 2), (MUTE, 0), (MIX, 178), (AMBIENT, 0), (ANC, 0x80), (SPATIAL, 0x82)];
            crate::fuzz::Kept::new(BTreeMap::from(all), |all: &mut BTreeMap<u16, u8>, d| {
                let id = u16::from_le_bytes([d[9], d[10]]);
                if d[3] == 1 {
                    return vec![r(1, id, all[&id])];
                }
                all.insert(id, d[13]);
                if id == ANC {
                    all.insert(AMBIENT, 0);
                }
                vec![]
            })
        });
    }

    #[test]
    fn q650() {
        let f = Fake::default();
        f.0.borrow_mut().replies = vec![r(1, LINKED, 0xff), r(1, BATTERY, 0x80 | 45), r(1, SIDETONE, 2), r(1, MUTE, 0x7f)].into();
        let s = read_all(&f, |io| read(io, Q650));
        assert_eq!((text(&s, "battery"), text(&s, "mic_mute"), text(&s, "sidetone")), (json!("45 %, charging"), json!(false), json!(0)));
        f.sent();
        f.0.borrow_mut().replies = vec![r(1, MUTE, 0xff)].into();
        write(&f.io(), Q650, "mic_mute", &n(1)).unwrap();
        assert_eq!(f.sent()[0], (vec![0x88, 0, 0xdd, 2, 0, 1, 0, 5, 0, 3, 0x0c, 1, 0, 0x80], 64));
        f.0.borrow_mut().replies = vec![r(1, SIDETONE, 0x83), r(1, SIDETONE, 3)].into();
        write(&f.io(), Q650, "sidetone", &n(0)).unwrap();
        assert_eq!(f.sent()[1].0[9..], [0x23, 0, 1, 0, 3]);
        f.0.borrow_mut().replies = vec![r(1, LINKED, 0x7f)].into();
        assert_eq!(read(&f.io(), Q650).err(), Some(Error::Offline));
    }

    #[test]
    fn q950() {
        let f = Fake::default();
        // An event in between is ignored.
        f.0.borrow_mut().replies = vec![r(1, LINKED, 0x80), r(3, BATTERY, 1), r(1, BATTERY, 80), r(1, MIX, 178), r(1, AMBIENT, 0), r(1, ANC, 0x80), r(1, SPATIAL, 0x82), r(1, MUTE, 0)].into();
        let s = read_all(&f, |io| read(io, Q950));
        assert_eq!((text(&s, "battery"), text(&s, "mic_state")), (json!("80 %"), json!("Active")));
        assert_eq!((text(&s, "anc"), text(&s, "spatial"), text(&s, "chat_mix")), (json!(1), json!(2), json!(50)));
        assert_eq!(f.sent()[0], (vec![0x88, 0, 0xdd, 1, 0, 1, 0, 2, 0, 0x35], 64));
        f.0.borrow_mut().replies = vec![r(1, AMBIENT, 0x80)].into();
        write(&f.io(), Q950, "anc", &n(2)).unwrap();
        assert_eq!(f.sent()[0], (vec![0x88, 0, 0xdd, 2, 0, 1, 0, 5, 0, 0x19, 0, 1, 0, 0x80], 64));
        f.0.borrow_mut().replies = vec![r(1, ANC, 0)].into();
        let before = f.sent().len();
        write(&f.io(), Q950, "anc", &n(0)).unwrap();
        assert_eq!(f.sent()[before].0[9..], [0x18, 0, 1]);
        f.0.borrow_mut().replies = vec![r(1, LINKED, 0)].into();
        assert_eq!(read(&f.io(), Q950).err(), Some(Error::Offline));
    }
}
