// SPDX-FileCopyrightText: 1997-2026 Sam Lantinga (SDL)
// SPDX-FileCopyrightText: 2020-2022 Sony Interactive Entertainment (Linux kernel)
// SPDX-FileCopyrightText: 2019-2021 Daniel J. Ogorchock, 2020 Nadia Holmquist Pedersen, 2022 Emily Strickland, 2023 Ryan McClelland (Linux kernel)
// SPDX-FileCopyrightText: 2011-2013 David Herrmann (Linux kernel)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND Zlib
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Controllers that speak HID: how to read them, make them vibrate and light them up.

use crate::{device::Result, keyboards::Port};
use std::time::{Duration, Instant};

/// Bit N of `Pad::buttons`. The first 17 are in the order of the W3C standard gamepad, by position and not by letter:
/// `a` is the bottom one and `b` the one on the right, whatever the brand writes on them.
pub const BUTTONS: [&str; 25] = [
    "a", "b", "x", "y", "lb", "rb", "lt", "rt", "back", "start", "ls", "rs", "up", "down", "left", "right", "guide", "touch", "mic", "fn1", "fn2", "paddle1", "paddle2", "sl", "sr",
];
pub const LT: u32 = 1 << 6;
pub const RT: u32 = 1 << 7;

pub fn bit(name: &str) -> Option<u32> {
    BUTTONS.iter().position(|b| *b == name).map(|i| 1 << i)
}

/// Bits that are on in `from` pass to the ones given, pair by pair.
pub fn bits(from: u32, map: &[(u32, u8)]) -> u32 {
    map.iter().filter(|(mask, _)| from & mask != 0).fold(0, |all, (_, to)| all | 1 << to)
}

/// Up and right are positive.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Pad {
    pub buttons: u32,
    /// Left X and Y, right X and Y.
    pub sticks: [i16; 4],
    pub triggers: [u8; 2],
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Input {
    pub pad: Pad,
    /// Gyroscope and accelerometer, three axes each, as the controller gives them.
    pub motion: Option<[i16; 6]>,
    /// Percentage, and whether it is charging.
    pub battery: Option<(u8, bool)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Proto { DualShock4, DualSense, Switch, Wii }

/// Only the originals: what the copies do with an order is unknown.
pub fn proto(vid: u16, pid: u16) -> Option<Proto> {
    match (vid, pid) {
        (0x054c, 0x05c4 | 0x09cc | 0x0ba0) => Some(Proto::DualShock4),
        (0x054c, 0x0ce6 | 0x0df2) => Some(Proto::DualSense),
        (0x057e, 0x2006 | 0x2007 | 0x2009) => Some(Proto::Switch),
        (0x057e, 0x0306 | 0x0330) => Some(Proto::Wii),
        _ => None,
    }
}

/// The CRC-32 of Bluetooth: `seed` is the kind of report, 0xA1 input, 0xA2 output, 0xA3 feature.
pub fn crc(seed: u8, data: &[u8]) -> u32 {
    !std::iter::once(&seed).chain(data).fold(!0u32, |crc, b| (0..8).fold(crc ^ *b as u32, |c, _| if c & 1 != 0 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }))
}

fn seal(report: &mut [u8]) {
    let at = report.len() - 4;
    let sum = crc(0xa2, &report[..at]).to_le_bytes();
    report[at..].copy_from_slice(&sum);
}

fn sealed(report: &[u8]) -> bool {
    let (data, sum) = report.split_at(report.len() - 4);
    crc(0xa1, data).to_le_bytes() == sum
}

fn i16_at(b: &[u8], i: usize) -> i16 {
    i16::from_le_bytes([b[i], b[i + 1]])
}

/// The 0-255 sticks of Sony, with down positive.
fn sony_sticks(b: &[u8]) -> [i16; 4] {
    let axis = |v: u8| (v as i32 * 257 - 32768) as i16;
    // 128 is the centre.
    let axis = |v: u8| if v == 128 { 0 } else { axis(v) };
    [axis(b[0]), !axis(b[1]), axis(b[2]), !axis(b[3])].map(|v| if v == -1 { 0 } else { v })
}

fn hat(v: u8) -> u32 {
    const UP: u32 = 1 << 12;
    const DOWN: u32 = 1 << 13;
    const LEFT: u32 = 1 << 14;
    const RIGHT: u32 = 1 << 15;
    [UP, UP | RIGHT, RIGHT, RIGHT | DOWN, DOWN, DOWN | LEFT, LEFT, LEFT | UP].get(v as usize & 15).copied().unwrap_or(0)
}

