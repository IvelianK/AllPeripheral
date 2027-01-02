// SPDX-FileCopyrightText: 2022-2024 LeadSun
// SPDX-FileCopyrightText: 2023-2026 Nikola Jurkovic
// SPDX-FileCopyrightText: 2023-2026 Andrew Rabert
// SPDX-FileCopyrightText: 2025-2026 dkbednarczyk and madr contributors
// SPDX-FileCopyrightText: 2026 okms
// SPDX-FileCopyrightText: 2026 Packerlschupfer
// SPDX-FileCopyrightText: 2026 Mert Cobanov
// SPDX-FileCopyrightText: 2026 Alexandre Willame
// SPDX-FileCopyrightText: 2026 Hyperlight Tray contributors
// SPDX-FileCopyrightText: 2026 Alexeyev Vitaly
// SPDX-FileCopyrightText: 2026 AJ199 Driver Contributors
// SPDX-FileCopyrightText: 2026 Vela contributors
// SPDX-FileCopyrightText: 2026 Reinazhard
// SPDX-FileCopyrightText: 2026 cyberphantom52
// SPDX-FileCopyrightText: 2026 Holger Milz
// SPDX-FileCopyrightText: 2026 Emlynix s.r.o.
// SPDX-FileCopyrightText: 2026 Ricardo Hipp
// SPDX-FileCopyrightText: 2026 Felipe Rojas Saavedra
// SPDX-FileCopyrightText: 2026 Acid-hastam
// SPDX-FileCopyrightText: 2026 Mateus Andrade
// SPDX-FileCopyrightText: 2025 darthsoup
// SPDX-FileCopyrightText: 2026 shum-elli
// SPDX-FileCopyrightText: 2026 Sphaela
// SPDX-FileCopyrightText: 2026 liaman-li
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT AND Apache-2.0
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Mice with a Compx receiver: Pulsar, Lamzu, VXE, ATK, Attack Shark and many more brands. Settings live in a memory where each value carries its checksum.

use super::*;
use crate::{macros::{Event, Macro, Repeat}, usages};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub struct Variant {
    /// Who answers on the other side, when the USB id does not tell.
    pub id: Id,
    /// Uses `feature` reports instead of output reports.
    pub feature: bool,
    /// Report number it answers with.
    pub reply: u8,
    pub conf: Option<Conf>,
}

#[derive(Clone, Copy)]
pub enum Id {
    Any,
    /// Exact brand and model.
    Exact(u8, u8),
    /// ATK and VXE: the brand and model that answer tell the sensor, and with it the format of the DPI.
    Atk,
    /// Any mouse of the family. Some only answer the battery.
    Common,
    /// The model that answers is in the table, which tells its DPI. Any other, as in `Common`.
    Listed,
    /// Settings depend on the model that answers.
    AttackShark,
    /// The mouse says how fast its connection is.
    Connection,
    /// Several brands with the same Areson receiver.
    Areson,
    /// Ignores reads until these two words arrive, and answers only while it is polled.
    Locked([[u8; 4]; 2]),
}

#[derive(Clone, Copy)]
pub struct Conf {
    pub dpi: Dpi,
    /// Maximum rate of the cable or the receiver.
    pub hz: u16,
    pub stages: u8,
    pub fields: &'static [Field],
    pub buttons: Buttons,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Buttons {
    None,
    /// Corsair Sabre: only which click it is, or none.
    Mouse,
    /// Where it stores keys is not known.
    Clicks,
    Keys,
    Macros,
    /// Areson: macro names in UTF-16.
    WideMacros,
}

/// How each stage is stored.
#[derive(Clone, Copy)]
pub enum Dpi {
    /// In steps of 50, and of 100 above 30000.
    Steps(u16),
    /// In steps of 50 up to this maximum.
    Fifties(u16),
    /// Steps of 50 up to 10000 and of 100 up to this maximum.
    Halves(u16),
    /// Steps of 10 up to `fine`, of 50 up to `mid` and of 100 up to `max`.
    Mixed { fine: u16, mid: u16, min: u16, max: u16, step: u16 },
    /// Steps of one, in another memory area.
    Wide { max: u16, step: u16 },
    /// PAW3335 sensor: steps of 100, each with its number.
    Listed,
    /// It depends on the sensor, which is not known: the stages are not shown.
    Unknown,
}

#[derive(Clone, Copy)]
pub struct Field {
    pub id: &'static str,
    group: &'static str,
    label: &'static str,
    /// The same value goes to all of them; the last one rules.
    at: &'static [u16],
    what: What,
}

#[derive(Clone, Copy)]
enum What {
    Flag,
    /// Minimum, maximum, scale and unit.
    Num(u16, u16, u16, &'static str),
    Pick(&'static [(u8, &'static str)]),
    /// Light with its own switch at another address.
    Gated(u16),
    /// Receiver setting: it has a command instead of an address.
    LongRange,
    /// Record with effect, color, speed and brightness.
    Body,
}

const fn field(id: &'static str, group: &'static str, label: &'static str, at: &'static [u16], what: What) -> Field {
    Field { id, group, label, at, what }
}
const POWER: &str = "Power";
const MOTION: Field = field("motion_sync", PERFORMANCE, "Motion Sync", &[0xab], What::Flag);
const ANGLE: Field = field("angle_snap", PERFORMANCE, "Angle snapping", &[0xaf], What::Flag);
const RIPPLE: Field = field("ripple", PERFORMANCE, "Ripple control", &[0xb1], What::Flag);
const fn debounce(max: u16) -> Field {
    field("debounce", PERFORMANCE, "Debounce time", &[0xa9], What::Num(0, max, 1, "ms"))
}
const PAW3950: Dpi = Dpi::Mixed { fine: 10000, mid: 30000, min: 10, max: 42000, step: 10 };
/// Brand, model and format.
const SENSORS: [(u8, u8, Dpi); 11] = [
    (1, 3, PAW3950),
    (1, 8, PAW3950),
    (2, 39, Dpi::Steps(36000)),
    (2, 83, Dpi::Steps(30000)),
    (2, 27, Dpi::Steps(30000)),
    (2, 84, Dpi::Steps(18000)),
    (2, 85, Dpi::Steps(26000)),
    (2, 87, PAW3950),
    (2, 99, Dpi::Steps(18000)),
    (2, 115, PAW3950),
    (23, 5, Dpi::Steps(26000)),
];
/// Numbers of the PAW3335, from 100 to 16000.
#[rustfmt::skip]
const PAW3335: [u8; 160] = [
    0x00, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x10, 0x11, 0x12, 0x13, 0x14, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1d, 0x1e, 0x1f, 0x20, 0x21, 0x23, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x2c, 0x2d, 0x2e, 0x2f,
    0x30, 0x32, 0x33, 0x34, 0x35, 0x36, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x44, 0x45, 0x46, 0x47, 0x48, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e, 0x50, 0x51, 0x52, 0x53, 0x54, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x5c, 0x5d, 0x5e, 0x5f,
    0x60, 0x62, 0x63, 0x64, 0x65, 0x66, 0x68, 0x69, 0x6a, 0x6b, 0x6c, 0x6e, 0x6f, 0x70, 0x71, 0x72, 0x74, 0x75, 0x76, 0x77, 0x78, 0x7a, 0x7b, 0x7c, 0x7d, 0x7e, 0x80, 0x81, 0x82, 0x83, 0x84, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x8c, 0x8d, 0x8e, 0x8f,
    0x90, 0x92, 0x93, 0x94, 0x95, 0x96, 0x98, 0x99, 0x9a, 0x9b, 0x9c, 0x9e, 0x9f, 0xa0, 0xa1, 0xa2, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xb0, 0xb1, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xbb, 0xbc, 0xbd,
];
const DEBOUNCES: Field = field("debounce", PERFORMANCE, "Debounce time", &[0xa9], What::Pick(&[(0, "0 ms"), (1, "1 ms"), (2, "2 ms"), (4, "4 ms"), (8, "8 ms"), (15, "15 ms"), (20, "20 ms")]));
const fn lod(list: &'static [(u8, &'static str)]) -> Field {
    field("lod", PERFORMANCE, "Lift-off distance", &[0x0a], What::Pick(list))
}
const LOD: Field = lod(&[(1, "1 mm"), (2, "2 mm")]);
const LOD_LOW: Field = lod(&[(3, "0.7 mm"), (1, "1 mm"), (2, "2 mm")]);
const LOD_FINE: Field = lod(&[(1, "0.7 mm"), (2, "0.8 mm"), (3, "0.9 mm"), (4, "1 mm"), (5, "1.1 mm"), (6, "1.2 mm"), (7, "1.3 mm"), (8, "1.4 mm"), (9, "1.5 mm"), (10, "1.6 mm"), (11, "1.7 mm")]);
const LOD_3955: Field = lod(&[(1, "0.7 mm"), (2, "0.9 mm"), (3, "1.2 mm"), (4, "1.4 mm"), (5, "1.6 mm")]);
const SLEEP: &str = "Sleep when idle after";
const fn sleep(at: &'static [u16], max: u16) -> Field {
    field("sleep", POWER, SLEEP, at, What::Num(10, max, 10, "s"))
}
const SLEEPS: Field = field("sleep", POWER, SLEEP, &[0xad, 0xb7], What::Pick(&[(3, "30 s"), (6, "1 min"), (12, "2 min"), (18, "3 min"), (30, "5 min"), (120, "20 min"), (150, "25 min"), (180, "30 min")]));
const LEDS: &[(u8, &str)] = &[(0, "Off"), (1, "Static"), (2, "Breathing")];
const LED: Field = field("led", LIGHT, "DPI light", &[0x4c], What::Pick(LEDS));
const LED_GATED: Field = field("led", LIGHT, "DPI light", &[0x4c], What::Gated(0x52));
const BRIGHT: Field = field("led_brightness", LIGHT, "DPI light brightness", &[0x4e], What::Num(0, 255, 1, ""));
const LED_SPEED: Field = field("led_speed", LIGHT, "Breathing speed", &[0x50], What::Num(1, 5, 1, ""));
const TURBO: Field = field("turbo", PERFORMANCE, "Turbo mode", &[0xb5], What::Flag);
const SENSOR: Field = field("sensor", PERFORMANCE, "Sensor mode", &[0xb9], What::Pick(&[(0, "Low power"), (1, "High performance")]));

/// Models that say who they are: brand, model, name and DPI. The DPI is the sensor or `maximum:stages`.
const MODELS: &str = include_str!("compx.tsv");
fn model(r: &[u8]) -> Option<(&'static str, &'static str)> {
    MODELS.lines().find_map(|l| {
        let [cid, mid, name, dpi] = l.split('\t').collect::<Vec<_>>()[..] else { return None };
        (cid.parse() == Ok(r[0]) && mid.parse() == Ok(r[1])).then_some((name, dpi))
    })
}
const XS1: Dpi = Dpi::Mixed { fine: 10000, mid: 30000, min: 10, max: 32000, step: 10 };
/// What is known of each sensor.
fn listed(dpi: &str) -> Option<Conf> {
    Some(match dpi {
        "xs1" => Conf { dpi: XS1, hz: 1000, stages: 6, fields: CRAZY_FIELDS, buttons: Buttons::Keys },
        "3950" => Conf { dpi: Dpi::Steps(32000), hz: 1000, stages: 6, fields: CRAZY_FIELDS, buttons: Buttons::Keys },
        "3955" => Conf { dpi: Dpi::Wide { max: 42000, step: 10 }, hz: 1000, stages: 6, fields: PAW3955_FIELDS, buttons: Buttons::Keys },
        _ => {
            let (max, stages) = dpi.split_once(':')?;
            Conf { dpi: Dpi::Steps(max.parse().ok()?), hz: 1000, stages: stages.parse().ok()?, fields: DAREU_FIELDS, buttons: Buttons::Keys }
        }
    })
}

