// SPDX-FileCopyrightText: 2026 galdorork
// SPDX-FileCopyrightText: 2026 milescoviello
// SPDX-FileCopyrightText: 2026 Viktor Petrov
// SPDX-FileCopyrightText: 2026 dsk1ra
// SPDX-FileCopyrightText: 2026 alexandru-g
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT AND WTFPL
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! SteelSeries Aerox, Prime, Rival 3, Rival 5, Rival Pro and Sensei TEN. Their other lights are in `lights` and `steelseries`.

use super::{compx::battery, lights, steel_buttons::{self as table, Table}, *};

#[derive(Clone, Copy, PartialEq)]
pub enum Variant {
    /// Whether it goes through the receiver.
    Aerox9(bool),
    /// The other wireless Aerox and the Prime, which should answer the same.
    Air(Lamps, bool, Option<&'static Table>),
    Rival3Wireless,
    /// It is always behind its receiver, that only says the battery.
    RivalPro,
    Mute(Mute),
}
use Variant::*;

/// Nothing says how it is set, so a change of DPI leaves a single stage.
#[derive(Clone, Copy, PartialEq)]
pub struct Mute {
    dpi: &'static [u8],
    codes: Codes,
    /// Number of the first stage.
    first: u8,
    rate: &'static [u8],
    /// Code of 1000 Hz; the slower ones follow.
    fast: u8,
    save: &'static [u8],
    lamps: Lamps,
    buttons: &'static Table,
    pub(crate) battery: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Codes {
    /// Sensor tables, in steps of 100, and where the vertical DPI goes if it is apart.
    Air(usize),
    Core(usize),
    /// In steps of 50, two bytes.
    Fine,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Lamps {
    Other(lights::Variant),
    Sensei,
    /// A command for each zone, what follows the color, and whether there is brightness.
    Own(&'static [Zone], &'static [&'static [u8]], &'static [u8], bool),
}

const AEROX_5: Mute = Mute { dpi: &[0x2d], codes: Codes::Air(0), first: 0, rate: &[0x2b], fast: 1, save: &[0x11, 0], lamps: Lamps::Other(lights::Variant::Aerox5), buttons: &table::AEROX_5, battery: false };
const PRIME: Mute = Mute { dpi: &[0x61], codes: Codes::Fine, rate: &[0x5d], save: &[0x59], lamps: Lamps::Own(WHOLE, &[&[0x62, 1]], &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff], false), buttons: &table::PRIME, ..AEROX_5 };
pub const MUTE_AEROX_3: Variant = Mute(Mute { codes: Codes::Core(0), first: 1, lamps: Lamps::Other(lights::Variant::Aerox3), buttons: &table::AIR, ..AEROX_5 });
pub const MUTE_AEROX_5: Variant = Mute(AEROX_5);
pub const MUTE_RIVAL_5: Variant = Mute(Mute { lamps: Lamps::Other(lights::Variant::Rival5), buttons: &table::RIVAL_5, ..AEROX_5 });
pub const MUTE_PRIME: Variant = Mute(PRIME);
pub const MUTE_PRIME_MINI: Variant = Mute(Mute { codes: Codes::Fine, lamps: Lamps::Own(WHOLE, &[&[0x21, 0]], &[], false), buttons: &table::AIR, ..AEROX_5 });
pub const MUTE_RIVAL_3: Variant = Mute(Mute { dpi: &[0x0b, 0], codes: Codes::Core(0), first: 1, rate: &[4, 0], save: &[9, 0], lamps: Lamps::Other(lights::Variant::Rival3), buttons: &table::RIVAL_3, ..AEROX_5 });
pub const MUTE_RIVAL_3_GEN2: Variant = Mute(Mute { dpi: &[0x34], codes: Codes::Core(1), lamps: Lamps::Own(&lights::SIDES, &[&[0x21, 1], &[0x21, 2, 0, 0, 0], &[0x21, 4, 0, 0, 0, 0, 0, 0]], &[], true), buttons: &table::AIR, ..AEROX_5 });
pub const MUTE_RIVAL_3_WIRELESS_GEN2: Variant = Mute(Mute { dpi: &[0x2c], codes: Codes::Air(5), first: 1, rate: &[0x17], fast: 0, save: &[9], lamps: Lamps::Own(&[], &[], &[], false), buttons: &table::RIVAL_3_WIRELESS_GEN2, battery: true });
pub const MUTE_SENSEI_TEN: Variant = Mute(Mute { dpi: &[0x55, 0], first: 1, rate: &[0x54, 0], save: &[0x59, 0], lamps: Lamps::Sensei, buttons: &table::SENSEI, ..PRIME });

/// `buttons`: its table, if known.
pub const fn wireless(radio: bool, buttons: Option<&'static Table>) -> Variant {
    Air(Lamps::Other(lights::Variant::AeroxWireless(radio, false)), radio, buttons)
}

pub const fn prime(radio: bool) -> Variant {
    Air(Lamps::Own(WHOLE, &[&[0x21, 1, 0]], &[], false), radio, Some(&table::AIR))
}

/// Codes of 200, 300, 400... DPI in the TrueMove Core sensor.
pub(super) const CORE: [u8; 84] = [
    4, 6, 8, 11, 13, 15, 18, 20, 22, 25, 27, 29, 32, 34, 36, 39, 41, 43, 46, 48, 50, 52, 55, 57, 59, 62, 64, 66, 69, 71, 73, 76, 78, 80, 83, 85, 87, 90, 92, 94, 97, 99,
    101, 104, 106, 108, 111, 113, 115, 118, 120, 122, 125, 127, 129, 132, 134, 136, 139, 141, 143, 146, 148, 150, 153, 155, 157, 160, 162, 164, 167, 169, 171, 173, 176, 178, 180, 183, 185, 188, 190, 192, 195, 197,
];
/// Codes of 100, 200, 300... DPI in the TrueMove Air sensor.
const DPIS: [u8; 180] = [
    0, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 16, 17, 18, 19, 20, 22, 23, 24, 25, 26, 27, 29, 30, 31, 32, 33, 35, 37, 38, 39, 40, 41, 42,
    44, 45, 46, 47, 48, 50, 51, 52, 53, 54, 56, 57, 58, 59, 60, 62, 63, 64, 65, 66, 68, 69, 70, 71, 72, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 86,
    87, 88, 89, 90, 92, 93, 94, 95, 96, 98, 99, 100, 101, 102, 104, 105, 106, 107, 108, 110, 111, 112, 113, 114, 116, 117, 118, 119, 120, 122, 123, 124, 125, 126, 128, 129,
    130, 131, 132, 134, 135, 136, 137, 138, 140, 141, 142, 143, 144, 146, 147, 148, 149, 150, 152, 153, 154, 155, 156, 158, 159, 160, 161, 162, 164, 165, 166, 167, 168, 170, 171, 172,
    173, 174, 176, 177, 178, 179, 180, 181, 182, 183, 184, 185, 186, 187, 188, 189, 191, 192, 194, 195, 196, 197, 198, 199, 201, 202, 203, 204, 205, 207, 208, 209, 210, 211, 213, 214,
];
const HZ: [u16; 4] = [1000, 500, 250, 125];
/// Buttons in each page of the table, of five bytes each.
const PAGES: [usize; 3] = [6, 6, 8];

fn ask(d: &Dev, cmd: u8, page: u8, min: usize) -> Result<Vec<u8>> {
    d.io.drain(0)?;
    d.io.send(&[0, cmd, page], 65)?;
    d.io.receive(500, |r| r.first() == Some(&cmd) && r.len() >= min)
}

/// The Rival 3 Wireless does not say what it answers to: only the exact shape will do.
fn plain(d: &Dev, req: &[u8], len: usize, fits: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
    d.io.drain(0)?;
    d.io.send(&[&[0], req].concat(), 65)?;
    let mut r = d.io.receive(500, |r| r.len() >= len && r[len..].iter().all(|b| *b == 0) && fits(&r[..len]))?;
    r.truncate(len);
    Ok(r)
}

/// Of the Rival 650 and the wireless Rival 3.
pub(super) fn charge(d: &Dev) -> Setting {
    plain(d, &[0xaa, 1], 3, |r| r[0] <= 100 && r[1] == 0 && r[2] < 2).map_or(battery(255, false), |r| battery(r[0], r[2] == 1))
}

/// Writes only take effect through the receiver with this bit, and then it answers each one.
fn send(d: &Dev, radio: bool, data: &[u8]) -> Result<()> {
    d.io.drain(0)?;
    d.io.send(&[&[0, data[0] | if radio { 0x40 } else { 0 }], &data[1..]].concat(), 65)?;
    if radio {
        d.io.receive(500, |r| r.first() == Some(&(data[0] | 0x40)))?;
    }
    d.port().pause(50);
    Ok(())
}

fn pages(d: &Dev) -> Result<Vec<[u8; 5]>> {
    let mut out = vec![];
    for (page, n) in PAGES.into_iter().enumerate() {
        out.extend_from_slice(&ask(d, 0xaa, page as u8, 1 + 5 * n)?[1..1 + 5 * n].as_chunks::<5>().0[..n]);
    }
    Ok(out)
}

struct Stages {
    active: u8,
    codes: Vec<u8>,
}

/// Table of a mouse that does not let it be read.
fn blind(v: Variant) -> Option<&'static Table> {
    match v {
        Aerox9(_) => None,
        Air(.., t) => t,
        Rival3Wireless => Some(&table::RIVAL_3_WIRELESS),
        RivalPro => Some(&table::AIR),
        Mute(m) => Some(m.buttons),
    }
}

fn stages(d: &Dev, v: Variant) -> Result<Stages> {
    if v == Rival3Wireless {
        let r = plain(d, &[0xa0], 12, |r| (1..=5).contains(&r[0]) && (1..=r[0]).contains(&r[1]) && r[3..].iter().step_by(2).all(|b| *b == 0))?;
        return Ok(Stages { active: r[1] - 1, codes: r[2..].iter().step_by(2).take(r[0] as usize).copied().collect() });
    }
    let r = ask(d, 0xad, 0, 3)?;
    let n = r[1] as usize;
    if (1..=5).contains(&n) && r[2] < r[1] && r.len() >= 3 + n { Ok(Stages { active: r[2], codes: r[3..3 + n].to_vec() }) } else { rejected("the settings block does not have the expected format") }
}

/// Lights saving, idle light and sleep, which are written together.
fn power(d: &Dev) -> Result<Vec<u8>> {
    plain(d, &[0xab], 6, |r| r[0] < 2 && r[1] <= 100 && word(r, 2) <= 3600 && (60..=3600).contains(&word(r, 4)))
}

fn sleep(now: Option<u16>, never: bool) -> Setting {
    let mut minutes = vec![0, 1, 2, 3, 5, 10, 15, 20][!never as usize..].to_vec();
    if let Some(n) = now.filter(|n| *n > 0 && !minutes.contains(n)) {
        minutes.push(n);
        minutes.sort_unstable();
    }
    let options = minutes.iter().map(|m| opt(*m, if *m == 0 { "Never".into() } else { format!("{m} min") })).collect();
    known(unread("sleep", "Power", "Sleep", Kind::Choice { options }, ""), now)
}

const DEBOUNCE: [(&str, &str); 2] = [("debounce", "Press debounce time"), ("debounce_up", "Release debounce time")];
const HELP: &str = "The mouse does not report its DPI stages: if you change this, only this one remains.";

/// Of the Rival Pro, from the fastest.
const FAST: [u16; 7] = [8000, 4000, 2000, 1000, 500, 250, 125];

fn pro(d: &Dev) -> Vec<Setting> {
    let on = |id, label, help| unread(id, PERFORMANCE, label, Kind::Toggle, help);
    vec![
        rate(&FAST),
        Setting { help: HELP, ..span("dpi", PERFORMANCE, "DPI", 50, 42000, 50, "") },
        span("debounce", PERFORMANCE, "Debounce time", 0, 20, 1, "ms"),
        on("motion_sync", "Motion Sync", ""),
        on("turbo", "Performance mode", ""),
        on("lan", "LAN mode", "For several mice of this kind close to each other. All of them need it on."),
        table::AIR.setting(None),
        choice("led", LIGHT, "Receiver light", &["Polling rate", "Battery", "Off"]),
        sleep(None, false),
        ask(d, 0x92, 0, 5).ok().filter(|r| r[2] <= 100).map_or(battery(255, false), |r| battery(r[2], false)),
    ]
}

fn set_pro(d: &Dev, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let [lo, hi] = i.n.to_le_bytes();
    let b = match id {
        "rate" => match FAST.iter().position(|h| *h == i.n) {
            // The sensor and the radio, alike.
            Some(r) => vec![0x2d, 1, 0, r as u8, r as u8],
            None => return invalid("unknown rate"),
        },
        // It goes with the factory distances for lifting and landing.
        "dpi" => vec![0x34, 1, 0, lo, hi, lo, hi, 3, 3],
        "debounce" => vec![0x1c, n],
        "motion_sync" => vec![0x18, n],
        "turbo" => vec![0x1b, n],
        "lan" => vec![0x1a, n],
        "led" => vec![0x25, n],
        "sleep" => [&[0x29], &(i.n as u32 * 60_000).to_le_bytes()[..3]].concat(),
        BUTTONS => table::AIR.reports(i)?.concat(),
        _ => return invalid("unknown setting"),
    };
    send(d, false, &b)?;
    send(d, false, &[9])
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    if v == RivalPro {
        return Ok(pro(d));
    }
    let st = match v {
        Mute(_) => None,
        Aerox9(_) => Some(stages(d, v)?),
        _ => stages(d, v).ok(),
    };
    let hz = st.as_ref().and_then(|_| match v {
        Rival3Wireless => plain(d, &[0x97], 1, |r| r[0] < 4).ok().map(|r| r[0]),
        _ => ask(d, 0xab, 0, 2).ok().map(|r| r[1]),
    });
    let mut s = vec![known(rate(&HZ), hz.and_then(|h| HZ.get(h as usize).copied()))];
    if let Some(st) = &st {
        let n = st.codes.len() as u8;
        s.push(with(span("stages", STAGES, "Number of stages", 1, 5, 1, ""), n));
        s.push(with(nth("dpi_stage", STAGES, "Active stage", n), st.active + 1));
        for (i, c) in st.codes.iter().enumerate() {
            s.push(known(stage(i, 100, 18000, 100), DPIS.iter().position(|d| d == c).map(|p| (p + 1) * 100)));
        }
    } else {
        let (min, max, step) = match v {
            Mute(Mute { codes: Codes::Core(_), .. }) => (200, 8500, 100),
            Mute(Mute { codes: Codes::Fine, .. }) => (50, 18000, 50),
            _ => (100, 18000, 100),
        };
        s.push(Setting { help: HELP, ..span("dpi", PERFORMANCE, "DPI", min, max, step, "") });
    }
    if let Aerox9(_) = v {
        s.push(table::AEROX_9.setting(Some(pages(d)?.iter().map(table::code).collect())));
    }
    s.extend(blind(v).map(|t| t.setting(None)));
    match v {
        Aerox9(radio) => s.extend(lights::read(lights::Variant::AeroxWireless(radio, true))),
        Rival3Wireless => s.extend(lights::read(lights::Variant::Rival3Wireless)),
        RivalPro => {}
        Air(lamps, ..) | Mute(Mute { lamps, .. }) => match lamps {
            Lamps::Other(l) => s.extend(lights::read(l)),
            Lamps::Sensei => s.extend(steelseries::read(d, steelseries::Variant::V2(None))?.into_iter().filter(|s| s.group == LIGHT)),
            Lamps::Own(zones, .., bright) => s.extend(light_settings(zones, &[OFF, STATIC], bright)),
        },
    }
    match v {
        Aerox9(radio) | Air(_, radio, _) => {
            let now = st.and_then(|_| ask(d, 0xa9, 0, 5).ok()).map(|r| u32::from_le_bytes([r[1], r[2], r[3], r[4]])).filter(|ms| ms % 60_000 == 0 && *ms <= 1_200_000);
            s.push(sleep(now.map(|ms| (ms / 60_000) as u16), true));
            let p = ask(d, if radio { 0xd2 } else { 0x92 }, 0, 2).map_or(0, |r| r[1]);
            s.push(battery(if matches!(p & 127, 1..=21) { ((p & 127) - 1) * 5 } else { 255 }, p > 127));
        }
        Rival3Wireless => {
            if let Ok(p) = power(d) {
                s.push(sleep(Some(word(&p, 4)).filter(|n| n % 60 == 0).map(|n| n / 60), false));
                s.push(with(unread("efficiency", "Power", "High Efficiency Mode", Kind::Toggle, "125 Hz and no light. The mouse disconnects for a few seconds when it changes."), p[0] == 1));
                if matches!(p[1], 0 | 100) {
                    s.push(with(unread("dark", LIGHT, "Lights off while moving", Kind::Toggle, ""), p[1] != 0));
                }
            }
            if let Ok(t) = plain(d, &[0x9e], 2, |r| r.iter().all(|n| (1..=100).contains(n))) {
                s.extend(DEBOUNCE.iter().zip(t).map(|(x, n)| with(span(x.0, PERFORMANCE, x.1, 1, 100, 1, "ms"), n)));
            }
            s.push(charge(d));
        }
        Mute(m) if m.battery => s.push(charge(d)),
        Mute(_) | RivalPro => {}
    }
    Ok(s)
}

fn code_of(n: u16) -> u8 {
    DPIS[(n / 100).clamp(1, 180) as usize - 1]
}

/// The battery alone, asked as in `read`, after what says there that the mouse is awake. Empty if there is nothing to save.
pub(super) fn battery_only(d: &Dev, v: Variant, last: &[Setting]) -> Result<Vec<Setting>> {
    if !last.iter().any(|s| s.id == "stages") {
        return Ok(vec![]);
    }
    match (v, stages(d, v)) {
        (_, Ok(_)) => {}
        (Aerox9(_), Err(e)) => return Err(e),
        // The others still show what they do not need to be told.
        _ => return Ok(vec![]),
    }
    let (Aerox9(radio) | Air(_, radio, _)) = v else { return Ok(vec![charge(d)]) };
    let p = ask(d, if radio { 0xd2 } else { 0x92 }, 0, 2).map_or(0, |r| r[1]);
    Ok(vec![battery(if matches!(p & 127, 1..=21) { ((p & 127) - 1) * 5 } else { 255 }, p > 127)])
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    if v == RivalPro {
        return set_pro(d, id, i);
    }
    let radio = matches!(v, Aerox9(true) | Air(_, true, _));
    let n = i.n as u8;
    let save = match v {
        Rival3Wireless => &[9],
        Mute(m) => m.save,
        _ => &[0x11, 0][..],
    };
    match (id, v) {
        ("rate", _) => {
            let Some(r) = HZ.iter().position(|h| *h == i.n) else { return invalid("unknown rate") };
            let (cmd, fast) = match v {
                Rival3Wireless => (&[0x17][..], 0),
                Mute(m) => (m.rate, m.fast),
                _ => (&[0x2b][..], 0),
            };
            send(d, radio, &[cmd, &[r as u8 + fast]].concat())?;
        }
        ("sleep" | "efficiency" | "dark", Rival3Wireless) => {
            let mut p = power(d)?;
            match id {
                "sleep" => p[4..].copy_from_slice(&(i.n * 60).to_le_bytes()),
                "dark" => p[1] = n * 100,
                _ => p[0] = n,
            }
            send(d, false, &[&[0x2b], &p[..]].concat())?;
        }
        ("sleep", _) => send(d, radio, &[&[0x29], &(i.n as u32 * 60_000).to_le_bytes()[..]].concat())?,
        ("debounce" | "debounce_up", _) => {
            let mut t = plain(d, &[0x9e], 2, |r| r.iter().all(|n| (1..=100).contains(n)))?;
            t[(id == "debounce_up") as usize] = n;
            send(d, false, &[0x1e, t[0], t[1]])?;
        }
        ("dpi", _) => {
            let m = match v {
                Mute(m) => m,
                Rival3Wireless => Mute { dpi: &[0x20], first: 1, ..AEROX_5 },
                _ => AEROX_5,
            };
            let mut b = [m.dpi, &[1, m.first]].concat();
            let (c, apart) = match m.codes {
                Codes::Air(at) => (code_of(i.n), at),
                Codes::Core(at) => (CORE[(i.n / 100).clamp(2, 85) as usize - 2], at),
                Codes::Fine => (0, 0),
            };
            if m.codes == Codes::Fine {
                b.extend((i.n / 50).to_le_bytes());
            } else {
                b.push(c);
                if apart > 0 {
                    b.resize(b.len() + apart - 1, 0);
                    b.push(c);
                }
            }
            send(d, radio, &b)?;
        }
        (BUTTONS, Aerox9(_)) => {
            let mut t = pages(d)?;
            remap(&mut [t.iter().map(table::code).collect()], i, table::LEFT)?;
            for (_, at, c) in &i.buttons {
                match t.get_mut(*at) {
                    Some(f) => f.copy_from_slice(&table::AEROX_9.field(*c)?),
                    None => return invalid("unknown button"),
                }
            }
            let mut rest = &t[..];
            for (page, n) in PAGES.into_iter().enumerate() {
                let (now, next) = rest.split_at(n);
                send(d, radio, &[&[0x2a, page as u8], now.as_flattened()].concat())?;
                rest = next;
            }
        }
        (BUTTONS, _) => {
            let Some(t) = blind(v) else { return invalid("unknown setting") };
            for r in t.reports(i)? {
                send(d, radio, &r)?;
            }
        }
        _ if id.starts_with("light") || id == "brightness" => {
            let lamps = match v {
                Aerox9(_) => Lamps::Other(lights::Variant::AeroxWireless(radio, true)),
                Rival3Wireless => Lamps::Other(lights::Variant::Rival3Wireless),
                    RivalPro => return invalid("unknown setting"),
                Air(l, ..) | Mute(Mute { lamps: l, .. }) => l,
            };
            // The others save on their own.
            match lamps {
                Lamps::Other(l) => return lights::write(d, l, id, i),
                Lamps::Sensei => return steelseries::write(d, steelseries::Variant::V2(None), id, i),
                Lamps::Own(zones, cmds, tail, bright) => d.light(zones, id, i, |zone, i, level| {
                    let color = if i.effect == "off" { [0; 3] } else { i.color };
                    send(d, radio, &[cmds[zone], &color, tail].concat())?;
                    if bright { send(d, radio, &[0x23, level]) } else { Ok(()) }
                })?,
            }
        }
        (_, Mute(_)) => return invalid("unknown setting"),
        _ => {
            let mut st = stages(d, v)?;
            match (id, place(&DPI[..st.codes.len()], id)) {
                ("dpi_stage", _) => st.active = n - 1,
                ("stages", _) => {
                    let last = st.codes[st.codes.len() - 1];
                    st.codes.resize(n as usize, last);
                    st.active = st.active.min(n - 1);
                }
                (_, Some(at)) => st.codes[at] = code_of(i.n),
                _ => return invalid("unknown setting"),
            }
            let b = if v == Rival3Wireless {
                let mut b = vec![0x20, st.codes.len() as u8, st.active + 1];
                b.extend(st.codes.iter().flat_map(|c| [*c, 0]));
                b
            } else {
                [&[0x2d, st.codes.len() as u8, st.active], &st.codes[..]].concat()
            };
            send(d, radio, &b)?;
        }
    }
    // Saves it in the mouse.
    send(d, radio, save)?;
    d.port().pause(200);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, Test, ok};

