// SPDX-FileCopyrightText: 2026 epheo
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND Apache-2.0
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Lights of the Mad Catz R.A.T. 8+, that it keeps in each profile. From rat8-leds.

use super::*;

const COMMAND: u8 = 0x0c;
const PROFILE: u8 = 5;
/// Number, answer, profile and sum before the 733 bytes, and one more at the end.
const LEN: usize = 738;
const DATA: std::ops::Range<usize> = 4..737;
const ZONES: [usize; 3] = [164, 355, 546];
const FIXED: u8 = 1;
const EFFECTS: [EffectOpt; 3] = [OFF, STATIC, fx("rainbow", "Rainbow", 0, false, false)];

fn command(d: &Dev, args: &[u8]) -> Result<()> {
    d.set(&[&[COMMAND, 0xc4], args].concat(), 10)
}

/// It does not answer until it is ready.
fn wait(d: &Dev, id: u8, len: usize, accept: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
    for _ in 0..30 {
        d.port().pause(50);
        if let Ok(b) = d.get(id, len, len.min(DATA.end)) && accept(&b) {
            return Ok(b);
        }
    }
    Err(Error::Offline)
}

fn sum(b: &[u8]) -> u8 {
    b[DATA].iter().fold(0, |s: u8, x| s.wrapping_sub(*x))
}

/// The active profile, ready to be sent back.
fn active(d: &Dev) -> Result<Vec<u8>> {
    command(d, &[0x16])?;
    let slot = wait(d, COMMAND, 10, |b| b[..2] == [0xb0, 0xc6])?[2];
    if slot > 3 {
        return rejected("unknown profile");
    }
    command(d, &[0x0c, slot])?;
    let mut b = wait(d, PROFILE, LEN, |b| b[..3] == [PROFILE, 0xb0, slot] && b[3] == sum(b))?;
    // Erased, it is not one to be stored.
    if b[DATA].iter().all(|x| *x == b[DATA.start]) {
        return rejected("configuration of unknown format");
    }
    b[1] = 0;
    Ok(b)
}

pub(super) fn read(d: &Dev) -> Result<Vec<Setting>> {
    let b = active(d)?;
    let all = |n: usize| ZONES.iter().all(|z| b[*z..z + n] == b[ZONES[0]..ZONES[0] + n]);
    let z = &b[ZONES[0]..];
    let now = match z[0] {
        FIXED if all(5) && z[1] == 0 => json!({"effect": "off", "colors": []}),
        FIXED if all(5) => json!({"effect": "static", "colors": [hex(&z[2..5])]}),
        3 if all(1) => json!({"effect": "rainbow", "colors": []}),
        _ => Value::Null,
    };
    let mut bright = brightness(100);
    if z[0] == FIXED && all(5) {
        bright = known(bright, (z[1] as u16 * 100 + 127) / 255);
    }
    Ok(vec![known(effect("light", "Effect", &EFFECTS), now), bright])
}

pub(super) fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let mut b = active(d)?;
    for z in ZONES {
        match (id, i.effect) {
            ("brightness", _) if b[z] != FIXED => return invalid("the current effect has no brightness"),
            ("brightness", _) => b[z + 1] = scale(i.n as u8, 255),
            // It keeps what each effect had.
            (_, "rainbow") => b[z] = 3,
            (_, "off") => b[z..z + 2].copy_from_slice(&[FIXED, 0]),
            (_, "static") => {
                b[z] = FIXED;
                if b[z + 1] == 0 {
                    b[z + 1] = 0xff;
                }
                b[z + 2..z + 5].copy_from_slice(&i.color);
            }
            _ => return invalid("unknown effect"),
        }
    }
    b[3] = sum(&b);
    d.set(&b, LEN)?;
    wait(d, COMMAND, 10, |r| r[..3] == [0xb0, PROFILE, b[2]] && r[3] == r[4])?;
    command(d, &[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;

    #[test]
    fn rat8() {
        let mut b = vec![0; LEN];
        b[..3].copy_from_slice(&[PROFILE, 0xb0, 2]);
        // The block of a new mouse.
        for z in ZONES {
            b[z..z + 14].copy_from_slice(&[3, 0xff, 0xff, 0, 0, 4, 0, 1, 0, 0x10, 0, 7, 0xff, 0xff]);
        }
        b[3] = sum(&b);
        let sim = Sim::new(b, |b, sent| match *sent {
            [COMMAND, 0xc4, 0x16, ..] => vec![vec![], vec![0xb0, 0xc6, 2, 0, 0, 0, 0, 0, 0, 0]],
            [COMMAND, 0xc4, 0x0c, slot, ..] => {
                assert_eq!((slot, sent.len()), (2, 10));
                vec![b.clone()]
            }
            [COMMAND, 0xc4, 0, ..] => vec![],
            [PROFILE, 0, 2, s, ..] => {
                assert!(sent.len() == LEN && s == sum(sent));
                b[3..].copy_from_slice(&sent[3..]);
                vec![vec![0xb0, PROFILE, 2, 7, 7, 0, 0, 0, 0, 0]]
            }
            _ => unreachable!(),
        });
        let mut m = sim.mouse(Proto::Rat8);
        assert_eq!(m.val("light"), json!({"effect": "rainbow", "colors": []}));
        assert!(m.val("brightness").is_null() && m.set("brightness", json!(50)).is_err());
        let sent = m.set("light", json!({"effect": "static", "colors": ["#010203"]})).unwrap();
        assert!(ZONES.iter().all(|z| sent[2][*z..z + 14] == [1, 0xff, 1, 2, 3, 4, 0, 1, 0, 0x10, 0, 7, 0xff, 0xff]));
        assert_eq!(sent[3], padded(&[COMMAND, 0xc4], 10));
        assert_eq!(m.val("light"), json!({"effect": "static", "colors": ["#010203"]}));
        m.set("brightness", json!(50)).unwrap();
        assert_eq!(m.val("brightness"), json!(50));
        m.set("light", json!({"effect": "off"})).unwrap();
        assert_eq!((m.val("light")["effect"].clone(), m.val("brightness")), (json!("off"), json!(0)));
        crate::fuzz::contract(m.driver(), &[]);
        // Everything else stays as it was.
        sim.edit(|b| {
            b[DATA].iter_mut().enumerate().filter(|(i, _)| !ZONES.iter().any(|z| (z - 4..z + 1).contains(i))).for_each(|(i, x)| *x = i as u8);
            b[3] = sum(b);
        });
        m.set("light", json!({"effect": "static", "colors": ["#010203"]})).unwrap();
        sim.edit(|b| assert!(b[DATA].iter().enumerate().filter(|(i, _)| !ZONES.iter().any(|z| (z - 4..z + 1).contains(i))).all(|(i, x)| *x == i as u8)));
        for with in [0, 0xff] {
            sim.edit(|b| {
                b[DATA].fill(with);
                b[3] = sum(b);
            });
            assert!(m.driver().write("light", &json!({"effect": "off"})).is_err() && m.sim.sent().iter().all(|s| s[0] == COMMAND));
        }
        sim.edit(|b| {
            ZONES.iter().for_each(|z| b[*z..z + 5].copy_from_slice(&[1, 2, 3, 4, 5]));
            b[3] = sum(b);
        });
        // One zone of its own.
        sim.edit(|b| {
            b[ZONES[1]] = 2;
            b[3] = sum(b);
        });
        assert!(m.val("light").is_null() && m.val("brightness").is_null());
        sim.edit(|b| b[3] ^= 1);
        assert!(m.fails());
    }
}
