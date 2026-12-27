// SPDX-FileCopyrightText: 2026 Flavio Toribio
// SPDX-FileCopyrightText: 2026 Attack Shark R1 Linux client contributors
// SPDX-FileCopyrightText: 2026 HarukaYamamoto0
// SPDX-FileCopyrightText: 2026 Alexandre Willame
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Attack Shark mice with a Beken chip. Reports 0x07 and 0x10 lead to the bootloader: they are never asked for nor sent.

use super::{compx::battery, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// Number of the model.
    Wired(u8),
    /// The same one for every model: the mouse says which one it is.
    Receiver,
}
use Variant::*;

/// How a stage is stored.
#[derive(Clone, Copy, PartialEq)]
enum Dpi {
    /// Codes of the sensor, up to this DPI.
    Codes(u16),
    /// Steps of 50.
    Steps,
    /// Steps of 50 up to this DPI, and of 100 from there to the maximum.
    Mixed(u16, u16),
}

/// Where the options of the sensor are.
#[derive(Clone, Copy, PartialEq)]
enum Sensor {
    Plain,
    /// Those of the plain one, the other way round.
    Swapped,
    Sync,
    Separate,
    Packed,
}

#[derive(Clone, Copy, PartialEq)]
enum Rate {
    Standard,
    Fast,
    /// With another one for the high-speed receiver.
    Dual,
}

#[derive(Clone, Copy, PartialEq)]
struct Body {
    dpi: Dpi,
    sensor: Sensor,
    rate: Rate,
    lifts: &'static [(u8, &'static str)],
    /// The battery level comes in tenths.
    tenths: bool,
    light: bool,
    /// Seconds in each step of the sleep time.
    sleep: u16,
    /// Position and name of the buttons, where they can be read.
    buttons: &'static [(usize, &'static str)],
    /// It ignores a change that does not come right after its profiles.
    shy: bool,
}

const PLAIN: Body = Body { dpi: Dpi::Codes(24000), sensor: Sensor::Plain, rate: Rate::Standard, lifts: &[], tenths: false, light: false, sleep: 30, buttons: &[], shy: false };
const X6: Body = Body { dpi: Dpi::Steps, sensor: Sensor::Sync, tenths: true, light: true, ..PLAIN };
const X1: Body = Body { dpi: Dpi::Mixed(26000, 40000), sensor: Sensor::Packed, lifts: &HIGHER, ..PLAIN };
const V3: Body = Body { dpi: Dpi::Codes(25000), ..PLAIN };
const LIFTS: [(u8, &str); 3] = [(2, "0.7 mm"), (0, "1 mm"), (1, "2 mm")];
const HIGHER: [(u8, &str); 2] = [LIFTS[1], LIFTS[2]];

/// Optional settings, for the catalogue.
#[cfg(test)]
pub(crate) fn offers(v: Variant) -> Vec<&'static str> {
    let Wired(n) = v else { return vec![] };
    let m = body(n).unwrap();
    [(!m.lifts.is_empty(), "lod"), (option(m.sensor, "motion_sync").is_some(), "motion_sync"), (m.light, "light"), (!m.buttons.is_empty(), "buttons")].into_iter().filter(|o| o.0).map(|o| o.1).collect()
}

fn body(model: u8) -> Option<Body> {
    Some(match model {
        0x85 => X6,
        0x4d => Body { sensor: Sensor::Separate, lifts: &HIGHER, light: false, ..X6 },
        0x10 => Body { dpi: Dpi::Codes(18000), tenths: true, light: true, buttons: &[(0, "Left"), (1, "Right"), (2, "Wheel"), (6, "Forward"), (7, "Back"), (3, "DPI button")], ..PLAIN },
        0x55 => Body { dpi: Dpi::Codes(22000), light: true, ..PLAIN },
        0x4e => Body { dpi: Dpi::Mixed(30000, 42000), lifts: &LIFTS, ..X1 },
        0xb1 | 6 => X1,
        8 => Body { rate: Rate::Dual, ..X1 },
        0xbe => Body { rate: Rate::Dual, ..PLAIN },
        1 => Body { dpi: Dpi::Steps, sensor: Sensor::Separate, rate: Rate::Fast, lifts: &HIGHER, sleep: 10, ..PLAIN },
        3 | 7 => PLAIN,
        2 | 4 | 0x0e => V3,
        0xe5 | 0xea => Body { buttons: &[(0, "Left"), (1, "Right"), (2, "Wheel"), (3, "Forward"), (4, "Back")], ..V3 },
        0x24 => Body { sensor: Sensor::Swapped, buttons: &[(0, "Left"), (1, "Right"), (2, "Wheel"), (4, "Forward"), (3, "Back")], ..V3 },
        _ => return None,
    })
}

/// Number, size and where its sum is.
type Block = (u8, usize, usize);
const DPIS: Block = (4, 56, 50);
const LIGHTS: Block = (5, 15, 11);
const RATE: Block = (6, 9, 0);
const KEYS: Block = (8, 59, 57);
/// The four above in one.
const ALL: Block = (0x0a, 128, 0);
const VERSION: Block = (0x0b, 8, 0);
const PROFILES: Block = (0x0c, 10, 0);