const PULSAR_FIELDS: &[Field] = &[LOD, debounce(30), MOTION, ANGLE, RIPPLE, sleep(&[0xb7], 600), LED_GATED, BRIGHT, LED_SPEED];
const CRAZY_FIELDS: &[Field] = &[LOD_LOW, debounce(20), MOTION, ANGLE, RIPPLE, TURBO, sleep(&[0xad, 0xb7], 1800), LED_GATED, BRIGHT, LED_SPEED];
const NOCTUA_FIELDS: &[Field] = &[
    LOD_FINE, debounce(20), MOTION, ANGLE, RIPPLE, TURBO, sleep(&[0xad, 0xb7], 1800),
    field("fan", PERFORMANCE, "Cooling fan", &[0xe7], What::Pick(&[(0, "Off"), (1, "1"), (2, "2"), (3, "3"), (4, "4")])),
    field("low_power", POWER, "Low power below", &[0xd7], What::Num(0, 100, 1, "%")),
];
const PAW3955_FIELDS: &[Field] = &[LOD_FINE, debounce(20), MOTION, ANGLE, RIPPLE, TURBO, sleep(&[0xad, 0xb7], 1800)];
const DAREU_FIELDS: &[Field] = &[LOD, debounce(30), MOTION, ANGLE, RIPPLE, HYPERLIGHT_FIELDS[6], sleep(&[0xb7], 2550)];
const LAMZU_FIELDS: &[Field] = &[
    LOD, debounce(15), MOTION, ANGLE, RIPPLE, field("turbo", PERFORMANCE, "Maximum performance", &[0xb5], What::Flag), SENSOR, LED_GATED, BRIGHT, LED_SPEED,
];
const MADR_FIELDS: &[Field] = &[DEBOUNCES, SLEEPS, field("sensor", PERFORMANCE, "Sensor mode", &[0xb9], What::Pick(&[(0, "Basic"), (1, "Competitive"), (2, "Max")]))];
const VXE_FIELDS: &[Field] = &[LOD, DEBOUNCES, MOTION, ANGLE, RIPPLE, SLEEPS, LED_GATED, BRIGHT, LED_SPEED];
const X1_FIELDS: &[Field] = &[DEBOUNCES, MOTION, ANGLE, RIPPLE, SLEEPS, MADR_FIELDS[2], LED_GATED, BRIGHT, LED_SPEED];
/// What every brand keeps in the same place.
const COMMON_FIELDS: &[Field] = &[debounce(15), MOTION, ANGLE, RIPPLE, LED_GATED, BRIGHT, LED_SPEED];
const F2_FIELDS: &[Field] = &[DEBOUNCES, MOTION, ANGLE, RIPPLE, SLEEPS];
const A9_FIELDS: &[Field] = &[LOD_FINE, DEBOUNCES, MOTION, ANGLE, RIPPLE, SLEEPS];
const EGG_FIELDS: &[Field] = &[LOD, ANGLE, RIPPLE];
const HYPERLIGHT_FIELDS: &[Field] = &[
    LOD, debounce(20), MOTION, ANGLE, RIPPLE, SENSOR, field("auto_sleep", POWER, "Sleep when idle", &[0xb5], What::Flag), sleep(&[0xb7], 1800),
    field("long_range", POWER, "Long-range mode", &[0], What::LongRange), LED, BRIGHT, LED_SPEED,
];
const HELIOS_FIELDS: &[Field] = &[LOD, debounce(20), MOTION, ANGLE, RIPPLE, SENSOR, LED, BRIGHT, LED_SPEED];
const RUKH_FIELDS: &[Field] = &[LOD_LOW, debounce(20), MOTION, ANGLE, RIPPLE, SENSOR, sleep(&[0xad], 1800), LED, BRIGHT, LED_SPEED];
const ARESON_FIELDS: &[Field] = &[
    LOD, debounce(20), ANGLE, RIPPLE, sleep(&[0xad], 1800), LED, BRIGHT, LED_SPEED,
    field("light", LIGHT, "Effect", &[0xa0], What::Body), field("light_still", LIGHT, "Lights off while moving", &[0xb3], What::Flag),
];
const M711_FIELDS: &[Field] = &[LED, BRIGHT, LED_SPEED, ARESON_FIELDS[8]];
/// Its only light is the one that shows the DPI.
const AJ199_FIELDS: &[Field] = &[LOD, debounce(20), ANGLE, RIPPLE, sleep(&[0xad], 1800), LED, BRIGHT, LED_SPEED];
const HYPACE_FIELDS: &[Field] = &[
    LOD_LOW, debounce(15), MOTION, ANGLE, RIPPLE, LAMZU_FIELDS[5], field("turbo_time", PERFORMANCE, "Maximum performance lasts", &[0xb7], What::Pick(TIMES)),
    field("sleep", POWER, SLEEP, &[0xad], What::Pick(TIMES)), field("long_range", POWER, "Long-range mode", &[0], What::LongRange),
];
const TIMES: &[(u8, &str)] = &[(1, "10 s"), (3, "30 s"), (6, "1 min"), (12, "2 min"), (30, "5 min"), (60, "10 min"), (90, "15 min")];
const SABRE_FIELDS: &[Field] = &[
    lod(&[(0, "Low"), (3, "Medium"), (4, "High")]), MOTION, ANGLE, RIPPLE,
    field("sleep", POWER, SLEEP, &[0xad], What::Pick(&[(6, "1 min"), (18, "3 min"), (30, "5 min"), (60, "10 min"), (120, "20 min"), (180, "30 min"), (240, "40 min")])),
];
const SHARK_3950: &[Field] = &[LOD_LOW, debounce(15), MOTION, ANGLE, RIPPLE, sleep(&[0xad], 900), LED, BRIGHT];
const SHARK_V8: &[Field] = &[LOD_LOW, debounce(15), MOTION, ANGLE, RIPPLE, SENSOR, sleep(&[0xad], 900), LED, BRIGHT];
const SHARK_3955: &[Field] = &[LOD_3955, debounce(15), MOTION, ANGLE, RIPPLE, sleep(&[0xad], 900), LED, BRIGHT];

const fn whole(conf: Conf) -> Variant {
    Variant { id: Id::Any, feature: false, reply: 8, conf: Some(conf) }
}
/// Receivers that many models share.
pub const COMMON: Variant = Variant { id: Id::Common, ..whole(Conf { dpi: Dpi::Unknown, hz: 1000, stages: 8, fields: COMMON_FIELDS, buttons: Buttons::Clicks }) };
pub const ATK: Variant = Variant { id: Id::Common, ..x1(1000) };
/// Redragon M711 Pro and M901P-KS. Past the fifth button, each has its own order.
pub const M711_PRO: Variant = Variant { feature: true, reply: 9, ..whole(Conf { dpi: Dpi::Listed, hz: 1000, stages: 8, fields: M711_FIELDS, buttons: Buttons::Macros }) };
/// Only the battery can be read.
pub const BATTERY: Variant = Variant { id: Id::Any, feature: false, reply: 8, conf: None };
pub const fn pulsar(hz: u16) -> Variant {
    whole(Conf { dpi: Dpi::Steps(26000), hz, stages: 4, fields: PULSAR_FIELDS, buttons: Buttons::Keys })
}
pub const fn crazylight(hz: u16) -> Variant {
    whole(Conf { dpi: Dpi::Mixed { fine: 10240, mid: 25600, min: 10, max: 32000, step: 10 }, hz, stages: 6, fields: CRAZY_FIELDS, buttons: Buttons::Keys })
}
pub const NOCTUA: Variant = whole(Conf { dpi: Dpi::Wide { max: 42000, step: 10 }, hz: 8000, stages: 6, fields: NOCTUA_FIELDS, buttons: Buttons::Keys });
/// Receivers and cables that several models share.
pub const PULSAR: Variant = Variant { id: Id::Listed, ..COMMON };
/// It was offered before the models were known: those missing from the table keep what it had.
pub const PULSAR_8K: Variant = Variant { id: Id::Listed, ..crazylight(8000) };
pub const DAREU: Variant = Variant { id: Id::Listed, ..whole(Conf { dpi: Dpi::Unknown, hz: 1000, stages: 7, fields: DAREU_FIELDS, buttons: Buttons::Keys }) };
pub const fn dareu(dpi: Dpi, hz: u16, stages: u8) -> Variant {
    whole(Conf { dpi, hz, stages, fields: DAREU_FIELDS, buttons: Buttons::Keys })
}
pub const fn lamzu(hz: u16) -> Variant {
    whole(Conf { dpi: Dpi::Steps(26000), hz, stages: 8, fields: LAMZU_FIELDS, buttons: Buttons::Macros })
}
pub const MAD_R: Variant = Variant { feature: true, ..whole(Conf { dpi: Dpi::Steps(30000), hz: 8000, stages: 8, fields: MADR_FIELDS, buttons: Buttons::None }) };
/// VXE R1 and ATK mice from its time.
pub const VXE: Variant = Variant { id: Id::Atk, ..whole(Conf { dpi: Dpi::Unknown, hz: 1000, stages: 8, fields: VXE_FIELDS, buttons: Buttons::Macros }) };
pub const fn x1(hz: u16) -> Variant {
    Variant { id: Id::Atk, ..whole(Conf { dpi: Dpi::Unknown, hz, stages: 8, fields: X1_FIELDS, buttons: Buttons::Macros }) }
}
pub const VGN_F2: Variant = whole(Conf { dpi: Dpi::Steps(26000), hz: 8000, stages: 8, fields: F2_FIELDS, buttons: Buttons::Clicks });
pub const A9_ULTRA: Variant = Variant {
    id: Id::Exact(2, 87),
    feature: true,
    reply: 8,
    conf: Some(Conf { dpi: Dpi::Mixed { fine: 10000, mid: 30000, min: 50, max: 26000, step: 50 }, hz: 8000, stages: 8, fields: A9_FIELDS, buttons: Buttons::None }),
};
pub const ATTACK_SHARK: Variant = Variant { id: Id::AttackShark, feature: false, reply: 8, conf: None };
/// Corsair Sabre v2 Pro.
pub const SABRE: Variant = whole(Conf { dpi: Dpi::Fifties(33000), hz: 8000, stages: 5, fields: SABRE_FIELDS, buttons: Buttons::Mouse });
/// Endgame Gear "we" series.
pub const EGG_WE: Variant = Variant { feature: true, reply: 9, ..whole(Conf { dpi: Dpi::Halves(19000), hz: 1000, stages: 4, fields: EGG_FIELDS, buttons: Buttons::None }) };

pub const fn hyperlight(hz: u16) -> Variant {
    whole(Conf { dpi: Dpi::Steps(12800), hz, stages: 8, fields: HYPERLIGHT_FIELDS, buttons: Buttons::Clicks })
}
pub const fn helios(hz: u16) -> Variant {
    let conf = Conf { dpi: Dpi::Steps(32000), hz, stages: 8, fields: HELIOS_FIELDS, buttons: Buttons::Keys };
    Variant { id: Id::Locked([[0x28, 0x43, 0x48, 0x69], [0x35, 0x35, 0x69, 0x66]]), feature: true, ..whole(conf) }
}
pub const RUKH: Variant = whole(Conf { dpi: Dpi::Steps(30000), hz: 2000, stages: 8, fields: RUKH_FIELDS, buttons: Buttons::Keys });
pub const HYPACE: Variant = Variant { id: Id::Connection, ..whole(Conf { dpi: Dpi::Steps(40000), hz: 8000, stages: 8, fields: HYPACE_FIELDS, buttons: Buttons::Macros }) };
pub const ARESON: Variant = Variant { id: Id::Areson, feature: true, reply: 9, conf: None };

/// A value and its checksum always add up to this.
const SUM: u8 = 0x55;

fn rest(b: &[u8]) -> u8 {
    b.iter().fold(SUM, |s, x| s.wrapping_sub(*x))
}

/// A whole record with its checksum.
fn valid(b: &[u8]) -> bool {
    rest(b) == 0
}

impl Dpi {
    /// Where a stage starts and how much it takes.
    fn place(self, i: usize) -> (u16, usize) {
        match self {
            Dpi::Wide { .. } => (0x1b00 + 6 * i as u16, 6),
            _ => (0x0c + 4 * i as u16, 4),
        }
    }

    fn setting(self, i: usize) -> Setting {
        match self {
            Dpi::Steps(max) | Dpi::Fifties(max) | Dpi::Halves(max) => stage(i, 50, max, 50),
            Dpi::Mixed { min, max, step, .. } => stage(i, min, max, step),
            Dpi::Wide { max, step } => stage(i, 50, max, step),
            Dpi::Listed => stage(i, 100, 16000, 100),
            Dpi::Unknown => stage(i, 0, 0, 1),
        }
    }

