// SPDX-FileCopyrightText: 2026 Davlatbek
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! AULA V9 and X9 mice, wired or through their receivers. From Aulaar.

use super::{compx::battery, *};

const BEGIN: u8 = 1;
const END: u8 = 2;
const INFO: u8 = 3;
const GET: u8 = 5;
const PUT: u8 = 6;
const CHARGE: u8 = 0x1a;
const AWAKE: u8 = 0xaa;

const HZ: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
const SLEEPS: [u16; 6] = [180, 240, 300, 600, 900, 1200];
const BOUNCES: [u8; 6] = [1, 2, 4, 6, 8, 10];
const EFFECTS: [EffectOpt; 6] = [STATIC, BREATHING, fx("blink", "Blinking", 1, true, false), SPECTRUM, fx("wave", "Wave", 0, true, true), OFF];
const STAGE_LIGHT: [EffectOpt; 3] = [OFF, STATIC_PLAIN, fx("breathing", "Breathing", 0, true, false)];
const STATIC_PLAIN: EffectOpt = fx("static", "Static", 0, false, false);
/// Id, name and place in the settings.
const TOGGLES: [(&str, &str, usize); 2] = [("motion_sync", "Motion Sync", 71), ("angle_snap", "Angle snapping", 72)];

const LIGHT_AT: usize = 1;
const RATE_AT: usize = 10;
const ACTIVE: usize = 12;
const LOD: usize = 13;
/// Six of nine bytes: in use, separate axes, both axes and the color.
const STAGES_AT: usize = 14;
const SLEEP: usize = 68;
const BOUNCE: usize = 70;
const ROTATION: usize = 74;
const STAGE_LIGHT_AT: usize = 76;

fn ask(d: &Dev, cmd: u8, at: usize, size: u8, data: &[u8]) -> Result<Vec<u8>> {
    d.io.drain(0)?;
    let [low, high] = (at as u16).to_le_bytes();
    d.io.send(&[&[4, 0, 0, cmd, size, low, high, 0], data].concat(), 64)?;
    d.io.receive(2000, |r| r.len() == 64 && r[0] == 4 && r[3] == cmd)
}

fn step(air: bool) -> usize {
    if air { 24 } else { 56 }
}

fn order(d: &Dev, air: bool, cmd: u8) -> Result<u8> {
    ask(d, cmd, 0, step(air) as u8, &[]).map(|r| r[8])
}

/// Always closed, even if it fails halfway.
fn session<T>(d: &Dev, air: bool, f: impl FnOnce() -> Result<T>) -> Result<T> {
    order(d, air, BEGIN)?;
    let r = f();
    let end = order(d, air, END);
    r.and_then(|r| end.map(|_| r))
}

fn get(d: &Dev, air: bool, cmd: u8, len: usize) -> Result<Vec<u8>> {
    session(d, air, || {
        let mut out = Vec::new();
        while out.len() < len {
            let size = step(air).min(len - out.len());
            let r = ask(d, cmd, out.len(), size as u8, &[])?;
            if r[4] as usize != size {
                return rejected("incomplete response");
            }
            out.extend_from_slice(&r[8..8 + size]);
        }
        Ok(out)
    })
}

fn put(d: &Dev, air: bool, b: &[u8]) -> Result<()> {
    session(d, air, || {
        for (i, part) in b.chunks(step(air)).enumerate() {
            let r = ask(d, PUT, i * step(air), part.len() as u8, part)?;
            if !r[8..].starts_with(part) {
                return rejected("the mouse did not store the change");
            }
        }
        Ok(())
    })
}

/// Seen from the start of a stage.
fn table(b: &[u8]) -> impl Iterator<Item = &[u8]> {
    b[STAGES_AT..STAGES_AT + 54].chunks(9)
}

fn config(d: &Dev, air: bool) -> Result<Vec<u8>> {
    // The receiver answers for a mouse that is asleep.
    if air && order(d, air, AWAKE)? == 0 {
        return Err(Error::Offline);
    }
    let b = get(d, air, GET, 128)?;
    let good = b[ACTIVE] < 6 && table(&b).all(|s| s[0] <= 1 && s[1] <= 1 && (100..=42000).contains(&word(s, 2)));
    if good { Ok(b) } else { rejected("the settings block does not have the expected format") }
}

/// How many stages are in use, if they are the first ones.
fn used(b: &[u8]) -> Option<u8> {
    let n = table(b).take_while(|s| s[0] == 1).count();
    (n > 0 && table(b).skip(n).all(|s| s[0] == 0)).then_some(n as u8)
}

fn lit(s: Setting, e: Option<&EffectOpt>, color: &[u8], speed: u8, direction: u8) -> Setting {
    let Some(e) = e else { return s };
    let colors = if e.colors == 1 { vec![hex(color)] } else { vec![] };
    with(s, json!({ "effect": e.value, "colors": colors, "speed": speed.clamp(1, 3), "direction": direction.clamp(1, 2) }))
}