/// Hat, shapes and the rest: three bytes that both generations share.
fn sony_buttons(b: &[u8]) -> u32 {
    let all = b[0] as u32 | (b[1] as u32) << 8 | (b[2] as u32) << 16;
    hat(b[0])
        | bits(all, &[
            (0x10, 2), (0x20, 0), (0x40, 1), (0x80, 3), // square, cross, circle, triangle
            (0x100, 4), (0x200, 5), (0x400, 6), (0x800, 7), (0x1000, 8), (0x2000, 9), (0x4000, 10), (0x8000, 11),
            (0x1_0000, 16), (0x2_0000, 17),
        ])
}

fn sony_motion(b: &[u8]) -> Option<[i16; 6]> {
    Some(std::array::from_fn(|i| i16_at(b, i * 2)))
}

/// The short report of Bluetooth, before the full one is asked for.
fn sony_short(b: &[u8]) -> Input {
    // The last six bits of the third button byte are a counter.
    Input { pad: Pad { buttons: sony_buttons(&[b[4], b[5], b[6] & 3]), sticks: sony_sticks(b), triggers: [b[7], b[8]] }, ..Default::default() }
}

fn dualshock4(r: &[u8], bluetooth: bool) -> Option<Input> {
    let b = match (r.first()?, r.len()) {
        // Windows pads the short report.
        (1, 10..) if bluetooth => return Some(sony_short(&r[1..])),
        // The wireless adapter goes on talking with no controller paired.
        (1, 64..) if r[31] & 4 == 0 => &r[1..],
        (0x11, 78..) if r[1] & 0x80 != 0 && sealed(&r[..78]) => &r[3..],
        _ => return None,
    };
    let (cable, level) = (b[29] & 0x10 != 0, b[29] & 15);
    let battery = match (cable, level) {
        (true, 0..=9) => Some((level * 10 + 5, true)),
        (true, 10 | 11) => Some((100, false)),
        (false, _) => Some(((level * 10 + 5).min(100), false)),
        _ => None,
    };
    Some(Input { pad: Pad { buttons: sony_buttons(&[b[4], b[5], b[6] & 3]), sticks: sony_sticks(b), triggers: [b[7], b[8]] }, motion: sony_motion(&b[12..]), battery })
}

fn dualsense(r: &[u8], bluetooth: bool) -> Option<Input> {
    let b = match (r.first()?, r.len()) {
        (1, 10..) if bluetooth => return Some(sony_short(&r[1..])),
        (1, 64..) => &r[1..],
        (0x31, 78..) if sealed(&r[..78]) => &r[2..],
        _ => return None,
    };
    let level = (b[52] & 15).min(10) * 10;
    let battery = match b[52] >> 4 {
        0 => Some(((level + 5).min(100), false)),
        1 => Some(((level + 5).min(100), true)),
        2 => Some((100, false)),
        _ => None,
    };
    let extra = bits(b[9] as u32, &[(4, 18), (0x10, 19), (0x20, 20), (0x40, 21), (0x80, 22)]);
    Some(Input { pad: Pad { buttons: sony_buttons(&b[7..]) | extra, sticks: sony_sticks(b), triggers: [b[4], b[5]] }, motion: sony_motion(&b[15..]), battery })
}

/// Minimum, centre and maximum.
type Cal = [i32; 3];
const PLAIN: Cal = [500, 2000, 3500];

fn pair(b: &[u8]) -> [i32; 2] {
    [b[0] as i32 | (b[1] as i32 & 15) << 8, b[1] as i32 >> 4 | (b[2] as i32) << 4]
}

/// X and Y of a stick, from the nine bytes the controller keeps. The order depends on the side.
fn calibration(b: &[u8], left: bool) -> Option<[Cal; 2]> {
    let [p, q, r] = [pair(b), pair(&b[3..]), pair(&b[6..])];
    let (above, centre, below) = if left { (p, q, r) } else { (r, p, q) };
    let out = [0, 1].map(|i| [centre[i] - below[i], centre[i], centre[i] + above[i]]);
    out.iter().all(|c| c[0] < c[1] && c[1] < c[2]).then_some(out)
}

fn scale(v: i32, [min, centre, max]: Cal) -> i16 {
    (if v > centre { (v - centre) * 32767 / (max - centre) } else { (v - centre) * 32767 / (centre - min) }).clamp(-32767, 32767) as i16
}