    /// `None` if the record is not of this type.
    fn decode(self, b: &[u8]) -> Option<u32> {
        if matches!(self, Dpi::Unknown) || !valid(b) {
            return None;
        }
        if let Dpi::Wide { .. } = self {
            return (b[4] == 0).then(|| word(b, 0) as u32 + 1);
        }
        if let Dpi::Listed = self {
            return (b[2] == 0).then(|| (PAW3335.partition_point(|n| *n < b[0]).min(159) as u32 + 1) * 100);
        }
        let n = b[0] as u32 | (b[2] as u32 >> 2 & 3) << 8;
        match (self, b[2] & 3) {
            (_, 0) => Some((n + 1) * if let Dpi::Mixed { .. } = self { 10 } else { 50 }),
            (Dpi::Halves(_), 1 | 2) => Some((n + 1) * 100),
            (Dpi::Steps(max), 1) if max > 30000 => Some((n + 1) * 100),
            (Dpi::Mixed { .. }, 1) => Some((n + 1) * 20),
            (Dpi::Mixed { .. }, 2) => Some((n + 201) * 50),
            (Dpi::Mixed { .. }, _) => Some((n + 201) * 100),
            _ => None,
        }
    }

    /// With split axes, the vertical one stays as it was. In a record that cannot be read it is not known.
    fn split(self, now: &[u8], new: &mut [u8]) {
        if self.decode(now).is_none() {
            return;
        }
        if let Dpi::Wide { .. } = self {
            if now[..2] != now[2..4] {
                new[2..4].copy_from_slice(&now[2..4]);
            }
        } else if now[0] != now[1] || now[2] & 15 != now[2] >> 4 {
            new[1] = now[1];
            new[2] = new[2] & 15 | now[2] & 0xf0;
        }
    }

    fn fit(self, dpi: u16) -> u16 {
        match self {
            Dpi::Halves(_) if dpi > 10000 => round(dpi, 100),
            Dpi::Steps(_) if dpi > 30000 => round(dpi, 100),
            Dpi::Mixed { fine, .. } if dpi <= fine => dpi,
            Dpi::Mixed { mid, .. } => round(dpi, if dpi <= mid { 50 } else { 100 }),
            _ => dpi,
        }
    }

    /// The same value on both axes, fitted to what its range allows.
    fn encode(self, dpi: u16) -> Vec<u8> {
        let (n, mode) = match self {
            Dpi::Wide { .. } => {
                let [a, b] = (dpi.max(1) - 1).to_le_bytes();
                return vec![a, b, a, b, 0];
            }
            Dpi::Listed => {
                let n = PAW3335[(dpi as usize / 100).clamp(1, PAW3335.len()) - 1];
                return vec![n, n, 0];
            }
            Dpi::Unknown => return vec![],
            Dpi::Halves(_) if dpi > 10000 => (dpi / 100, 2),
            Dpi::Steps(_) if dpi > 30000 => (dpi / 100, 1),
            Dpi::Steps(_) | Dpi::Fifties(_) | Dpi::Halves(_) => (dpi / 50, 0),
            Dpi::Mixed { fine, .. } if dpi <= fine => (dpi / 10, 0),
            Dpi::Mixed { mid, .. } if dpi <= mid => (dpi / 50 - 200, 2),
            Dpi::Mixed { .. } => (dpi / 100 - 200, 3),
        };
        let [low, high] = n.max(1).wrapping_sub(1).to_le_bytes();
        let half = high << 2 | mode;
        vec![low, low, half << 4 | half]
    }
}

struct Memory<'a> {
    d: &'a Dev,
    v: Variant,
    seen: RefCell<BTreeMap<u16, u8>>,
    name: Cell<&'static str>,
}

impl Memory<'_> {
    fn new(d: &Dev, v: Variant) -> Memory<'_> {
        Memory { d, v, seen: RefCell::default(), name: Cell::default() }
    }

    fn ask(&self, cmd: u8, at: u16, len: usize, data: &[u8]) -> Result<Vec<u8>> {
        let [high, low] = at.to_be_bytes();
        let mut b = padded(&[&[8, cmd, 0, high, low, len as u8], data].concat(), 16);
        b.push(rest(&b));
        self.d.io.drain(0)?;
        if self.v.feature { self.d.set(&b, 17)? } else { self.d.io.send(&b, 17)? }
        if let Id::Locked(_) = self.v.id {
            self.d.port().pause(10);
            let mut poll = padded(&[8, 3], 16);
            poll.push(rest(&poll));
            self.d.set(&poll, 17)?;
        }
        // Movements and responses requested by other programs arrive on the same queue.
        let ours = |r: &[u8]| r.len() >= 17 && r[..2] == [self.v.reply, cmd] && valid(&r[..17]) && (!matches!(cmd, 7 | 8) || r[3..5] == b[3..5]);
        let r = self.d.io.receive(1000, ours)?;
        // The receiver answers something else on behalf of a sleeping mouse.
        if r[2] == 0 { Ok(r) } else { Err(Error::Offline) }
    }

    fn fetch(&self, at: u16, len: usize) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let n = (len - out.len()).min(10);
            let r = self.ask(8, at + out.len() as u16, n, &[])?;
            if (r[5] as usize) < n {
                return rejected("incomplete response");
            }
            out.extend_from_slice(&r[6..6 + n]);
        }
        Ok(out)
    }

    /// Ten at a time, which is what fits in each response.
    fn get(&self, at: u16, len: usize) -> Result<Vec<u8>> {
        for a in at..at + len as u16 {
            if !self.seen.borrow().contains_key(&a) {
                let b = self.fetch(a, 10)?;
                self.seen.borrow_mut().extend((a..).zip(b));
            }
        }
        Ok((at..at + len as u16).map(|a| self.seen.borrow()[&a]).collect())
    }

    /// A single value, if its checksum matches.
    fn value(&self, at: u16) -> Result<Option<u8>> {
        let b = self.get(at, 2)?;
        Ok(valid(&b).then_some(b[0]))
    }

    /// Writes and checks that it was stored.
    fn store(&self, at: u16, data: &[u8]) -> Result<()> {
        self.put(at, &[data, &[rest(data)]].concat())
    }

    fn put(&self, at: u16, b: &[u8]) -> Result<()> {
        for (i, part) in b.chunks(10).enumerate() {
            match self.ask(7, at + 10 * i as u16, part.len(), part) {
                Ok(_) | Err(Error::Offline) => {}
                Err(e) => return Err(e),
            }
        }
        if self.fetch(at, b.len())? == b { Ok(()) } else { rejected("the mouse did not store the change") }
    }

    /// Changes a record that already exists.
    fn change(&self, at: u16, data: &[u8]) -> Result<()> {
        if !valid(&self.fetch(at, data.len() + 1)?) {
            return rejected("the memory does not hold that setting there");
        }
        self.store(at, data)
    }

    fn battery(&self) -> Result<Setting> {
        let r = self.ask(4, 0, 0, &[])?;
        // Those two count in tenths.
        let level = if matches!(self.v.conf, Some(Conf { dpi: Dpi::Listed, .. })) && r[6] <= 10 { r[6] * 10 } else { r[6] };
        Ok(battery(level, r[7] == 1))
    }
}

pub(super) fn battery(level: u8, charging: bool) -> Setting {
    info("battery", "Battery", if level > 100 { "Unknown".into() } else { format!("{level} %{}", if charging { ", charging" } else { "" }) })
}

/// Maximum rate of the connection.
fn speed(r: &[u8]) -> Option<u16> {
    match r[12] {
        0 | 2 => Some(1000),
        4 => Some(2000),
        1 => Some(4000),
        3 | 5 => Some(8000),
        _ => None,
    }
}

/// What the mouse on the other side supports.
fn conf(m: &Memory, v: Variant) -> Result<Option<Conf>> {
    Ok(match v.id {
        Id::Any => v.conf,
        Id::Exact(cid, mid) => {
            let r = m.ask(0x10, 0, 0, &[])?;
            v.conf.filter(|_| r[6..8] == [cid, mid])
        }
        Id::Atk | Id::Common => {
            let common = matches!(v.id, Id::Common);
            if common && m.get(0, 2).is_err() {
                return Ok(None);
            }
            let ident = m.ask(0x10, 0, 0, &[]).ok();
            if let Some((name, _)) = ident.as_ref().and_then(|r| model(&r[6..8])) {
                m.name.set(name);
            }
            let known = ident.and_then(|r| SENSORS.iter().find(|a| r[6..8] == [a.0, a.1]));
            let hz = common.then(|| m.ask(1, 0, 8, &[0x5f, 0x5f, 0x32, 0x5d]).ok().and_then(|r| speed(&r))).flatten();
            v.conf.map(|c| Conf { dpi: known.map_or(c.dpi, |a| a.2), hz: hz.unwrap_or(c.hz), ..c })
        }
        Id::Listed => {
            if m.get(0, 2).is_err() {
                return Ok(None);
            }
            let Ok(r) = m.ask(1, 0, 8, &[0x5f, 0x5f, 0x32, 0x5d]) else { return Ok(v.conf) };
            let known = model(&r[10..12]);
            m.name.set(known.map_or("", |k| k.0));
            known.and_then(|k| listed(k.1)).or(v.conf).map(|c| Conf { hz: speed(&r).unwrap_or(c.hz), ..c })
        }
        Id::AttackShark => {
            let r = m.ask(1, 0, 8, &[0x5f, 0x5f, 0x32, 0x5d])?;
            let Some(hz) = speed(&r) else { return Ok(None) };
            let (dpi, fields) = match (r[10], r[11]) {
                (124, 3 | 5) => (Dpi::Steps(30000), SHARK_V8),
                (124, 1 | 2 | 4 | 10..=12 | 18) => (Dpi::Steps(30000), SHARK_3950),
                (124, 13..=17 | 19..=23) => (Dpi::Wide { max: 42000, step: 50 }, SHARK_3955),
                _ => return Ok(None),
            };
            Some(Conf { dpi, hz, stages: 6, fields, buttons: Buttons::Macros })
        }
        Id::Connection => {
            let hz = speed(&m.ask(1, 0, 8, &[0x5f, 0x5f, 0x32, 0x5d])?).unwrap_or(1000);
            v.conf.map(|c| Conf { hz, ..c })
        }
        Id::Areson => {
            let aj199 = matches!(m.ask(1, 0, 8, &[0x5f, 0x5f, 0x32, 0x5d]), Ok(r) if r[10..12] == [0x40, 1]);
            // Above 10000 the format depends on the sensor.
            let (dpi, fields) = if aj199 { (Dpi::Steps(26000), AJ199_FIELDS) } else { (Dpi::Halves(10000), ARESON_FIELDS) };
            Some(Conf { dpi, hz: 1000, stages: 8, fields, buttons: Buttons::WideMacros })
        }
        Id::Locked(words) => {
            for w in words {
                m.ask(1, 0, 8, &w)?;
                m.ask(2, 0, 1, &[1])?;
            }
            v.conf
        }
    })
}

/// Rate and its code.
const RATES: [(u16, u8); 7] = [(125, 8), (250, 4), (500, 2), (1000, 1), (2000, 0x10), (4000, 0x20), (8000, 0x40)];

const BUTTONS_AT: u16 = 0x60;
const KEYS_AT: u16 = 0x100;
const SLOTS: [&str; 6] = ["Left", "Right", "Wheel", "Back", "Forward", "DPI button"];
const LEFT: u32 = 0x0001_0100;
const COMBO: &str = "0005";
/// Function and two data bytes. Media keys carry a leading 1 that is not sent to the mouse.
const ACTIONS: [Act; 21] = [
    (LEFT, "Left click"), (0x0001_0200, "Right click"), (0x0001_0400, "Middle click"), (0x0001_0800, "Back"), (0x0001_1000, "Forward"), (0x0002_0100, "Cycle DPI"), (0x0002_0200, "DPI up"), (0x0002_0300, "DPI down"),
    (0x000b_0100, "Scroll up"), (0x000b_0200, "Scroll down"), (0x0003_0100, "Scroll left"), (0x0003_0200, "Scroll right"), (0x0007_0000, "Cycle polling rate"), (MEDIA | 0xcd, "Play/pause"),
    (MEDIA | 0xb5, "Next track"), (MEDIA | 0xb6, "Previous track"), (MEDIA | 0xb7, "Stop"), (MEDIA | 0xe2, "Mute"), (MEDIA | 0xe9, "Volume up"), (MEDIA | 0xea, "Volume down"), (0, "Disabled"),
];
/// The ones every brand shares.
const CLICKS: [u32; 9] = [LEFT, 0x0001_0200, 0x0001_0400, 0x0001_0800, 0x0001_1000, 0x0002_0100, 0x0002_0200, 0x0002_0300, 0];
const MEDIA: u32 = 0x0105_0000;
/// Marks a button whose function cannot be described.
const OTHER: u32 = 0xff00_0000;

