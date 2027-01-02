// SPDX-FileCopyrightText: 2015 Terri Cain and OpenRazer contributors
// SPDX-FileCopyrightText: 2020-2023 Adam Honse
// SPDX-FileCopyrightText: 2020-2023 Chris M
// SPDX-FileCopyrightText: 2020 Edoardo Ridolfi
// SPDX-FileCopyrightText: 2021 Edbgon
// SPDX-FileCopyrightText: 2021-2023 Mola19
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Mats, docks, stands and speakers with lights. Razer per OpenRazer (GPL-2.0-or-later), and its sound bars per OpenRGB, like the
//! other brands (GPL-2.0-or-later).

use super::*;
use crate::razer;

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    Razer(Chroma),
    /// Same as a mouse with only lights.
    Same(lights::Variant),
    Prism,
    Mp750,
    Amm700,
    Balteus,
    Throne,
    SenseAimo,
    HoltekA1fa,
    /// How many lights, and what it is called in the first message.
    Corsair(u8, u8),
}
use Variant::*;

/// How a Razer one takes the shared commands.
#[derive(Clone, Copy, PartialEq)]
pub struct Chroma {
    pub tid: u8,
    /// Uses the 0F commands; otherwise the 03 ones.
    pub extended: bool,
    /// Writes to its memory.
    pub store: bool,
    pub led: u8,
    pub report: u8,
    pub wave: Wave,
    /// Transaction of the reactive effect. With 0xff it goes with the 03 commands.
    pub reactive: Option<u8>,
    pub stars: bool,
    /// It only shows its own effects in normal mode, and takes a color on the second time.
    pub stubborn: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Wave {
    No,
    Yes,
    /// The directions are swapped.
    Flipped,
}

/// Transaction, class, command and data.
type Command = (u8, u8, u8, Vec<u8>);

/// What the list calls it.
#[cfg(test)]
pub fn kind(name: &str) -> &'static str {
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match name {
        _ if has(&["Nommo", "Leviathan"]) => "Speaker",
        _ if has(&["Dock", "Station", "Stand", "Bungee", "Mug", "Throne", "ST100"]) => "Dock or stand",
        _ => "Mouse mat",
    }
}

const PAIR: EffectOpt = fx("breathing2", "Breathing, two colors", 2, false, false);
const RANDOM_PLAIN: EffectOpt = fx("breathing_rgb", "Color breathing", 0, false, false);
const DRIFT: EffectOpt = fx("wave", "Tide", 0, false, true);

const FLASH: EffectOpt = fx("flash", "Flash", 1, true, false);
const BREATHING_RGB: EffectOpt = fx("breathing_rgb", "Color breathing", 0, true, false);
const TIDE: EffectOpt = fx("wave", "Tide", 0, true, true);
const RAINBOW: EffectOpt = fx("rainbow", "Rainbow", 0, true, false);
const HALVES: &[Zone] = &[("light_left", "Left"), ("light_right", "Right")];

/// Each effect with its number, and whether it has brightness.
fn modes(v: Variant) -> (Vec<(EffectOpt, u8)>, bool) {
    match v {
        Razer(_) | Same(_) => (vec![], false),
        Prism => (vec![(OFF, 0), (STATIC, 0), (fx("two_colors", "Two colors", 2, false, false), 0)], false),
        Mp750 => (vec![(OFF, 0), (STATIC, 1), (FLASH, 2), (BREATHING, 3), (SPECTRUM, 4), (BREATHING_RGB, 5)], false),
        Amm700 => (vec![(OFF, 0), (STATIC, 0), (SPECTRUM, 0x80), (BREATHING, 1), (BREATHING_RGB, 0x81), (FLASH, 2), (fx("wave_color", "Tide, one color", 1, true, true), 3), (TIDE, 0x83)], true),
        Balteus => {
            let two = |value, label| fx(value, label, 2, true, false);
            (vec![(OFF, 0), (STATIC, 0), (BREATHING, 1), (two("breathing2", "Breathing, two colors"), 1), (BREATHING_RGB, 1), (SPECTRUM, 2), (TIDE, 4), (fx("comet", "Comet", 1, true, true), 5), (two("cross", "Cross"), 7), (two("starlight", "Starlight"), 8)], true)
        }
        Throne => (vec![(OFF, 1), (STATIC, 1), (BREATHING, 2), (fx("flash", "Flash", 1, false, false), 3), (SPECTRUM, 4), (RAINBOW, 5)], true),
        SenseAimo => (vec![(STATIC, 1), (BREATHING, 3), (fx("heartbeat", "Heartbeat", 1, true, false), 4), (RAINBOW, 0x0a)], true),
        HoltekA1fa => (vec![(OFF, 0), (STATIC, 0), (BREATHING, 1), (fx("neon", "Neon", 0, true, false), 2), (RAINBOW, 3)], false),
        Corsair(..) => (vec![(OFF, 0), (STATIC, 0)], false),
    }
}