    #[derive(Clone)]
    struct Mem {
        radio: bool,
        pages: Vec<Vec<u8>>,
        dpi: Vec<u8>,
        hz: u8,
        sleep: Vec<u8>,
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        // The lights, which are not read.
        if b.len() == 64 {
            return if m.radio && b[1] & 0x40 != 0 { vec![vec![b[1]]] } else { vec![] };
        }
        assert_eq!((b[0], b.len()), (0, 65));
        let b = &b[1..];
        let mut r = vec![b[0]];
        match b[0] {
            0xaa => r.extend(&m.pages[b[1] as usize]),
            0xad => r.extend(&m.dpi),
            0xab => r.push(m.hz),
            0xa9 => r.extend(&m.sleep),
            0xd2 | 0x92 => {
                assert_eq!(b[0] == 0xd2, m.radio);
                r.push(3);
            }
            c => {
                assert_eq!(c & 0x40 != 0, m.radio);
                match c & 0xbf {
                    0x2a => {
                        let n = m.pages[b[1] as usize].len();
                        m.pages[b[1] as usize].copy_from_slice(&b[2..2 + n]);
                    }
                    0x2b => m.hz = b[1],
                    0x2d => m.dpi = b[1..7 + 2].to_vec(),
                    0x29 => m.sleep = b[1..5].to_vec(),
                    0x21 | 0x11 => {}
                    c => panic!("command {c:02x}"),
                }
                return if m.radio { vec![padded(&r, 64)] } else { vec![] };
            }
        }
        vec![padded(&r, 64)]
    }

