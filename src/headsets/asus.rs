// SPDX-FileCopyrightText: 2026 seerge and G-Helper contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! ASUS ROG headsets.

use super::{others::effects, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    DeltaII,
    Pelta,
    /// Cetra True Wireless SpeedNova.
    SpeedNova,
    /// USB-C adapter with a DAC.
    Clavis,
    DeltaS,
    CetraRgb,
}
use Variant::*;

/// In the order the device numbers them, starting at 1.
const MODES: [(&str, &str, u8, bool); 6] = [("static", "Static", 1, false), ("breathing", "Breathing", 1, false), ("strobe", "Strobe", 1, false), ("spectrum", "Color cycle", 0, false), ("rainbow", "Rainbow", 0, false), ("mqa", "MQA indicator", 0, false)];
const OFF: (&str, &str, u8, bool) = ("off", "Off", 0, false);
const IDLE: [u16; 6] = [2, 3, 5, 10, 15, 0];
const LEVELS: [&str; 4] = ["Off", "Low", "Medium", "High"];
/// Light controllers of the Delta S, one per side.
const SIDES: [u8; 2] = [0xcc, 0xce];

impl Variant {
    fn modes(self) -> Vec<(&'static str, &'static str, u8, bool)> {
        let of = |n: &[usize]| n.iter().map(|i| MODES[*i]).collect::<Vec<_>>();
        let mut m = match self {
            DeltaII | DeltaS => of(&[0, 1, 2, 3, 4]),
            Pelta | SpeedNova => of(&[0, 1, 2, 3]),
            Clavis => of(&[0, 1, 2, 3, 5]),
            CetraRgb => of(&[0, 1, 3]),
        };
        m.push(OFF);
        m
    }

    /// Of the equalizer, on both sides of flat, and what is worth 12 dB.
    fn scale(self) -> f64 {
        if self == Pelta { 12.0 } else { 50.0 }
    }

    fn tone(self) -> u16 {
        if self == Pelta { 100 } else { 20 }
    }
}

fn ask(io: &Io, cmd: &[u8]) -> Result<Vec<u8>> {
    let r = io.ask(&[&[0xcc], cmd].concat(), 64, 16, |r| r.len() > 2 && r[0] == 0xcc && (r[1..3] == cmd[..2] || r[1..3] == [0xff, 0xaa]))?;
    if r[1..3] == [0xff, 0xaa] || r[5..7] == [0xff, 0xaa] { rejected("unsupported command") } else { Ok(r) }
}

/// The value goes after two empty bytes.
fn set(io: &Io, group: u8, cmd: u8, data: &[u8]) -> Result<()> {
    ask(io, &[&[group, cmd, 0, 0], data].concat()).map(drop)
}

/// What the device says, if the setting offers it.
fn known(s: Setting, v: Result<Value>) -> Result<Setting> {
    let v = optional(v)?;
    Ok(if check(&s.kind, &v).is_ok() { with(s, v) } else { s })
}

fn effect(io: &Io, v: Variant) -> Result<Value> {
    if ask(io, &[0x12, 0x13])?[5] == 0 {
        return Ok(json!({"effect": "off", "colors": []}));
    }
    let r = ask(io, &[0x12, 3])?;
    let (mode, color) = match v {
        SpeedNova => (r[6], &r[7..10]),
        Clavis => (r[5], &r[10..13]),
        _ => (r[5], &r[7..10]),
    };
    let Some(m) = MODES.get((mode as usize).wrapping_sub(1)) else { return rejected("unknown effect") };
    let colors = if m.2 > 0 { vec![hex(&[color[0], color[1], color[2]])] } else { vec![] };
    Ok(json!({"effect": m.0, "colors": colors}))
}