fn effects(v: Variant) -> Vec<EffectOpt> {
    match v {
        Razer(c) => {
            let mut out = vec![OFF, STATIC, SPECTRUM_PLAIN, BREATHING_PLAIN, PAIR, RANDOM_PLAIN];
            out.extend((c.wave != Wave::No).then_some(DRIFT));
            out.extend(c.reactive.map(|_| fx("reactive", "Reactive", 1, true, false)));
            out.extend(c.stars.then(|| fx("starlight", "Starlight", 1, true, false)));
            out
        }
        _ => modes(v).0.into_iter().map(|m| m.0).collect(),
    }
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    match v {
        Razer(c) => {
            // The 0F ones do not say theirs, according to OpenRazer.
            let level = if c.extended { Value::Null } else { json!((ask(d, c, (0xff, 3, 0x83, vec![1, 5, 0]))?[2] as f64 / 2.55).round()) };
            Ok(vec![effect("light", "Effect", &effects(v)), with(brightness(100), level)])
        }
        Same(v) => Ok(lights::read(v)),
        SenseAimo => {
            let b = d.get(2, 19, 19)?;
            let mut s: Vec<Setting> = HALVES.iter().zip([2, 10]).map(|(z, at)| with(effect(z.0, z.1, &effects(v)), shown(&b[at..]))).collect();
            s.push(with(brightness(100), (b[4] as f64 / 2.55).round()));
            Ok(s)
        }
        _ => Ok(light_settings(WHOLE, &effects(v), modes(v).1)),
    }
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    match v {
        Razer(c) => {
            let commands = if id == "brightness" { vec![level(c, scale(i.n as u8, 0xff))] } else { chroma(c, i)? };
            commands.into_iter().try_for_each(|command| ask(d, c, command).map(drop))
        }
        Same(v) => lights::write(d, v, id, i),
        SenseAimo => sense(d, id, i),
        _ => d.light(WHOLE, id, i, |_, i, bright| paint(d, v, i, bright)),
    }
}

fn number(v: Variant, i: &Input) -> Result<u8> {
    modes(v).0.iter().find(|m| m.0.value == i.effect).map_or_else(|| invalid("unknown effect"), |m| Ok(m.1))
}