    /// Values of rivalcfg.
    #[test]
    fn rival_pro() {
        let t = Test::new(Proto::Aerox(RivalPro), [&[0x92, 0, 80, 0, 100]]);
        let ok = |id: &str, v: Value, want: &[u8]| ok(&t, id, v, &[(&[&[0], want].concat(), 65), (&[0, 9], 65)]);
        ok("rate", json!(8000), &[0x2d, 1]);
        ok("rate", json!(125), &[0x2d, 1, 0, 6, 6]);
        ok("dpi", json!(42000), &[0x34, 1, 0, 0x10, 0xa4, 0x10, 0xa4, 3, 3]);
        ok("sleep", json!(20), &[0x29, 0x80, 0x4f, 0x12]);
        ok("debounce", json!(8), &[0x1c, 8]);
        ok("motion_sync", json!(true), &[0x18, 1]);
        ok("led", json!(2), &[0x25, 2]);
        ok("buttons", json!({"6": {"n": "00000000"}}), &[0x2a, 1, 0, 0, 0, 0, 2, 0, 0, 0, 0, 3, 0, 0, 0, 0, 4, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x31, 0, 0, 0, 0, 0x32]);
        // It only says its battery.
        crate::fuzz::contract(Sim::new((), |_, d| if d[1] == 0x92 { vec![vec![0x92, 0, 80, 0, 100]] } else { vec![] }).mouse(Proto::Aerox(RivalPro)).driver(), &[]);
        t.refuses("dpi", json!(42050), 65);
        t.refuses("sleep", json!(0), 65);
    }