fn switch(r: &[u8], cal: &[Cal; 4], pid: u16) -> Option<Input> {
    if !matches!(r.first()?, 0x21 | 0x30) || r.len() < 13 {
        return None;
    }
    let raw = r[3] as u32 | (r[4] as u32) << 8 | (r[5] as u32) << 16;
    let mut buttons = bits(raw, &[
        (1, 2), (1 << 1, 3), (1 << 2, 0), (1 << 3, 1), (1 << 6, 5), (1 << 7, 7), (1 << 8, 8), (1 << 9, 9), (1 << 10, 11), (1 << 11, 10), (1 << 12, 16), (1 << 13, 17),
        (1 << 16, 13), (1 << 17, 12), (1 << 18, 15), (1 << 19, 14), (1 << 22, 4), (1 << 23, 6),
    ]);
    buttons |= match pid {
        0x2006 => bits(raw, &[(1 << 21, 23), (1 << 20, 24)]),
        0x2007 => bits(raw, &[(1 << 5, 23), (1 << 4, 24)]),
        _ => 0,
    };
    let ([lx, ly], [rx, ry]) = (pair(&r[6..]), pair(&r[9..]));
    let mut sticks = [scale(lx, cal[0]), scale(ly, cal[1]), scale(rx, cal[2]), scale(ry, cal[3])];
    // The half that is missing.
    match pid {
        0x2006 => sticks[2..].fill(0),
        0x2007 => sticks[..2].fill(0),
        _ => {}
    }
    let full = |b: u32| if buttons & b != 0 { 255 } else { 0 };
    // Three samples come together: the newest is enough.
    let motion = (r[0] == 0x30 && r.len() >= 49).then(|| [6, 8, 10, 0, 2, 4].map(|i| i16_at(r, 37 + i)));
    let battery = (r[2] >> 5 <= 4).then(|| ((r[2] >> 5) * 25, r[2] & 0x10 != 0));
    Some(Input { pad: Pad { buttons, sticks, triggers: [full(LT), full(RT)] }, motion, battery })
}

/// What is plugged into a Wii Remote. The Wii U Pro Controller says it is a remote with one of these.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Extension { None, Nunchuk, Pro }

fn wii(r: &[u8], ext: Extension) -> Option<Input> {
    if !matches!(r.first()?, 0x30 | 0x34) || r.len() < 3 {
        return None;
    }
    let raw = r[1] as u32 | (r[2] as u32) << 8;
    let mut out = Input::default();
    out.pad.buttons = bits(raw, &[(1, 14), (2, 15), (4, 13), (8, 12), (0x10, 9), (0x100, 3), (0x200, 2), (0x400, 1), (0x800, 0), (0x1000, 8), (0x8000, 16)]);
    let e = &r[3..];
    if r[0] != 0x34 || e.len() < 11 {
        return Some(out);
    }
    match ext {
        Extension::Nunchuk => {
            let axis = |v: u8| ((v as i32 - 128) * 256).clamp(-32767, 32767) as i16;
            out.pad.sticks = [axis(e[0]), axis(e[1]), 0, 0];
            out.pad.buttons |= bits(!e[5] as u32, &[(1, 6), (2, 4)]);
        }
        Extension::Pro => {
            let axis = |i: usize| ((e[i] as i32 | (e[i + 1] as i32 & 15) << 8) - 0x800).clamp(-1200, 1200) * 32767 / 1200;
            out.pad.sticks = [axis(0), axis(4), axis(2), axis(6)].map(|v| v as i16);
            out.pad.buttons |= bits(!(e[8] as u32 | (e[9] as u32) << 8 | (e[10] as u32) << 16), &[
                (1 << 1, 5), (1 << 2, 9), (1 << 3, 16), (1 << 4, 8), (1 << 5, 4), (1 << 6, 13), (1 << 7, 15),
                (1 << 8, 12), (1 << 9, 14), (1 << 10, 7), (1 << 11, 3), (1 << 12, 1), (1 << 13, 2), (1 << 14, 0), (1 << 15, 6),
                (1 << 16, 11), (1 << 17, 10),
            ]);
            let level = e[10] >> 4 & 7;
            out.battery = (level <= 4).then_some((level * 25, e[10] & 4 == 0));
        }
        Extension::None => {}
    }
    let full = |b: u32| if out.pad.buttons & b != 0 { 255 } else { 0 };
    out.pad.triggers = [full(LT), full(RT)];
    Some(out)
}

/// Amplitudes of the vibration of Nintendo: entry N goes as 2·N in the high band.
#[rustfmt::skip]
const AMPLITUDES: [u16; 101] = [
    0, 514, 775, 921, 1096, 1303, 1550, 1843, 2192, 2606, 3100, 3686, 4383, 5213, 6199, 7372, 7698, 8039, 8395, 8767, 9155, 9560, 9984, 10426, 10887, 11369, 11873, 12398, 12947, 13520, 14119, 14744, 15067, 15397,
    15734, 16079, 16431, 16790, 17158, 17534, 17918, 18310, 18711, 19121, 19540, 19967, 20405, 20851, 21308, 21775, 22251, 22739, 23236, 23745, 24265, 24797, 25340, 25894, 26462, 27041, 27633, 28238, 28856, 29488,
    30134, 30794, 31468, 32157, 32861, 33581, 34316, 35068, 35836, 36620, 37422, 38242, 39079, 39935, 40809, 41703, 42616, 43549, 44503, 45477, 46473, 47491, 48531, 49593, 50679, 51789, 52923, 54082, 55266, 56476,
    57713, 58977, 60268, 61588, 62936, 64315, 65535,
];