fn combo(code: u32) -> Vec<(u8, u16)> {
    let [kind, _, mods, key] = code.to_be_bytes();
    if kind == 1 {
        return vec![(2, code as u16)];
    }
    let mut e: Vec<(u8, u16)> = (0..8).map(|b| 1u8 << b).filter(|b| mods & b != 0).map(|b| (0, b as u16)).collect();
    if key != 0 {
        e.push((1, key as u16));
    }
    e
}

/// Pressed in order and released in reverse.
fn keys_record(code: u32) -> Vec<u8> {
    let e = combo(code);
    let one = |flag: u8, (kind, v): &(u8, u16)| [flag | kind, *v as u8, (v >> 8) as u8];
    let mut b = vec![2 * e.len() as u8];
    b.extend(e.iter().flat_map(|e| one(0x80, e)));
    b.extend(e.iter().rev().flat_map(|e| one(0x40, e)));
    b
}

fn button(m: &Memory, i: usize) -> Result<Option<u32>> {
    let b = m.get(BUTTONS_AT + 4 * i as u16, 4)?;
    if !valid(&b) {
        return Ok(None);
    }
    let code = u32::from_be_bytes([0, b[0], b[1], b[2]]);
    if b[0] != 5 {
        return Ok(Some(code));
    }
    let r = m.get(KEYS_AT + 32 * i as u16, 32)?;
    let n = r[0] as usize;
    if !(2..=6).contains(&n) || n % 2 == 1 || !valid(&r[..3 * n + 2]) {
        return Ok(Some(OTHER | code));
    }
    let mut read = 0x0005_0000;
    for e in r[1..].as_chunks::<3>().0.iter().take(n / 2) {
        match *e {
            [0x80, m, 0] => read |= (m as u32) << 8,
            [0x81, k, 0] => read |= k as u32,
            [0x82, a, b] => read = MEDIA | word(&[a, b], 0) as u32,
            _ => return Ok(Some(OTHER | code)),
        }
    }
    // A combination in another order would not be the same when written back.
    Ok(Some(if keys_record(read) == r[..3 * n + 1] { read } else { OTHER | code }))
}

fn codes(m: &Memory) -> Result<Option<Vec<u32>>> {
    // Lofree has no DPI button.
    let n = if matches!(m.v.id, Id::Connection) || matches!(m.v.conf, Some(Conf { dpi: Dpi::Listed | Dpi::Fifties(_), .. })) { 5 } else { SLOTS.len() };
    (0..n).map(|i| button(m, i)).collect()
}

const EFFECTS: [(EffectOpt, u8); 7] = [
    (OFF, 4), (STATIC, 2), (BREATHING, 1), (SPECTRUM, 3), (fx("rainbow", "Rainbow", 0, true, false), 0), (fx("wave_color", "Tide, one color", 1, true, false), 5), (fx("breathing_rgb", "Color breathing", 0, true, false), 7),
];
const BRIGHTS: [u8; 10] = [0x19, 0x32, 0x4b, 0x64, 0x7d, 0x96, 0xaf, 0xc8, 0xe1, 0xff];

/// Slowest to fastest.
fn speeds(mode: u8) -> [u8; 3] {
    if mode == 0 { [9, 5, 1] } else { [0xff, 0xaa, 0x28] }
}

/// Position of the closest value.
fn closest(list: &[u8], n: u8) -> usize {
    (0..list.len()).min_by_key(|i| list[*i].abs_diff(n)).unwrap_or(0)
}

fn body(m: &Memory, at: u16) -> Result<Vec<Setting>> {
    let b = m.get(at, 7)?;
    let Some((e, mode)) = EFFECTS.iter().find(|e| e.1 == b[0]).filter(|_| valid(&b)) else { return Ok(vec![]) };
    let options: Vec<_> = EFFECTS.iter().map(|e| e.0.clone()).collect();
    let now = json!({"effect": e.value, "colors": vec![hex(&b[1..4]); e.colors as usize], "speed": closest(&speeds(*mode), b[4]) + 1});
    let bright = if b[5] == 0 { 0 } else { closest(&BRIGHTS, b[5]) as u16 * 10 + 10 };
    Ok(vec![with(effect("light", "Effect", &options), now), with(span("brightness", LIGHT, "Brightness", 0, 100, 10, "%"), bright)])
}

const COLORS_AT: u16 = 0x2c;

const MACROS_AT: u16 = 0x300;
const MACRO_EVENTS: usize = 70;
/// End of the space of a macro, free with fewer events: what its button did before.
const BEFORE: u16 = 0x17c;
/// The others want the whole macro at once and in order, so there it goes after the name.
const BEFORE_NARROW: u16 = 27;
/// The three clicks take no macro.
const FIXED: usize = 3;
const FACTORY: [[u8; 3]; 3] = [[1, 8, 0], [1, 0x10, 0], [2, 1, 0]];

fn macro_at(slot: usize) -> u16 {
    MACROS_AT + 0x180 * slot as u16
}

/// Name, and events with their count in front.
fn macro_encode(m: &Macro, wide: bool) -> Result<(Vec<u8>, Vec<u8>)> {
    let name: Vec<u8> = if wide { m.name.encode_utf16().flat_map(u16::to_le_bytes).collect() } else { m.name.as_bytes().to_vec() };
    if name.len() > if wide { 30 } else { 26 } {
        return invalid(if wide { "the name does not fit in the mouse: 15 letters" } else { "the name does not fit in the mouse: 26 letters" });
    }
    let mut b = vec![0];
    for e in &m.events {
        let one = |down: bool, kind: u8, code: u8| [if down { 0x80 } else { 0x40 } | kind, code, 0, 0, 0];
        let key = |down, k: u8| match k {
            0xe0..=0xe7 => Ok(one(down, 0, 1 << (k - 0xe0))),
            4..=0x65 => Ok(one(down, 1, k)),
            _ => invalid("this mouse's macros do not support that key"),
        };
        b.extend(match *e {
            Event::Down { key: k } => key(true, k)?,
            Event::Up { key: k } => key(false, k)?,
            Event::Press { button } => one(true, 4, 1 << (button - 1)),
            Event::Release { button } => one(false, 4, 1 << (button - 1)),
            // The delay is stored in the previous event.
            Event::Wait { ms } => {
                let n = b.len();
                if n == 1 || b[n - 2..] != [0, 0] || ms > u16::MAX as u32 {
                    return invalid("a delay must follow a key event and last less than 65 seconds");
                }
                b[n - 2..].copy_from_slice(&(ms as u16).to_be_bytes());
                continue;
            }
            Event::Wheel { .. } => return invalid("this mouse's macros only support keys and buttons"),
        });
    }
    let n = b.len() / 5;
    if n >= MACRO_EVENTS {
        return invalid("the macro does not fit in the mouse");
    }
    b[0] = n as u8;
    Ok((padded(&[&[name.len() as u8], &name[..]].concat(), 31), b))
}

/// `None` if it holds something that could not be written back.
fn macro_decode(id: u8, repeat: Repeat, wide: bool, b: &[u8]) -> Option<Macro> {
    let name = b[..31].get(1..1 + b[0] as usize)?;
    let units: Vec<u16> = name.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let name = if wide { String::from_utf16_lossy(&units) } else { String::from_utf8_lossy(name).into() }.trim().to_string();
    let mut events = Vec::new();
    for e in b[32..].as_chunks::<5>().0.iter().take(b[31] as usize) {
        let down = e[0] & 0xc0 == 0x80;
        if e[2] != 0 || !matches!(e[0] & 0xc0, 0x40 | 0x80) {
            return None;
        }
        let bit = e[1].is_power_of_two().then(|| e[1].trailing_zeros() as u8);
        events.push(match (e[0] & 0x3f, bit) {
            (0, Some(n)) if down => Event::Down { key: 0xe0 + n },
            (0, Some(n)) => Event::Up { key: 0xe0 + n },
            (1, _) if down => Event::Down { key: e[1] },
            (1, _) => Event::Up { key: e[1] },
            (4, Some(n @ 0..5)) if down => Event::Press { button: n + 1 },
            (4, Some(n @ 0..5)) => Event::Release { button: n + 1 },
            _ => return None,
        });
        if e[3..] != [0, 0] {
            events.push(Event::Wait { ms: u16::from_be_bytes([e[3], e[4]]) as u32 });
        }
    }
    Some(Macro { id, name: if name.is_empty() { format!("Macro {id}") } else { name }, repeat, events })
}

/// Times it runs, or a special code.
fn repeat_of(code: u32) -> Repeat {
    match code as u8 {
        0xfe => Repeat::Held,
        0xfd => Repeat::Toggle,
        _ => Repeat::Once,
    }
}

/// Macros of the buttons that trigger them. One that does not read correctly is not listed, nor touched.
fn macros_of(m: &Memory, now: &[u32], wide: bool) -> Result<Vec<Macro>> {
    let mut out = vec![];
    for i in (FIXED..now.len()).filter(|i| now[*i] >> 8 == 0x600 | *i as u32) {
        let at = macro_at(i);
        let n = m.get(at + 31, 1)?[0] as usize;
        if n == 0 || n > MACRO_EVENTS {
            continue;
        }
        let b = m.get(at, 33 + 5 * n)?;
        if valid(&b[31..]) {
            out.extend(macro_decode((i - FIXED + 1) as u8, repeat_of(now[i]), wide, &b).filter(|m| macros::valid(m).is_ok()));
        }
    }
    Ok(out)
}

fn write_macros(m: &Memory, want: &[Macro], wide: bool) -> Result<()> {
    let Some(codes) = codes(m)? else { return rejected("the memory does not hold the buttons there") };
    let now = macros_of(m, &codes, wide)?;
    let at = |id: u8| id as usize - 1 + FIXED;
    let new: Vec<_> = want.iter().filter(|w| !now.contains(w)).map(|w| Ok((at(w.id), w.repeat, macro_encode(w, wide)?))).collect::<Result<_>>()?;
    let lost = |i: usize| codes[i] >> 16 == 6 && !now.iter().any(|n| at(n.id) == i);
    // Its own program does not offer it.
    if matches!(m.v.id, Id::Connection) && new.iter().any(|n| n.1 == Repeat::Toggle) {
        return invalid("this mouse repeats a macro only while the button is held");
    }
    if new.iter().any(|(i, ..)| lost(*i)) {
        return invalid("that button has a macro that does not read correctly and could not be restored");
    }
    let old = if wide { BEFORE } else { BEFORE_NARROW };
    for (i, repeat, (mut head, events)) in new {
        let had = codes[i] >> 16 == 6;
        if wide {
            if !had {
                m.store(macro_at(i) + old, &m.get(BUTTONS_AT + 4 * i as u16, 3)?)?;
            }
            m.put(macro_at(i), &head)?;
            m.store(macro_at(i) + 31, &events)?;
        } else {
            let from = if had { macro_at(i) + old } else { BUTTONS_AT + 4 * i as u16 };
            head[old as usize..].copy_from_slice(&m.get(from, 4)?);
            m.put(macro_at(i), &[&head[..], &events, &[rest(&events)]].concat())?;
        }
        // Another number of times is kept.
        let mode = match repeat {
            r if had && r == repeat_of(codes[i]) => codes[i] as u8,
            Repeat::Once => 1,
            Repeat::Held => 0xfe,
            Repeat::Toggle => 0xfd,
        };
        m.change(BUTTONS_AT + 4 * i as u16, &[6, i as u8, mode])?;
    }
    for gone in now.iter().filter(|n| want.iter().all(|w| w.id != n.id)) {
        let i = at(gone.id);
        let before = m.get(macro_at(i) + old, 4)?;
        let ours = (!wide || (m.get(macro_at(i) + 31, 1)?[0] as usize) < MACRO_EVENTS) && valid(&before) && before[0] != 6;
        m.change(BUTTONS_AT + 4 * i as u16, if ours { &before[..3] } else { &FACTORY[i - FIXED] })?;
    }
    Ok(())
}