fn paint(d: &Dev, v: Variant, i: &Input, bright: u8) -> Result<()> {
    let mode = number(v, i)?;
    let off = i.effect == "off";
    let colors = if off { [[0; 3]; 2] } else { [i.color, i.color2] };
    let [r, g, b] = colors[0];
    let out = |m: &[u8]| d.io.send(m, 65);
    let way = i.direction.saturating_sub(1);
    match v {
        Razer(_) | Same(_) | SenseAimo => invalid("unknown setting"),
        Prism => {
            // The lower edge and the upper one.
            let [low, high] = if i.effect == "two_colors" { colors } else { [colors[0]; 2] };
            let mut m = vec![0; 525];
            (m[1], m[3]) = (0x0e, 2);
            for (at, c) in [(5, low), (0x11, high)] {
                m[at..at + 3].copy_from_slice(&c);
                m[at + 3..at + 6].copy_from_slice(&[0xff, 0x32, 0xc8]);
            }
            (m[0x0e], m[0x19], m[0x1a], m[0x1c]) = (1, 1, 1, 1);
            d.set(&m, 525)?;
            out(&[0, 0x0d])
        }
        Mp750 if off => out(&[0]),
        Mp750 => {
            let speed = pace(i, [0xe0, 0x80, 0x20]);
            out(&if i.effect == "static" || colors_of(v, i) > 0 { vec![0, mode, 4, r, g, b, speed] } else { vec![0, mode, 4, speed] })
        }
        Amm700 => {
            let mut m = vec![0x20, if off { 0 } else { scale(bright, 3) }, pace(i, [3, 2, 1]), way, 1, mode, r, g, b, 0xff];
            m.resize(32, 0);
            for at in [0x0c, 0x0f, 0x10, 0x13, 0x17, 0x19, 0x1a, 0x1b, 0x1d] {
                m[at] = 0xff;
            }
            (m[0x0d], m[0x1e], m[0x1f]) = (0x3f, 0x32, 0x32);
            d.set(&m, 32)
        }
        Balteus => {
            let pattern = match i.effect {
                "breathing" => 0,
                "breathing2" => 1,
                "breathing_rgb" => 2,
                "wave" => 2 + way,
                "comet" => way,
                "starlight" => 16,
                _ => 0xff,
            };
            let level = if off { 0 } else { scale(bright, 4) };
            let mut m = vec![0xee, 0x51, 0x28, 0, 0, mode, pace(i, [127, 64, 0]), level, pattern, 0];
            m.extend(colors.iter().take(colors_of(v, i) as usize).flatten());
            out(&m)?;
            out(&[0xee, 0x50, 3])
        }
        Throne => {
            out(&[0, 0x51, 0x28, 0, 0, mode, pace(i, [0, 128, 255]), if off { 0 } else { scale(bright, 4) }, 0, 0, r, g, b])?;
            out(&[0, 0x50, 0x55])
        }
        HoltekA1fa => d.set(&[0, 8, mode, 0x20, pace(i, [0, 3, 5]), 0, r, g, b], 9),
        Corsair(count, kind) => {
            out(&[0, 7, 4, 2])?;
            out(&[0, 7, 5, 2, 0, kind])?;
            out(&[&[0, 7, 0x22, count, 0], &colors[0].repeat(count as usize)[..]].concat())
        }
    }
}

fn colors_of(v: Variant, i: &Input) -> u8 {
    effects(v).iter().find(|e| e.value == i.effect).map_or(0, |e| e.colors)
}

const SENSE_SPEEDS: [u8; 3] = [0xff, 7, 0];

/// One half of the mat, as it says it is.
fn shown(b: &[u8]) -> Value {
    let Some(e) = modes(SenseAimo).0.into_iter().find(|m| m.1 == b[0]).map(|m| m.0) else { return Value::Null };
    let mut out = json!({"effect": e.value, "colors": []});
    if e.colors > 0 {
        out["colors"] = json!([crate::device::hex(&b[4..7])]);
    }
    if e.speed {
        out["speed"] = json!((0..3).min_by_key(|n| SENSE_SPEEDS[*n].abs_diff(b[1])).unwrap_or(1) + 1);
    }
    out
}

/// The halves share effect and speed: the source never sends different ones.
fn sense(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let mut b = d.get(2, 19, 19)?;
    if id == "brightness" {
        (b[4], b[12]) = (scale(i.n as u8, 0xff), scale(i.n as u8, 0xff));
        return d.set(&b, 19);
    }
    let Some(half) = HALVES.iter().position(|z| z.0 == id) else { return invalid("unknown setting") };
    let (mode, speed) = (number(SenseAimo, i)?, pace(i, SENSE_SPEEDS));
    for at in [2, 10] {
        (b[at], b[at + 1]) = (mode, speed);
    }
    if colors_of(SenseAimo, i) > 0 {
        let at = 2 + 8 * half;
        b[at + 4..at + 7].copy_from_slice(&i.color);
        b[at + 7] = 0xff;
    }
    d.set(&b, 19)
}