    #[test]
    fn aerox9() {
        // Replies captured from a mouse.
        let field = |s: &str| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect::<Vec<_>>();
        let pages = vec![field("010000000002000000000300000000330000000034000000003000000000"), field("514200000005b60000000426000000002e000000513f0000005122000000"), field("5125000000512d00000051430000005140000000002400000051e0e13f003100000000320000000000000000")[..40].to_vec()];
        for radio in [false, true] {
            let mem = Mem { radio, pages: pages.clone(), dpi: vec![5, 4, 4, 9, 0x0d, 0x1b, 0x28], hz: 0, sleep: vec![0xe0, 0x93, 4, 0] };
            let mut m = Sim::new(mem, answer).mouse(Proto::Aerox(Aerox9(radio)));
            for (id, v) in [("rate", json!(1000)), ("stages", json!(5)), ("dpi_stage", json!(5)), ("dpi_1", json!(400)), ("dpi_5", json!(3400))] {
                assert_eq!(m.val(id), v, "{id}");
            }
            assert_eq!((m.val("battery"), m.val("sleep")), (json!("10 %"), json!(5)));
            let b = m.val(BUTTONS);
            // Printed numbers 3, 6, 9, 12 and 10.
            assert_eq!(["7", "8", "9", "10", "18"].map(|k| b[k]["n"].clone()), ["51000042", "05000000", "04000000", "00000000", "5100033f"]);
            let sent = m.set(BUTTONS, json!({"10": {"n": "51000041"}})).unwrap();
            let sent: Vec<_> = sent.iter().filter(|s| s[1] < 0x80).collect();
            let flag = if radio { 0x40 } else { 0 };
            assert_eq!((sent.len(), sent[0][1], sent[1][1..3].to_vec(), sent[1][18..23].to_vec(), sent[3][1]), (4, 0x2a | flag, vec![0x2a | flag, 1], vec![0x51, 0x41, 0, 0, 0], 0x11 | flag));
            // The rest keeps even the leftovers.
            m.sim.edit(|m| assert_eq!((&m.pages[0], m.pages[1][5..15].to_vec()), (&pages[0], pages[1][5..15].to_vec())));
            for v in ["51000741", "51000100", "61000001"] {
                assert!(m.set(BUTTONS, json!({"10": {"n": v}})).is_err(), "{v}");
            }
            assert!(m.set(BUTTONS, json!({"1": {"n": "00000000"}})).is_err());
            m.set("stages", json!(2)).unwrap();
            assert_eq!((m.val("dpi_stage"), m.has("dpi_3")), (json!(2), false));
            m.round(&["light_front", "light_middle", "light_rear", "light_click", "brightness"]);
        }
    }

