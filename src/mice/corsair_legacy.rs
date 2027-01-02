// SPDX-FileCopyrightText: 2016-2026 Adam Honse and the OpenRGB contributors
// SPDX-FileCopyrightText: 2023-2026 Nikola Jurkovic
// SPDX-FileCopyrightText: 2026 lamasniper7654
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Corsair mice before "Bragi". Only the mouse's own profile is changed, and it stays in hardware mode, so it keeps its buttons. The lights cannot be read back.

use super::{compx::battery, *};

#[derive(Clone, Copy)]
pub struct Variant {
    pub max: u16,
    /// Number and name of each light.
    pub zones: &'static [(u8, &'static str)],
    pub sniper: bool,
    pub lift: bool,
    /// Dark Core: with a battery, and another order for the lights.
    pub dark: bool,
    /// Not through a receiver: no source changes it there.
    pub rate: bool,
}

const SET: u8 = 7;
const GET: u8 = 0x0e;
const IDENT: u8 = 1;
const LIGHTS: u8 = 5;
const RATE: u8 = 0x0a;
const MOUSE: u8 = 0x13;
const COLORS_OF: u8 = 0x22;
const BATTERY: u8 = 0x50;
const DARK_COLORS: u8 = 0xaa;
/// Properties of `MOUSE`. The stages come after the sniper button's.
const ACTIVE: u8 = 2;
const LIFT: u8 = 3;
const ANGLE: u8 = 4;
const ON: u8 = 5;
const SNIPER: u8 = 0xd0;
/// The profile kept in the mouse; 0 is the one of the maker's program.
const OWN: u8 = 1;
const STEP: u16 = 100;
const HZ: [u16; 4] = [125, 250, 500, 1000];
const FAST: u64 = 300;
pub(super) const LIGHT_IDS: [&str; 5] = ["light_1", "light_2", "light_3", "light_4", "light_5"];

/// Some firmwares answer in a `feature` report and refuse it in others, which answer in the mouse's other interface.
fn ask(d: &Dev, what: [u8; 3], ms: u64) -> Result<Vec<u8>> {
    let q = [0, GET, what[0], what[1], what[2]];
    let mut b = [0; 65];
    if d.set(&q, 65).is_ok() && d.port().get_feature(&mut b).is_ok_and(|n| n > 21) && b[..5] == q {
        return Ok(b[1..].to_vec());
    }
    d.io.drain(0)?;
    d.io.send(&q, 65)?;
    let r = d.io.receive(ms, |r| r.starts_with(&q[1..]))?;
    if r.len() > 20 { Ok(r) } else { rejected("incomplete response") }
}

/// `None` if the mouse does not have that property.
fn get(d: &Dev, prop: u8) -> Result<Option<Vec<u8>>> {
    match ask(d, [MOUSE, prop, OWN], FAST) {
        Ok(r) => Ok(Some(r[4..].to_vec())),
        Err(Error::Offline) => Ok(None),
        Err(e) => Err(e),
    }
}

fn send(d: &Dev, data: &[u8]) -> Result<()> {
    d.io.send(&[&[0, SET], data].concat(), 65)
}

fn put(d: &Dev, prop: u8, data: &[u8]) -> Result<()> {
    send(d, &[&[MOUSE, prop, OWN], data].concat())?;
    match get(d, prop)? {
        Some(now) if now.starts_with(data) => Ok(()),
        _ => rejected("the mouse did not store the change"),
    }
}