fn sum(b: &[u8]) -> [u8; 2] {
    b.iter().fold(0u16, |n, x| n.wrapping_add(*x as u16)).to_be_bytes()
}

/// The receiver may return a block from an earlier request. Without a profile it is the only one.
fn good(b: Block, p: u8, r: &[u8]) -> bool {
    // Some receivers count two bytes more.
    (r[1] as usize == b.1 || r[1] as usize == b.1 + 2)
        && (p == 0 || r[2] == p)
        && match b {
            RATE | ALL => r[3] != 0 && r[3] ^ r[4] == 0xff,
            (_, _, 0) => true,
            (_, _, at) => r[at..at + 2] == sum(&r[3..at]),
        }
}

fn ask(d: &Dev, b: Block, p: u8) -> Result<Vec<u8>> {
    let mut e = Error::Offline;
    for _ in 0..3 {
        d.set(&[0xa0, b.0, b.1 as u8, 0, p], 8)?;
        let mut ready = false;
        for _ in 0..8 {
            d.port().pause(100);
            ready = d.get(0xa0, 8, 2)?[1] == 1;
            if ready {
                break;
            }
        }
        if ready {
            d.port().pause(50);
            // Windows cuts it where its descriptor says, after the sum.
            let mut r = padded(&d.get(b.0, b.1, 5)?, b.1);
            r[0] = b.0;
            if good(b, p, &r) {
                return Ok(r);
            }
            e = Error::Rejected("the mouse repeats an earlier response".into());
        }
        d.port().pause(150);
    }
    Err(e)
}

/// Not every mouse returns every block.
fn maybe<T>(r: Result<T>) -> Result<Option<T>> {
    match r {
        Err(Error::Offline | Error::Rejected(_)) => Ok(None),
        r => r.map(Some),
    }
}

/// One block of a profile, taken out of the one that holds them all.
fn part(all: &[u8], b: Block) -> Option<Vec<u8>> {
    if b == RATE {
        return Some(padded(&[b.0, b.1 as u8, all[2], all[3], all[4]], b.1));
    }
    let (from, gap) = match b {
        DPIS => (5, 1),
        LIGHTS => (55, 0),
        _ => (65, 0),
    };
    let to = from + b.2 - 3;
    let [high, low] = sum(&all[from..to]);
    let same = all[to + gap] == low && (b == KEYS || all[to + gap + 1] == high);
    same.then(|| padded(&[&[b.0, b.1 as u8, all[2]], &all[from..to], &[high, low]].concat(), b.1))
}

fn block(d: &Dev, b: Block, p: u8) -> Result<Vec<u8>> {
    match ask(d, b, p) {
        Err(e @ (Error::Offline | Error::Rejected(_))) => maybe(ask(d, ALL, p))?.and_then(|a| part(&a, b)).ok_or(e),
        r => r,
    }
}

/// The active one and how many there are. Each is followed by its complement, sometimes one byte later.
fn profiles(d: &Dev) -> Result<Option<(u8, u8)>> {
    let r = maybe(ask(d, PROFILES, 0))?;
    Ok(r.and_then(|r| {
        let at = [2, 3].into_iter().find(|i| r[*i] ^ r[i + 1] == 0xff && r[i + 2] ^ r[i + 3] == 0xff)?;
        let (now, n) = (r[at], r[at + 2]);
        (n <= 5 && (1..=n).contains(&now)).then_some((now, n))
    }))
}

fn put_profiles(d: &Dev, now: u8, n: u8) -> Result<()> {
    d.set(&[PROFILES.0, PROFILES.1 as u8, now, !now, n, !n], PROFILES.1)?;
    d.port().pause(200);
    Ok(())
}

/// Changes a block that was read and checks that it was stored.
fn put(d: &Dev, m: &Body, owned: Option<(u8, u8)>, b: Block, mut r: Vec<u8>) -> Result<()> {
    let p = owned.map_or(1, |o| o.0);
    r[1] = b.1 as u8;
    r[2] = p;
    if b.2 > 0 {
        let s = sum(&r[3..b.2]);
        r[b.2..b.2 + 2].copy_from_slice(&s);
    }
    let mut out = r.clone();
    // Some units turn the last two buttons around, which are the wheel: they are sent the other way the second time.
    for _ in 0..2 {
        if m.shy {
            let (now, n) = owned.unwrap_or((1, 1));
            put_profiles(d, now, n)?;
        }
        d.set(&out, b.1)?;
        d.port().pause(200);
        let now = block(d, b, p)?;
        // The DPI flags may come back otherwise.
        let same = |i: usize| now[i] == r[i] || b == DPIS && matches!(i, 6 | 7 | 16..=23 | 49);
        if (3..if b == RATE { 5 } else { b.2 }).all(same) {
            return Ok(());
        }
        if b != KEYS || now[51..54] != out[54..57] || now[54..57] != out[51..54] {
            break;
        }
        out[51..57].rotate_left(3);
    }
    rejected("the mouse did not store the change")
}