pub fn read(io: &Io, v: Variant) -> Result<Vec<Setting>> {
    let mut s = Vec::new();
    if matches!(v, DeltaII | Pelta | SpeedNova) {
        let r = match ask(io, &[0x12, 7]) {
            // It says so while the headset is off.
            Err(Error::Rejected(_)) => return Err(Error::Offline),
            r => r?,
        };
        let charging = ask(io, &[0x12, 8]).or_else(|e| if matches!(e, Error::Rejected(_)) { Ok(vec![0; 64]) } else { Err(e) })?[5];
        if r[6] > 100 {
            return Err(Error::Offline);
        }
        if v == SpeedNova {
            let part = |label: &str, id, n: u8| info(id, label, if n > 100 { "Unknown".into() } else { format!("{n} %") });
            s.push(battery(Ok((Some(r[6].min(r[7]) as u32), charging & 3 != 0)))?);
            s.extend([part("Left battery", "battery_left", r[6]), part("Right battery", "battery_right", r[7]), part("Case battery", "battery_case", r[8])]);
            s.push(choice("anc", SOUND, "Noise cancellation", &["Off", "On", "Ambient sound"]));
            s.push(choice("anc_level", SOUND, "Noise cancellation level", &["Automatic", "Low", "Medium", "High"]));
            s.push(toggle("anc_adaptive", SOUND, "Adaptive noise cancellation"));
            s.push(toggle("dirac", SOUND, "Dirac sound correction"));
        } else {
            s.push(battery(Ok((Some(r[6] as u32), charging == 1)))?);
            s.push(known(idle_choice(&IDLE), Ok(json!(r[5])))?);
            let low = unread("low_battery", POWER, "Low battery warning at", Kind::Range { min: 0.0, max: 50.0, step: 10.0, unit: "%" }, "");
            s.push(known(low, Ok(json!(r[7])))?);
            let tone = ask(io, &[0x12, 0x24]).and_then(|on| Ok(json!(if on[5] == 1 { ask(io, &[0x12, 0x19])?[5] } else { 0 })));
            s.push(known(sidetone(v.tone()), tone)?);
            let noise = ask(io, &[0x41, 0x20]).map(|r| (r[5] == 1, r[6]));
            s.push(if v == Pelta { known(toggle("mic_noise", MIC, "Microphone noise reduction"), noise.map(|n| json!(n.0)))? } else {
                known(choice("mic_noise", MIC, "Microphone noise reduction", &LEVELS), noise.map(|n| json!(if n.0 { n.1 as u16 + 1 } else { 0 })))?
            });
        }
        let r = ask(io, &[0x12, 0x21]);
        s.push(known(toggle("eq_on", SOUND, "Use the equalizer"), r.clone().map(|r| json!(r[5] == 1)))?);
        // Rounded so that it goes back to the same step.
        let gain = |g: &u8| ((*g as f64 - v.scale()) * 120.0 / v.scale()).round() / 10.0;
        s.push(known(eq(octaves(), 12), r.map(|r| r[6..16].iter().map(gain).collect()))?);
        s.push(known(unread("voice", SOUND, "Voice prompts", Kind::Choice { options: vec![opt(1, "English"), opt(2, "Chinese"), opt(0, "Tones")] }, ""), ask(io, &[0x12, 0x28]).map(|r| json!(r[5])))?);
    }
    if matches!(v, Clavis | DeltaS) {
        s.push(choice("mic_noise", MIC, "Microphone noise reduction", &LEVELS));
    }
    let light = effects(&v.modes());
    // The other two never say it.
    s.push(if matches!(v, DeltaS | CetraRgb) { light } else { known(light, effect(io, v))? });
    if matches!(v, DeltaII | Pelta) {
        s.push(known(range("brightness", LIGHT, "Brightness", 100), ask(io, &[0x12, 3]).map(|r| json!(r[6])))?);
    }
    Ok(s)
}

/// Parameter of the microphone chip, behind the USB one.
fn chip(io: &Io, parameter: u8, value: u8) -> Result<()> {
    let head = [0x80, 0, 0xba, 0, 4, 0x2a, 0x0c, 0x20];
    for tail in [&[0x10, 4, value][..], &[0x0c, 4, parameter, 0, 0, 0x21], &[8, 4, 1]] {
        ask(io, &[&head, tail].concat())?;
    }
    ask(io, &[0x80, 1, 0xba, 0, 4, 0x2a, 0x0c, 0x20, 8, 4]).map(drop)
}

/// One frame for the light controllers of the Delta S. They take red, blue and green.
fn frame(io: &Io, mode: u8, color: Option<[u8; 3]>) -> Result<()> {
    let reg = |side: u8, at: u8, data: &[u8]| ask(io, &[&[0x80, 0, side, 0, 1, at, data.len() as u8], data].concat()).map(drop);
    // Its own program must not use the bus meanwhile.
    let bus = |free: u8| set(io, 0x60, 0x10, &[free]);
    bus(0)?;
    if let Some([r, g, b]) = color {
        let leds = [&[0x18][..], &[r, b, g].repeat(8)].concat();
        for side in SIDES {
            reg(side, 0, &[0x81, 0x60])?;
            reg(side, 3, &leds)?;
        }
        bus(1)?;
        bus(0)?;
    }
    let mut config = [0; 17];
    (config[0], config[2], config[16]) = (0x10, mode, 1);
    for side in SIDES {
        reg(side, 0, &[0x80, 0x20])?;
        reg(side, 3, &config)?;
    }
    for commit in [0x55, 0xaa] {
        for side in SIDES {
            reg(side, 0, &[0x80, 0xa0])?;
            reg(side, 1, &[commit])?;
        }
        io.main.pause(20);
    }
    bus(1)
}

