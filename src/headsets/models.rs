// SPDX-FileCopyrightText: 2015 Terri Cain and OpenRazer contributors
// SPDX-FileCopyrightText: 2021 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Models, each with its HID collection and protocol.

use super::{At::*, Model, Proto::{self, *}, asus::Variant as Rog, blackshark::{self, Family}, corsair::Variant::*, dac::{Chip, Fiio, Variant as D}, hyperx::Variant::*, jbl::Variant::*, logitech::Variant::{self as Lg, *}, mchose::Variant as Mc, others::{Mic, Variant::*}, razer::Variant::{self as Rz, *}, sony::Variant::*, steelseries::Variant::{self as Ss, *}, turtle::Variant::*};

const fn m(vid: u16, pid: u16, name: &'static str, at: super::At, proto: Proto) -> Model {
    Model { vid, pid, name, at, proto }
}

const fn walkplay(pid: u16, name: &'static str, chip: Chip, bands: u8, min: i8, max: i8) -> Model {
    m(0x3302, pid, name, Usage(0x0c, 1), Dac(D::Walkplay(chip, bands, min, max)))
}

const fn fiio(vid: u16, pid: u16, name: &'static str, interface: i32, v: Fiio) -> Model {
    m(vid, pid, name, Interface(interface), Dac(D::Fiio(v)))
}

const fn arctis(pid: u16, name: &'static str, at: super::At, v: Ss) -> Model {
    m(0x1038, pid, name, at, SteelSeries(v))
}

const fn nova(pid: u16, name: &'static str, v: Ss) -> Model {
    arctis(pid, name, Usage(0xffc0, 1), v)
}

const fn void(pid: u16, name: &'static str, hs70: bool) -> Model {
    m(0x1b1c, pid, name, Usage(0xffc5, 1), Corsair(Void { hs70 }))
}

const fn virtuoso(pid: u16, name: &'static str, wired: bool, sidetone: bool) -> Model {
    m(0x1b1c, pid, name, Usage(0xff42, 1), Corsair(Virtuoso { wired, sidetone }))
}

const fn jabra(pid: u16, name: &'static str, usage: u16, address: u8) -> Model {
    m(0x0b0e, pid, name, Usage(0xff00, usage), Other(Jabra { address }))
}

const fn maxwell(pid: u16, name: &'static str, first: bool) -> Model {
    m(0x3329, pid, name, Usage(0xff13, 1), Audeze { first })
}

const fn hyperx(vid: u16, pid: u16, name: &'static str, at: super::At, v: super::hyperx::Variant) -> Model {
    m(vid, pid, name, at, HyperX(v))
}

const fn other(vid: u16, pid: u16, name: &'static str, at: super::At, v: super::others::Variant) -> Model {
    m(vid, pid, name, at, Other(v))
}

const fn logi(pid: u16, name: &'static str, at: super::At, v: Lg) -> Model {
    m(0x046d, pid, name, at, Logitech(v))
}

const fn kraken(pid: u16, name: &'static str, v: Rz) -> Model {
    m(0x1532, pid, name, Exact(0x0c, 1, 3), Razer(v))
}

const fn kraken4(pid: u16, name: &'static str, leds: u8, wireless: bool) -> Model {
    m(0x1532, pid, name, Exact(0xff14, 1, 5), Razer(V4 { leds, wireless }))
}

const fn blackshark(pid: u16, name: &'static str, at: super::At, family: Family, dongle: bool) -> Model {
    m(0x1532, pid, name, at, BlackShark(blackshark::Variant { family, dongle }))
}

const KYLIE: Rz = Memory { effect: 0x172d, color: Some(0x1741) };
const RAINIE: Rz = Memory { effect: 0x1008, color: Some(0x15de) };
const CLASSIC: Rz = Memory { effect: 0x1008, color: None };
const QUARTERS: Ss = Nova7 { percent: false, mix: true };
const PERCENT: Ss = Nova7 { percent: true, mix: true };