/// DPI, low and high byte, and whether it has each flag.
type Code = (u16, [u8; 2], [bool; 2]);

fn codes(dpi: Dpi) -> Vec<Code> {
    let steps = |max: u16| (1..=max / 50).map(|n| (n * 50, (n - 1).to_le_bytes(), [false; 2]));
    match dpi {
        Dpi::Steps => steps(26000).collect(),
        Dpi::Mixed(low, max) => steps(low).chain((low / 100 + 1..=max / 100).map(|n| (n * 100, (n - 1).to_le_bytes(), [true, false]))).collect(),
        Dpi::Codes(max) => {
            // What the sensor stores for each 50 DPI, checked against the table of the program.
            let c = |n: u16| ((233 * n as u32 - 13) / 198) as u8;
            let one = |n: u16| match n {
                1..=200 => (n * 50, [c(n), 0], [false; 2]),
                201..=220 => (n * 100 - 10000, [c(n - 100), 1], [false; 2]),
                221..=300 => (n * 100 - 10000, [c(n - 100), 0], [true, false]),
                301..=340 => (n * 100 - 10000, [c(n / 2 - 50), 1], [true, false]),
                350 => (25000, [199, 0], [false, true]),
                _ => (n * 100 - 10000, [c((n - 100) * 2 / 3 + 1), 0], [false, true]),
            };
            // From 20,000 up some share their code: only the first of each pair is offered.
            let used = |n: &u16| matches!(n, 1..=300 | 341..=343 | 345 | 346 | 348..) || *n <= 340 && n % 2 == 0;
            (1..=max / 100 + 100).filter(used).map(one).collect()
        }
    }
}

fn top(dpi: Dpi) -> u16 {
    match dpi {
        Dpi::Steps => 26000,
        Dpi::Mixed(_, max) | Dpi::Codes(max) => max,
    }
}

/// The flags of every stage: none in a mouse that keeps other things there.
fn flags(dpi: Dpi, r: &[u8], i: usize) -> [bool; 2] {
    let on = |at: usize| r[at] >> i & 1 == 1;
    match dpi {
        Dpi::Steps => [false; 2],
        Dpi::Codes(25000) => [on(6), on(7)],
        _ => [on(6), false],
    }
}

fn dpi_of(dpi: Dpi, all: &[Code], r: &[u8], i: usize) -> Option<u16> {
    all.iter().find(|c| c.1 == [r[8 + i], r[16 + i]] && c.2 == flags(dpi, r, i)).map(|c| c.0)
}

fn nearest(all: &[Code], n: u16) -> Code {
    *all.iter().min_by_key(|c| c.0.abs_diff(n)).unwrap()
}

fn set_dpi(dpi: Dpi, r: &mut [u8], i: usize, c: Code) {
    (r[8 + i], r[16 + i]) = (c.1[0], c.1[1]);
    if dpi == Dpi::Steps {
        return;
    }
    let mut mark = |at: usize, on: bool| r[at] = r[at] & !(1 << i) | (on as u8) << i;
    mark(6, c.2[0]);
    mark(7, if dpi == Dpi::Codes(25000) { c.2[1] } else { matches!(dpi, Dpi::Codes(_)) && c.2[0] });
}

pub(super) fn fit(seen: &[Setting], id: &str, n: u16) -> u16 {
    let max = seen.iter().find(|s| s.id == id).map_or(0.0, |s| if let Kind::Range { max, .. } = s.kind { max } else { 0.0 });
    let dpi = match max as u16 {
        26000 => Dpi::Steps,
        40000 => X1.dpi,
        42000 => Dpi::Mixed(30000, 42000),
        max => Dpi::Codes(max.max(50)),
    };
    nearest(&codes(dpi), n).0
}

/// Position and half of the byte of each option of the sensor; 0xff is the whole byte.
fn option(s: Sensor, id: &str) -> Option<(usize, u8)> {
    Some(match (id, s) {
        ("angle_snap", Sensor::Plain | Sensor::Sync) => (3, 0xff),
        ("angle_snap", Sensor::Separate) => (6, 0xff),
        ("angle_snap", Sensor::Packed) => (4, 0xf0),
        ("angle_snap", Sensor::Swapped) => (4, 0xff),
        ("ripple", Sensor::Packed) => (3, 0x0f),
        ("ripple", Sensor::Swapped) => (3, 0xff),
        ("ripple", _) => (4, 0xff),
        ("motion_sync", Sensor::Sync | Sensor::Separate) => (7, 0xff),
        ("motion_sync", Sensor::Packed) => (4, 0x0f),
        ("lod", Sensor::Separate) => (3, 0xff),
        ("lod", Sensor::Packed) => (3, 0xf0),
        _ => return None,
    })
}

const HZ: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
const STANDARD: [u8; 4] = [8, 4, 2, 1];
const FAST: [u8; 7] = [0x20, 0x10, 8, 4, 2, 1, 0x40];