fn light(io: &Io, v: Variant, name: &str, color: [u8; 3], bright: u8) -> Result<()> {
    let off = name == "off";
    let Some(at) = MODES.iter().position(|m| m.0 == if off { "static" } else { name }) else { return invalid("unknown effect") };
    let (mode, [r, g, b]) = (at as u8 + 1, if off { [0; 3] } else { color });
    // Those two are moving effects for it.
    let moving = matches!(mode, 2 | 4) as u8;
    match v {
        DeltaII | Pelta | SpeedNova if off => set(io, 0x51, 0x10, &[0]),
        DeltaII | Pelta | SpeedNova => {
            if ask(io, &[0x12, 0x13])?[5] == 0 {
                set(io, 0x51, 0x10, &[1])?;
            }
            if v == SpeedNova {
                set(io, 0x51, 0x28, &[1, mode, r, g, b])?;
                return ask(io, &[0x50, 0x55]).map(drop);
            }
            set(io, 0x51, 0x28, &[mode, bright, r, g, b])
        }
        Clavis => {
            for c in [[0; 3], [r, g, b]] {
                set(io, 0x51, 0x28, &[mode, moving, 4, 0, 0, c[0], c[1], c[2]])?;
                ask(io, &[0x50, 0x55])?;
            }
            Ok(())
        }
        // It does not answer.
        CetraRgb => {
            io.send(&[0xcc, 0x51, 0x28, 0, 0, mode, moving, 0, 0xff, 0, r, g, b], 32)?;
            io.send(&[0xcc, 0x50, 0x55], 32)
        }
        DeltaS => {
            let color = (MODES[at].2 > 0).then_some([r, g, b]);
            frame(io, mode, color.map(|_| [0; 3]))?;
            frame(io, mode, color)
        }
    }
}

pub fn write(io: &Io, v: Variant, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match (v, id) {
        (_, "effect") => {
            let bright = if matches!(v, DeltaII | Pelta) { ask(io, &[0x12, 3])?[6].min(100) } else { 0 };
            light(io, v, i.effect, i.color, bright)
        }
        (_, "brightness") => {
            let now = effect(io, v)?;
            let r = ask(io, &[0x12, 3])?;
            let Some(name) = now["effect"].as_str().filter(|e| *e != "off") else { return invalid("choose a light effect first") };
            light(io, v, name, [r[7], r[8], r[9]], n)
        }
        (Clavis | DeltaS, "mic_noise") => {
            chip(io, 0, (n > 0) as u8)?;
            if n > 0 { chip(io, 0x14, n) } else { Ok(()) }
        }
        (_, "mic_noise") => {
            set(io, 0x41, 2, &[(n > 0) as u8])?;
            if n > 0 && v != Pelta { set(io, 0x41, 0x10, &[n - 1]) } else { Ok(()) }
        }
        (_, "sidetone") => {
            set(io, 0x41, 0x11, &[(n > 0) as u8])?;
            if n > 0 { set(io, 0x61, 0x11, &[n]) } else { Ok(()) }
        }
        (_, "idle" | "low_battery") => {
            let r = ask(io, &[0x12, 7])?;
            set(io, 0x51, 0x37, &if id == "idle" { [n, r[7], r[8]] } else { [r[5], n, r[8]] })
        }
        (_, "eq_on") => set(io, 0x41, 3, &[n]),
        (_, "eq") => {
            let gains: Vec<u8> = i.bands.iter().map(|g| (v.scale() * (1.0 + g / 12.0)).round() as u8).collect();
            // It only takes them while in use.
            set(io, 0x41, 3, &[1])?;
            io.main.pause(100);
            set(io, 0x41, 4, &gains)?;
            gains.iter().enumerate().try_for_each(|(at, g)| set(io, 0x41, 6, &[at as u8, *g]))
        }
        (_, "voice") => set(io, 0x41, 0x0a, &[n]),
        (_, "anc") => set(io, 0x41, 8, &[n]),
        (_, "anc_level") => set(io, 0x41, 0x0c, &[n]),
        (_, "anc_adaptive") => set(io, 0x41, 0x0d, &[n]),
        (_, "dirac") => set(io, 0x41, 5, &[n]),
        _ => invalid("unknown setting"),
    }
}