pub const MODELS: &[Model] = &[
    arctis(0x12b3, "SteelSeries Arctis 1 Wireless", Usage(0xff43, 0x0202), Arctis1),
    arctis(0x12b6, "SteelSeries Arctis 1 Wireless (Xbox)", Usage(0xff43, 0x0202), Arctis1),
    arctis(0x12d0, "SteelSeries Arctis 1 Wireless Cyberpunk 2077", Usage(0xff43, 0x0202), Arctis1),
    arctis(0x12d2, "SteelSeries Arctis 1 Wireless Cyberpunk 2077 (Xbox)", Usage(0xff43, 0x0202), Arctis1),
    arctis(0x1250, "SteelSeries Arctis 5", Usage(0x0c, 1), Arctis5 { lights: true }),
    arctis(0x1251, "SteelSeries Arctis 5 Dota 2 Edition", Usage(0x0c, 1), Arctis5 { lights: true }),
    arctis(0x12a8, "SteelSeries Arctis 5 PUBG Edition", Usage(0x0c, 1), Arctis5 { lights: true }),
    arctis(0x12aa, "SteelSeries Arctis 5 (2018)", Usage(0x0c, 1), Arctis5 { lights: true }),
    arctis(0x12d7, "SteelSeries Arctis 7X", Usage(0xff43, 0x0202), Arctis1),
    arctis(0x12d5, "SteelSeries Arctis 7P", Usage(0xff43, 0x0202), Arctis1),
    arctis(0x1260, "SteelSeries Arctis 7", Usage(0xff43, 0x0202), Arctis7),
    arctis(0x12ad, "SteelSeries Arctis 7 (2019)", Usage(0xff43, 0x0202), Arctis7),
    arctis(0x1252, "SteelSeries Arctis Pro (2019)", Usage(0x0c, 1), Arctis5 { lights: false }),
    nova(0x1280, "SteelSeries Arctis Pro + GameDAC", GameDac),
    arctis(0x1229, "SteelSeries Siberia 350", Interface(3), Siberia350),
    nova(0x220e, "SteelSeries Arctis 7+", Arctis7Plus),
    nova(0x2212, "SteelSeries Arctis 7+ (PS5)", Arctis7Plus),
    nova(0x2216, "SteelSeries Arctis 7+ (Xbox)", Arctis7Plus),
    nova(0x2236, "SteelSeries Arctis 7+ Destiny", Arctis7Plus),
    arctis(0x12c2, "SteelSeries Arctis 9", Interface(0), Arctis9),
    arctis(0x12c4, "SteelSeries Arctis 9 (later revision)", Interface(0), Arctis9),
    arctis(0x1290, "SteelSeries Arctis Pro Wireless", Interface(0), ArctisPro),
    nova(0x230a, "SteelSeries Arctis GameBuds", GameBuds),
    nova(0x2317, "SteelSeries Arctis GameBuds X", GameBuds),
    nova(0x12ec, "SteelSeries Arctis Nova 3", Nova3),
    nova(0x2269, "SteelSeries Arctis Nova 3P Wireless", Nova3P),
    nova(0x226d, "SteelSeries Arctis Nova 3X Wireless", Nova3P),
    nova(0x12f2, "SteelSeries Arctis Nova 4", Nova4),
    nova(0x12f6, "SteelSeries Arctis Nova 4X", Nova4),
    nova(0x2232, "SteelSeries Arctis Nova 5", Nova5),
    nova(0x2253, "SteelSeries Arctis Nova 5X", Nova5),
    nova(0x2255, "SteelSeries Arctis Nova 5X", Nova5),
    nova(0x2264, "SteelSeries Arctis Nova 5X (white)", Nova5),
    nova(0x2202, "SteelSeries Arctis Nova 7", QUARTERS),
    nova(0x22a1, "SteelSeries Arctis Nova 7", Nova7Gen2 { mix: true }),
    nova(0x227e, "SteelSeries Arctis Nova 7 Gen 2", Nova7Gen2 { mix: true }),
    nova(0x2206, "SteelSeries Arctis Nova 7X", QUARTERS),
    nova(0x2258, "SteelSeries Arctis Nova 7X v2", PERCENT),
    nova(0x229e, "SteelSeries Arctis Nova 7X v2", Nova7Gen2 { mix: true }),
    nova(0x22ad, "SteelSeries Arctis Nova 7X v2", Nova7Gen2 { mix: true }),
    nova(0x22a4, "SteelSeries Arctis Nova 7X", QUARTERS),
    nova(0x22a5, "SteelSeries Arctis Nova 7X", Nova7Gen2 { mix: true }),
    nova(0x223a, "SteelSeries Arctis Nova 7 Diablo IV", QUARTERS),
    nova(0x22a9, "SteelSeries Arctis Nova 7 Diablo IV", Nova7Gen2 { mix: true }),
    nova(0x227a, "SteelSeries Arctis Nova 7 WoW", QUARTERS),
    nova(0x22ab, "SteelSeries Arctis Nova 7 WoW v2", Nova7Gen2 { mix: true }),
    nova(0x220a, "SteelSeries Arctis Nova 7P", Nova7 { percent: false, mix: false }),
    nova(0x22a7, "SteelSeries Arctis Nova 7P v2", Nova7Gen2 { mix: false }),
    nova(0x2298, "SteelSeries Arctis Nova 7P v2", Nova7Gen2 { mix: false }),
    arctis(0x12e0, "SteelSeries Arctis Nova Pro Wireless", Interface(4), NovaPro),
    arctis(0x12e5, "SteelSeries Arctis Nova Pro Wireless X", Interface(4), NovaPro),
    arctis(0x225d, "SteelSeries Arctis Nova Pro Wireless X (white)", Interface(4), NovaPro),
    nova(0x12cb, "SteelSeries Arctis Nova Pro", NovaProWired),
    nova(0x12fa, "SteelSeries Arctis Nova Pro (later revision)", NovaProWired),
    nova(0x12cd, "SteelSeries Arctis Nova Pro (Xbox)", NovaProWired),
    nova(0x2244, "SteelSeries Arctis Nova Elite", NovaElite),
    nova(0x2270, "SteelSeries Arctis Nova Elite (Sage & Gold)", NovaElite),
    nova(0x2272, "SteelSeries Arctis Nova Elite", NovaElite),
    nova(0x2290, "SteelSeries Arctis Nova Pro Omni", NovaProOmni),
    hyperx(0x03f0, 0x0696, "HyperX Cloud II Wireless", Usage(0xff90, 0x0303), Cloud2),
    hyperx(0x03f0, 0x018b, "HyperX Cloud II Wireless", Usage(0xff90, 0x0303), Cloud2),
    hyperx(0x0951, 0x1718, "HyperX Cloud II Wireless (Kingston)", Interface(0), Cloud2Kingston),
    hyperx(0x0951, 0x16ea, "HyperX Cloud Flight S", Usage(0xff13, 1), Cloud2Kingston),
    hyperx(0x0951, 0x16eb, "HyperX Cloud Flight S", Usage(0xff13, 1), Cloud2Kingston),
    hyperx(0x03f0, 0x0d93, "HyperX Cloud Stinger 2 Wireless", Usage(0xff90, 0x0303), Stinger2),
    hyperx(0x03f0, 0x0995, "HyperX Cloud II Core Wireless", Private, Cloud2Core),
    hyperx(0x03f0, 0x069f, "HyperX Cloud II Core Wireless", Private, Cloud2Core),
    hyperx(0x03f0, 0x0ac1, "HyperX Cloud Flight 2 Wireless", Usage(0xff90, 0xff00), CloudFlight2),
    hyperx(0x03f0, 0x089d, "HyperX Cloud III", Interface(0), Cloud3),
    hyperx(0x03f0, 0x03cc, "HyperX Cloud III (2026)", Interface(0), Cloud3),
    hyperx(0x03f0, 0x02cc, "HyperX Cloud III S Wireless", Usage(0x01c0, 1), Cloud3S),
    hyperx(0x03f0, 0x06be, "HyperX Cloud III S Wireless", Usage(0x01c0, 1), Cloud3S),
    hyperx(0x03f0, 0x05b7, "HyperX Cloud III Wireless", Usage(0xff13, 1), Cloud3Wireless),
    hyperx(0x03f0, 0x0fcc, "HyperX Cloud III Wireless", Usage(0xff13, 1), Cloud3Wireless),
    hyperx(0x03f0, 0x0c9d, "HyperX Cloud III Wireless", Usage(0xff13, 1), Cloud3Wireless),
    hyperx(0x03f0, 0x098d, "HyperX Cloud Alpha Wireless", Interface(0), CloudAlpha),
    hyperx(0x03f0, 0x08be, "HyperX Cloud Alpha 2 Wireless", Usage(0xff13, 0xff00), CloudAlpha2),
    hyperx(0x0951, 0x16ed, "HyperX Cloud Alpha S", Usage(0xff13, 1), CloudAlphaS),
    hyperx(0x0951, 0x16c4, "HyperX Cloud Flight", Interface(0), CloudFlight),
    hyperx(0x0951, 0x1723, "HyperX Cloud Flight", Interface(0), CloudFlight),
    hyperx(0x0951, 0x1749, "HyperX Cloud Flight", Interface(0), CloudFlight),
    hyperx(0x03f0, 0x0c8c, "HyperX Cloud Flight", Interface(0), CloudFlight),
    hyperx(0x03f0, 0x0e90, "HyperX Cloud Flight", Interface(0), CloudFlight),
    hyperx(0x0951, 0x171f, "HyperX QuadCast S", Usage(0xff90, 0xff00), QuadCastS),
    hyperx(0x03f0, 0x0f8b, "HyperX QuadCast S", Usage(0xff90, 0xff00), QuadCastS),
    hyperx(0x03f0, 0x068c, "HyperX QuadCast S", Usage(0xff90, 0xff00), QuadCastS),
    hyperx(0x03f0, 0x0294, "HyperX QuadCast S", Usage(0xff90, 0xff00), QuadCastS),
    hyperx(0x03f0, 0x028c, "HyperX QuadCast S", Usage(0xff90, 0xff00), QuadCastS),
    hyperx(0x03f0, 0x048c, "HyperX QuadCast S", Usage(0xff90, 0xff00), QuadCastS),
    hyperx(0x03f0, 0x0d8b, "HyperX QuadCast S", Usage(0xff90, 0xff00), QuadCastS),
    hyperx(0x03f0, 0x098c, "HyperX DuoCast", Usage(0xff90, 0xff00), QuadCastS),
    hyperx(0x03f0, 0x09af, "HyperX QuadCast 2", Interface(0), QuadCast2),
    hyperx(0x03f0, 0x07b4, "HyperX QuadCast 2 (controls)", Usage(0xffc0, 1), QuadCast2Mic),
    hyperx(0x03f0, 0x02b5, "HyperX QuadCast 2 S", Exact(0xff13, 0xff00, 1), QuadCast2S),
    void(0x1b1c, "Corsair Void or HS", false),
    void(0x1b27, "Corsair Void or HS", false),
    void(0x0a14, "Corsair Void or HS", false),
    void(0x0a16, "Corsair Void or HS", false),
    void(0x0a17, "Corsair Void or HS", false),
    void(0x0a1d, "Corsair Void or HS", false),
    void(0x0a1a, "Corsair Void or HS", false),
    void(0x1b2a, "Corsair Void or HS", false),
    void(0x1b23, "Corsair Void or HS", false),
    void(0x1b29, "Corsair Void or HS", false),
    void(0x0a55, "Corsair Void or HS", false),
    void(0x0a51, "Corsair Void or HS", false),
    void(0x0a52, "Corsair Void or HS", false),
    void(0x0a2b, "Corsair Void or HS", false),
    void(0x0a75, "Corsair Void or HS", false),
    void(0x0a56, "Corsair Void or HS", false),
    void(0x0a38, "Corsair HS70 Wireless", true),
    void(0x0a4f, "Corsair HS70 Pro Wireless", true),
    m(0x1b1c, 0x2a08, "Corsair Void Wireless V2", Interface(4), Corsair(V2 { max: false })),
    m(0x1b1c, 0x2a02, "Corsair Virtuoso Max Wireless", Interface(4), Corsair(V2 { max: true })),
    m(0x1b1c, 0x0a97, "Corsair HS80 Max Wireless", Interface(4), Corsair(V2 { max: false })),
    m(0x1b1c, 0x2a05, "Corsair Void Max Wireless V2 (Xbox)", Interface(3), Corsair(V2 { max: false })),
    m(0x1b1c, 0x2a12, "Corsair Void Max Wireless V2", Interface(3), Corsair(V2 { max: false })),
    m(0x1b1c, 0x2a03, "Corsair Virtuoso Max Wireless (Xbox)", Interface(4), Corsair(V2 { max: true })),
    m(0x1b1c, 0x2a0f, "Corsair HS80 Max Wireless", Interface(4), Corsair(V2 { max: false })),
    m(0x1b1c, 0x2a0c, "Corsair HS80 Max Wireless (Xbox)", Interface(3), Corsair(V2 { max: false })),
    m(0x1b1c, 0x2a1a, "Corsair HS80 Max Wireless V2", Interface(3), Corsair(V2 { max: false })),
    m(0x1b1c, 0x0a8f, "Corsair HS55 Wireless", Interface(3), Corsair(V2 { max: false })),
    virtuoso(0x0a40, "Corsair Virtuoso SE", false, false),
    virtuoso(0x0a3f, "Corsair Virtuoso SE (wired)", false, false),
    virtuoso(0x0a42, "Corsair Virtuoso Wireless", false, false),
    virtuoso(0x0a44, "Corsair Virtuoso Wireless", false, false),
    virtuoso(0x0a41, "Corsair Virtuoso Wireless (wired)", true, false),
    virtuoso(0x0a43, "Corsair Virtuoso Wireless (wired)", true, false),
    virtuoso(0x0a64, "Corsair Virtuoso XT", false, true),
    virtuoso(0x0a62, "Corsair Virtuoso XT (wired)", true, true),
    virtuoso(0x0a3e, "Corsair Virtuoso SE", false, false),
    virtuoso(0x0a3d, "Corsair Virtuoso SE (wired)", false, false),
    virtuoso(0x0a6b, "Corsair HS80 RGB Wireless", false, false),
    virtuoso(0x0a73, "Corsair HS80 RGB Wireless", false, false),
    virtuoso(0x0a69, "Corsair HS80 RGB Wireless (wired)", true, false),
    m(0x054c, 0x0ebf, "Sony INZONE H5", Usage(0xff04, 2), Sony(InzoneH5)),
    m(0x054c, 0x0fa8, "Sony INZONE H9 II", Usage(0xff04, 1), Sony(InzoneH9Ii)),
    m(0x054c, 0x0ec2, "Sony INZONE Buds", Usage(0xff04, 1), Sony(InzoneBuds)),
    m(0x054c, 0x0d5e, "Sony PULSE 3D", Usage(0xff01, 0x20), Sony(Pulse3D)),
    maxwell(0x4b19, "Audeze Maxwell", true),
    maxwell(0x4b18, "Audeze Maxwell (Xbox)", true),
    maxwell(0x4b1e, "Audeze Maxwell (Xbox, wired)", true),
    maxwell(0x4b29, "Audeze Maxwell 2", false),
    maxwell(0x4b28, "Audeze Maxwell 2 (Xbox)", false),
    maxwell(0x4ba9, "Audeze Maxwell 2 ANC", false),
    other(0x1e7d, 0x3a37, "ROCCAT Elo 7.1 Air", Interface(0), RoccatEloAir),
    other(0x1e7d, 0x3a34, "ROCCAT Elo 7.1 USB", Interface(0), RoccatEloUsb),
    other(0x1395, 0x0303, "EPOS H3PRO Hybrid", Usage(0xffff, 1), Epos { dongle: true }),
    other(0x1395, 0x0101, "EPOS H3PRO Hybrid (wired)", Usage(0xffff, 1), Epos { dongle: false }),
    jabra(0x2517, "Jabra Evolve2 65 Flex", 1, 8),
    jabra(0x2518, "Jabra Evolve2 65 Flex", 1, 8),
    jabra(0x2519, "Jabra Evolve2 65 Flex", 1, 8),
    jabra(0x2546, "Jabra Evolve3 75", 5, 8),
    jabra(0x2547, "Jabra Evolve3 75", 5, 8),
    jabra(0x2548, "Jabra Evolve3 75", 5, 8),
    jabra(0x24c7, "Jabra Link 380", 1, 4),
    jabra(0x24c8, "Jabra Link 380", 1, 4),
    jabra(0x24c9, "Jabra Link 380", 1, 4),
    jabra(0x24ca, "Jabra Link 380", 1, 4),
    jabra(0x2e50, "Jabra Link 390", 5, 4),
    jabra(0x2e51, "Jabra Link 390", 5, 4),
    jabra(0x2e56, "Jabra Link 390", 5, 4),
    jabra(0x2e57, "Jabra Link 390", 5, 4),
    other(0x047f, 0x02ee, "Plantronics BT600 (Voyager 8200 UC)", Usage(0xffa2, 3), Poly { bt600: true }),
    other(0x047f, 0x02e6, "Poly BT700 (Voyager Focus 2)", Usage(0xffa2, 3), Poly { bt600: false }),
    other(0x17ef, 0xa07d, "Lenovo Wireless VoIP", Usage(0xff07, 0x0222), Lenovo),
    other(0x3142, 0x01a8, "FIFINE AM8 Pro", Usage(0xff00, 0x55aa), FifineMic(Mic::Am8Pro)),
    other(0x3142, 0xa009, "FIFINE AM9", Usage(0xff00, 0x55aa), FifineMic(Mic::Am9)),
    other(0x3142, 0x02a9, "FIFINE A9", Usage(0xff00, 0x55aa), FifineMic(Mic::A9)),
    other(0x3142, 0x01a9, "FIFINE A9", Usage(0xff00, 0x55aa), FifineMic(Mic::A9)),
    other(0x3142, 0x0a68, "FIFINE AM68", Usage(0xff00, 0x55aa), FifineMic(Mic::Am68)),
    other(0x3142, 0x00c3, "FIFINE HT6", Usage(0xff90, 1), Fifine),
    m(0x3837, 0x6045, "MCHOSE X9", Usage(0xff90, 1), Mchose(Mc::Plain { lights: true })),
    m(0x291d, 0x385d, "MCHOSE V9 Pro", Usage(0xff90, 1), Mchose(Mc::Plain { lights: false })),
    m(0x3837, 0x600d, "MCHOSE V9 Turbo", Private, Mchose(Mc::Turbo)),
    m(0x3837, 0x600a, "MCHOSE V9 Turbo+", Private, Mchose(Mc::Turbo)),
    m(0x3837, 0x6011, "MCHOSE V9 Pro 2", Private, Mchose(Mc::Framed)),
    m(0x3837, 0x6013, "MCHOSE R9", Private, Mchose(Mc::Framed)),
    m(0x3837, 0x6008, "MCHOSE V9 Turbo+ charging dock", Private, Mchose(Mc::Dock)),
    other(0x373b, 0x12d6, "ATK Neptune N9 V2 Ultra", Usage(0xff90, 1), Atk),
    other(0x35d8, 0x0133, "Moondrop GM01 Pro", Exact(0x0c, 1, 3), Moondrop),
    m(0x0b05, 0x1afa, "ASUS ROG Delta II", Page(0xff00), Asus(Rog::DeltaII)),
    m(0x0b05, 0x1d41, "ASUS ROG Delta II KJP", Page(0xff00), Asus(Rog::DeltaII)),
    m(0x0b05, 0x1b84, "ASUS ROG Pelta", Page(0xff00), Asus(Rog::Pelta)),
    m(0x0b05, 0x1ad3, "ASUS ROG Cetra True Wireless SpeedNova", Page(0xff00), Asus(Rog::SpeedNova)),
    m(0x0b05, 0x195b, "ASUS ROG Clavis", Page(0xff00), Asus(Rog::Clavis)),
    m(0x0b05, 0x1943, "ASUS ROG Delta S", Page(0xff00), Asus(Rog::DeltaS)),
    m(0x0b05, 0x1965, "ASUS ROG Cetra RGB", Page(0xff53), Asus(Rog::CetraRgb)),
    other(0x413c, 0xa515, "Alienware AW920H", Usage(0xff13, 1), Alienware),
    other(0x0b05, 0x1a31, "ASUS ROG Delta S Wireless", Page(0xff00), RogDelta),
    m(0x10f5, 0x004b, "Turtle Beach Stealth 600 Gen 2 USB", Usage(0xff13, 1), Turtle(Stealth600 { wired: false })),
    m(0x10f5, 0x004c, "Turtle Beach Stealth 600 Gen 2 USB (Xbox)", Usage(0xff13, 1), Turtle(Stealth600 { wired: false })),
    m(0x10f5, 0x0049, "Turtle Beach Stealth 600 Gen 2 USB (wired)", Usage(0xff13, 1), Turtle(Stealth600 { wired: true })),
    m(0x10f5, 0x2251, "Turtle Beach Stealth 700 Gen 3", Usage(0xff13, 1), Turtle(Stealth700)),
    m(0x10f5, 0x2287, "Turtle Beach Stealth Pro II (PC)", Usage(0xff13, 1), Turtle(StealthPro2)),
    m(0x10f5, 0x2288, "Turtle Beach Stealth Pro II (PC)", Usage(0xff13, 1), Turtle(StealthPro2)),
    m(0x10f5, 0x2289, "Turtle Beach Stealth Pro II (PC, wired)", Usage(0xff13, 1), Turtle(StealthPro2)),
    m(0x10f5, 0x2283, "Turtle Beach Stealth Pro II (Xbox)", Usage(0xff13, 1), Turtle(StealthPro2)),
    m(0x10f5, 0x229b, "Turtle Beach Stealth Pro II (Xbox)", Usage(0xff13, 1), Turtle(StealthPro2)),
    m(0x10f5, 0x229e, "Turtle Beach Stealth Pro II (Xbox, wired)", Usage(0xff13, 1), Turtle(StealthPro2)),
    other(0x041e, 0x3256, "Creative Sound BlasterX G6", Interface(4), CreativeG6),
    other(0x2d99, 0xa106, "Edifier Halo PixelBar", Exact(0xff14, 1, 4), EdifierHalo),
    logi(0x0af7, "Logitech G PRO X 2 LIGHTSPEED", Exact(0xffa0, 1, 3), ProX2),
    logi(0x0b45, "Logitech G PRO X 3 LIGHTSPEED", Exact(0xffa0, 1, 3), ProX3),
    logi(0x0b18, "Logitech G522 LIGHTSPEED", Exact(0xffa0, 1, 3), G522),
    logi(0x0b21, "Logitech G325 LIGHTSPEED", Exact(0xffa0, 1, 3), G325),
    logi(0x0b35, "Logitech ASTRO A20 X", Exact(0xffa0, 1, 5), A20x { wired: false }),
    logi(0x0b2e, "Logitech ASTRO A20 X (wired)", Exact(0xffa0, 1, 3), A20x { wired: true }),
    logi(0x0b1c, "Logitech ASTRO A50 Gen 5", Exact(0xff32, 0x74, 8), A50Gen5),
    logi(0x0b0b, "Logitech ASTRO A50 X", Usage(0xff32, 0x74), A50X),
    m(0x9886, 0x002c, "ASTRO A50 Gen 4", Exact(0xff32, 0x74, 6), Logitech(A50Gen4)),
    m(0x9886, 0x002a, "ASTRO A50 Gen 4", Page(0xff32), Logitech(A50Gen4)),
    m(0x9886, 0x0038, "ASTRO MixAmp Pro TR", Exact(0xff32, 0x74, 6), Logitech(MixAmp)),
    logi(0x0ac4, "Logitech G535", Exact(0x0c, 1, 3), G535),
    logi(0x0a1f, "Logitech G930", Usage(0xff00, 1), G930),
    logi(0x0aad, "Logitech Zone Wired", Interface(0), Zone),
    logi(0x0ade, "Logitech Zone 750", Interface(0), Zone),
    kraken(0x0501, "Razer Kraken 7.1", CLASSIC),
    kraken(0x0506, "Razer Kraken 7.1", CLASSIC),
    kraken(0x0504, "Razer Kraken 7.1 Chroma", RAINIE),
    kraken(0x0510, "Razer Kraken 7.1 V2", KYLIE),
    kraken(0x0520, "Razer Kraken Tournament Edition", KYLIE),
    kraken(0x0527, "Razer Kraken Ultimate", KYLIE),
    kraken(0x0533, "Razer Kraken V3 HyperSense", V3 { leds: 1, breathing: true }),
    kraken(0x0537, "Razer Kraken V3 X", V3 { leds: 1, breathing: false }),
    kraken(0x0549, "Razer Kraken V3", V3 { leds: 1, breathing: false }),
    kraken(0x0554, "Razer Kraken Kitty V2 Pro", V3 { leds: 4, breathing: false }),
    kraken(0x0560, "Razer Kraken Kitty Black Edition V2", V3 { leds: 4, breathing: false }),
    kraken4(0x056b, "Razer Kraken V4 (wired)", 9, false),
    kraken4(0x056c, "Razer Kraken V4", 9, true),
    kraken4(0x0587, "Razer Kraken Kitty V3 Pro (wired)", 10, false),
    kraken4(0x0588, "Razer Kraken Kitty V3 Pro", 10, true),
    m(0x1532, 0x0f19, "Razer Kraken Kitty Edition", Exact(1, 3, 1), Razer(Kitty { led: 0, tid: 0x1f })),
    m(0x1532, 0x0f03, "Razer Tiamat 7.1 V2", Interface(0), Razer(Kitty { led: 5, tid: 0x3f })),
    blackshark(0x0565, "Razer BlackShark V2 HyperSpeed", Page(0xff14), Family::V2, true),
    blackshark(0x0566, "Razer BlackShark V2 HyperSpeed (wired)", Page(0xff14), Family::V2, false),
    blackshark(0x056e, "Razer BlackShark V2 HyperSpeed (wired)", Page(0xff14), Family::V2, false),
    blackshark(0x057a, "Razer BlackShark V3", Exact(0xff14, 1, 5), Family::V3, true),
    blackshark(0x0579, "Razer BlackShark V3 (wired)", Exact(0xff14, 1, 5), Family::V3, false),
    blackshark(0x0577, "Razer BlackShark V3 Pro", Exact(0xff14, 1, 5), Family::V3Pro, true),
    blackshark(0x0576, "Razer BlackShark V3 Pro (wired)", Exact(0xff14, 1, 5), Family::V3Pro, false),
    m(0x1532, 0x0a5b, "Razer BlackShark V3 X HyperSpeed (Xbox)", Private, BlackSharkX { all: true }),
    m(0x1532, 0x057d, "Razer BlackShark V3 X HyperSpeed", Usage(0xff82, 1), BlackSharkX { all: false }),
    m(0x1532, 0x057c, "Razer BlackShark V3 X HyperSpeed (wired)", Usage(0xff82, 1), BlackSharkX { all: false }),
    blackshark(0x0574, "Razer Barracuda X Chroma", Private, Family::Chroma, true),
    m(0x1532, 0x0528, "Razer BlackShark V2 Pro (2020)", Usage(0xff00, 1), Razer(V2Pro)),
    m(0x1532, 0x0550, "Razer Barracuda X (2022)", Private, Barracuda { first: true }),
    m(0x1532, 0x0552, "Razer Barracuda X (2022)", Private, Barracuda { first: false }),
    m(0x36bc, 0x2001, "Fractal Design Scape (wired)", Usage(0xff00, 1), Scape { dongle: false }),
    m(0x36bc, 0x0001, "Fractal Design Scape", Usage(0xff00, 1), Scape { dongle: true }),
    m(0x3511, 0x2f06, "Shokz OpenMeet", Usage(0x0c, 1), Shokz),
    m(0x14ed, 0x1019, "Shure MV7+", Private, Shure),
    m(0x1532, 0x056f, "Razer Seiren V3 Chroma", Usage(0xff53, 4), Razer(Seiren)),
    m(0x0ecb, 0x206b, "JBL Quantum 350", Exact(1, 0, 3), Jbl(Q360)),
    m(0x0ecb, 0x2115, "JBL Quantum 360", Exact(1, 1, 5), Jbl(Q360)),
    m(0x0ecb, 0x205c, "JBL Quantum 610", Usage(0xff13, 1), Jbl(Q610)),
    m(0x0ecb, 0x2125, "JBL Quantum 650", Private, Jbl(Q650)),
    m(0x0ecb, 0x2126, "JBL Quantum 650 (wired)", Private, Jbl(Q650)),
    m(0x0ecb, 0x203e, "JBL Quantum 800", Exact(0xff00, 1, 5), Jbl(Q360)),
    m(0x0ecb, 0x2069, "JBL Quantum 810", Usage(0xff13, 1), Jbl(Q810)),
    m(0x0ecb, 0x2088, "JBL Quantum 910", Usage(0xff13, 1), Jbl(Q360)),
    m(0x0ecb, 0x2127, "JBL Quantum 950", Page(0xff12), Jbl(Q950)),
    walkplay(0x43e6, "EPZ TP35 Pro", Chip::Plain, 10, -10, 10),
    walkplay(0x43cc, "CrinEar Protocol Max", Chip::Plain, 10, -12, 12),
    walkplay(0x4381, "Tanchjim Space II", Chip::Plain, 10, -12, 12),
    walkplay(0x4367, "Tanchjim Space Pro", Chip::Plain, 10, -10, 10),
    walkplay(0x39c3, "NiceHCK Octave", Chip::Plain, 10, -10, 10),
    walkplay(0x43ef, "LETSHUOER LC01", Chip::Plain, 10, -10, 10),
    walkplay(0x4317, "Audiocular Aura PRO", Chip::Plain, 10, -10, 10),
    walkplay(0x43e8, "TRN Black Pearl", Chip::BlackPearl, 10, -12, 10),
    walkplay(0x4362, "Truthear KEYX", Chip::Keyx, 8, -18, 12),
    walkplay(0xc20f, "CrinEar Protocol Micro", Chip::Coefficients, 8, -10, 10),
    walkplay(0x12c5, "Moondrop Echo-A", Chip::Coefficients, 8, -10, 10),
    walkplay(0x126b, "Kinera Celest Ruyi Pro", Chip::Coefficients, 8, -10, 10),
    walkplay(0x12ca, "TTGK Hi-MAX", Chip::Coefficients, 8, -10, 10),
    m(0x35d8, 0x011d, "Moondrop Dawn Pro 2", Interface(0), Dac(D::DawnPro2)),
    fiio(0x2972, 0x0104, "FiiO KA15", 0, Fiio::Ka15),
    fiio(0x2972, 0x0103, "FiiO KA15 (UAC 1.0)", 0, Fiio::Ka15),
    fiio(0x2972, 0x0120, "FiiO K13 R2R", 3, Fiio::K13),
    fiio(0x0a12, 0x4007, "SnowSky Retro Nano", 3, Fiio::RetroNano),
];