pub(super) fn read(d: &Dev, air: bool) -> Result<Vec<Setting>> {
    let b = config(d, air)?;
    let model = get(d, air, INFO, 10)?[7];
    let mut s = vec![known(rate(&HZ), HZ.get(b[RATE_AT + !air as usize] as usize).copied().unwrap_or(0))];
    let n = used(&b);
    if let Some(n) = n {
        s.push(with(span("stages", STAGES, "Number of stages", 1, 6, 1, ""), n));
    }
    let n = n.unwrap_or(6);
    s.push(known(nth("dpi_stage", STAGES, "Active stage", n), b[ACTIVE] + 1));
    for (i, t) in table(&b).take(n as usize).enumerate() {
        s.push(known(stage(i, 100, 42000, 50), word(t, 2)));
        s.push(stage_color(i, [t[6], t[7], t[8]]));
    }
    let l = &b[STAGE_LIGHT_AT..];
    s.push(lit(effect("dpi_light", "DPI light", &STAGE_LIGHT), STAGE_LIGHT.get(l[0] as usize), &[], l[2].saturating_add(1), 1));
    s.push(known(span("dpi_light_level", LIGHT, "DPI light brightness", 0, 2, 1, ""), l[1]));
    s.push(known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: vec![opt(0, "1 mm"), opt(1, "2 mm")] }, ""), b[LOD]));
    for (id, label, at) in TOGGLES {
        s.push(with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), b[at] != 0));
    }
    let kind = Kind::Range { min: -30.0, max: 30.0, step: 1.0, unit: "°" };
    s.push(known(unread("rotation", PERFORMANCE, "Sensor rotation", kind, "Makes up for holding the mouse at an angle."), b[ROTATION] as i8));
    s.push(known(unread("debounce", PERFORMANCE, "Debounce time", Kind::Choice { options: BOUNCES.map(|n| opt(n, format!("{n} ms"))).into() }, ""), b[BOUNCE]));
    s.push(known(doze(&SLEEPS), word(&b, SLEEP)));
    // The X9 have no light besides the one of the DPI.
    if matches!(model, 3..=10) {
        let l = &b[LIGHT_AT..];
        let speed = [1, 2, 2, 3].get(l[2] as usize).copied().unwrap_or(3);
        s.push(lit(effect("light", "Effect", &EFFECTS), EFFECTS.get(l[0] as usize), &l[5..8], speed, l[3]));
        s.push(known(brightness(3), l[1]));
    }
    s.push(battery(match order(d, air, CHARGE)? { 0 => 255, n => n }, false));
    Ok(s)
}