/// By their number in the mouse.
const EFFECTS: [EffectOpt; 12] = [
    OFF, STATIC, BREATHING, SPECTRUM, fx("breathing_rgb", "Breathing, varied colors", 0, true, false), fx("dpi", "By DPI", 0, false, false), fx("breathing_dpi", "Breathing, DPI color", 0, true, false),
    fx("wave", "Rainbow wave", 0, true, false), fx("lightning", "Lightning", 0, true, false), fx("mixed", "Mixed colors", 0, false, false), fx("marquee", "Marquee", 0, true, false), fx("marquee_2", "Marquee 2", 0, true, false),
];
/// What is stored for slow, medium and fast.
const PACES: [u8; 3] = [7, 4, 1];

const LEFT_CLICK: u32 = 0x0002_0000;
const COMBO: &str = "0011";
/// Function and its two bytes.
const ACTIONS: [Act; 27] = [
    (LEFT_CLICK, "Left click"), (0x0003_0000, "Right click"), (0x0004_0000, "Middle click"), (0x0005_0000, "Back"), (0x0006_0000, "Forward"), (0x0007_0000, "Double click"), (0x0008_0000, "Fire button"),
    (0x0009_0000, "Scroll up"), (0x000a_0000, "Scroll down"), (0x000b_0000, "Scroll left"), (0x000c_0000, "Scroll right"), (0x000d_0000, "Cycle DPI"), (0x000e_0000, "DPI up"), (0x000f_0000, "DPI down"),
    (0x0010_0003, "DPI shift"), (0x0018_0000, "Play/pause"), (0x0017_0000, "Next track"), (0x0016_0000, "Previous track"), (0x0019_0000, "Stop"), (0x001a_0000, "Mute"), (0x001b_0000, "Volume up"),
    (0x001c_0000, "Volume down"), (0x0029_0003, "Cycle lighting"), (0x0034_0000, "Cycle profile"), (0x0035_0000, "Next profile"), (0x0036_0000, "Previous profile"), (0x0001_0000, "Disabled"),
];

fn code(r: &[u8], slot: usize) -> u32 {
    let at = 3 + 3 * slot;
    u32::from_be_bytes([0, r[at], r[at + 1], r[at + 2]])
}

/// Other mice carry the numbers of the R1, and say it after their version.
fn which(d: &Dev, model: u8) -> Result<Body> {
    let Some(m) = body(model) else { return rejected("unknown mouse") };
    if model != 0x10 {
        return Ok(m);
    }
    match ask(d, VERSION, 0)?[4..8] {
        [0x81, 0x81, 0x81, 0x81] => Ok(Body { shy: true, ..X6 }),
        [0x80, 0x80, 0x80, 0x80] => Ok(Body { sensor: Sensor::Separate, lifts: &HIGHER, light: false, buttons: &m.buttons[..5], shy: true, ..X6 }),
        [_, 0, 0, 0] => Ok(m),
        _ => rejected("unknown mouse"),
    }
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    d.io.drain(0)?;
    // It says its level every few seconds.
    let event = d.io.receive(3500, |b| b.len() >= 5 && b[0] == 3 && matches!(b[2], 0x40 | 0x41));
    let model = match (v, &event) {
        (Wired(n), _) => n,
        (Receiver, Ok(b)) => b[1],
        (Receiver, Err(e)) => return Err(e.clone()),
    };
    let m = which(d, model)?;
    let owned = profiles(d)?;
    d.heard.set((model, owned.is_some()));
    let p = owned.map_or(1, |o| o.0);
    let mut s: Vec<_> = owned.map(|o| profile(o.1, p)).into_iter().collect();
    let r = block(d, RATE, p)?[3];
    let hz = |codes: &[u8], c: u8| codes.iter().position(|x| *x == c).map_or(0, |i| HZ[i]);
    s.push(match m.rate {
        Rate::Standard => known(rate(&HZ[..4]), hz(&STANDARD, r)),
        // The standard receiver does not go any faster.
        Rate::Fast => known(rate(if v == Receiver { &HZ[..4] } else { &HZ }), hz(&FAST, r)),
        Rate::Dual => known(rate(&HZ[..4]), hz(&[1, 2, 3, 4], r & 0x0f)),
    });
    if m.rate == Rate::Dual {
        s.push(known(Setting { id: "rate_fast", label: "Polling rate, high-speed receiver".into(), ..rate(&HZ) }, hz(&[1, 2, 3, 4, 5, 6, 7], r >> 4)));
    }
    if let Some(r) = maybe(block(d, DPIS, p))? {
        let all = codes(m.dpi);
        let n = r[5].trailing_ones() as u8;
        s.push(known(span("stages", STAGES, "Number of stages", 1, 8, 1, ""), n));
        s.push(known(nth("dpi_stage", STAGES, "Active stage", n), r[24]));
        for i in 0..n as usize {
            let step = stage(i, 50, top(m.dpi), 50);
            s.push(match dpi_of(m.dpi, &all, &r, i) {
                Some(n) => known(step, n),
                None => step,
            });
            s.push(stage_color(i, [r[25 + 3 * i], r[26 + 3 * i], r[27 + 3 * i]]));
        }
        for (id, label) in [("angle_snap", "Angle snapping"), ("ripple", "Ripple control"), ("motion_sync", "Motion Sync")] {
            if let Some((at, mask)) = option(m.sensor, id) {
                s.push(with(unread(id, PERFORMANCE, label, Kind::Toggle, ""), r[at] & mask != 0));
            }
        }
        if let Some((at, mask)) = option(m.sensor, "lod") {
            let lod = Kind::Choice { options: m.lifts.iter().map(|o| opt(o.0, o.1)).collect() };
            s.push(known(unread("lod", PERFORMANCE, "Lift-off distance", lod, ""), (r[at] & mask) >> mask.trailing_zeros()));
        }
    }
    if let Some(r) = maybe(block(d, LIGHTS, p))? {
        if m.light {
            let light = effect("light", "Effect", &EFFECTS);
            let speed = r[4] & 0x0f;
            let near = (1..=3).min_by_key(|i| PACES[i - 1].abs_diff(speed));
            s.push(match EFFECTS.get((r[3] >> 4) as usize) {
                Some(e) => with(light, json!({"effect": e.value, "colors": vec![hex(&r[6..9]); e.colors as usize], "speed": near})),
                None => light,
            });
            s.push(known(span("brightness", LIGHT, "Brightness", 1, 8, 1, ""), r[5] & 0x0f));
        }
        s.push(known(span("debounce", PERFORMANCE, "Debounce time", 4, 50, 2, "ms"), r[10] as u16 * 2));
        s.push(known(span("sleep", "Power", "Sleep when idle after", m.sleep, 1800, m.sleep, "s"), r[9] as u16 * m.sleep));
        s.push(known(span("deep_sleep", "Power", "Deep sleep when idle after", 1, 60, 1, "min"), r[4] & 0xf0 | r[5] >> 4));
    }
    if !m.buttons.is_empty() && let Some(r) = maybe(block(d, KEYS, p))? {
        let mut o = actions(&ACTIONS);
        o.extend(key_actions(0x11));
        let (names, now): (Vec<_>, Vec<_>) = m.buttons.iter().map(|(slot, name)| (*name, code(&r, *slot))).unzip();
        s.push(buttons(&names, o, ALONE, COMBO, &[now]));
    }
    s.push(match event.as_deref() {
        // A mouse that has not measured it yet says 0.
        Ok([_, _, _, state, level, ..]) if *level > 0 => battery(if *state == 2 { 100 } else if m.tenths { level.saturating_mul(10).min(100) } else { *level }, *state == 3),
        _ => battery(0xff, false),
    });
    Ok(s)
}