fn ask(d: &Dev, c: Chroma, (tid, class, id, args): Command) -> Result<Vec<u8>> {
    let failed = |e: Error| razer::Error::Hid(e.to_string());
    let send = |b: &[u8]| {
        let mut b = b.to_vec();
        b[0] = c.report;
        d.port().feature(&b).map_err(failed)
    };
    let get = |b: &mut [u8]| {
        d.port().pause(1);
        b[0] = c.report;
        d.port().get_feature(b).map_err(failed)
    };
    // The breathing of the 03 commands always declares its two colors.
    let size = if (class, id, args[0]) == (3, 0x0a, 3) { 8 } else { args.len() as u8 };
    Ok(razer::exchange(send, get, tid, class, id, size, &args)?)
}

fn level(c: Chroma, bright: u8) -> Command {
    if c.extended { (c.tid, 0x0f, 4, vec![c.store as u8, c.led, bright]) } else { (0xff, 3, 3, vec![1, 5, bright]) }
}

fn chroma(c: Chroma, i: &Input) -> Result<Vec<Command>> {
    let [r, g, b] = i.color;
    let [r2, g2, b2] = i.color2;
    let way = if c.wave == Wave::Flipped { 3 - i.direction.clamp(1, 2) } else { i.direction };
    let classic = !c.extended || i.effect == "reactive" && c.reactive == Some(0xff);
    let command = if classic {
        let tid = if i.effect == "reactive" { 0xff } else { c.tid };
        let args = match i.effect {
            "off" => vec![0],
            "static" => vec![6, r, g, b],
            "spectrum" => vec![4],
            "breathing" => vec![3, 1, r, g, b],
            "breathing2" => vec![3, 2, r, g, b, r2, g2, b2],
            "breathing_rgb" => vec![3, 3],
            "wave" => vec![1, way],
            "reactive" => vec![2, i.speed, r, g, b],
            _ => return invalid("unknown effect"),
        };
        (tid, 3, 0x0a, args)
    } else {
        let tail = match i.effect {
            "off" => vec![0, 0, 0, 0],
            "static" => vec![1, 0, 0, 1, r, g, b],
            "spectrum" => vec![3, 0, 0, 0],
            "breathing" => vec![2, 1, 0, 1, r, g, b],
            "breathing2" => vec![2, 2, 0, 2, r, g, b, r2, g2, b2],
            "breathing_rgb" => vec![2, 0, 0, 0],
            "wave" => vec![4, way, 0x28, 0],
            "reactive" => vec![5, 0, i.speed, 1, r, g, b],
            "starlight" => vec![7, 0, i.speed, 1, r, g, b],
            _ => return invalid("unknown effect"),
        };
        (c.tid, 0x0f, 2, [vec![c.store as u8, c.led], tail].concat())
    };
    if !c.stubborn {
        return Ok(vec![command]);
    }
    let normal = (0x3f, 0, 4, vec![0, 0]);
    Ok(if i.effect == "static" { vec![normal, command.clone(), (0x1f, 0x0f, 2, vec![0, 0, 8, 0, 0, 0]), command] } else { vec![normal, command] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, Test, ok};

    fn model(pid: u16) -> Variant {
        match MODELS.iter().find(|m| (m.vid, m.pid) == (0x1532, pid)).unwrap().proto {
            Proto::Mat(v) => v,
            _ => unreachable!(),
        }
    }

    /// Keeps the brightness and says that all went well.
    fn razer() -> Sim<u8> {
        Sim::new(0, |bright, m| {
            let mut r = m.to_vec();
            match m[7..9] {
                [3, 3] => *bright = m[11],
                [3, 0x83] => {
                    r[11] = *bright;
                    r[89] ^= *bright;
                }
                _ => {}
            }
            r[1] = 2;
            vec![r]
        })
    }

    #[test]
    fn razer_commands() {
        let check = |pid, v: Value, want: &[(u8, u8, &[u8])]| {
            let mut t = razer().mouse(Proto::Mat(model(pid)));
            let id = if v.is_number() { "brightness" } else { "light" };
            let sent: Vec<_> = t.set(id, v.clone()).unwrap().into_iter().map(|m| (m[2], m[6], m[7..9 + m[6] as usize].to_vec())).collect();
            // Class and command go before the data.
            let want: Vec<_> = want.iter().map(|w| (w.0, w.1, w.2.to_vec())).collect();
            assert_eq!(sent, want, "{pid:04x} {v}");
        };
        let fixed = || json!({"effect": "static", "colors": ["#010203"]});
        check(0x0c00, fixed(), &[(0x3f, 4, &[3, 0x0a, 6, 1, 2, 3])]);
        check(0x0c00, json!({"effect": "breathing_rgb"}), &[(0x3f, 8, &[3, 0x0a, 3, 3, 0, 0, 0, 0, 0, 0])]);
        check(0x0c00, json!({"effect": "reactive", "speed": 3, "colors": ["#010203"]}), &[(0xff, 5, &[3, 0x0a, 2, 3, 1, 2, 3])]);
        check(0x0c00, json!(100), &[(0xff, 3, &[3, 3, 1, 5, 0xff])]);
        check(0x0c04, fixed(), &[(0x3f, 9, &[0x0f, 2, 1, 0, 1, 0, 0, 1, 1, 2, 3])]);
        check(0x0c04, json!({"effect": "wave", "direction": 1}), &[(0x3f, 6, &[0x0f, 2, 1, 0, 4, 1, 0x28, 0])]);
        check(0x0c02, json!({"effect": "breathing2", "colors": ["#010203", "#040506"]}), &[(0x3f, 12, &[0x0f, 2, 1, 0, 2, 2, 0, 2, 1, 2, 3, 4, 5, 6])]);
        check(0x0f0d, json!({"effect": "reactive", "speed": 1, "colors": ["#010203"]}), &[(0xff, 5, &[3, 0x0a, 2, 1, 1, 2, 3])]);
        check(0x0f21, json!({"effect": "starlight", "speed": 2, "colors": ["#010203"]}), &[(0x1f, 9, &[0x0f, 2, 1, 0, 7, 0, 2, 1, 1, 2, 3])]);
        check(0x00f1, json!({"effect": "wave", "direction": 1}), &[(0xff, 6, &[0x0f, 2, 1, 0, 4, 2, 0x28, 0])]);
        check(0x0f26, json!({"effect": "spectrum"}), &[(0x3f, 2, &[0, 4, 0, 0]), (0x1f, 6, &[0x0f, 2, 1, 0, 3, 0, 0, 0])]);
        let color: &[u8] = &[0x0f, 2, 1, 0, 1, 0, 0, 1, 1, 2, 3];
        check(0x00a4, fixed(), &[(0x3f, 2, &[0, 4, 0, 0]), (0xff, 9, color), (0x1f, 6, &[0x0f, 2, 0, 0, 8, 0, 0, 0]), (0xff, 9, color)]);
        check(0x0f20, json!(50), &[(0x1f, 3, &[0x0f, 4, 1, 0, 0x80])]);
        // The sound bars use another report and nothing is kept in their memory.
        let mut t = razer().mouse(Proto::Mat(model(0x0532)));
        let sent = t.set("light", fixed()).unwrap();
        assert_eq!((sent.len(), sent[0].len(), sent[0][0], &sent[0][9..18]), (1, 91, 7, &[0, 0, 1, 0, 0, 1, 1, 2, 3][..]));
    }

    #[test]
    fn messages() {
        let check = |v: Variant, value: Value, want: &[(&[u8], usize)]| ok(&Test::new(Proto::Mat(v), []), "light", value, want);
        let fixed = || json!({"effect": "static", "colors": ["#010203"]});
        let mut m = vec![0, 0x0e, 0, 2, 0, 1, 2, 3, 0xff, 0x32, 0xc8, 0, 0, 0, 1, 0, 0, 4, 5, 6, 0xff, 0x32, 0xc8, 0, 0, 1, 1, 0, 1];
        check(Prism, json!({"effect": "two_colors", "colors": ["#010203", "#040506"]}), &[(&m, 525), (&[0, 0x0d], 65)]);
        m[0x11..0x14].copy_from_slice(&[1, 2, 3]);
        check(Prism, fixed(), &[(&m, 525), (&[0, 0x0d], 65)]);
        check(Mp750, json!({"effect": "breathing", "colors": ["#010203"], "speed": 2}), &[(&[0, 3, 4, 1, 2, 3, 0x80], 65)]);
        check(Mp750, json!({"effect": "spectrum", "speed": 3}), &[(&[0, 4, 4, 0x20], 65)]);
        let mut m = vec![0x20, 3, 1, 1, 1, 3, 1, 2, 3, 0xff, 0, 0, 0xff, 0x3f, 0, 0xff, 0xff, 0, 0, 0xff, 0, 0, 0, 0xff, 0, 0xff, 0xff, 0xff, 0, 0xff, 0x32, 0x32];
        check(Amm700, json!({"effect": "wave_color", "colors": ["#010203"], "speed": 3, "direction": 2}), &[(&m, 32)]);
        (m[1], m[2], m[3], m[5]) = (0, 3, 0, 0);
        m[6..9].fill(0);
        check(Amm700, json!({"effect": "off"}), &[(&m, 32)]);
        let save: (&[u8], usize) = (&[0xee, 0x50, 3], 65);
        check(Balteus, json!({"effect": "cross", "colors": ["#010203", "#040506"], "speed": 1}), &[(&[0xee, 0x51, 0x28, 0, 0, 7, 127, 4, 255, 0, 1, 2, 3, 4, 5, 6], 65), save]);
        check(Balteus, json!({"effect": "wave", "speed": 3, "direction": 2}), &[(&[0xee, 0x51, 0x28, 0, 0, 4, 0, 4, 3], 65), save]);
        check(Throne, json!({"effect": "breathing", "colors": ["#010203"], "speed": 3}), &[(&[0, 0x51, 0x28, 0, 0, 2, 255, 4, 0, 0, 1, 2, 3], 65), (&[0, 0x50, 0x55], 65)]);
        check(HoltekA1fa, json!({"effect": "breathing", "colors": ["#010203"], "speed": 3}), &[(&[0, 8, 1, 0x20, 5, 0, 1, 2, 3], 9)]);
        check(Corsair(15, 4), fixed(), &[(&[0, 7, 4, 2], 65), (&[0, 7, 5, 2, 0, 4], 65), (&[&[0, 7, 0x22, 15, 0][..], &[1, 2, 3].repeat(15)].concat(), 65)]);
        check(Same(lights::Variant::Bloody), fixed(), &[(&[7, 3, 6, 1], 64), (&[7, 3, 6, 0, 0, 0, 0, 0, 1], 64), (&[&[7, 3, 6, 2, 0, 0, 0, 0], &[1, 2, 3].repeat(15)[..]].concat(), 64)]);
    }

    /// A report that reads back as it was written.
    struct Kept(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);

    impl Port for Kept {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn feature(&self, data: &[u8]) -> Result<()> {
            *self.0.borrow_mut() = data.to_vec();
            Ok(())
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            assert_eq!(buf[0], 2);
            buf.copy_from_slice(&self.0.borrow());
            Ok(buf.len())
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn input(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    #[test]
    fn halves() {
        let mem = std::rc::Rc::new(std::cell::RefCell::new(vec![2, 1, 9, 7, 0x80, 0, 9, 9, 9, 0xff, 9, 7, 0x80, 0, 8, 8, 8, 0xff, 0]));
        let model = MODELS.iter().find(|m| (m.vid, m.pid) == (0x1e7d, 0x343a)).unwrap();
        let mut mouse = Mouse::new(model, Dev::new(Io::new(Box::new(Kept(mem.clone())), None), vec![]));
        assert!(mouse.read().unwrap().iter().take(2).all(|s| s.value.is_null()));
        mouse.write("light_right", &json!({"effect": "breathing", "colors": ["#010203"], "speed": 1})).unwrap();
        assert_eq!(mem.borrow()[..], [2, 1, 3, 0xff, 0x80, 0, 9, 9, 9, 0xff, 3, 0xff, 0x80, 0, 1, 2, 3, 0xff, 0]);
        crate::fuzz::contract(&mut mouse, &[]);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        for m in MODELS {
            match m.proto {
                Proto::Mat(Razer(_)) => crate::fuzz::contract(razer().mouse(m.proto).driver(), &[]),
                // These two have tests of their own.
                Proto::Mat(SenseAimo | Same(_)) => {}
                Proto::Mat(_) => crate::fuzz::contract(Sim::new((), |_, _| vec![]).mouse(m.proto).driver(), &[]),
                _ => {}
            }
        }
    }
}