    #[test]
    fn wireless_family() {
        for radio in [false, true] {
            let mem = Mem { radio, pages: vec![], dpi: vec![2, 1, 9, 18], hz: 1, sleep: vec![0; 4] };
            let mut m = Sim::new(mem, answer).mouse(Proto::Aerox(prime(radio)));
            assert_eq!((m.val("rate"), m.val("dpi_2"), m.val("sleep"), m.val(BUTTONS), m.has("dpi")), (json!(500), json!(1600), json!(0), Value::Null, false));
            m.sim.edit(|m| m.pages = vec![vec![0; 29]; 3]);
            m.round(&["light"]);
            m.set("light", json!({"effect": "static", "colors": ["#010203"]})).unwrap();
            let mut m = Sim::new((), |_, _| vec![]).mouse(Proto::Aerox(prime(radio)));
            assert!(m.has("dpi") && !m.has("dpi_1") && m.val("rate") == Value::Null);
        }
    }

    #[derive(Clone)]
    struct Rival {
        dpi: Vec<u8>,
        hz: u8,
        power: Vec<u8>,
        debounce: Vec<u8>,
    }

    fn rival(m: &mut Rival, b: &[u8]) -> Vec<Vec<u8>> {
        // The lights.
        if b.len() == 64 {
            return vec![];
        }
        let b = &b[1..];
        let r = match b[0] {
            0xa0 => m.dpi.clone(),
            0x97 => vec![m.hz],
            0xab => m.power.clone(),
            0x9e => m.debounce.clone(),
            0xaa => vec![47, 0, 0],
            0x19 | 0x1a => return vec![],
            0x20 => { m.dpi = b[1..13].to_vec(); return vec![]; }
            0x17 => { m.hz = b[1]; return vec![]; }
            0x2b => { m.power = b[1..7].to_vec(); return vec![]; }
            0x1e => { m.debounce = b[1..3].to_vec(); return vec![]; }
            9 => return vec![],
            c => panic!("command {c:02x}"),
        };
        vec![padded(&r, 64)]
    }