pub(super) fn write(d: &Dev, air: bool, id: &str, i: &Input) -> Result<()> {
    let old = config(d, air)?;
    let mut b = old.clone();
    let n = i.n as u8;
    if let Some(t) = TOGGLES.iter().find(|t| t.0 == id) {
        b[t.2] = n;
    } else if let Some(at) = place(&DPI[..6], id) {
        let t = &mut b[STAGES_AT + 9 * at..][..9];
        let y = if t[1] == 1 { word(t, 4) } else { i.n };
        t[2..4].copy_from_slice(&i.n.to_le_bytes());
        t[4..6].copy_from_slice(&y.to_le_bytes());
    } else if let Some(at) = place(&COLORS[..6], id) {
        b[STAGES_AT + 9 * at + 6..][..3].copy_from_slice(&i.color);
    } else {
        let code = |list: &[EffectOpt]| list.iter().position(|e| e.value == i.effect).map(|p| p as u8).ok_or_else(|| Error::Invalid("unknown effect".into()));
        match id {
            "rate" => b[RATE_AT + !air as usize] = HZ.iter().position(|h| *h == i.n).unwrap_or(3) as u8,
            "stages" => {
                for at in 0..6 {
                    b[STAGES_AT + 9 * at] = (at < n as usize) as u8;
                }
                b[ACTIVE] = b[ACTIVE].min(n - 1);
            }
            "dpi_stage" => b[ACTIVE] = n - 1,
            "dpi_light" => {
                b[STAGE_LIGHT_AT] = code(&STAGE_LIGHT)?;
                b[STAGE_LIGHT_AT + 2] = pace(i, [0, 1, 2]);
            }
            "dpi_light_level" => b[STAGE_LIGHT_AT + 1] = n,
            "lod" => b[LOD] = n,
            "rotation" => b[ROTATION] = n,
            "debounce" => b[BOUNCE] = n,
            "sleep" => b[SLEEP..SLEEP + 2].copy_from_slice(&i.n.to_le_bytes()),
            "light" => {
                let l = &mut b[LIGHT_AT..];
                l[0] = code(&EFFECTS)?;
                l[2] = pace(i, [0, 1, 3]);
                l[3] = i.direction.clamp(1, 2);
                // The ones with their own colors.
                l[4] = matches!(l[0], 3 | 4) as u8;
                if matches!(l[0], 0..=2) {
                    l[5..8].copy_from_slice(&i.color);
                }
            }
            "brightness" => b[LIGHT_AT + 1] = n,
            _ => return invalid("unknown setting"),
        }
    }
    if b == old { Ok(()) } else { put(d, air, &b) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    #[derive(Clone)]
    struct Mem {
        config: Vec<u8>,
        model: u8,
        awake: bool,
        open: bool,
        keeps: bool,
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 64 && b[0] == 4);
        let (at, size) = (word(b, 5) as usize, b[4] as usize);
        let mut r = b.to_vec();
        match b[3] {
            BEGIN => m.open = true,
            END => m.open = false,
            INFO => r[8..8 + size].copy_from_slice(&[0, 0, 0, 0, 0, 0, 0, m.model, 0, 0][at..at + size]),
            GET => r[8..8 + size].copy_from_slice(&m.config[at..at + size]),
            PUT => {
                assert!(m.open);
                if m.keeps {
                    m.config[at..at + size].copy_from_slice(&b[8..8 + size]);
                } else {
                    r[8] ^= 1;
                }
            }
            CHARGE => r[8] = 73,
            AWAKE => r[8] = m.awake as u8,
            c => panic!("command {c:02x}"),
        }
        // On its own it also sends events, in report 3.
        vec![padded(&[3, 1, 4], 64), r]
    }

    fn mouse(air: bool, model: u8) -> SimMouse<Mem> {
        let mut c = vec![0u8; 128];
        c[..14].copy_from_slice(&[0, 0, 3, 2, 1, 0, 0xff, 0x80, 0, 0, 3, 4, 1, 0]);
        for (i, dpi) in [400u16, 800, 1600, 3200, 6400, 42000].into_iter().enumerate() {
            let [l, h] = dpi.to_le_bytes();
            c[14 + 9 * i..][..9].copy_from_slice(&[(i < 4) as u8, 0, l, h, l, h, 1, 2, i as u8]);
        }
        c[68..79].copy_from_slice(&[0x2c, 1, 4, 1, 0, 0x55, 0xfb, 0, 1, 2, 1]);
        c[127] = 0x77;
        Sim::new(Mem { config: c, model, awake: true, open: false, keeps: true }, answer).mouse(Proto::Aula(air))
    }

    #[test]
    fn aula() {
        for air in [false, true] {
            mouse(air, 5).round(&[&["light", "dpi_light"], &COLORS[..]].concat());
        }
        let mut m = mouse(true, 5);
        for (id, v) in [("rate", json!(1000)), ("stages", json!(4)), ("dpi_stage", json!(2)), ("dpi_3", json!(1600)), ("rotation", json!(-5)), ("sleep", json!(300)), ("brightness", json!(3)), ("battery", json!("73 %"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!((mouse(false, 5).val("rate"), mouse(false, 0).has("light"), m.has("dpi_5")), (json!(2000), false, false));
        // Through the receiver: awake, begin, six reads, end; then begin, six pieces and end.
        let sent = m.set("dpi_2", json!(12000)).unwrap();
        assert_eq!(sent.len(), 1 + 8 + 8);
        assert_eq!((&sent[0][..6], &sent[1][..6], &sent[2][..8], &sent[7][..8]), (&[4, 0, 0, 0xaa, 24, 0][..], &[4, 0, 0, 1, 24, 0][..], &[4, 0, 0, 5, 24, 0, 0, 0][..], &[4, 0, 0, 5, 8, 120, 0, 0][..]));
        assert_eq!(sent[10][..8 + 24], [4, 0, 0, 6, 24, 0, 0, 0, 0, 0, 3, 2, 1, 0, 0xff, 0x80, 0, 0, 3, 4, 1, 0, 1, 0, 0x90, 1, 0x90, 1, 1, 2, 0, 1]);
        assert_eq!(sent[11][..14], [4, 0, 0, 6, 24, 24, 0, 0, 0, 0xe0, 0x2e, 0xe0, 0x2e, 1]);
        // By cable it goes in pieces of 56.
        let mut w = mouse(false, 5);
        let sent = w.set("light", json!({ "effect": "wave", "colors": [], "speed": 3, "direction": 2 })).unwrap();
        assert_eq!((sent.len(), &sent[6][..16]), (5 + 5, &[4, 0, 0, 6, 56, 0, 0, 0, 0, 4, 3, 3, 2, 1, 0xff, 0x80][..]));
        assert_eq!((&sent[8][3..7], sent[8][8 + 15]), (&[6, 16, 112, 0][..], 0x77));
        // Separate axes stay separate, and unused stages can come back.
        w.sim.edit(|s| (s.config[15], s.config[18]) = (1, 0x20));
        w.set("dpi_1", json!(500)).unwrap();
        w.set("stages", json!(6)).unwrap();
        w.sim.edit(|s| assert_eq!((&s.config[14..20], s.config[59]), (&[1, 1, 0xf4, 1, 0x20, 1][..], 1)));
        w.sim.edit(|s| s.config[14] = 0);
        assert!(!w.has("stages") && w.has("dpi_6"));
        w.sim.edit(|s| s.keeps = false);
        assert!(w.set("lod", json!(1)).is_err());
        w.sim.edit(|s| assert!(!s.open));
        m.sim.edit(|s| s.awake = false);
        assert!(m.fails());
    }
}