pub(super) fn write(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let owned = profiles(d)?;
    let (model, had) = d.heard.get();
    if had && owned.is_none() {
        return Err(Error::Offline);
    }
    if id == "profile" {
        let Some((_, count)) = owned else { return rejected("unknown profile") };
        // The rest may never have been written.
        if n > count {
            return invalid("unknown profile");
        }
        put_profiles(d, n, count)?;
        return if profiles(d)?.is_some_and(|o| o.0 == n) { Ok(()) } else { rejected("the mouse did not store the change") };
    }
    let p = owned.map_or(1, |o| o.0);
    let m = which(d, model)?;
    match id {
        "rate" | "rate_fast" => {
            let mut r = block(d, RATE, p)?;
            let Some(at) = HZ.iter().position(|h| *h == i.n) else { return invalid("unknown polling rate") };
            r[3] = match (m.rate, id) {
                (Rate::Standard, _) => STANDARD[at],
                (Rate::Fast, _) => FAST[at],
                (Rate::Dual, "rate") => r[3] & 0xf0 | (at + 1) as u8,
                (Rate::Dual, _) => r[3] & 0x0f | ((at + 1) as u8) << 4,
            };
            r[4] = !r[3];
            put(d, &m, owned, RATE, r)
        }
        "light" | "brightness" | "debounce" | "sleep" | "deep_sleep" => {
            let mut r = block(d, LIGHTS, p)?;
            match id {
                "light" => {
                    let Some(at) = EFFECTS.iter().position(|e| e.value == i.effect) else { return invalid("unknown effect") };
                    r[3] = (at as u8) << 4 | r[3] & 0x0f;
                    if EFFECTS[at].speed {
                        r[4] = r[4] & 0xf0 | pace(i, PACES);
                    }
                    if EFFECTS[at].colors > 0 {
                        r[6..9].copy_from_slice(&i.color);
                    }
                }
                "brightness" => r[5] = r[5] & 0xf0 | n,
                "debounce" => r[10] = n / 2,
                "sleep" => r[9] = (i.n / m.sleep) as u8,
                _ => {
                    r[4] = n & 0xf0 | r[4] & 0x0f;
                    r[5] = n << 4 | r[5] & 0x0f;
                }
            }
            put(d, &m, owned, LIGHTS, r)
        }
        BUTTONS => {
            let mut r = block(d, KEYS, p)?;
            let mut now = [m.buttons.iter().map(|b| code(&r, b.0)).collect()];
            remap(&mut now, i, LEFT_CLICK)?;
            for ((slot, _), code) in m.buttons.iter().zip(&now[0]) {
                r[3 + 3 * slot..6 + 3 * slot].copy_from_slice(&code.to_be_bytes()[1..]);
            }
            put(d, &m, owned, KEYS, r)
        }
        _ => {
            let mut r = block(d, DPIS, p)?;
            let all = codes(m.dpi);
            let used = r[5].trailing_ones() as usize;
            if let Some(at) = place(&DPI, id).filter(|at| *at < used) {
                set_dpi(m.dpi, &mut r, at, nearest(&all, i.n));
            } else if let Some(at) = place(&COLORS, id).filter(|at| *at < used) {
                r[25 + 3 * at..28 + 3 * at].copy_from_slice(&i.color);
            } else if let Some((at, mask)) = option(m.sensor, id) {
                r[at] = r[at] & !mask | n << mask.trailing_zeros();
                if (id, m.sensor) == ("angle_snap", Sensor::Sync) {
                    r[6] = n;
                }
            } else if id == "dpi_stage" {
                r[24] = n;
            } else if id == "stages" {
                for at in used..n as usize {
                    if dpi_of(m.dpi, &all, &r, at).is_none() {
                        set_dpi(m.dpi, &mut r, at, nearest(&all, 800));
                    }
                }
                r[5] = ((1u16 << n) - 1) as u8;
                // The active one must still exist.
                r[24] = r[24].min(n);
            } else {
                return invalid("unknown setting");
            }
            put(d, &m, owned, DPIS, r)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};
    use std::collections::BTreeMap;

    /// Read from an R1 by the author of the source.
    const R1: [&[u8]; 6] = [
        &[0x0b, 8, 1, 7, 0, 0, 0, 0],
        &[6, 9, 1, 1, 0xfe, 0, 0, 0, 0],
        &[5, 0x0f, 1, 0x70, 3, 0xa8, 0, 0xff, 0, 1, 4, 2, 0x1f, 0, 0],
        &[
            4, 0x38, 1, 0, 1, 0x3f, 0x20, 0x20, 0x12, 0x25, 0x38, 0x4b, 0x75, 0xd3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0xff, 0, 0, 0, 0xff, 0, 0, 0, 0xff, 0xff, 0xff, 0, 0, 0xff, 0xff, 0xff, 0, 0xff, 0xff, 0x40, 0, 0xff, 0xff, 0xff, 2, 0x0f, 0xbb, 0, 0, 0,
            0,
        ],
        &[
            8, 0x3b, 1, 2, 0, 0, 3, 0, 0, 4, 0, 0, 0x0d, 0, 0, 0x3c, 0, 0, 0, 0, 0, 6, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0x0a, 0, 0, 0, 0x70,
        ],
        &[0x0c, 0x0a, 1, 0xfe, 5, 0xfa, 0, 0, 0, 0],
    ];
    const EVENT: [u8; 5] = [3, 0x10, 0x40, 3, 8];

    #[derive(Clone, Default)]
    struct Mem {
        blocks: BTreeMap<u8, Vec<u8>>,
        /// Only the block that holds them all.
        together: bool,
        /// Turns the last two buttons around when storing them.
        mirrors: bool,
        deaf: bool,
        /// Ignores what does not follow its profiles.
        shy: bool,
        /// Answers with the profile of an earlier request.
        stuck: bool,
        last: u8,
    }

    fn all(m: &Mem) -> Vec<u8> {
        let b = |id: u8| &m.blocks[&id];
        let ends = |id: u8, at: usize| [b(id)[at + 1], b(id)[at]];
        padded(&[&[0x0a, 0x80, b(6)[2], b(6)[3], b(6)[4]], &b(4)[3..50], &[0], &ends(4, 50), &b(5)[3..11], &ends(5, 11), &b(8)[3..57], &ends(8, 57)[..1]].concat(), 128)
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        let before = std::mem::replace(&mut m.last, b[0]);
        if b[0] == 0xa0 {
            assert!(b.len() == 8 && matches!(b[1], 4..=6 | 8 | 0x0a..=0x0c), "{b:02x?}");
            let own = m.blocks.get(&b[1]).filter(|_| !(m.together && b[1] < 0x0a));
            let r = if b[1] == 0x0a && m.together { Some(all(m)) } else { own.cloned() };
            return match r {
                Some(mut r) => {
                    if b[1] <= 0x0a && !m.stuck {
                        r[2] = b[4];
                    }
                    assert_eq!(b[2] as usize, r.len());
                    vec![vec![0xa0, 0, 0, 0, 0, 0, 0, 0], vec![0xa0, 1, 0, 0, 0, 0, 0, 0], r]
                }
                None => vec![vec![0xa0; 8]; 8],
            };
        }
        assert!(matches!(b[0], 4..=6 | 8 | 0x0c) && b[1] as usize == b.len(), "{b:02x?}");
        if m.deaf || m.shy && b[0] != 0x0c && before != 0x0c {
            return vec![];
        }
        let mut new = b.to_vec();
        if b[0] == 8 && m.mirrors {
            new[51..57].rotate_left(3);
        }
        m.blocks.insert(b[0], new);
        vec![]
    }

    fn sim(v: Variant, event: [u8; 5]) -> SimMouse<Mem> {
        let s = Sim::new(Mem { blocks: R1.iter().map(|b| (b[0], b.to_vec())).collect(), ..Default::default() }, answer);
        s.says(&event);
        s.mouse(Proto::Shark(v))
    }

    /// These depend on each other or do not come back with every detail.
    fn skip() -> Vec<&'static str> {
        [&["profile", "stages", "dpi_stage", "light"][..], &COLORS].concat()
    }

    fn written(sent: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        sent.into_iter().filter(|b| b[0] != 0xa0).collect()
    }

    #[test]
    fn r1() {
        let mut m = sim(Receiver, EVENT);
        for (id, v) in [("battery", json!("80 %, charging")), ("profile", json!(1)), ("rate", json!(1000)), ("stages", json!(6)), ("dpi_stage", json!(4)), ("dpi_1", json!(800)), ("dpi_5", json!(5000)), ("dpi_6", json!(18000)), ("angle_snap", json!(false)), ("ripple", json!(true)), ("debounce", json!(8)), ("sleep", json!(30)), ("deep_sleep", json!(10)), ("brightness", json!(8))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!(m.val("light"), json!({"effect": "wave", "colors": [], "speed": 2}));
        assert_eq!(m.val(BUTTONS)["6"], json!({"n": "000d0000"}));
        assert!(!m.has("lod") && !m.has("motion_sync"));
        let color = written(m.set("dpi_color_2", json!({"effect": "static", "colors": ["#010203"]})).unwrap());
        assert!(color.len() == 1 && color[0][28..31] == [1, 2, 3] && color[0][50..52] == [0x0e, 0xc2]);
        m.round(&skip());
        for (id, n) in [("stages", 8), ("dpi_stage", 8), ("stages", 1)] {
            m.set(id, json!(n)).unwrap();
            assert_eq!(m.val(id), n);
        }
        assert_eq!(m.val("dpi_stage"), 1);
    }

    #[test]
    fn wheel_is_not_turned_around() {
        let mut m = sim(Wired(0x10), EVENT);
        for mirrors in [false, true] {
            m.sim.edit(|s| s.mirrors = mirrors);
            let sent = written(m.set(BUTTONS, json!({"4": {"n": "00110004"}})).unwrap());
            assert_eq!(sent.len(), 1 + mirrors as usize);
            m.sim.edit(|s| assert_eq!((&s.blocks[&8][21..24], &s.blocks[&8][51..57]), (&[0x11, 0, 4][..], &[9, 0, 0, 0x0a, 0, 0][..])));
            m.set(BUTTONS, json!({"4": {"n": "00060000"}})).unwrap();
        }
        assert!(m.set(BUTTONS, json!({"1": {"n": "00010000"}})).is_err());
    }

    #[test]
    fn profile() {
        let mut m = sim(Wired(0x10), EVENT);
        // One byte later, as it sometimes comes, and only three in use.
        m.sim.edit(|s| drop(s.blocks.insert(0x0c, vec![0x0c, 0x0a, 0, 1, 0xfe, 3, 0xfc, 0, 0, 0])));
        assert!(m.set("profile", json!(4)).is_err());
        assert_eq!(written(m.set("profile", json!(3)).unwrap()), [[0x0c, 0x0a, 3, 0xfc, 3, 0xfc, 0, 0, 0, 0]]);
        m.sim.edit(|s| s.stuck = true);
        assert!(m.fails());
        m.sim.edit(|s| s.stuck = false);
        let sent = m.set("rate", json!(125)).unwrap();
        assert!(sent.contains(&vec![0xa0, 6, 9, 0, 3, 0, 0, 0]) && written(sent) == [[6, 9, 3, 8, 0xf7, 0, 0, 0, 0]]);
        // It had profiles: without knowing the active one nothing is written.
        let d = m.sim.dev();
        d.heard.set((0x10, true));
        m.sim.edit(|s| drop(s.blocks.remove(&0x0c)));
        m.sim.sent();
        assert_eq!(write(&d, "rate", &Input { n: 125, ..Default::default() }), Err(Error::Offline));
        assert!(written(m.sim.sent()).is_empty());
        let mut p = sim(Wired(0x55), EVENT);
        p.sim.edit(|s| drop(s.blocks.remove(&0x0c)));
        assert!(!p.has("profile") && p.set("rate", json!(500)).is_ok());
    }

    #[test]
    fn everything_in_one_block() {
        let mut m = sim(Wired(0xe5), [3, 0xe5, 0x41, 0, 77]);
        m.sim.edit(|s| s.together = true);
        assert_eq!((m.val("battery"), m.val("dpi_1"), m.val("debounce")), (json!("77 %"), json!(800), json!(8)));
        m.round(&skip());
        m.sim.edit(|s| s.blocks.get_mut(&4).unwrap()[50] ^= 1);
        assert!(!m.has("dpi_1") && m.has("debounce"));
    }

    /// The options and the stages, as the software of each mouse sends them, up to the stage in use.
    fn with_dpis(v: Variant, head: [u8; 22]) -> SimMouse<Mem> {
        let m = sim(v, EVENT);
        m.sim.edit(|s| {
            let b = s.blocks.get_mut(&4).unwrap();
            b[3..25].copy_from_slice(&head);
            let total = sum(&b[3..50]);
            b[50..52].copy_from_slice(&total);
        });
        m
    }

    #[test]
    fn options_of_the_v6() {
        let mut m = with_dpis(Wired(0x24), [0, 1, 0x3f, 0, 0x20, 0x12, 0x25, 0x38, 0x4b, 0xbc, 0xc7, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 2]);
        assert_eq!((m.val("angle_snap"), m.val("ripple")), (json!(true), json!(false)));
        assert_eq!(written(m.set("ripple", json!(true)).unwrap())[0][3..5], [1, 1]);
        assert_eq!(written(m.set("angle_snap", json!(false)).unwrap())[0][3..5], [1, 0]);
    }

    #[test]
    fn options_of_the_x3() {
        let mut m = with_dpis(Wired(0x4d), [1, 0, 0x3f, 0, 0, 0x0f, 0x1f, 0x2f, 0x3f, 0x7f, 7, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 2]);
        for (id, v) in [("lod", json!(1)), ("angle_snap", json!(false)), ("ripple", json!(false)), ("motion_sync", json!(false)), ("dpi_5", json!(6400)), ("dpi_6", json!(26000))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!(written(m.set("angle_snap", json!(true)).unwrap())[0][3..8], [1, 0, 0x3f, 1, 0]);
        assert_eq!(written(m.set("lod", json!(0)).unwrap())[0][3..8], [0, 0, 0x3f, 1, 0]);
    }

    #[test]
    fn others_with_the_number_of_the_r1() {
        for (mark, id) in [(0x81, "light"), (0x80, "lod")] {
            let mut m = sim(Wired(0x10), EVENT);
            m.sim.edit(|s| {
                s.shy = true;
                s.blocks.insert(0x0b, [&[0x0b, 8, 1, 7][..], &[mark; 4]].concat());
            });
            assert!(m.has(id) && m.has("motion_sync") && !(m.has("light") && m.has("lod")));
            m.round(&skip());
        }
        let mut m = sim(Wired(0x10), EVENT);
        m.sim.edit(|s| s.blocks.get_mut(&0x0b).unwrap()[6] = 5);
        assert!(m.fails());
    }

    #[test]
    fn every_model() {
        for model in 0..=255 {
            let Some(b) = body(model) else {
                assert!(sim(Receiver, [3, model, 0x40, 0, 50]).fails());
                continue;
            };
            let mut m = sim(Wired(model), [3, model, 0x40, 2, 1]);
            assert_eq!(m.val("battery"), "100 %");
            m.set("dpi_1", json!(800)).unwrap();
            m.round(&skip());
            assert_eq!(m.has("rate_fast"), b.rate == Rate::Dual);
            assert_eq!(m.has("lod"), !b.lifts.is_empty());
        }
    }

    #[test]
    fn nothing_kept_nothing_done() {
        let mut m = sim(Wired(0x85), EVENT);
        m.sim.edit(|s| s.deaf = true);
        assert!(m.set("rate", json!(125)).is_err());
        m.sim.edit(|s| s.blocks.clear());
        assert!(m.fails());
        let mut m = sim(Receiver, EVENT);
        m.sim.says(&[]);
        assert!(m.fails());
    }

    #[test]
    fn dpi_codes() {
        // Positions 1, 7, 200, 201, 220, 221, 300, 302 and 340 of the table of the source.
        let all = codes(Dpi::Codes(25000));
        for (dpi, bytes, marks) in [
            (50, [1, 0], [false, false]), (350, [8, 0], [false, false]), (10000, [235, 0], [false, false]), (10100, [118, 1], [false, false]), (12000, [141, 1], [false, false]), (12100, [142, 0], [true, false]), (20000, [235, 0], [true, false]), (20200, [118, 1], [true, false]),
            (24000, [141, 1], [true, false]), (24100, [189, 0], [false, true]), (25000, [199, 0], [false, true]),
        ] {
            assert!(all.contains(&(dpi, bytes, marks)), "{dpi}");
        }
        for dpi in [Dpi::Codes(18000), Dpi::Codes(22000), Dpi::Codes(24000), Dpi::Codes(25000), Dpi::Steps, X1.dpi, Dpi::Mixed(30000, 42000)] {
            let all = codes(dpi);
            assert_eq!((all[0].0, all.last().unwrap().0), (50, top(dpi)));
            let mut r = [0xff; 56];
            for c in &all {
                set_dpi(dpi, &mut r, 3, *c);
                assert_eq!(dpi_of(dpi, &all, &r, 3), Some(c.0));
            }
        }
        assert_eq!(codes(X1.dpi)[520], (26100, [4, 1], [true, false]));
        let m = &mut sim(Wired(0x55), EVENT);
        m.all();
        assert_eq!((m.fit("dpi_1", 820), m.fit("dpi_1", 10050), m.fit("dpi_1", 20350)), (800, 10000, 20400));
    }
}
