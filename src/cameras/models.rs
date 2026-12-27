// SPDX-FileCopyrightText: 2021-2026 Gergo Koteles and contributors
// SPDX-FileCopyrightText: 2026 Satish Lokkoju
// SPDX-FileCopyrightText: 2026 Jan Szafranski
// SPDX-FileCopyrightText: 2026 The obsbot-control contributors, Constantine Evans, Bono Fox
// SPDX-FileCopyrightText: 2026 Alexander Degtyarev
// SPDX-FileCopyrightText: 2026 Philipp Schein
// SPDX-FileCopyrightText: 2026 animatek
// SPDX-FileCopyrightText: 2026 solareonk
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only AND MIT AND Apache-2.0
// Adapted to Rust in 2026. Origins, versions and licenses: THIRD_PARTY.md.
//! What some models add through a UVC extension unit: orders that only their own makers document, and only to them.

/// An extra control of a model.
pub struct Extra {
    pub id: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    /// Extension unit, as Windows writes it.
    pub unit: u128,
    pub selector: u8,
    /// Bytes it carries. If the camera says another length, the control is not offered. Zero: whatever it says.
    pub len: usize,
    pub shape: Shape,
}

pub enum Shape {
    /// One byte of the answer. The rest goes back as it was read.
    Byte { at: usize, options: &'static [(u8, &'static str)] },
    Toggle { at: usize },
    Number { at: usize, bytes: usize, min: i64, max: i64, unit: &'static str },
    /// Whole messages, filled with zeros. What is not `seen` in any answer shows the last one sent.
    Orders(&'static [Order]),
    /// Something it does once.
    Press(&'static [(&'static str, &'static [u8])]),
}

pub struct Order {
    pub label: &'static str,
    pub send: &'static [&'static [u8]],
    /// Bytes of the answer that say it is the current one.
    pub seen: &'static [(usize, u8)],
}

const fn order(label: &'static str, send: &'static [&'static [u8]], seen: &'static [(usize, u8)]) -> Order {
    Order { label, send, seen }
}

const RAZER: u128 = 0x23e49ed0_1178_4f31_ae52_d2fb8a8d3b48;
const LOGITECH: u128 = 0xffe52d21_8030_4e2c_82d9_f587d00540bd;
const LOGITECH_LIGHT: u128 = 0x63610682_5070_49ab_b8cc_b3855e8d221f;
const LOGITECH_MOTOR: u128 = 0x63610682_5070_49ab_b8cc_b3855e8d2256;
const LOGITECH_BRIO: u128 = 0x49e40215_f434_47fe_b158_0e885023e51b;
const ANKER: u128 = 0x41769ea2_04de_e347_8b2b_f4341aff003b;
const INSTA360: u128 = 0xfaf1672d_b71b_4793_8c91_7b1c9b7f95f8;
const OBSBOT: u128 = 0x9a1e7291_6843_4683_6d92_39bc7906ee49;
const ELGATO: u128 = 0xa8e5782b_36e6_4fa1_87f8_83e32b323124;

const FOV: &str = "Field of view";
const FOV_HELP: &str = "How much of the room fits in the picture.";
const HDR_HELP: &str = "Evens out very bright and very dark areas. It can lower the frame rate.";
const FRAMING_HELP: &str = "The camera follows you and frames you by itself.";
const LIGHT_HELP: &str = "The light that shows the camera is in use. Turning it off is not offered, so you always know when it is recording.";

/// Any Logitech camera with the unit. The light cannot be turned off from here: it is the only sign that the camera is recording.
const LIGHT: &[(u8, &str)] = &[(3, "Automatic"), (1, "Always on"), (2, "Blinking")];

struct Group {
    vid: u16,
    /// Empty: any of the brand that has the unit.
    pids: &'static [u16],
    extras: &'static [Extra],
}

const MODELS: &[Group] = &[
    // Razer Kiyo Pro.
    Group { vid: 0x1532, pids: &[0x0e05], extras: &[
        Extra { id: "x_fov", label: FOV, help: FOV_HELP, unit: RAZER, selector: 1, len: 8, shape: Shape::Orders(&[
            order("Wide", &[&[0xff, 1, 0, 3, 0]], &[]),
            order("Medium", &[&[0xff, 1, 0, 3, 1], &[0xff, 1, 1, 3, 1]], &[]),
            order("Narrow", &[&[0xff, 1, 0, 3, 2], &[0xff, 1, 1, 3, 2]], &[]),
        ]) },
        Extra { id: "x_hdr", label: "HDR", help: HDR_HELP, unit: RAZER, selector: 1, len: 8, shape: Shape::Orders(&[
            order("Off", &[&[0xff, 2, 0]], &[]), order("On", &[&[0xff, 2, 1]], &[]),
        ]) },
        Extra { id: "x_hdr_mode", label: "HDR mode", help: "", unit: RAZER, selector: 1, len: 8, shape: Shape::Orders(&[
            order("Dark", &[&[0xff, 7, 0]], &[]), order("Bright", &[&[0xff, 7, 1]], &[]),
        ]) },
        Extra { id: "x_focus", label: "Autofocus speed", help: "", unit: RAZER, selector: 1, len: 8, shape: Shape::Orders(&[
            order("Passive", &[&[0xff, 6, 1]], &[]), order("Responsive", &[&[0xff, 6, 0]], &[]),
        ]) },
        Extra { id: "x_save", label: "Save in the camera", help: "The camera keeps the settings of this group even on another computer.", unit: RAZER, selector: 1, len: 8, shape: Shape::Press(&[("Save", &[0xc0, 3, 0xa8])]) },
    ] },
    // Dell UltraSharp WB7022, made on the same base.
    Group { vid: 0x413c, pids: &[0xc015], extras: &[
        Extra { id: "x_fov", label: FOV, help: FOV_HELP, unit: RAZER, selector: 1, len: 8, shape: Shape::Orders(&[
            order("65°", &[&[0xff, 0x10, 1, 0x41]], &[]), order("78°", &[&[0xff, 0x10, 1, 0x4e]], &[]), order("90°", &[&[0xff, 0x10, 1, 0x5a]], &[]),
        ]) },
        Extra { id: "x_hdr", label: "HDR", help: HDR_HELP, unit: RAZER, selector: 1, len: 8, shape: Shape::Orders(&[
            order("Off", &[&[0xff, 0x11, 0]], &[]), order("On", &[&[0xff, 0x11, 1]], &[]),
        ]) },
        Extra { id: "x_framing", label: "Automatic framing", help: FRAMING_HELP, unit: RAZER, selector: 1, len: 8, shape: Shape::Orders(&[
            order("Off", &[&[0xff, 0x14, 1, 0]], &[]), order("On", &[&[0xff, 0x14, 1, 1]], &[]),
        ]) },
        Extra { id: "x_transition", label: "Smooth camera moves", help: "", unit: RAZER, selector: 1, len: 8, shape: Shape::Orders(&[
            order("Off", &[&[0xff, 0x14, 0x10, 0]], &[]), order("On", &[&[0xff, 0x14, 0x10, 1]], &[]),
        ]) },
        Extra { id: "x_tracking", label: "Tracking speed", help: "", unit: RAZER, selector: 1, len: 8, shape: Shape::Orders(&[
            order("Normal", &[&[0xff, 0x14, 0x11, 1]], &[]), order("Fast", &[&[0xff, 0x14, 0x11, 2]], &[]),
        ]) },
        Extra { id: "x_frame", label: "Frame size", help: "", unit: RAZER, selector: 1, len: 8, shape: Shape::Orders(&[
            order("Standard", &[&[0xff, 0x14, 0x12, 1]], &[]), order("Narrow", &[&[0xff, 0x14, 0x12, 2]], &[]),
        ]) },
    ] },
    // Logitech BRIO and the later ones with the same unit.
    Group { vid: 0x046d, pids: &[0x085e, 0x0943, 0x0946, 0x0919, 0x086b, 0x0944], extras: &[
        Extra { id: "x_fov", label: FOV, help: FOV_HELP, unit: LOGITECH_BRIO, selector: 5, len: 1, shape: Shape::Byte { at: 0, options: &[(2, "65°"), (1, "78°"), (0, "90°")] } },
    ] },
    // Logitech with a focus motor from before the standard control.
    Group { vid: 0x046d, pids: &[0x0809, 0x0990, 0x0991, 0x0994], extras: &[
        Extra { id: "x_motor", label: "Focus", help: "0 is far away and 255 is as close as it gets.", unit: LOGITECH_MOTOR, selector: 3, len: 6, shape: Shape::Number { at: 0, bytes: 1, min: 0, max: 255, unit: "" } },
    ] },
    // Logitech with a motor and positions saved in the camera.
    Group { vid: 0x046d, pids: &[0x0853, 0x0858, 0x085f, 0x0866, 0x0881, 0x0888, 0x0889], extras: &[
        Extra { id: "x_goto", label: "Go to a saved position", help: "", unit: LOGITECH, selector: 2, len: 1, shape: Shape::Press(&[
            ("1", &[0x0c]), ("2", &[0x0d]), ("3", &[0x0e]), ("4", &[0x0f]), ("5", &[0x10]), ("6", &[0x11]), ("7", &[0x12]), ("8", &[0x13]),
        ]) },
        Extra { id: "x_keep", label: "Save the position in the camera", help: "It replaces the one saved with that number.", unit: LOGITECH, selector: 2, len: 1, shape: Shape::Press(&[
            ("1", &[0x04]), ("2", &[0x05]), ("3", &[0x06]), ("4", &[0x07]), ("5", &[0x08]), ("6", &[0x09]), ("7", &[0x0a]), ("8", &[0x0b]),
        ]) },
    ] },
    Group { vid: 0x046d, pids: &[], extras: &[
        Extra { id: "x_light", label: "Activity light", help: LIGHT_HELP, unit: LOGITECH, selector: 9, len: 5, shape: Shape::Byte { at: 1, options: LIGHT } },
        Extra { id: "x_light", label: "Activity light", help: LIGHT_HELP, unit: LOGITECH_LIGHT, selector: 1, len: 3, shape: Shape::Byte { at: 0, options: LIGHT } },
        Extra { id: "x_pan", label: "Turn", help: "", unit: LOGITECH, selector: 1, len: 4, shape: Shape::Press(&[
            ("−8", &[0, 8, 0, 0]), ("−1", &[0, 1, 0, 0]), ("+1", &[0xff, 0xfe, 0, 0]), ("+8", &[0xff, 0xf7, 0, 0]),
        ]) },
        Extra { id: "x_tilt", label: "Tilt", help: "", unit: LOGITECH, selector: 1, len: 4, shape: Shape::Press(&[
            ("−3", &[0, 0, 0, 3]), ("−1", &[0, 0, 0, 1]), ("+1", &[0, 0, 0xff, 0xfe]), ("+3", &[0, 0, 0xff, 0xfc]),
        ]) },
        Extra { id: "x_center", label: "Center", help: "", unit: LOGITECH, selector: 2, len: 1, shape: Shape::Press(&[
            ("Turn", &[1]), ("Tilt", &[2]), ("Both", &[3]),
        ]) },
    ] },
    // AnkerWork C310.
    Group { vid: 0x291a, pids: &[0x3367], extras: &[
        Extra { id: "x_fov", label: FOV, help: FOV_HELP, unit: ANKER, selector: 0x10, len: 7, shape: Shape::Orders(&[
            order("65°", &[&[0, 1, 65]], &[(0, 0), (2, 65)]), order("78°", &[&[0, 1, 78]], &[(0, 0), (2, 78)]), order("95°", &[&[0, 1, 95]], &[(0, 0), (2, 95)]),
            order("Automatic", &[&[2, 1, 95]], &[(0, 2)]),
        ]) },
        Extra { id: "x_face_focus", label: "Focus on faces", help: "", unit: ANKER, selector: 0x1b, len: 1, shape: Shape::Toggle { at: 0 } },
        Extra { id: "x_face_exposure", label: "Expose for faces", help: "", unit: ANKER, selector: 0x0b, len: 2, shape: Shape::Toggle { at: 0 } },
        Extra { id: "x_face_level", label: "Brightness of faces", help: "35 is neutral.", unit: ANKER, selector: 0x0b, len: 2, shape: Shape::Number { at: 1, bytes: 1, min: 0, max: 100, unit: "" } },
        Extra { id: "x_noise", label: "Microphone noise reduction", help: "", unit: ANKER, selector: 0x1d, len: 1, shape: Shape::Toggle { at: 0 } },
        Extra { id: "x_pickup", label: "Microphone pickup", help: "", unit: ANKER, selector: 0x1f, len: 2, shape: Shape::Byte { at: 0, options: &[(0x5a, "90°"), (0, "360°")] } },
    ] },
    // Anker PowerConf C200.
    Group { vid: 0x291a, pids: &[0x3369], extras: &[
        Extra { id: "x_fov", label: FOV, help: FOV_HELP, unit: ANKER, selector: 0x10, len: 60, shape: Shape::Byte { at: 2, options: &[(65, "65°"), (78, "78°"), (95, "95°")] } },
        Extra { id: "x_mirror", label: "Mirror the picture", help: "", unit: ANKER, selector: 0x11, len: 60, shape: Shape::Toggle { at: 0 } },
        Extra { id: "x_hdr", label: "HDR", help: HDR_HELP, unit: ANKER, selector: 0x13, len: 60, shape: Shape::Toggle { at: 0 } },
    ] },
    // Insta360 Link and Link 2. Selectors 3, 4, 8, 10, 12, 13, 16, 17 and 23 are never written: serial number, USB mode and data nobody knows.
    Group { vid: 0x2e1a, pids: &[0x4c01, 0x4c04], extras: &[
        Extra { id: "x_mode", label: "Framing mode", help: FRAMING_HELP, unit: INSTA360, selector: 2, len: 56, shape: Shape::Orders(&[
            order("Normal", &[&mode(0)], &[(54, 0)]), order("Tracking", &[&mode(2)], &[(54, 2)]), order("Automatic composition", &[&mode(1)], &[(54, 1)]),
            order("Automatic framing", &[&mode(7)], &[(54, 7)]), order("Overhead", &[&mode(5)], &[(54, 5)]), order("Desk", &[&mode(6)], &[(54, 6)]),
        ]) },
        Extra { id: "x_frame", label: "How much of you it frames", help: "", unit: INSTA360, selector: 19, len: 0, shape: Shape::Byte { at: 0, options: &[(1, "Head"), (2, "Upper body"), (3, "Whole body")] } },
        Extra { id: "x_hdr", label: "HDR", help: HDR_HELP, unit: INSTA360, selector: 27, len: 0, shape: Shape::Orders(&[
            order("Off", &[&[0x0e, 0]], &[]), order("On", &[&[0x0e, 1]], &[]),
        ]) },
        Extra { id: "x_mirror", label: "Mirror the picture", help: "", unit: INSTA360, selector: 27, len: 0, shape: Shape::Orders(&[
            order("Off", &[&[0x0b, 0]], &[]), order("On", &[&[0x0b, 1]], &[]),
        ]) },
        Extra { id: "x_zoom", label: "Automatic zoom", help: "", unit: INSTA360, selector: 27, len: 0, shape: Shape::Orders(&[
            order("Off", &[&[0x1c, 0]], &[]), order("On", &[&[0x1c, 1]], &[]),
        ]) },
        Extra { id: "x_noise", label: "Microphone noise reduction", help: "", unit: INSTA360, selector: 7, len: 1, shape: Shape::Toggle { at: 0 } },
    ] },
    // OBSBOT Tiny 2 and Tiny 2 Lite.
    Group { vid: 0x3564, pids: &[0xfef8, 0xfef9], extras: &[
        Extra { id: "x_mode", label: "Framing mode", help: FRAMING_HELP, unit: OBSBOT, selector: 6, len: 60, shape: Shape::Orders(&[
            order("Off", &[&[0x16, 2, 0, 0]], &[(0x18, 0), (0x1c, 0)]),
            order("One person", &[&[0x16, 2, 2, 0]], &[(0x18, 2), (0x1c, 0)]),
            order("Upper body", &[&[0x16, 2, 2, 1]], &[(0x18, 2), (0x1c, 1)]),
            order("Close-up", &[&[0x16, 2, 2, 2]], &[(0x18, 2), (0x1c, 2)]),
            order("Without the head", &[&[0x16, 2, 2, 3]], &[(0x18, 2), (0x1c, 3)]),
            order("Lower body", &[&[0x16, 2, 2, 4]], &[(0x18, 2), (0x1c, 4)]),
            order("Group", &[&[0x16, 2, 1, 0]], &[(0x18, 1), (0x1c, 0)]),
            order("Hand", &[&[0x16, 2, 3, 0]], &[(0x18, 3), (0x1c, 0)]),
            order("Whiteboard", &[&[0x16, 2, 4, 0]], &[(0x18, 4), (0x1c, 0)]),
            order("Desk", &[&[0x16, 2, 5, 0]], &[(0x18, 5), (0x1c, 0)]),
        ]) },
        Extra { id: "x_fov", label: FOV, help: FOV_HELP, unit: OBSBOT, selector: 6, len: 60, shape: Shape::Orders(&[
            order("65°", &[&[4, 1, 3]], &[]), order("78°", &[&[4, 1, 2]], &[]), order("86°", &[&[4, 1, 1]], &[]),
        ]) },
        Extra { id: "x_hdr", label: "HDR", help: HDR_HELP, unit: OBSBOT, selector: 6, len: 60, shape: Shape::Orders(&[
            order("Off", &[&[1, 1, 0]], &[(6, 0)]), order("On", &[&[1, 1, 1]], &[(6, 1)]),
        ]) },
        Extra { id: "x_face_exposure", label: "Expose for faces", help: "", unit: OBSBOT, selector: 6, len: 60, shape: Shape::Orders(&[
            order("Off", &[&[3, 1, 0]], &[]), order("On", &[&[3, 1, 1]], &[]),
        ]) },
    ] },
    // OBSBOT Meet SE. Asleep it takes the orders and ignores them.
    Group { vid: 0x3564, pids: &[0xfefe], extras: &[
        Extra { id: "x_mode", label: "Framing mode", help: "The camera follows you and frames you by itself. It only changes while something uses the camera.", unit: OBSBOT, selector: 6, len: 60, shape: Shape::Orders(&[
            order("Off", &[&[0, 1, 0]], &[(0x20, 0)]),
            order("Upper body", &[&[0, 1, 2], &[0x0d, 2, 1, 1]], &[(0x20, 0x11)]),
            order("Close-up", &[&[0, 1, 2], &[0x0d, 2, 1, 0]], &[(0x20, 0x10)]),
            order("Group", &[&[0, 1, 2], &[0x0d, 2, 0, 0xff]], &[(0x20, 0xff)]),
        ]) },
    ] },
    // Elgato Facecam. Steps of 50 microseconds.
    Group { vid: 0x0fd9, pids: &[0x0078], extras: &[
        Extra { id: "x_shutter", label: "Shutter time", help: "It only takes effect with automatic exposure off. The brightness control is what Elgato calls ISO.", unit: ELGATO, selector: 20, len: 4, shape: Shape::Number { at: 0, bytes: 4, min: 1, max: 5000, unit: "50us" } },
    ] },
];

/// Record that changes the framing of the Link without moving it: 361.0° means that an axis stays where it is.
const fn mode(n: u8) -> [u8; 56] {
    let mut b = [0; 56];
    b[0] = n;
    let keep = 3610i32.to_le_bytes();
    let mut i = 0;
    while i < 12 {
        b[38 + i] = keep[i % 4];
        i += 1;
    }
    let pitch = (-450i16).to_le_bytes();
    (b[52], b[53]) = (pitch[0], pitch[1]);
    b
}

/// The extras a camera could have. Whether it really does, its unit says.
pub fn extras((vid, pid): (u16, u16)) -> impl Iterator<Item = &'static Extra> {
    MODELS.iter().filter(move |g| g.vid == vid && (g.pids.is_empty() || g.pids.contains(&pid))).flat_map(|g| g.extras)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sound() {
        for g in MODELS {
            for x in g.extras {
                assert!(x.id.starts_with("x_"));
                let fits = |n: usize| x.len == 0 || n <= x.len;
                match &x.shape {
                    Shape::Byte { at, .. } | Shape::Toggle { at } => assert!(fits(at + 1), "{}", x.id),
                    Shape::Number { at, bytes, min, max, .. } => assert!(fits(at + bytes) && min < max, "{}", x.id),
                    Shape::Orders(all) => assert!(all.iter().all(|o| o.send.iter().all(|m| fits(m.len())) && o.seen.iter().all(|(at, _)| fits(at + 1))), "{}", x.id),
                    Shape::Press(all) => assert!(all.iter().all(|(_, m)| fits(m.len())), "{}", x.id),
                }
                // Serial number, USB mode and blocks nobody knows of the Link.
                assert!(x.unit != INSTA360 || [2, 7, 19, 27].contains(&x.selector));
            }
        }
        assert!(!LIGHT.iter().any(|(v, _)| *v == 0));
        // `<iii` at 38 and `<h` at 52, as in link2ctl.
        assert_eq!(mode(7)[..2], [7, 0]);
        assert_eq!(mode(7)[38..54], [0x1a, 0x0e, 0, 0, 0x1a, 0x0e, 0, 0, 0x1a, 0x0e, 0, 0, 0, 0, 0x3e, 0xfe]);
    }
}