#[cfg(test)]
mod tests {
    use super::{fake::*, *};
    use std::rc::Rc;

    type Pages = Vec<([u8; 2], Vec<u8>)>;

    /// What it remembers, by command, what was sent and the answer on its way.
    type State = (Pages, Vec<Vec<u8>>, Vec<u8>);
    #[derive(Clone, Default)]
    struct Headset(Rc<RefCell<State>>);

    impl Headset {
        fn new(pages: &[([u8; 2], &[u8])]) -> Self {
            let h = Headset::default();
            h.0.borrow_mut().0 = pages.iter().map(|p| (p.0, p.1.to_vec())).collect();
            h
        }
        fn io(&self) -> Io {
            Io::new(Box::new(self.clone()), None)
        }
        fn sent(&self) -> Vec<Vec<u8>> {
            std::mem::take(&mut self.0.borrow_mut().1)
        }
    }

    impl Port for Headset {
        fn write(&self, b: &[u8]) -> Result<()> {
            let mut s = self.0.borrow_mut();
            let mut r = vec![0; 64];
            r[..3].copy_from_slice(&b[..3]);
            if let Some((_, d)) = s.0.iter().find(|p| p.0 == b[1..3]) {
                r[5..5 + d.len()].copy_from_slice(d);
            }
            let page = |s: &mut Pages, k: [u8; 2], at: usize, v: &[u8]| {
                if let Some(p) = s.iter_mut().find(|p| p.0 == k) {
                    p.1[at..at + v.len()].copy_from_slice(v);
                }
            };
            match (b[1], b[2]) {
                (0x41, 3) => page(&mut s.0, [0x12, 0x21], 0, &b[5..6]),
                (0x41, 6) => page(&mut s.0, [0x12, 0x21], 1 + b[5] as usize, &b[6..7]),
                (0x41, 0x11) => page(&mut s.0, [0x12, 0x24], 0, &b[5..6]),
                (0x61, 0x11) => page(&mut s.0, [0x12, 0x19], 0, &b[5..6]),
                (0x41, 2) => page(&mut s.0, [0x41, 0x20], 0, &b[5..6]),
                (0x41, 0x10) => page(&mut s.0, [0x41, 0x20], 1, &b[5..6]),
                (0x41, 0x0a) => page(&mut s.0, [0x12, 0x28], 0, &b[5..6]),
                (0x51, 0x10) => page(&mut s.0, [0x12, 0x13], 0, &b[5..6]),
                (0x51, 0x28) => page(&mut s.0, [0x12, 3], 0, &b[5..10]),
                (0x51, 0x37) => {
                    page(&mut s.0, [0x12, 7], 0, &b[5..6]);
                    page(&mut s.0, [0x12, 7], 2, &b[6..8]);
                }
                _ => {}
            }
            s.1.push(b.to_vec());
            s.2 = r;
            Ok(())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms > 5 { std::mem::take(&mut self.0.borrow_mut().2) } else { vec![] };
            buf[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn input(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    const PAGES: [([u8; 2], &[u8]); 9] = [
        ([0x12, 7], &[5, 77, 20, 1]), ([0x12, 8], &[1]), ([0x12, 0x13], &[1]), ([0x12, 3], &[2, 60, 1, 2, 3]), ([0x12, 0x21], &[1, 50, 58, 66, 74, 82, 90, 40, 32, 8, 100]),
        ([0x12, 0x24], &[1]), ([0x12, 0x19], &[10]), ([0x41, 0x20], &[1, 1]), ([0x12, 0x28], &[2]),
    ];

    #[test]
    fn all_that_is_offered() {
        // The lights of the others go in another way, which this one does not keep.
        for m in MODELS {
            let Proto::Asus(v) = m.proto else { continue };
            // The Speed Nova says how each of its two sides is charged.
            let pages = if v == SpeedNova { [&[([0x12, 7], &[0, 80, 70, 60][..])], &PAGES[1..]].concat() } else { PAGES.to_vec() };
            crate::fuzz::contract(&mut super::super::Headset::new(m, Headset::new(&pages).io()), if matches!(v, DeltaII | Pelta) { &[] } else { &["effect", "mic_noise"] });
        }
    }

    #[test]
    fn delta_ii() {
        let h = Headset::new(&PAGES);
        let io = h.io();
        let s = read(&io, DeltaII).unwrap();
        for (id, v) in [("battery", json!("77 %, charging")), ("idle", json!(5)), ("low_battery", json!(20)), ("sidetone", json!(10)), ("mic_noise", json!(2)), ("eq_on", json!(true)), ("voice", json!(2)), ("brightness", json!(60)), ("effect", json!({"effect": "breathing", "colors": ["#010203"]}))] {
            assert_eq!(text(&s, id), v, "{id}");
        }
        writable(&s, |id, i| write(&io, DeltaII, id, i));
        let h = Headset::new(&PAGES);
        let io = h.io();
        // Written back as read, nothing moves.
        for a in s.iter().filter(|a| !matches!(a.kind, Kind::Info)) {
            write(&io, DeltaII, a.id, &check(&a.kind, &a.value).unwrap()).unwrap();
        }
        assert_eq!(h.0.borrow().0.iter().map(|p| (p.0, &p.1[..])).collect::<Vec<_>>(), PAGES);
        h.sent();
        write(&io, DeltaII, "idle", &n(0)).unwrap();
        assert_eq!(h.sent()[1][..8], [0xcc, 0x51, 0x37, 0, 0, 0, 20, 1]);
        write(&io, DeltaII, "effect", &Input { effect: "off", ..Default::default() }).unwrap();
        assert_eq!(text(&read(&io, DeltaII).unwrap(), "effect")["effect"], "off");
        assert!(matches!(write(&io, DeltaII, "brightness", &n(5)), Err(Error::Invalid(_))));
        write(&io, DeltaII, "effect", &Input { effect: "static", color: [9, 8, 7], ..Default::default() }).unwrap();
        assert_eq!(h.0.borrow().0[3].1, [1, 60, 9, 8, 7]);
        assert_eq!(h.0.borrow().0[2].1, [1], "turned on again");
        write(&io, DeltaII, "sidetone", &n(0)).unwrap();
        assert_eq!(text(&read(&io, DeltaII).unwrap(), "sidetone"), 0);
    }

    #[test]
    fn others() {
        let h = Headset::new(&[([0x12, 7], &[0, 80, 70, 60]), ([0x12, 8], &[2]), ([0x12, 0x13], &[1]), ([0x12, 3], &[1, 3, 1, 2, 3]), ([0x12, 0x21], &[0, 12, 12, 24, 0, 12, 12, 12, 12, 12, 12])]);
        let io = h.io();
        let s = read(&io, SpeedNova).unwrap();
        assert_eq!([text(&s, "battery"), text(&s, "battery_case"), text(&s, "effect")["effect"].clone()], ["70 %, charging", "60 %", "strobe"]);
        writable(&s, |id, i| write(&io, SpeedNova, id, i));
        let s = read(&Headset::new(&[([0x12, 0x21], &[0, 12, 12, 24, 0, 12, 12, 12, 12, 12, 12])]).io(), Pelta).unwrap();
        assert_eq!(text(&s, "eq"), json!([0.0, 0.0, 12.0, -12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
        for v in [Pelta, Clavis, DeltaS, CetraRgb] {
            let h = Headset::new(&[([0x12, 0x13], &[1]), ([0x12, 3], &[1, 9, 1, 2, 3])]);
            writable(&read(&h.io(), v).unwrap(), |id, i| write(&h.io(), v, id, i));
            assert!(h.sent().iter().all(|b| b.len() == if v == CetraRgb { 32 } else { 64 }));
        }
        let h = Headset::new(&[]);
        write(&h.io(), Clavis, "mic_noise", &n(3)).unwrap();
        assert_eq!(h.sent()[4][..13], [0xcc, 0x80, 0, 0xba, 0, 4, 0x2a, 0x0c, 0x20, 0x10, 4, 3, 0]);
        write(&h.io(), DeltaS, "effect", &Input { effect: "static", color: [1, 2, 3], ..Default::default() }).unwrap();
        assert!(h.sent().iter().any(|b| b[..14] == [0xcc, 0x80, 0, 0xce, 0, 1, 3, 25, 0x18, 1, 3, 2, 1, 3]));
        // Off, and out of range.
        let f = Fake::new([&[0xcc, 0xff, 0xaa, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]]);
        assert_eq!(read(&f.io(), Pelta).unwrap_err(), Error::Offline);
    }
}