fn describe(f: &Field, m: &Memory) -> Result<Vec<Setting>> {
    let Some(&at) = f.at.last() else { return Ok(vec![]) };
    if let What::Body = f.what {
        return body(m, at);
    }
    if let What::LongRange = f.what {
        // It belongs to the receiver: the cable does not answer.
        return Ok(m.ask(0x17, 0, 0, &[]).ok().filter(|r| r[6] < 2).map(|r| with(unread(f.id, f.group, f.label, Kind::Toggle, ""), r[6] == 1)).into_iter().collect());
    }
    let Some(raw) = m.value(at)? else { return Ok(vec![]) };
    let s = |kind| unread(f.id, f.group, f.label, kind, "");
    let list = |l: &[(u8, &str)]| s(Kind::Choice { options: l.iter().map(|o| opt(o.0, o.1)).collect() });
    Ok(vec![match f.what {
        What::Flag => known(s(Kind::Toggle), match raw { 0 => json!(false), 1 => json!(true), _ => Value::Null }),
        What::Num(min, max, scale, unit) => known(span(f.id, f.group, f.label, min, max, scale, unit), raw as u16 * scale),
        What::Pick(l) => known(list(l), raw),
        What::Gated(gate) => match m.value(gate)? {
            Some(0) => with(list(LEDS), 0),
            Some(_) => known(list(LEDS), raw),
            None => return Ok(vec![]),
        },
        What::LongRange | What::Body => return Ok(vec![]),
    }])
}

/// `max` is the highest value offered, which tells the sensors apart when the USB id does not.
pub(super) fn fit(v: Variant, max: f64, dpi: u16) -> u16 {
    let sensor = |f: Dpi| matches!(f, Dpi::Steps(m) | Dpi::Mixed { max: m, .. } if m as f64 == max);
    let format = match v.id {
        Id::Atk | Id::Common => SENSORS.iter().map(|a| a.2).find(|f| sensor(*f)),
        // The other format with that maximum rounds the same above 10000 and has wider steps below.
        Id::Listed => Some(XS1).filter(|f| sensor(*f)),
        _ => v.conf.map(|c| c.dpi),
    };
    format.map_or(dpi, |f| f.fit(dpi))
}

pub(super) fn read(d: &Dev, v: Variant) -> Result<Vec<Setting>> {
    let m = Memory::new(d, v);
    let Some(c) = conf(&m, v)? else { return Ok(vec![m.battery()?]) };
    let mut s = vec![];
    if !m.name.get().is_empty() {
        s.push(info("model", "Model", m.name.get()));
    }
    if let Some(code) = m.value(0)? {
        let hz: Vec<u16> = RATES.iter().map(|r| r.0).filter(|r| *r <= c.hz && (*r >= 1000 || !matches!(c.dpi, Dpi::Fifties(_)))).collect();
        // The stored rate may belong to a faster receiver.
        let now = RATES.iter().find(|r| r.1 == code).map_or(0, |r| r.0.min(c.hz));
        s.push(known(rate(&hz), now));
    }
    if let (Some(n), Some(active)) = (m.value(2)?.filter(|n| (1..=c.stages).contains(n)), m.value(4)?) {
        s.push(known(span("stages", STAGES, "Number of stages", 1, c.stages as u16, 1, ""), n));
        s.push(known(nth("dpi_stage", STAGES, "Active stage", n), active as u16 + 1));
        for i in 0..n as usize {
            let (at, len) = c.dpi.place(i);
            if let Some(now) = c.dpi.decode(&m.get(at, len)?) {
                s.push(known(c.dpi.setting(i), now));
            }
            if c.fields.iter().any(|f| f.id == "led") {
                let rgb = m.get(COLORS_AT + 4 * i as u16, 4)?;
                if valid(&rgb) {
                    s.push(stage_color(i, [rgb[0], rgb[1], rgb[2]]));
                }
            }
        }
    }
    for f in c.fields {
        s.extend(describe(f, &m)?);
    }
    if c.buttons != Buttons::None && let Some(now) = codes(&m)? {
        let keys = !matches!(c.buttons, Buttons::Clicks | Buttons::Mouse);
        let mut o = actions(&ACTIONS);
        if keys {
            o.extend(key_actions(5));
        } else {
            o.retain(|a| CLICKS.iter().any(|n| a.value == text(*n) && (c.buttons == Buttons::Clicks || matches!(n >> 16, 0 | 1))));
        }
        if matches!(c.buttons, Buttons::Macros | Buttons::WideMacros) {
            let help = if now.len() == SLOTS.len() {
                "Macro 1 replaces the function of Back, macro 2 that of Forward and macro 3 that of the DPI button. Saved in the mouse, unencrypted: do not record passwords. Many online games ban macros."
            } else {
                "Macro 1 replaces the function of Back and macro 2 that of Forward. Saved in the mouse, unencrypted: do not record passwords. Many online games ban macros."
            };
            let kind = Kind::Macros { keys: usages::all(), max: (now.len() - FIXED) as u8, repeat: true, taken: vec![] };
            s.push(with(unread("macros", "Macros", "Profile macros", kind, help), json!(macros_of(&m, &now, c.buttons == Buttons::WideMacros)?)));
        }
        s.push(buttons(&SLOTS[..now.len()], o, ALONE, if keys { COMBO } else { NO_COMBO }, &[now]));
    }
    if s.is_empty() {
        return rejected("the memory does not have the expected format");
    }
    // That command is not documented on Endgame Gear mice.
    if v.reply == 8
        && let Ok(r) = m.ask(0x0e, 0, 0, &[])
        && r[6] < 4
    {
        s.insert(0, profile(4, r[6] + 1));
    }
    s.push(m.battery().unwrap_or_else(|_| battery(255, false)));
    Ok(s)
}

/// The battery alone, asked as in `read`, after what says there that the mouse is awake. Empty if there is nothing to save.
pub(super) fn charge(d: &Dev, v: Variant, last: &[Setting]) -> Result<Vec<Setting>> {
    // Those with a lock want its words first, and without a rate it was not known what the mouse is.
    if matches!(v.id, Id::Locked(_)) || !last.iter().any(|s| s.id == "rate") {
        return Ok(vec![]);
    }
    let m = Memory::new(d, v);
    match m.get(0, 1) {
        // Without its memory, `read` still shows the battery of those.
        Err(_) if matches!(v.id, Id::Common | Id::Listed) => return Ok(vec![]),
        r => drop(r?),
    }
    let mut s = vec![];
    if last.iter().any(|s| s.id == "profile") {
        let Ok(r) = m.ask(0x0e, 0, 0, &[]) else { return Ok(vec![]) };
        s.push(profile(4, r[6].saturating_add(1)));
    }
    let Ok(level) = m.battery() else { return Ok(vec![]) };
    s.push(level);
    Ok(s)
}