/// A zero, both axes and the color of the light.
fn dpi(d: &Dev, prop: u8) -> Result<Option<Vec<u8>>> {
    Ok(get(d, prop)?.filter(|s| s[0] == 0 && word(s, 1) != 0).map(|s| s[..8].to_vec()))
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let who = ask(d, [IDENT, 0, 0], 1000)?;
    if who[12..14] != [0x1c, 0x1b] || who[20] != 0xc1 {
        return rejected("unknown response");
    }
    let mut s = vec![];
    if v.rate {
        s.push(known(rate(&HZ), 1000u16.checked_div(who[16] as u16).unwrap_or(0)));
    }
    if let Some(now) = get(d, ACTIVE)? {
        s.push(known(nth("dpi_stage", STAGES, "Active stage", 5), now[0]));
    }
    let on = get(d, ON)?.map_or(0, |b| b[0]);
    for i in (0..5).filter(|i| on >> (i + 1) & 1 == 1) {
        if let Some(now) = dpi(d, SNIPER + 1 + i)? {
            s.push(known(stage(i as usize, STEP, v.max, STEP), word(&now, 1)));
            s.push(stage_color(i as usize, [now[5], now[6], now[7]]));
        }
    }
    if v.sniper && let Some(now) = dpi(d, SNIPER)? {
        s.push(known(span("dpi_sniper", STAGES, "Sniper button", STEP, v.max, STEP, ""), word(&now, 1)));
    }
    if v.lift && let Some(now) = get(d, LIFT)? {
        s.push(known(unread("lod", PERFORMANCE, "Lift-off distance", Kind::Choice { options: [(2, "Low"), (3, "Medium"), (4, "High")].map(|o| opt(o.0, o.1)).into() }, ""), now[0]));
    }
    if let Some(now) = get(d, ANGLE)? {
        s.push(known(unread("angle_snap", PERFORMANCE, "Angle snapping", Kind::Toggle, ""), match now[0] { 0 => json!(false), 1 => json!(true), _ => Value::Null }));
    }
    if v.dark {
        let b = ask(d, [BATTERY, 0, 0], FAST)?;
        s.push(battery(if b[4] > 4 { 255 } else { b[4] * 25 }, false));
    }
    s.extend(v.zones.iter().zip(LIGHT_IDS).map(|(z, id)| effect(id, z.1, &[OFF, STATIC])));
    if !v.zones.is_empty() {
        s.push(unread("light_control", LIGHT, "Lights managed by AllPeripheral", Kind::Toggle, "When off, the device runs its own lights. When on, it may not turn them off when idle."));
    }
    Ok(s)
}