fn switch_rumble(strong: u8, weak: u8) -> [u8; 4] {
    if (strong, weak) == (0, 0) {
        return [0, 1, 0x40, 0x40];
    }
    let step = |v: u8| AMPLITUDES.iter().position(|a| v as u16 * 257 <= *a).unwrap_or(100);
    let (high, low) = (step(weak), step(strong));
    [0x74, (high * 2) as u8, 0x3d | if low % 2 == 1 { 0x80 } else { 0 }, 0x40 + (low / 2) as u8]
}

/// An open controller.
pub struct Hid {
    port: Box<dyn Port>,
    pub proto: Proto,
    pid: u16,
    bluetooth: bool,
    seq: u8,
    cal: [Cal; 4],
    ext: Extension,
    battery: Option<(u8, bool)>,
    /// What the last order said: some take the vibration and the light together.
    motors: [u8; 2],
    /// When it was last told, for those that stop by themselves.
    told: Instant,
    /// Until one is chosen, it keeps its own.
    light: Option<[u8; 3]>,
    leds: u8,
    /// Newer DualSense firmware wants another flag to vibrate.
    second: bool,
}

impl Hid {
    pub fn new(port: Box<dyn Port>, proto: Proto, pid: u16, bluetooth: bool) -> Self {
        Hid { port, proto, pid, bluetooth, seq: 0, cal: [PLAIN; 4], ext: Extension::None, battery: None, motors: [0; 2], told: Instant::now(), light: None, leds: 0, second: pid == 0x0df2 }
    }

    /// Leaves it sending its full report. It stores nothing in the controller.
    pub fn start(&mut self) -> Result<()> {
        match self.proto {
            // Reading its calibration is what makes it send the full report over Bluetooth.
            Proto::DualShock4 if self.bluetooth => self.feature(5, 41).map(drop),
            Proto::DualShock4 => Ok(()),
            Proto::DualSense => {
                self.feature(5, 41)?;
                self.second = self.pid == 0x0df2 || self.feature(0x20, 64).is_ok_and(|b| b.len() >= 46 && u16::from_le_bytes([b[44], b[45]]) >= 0x0215);
                Ok(())
            }
            Proto::Switch => self.start_switch(),
            // Its answer to this says what is plugged in, and `read` goes on from there.
            Proto::Wii => self.port.write(&[0x15, 0]),
        }
    }

    fn feature(&self, id: u8, len: usize) -> Result<Vec<u8>> {
        let mut b = vec![0; len];
        b[0] = id;
        let n = self.port.get_feature(&mut b)?;
        b.truncate(n);
        Ok(b)
    }

    fn start_switch(&mut self) -> Result<()> {
        if !self.bluetooth {
            // Handshake, 3 Mbit, handshake again and no more going back to Bluetooth.
            for c in [2, 3, 2] {
                self.port.write(&[0x80, c])?;
                self.wait(|r| r.len() > 1 && r[0] == 0x81 && r[1] == c)?;
            }
            self.port.write(&[0x80, 4])?;
        }
        for (side, factory, own) in [(0, 0x603d, 0x8010), (1, 0x6046, 0x801b)] {
            // The one of the user, if there is one, has a mark before it.
            let mark = self.memory(own, 2)?;
            let data = self.memory(if mark == [0xb2, 0xa1] { own + 2 } else { factory }, 9)?;
            if let Some(cal) = calibration(&data, side == 0) {
                self.cal[side * 2..side * 2 + 2].copy_from_slice(&cal);
            }
        }
        self.command(0x40, &[1])?;
        self.command(0x48, &[1])?;
        self.command(0x03, &[0x30]).map(drop)
    }

    /// Reads the memory of the controller. Never writes it.
    fn memory(&mut self, at: u32, len: u8) -> Result<Vec<u8>> {
        let mut ask = at.to_le_bytes().to_vec();
        ask.push(len);
        let r = self.command(0x10, &ask)?;
        match r.get(5..5 + len as usize) {
            Some(data) if r[..5] == ask[..] => Ok(data.to_vec()),
            _ => Err(crate::device::Error::Rejected("it answered something else".into())),
        }
    }

    /// Sends one order to a Nintendo Switch controller and returns what follows its confirmation.
    fn command(&mut self, id: u8, data: &[u8]) -> Result<Vec<u8>> {
        self.seq = (self.seq + 1) & 15;
        let [a, b, c, d] = switch_rumble(self.motors[0], self.motors[1]);
        let mut r = vec![1, self.seq, a, b, c, d, a, b, c, d, id];
        r.extend(data);
        self.port.write(&r)?;
        let r = self.wait(|r| r.len() >= 15 && r[0] == 0x21 && r[14] == id)?;
        if r[13] & 0x80 == 0 {
            return Err(crate::device::Error::Rejected("the controller refused the order".into()));
        }
        Ok(r[15..].to_vec())
    }