pub(super) fn write(d: &Dev, v: Variant, id: &str, i: &Input) -> Result<()> {
    let m = Memory::new(d, v);
    let Some(c) = conf(&m, v)? else { return invalid("unknown setting") };
    match id {
        "profile" => return m.ask(0x0f, 0, 1, &[i.n as u8 - 1]).map(drop),
        "rate" => {
            let Some(r) = RATES.iter().find(|r| r.0 == i.n) else { return invalid("unknown rate") };
            let stored = m.value(0)?.and_then(|n| RATES.iter().find(|r| r.1 == n)).map_or(0, |r| r.0);
            // Already at this connection's maximum; lowering the stored value would show on the other one.
            return if i.n == c.hz && stored > c.hz { Ok(()) } else { m.change(0, &[r.1]) };
        }
        "stages" => {
            // One that was never written takes the last good one.
            let used = m.value(2)?.unwrap_or(0).min(c.stages) as usize;
            let record = |i| {
                let (at, len) = c.dpi.place(i);
                m.get(at, len)
            };
            for new in used..i.n as usize {
                if !valid(&record(new)?) {
                    for old in (0..used).rev() {
                        let b = record(old)?;
                        if valid(&b) {
                            m.put(c.dpi.place(new).0, &b)?;
                            break;
                        }
                    }
                }
            }
            // The active one must still exist.
            if m.value(4)?.is_some_and(|a| a as u16 >= i.n) {
                m.change(4, &[i.n as u8 - 1])?;
            }
            return m.change(2, &[i.n as u8]);
        }
        "macros" => return write_macros(&m, &i.macros, c.buttons == Buttons::WideMacros),
        "light" | "brightness" => {
            let mut b = m.fetch(0xa0, 7)?;
            if !valid(&b) {
                return rejected("the memory does not hold that setting there");
            }
            if id == "brightness" {
                b[5] = if i.n == 0 { 0 } else { BRIGHTS[(i.n as usize - 1) / 10] };
            } else {
                let Some((e, mode)) = EFFECTS.iter().find(|e| e.0.value == i.effect) else { return invalid("unknown effect") };
                b[0] = *mode;
                if e.colors > 0 {
                    b[1..4].copy_from_slice(&i.color);
                }
                if e.speed {
                    b[4] = pace(i, speeds(*mode));
                }
            }
            return m.change(0xa0, &b[..6]);
        }
        "dpi_stage" => return m.change(4, &[i.n as u8 - 1]),
        BUTTONS => {
            let Some(now) = codes(&m)? else { return rejected("the memory does not hold the buttons there") };
            let order = remap(&mut [now], i, LEFT)?;
            if i.buttons.iter().any(|(_, _, code)| (code >> 16) as u8 == 5 && combo(*code).len() > 3) {
                return invalid("only two modifiers and one key fit");
            }
            for (_, at, code) in &order {
                let [_, kind, a, b] = code.to_be_bytes();
                let slot = BUTTONS_AT + 4 * *at as u16;
                if kind == 5 {
                    m.store(KEYS_AT + 32 * *at as u16, &keys_record(*code))?;
                    m.change(slot, &[5, 0, 0])?;
                } else {
                    m.change(slot, &[kind, a, b])?;
                }
            }
            return Ok(());
        }
        _ => {}
    }
    if let Some(n) = place(&DPI, id).filter(|_| !matches!(c.dpi, Dpi::Unknown)) {
        let ((at, len), mut new) = (c.dpi.place(n), c.dpi.encode(i.n));
        c.dpi.split(&m.get(at, len)?, &mut new);
        return m.change(at, &new);
    }
    if let Some(n) = place(&COLORS, id) {
        return m.change(COLORS_AT + 4 * n as u16, &i.color);
    }
    let Some(f) = c.fields.iter().find(|f| f.id == id) else { return invalid("unknown setting") };
    let raw = match f.what {
        What::LongRange => return m.ask(0x16, 0, 10, &[i.n as u8]).map(drop),
        What::Num(_, _, scale, _) => i.n / scale,
        What::Gated(gate) if i.n == 0 => return m.change(gate, &[0]),
        What::Gated(gate) => {
            m.change(gate, &[1])?;
            i.n
        }
        _ => i.n,
    };
    // The sensor ignores its time without this switch, which other brands use for something else.
    if f.at.len() == 2 && c.fields.iter().all(|f| f.at != [0xb5]) && m.value(0xb5)? == Some(0) {
        m.change(0xb5, &[1])?;
    }
    f.at.iter().try_for_each(|at| m.change(*at, &[raw as u8]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mice::tests::{Sim, SimMouse};

    #[derive(Clone, Default)]
    struct Mem {
        map: BTreeMap<u16, u8>,
        ident: (u8, u8, u8),
        profile: u8,
        asleep: bool,
        /// Says yes but does not store.
        stuck: bool,
    }

    impl Mem {
        fn put(&mut self, at: u16, data: &[u8]) {
            self.map.extend((at..).zip([data, &[rest(data)]].concat()));
        }
    }

    fn frame(b: &[u8]) -> Vec<u8> {
        let mut b = padded(b, 16);
        b.push(rest(&b));
        b
    }

    fn answer(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        assert!(b.len() == 17 && b[0] == 8 && valid(b), "{b:02x?}");
        let (at, n) = (u16::from_be_bytes([b[3], b[4]]), b[5] as usize);
        if m.asleep {
            return vec![frame(&[8, b[1], 1])];
        }
        let r = match b[1] {
            1 => frame(&[8, 1, 0, 0, 0, 8, 1, 2, 3, 4, m.ident.0, m.ident.1, m.ident.2]),
            4 => frame(&[8, 4, 0, 0, 0, 2, 90, 1]),
            7 => {
                if !m.stuck {
                    m.map.extend((at..).zip(b[6..6 + n].to_vec()));
                }
                b.to_vec()
            }
            8 => frame(&[&b[..6], &(at..at + n as u16).map(|a| m.map.get(&a).copied().unwrap_or(0xff)).collect::<Vec<_>>()[..]].concat()),
            0x0e => frame(&[8, 0x0e, 0, 0, 0, 1, m.profile]),
            0x0f => {
                m.profile = b[6];
                b.to_vec()
            }
            0x10 => frame(&[8, 0x10, 0, 0, 0, 2, m.ident.0, m.ident.1]),
            c => panic!("command {c:02x}"),
        };
        // A notice from the mouse itself and a response for another program go first.
        vec![frame(&[8, 0x0a, 0, 0, 0, 1, 5]), frame(&[8, 8, 0, 0x7f, 0xff, 1, 9]), r]
    }

    /// Values from the X2 CrazyLight capture shipped with pulsar-mouse-linux, plus the factory buttons.
    fn crazy() -> Mem {
        let mut m = Mem { profile: 2, ..Default::default() };
        for (at, v) in [(0, 0x10), (2, 4), (4, 2), (0x0a, 1), (0x4c, 1), (0x4e, 0x10), (0x50, 3), (0x52, 0), (0xa9, 0), (0xab, 1), (0xad, 6), (0xaf, 0), (0xb1, 0), (0xb5, 0), (0xb7, 6)] {
            m.put(at, &[v]);
        }
        for (i, b) in [[0x27, 0x27, 0], [0x4f, 0x4f, 0], [0x9f, 0x9f, 0], [0x3f, 0x3f, 0x44], [0x7f, 0x7f, 0x88], [0x1f, 0x1f, 0xcc]].iter().enumerate() {
            m.put(0x0c + 4 * i as u16, b);
        }
        for (i, b) in [[1, 1, 0], [1, 2, 0], [1, 4, 0], [1, 8, 0], [5, 0, 0], [2, 1, 0]].iter().enumerate() {
            m.put(0x60 + 4 * i as u16, b);
        }
        m.put(0x180, &[2, 0x82, 0xe9, 0, 0x42, 0xe9, 0]);
        m
    }

    fn mouse(v: Variant, m: Mem) -> SimMouse<Mem> {
        Sim::new(m, answer).mouse(Proto::Compx(v))
    }

    /// Memory writes only.
    #[track_caller]
    fn stores(m: &mut SimMouse<Mem>, id: &str, v: Value, want: &[&[u8]]) {
        let sent = m.set(id, v).unwrap();
        let want: Vec<_> = want.iter().map(|b| frame(&[&[8, 7, 0], *b].concat())).collect();
        assert_eq!(sent.into_iter().filter(|b| b[1] == 7).collect::<Vec<_>>(), want, "{id}");
    }

    #[test]
    fn frames() {
        // Read and write from 0xB5, according to madr.
        assert_eq!(frame(&[8, 8, 0, 0, 0xb5, 6])[16], 0x8a);
        let mut m = mouse(crazylight(1000), crazy());
        stores(&mut m, "sleep", json!(1800), &[&[0, 0xad, 2, 180, 0xa1], &[0, 0xb7, 2, 180, 0xa1]]);
        let mut atk = mouse(MAD_R, crazy());
        for on in [&[&[0, 0xb5, 2, 1, 0x54][..]][..], &[]] {
            stores(&mut atk, "sleep", json!(18), &[on, &[&[0, 0xad, 2, 18, 0x43], &[0, 0xb7, 2, 18, 0x43]]].concat());
        }
        stores(&mut m, "dpi_2", json!(12800), &[&[0, 0x10, 4, 0x37, 0x37, 0x22, 0xc5]]);
        // The vertical axis set apart stays.
        m.sim.edit(|m| m.put(0x10, &[0x4f, 0x27, 0x80]));
        stores(&mut m, "dpi_2", json!(12800), &[&[0, 0x10, 4, 0x37, 0x27, 0x82, 0x75]]);
        // A stage that was never written takes the last one.
        m.sim.edit(|m| m.map.extend((0x1c..0x24).map(|at| (at, 0xff))));
        stores(&mut m, "stages", json!(5), &[&[0, 0x1c, 4, 0x3f, 0x3f, 0x44, 0x93], &[0, 2, 2, 5, 0x50]]);
        m.sim.edit(|m| *m = crazy());
        stores(&mut m, "led", json!(2), &[&[0, 0x52, 2, 1, 0x54], &[0, 0x4c, 2, 2, 0x53]]);
        stores(&mut m, "led", json!(0), &[&[0, 0x52, 2, 0, 0x55]]);
        stores(&mut m, "dpi_stage", json!(1), &[&[0, 4, 2, 0, 0x55]]);
        // The stored rate belongs to another, faster connection, and this one is already at its maximum.
        stores(&mut m, "rate", json!(1000), &[]);
        stores(&mut m, "rate", json!(500), &[&[0, 0, 2, 2, 0x53]]);
        assert!(m.set("profile", json!(4)).unwrap().contains(&frame(&[8, 0x0f, 0, 0, 0, 1, 3])));
    }

    #[test]
    fn dpi() {
        let crazy = crazylight(8000).conf.unwrap().dpi;
        let full = |b: &[u8]| [b, &[rest(b)]].concat();
        for (b, dpi) in [([0x27, 0x27, 0], 400), ([0x4f, 0x4f, 0], 800), ([0x3f, 0x3f, 0x44], 3200), ([0x7f, 0x7f, 0x88], 6400), ([0x1f, 0x1f, 0xcc], 8000), ([0x37, 0x37, 0x22], 12800), ([0x77, 0x77, 0x22], 16000), ([0x17, 0x17, 0x66], 24000), ([0x37, 0x37, 0x66], 25600), ([0x77, 0x77, 0x33], 32000)] {
            assert_eq!((crazy.encode(dpi), crazy.decode(&full(&b))), (b.to_vec(), Some(dpi as u32)));
        }
        let shark = Dpi::Steps(30000);
        for (b, dpi) in [([7, 7, 0], 400), ([0xff, 0xff, 0], 12800), ([0x8f, 0x8f, 0x44], 20000), ([6, 6, 0x88], 25950)] {
            assert_eq!((shark.encode(dpi), shark.decode(&full(&b))), (b.to_vec(), Some(dpi as u32)));
        }
        // Another format, or a checksum that does not match.
        assert!(shark.decode(&full(&[0xa3, 0xa3, 0x55])).is_none() && shark.decode(&[7, 7, 0, 0]).is_none());
        let wide = Dpi::Wide { max: 42000, step: 50 };
        assert_eq!((wide.encode(1600), wide.decode(&full(&[0x3f, 6, 0x3f, 6, 0]))), (vec![0x3f, 6, 0x3f, 6, 0], Some(1600)));
        assert!(wide.decode(&full(&[1, 0, 1, 0, 0x11])).is_none());
        // Everything offered is stored as it was fitted, never far from what was asked.
        for d in [crazy, shark, wide, PAW3950, SENSORS[2].2, A9_ULTRA.conf.unwrap().dpi, EGG_WE.conf.unwrap().dpi, NOCTUA.conf.unwrap().dpi, Dpi::Halves(10000)] {
            let Kind::Range { min, max, step, .. } = d.setting(0).kind else { panic!() };
            for n in (min as u16..=max as u16).step_by(step as usize) {
                let near = d.fit(n);
                assert!(near.abs_diff(n) <= 50 && near as f64 <= max, "{n} {near}");
                assert_eq!(d.decode(&full(&d.encode(near))), Some(near as u32));
            }
        }
        for d in [crazy, shark, wide, A9_ULTRA.conf.unwrap().dpi] {
            for n in (50..=25600).step_by(50) {
                assert_eq!(d.decode(&full(&d.encode(n))), Some(n as u32));
            }
        }
    }

    #[test]
    fn read_values() {
        let mut m = mouse(crazylight(1000), crazy());
        for (id, v) in [("profile", json!(3)), ("rate", json!(1000)), ("dpi_stage", json!(3)), ("dpi_4", json!(3200)), ("lod", json!(1)), ("sleep", json!(60)), ("motion_sync", json!(true)), ("led", json!(0)), ("led_brightness", json!(16)), ("battery", json!("90 %, charging"))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert!(!m.has("dpi_5"));
        m.round(&["rate"]);
        for v in [pulsar(4000), lamzu(4000), MAD_R] {
            let mut mem = crazy();
            for (i, b) in [[7, 7, 0], [15, 15, 0], [31, 31, 0], [0x8f, 0x8f, 0x44]].iter().enumerate() {
                mem.put(0x0c + 4 * i as u16, b);
            }
            mem.put(0xb9, &[1]);
            let mut m = mouse(v, mem);
            assert_eq!((m.val("dpi_4"), m.val("rate")), (json!(20000), json!(2000)));
            m.round(&[]);
        }
    }

    #[test]
    fn endgame_gear() {
        // The xm2we-linux examples and its dump.
        let d = EGG_WE.conf.unwrap().dpi;
        for (b, dpi) in [([0x1f, 0x1f, 0, 0x17], 1600), ([0xc7, 0xc7, 0, 0xc7], 10000), ([0x64, 0x64, 0x22, 0x6b], 10100)] {
            assert_eq!((d.encode(dpi), d.decode(&b)), (b[..3].to_vec(), Some(dpi as u32)));
        }
        fn nine(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
            assert!(!matches!(b[1], 0x0e..=0x10));
            answer(m, b).into_iter().map(|r| frame(&[&[9], &r[1..16]].concat())).collect()
        }
        let mut mem = Mem::default();
        for (at, v) in [(0, 2), (2, 1), (4, 0), (0x0a, 1), (0xa9, 3), (0xad, 6), (0xaf, 0), (0xb1, 0)] {
            mem.put(at, &[v]);
        }
        mem.put(0x0c, &[0x1f, 0x1f, 0]);
        let mut m = Sim::new(mem, nine).mouse(Proto::Compx(EGG_WE));
        assert_eq!((m.val("dpi_1"), m.val("rate"), m.val("lod")), (json!(1600), json!(500), json!(1)));
        assert!(!m.has("profile"));
        m.round(&[]);
        stores(&mut m, "dpi_1", json!(400), &[&[0, 0x0c, 4, 7, 7, 0, 0x47]]);
    }

    #[test]
    fn keys() {
        // Records Fusion leaves for volume up and down.
        assert_eq!([0xe9, 0xea].map(|u| rest(&keys_record(MEDIA | u))), [0xbd, 0xbb]);
        assert_eq!(keys_record(0x0005_0106), [4, 0x80, 1, 0, 0x81, 6, 0, 0x41, 6, 0, 0x40, 1, 0]);
        let mut m = mouse(crazylight(1000), crazy());
        let now = m.val(BUTTONS);
        assert_eq!((&now["1"]["n"], &now["5"]["n"]), (&json!("00010100"), &json!("010500e9")));
        stores(&mut m, BUTTONS, json!({"2": {"n": "00050106"}}), &[&[1, 0x20, 10, 4, 0x80, 1, 0, 0x81, 6, 0, 0x41, 6, 0], &[1, 0x2a, 4, 0x40, 1, 0, 0xc1], &[0, 0x64, 4, 5, 0, 0, 0x50]]);
        assert_eq!(m.val(BUTTONS)["2"]["n"], "00050106");
        stores(&mut m, BUTTONS, json!({"5": {"n": "00011000"}}), &[&[0, 0x70, 4, 1, 0x10, 0, 0x44]]);
        for v in [json!({"1": {"n": "00000000"}}), json!({"3": {"n": "00050f06"}}), json!({"3": {"n": "00060000"}})] {
            assert!(m.set(BUTTONS, v).is_err());
        }
        // A macro is not overwritten: it could not be put back.
        m.sim.edit(|m| m.put(0x68, &[6, 2, 1]));
        assert!(m.set(BUTTONS, json!({"3": {"n": "00010400"}})).is_err());
    }

    #[test]
    fn per_model() {
        let ident = |c, m, l| Mem { ident: (c, m, l), ..crazy() };
        let mut m = mouse(A9_ULTRA, ident(2, 87, 0));
        assert_eq!((m.val("dpi_1"), m.val("sleep")), (json!(400), json!(6)));
        assert!(!m.has(BUTTONS));
        m.round(&[]);
        let mut m = mouse(ATTACK_SHARK, ident(124, 5, 5));
        assert!(!m.has("sensor") && m.has(BUTTONS));
        assert_eq!((m.val("rate"), m.val("dpi_1")), (json!(2000), json!(2000)));
        m.round(&[]);
        let mut mem = ident(124, 13, 1);
        (0..4).for_each(|i| mem.put(0x1b00 + 6 * i, &[0x3f, 6, 0x3f, 6, 0]));
        let mut m = mouse(ATTACK_SHARK, mem.clone());
        assert_eq!((m.val("dpi_4"), m.val("rate")), (json!(1600), json!(2000)));
        m.round(&[]);
        mem.put(0xe7, &[2]);
        mem.put(0xd7, &[20]);
        let mut m = mouse(NOCTUA, mem);
        assert_eq!((m.val("fan"), m.val("low_power")), (json!(2), json!(20)));
        m.round(&[]);
        // Another brand with the same receiver: battery only.
        for v in [ATTACK_SHARK, A9_ULTRA] {
            let mut m = mouse(v, ident(9, 5, 5));
            assert_eq!(m.all().iter().map(|s| s.id).collect::<Vec<_>>(), ["battery"]);
            assert!(m.set("rate", json!(1000)).is_err());
        }
    }

    #[test]
    fn hypace() {
        let mut mem = Mem { ident: (1, 1, 4), ..crazy() };
        mem.map.retain(|at, _| !(0x74..0x78).contains(at));
        let long = |m: &mut Mem, b: &[u8]| if b[1] == 0x17 { vec![frame(&[8, 0x17, 0, 0, 0, 1, 1])] } else { answer(m, b) };
        let mut m = Sim::new(mem, long).mouse(Proto::Compx(HYPACE));
        assert_eq!((m.val("rate"), m.val("turbo_time"), m.val("long_range")), (json!(2000), json!(6), json!(true)));
        assert!(m.set("rate", json!(4000)).is_err() && m.val(BUTTONS).as_object().unwrap().len() == 5);
        // 40000 as its source stores it.
        stores(&mut m, "dpi_1", json!(40000), &[&[0, 0x0c, 4, 0x8f, 0x8f, 0x55, 0xe2]]);
        assert_eq!((m.val("dpi_1"), m.fit("dpi_1", 30050)), (json!(40000), 30100));
        m.sim.edit(|m| m.ident.2 = 3);
        m.set("rate", json!(8000)).unwrap();
    }

    #[test]
    fn atk_sensors() {
        // Values from whisker: 0x27 as F1 Ultimate, and its doubled range.
        let mut m = mouse(VXE, Mem { ident: (1, 8, 0), ..crazy() });
        assert_eq!((m.val("dpi_1"), m.fit("dpi_1", 42000 - 30)), (json!(400), 42000));
        stores(&mut m, "dpi_1", json!(42000), &[&[0, 0x0c, 4, 0xdb, 0xdb, 0x33, 0x6c]]);
        let mut m = mouse(x1(8000), Mem { ident: (2, 39, 0), ..crazy() });
        assert_eq!((m.val("dpi_1"), m.fit("dpi_1", 30050), m.fit("dpi_1", 29950)), (json!(2000), 30100, 29950));
        stores(&mut m, "dpi_1", json!(36000), &[&[0, 0x0c, 4, 0x67, 0x67, 0x55, 0x32]]);
        m.round(&["rate"]);
        let mut m = mouse(VXE, Mem { ident: (2, 27, 0), ..crazy() });
        assert!(m.set("dpi_1", json!(30050)).is_err());
        assert!(!mouse(VXE, Mem { ident: (2, 98, 0), ..crazy() }).has("dpi_1"));
        mouse(VGN_F2, Mem { map: crazy().map.into_iter().filter(|b| !(0x18..0x1c).contains(&b.0)).collect(), ..crazy() }).round(&["rate"]);
    }

    #[test]
    fn shared_receivers() {
        let mut m = mouse(COMMON, Mem { ident: (23, 5, 4), ..crazy() });
        assert_eq!((m.val("rate"), m.val("dpi_1"), m.val("debounce")), (json!(2000), json!(2000), json!(0)));
        stores(&mut m, "dpi_1", json!(26000), &[&[0, 0x0c, 4, 7, 7, 0x88, 0xbf]]);
        m.round(&[]);
        // Another sensor, on a slower receiver.
        let mut m = mouse(COMMON, Mem { ident: (9, 9, 0), ..crazy() });
        assert!(!m.has("dpi_1") && m.set("rate", json!(2000)).is_err());
        m.round(&["rate"]);
        let mut m = mouse(ATK, Mem { ident: (2, 115, 3), ..crazy() });
        assert_eq!((m.val("dpi_1"), m.val("sleep"), m.fit("dpi_1", 30050)), (json!(400), json!(6), 30100));
        m.set("rate", json!(8000)).unwrap();
        // Without that memory there is still a battery.
        let only = |m: &mut Mem, b: &[u8]| if b[1] == 4 { answer(m, b) } else { vec![frame(&[8, b[1], 1])] };
        let mut m = Sim::new(crazy(), only).mouse(Proto::Compx(COMMON));
        assert_eq!(m.all().iter().map(|s| s.id).collect::<Vec<_>>(), ["battery"]);
    }

    #[test]
    fn models() {
        for l in MODELS.lines() {
            let b: Vec<&str> = l.split('\t').collect();
            let ident = [b[0].parse().unwrap(), b[1].parse().unwrap()];
            assert!(model(&ident) == Some((b[2], b[3])) && (b[3].is_empty() || listed(b[3]).is_some()), "{l}");
        }
        let named = |v, c, n| mouse(v, Mem { ident: (c, n, 3), ..crazy() });
        // Each sensor of the Pulsar mice, as PulsarBattery stores it.
        let mut m = named(PULSAR, 0x57, 1);
        assert_eq!((m.val("model"), m.val("dpi_1")), (json!("Pulsar X2 CrazyLight"), json!(400)));
        stores(&mut m, "dpi_1", json!(30100), &[&[0, 0x0c, 4, 0x64, 0x64, 0x33, 0x5a]]);
        m.round(&[]);
        let mut m = named(PULSAR, 0x57, 68);
        assert_eq!((m.val("dpi_1"), m.fit("dpi_1", 30050)), (json!(2000), 30100));
        stores(&mut m, "dpi_1", json!(30100), &[&[0, 0x0c, 4, 0x2c, 0x2c, 0x55, 0xa8]]);
        m.round(&[]);
        let mut mem = Mem { ident: (0x57, 111, 3), ..crazy() };
        (0..4).for_each(|i| mem.put(0x1b00 + 6 * i, &[0x3f, 6, 0x3f, 6, 0]));
        let mut m = mouse(PULSAR, mem);
        assert_eq!((m.val("model"), m.val("dpi_1")), (json!("Pulsar X5"), json!(1600)));
        m.round(&[]);
        // DAREU, as in its dareu-hub.
        let mut m = named(DAREU, 10, 11);
        assert_eq!((m.val("model"), m.val("rate")), (json!("DAREU A950 AIR"), json!(2000)));
        stores(&mut m, "dpi_1", json!(30000), &[&[0, 0x0c, 4, 0x57, 0x57, 0x88, 0x1f]]);
        m.round(&[]);
        // A model whose sensor is not known, and one that is not in the table.
        let mut m = named(DAREU, 10, 50);
        assert!(m.val("model") == json!("DAREU AE7") && !m.has("dpi_1"));
        m.round(&[]);
        let mut m = named(PULSAR_8K, 200, 1);
        assert!(!m.has("model") && m.val("dpi_1") == json!(400) && m.has("turbo"));
        m.round(&[]);
        for v in [PULSAR, DAREU] {
            let mut m = named(v, 200, 1);
            assert!(!m.has("model") && !m.has("dpi_1") && m.has("motion_sync"));
            m.round(&[]);
        }
    }

    #[test]
    fn m711_pro() {
        let tenths = |m: &mut Mem, b: &[u8]| if b[1] == 4 { vec![frame(&[9, 4, 0, 0, 0, 2, 7])] } else { answer9(m, b) };
        let mut mem = dump(EDGE);
        // Its table, as the vendor writes it: 1000, 2000, 4000, 8000 and 16000.
        [0x0b, 0x17, 0x2f, 0x5f, 0xbd, 0x01].iter().enumerate().for_each(|(i, n)| mem.put(0x0c + 4 * i as u16, &[*n, *n, 0]));
        let mut m = Sim::new(mem, tenths).mouse(Proto::Compx(M711_PRO));
        assert_eq!((1..7).map(|i| m.val(&format!("dpi_{i}"))).collect::<Vec<_>>(), [1000, 2000, 4000, 8000, 16000, 200]);
        assert_eq!((m.val("battery"), m.val(BUTTONS).as_object().unwrap().len()), (json!("70 %"), 5));
        stores(&mut m, "dpi_1", json!(100), &[&[0, 0x0c, 4, 0, 0, 0, 0x55]]);
        assert!(!m.has("debounce"));
        m.round(&["dpi_6", "light", "dpi_color_1", "dpi_color_2", "dpi_color_3", "dpi_color_4", "dpi_color_5", "dpi_color_6"]);
        assert!((1..=160).all(|n| Dpi::Listed.decode(&{ let mut b = Dpi::Listed.encode(n * 100); b.push(rest(&b)); b }) == Some(n as u32 * 100)));
    }

    fn dump(hex: &str) -> Mem {
        let b: Vec<u8> = hex.split_whitespace().map(|h| u8::from_str_radix(h, 16).unwrap()).collect();
        Mem { map: (0..).zip(b).collect(), ..Default::default() }
    }

    fn answer9(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
        answer(m, b).into_iter().map(|r| frame(&[&[9], &r[1..16]].concat())).collect()
    }

    /// Dump of an Edge Air Ultra shipped with ardor-mouse.
    const EDGE: &str = "01 54 06 4f 01 54 00 55 00 55 01 54 07 07 00 47 0f 0f 00 37 1f 1f 00 17 2f 2f 00 f7 3f 3f 00 d7 7f 7f 00 57 77 77 22 45 bd bd 22 b9 ff 00 00 56 00 00 ff 56 00 ff 00 56 ff ff 00 57 00 ff ff 57 ff 00 ff 57 ff ff ff 58 00 ff ff 57 02 53 80 d5 03 52 00 55 ff 00 ff 57 00 55 80 d5 03 52 00 55 01 01 00 53 01 02 00 52 01 04 00 50 01 08 00 4c 01 10 00 44 02 01 00 52 04 0a 03 44 08 00 00 4d 07 00 00 4e 02 02 00 51 02 03 00 50 00 00 00 55 00 00 00 55 00 00 00 55 00 00 00 55 00 00 00 55 07 ff 00 ff 96 96 24 00 55 04 51 00 55 06 4f 00 55 00 55 01 54";

    #[test]
    fn areson() {
        let mut m = Sim::new(dump(EDGE), answer9).mouse(Proto::Compx(ARESON));
        for (id, v) in [("stages", json!(6)), ("dpi_stage", json!(2)), ("dpi_6", json!(6400)), ("debounce", json!(4)), ("sleep", json!(60)), ("led", json!(2)), ("light_still", json!(true)), ("light", json!({"effect": "breathing_rgb", "colors": [], "speed": 2})), ("brightness", json!(60)), ("dpi_color_2", json!({"effect": "static", "colors": ["#0000ff"]}))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        stores(&mut m, "light", json!({"effect": "static", "colors": ["#010203"]}), &[&[0, 0xa0, 7, 2, 1, 2, 3, 0x96, 0x96, 0x21]]);
        stores(&mut m, "dpi_color_1", json!({"effect": "static", "colors": ["#00ff00"]}), &[&[0, 0x2c, 4, 0, 0xff, 0, 0x56]]);
        // Fewer stages than the active one.
        stores(&mut m, "stages", json!(1), &[&[0, 4, 2, 0, 0x55], &[0, 2, 2, 1, 0x54]]);
        stores(&mut m, "stages", json!(8), &[&[0, 2, 2, 8, 0x4d]]);
        // Above 10000 the value is not offered.
        assert_eq!(m.val("dpi_7"), Value::Null);
        m.round(&["light", "dpi_color_1", "dpi_color_2", "dpi_color_3", "dpi_color_4", "dpi_color_5", "dpi_color_6", "dpi_color_7", "dpi_color_8"]);
        // The AJ199 has another sensor and no body light.
        let mut m = Sim::new(Mem { ident: (0x40, 1, 0), ..dump(EDGE) }, answer9).mouse(Proto::Compx(ARESON));
        assert!(!m.has("light"));
        stores(&mut m, "dpi_1", json!(26000), &[&[0, 0x0c, 4, 7, 7, 0x88, 0xbf]]);
    }

    #[test]
    fn macros() {
        let mut m = Sim::new(dump(EDGE), answer9).mouse(Proto::Compx(ARESON));
        m.sim.edit(|m| m.put(0x74, &[1, 8, 0]));
        let list = json!([{"id": 3, "name": "abc", "events": [{"t": "down", "key": 0x2c}, {"t": "wait", "ms": 8}, {"t": "down", "key": 0xe0}, {"t": "wait", "ms": 29}, {"t": "up", "key": 0xe0}, {"t": "up", "key": 0x2c}]}]);
        let sent: Vec<_> = m.set("macros", list.clone()).unwrap().into_iter().filter(|b| b[1] == 7).collect();
        // What the button did goes first.
        assert_eq!(sent[0][3..10], [0x0b, 0xfc, 4, 1, 8, 0, 0x4c]);
        // First bytes as in the aj199-control capture.
        assert_eq!(sent[1][3..16], [0x0a, 0x80, 10, 6, 0x61, 0, 0x62, 0, 0x63, 0, 0, 0, 0]);
        assert_eq!(sent[5][3..16], [0x0a, 0x9f, 10, 4, 0x81, 0x2c, 0, 0, 8, 0x80, 1, 0, 0]);
        assert_eq!(sent.last().unwrap()[3..10], [0, 0x74, 4, 6, 5, 1, 0x49]);
        assert_eq!(m.val("macros"), list);
        m.sim.edit(|m| m.put(0x74, &[6, 5, 0xfe]));
        assert_eq!(m.val("macros")[0]["repeat"], "held");
        let mut other = m.val("macros");
        other[0]["name"] = json!("other");
        assert_eq!(m.set("macros", other).unwrap().iter().rfind(|b| b[1] == 7).unwrap()[6..10], [6, 5, 0xfe, 0x4c]);
        stores(&mut m, "macros", json!([]), &[&[0, 0x74, 4, 1, 8, 0, 0x4c]]);
        for events in [json!([{"t": "wheel", "up": true}]), json!([{"t": "wait", "ms": 5}, {"t": "down", "key": 4}, {"t": "up", "key": 4}]), json!([{"t": "down", "key": 0x70}, {"t": "up", "key": 0x70}])] {
            assert!(m.set("macros", json!([{"id": 1, "name": "x", "events": events}])).is_err());
        }
        // One that does not read correctly stays as it is.
        m.sim.edit(|m| {
            m.put(0x74, &[6, 5, 1]);
            m.map.insert(0xa9f, 71);
        });
        assert_eq!(m.val("macros"), json!([]));
        assert!(m.set("macros", list.clone()).is_err());
        // Nor one that leaves a key pressed, which does not get in the way of the rest.
        m.sim.edit(|m| m.put(0xa9f, &[1, 0x81, 0x2c, 0, 0, 8]));
        assert_eq!(m.val("macros"), json!([]));
        assert!(m.set("macros", list).is_err());
        m.set("macros", json!([{"id": 1, "name": "x", "events": [{"t": "down", "key": 4}, {"t": "up", "key": 4}]}])).unwrap();
        assert_eq!(m.val("macros")[0]["id"], 1);
    }

    #[test]
    fn narrow_macros() {
        // Slot layout and codes of lamzu-cfg, shark-deck and opendragon: name in bytes, 0xfd until pressed again.
        let mut m = mouse(lamzu(1000), crazy());
        let list = json!([{"id": 1, "name": "test", "repeat": "toggle", "events": [{"t": "down", "key": 4}, {"t": "wait", "ms": 300}, {"t": "up", "key": 4}, {"t": "press", "button": 1}, {"t": "release", "button": 1}]}]);
        let sent: Vec<_> = m.set("macros", list.clone()).unwrap().into_iter().filter(|b| b[1] == 7).collect();
        let slot: Vec<u8> = sent[..sent.len() - 1].iter().flat_map(|b| b[6..6 + b[5] as usize].to_vec()).collect();
        assert_eq!(sent[0][3..5], [7, 0x80]);
        assert_eq!(slot[..5], *b"\x04test");
        assert_eq!(slot[27..], [1, 8, 0, 0x4c, 4, 0x81, 4, 0, 1, 0x2c, 0x41, 4, 0, 0, 0, 0x84, 1, 0, 0, 0, 0x44, 1, 0, 0, 0, rest(&slot[31..52])]);
        assert_eq!(sent.last().unwrap()[3..10], [0, 0x6c, 4, 6, 3, 0xfd, 0x55u8.wrapping_sub(6 + 3).wrapping_sub(0xfd)]);
        assert_eq!(m.val("macros"), list);
        stores(&mut m, "macros", json!([]), &[&[0, 0x6c, 4, 1, 8, 0, 0x4c]]);
    }

    #[test]
    fn hyperlight_block() {
        // Block shipped with hyperlight-tray.
        const BLOCK: &str = "01 54 03 52 02 53 00 55 00 55 01 54 1f 1f 00 17 1f 1f 00 17 1f 1f 00 17 3f 3f 00 d7 3f 3f 00 d7 3f 3f 00 d7 3f 3f 00 d7 3f 3f 00 d7 00 fb 02 58 f2 22 66 db 0a 0a ff 42 82 04 ff d0 82 04 ff d0 82 04 ff d0 82 04 ff d0 82 04 ff d0 02 53 80 d5 03 52 00 55 ff 00 ff 57 00 55 80 d5 03 52 00 55 01 01 00 53 01 02 00 52 01 04 00 50 01 08 00 4c 01 10 00 44 02 01 00 52 02 02 00 51 02 03 00 50 07 00 00 4e 08 04 00 49 04 0a 03 44 00 00 00 55 00 00 00 55 00 00 00 55 00 00 00 55 00 00 00 55 01 ff 00 ff 07 09 46 00 55 00 55 00 55 06 4f 00 55 00 55 00 55 01 54 0c 49 00 55 0a 4b ff ff ff";
        fn receiver(m: &mut Mem, b: &[u8]) -> Vec<Vec<u8>> {
            match b[1] {
                0x16 => {
                    m.ident.0 = b[6];
                    vec![b.to_vec()]
                }
                0x17 => vec![frame(&[8, 0x17, 0, 0, 0, 1, m.ident.0])],
                _ => answer(m, b),
            }
        }
        let mut m = Sim::new(dump(BLOCK), receiver).mouse(Proto::Compx(hyperlight(1000)));
        for (id, v) in [("stages", json!(3)), ("dpi_3", json!(1600)), ("auto_sleep", json!(true)), ("sleep", json!(120)), ("debounce", json!(0)), ("long_range", json!(false))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        assert_eq!(m.set("long_range", json!(true)).unwrap()[0][..7], [8, 0x16, 0, 0, 0, 0x0a, 1]);
        assert!(m.set(BUTTONS, json!({"4": {"n": "00050006"}})).is_err() && m.set(BUTTONS, json!({"4": {"n": "00020100"}})).is_ok());
        m.round(&["dpi_color_1", "dpi_color_2", "dpi_color_3"]);
    }

    /// The checksums are the ones OpenLinkHub sends.
    #[test]
    fn sabre() {
        let mut m = Mem::default();
        for (at, b) in [(0, &[0x40][..]), (2, &[5]), (4, &[1]), (0x0a, &[3]), (0x0c, &[0x93, 0x93, 0x88]), (0x10, &[15, 15, 0]), (0xab, &[1]), (0xad, &[60]), (0xaf, &[0]), (0xb1, &[0])] {
            m.put(at, b);
        }
        for i in 0..5 {
            m.put(0x60 + 4 * i, &[1, 1 << i, 0]);
        }
        let mut m = mouse(SABRE, m);
        for (id, v) in [("rate", json!(8000)), ("dpi_1", json!(33000)), ("dpi_2", json!(800)), ("dpi_stage", json!(2)), ("lod", json!(3)), ("motion_sync", json!(true)), ("sleep", json!(60))] {
            assert_eq!(m.val(id), v, "{id}");
        }
        for (id, v, at, data, sum) in [
            ("dpi_2", json!(33000), 0x10, &[0x93, 0x93, 0x88, 0xa7][..], 225 - 4),
            ("lod", json!(4), 0x0a, &[4, 0x51], 0xe5),
            ("ripple", json!(true), 0xb1, &[1, 0x54], 0x3e),
            ("angle_snap", json!(true), 0xaf, &[1, 0x54], 0x40),
            ("sleep", json!(6), 0xad, &[6, 0x4f], 0x42),
            ("rate", json!(1000), 0, &[1, 0x54], 0xef),
            ("dpi_stage", json!(3), 4, &[2, 0x53], 0xeb),
            (BUTTONS, json!({"5": {"n": "00010800"}}), 0x70, &[1, 8, 0, 0x4c], 0x7d),
        ] {
            let mut want = padded(&[&[8, 7, 0, 0, at, data.len() as u8], data].concat(), 16);
            want.push(sum);
            assert_eq!(m.set(id, v).unwrap().into_iter().find(|b| b[1] == 7), Some(want), "{id}");
        }
        assert!(m.set(BUTTONS, json!({"5": {"n": "00020100"}})).is_err() && m.set("rate", json!(500)).is_err());
    }

    #[test]
    fn unknown_sensor() {
        let mut m = mouse(VXE, crazy());
        assert!(!m.has("dpi_1") && m.has("dpi_stage"));
        assert!(m.set("dpi_1", json!(800)).is_err());
        m.round(&["rate"]);
    }

    #[test]
    fn locked() {
        #[derive(Clone)]
        struct Fantech(Mem, Vec<u8>, Vec<Vec<u8>>);
        fn clocked(s: &mut Fantech, b: &[u8]) -> Vec<Vec<u8>> {
            match b[1] {
                1 => {
                    s.1.extend(&b[6..10]);
                    s.2.push(b.to_vec());
                }
                2 => s.2.push(b.to_vec()),
                3 => return std::mem::take(&mut s.2),
                8 if s.1.len() < 8 => {}
                _ => s.2.extend(answer(&mut s.0, b)),
            }
            vec![]
        }
        let mut m = Sim::new(Fantech(dump(EDGE), vec![], vec![]), clocked).mouse(Proto::Compx(helios(1000)));
        assert_eq!((m.val("dpi_2"), m.val("rate")), (json!(800), json!(1000)));
        let sent = m.set("rate", json!(1000)).unwrap();
        // As in its captures.
        assert_eq!(sent[0], [8, 1, 0, 0, 0, 8, 0x28, 0x43, 0x48, 0x69, 0, 0, 0, 0, 0, 0, 0x28]);
        assert!(sent.contains(&vec![8, 7, 0, 0, 0, 2, 1, 0x54, 0, 0, 0, 0, 0, 0, 0, 0, 0xef]));
        let sent = m.set("dpi_1", json!(32000)).unwrap();
        assert!(sent.contains(&vec![8, 7, 0, 0, 0x0c, 4, 0x3f, 0x3f, 0x55, 0x82, 0, 0, 0, 0, 0, 0, 0xe1]));
        assert_eq!(m.val("dpi_1"), json!(32000));
    }

    #[test]
    fn doubtful_data() {
        // A value with a bad checksum is neither shown nor overwritten.
        let mut mem = crazy();
        mem.map.insert(0xac, 0);
        mem.map.insert(0x0f, 0);
        let mut m = mouse(crazylight(8000), mem);
        assert!(!m.has("motion_sync") && !m.has("dpi_1") && m.has("dpi_2"));
        let d = m.sim.dev();
        let v = crazylight(8000);
        assert!(write(&d, v, "motion_sync", &Input { n: 1, ..Default::default() }).is_err());
        assert!(m.sim.sent().iter().all(|b| b[1] != 7));
        m.sim.edit(|m| m.stuck = true);
        assert!(m.set("lod", json!(2)).is_err());
        m.sim.edit(|m| m.asleep = true);
        assert_eq!(read(&d, v).err(), Some(Error::Offline));
        assert_eq!(read(&d, BATTERY).err(), Some(Error::Offline));
        // Empty memory: nothing to offer.
        assert!(read(&Sim::new(Mem::default(), answer).dev(), v).is_err());
    }
}
