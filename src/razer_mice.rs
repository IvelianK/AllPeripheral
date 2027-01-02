// SPDX-FileCopyrightText: 2015 Terri Cain and OpenRazer contributors
// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 edualb, DIRT8IKE, zacharygriffee and MonetenBube (OpenRazer pull requests 2904, 2959, 2791 and 2839)
// SPDX-FileCopyrightText: 2026 Brian Floersch and OpenSnek contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND Apache-2.0
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Generated from OpenRazer (GPL-2.0-or-later); Basilisk V4 Pro per basilisk-v4-pro-macos (MIT); Basilisk V4 HyperSpeed and Naga V3 Pro per OpenSnek (Apache-2.0) and the pull requests of OpenRazer in THIRD_PARTY.md. None has been tested on real hardware.

use crate::razer_mouse::{Fam::*, Fx::*, Light, Model};

#[rustfmt::skip]
const L0: &[Light] = &[
    Light { led: 1, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Led, 0x3f), (Static, Led, 0x3f), (Spectrum, Led, 0x3f)] },
];
#[rustfmt::skip]
const L1: &[Light] = &[
    Light { led: 1, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Led, 0x3f), (On, Led, 0x3f)] },
];
#[rustfmt::skip]
const L2: &[Light] = &[
    Light { led: 4, bright: None, fx: &[(Off, Led, 0x3f), (On, Led, 0x3f)] },
    Light { led: 1, bright: None, fx: &[(Off, Led, 0x3f), (On, Led, 0x3f)] },
];
#[rustfmt::skip]
const L3: &[Light] = &[
    Light { led: 5, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Led, 0x3f), (Static, Led, 0x3f), (Spectrum, Led, 0x3f), (Breath, Led, 0x3f)] },
    Light { led: 1, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Led, 0x3f), (Static, Led, 0x3f), (Spectrum, Led, 0x3f), (Breath, Led, 0x3f)] },
];
#[rustfmt::skip]
const L4: &[Light] = &[
    Light { led: 5, bright: None, fx: &[(Off, Led, 0x3f), (On, Led, 0x3f)] },
    Light { led: 4, bright: None, fx: &[(Off, Led, 0x3f), (On, Led, 0x3f)] },
    Light { led: 1, bright: None, fx: &[(Off, Led, 0x3f), (On, Led, 0x3f)] },
];
#[rustfmt::skip]
const L5: &[Light] = &[
    Light { led: 4, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Led, 0x3f), (Static, Led, 0x3f), (Spectrum, Led, 0x3f), (Breath, Led, 0x3f), (Blink, Led, 0x3f)] },
    Light { led: 1, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Led, 0x3f), (Static, Led, 0x3f), (Spectrum, Led, 0x3f), (Breath, Led, 0x3f), (Blink, Led, 0x3f)] },
];
#[rustfmt::skip]
const L6: &[Light] = &[
    Light { led: 5, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Std, 0xff), (Static, Std, 0xff), (Spectrum, Std, 0xff), (Wave, Std, 0xff), (Reactive, Std, 0xff), (Breath, Std, 0x3f)] },
];
#[rustfmt::skip]
const L7: &[Light] = &[
    Light { led: 5, bright: None, fx: &[(Off, Std, 0xff), (Static, Std, 0xff), (Spectrum, Std, 0xff), (Wave, Std, 0xff), (Reactive, Std, 0xff), (Breath, Std, 0x3f)] },
];
#[rustfmt::skip]
const L8: &[Light] = &[
    Light { led: 5, bright: None, fx: &[(Off, Std, 0xff), (Static, Std, 0xff), (Spectrum, Std, 0xff), (Reactive, Std, 0xff), (Breath, Std, 0x3f)] },
    Light { led: 1, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Led, 0x3f), (On, Led, 0x3f)] },
];
#[rustfmt::skip]
const L9: &[Light] = &[
    Light { led: 4, bright: Some((Std, 0xff, 0xff)), fx: &[(BreathOn, Led, 0x3f), (OnFixed, Led, 0x3f), (Off, Led, 0x3f)] },
    Light { led: 1, bright: Some((Std, 0xff, 0xff)), fx: &[(BreathOn, Led, 0x3f), (OnFixed, Led, 0x3f), (Off, Led, 0x3f)] },
];
#[rustfmt::skip]
const L10: &[Light] = &[
    Light { led: 5, bright: Some((Std, 0x3f, 0x3f)), fx: &[(Off, Mouse, 0x3f), (Static, Mouse, 0x3f), (Spectrum, Mouse, 0x3f), (Reactive, Mouse, 0x3f), (Breath, Mouse, 0x3f)] },
    Light { led: 4, bright: Some((Std, 0x3f, 0x3f)), fx: &[(Off, Mouse, 0x3f), (Static, Mouse, 0x3f), (Spectrum, Mouse, 0x3f), (Reactive, Mouse, 0x3f), (Breath, Mouse, 0x3f)] },
    Light { led: 1, bright: Some((Std, 0x3f, 0x3f)), fx: &[(Off, Mouse, 0x3f), (Static, Mouse, 0x3f), (Spectrum, Mouse, 0x3f), (Reactive, Mouse, 0x3f), (Breath, Mouse, 0x3f)] },
];
#[rustfmt::skip]
const L11: &[Light] = &[
    Light { led: 5, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Mouse, 0x3f), (Static, Mouse, 0x3f), (Spectrum, Mouse, 0x3f), (Reactive, Mouse, 0x3f), (Breath, Mouse, 0x3f)] },
    Light { led: 4, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Mouse, 0x3f), (Static, Mouse, 0x3f), (Spectrum, Mouse, 0x3f), (Reactive, Mouse, 0x3f), (Breath, Mouse, 0x3f)] },
    Light { led: 1, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Mouse, 0x3f), (Static, Mouse, 0x3f), (Spectrum, Mouse, 0x3f), (Reactive, Mouse, 0x3f), (Breath, Mouse, 0x3f)] },
];
#[rustfmt::skip]
const L12: &[Light] = &[
    Light { led: 4, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Led, 0x3f), (Static, Led, 0x3f), (Breath, Led, 0x3f), (Blink, Led, 0x3f)] },
    Light { led: 1, bright: Some((Std, 0xff, 0xff)), fx: &[(Off, Led, 0x3f), (Static, Led, 0x3f), (Breath, Led, 0x3f), (Blink, Led, 0x3f)] },
];
#[rustfmt::skip]
const L13: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Spectrum, Ext, 0x3f), (Wave, Ext, 0x3f), (Reactive, Ext, 0x3f), (Breath, Ext, 0x3f)] },
    Light { led: 1, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Spectrum, Ext, 0x3f), (Wave, Ext, 0x3f), (Reactive, Ext, 0x3f), (Breath, Ext, 0x3f)] },
    Light { led: 17, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Spectrum, Ext, 0x3f), (Wave, Ext, 0x3f), (Reactive, Ext, 0x3f), (Breath, Ext, 0x3f)] },
    Light { led: 16, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Spectrum, Ext, 0x3f), (Wave, Ext, 0x3f), (Reactive, Ext, 0x3f), (Breath, Ext, 0x3f)] },
];
#[rustfmt::skip]
const L14: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Spectrum, Ext, 0x3f), (Reactive, Ext, 0x3f), (Breath, Ext, 0x3f)] },
    Light { led: 1, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Spectrum, Ext, 0x3f), (Reactive, Ext, 0x3f), (Breath, Ext, 0x3f)] },
];
#[rustfmt::skip]
const L15: &[Light] = &[
    Light { led: 4, bright: None, fx: &[(Off, Led, 0x3f), (On, Led, 0x3f)] },
];
#[rustfmt::skip]
const L16: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Spectrum, Ext, 0x3f), (Reactive, Ext, 0x3f), (Breath, Ext, 0x3f)] },
];
#[rustfmt::skip]
const L17: &[Light] = &[
    Light { led: 0, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Static, Trinity, 0x1f)] },
];
#[rustfmt::skip]
const L18: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 17, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 16, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L19: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Breath, Ext, 0x3f)] },
    Light { led: 1, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Breath, Ext, 0x3f)] },
];
#[rustfmt::skip]
const L20: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L21: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 17, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 16, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L22: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 16, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L23: &[Light] = &[
    Light { led: 0, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Static, Trinity, 0x1f), (Spectrum, Mouse, 0x1f), (Reactive, Mouse, 0x1f), (Breath, Mouse, 0x1f)] },
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L24: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L25: &[Light] = &[
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 17, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L26: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Breath, Ext, 0x3f)] },
];
#[rustfmt::skip]
const L27: &[Light] = &[
    Light { led: 0, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L28: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x3f)] },
];
#[rustfmt::skip]
const L29: &[Light] = &[
    Light { led: 0, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Trinity, 0x1f), (Static, Trinity, 0x1f), (Spectrum, Trinity, 0x1f), (Reactive, Mouse, 0x1f), (Breath, Trinity, 0x1f)] },
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L30: &[Light] = &[
    Light { led: 0, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L31: &[Light] = &[
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L32: &[Light] = &[
    Light { led: 0, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L33: &[Light] = &[
    Light { led: 0, bright: Some((Ext, 0x1f, 0x3f)), fx: &[(Off, Ext, 0x1f), (Static, Mobile, 0x1f)] },
];
#[rustfmt::skip]
const L34: &[Light] = &[
    Light { led: 0, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L35: &[Light] = &[
    Light { led: 0, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L36: &[Light] = &[
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 0x0a, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L37: &[Light] = &[
    Light { led: 1, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 4, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
    Light { led: 5, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Reactive, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];
#[rustfmt::skip]
const L38: &[Light] = &[
    Light { led: 0x0a, bright: Some((Ext, 0x1f, 0x1f)), fx: &[(Off, Ext, 0x1f), (Static, Ext, 0x1f), (Spectrum, Ext, 0x1f), (Wave, Ext, 0x1f), (Breath, Ext, 0x1f)] },
];

#[rustfmt::skip]
const L39: &[Light] = &[
    Light { led: 4, bright: None, fx: &[(Off, Led, 0x3f), (Static, Led, 0x3f), (Breath, Led, 0x3f), (Blink, Led, 0x3f)] },
    Light { led: 1, bright: None, fx: &[(Off, Led, 0x3f), (Static, Led, 0x3f), (Breath, Led, 0x3f), (Blink, Led, 0x3f)] },
];
#[rustfmt::skip]
const L41: &[Light] = &[
    Light { led: 0, bright: Some((Ext, 0x3f, 0x3f)), fx: &[(Off, Ext, 0x3f), (Static, Ext, 0x3f), (Spectrum, Ext, 0x3f), (Wave, Ext, 0x3f)] },
];
#[rustfmt::skip]
const L40: &[Light] = &[
    Light { led: 1, bright: None, fx: &[(Off, Led, 0x3f), (On, Led, 0x3f)] },
];
#[rustfmt::skip]
pub const MODELS: &[Model] = &[
    Model { pid: 0x0015, name: "Razer Naga", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 5600, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L4 },
    Model { pid: 0x001f, name: "Razer Naga Epic", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 5600, battery: 0xff, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L0 },
    Model { pid: 0x0020, name: "Razer Abyssus 1800", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 1800, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L15 },
    Model { pid: 0x002e, name: "Razer Naga 2012", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 5600, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L4 },
    Model { pid: 0x002f, name: "Razer Imperator 2012", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 6400, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L2 },
    Model { pid: 0x0036, name: "Razer Naga Hex Red", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 5600, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L2 },
    Model { pid: 0x0037, name: "Razer DeathAdder 2013", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 6400, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L39 },
    Model { pid: 0x0038, name: "Razer DeathAdder 1800", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 1800, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L15 },
    Model { pid: 0x0039, name: "Razer Orochi 2013", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 6400, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L40 },
    Model { pid: 0x0041, name: "Razer Naga Hex", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 5600, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L2 },
    Model { pid: 0x0042, name: "Razer Abyssus 2014", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 0, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L15 },
    Model { pid: 0x0046, name: "Razer Mamba Tournament Edition", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[], max_dpi: 16000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L6 },
    Model { pid: 0x004c, name: "Razer Diamondback Chroma", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[], max_dpi: 16000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L6 },
    Model { pid: 0x0024, name: "Razer Mamba 2012 (Wired)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 6400, battery: 0xff, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L0 },
    Model { pid: 0x0025, name: "Razer Mamba 2012 (Wireless)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 6400, battery: 0xff, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L0 },
    Model { pid: 0x0032, name: "Razer Ouroboros", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 8200, battery: 0xff, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L1 },
    Model { pid: 0x0033, name: "Razer Ouroboros (Wireless)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 8200, battery: 0xff, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L1 },
    Model { pid: 0x0034, name: "Razer Taipan", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 8200, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L2 },
    Model { pid: 0x003e, name: "Razer Naga Epic Chroma", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 8200, battery: 0xff, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L3 },
    Model { pid: 0x003f, name: "Razer Naga Epic Chroma Dock", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 8200, battery: 0xff, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L3 },
    Model { pid: 0x0040, name: "Razer Naga 2014", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 8200, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L4 },
    Model { pid: 0x0093, name: "Razer Naga Classic Edition", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 8200, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L32 },
    Model { pid: 0x0043, name: "Razer DeathAdder Chroma", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 10000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L5 },
    Model { pid: 0x0044, name: "Razer Mamba (Wired)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0xff, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L6 },
    Model { pid: 0x0045, name: "Razer Mamba (Wireless)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0xff, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0xff, dock_bright: 0xff, led_mode: 0, led_modes: 0, lights: L7 },
    Model { pid: 0x0048, name: "Razer Orochi (Wired)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 8200, battery: 0, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L8 },
    Model { pid: 0x004f, name: "Razer DeathAdder 2000", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 2000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L9 },
    Model { pid: 0x0050, name: "Razer Naga Hex V2", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L10 },
    Model { pid: 0x0053, name: "Razer Naga Chroma", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L11 },
    Model { pid: 0x0054, name: "Razer DeathAdder 3500", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 3500, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L12 },
    Model { pid: 0x0059, name: "Razer Lancehead (Wired)", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0x3f, idle: 0xff, iface: 0, stages: 0xff, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L13 },
    Model { pid: 0x005a, name: "Razer Lancehead (Wireless)", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0x3f, idle: 0xff, iface: 0, stages: 0xff, low: 0xff, wheel: false, dock: 0xff, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L13 },
    Model { pid: 0x005b, name: "Razer Abyssus V2", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 5000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L5 },
    Model { pid: 0x005c, name: "Razer DeathAdder Elite", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L14 },
    Model { pid: 0x005e, name: "Razer Abyssus 2000", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 2000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L15 },
    Model { pid: 0x005f, name: "Razer DeathAdder 2000", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 2000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L9 },
    Model { pid: 0x0060, name: "Razer Lancehead Tournament Edition", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0, idle: 0, iface: 0, stages: 0xff, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L13 },
    Model { pid: 0x0062, name: "Razer Atheris (Receiver)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 7200, battery: 0x1f, idle: 0xff, iface: 0, stages: 0xff, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x0064, name: "Razer Basilisk", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L14 },
    Model { pid: 0x0065, name: "Razer Basilisk Essential", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 6400, battery: 0, idle: 0, iface: 0, stages: 0xff, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L16 },
    Model { pid: 0x0067, name: "Razer Naga Trinity", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L17 },
    Model { pid: 0x006a, name: "Razer Abyssus Elite (D.Va Edition)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 7200, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L16 },
    Model { pid: 0x006b, name: "Razer Abyssus Essential", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 7200, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L16 },
    Model { pid: 0x006c, name: "Razer Mamba Elite", tid: 0x1f, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L18 },
    Model { pid: 0x006e, name: "Razer DeathAdder Essential", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 6400, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L19 },
    Model { pid: 0x006f, name: "Razer Lancehead Wireless (Receiver)", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0x1f, idle: 0xff, iface: 0, stages: 0xff, low: 0xff, wheel: false, dock: 0xff, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L13 },
    Model { pid: 0x0070, name: "Razer Lancehead Wireless (Wired)", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0x1f, idle: 0xff, iface: 0, stages: 0xff, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L13 },
    Model { pid: 0x0071, name: "Razer DeathAdder Essential (White Edition)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 6400, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L19 },
    Model { pid: 0x0072, name: "Razer Mamba Wireless (Receiver)", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0x3f, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0xff, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L14 },
    Model { pid: 0x0069, name: "Razer Mamba Hyperflux (Wired)", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[], max_dpi: 0, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L41 },
    Model { pid: 0x0073, name: "Razer Mamba Wireless (Wired)", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0x3f, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L14 },
    Model { pid: 0x0077, name: "Razer Pro Click (Receiver)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0x1f, idle: 0xff, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x0078, name: "Razer Viper", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0, idle: 0, iface: 0, stages: 0xff, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L16 },
    Model { pid: 0x007a, name: "Razer Viper Ultimate (Wired)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0xff, idle: 0xff, iface: 0, stages: 0xff, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L16 },
    Model { pid: 0x007b, name: "Razer Viper Ultimate (Wireless)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0xff, idle: 0xff, iface: 0, stages: 0xff, low: 0xff, wheel: false, dock: 0xff, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L16 },
    Model { pid: 0x007c, name: "Razer DeathAdder V2 Pro (Wired)", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0x3f, idle: 0xff, iface: 0, stages: 0xff, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L16 },
    Model { pid: 0x007d, name: "Razer DeathAdder V2 Pro (Wireless)", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0x3f, idle: 0xff, iface: 0, stages: 0xff, low: 0xff, wheel: false, dock: 0xff, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L16 },
    Model { pid: 0x0080, name: "Razer Pro Click (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0x1f, idle: 0xff, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x0083, name: "Razer Basilisk X HyperSpeed", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 16000, battery: 0xff, idle: 0xff, iface: 0, stages: 0xff, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x0084, name: "Razer DeathAdder V2", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L14 },
    Model { pid: 0x0085, name: "Razer Basilisk V2", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L20 },
    Model { pid: 0x0086, name: "Razer Basilisk Ultimate (Wired)", tid: 0x1f, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0x1f, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L21 },
    Model { pid: 0x0088, name: "Razer Basilisk Ultimate (Receiver)", tid: 0x1f, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0x1f, idle: 0xff, iface: 0, stages: 0, low: 0xff, wheel: false, dock: 0xff, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L21 },
    Model { pid: 0x008a, name: "Razer Viper Mini", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 8500, battery: 0, idle: 0, iface: 0, stages: 0xff, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L16 },
    Model { pid: 0x008c, name: "Razer DeathAdder V2 Mini", tid: 0x3f, poll_tid: 0x3f, fast: false, rates: &[125, 500, 1000], max_dpi: 8500, battery: 0, idle: 0, iface: 0, stages: 0xff, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L16 },
    Model { pid: 0x008d, name: "Razer Naga Left-Handed Edition 2020", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L22 },
    Model { pid: 0x008f, name: "Razer Naga Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L23 },
    Model { pid: 0x0090, name: "Razer Naga Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 20000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0x1f, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L23 },
    Model { pid: 0x0091, name: "Razer Viper 8KHz", tid: 0xff, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 20000, battery: 0, idle: 0, iface: 0, stages: 0xff, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L24 },
    Model { pid: 0x0094, name: "Razer Orochi V2 (Receiver)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 18000, battery: 0x1f, idle: 0xff, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x0095, name: "Razer Orochi V2 (Bluetooth)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 18000, battery: 0x1f, idle: 0xff, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x0096, name: "Razer Naga X", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 18000, battery: 0, idle: 0, iface: 3, stages: 0xff, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L25 },
    Model { pid: 0x0098, name: "Razer DeathAdder Essential (2021)", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 6400, battery: 0, idle: 0, iface: 0, stages: 0, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L26 },
    Model { pid: 0x0099, name: "Razer Basilisk V3", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 26000, battery: 0, idle: 0, iface: 3, stages: 0xff, low: 0, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L27 },
    Model { pid: 0x009a, name: "Razer Pro Click Mini (Receiver)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 12000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x009c, name: "Razer DeathAdder V2 X HyperSpeed", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 14000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x009e, name: "Razer Viper Mini Signature Edition (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x009f, name: "Razer Viper Mini Signature Edition (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0x1f, led_modes: 0, lights: &[] },
    Model { pid: 0x00a1, name: "Razer DeathAdder V2 Lite", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 8500, battery: 0, idle: 0, iface: 0, stages: 0xff, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L24 },
    Model { pid: 0x00a3, name: "Razer Cobra", tid: 0xff, poll_tid: 0xff, fast: false, rates: &[125, 500, 1000], max_dpi: 8500, battery: 0, idle: 0, iface: 0, stages: 0xff, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L28 },
    Model { pid: 0x00a5, name: "Razer Viper V2 Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00a6, name: "Razer Viper V2 Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00a7, name: "Razer Naga V2 Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L29 },
    Model { pid: 0x00a8, name: "Razer Naga V2 Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: true, dock: 0x1f, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L29 },
    Model { pid: 0x00aa, name: "Razer Basilisk V3 Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L30 },
    Model { pid: 0x00ab, name: "Razer Basilisk V3 Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L30 },
    Model { pid: 0x00af, name: "Razer Cobra Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L30 },
    Model { pid: 0x00b0, name: "Razer Cobra Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L30 },
    Model { pid: 0x00b2, name: "Razer DeathAdder V3", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 30000, battery: 0, idle: 0, iface: 0, stages: 0x1f, low: 0, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00b3, name: "Razer HyperPolling Wireless Dongle", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0xff, led_modes: 0, lights: &[] },
    Model { pid: 0x00b4, name: "Razer Naga V2 HyperSpeed (Receiver)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00b6, name: "Razer DeathAdder V3 Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00b7, name: "Razer DeathAdder V3 Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00b8, name: "Razer Viper V3 HyperSpeed", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00b9, name: "Razer Basilisk V3 X HyperSpeed", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 18000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L31 },
    Model { pid: 0x00be, name: "Razer DeathAdder V4 Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 45000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00bf, name: "Razer DeathAdder V4 Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 45000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0x1f, lights: &[] },
    Model { pid: 0x00c0, name: "Razer Viper V3 Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00c1, name: "Razer Viper V3 Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0xff, led_modes: 0, lights: &[] },
    Model { pid: 0x00c2, name: "Razer DeathAdder V3 Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00c3, name: "Razer DeathAdder V3 Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00c4, name: "Razer DeathAdder V3 HyperSpeed (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 26000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00c5, name: "Razer DeathAdder V3 HyperSpeed (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 26000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00c7, name: "Razer Pro Click V2 Vertical Edition (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L32 },
    Model { pid: 0x00c8, name: "Razer Pro Click V2 Vertical Edition (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L32 },
    Model { pid: 0x00cb, name: "Razer Basilisk V3 35K", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0, idle: 0, iface: 3, stages: 0x1f, low: 0, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L30 },
    Model { pid: 0x00cc, name: "Razer Basilisk V3 Pro 35K (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L30 },
    Model { pid: 0x00cd, name: "Razer Basilisk V3 Pro 35K (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L30 },
    Model { pid: 0x00d0, name: "Razer Pro Click V2 (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L32 },
    Model { pid: 0x00d1, name: "Razer Pro Click V2 (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 30000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L32 },
    Model { pid: 0x00d3, name: "Razer Basilisk Mobile (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 18000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L33 },
    Model { pid: 0x00d4, name: "Razer Basilisk Mobile (Receiver)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 18000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L33 },
    Model { pid: 0x00d6, name: "Razer Basilisk V3 Pro 35K Phantom Green Edition (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L34 },
    Model { pid: 0x00d7, name: "Razer Basilisk V3 Pro 35K Phantom Green Edition (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L34 },
    Model { pid: 0x00da, name: "Razer Cobra HyperSpeed (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 26000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L35 },
    Model { pid: 0x00db, name: "Razer Cobra HyperSpeed (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 26000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L35 },
    Model { pid: 0x00de, name: "Razer Viper V3 Pro SE (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00df, name: "Razer Viper V3 Pro SE (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 35000, battery: 0x1f, idle: 0x1f, iface: 0, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00e0, name: "Razer Orochi V2 2026 (Receiver)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 18000, battery: 0x1f, idle: 0xff, iface: 0, stages: 0x1f, low: 0xff, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00e5, name: "Razer Viper V4 Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 50000, battery: 0x1f, idle: 0x1f, iface: 3, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00e6, name: "Razer Viper V4 Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 50000, battery: 0x1f, idle: 0x1f, iface: 3, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: &[] },
    Model { pid: 0x00e2, name: "Razer Basilisk V4 Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 50000, battery: 0x1f, idle: 0x1f, iface: 3, stages: 0x1f, low: 0x1f, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L36 },
    Model { pid: 0x00e3, name: "Razer Basilisk V4 Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: true, rates: &[125, 500, 1000, 2000, 4000, 8000], max_dpi: 50000, battery: 0x1f, idle: 0x1f, iface: 3, stages: 0x1f, low: 0x1f, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L36 },
    Model { pid: 0x00e7, name: "Razer Naga V3 Pro (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 50000, battery: 0x1f, idle: 0x1f, iface: 3, stages: 0x1f, low: 0x1f, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L37 },
    Model { pid: 0x00e8, name: "Razer Naga V3 Pro (Wireless)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 50000, battery: 0x1f, idle: 0x1f, iface: 3, stages: 0x1f, low: 0x1f, wheel: true, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L37 },
    Model { pid: 0x00ea, name: "Razer Basilisk V4 HyperSpeed (Receiver)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 33000, battery: 0x1f, idle: 0x1f, iface: 3, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L38 },
    Model { pid: 0x00eb, name: "Razer Basilisk V4 HyperSpeed (Wired)", tid: 0x1f, poll_tid: 0x1f, fast: false, rates: &[125, 500, 1000], max_dpi: 33000, battery: 0x1f, idle: 0x1f, iface: 3, stages: 0x1f, low: 0x1f, wheel: false, dock: 0, dock_bright: 0, led_mode: 0, led_modes: 0, lights: L38 },
];