    #[test]
    fn rival3_wireless() {
        // From a mouse with firmware 1.04.
        let state = Rival { dpi: vec![5, 2, 4, 0, 6, 0, 0x10, 0, 0x20, 0, 0x30, 0], hz: 2, power: vec![0, 0, 0x58, 2, 0x84, 3], debounce: vec![6, 20] };
        let mut m = Sim::new(state, rival).mouse(Proto::Aerox(Rival3Wireless));
        for (id, v) in [("rate", json!(250)), ("dpi_stage", json!(2)), ("dpi_1", json!(400)), ("dpi_3", json!(1400)), ("sleep", json!(15)), ("debounce", json!(6)), ("debounce_up", json!(20)), ("battery", json!("47 %"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        m.set("sleep", json!(5)).unwrap();
        m.sim.edit(|m| assert_eq!(m.power, [0, 0, 0x58, 2, 0x2c, 1]));
        m.set("dark", json!(true)).unwrap();
        m.set("efficiency", json!(true)).unwrap();
        m.sim.edit(|m| assert_eq!(m.power, [1, 100, 0x58, 2, 0x2c, 1]));
        m.set("stages", json!(2)).unwrap();
        m.sim.edit(|m| assert_eq!(m.dpi, [2, 2, 4, 0, 6, 0, 0, 0, 0, 0, 0, 0]));
        m.round(&["light_front", "light_middle", "light_rear", "brightness"]);
    }

    #[test]
    fn write_only() {
        for (v, id, value, sent) in [
            (MUTE_RIVAL_3, "dpi", json!(800), [&[0, 0x0b, 0, 1, 1, 18][..], &[0, 9, 0]]),
            (MUTE_RIVAL_3, "rate", json!(500), [&[0, 4, 0, 2], &[0, 9, 0]]),
            (MUTE_AEROX_3, "dpi", json!(8500), [&[0, 0x2d, 1, 1, 197], &[0, 0x11, 0]]),
            (MUTE_RIVAL_5, "dpi", json!(18000), [&[0, 0x2d, 1, 0, 214], &[0, 0x11, 0]]),
            (MUTE_RIVAL_3_GEN2, "dpi", json!(200), [&[0, 0x34, 1, 0, 4, 4], &[0, 0x11, 0]]),
            (MUTE_RIVAL_3_WIRELESS_GEN2, "dpi", json!(800), [&[0, 0x2c, 1, 1, 9, 0, 0, 0, 0, 9], &[0, 9]]),
            (MUTE_RIVAL_3_WIRELESS_GEN2, "rate", json!(125), [&[0, 0x17, 3], &[0, 9]]),
            (MUTE_PRIME, "dpi", json!(18000), [&[0, 0x61, 1, 0, 0x68, 1], &[0, 0x59]]),
            (MUTE_PRIME, "light", json!({"effect": "static", "colors": ["#010203"]}), [&[0, 0x62, 1, 1, 2, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff], &[0, 0x59]]),
            (MUTE_PRIME_MINI, "light", json!({"effect": "off", "colors": []}), [&[0, 0x21, 0, 0, 0, 0], &[0, 0x11, 0]]),
            (MUTE_SENSEI_TEN, "dpi", json!(50), [&[0, 0x55, 0, 1, 1, 1, 0], &[0, 0x59, 0]]),
        ] {
            ok(&Test::new(Proto::Aerox(v), []), id, value, &sent.map(|b| (b, 65)));
        }
        let t = Test::new(Proto::Aerox(MUTE_RIVAL_3_GEN2), []);
        ok(&t, "light_middle", json!({"effect": "static", "colors": ["#010203"]}), &[(&[0, 0x21, 2, 0, 0, 0, 1, 2, 3], 65), (&[0, 0x23, 100], 65), (&[0, 0x11, 0], 65)]);
    }
}