/// Turning it on switches every light off.
fn control(d: &Dev, on: bool) -> Result<()> {
    if on { send(d, &[LIGHTS, 2, 0, 1]) } else { send(d, &[LIGHTS, 1]) }
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let at = |ids: &[&str]| place(ids, id).map(|n| SNIPER + 1 + n as u8);
    if let Some(prop) = at(&DPI).or((id == "dpi_sniper").then_some(SNIPER)) {
        let Some(mut now) = dpi(d, prop)? else { return Err(Error::Offline) };
        let (x, y) = (word(&now, 1), word(&now, 3));
        now[1..3].copy_from_slice(&i.n.to_le_bytes());
        now[3..5].copy_from_slice(&vertical(x, y, i.n).to_le_bytes());
        return put(d, prop, &now);
    }
    if let Some(prop) = at(&COLORS) {
        let Some(mut now) = dpi(d, prop)? else { return Err(Error::Offline) };
        now[5..].copy_from_slice(&i.color);
        return put(d, prop, &now);
    }
    match id {
        "rate" => send(d, &[RATE, 0, 0, (1000 / i.n.max(1)) as u8]),
        "dpi_stage" => put(d, ACTIVE, &[i.n as u8]),
        "lod" => put(d, LIFT, &[i.n as u8]),
        "angle_snap" => put(d, ANGLE, &[i.n as u8]),
        "light_control" => {
            d.lit.borrow_mut().effects.clear();
            control(d, i.n == 1)
        }
        _ => {
            let zones: Vec<Zone> = LIGHT_IDS.into_iter().zip(v.zones.iter().map(|z| z.1)).collect();
            if d.lit.borrow().effects.is_empty() && place(&LIGHT_IDS, id).is_some() {
                control(d, true)?;
            }
            d.light(&zones, id, i, |at, i, _| {
                let [r, g, b] = if i.effect == "off" { [0; 3] } else { i.color };
                if v.dark {
                    return send(d, &[DARK_COLORS, 0, 0, v.zones[at].0, 7, 0, 0, 100, r, g, b, r, g, b, [3, 5, 4][at]]);
                }
                send(d, &[COLORS_OF, 1, 1, v.zones[at].0, r, g, b])
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::Sim;
    use std::collections::BTreeMap;

    #[derive(Clone, Default)]
    struct State {
        props: BTreeMap<u8, Vec<u8>>,
        ms: u8,
        /// It answers in the `feature` report.
        old: bool,
        /// It ignores the changes.
        deaf: bool,
    }

    const FULL: Variant = Variant { max: 12000, zones: &[(1, "Front"), (4, "Wheel")], sniper: true, lift: true, dark: false, rate: true };

    fn state() -> State {
        let stage = |x: u16, rgb: [u8; 3]| [&[0][..], &x.to_le_bytes(), &x.to_le_bytes(), &rgb].concat();
        let props = [(ACTIVE, vec![3]), (LIFT, vec![3]), (ANGLE, vec![0]), (ON, vec![0x0f]), (0xd0, stage(400, [0, 128, 128])), (0xd1, stage(800, [255, 0, 0])), (0xd2, stage(1500, [1, 2, 3])), (0xd3, stage(3000, [4, 5, 6])), (0xd4, stage(6000, [0; 3]))];
        State { props: props.into(), ms: 1, ..Default::default() }
    }

    fn answer(m: &mut State, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 65 && b[0] == 0);
        let r = |m: &State, data: &[u8]| vec![padded(&[if m.old { &[0][..] } else { &[] }, &b[1..5], data].concat(), 64 + m.old as usize)];
        match b[1..5] {
            [GET, IDENT, 0, 0] => r(m, &[0, 0, 0, 0, 4, 3, 2, 0, 0x1c, 0x1b, 0x1e, 0x1b, m.ms, 0, 0, 0, 0xc1]),
            [GET, MOUSE, p, OWN] => m.props.get(&p).map(|v| r(m, v)).unwrap_or_default(),
            [SET, MOUSE, p, OWN] if !m.deaf => {
                let len = m.props[&p].len();
                m.props.insert(p, b[5..5 + len].to_vec());
                vec![]
            }
            [GET, BATTERY, 0, 0] => r(m, &[3, 1]),
            [SET, RATE, 0, 0] => {
                m.ms = b[5];
                vec![]
            }
            [SET, ..] => vec![],
            _ => panic!("{:02x?}", &b[..8]),
        }
    }

    const BLIND: &[&str] = &["dpi_color_1", "dpi_color_2", "dpi_color_3", "light_1", "light_2", "light_control"];

    #[test]
    fn everything_reads_back() {
        for old in [false, true] {
            let mut m = Sim::new(State { old, ..state() }, answer).mouse(Proto::CorsairLegacy(FULL));
            assert_eq!([m.val("rate"), m.val("dpi_stage"), m.val("dpi_1"), m.val("dpi_sniper"), m.val("lod"), m.val("angle_snap")], [json!(1000), json!(3), json!(800), json!(400), json!(3), json!(false)]);
            assert!(m.has("dpi_3") && !m.has("dpi_4"), "stage 4 is off");
            m.set("dpi_color_3", json!({"effect": "static", "colors": ["#0a0b0c"]})).unwrap();
            assert_eq!(m.val("dpi_color_3")["colors"], json!(["#0a0b0c"]));
            assert_eq!(m.val("dpi_3"), json!(3000));
            m.round(BLIND);
            crate::fuzz::contract(m.driver(), &[]);
        }
    }

    #[test]
    fn stage_keeps_the_rest() {
        let mut m = Sim::new(state(), answer).mouse(Proto::CorsairLegacy(FULL));
        assert!(m.set("dpi_2", json!(1600)).unwrap().contains(&padded(&[0, 7, 0x13, 0xd2, 1, 0, 0x40, 6, 0x40, 6, 1, 2, 3], 65)));
        m.sim.edit(|s| s.props.get_mut(&0xd2).unwrap()[3] = 0x41);
        assert!(m.set("dpi_2", json!(800)).unwrap().contains(&padded(&[0, 7, 0x13, 0xd2, 1, 0, 0x20, 3, 0x41, 6, 1, 2, 3], 65)));
        m.sim.edit(|s| s.deaf = true);
        assert!(matches!(m.set("dpi_2", json!(900)), Err(Error::Rejected(_))));
    }

    #[test]
    fn lights() {
        let mut m = Sim::new(state(), answer).mouse(Proto::CorsairLegacy(FULL));
        let msg = |b: &[u8]| padded(b, 65);
        let take = msg(&[0, 7, 5, 2, 0, 1]);
        let red = json!({"effect": "static", "colors": ["#ff0000"]});
        assert_eq!(m.set("light_2", red.clone()), Ok(vec![take.clone(), msg(&[0, 7, 0x22, 1, 1, 4, 255])]));
        // Only the first time: it switches the others off.
        assert_eq!(m.set("light_1", red.clone()), Ok(vec![msg(&[0, 7, 0x22, 1, 1, 1, 255])]));
        assert_eq!(m.set("light_1", json!({"effect": "off"})), Ok(vec![msg(&[0, 7, 0x22, 1, 1, 1])]));
        assert_eq!(m.set("light_control", json!(false)), Ok(vec![msg(&[0, 7, 5, 1])]));
        assert_eq!(m.set("light_1", red).unwrap()[0], take);
    }

    #[test]
    fn dark_core() {
        let v = Variant { zones: &[(1, "Logo"), (4, "Wheel"), (2, "Side")], dark: true, ..FULL };
        let mut m = Sim::new(state(), answer).mouse(Proto::CorsairLegacy(v));
        let _ = m.all();
        let color = json!({"effect": "static", "colors": ["#010203"]});
        assert_eq!(m.set("light_2", color.clone()).unwrap()[1], padded(&[0, 7, 0xaa, 0, 0, 4, 7, 0, 0, 100, 1, 2, 3, 1, 2, 3, 5], 65));
        assert_eq!(m.set("light_1", color), Ok(vec![padded(&[0, 7, 0xaa, 0, 0, 1, 7, 0, 0, 100, 1, 2, 3, 1, 2, 3, 3], 65)]));
        assert_eq!(m.set("light_3", json!({"effect": "off"})), Ok(vec![padded(&[0, 7, 0xaa, 0, 0, 2, 7, 0, 0, 100, 0, 0, 0, 0, 0, 0, 4], 65)]));
        assert_eq!(m.val("battery"), json!("75 %"));
        crate::fuzz::contract(m.driver(), &["rate"]);
        let mut m = Sim::new(state(), answer).mouse(Proto::CorsairLegacy(Variant { rate: false, ..v }));
        assert!(m.has("dpi_1") && !m.has("rate") && m.set("rate", json!(500)).is_err());
    }

    #[test]
    fn unknown_devices() {
        let mut m = Sim::new(State::default(), |_, b| vec![padded(&b[1..5], 64)]).mouse(Proto::CorsairLegacy(FULL));
        assert!(m.fails());
        // Without the optional properties, the rate is left.
        let mut m = Sim::new(State { props: BTreeMap::new(), ..state() }, answer).mouse(Proto::CorsairLegacy(Variant { zones: &[], ..FULL }));
        assert_eq!(m.all().iter().map(|s| s.id).collect::<Vec<_>>(), ["rate"]);
    }
}