    /// Up to half a second, skipping what it sends on its own.
    fn wait(&self, wanted: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
        let mut b = [0; 128];
        for _ in 0..50 {
            let n = self.port.read(&mut b, 100)?;
            if n == 0 {
                break;
            }
            if wanted(&b[..n]) {
                return Ok(b[..n].to_vec());
            }
        }
        Err(crate::device::Error::Offline)
    }

    /// Waits for the next report. Nothing if it does not arrive or is of another kind.
    pub fn read(&mut self, ms: i32) -> Result<Option<Input>> {
        let mut b = [0; 128];
        let n = self.port.read(&mut b, ms)?;
        // Those of the Switch only vibrate for a moment each time.
        if self.proto == Proto::Switch && self.motors != [0; 2] && self.told.elapsed() >= Duration::from_millis(50) {
            self.rumble(self.motors[0], self.motors[1])?;
        }
        let r = &b[..n];
        if n == 0 {
            return Ok(None);
        }
        let input = match self.proto {
            Proto::DualShock4 => dualshock4(r, self.bluetooth),
            Proto::DualSense => dualsense(r, self.bluetooth),
            Proto::Switch => switch(r, &self.cal, self.pid),
            Proto::Wii if r[0] == 0x20 && n >= 7 => {
                self.battery = Some(((r[6] as u16 * 100 / 255) as u8, false));
                self.plugged(r[3] & 2 != 0)?;
                None
            }
            Proto::Wii if r[0] == 0x21 && n >= 12 && r[4..6] == [0, 0xfa] => {
                self.ext = match r[10..12] {
                    _ if r[3] & 15 != 0 => Extension::None,
                    [0, 0] => Extension::Nunchuk,
                    [1, 0x20] => Extension::Pro,
                    _ => Extension::None,
                };
                None
            }
            Proto::Wii => wii(r, self.ext).map(|i| Input { battery: i.battery.or(self.battery), ..i }),
        };
        Ok(input)
    }

    /// Something was plugged into the remote, or taken out. It stops sending until it is told what to send.
    fn plugged(&mut self, yes: bool) -> Result<()> {
        let rumble = self.wii_rumble();
        self.ext = Extension::None;
        if yes {
            // Registers of the extension, not memory: they are lost when it is unplugged.
            for (at, v) in [(0xf0, 0x55), (0xfb, 0)] {
                let mut r = [0; 22];
                r[..7].copy_from_slice(&[0x16, 4 | rumble, 0xa4, 0, at, 1, v]);
                self.port.write(&r)?;
                self.port.pause(20);
            }
            self.port.write(&[0x17, 4 | rumble, 0xa4, 0, 0xfa, 0, 6])?;
        }
        self.port.write(&[0x12, rumble, if yes { 0x34 } else { 0x30 }])
    }

    fn wii_rumble(&self) -> u8 {
        (self.motors != [0; 2]) as u8
    }

    /// The big motor and the small one.
    pub fn rumble(&mut self, strong: u8, weak: u8) -> Result<()> {
        (self.motors, self.told) = ([strong, weak], Instant::now());
        match self.proto {
            Proto::DualShock4 => self.dualshock4_out(),
            Proto::DualSense => self.dualsense_out(|c, h| {
                c[0] |= 2;
                if h.second { c[38] |= 4 } else { c[0] |= 1 }
                c[2..4].copy_from_slice(&[weak, strong]);
            }),
            Proto::Switch => {
                self.seq = (self.seq + 1) & 15;
                let [a, b, c, d] = switch_rumble(strong, weak);
                self.port.write(&[0x10, self.seq, a, b, c, d, a, b, c, d])
            }
            Proto::Wii => self.port.write(&[0x10, self.wii_rumble()]),
        }
    }

    /// The light bar, where there is one, and the lights that say which player it is, from 0, none, to 5.
    pub fn light(&mut self, color: Option<[u8; 3]>, player: u8) -> Result<()> {
        self.light = color.or(self.light).or(Some([0, 0, 0x40]));
        self.leds = player;
        match self.proto {
            Proto::DualShock4 => self.dualshock4_out(),
            Proto::DualSense => {
                // Over Bluetooth it does not obey until its own animation is told to end.
                self.dualsense_out(|c, _| (c[38], c[41]) = (2, 2))?;
                self.dualsense_out(|c, h| {
                    c[1] |= 4 | 0x10;
                    c[43] = [0, 0x04, 0x0a, 0x15, 0x1b, 0x1f][h.leds.min(5) as usize];
                    c[44..47].copy_from_slice(&h.light.unwrap_or_default());
                })
            }
            Proto::Switch => self.command(0x30, &[(1u8 << player.min(4)) - 1]).map(drop),
            Proto::Wii => self.port.write(&[0x11, if (1..5).contains(&player) { 0x10 << (player - 1) } else { 0 } | self.wii_rumble()]),
        }
    }

    fn dualshock4_out(&mut self) -> Result<()> {
        let ([strong, weak], [r, g, b]) = (self.motors, self.light.unwrap_or_default());
        // The motors, and the light if there is one to set.
        let common = [1 | (self.light.is_some() as u8) << 1, 0, 0, weak, strong, r, g, b];
        if self.bluetooth {
            let mut out = [0; 78];
            out[..2].copy_from_slice(&[0x11, 0xc0]);
            out[3..11].copy_from_slice(&common);
            seal(&mut out);
            self.port.write(&out)
        } else {
            let mut out = [0; 32];
            out[0] = 5;
            out[1..9].copy_from_slice(&common);
            self.port.write(&out)
        }
    }

    fn dualsense_out(&mut self, fill: impl Fn(&mut [u8], &Self)) -> Result<()> {
        if self.bluetooth {
            let mut out = [0; 78];
            out[..3].copy_from_slice(&[0x31, self.seq << 4, 0x10]);
            self.seq = (self.seq + 1) & 15;
            fill(&mut out[3..50], self);
            seal(&mut out);
            self.port.write(&out)
        } else {
            let mut out = [0; 63];
            out[0] = 2;
            fill(&mut out[1..48], self);
            self.port.write(&out)
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque, rc::Rc};

    /// Keeps what it is sent and answers what it was given.
    #[derive(Clone, Default)]
    pub struct Fake {
        pub sent: Rc<RefCell<Vec<Vec<u8>>>>,
        pub replies: Rc<RefCell<VecDeque<Vec<u8>>>>,
    }
    impl Port for Fake {
        fn write(&self, data: &[u8]) -> Result<()> {
            self.sent.borrow_mut().push(data.to_vec());
            Ok(())
        }
        fn feature(&self, data: &[u8]) -> Result<()> {
            self.write(data)
        }
        fn read(&self, buf: &mut [u8], _: i32) -> Result<usize> {
            let r = self.replies.borrow_mut().pop_front().unwrap_or_default();
            buf[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            self.read(buf, 0)
        }
        fn pause(&self, _: u64) {}
    }

    fn open(proto: Proto, pid: u16, bluetooth: bool, replies: &[Vec<u8>]) -> (Fake, Hid) {
        let port = Fake::default();
        port.replies.borrow_mut().extend(replies.iter().cloned());
        (port.clone(), Hid::new(Box::new(port), proto, pid, bluetooth))
    }

    fn with(len: usize, at: &[(usize, u8)]) -> Vec<u8> {
        let mut b = vec![0; len];
        at.iter().for_each(|(i, v)| b[*i] = *v);
        b
    }

    fn on(names: &[&str]) -> u32 {
        names.iter().map(|n| bit(n).unwrap()).sum()
    }

    #[test]
    fn crc32() {
        // The check value of CRC-32 is for "123456789".
        assert_eq!(crc(b'1', b"23456789"), 0xcbf4_3926);
    }

    #[test]
    fn dualsense_reports() {
        // Cross, up and right, L1, PS, microphone and left paddle; the left stick up and to the right.
        let common = [(0, 255), (1, 0), (2, 128), (3, 128), (4, 200), (5, 10), (7, 0x21), (8, 0x01), (9, 0x45), (15, 0x10), (16, 0x27), (52, 0x18)];
        let shift = |by: usize| common.iter().map(|(i, v)| (i + by, *v)).collect::<Vec<_>>();
        let mut usb = with(64, &shift(1));
        usb[0] = 1;
        let i = dualsense(&usb, false).unwrap();
        assert_eq!(i.pad, Pad { buttons: on(&["a", "up", "right", "lb", "guide", "mic", "paddle1"]), sticks: [32767, 32767, 0, 0], triggers: [200, 10] });
        assert_eq!((i.motion.unwrap()[0], i.battery), (10000, Some((85, true))));

        let mut bt = with(78, &shift(2));
        bt[0] = 0x31;
        let sum = crc(0xa1, &bt[..74]).to_le_bytes();
        assert_eq!(dualsense(&bt, true), None, "a wrong CRC");
        bt[74..].copy_from_slice(&sum);
        assert_eq!(dualsense(&bt, true).unwrap(), i);
        // The short one of Bluetooth, and nonsense.
        assert_eq!(dualsense(&[1, 0, 128, 128, 128, 0x28, 0, 0xfc, 0, 255], true).unwrap().pad, Pad { buttons: on(&["a"]), sticks: [-32768, 0, 0, 0], triggers: [0, 255] });
        for bad in [&[][..], &[1], &[0x31; 20], &[7; 64]] {
            assert_eq!(dualsense(bad, false), None);
        }
    }

    #[test]
    fn dualsense_orders() {
        let (port, mut h) = open(Proto::DualSense, 0x0ce6, false, &[vec![5; 41], with(64, &[(44, 0x24), (45, 2)])]);
        h.start().unwrap();
        h.rumble(200, 100).unwrap();
        h.light(Some([1, 2, 3]), 2).unwrap();
        let sent = port.sent.borrow();
        assert_eq!((sent[0].len(), &sent[0][..5], sent[0][39]), (63, &[2, 2, 0, 100, 200][..], 4));
        assert_eq!((sent[1][39], sent[1][42]), (2, 2));
        assert_eq!((sent[2][2], sent[2][44], &sent[2][45..48]), (0x14, 0x0a, &[1, 2, 3][..]));
        drop(sent);

        // Old firmware, over Bluetooth.
        let (port, mut h) = open(Proto::DualSense, 0x0ce6, true, &[vec![5; 41], with(64, &[(44, 0x14), (45, 2)])]);
        h.start().unwrap();
        h.rumble(9, 0).unwrap();
        h.rumble(0, 0).unwrap();
        let sent = port.sent.borrow();
        assert_eq!((sent[0].len(), &sent[0][..7]), (78, &[0x31, 0, 0x10, 3, 0, 0, 9][..]));
        assert_eq!(sent[1][1], 0x10, "the next in the sequence");
        assert_eq!(crc(0xa2, &sent[0][..74]).to_le_bytes(), sent[0][74..]);
    }

    #[test]
    fn dualshock4_both_ways() {
        let mut usb = with(64, &[(0, 1), (1, 128), (2, 128), (3, 128), (4, 255), (5, 0x88), (6, 0x20), (7, 0xfe), (30, 0x1b)]);
        let i = dualshock4(&usb, false).unwrap();
        assert_eq!(i.pad, Pad { buttons: on(&["y", "start", "touch"]), sticks: [0, 0, 0, -32768], triggers: [0, 0] });
        assert_eq!(i.battery, Some((100, false)));
        usb[31] = 4;
        assert_eq!(dualshock4(&usb, false), None, "the adapter with no controller");
        assert!(dualshock4(&[1; 9], true).is_none());

        let (port, mut h) = open(Proto::DualShock4, 0x09cc, false, &[]);
        h.start().unwrap();
        h.rumble(255, 1).unwrap();
        assert_eq!((port.sent.borrow()[0].len(), &port.sent.borrow()[0][..9]), (32, &[5, 1, 0, 0, 1, 255, 0, 0, 0][..]), "the light it had stays");
        h.light(None, 0).unwrap();
        assert_eq!(port.sent.borrow()[1][..9], [5, 3, 0, 0, 1, 255, 0, 0, 0x40]);
        let (port, mut h) = open(Proto::DualShock4, 0x09cc, true, &[vec![5; 41]]);
        h.start().unwrap();
        h.light(Some([9, 8, 7]), 0).unwrap();
        let sent = port.sent.borrow();
        assert_eq!((sent[0].len(), &sent[0][..11]), (78, &[0x11, 0xc0, 0, 3, 0, 0, 0, 0, 9, 8, 7][..]));
        assert_eq!(crc(0xa2, &sent[0][..74]).to_le_bytes(), sent[0][74..]);
    }

    fn reply(id: u8, data: &[u8]) -> Vec<u8> {
        let mut r = with(64, &[(0, 0x21), (13, 0x90), (14, id)]);
        r[15..15 + data.len()].copy_from_slice(data);
        r
    }

    #[test]
    fn switch_controllers() {
        let read = |at: u32, data: &[u8]| reply(0x10, &[&at.to_le_bytes()[..], &[data.len() as u8], data].concat());
        let nine = [0x00, 0x04, 0x40, 0x00, 0x08, 0x80, 0x00, 0x04, 0x40];
        let replies = [
            vec![0x81, 2], vec![0x81, 3], with(64, &[(0, 0x30)]), vec![0x81, 2],
            read(0x8010, &[0xff, 0xff]), read(0x603d, &nine), read(0x801b, &[0xb2, 0xa1]), read(0x801d, &nine),
            reply(0x40, &[]), reply(0x48, &[]), reply(3, &[]),
        ];
        let (port, mut h) = open(Proto::Switch, 0x2009, false, &replies);
        h.start().unwrap();
        assert_eq!(h.cal[0], [1024, 2048, 3072]);
        assert_eq!(port.sent.borrow()[0], [0x80, 2]);
        assert_eq!(port.sent.borrow()[4][..16], [1, 1, 0, 1, 0x40, 0x40, 0, 1, 0x40, 0x40, 0x10, 0x10, 0x80, 0, 0, 2]);

        // B, the bottom one, ZL, Home and right; the left stick at the top.
        let r = with(49, &[(0, 0x30), (2, 0x90), (3, 4), (4, 0x10), (5, 0x84), (6, 0), (7, 8), (8, 0xff), (9, 0), (10, 8), (11, 0x80), (43, 5)]);
        let i = switch(&r, &h.cal, 0x2009).unwrap();
        assert_eq!(i.pad.buttons, on(&["a", "lt", "guide", "right"]));
        assert_eq!((i.pad.sticks[..2].to_vec(), i.pad.triggers, i.battery), (vec![0, 32767], [255, 0], Some((100, true))));
        assert_eq!(i.motion.unwrap()[0], 5);
        assert_eq!(switch(&r[..12], &h.cal, 0x2009), None);

        h.rumble(0, 0).unwrap();
        assert_eq!(port.sent.borrow().last().unwrap()[2..6], [0, 1, 0x40, 0x40]);
        h.rumble(255, 255).unwrap();
        assert_eq!(port.sent.borrow().last().unwrap()[2..6], [0x74, 0xc8, 0x3d, 0x72]);
        // 2 of 255 is 514: the second entry, whose low band takes the borrowed bit.
        assert_eq!(switch_rumble(2, 0), [0x74, 0, 0xbd, 0x40]);
        port.replies.borrow_mut().push_back(reply(0x30, &[]));
        h.light(None, 3).unwrap();
        assert_eq!(port.sent.borrow().last().unwrap()[10..], [0x30, 7]);
        // It does not answer: it is asleep.
        assert!(matches!(h.light(None, 1), Err(crate::device::Error::Offline)));
    }

    #[test]
    fn the_vibration_of_the_switch_goes_on() {
        let (port, mut h) = open(Proto::Switch, 0x2009, true, &[]);
        h.read(0).unwrap();
        h.rumble(255, 0).unwrap();
        h.read(0).unwrap();
        assert_eq!(port.sent.borrow().len(), 1);
        std::thread::sleep(Duration::from_millis(55));
        h.read(0).unwrap();
        let sent = port.sent.borrow().clone();
        assert!(sent.len() == 2 && sent[0][2..] == sent[1][2..] && sent[0][1] != sent[1][1]);
        h.rumble(0, 0).unwrap();
        std::thread::sleep(Duration::from_millis(55));
        h.read(0).unwrap();
        assert_eq!(port.sent.borrow().len(), 3);
    }

    #[test]
    fn wii_controllers() {
        let id = with(22, &[(0, 0x21), (3, 0x50), (5, 0xfa), (6, 0), (10, 1), (11, 0x20)]);
        // LX and RY at the centre, B pressed and the rest released, half a battery and no charger.
        let pro = [&[0x34, 0, 0, 0, 8, 0, 8, 0xb0, 0xc, 0, 8, 0xff, 0xbf, 0xaf][..], &[0; 8]].concat();
        let (port, mut h) = open(Proto::Wii, 0x0330, true, &[vec![0x20, 0, 0, 2, 0, 0, 0x80], id, pro]);
        h.start().unwrap();
        assert_eq!(h.read(1).unwrap(), None);
        assert_eq!(h.read(1).unwrap(), None);
        let i = h.read(1).unwrap().unwrap();
        assert_eq!((i.pad.buttons, i.pad.sticks, i.battery), (on(&["a"]), [0, 32767, 0, 0], Some((50, false))));
        let sent = port.sent.borrow().clone();
        assert_eq!(sent[1][..7], [0x16, 4, 0xa4, 0, 0xf0, 1, 0x55]);
        assert_eq!(sent[2][..7], [0x16, 4, 0xa4, 0, 0xfb, 1, 0]);
        assert_eq!(sent[3], [0x17, 4, 0xa4, 0, 0xfa, 0, 6]);
        assert_eq!(sent[4], [0x12, 0, 0x34]);
        h.rumble(1, 0).unwrap();
        h.light(None, 2).unwrap();
        assert_eq!(port.sent.borrow()[5..], [vec![0x10, 1], vec![0x11, 0x21]]);

        let i = wii(&[0x30, 0x08, 0x88], Extension::None).unwrap();
        assert_eq!(i.pad.buttons, on(&["up", "a", "guide"]));
        let n = [&[0x34, 0, 0, 128, 255, 0, 0, 0, 0xfe][..], &[0; 13]].concat();
        assert_eq!(wii(&n, Extension::Nunchuk).unwrap().pad, Pad { buttons: on(&["lt"]), sticks: [0, 32512, 0, 0], triggers: [255, 0] });
    }
}
