// SPDX-FileCopyrightText: 2018 Benjamin Höglinger-Stelzer
// SPDX-FileCopyrightText: 2020 Eric Korff de Gidts
// SPDX-FileCopyrightText: 2021-2024 Benjamin Höglinger-Stelzer
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! What is said to ViGEmBus and to HidHide, two drivers the user installs. This program carries neither.

use super::pads::{Pad, bits};
use crate::device::{Error, Result};
use serde::{Deserialize, Serialize};

/// ViGEmBus: `CTL_CODE(FILE_DEVICE_BUS_EXTENDER, 0x801 + n, METHOD_BUFFERED, access)`.
const fn code(function: u32, access: u32) -> u32 {
    0x2a << 16 | access << 14 | function << 2
}
const READ: u32 = 1;
const WRITE: u32 = 2;
pub const PLUGIN: u32 = code(0x801, WRITE);
pub const UNPLUG: u32 = code(0x802, WRITE);
pub const CHECK_VERSION: u32 = code(0x803, WRITE);
pub const WAIT_READY: u32 = code(0x804, WRITE);
pub const USER_INDEX: u32 = code(0xa07, READ | WRITE);

pub fn submit(xbox: bool) -> u32 {
    if xbox { code(0xa02, WRITE) } else { code(0xa03, WRITE) }
}
pub fn notify(xbox: bool) -> u32 {
    if xbox { code(0xa01, READ | WRITE) } else { code(0xa04, WRITE) }
}

/// Every structure starts with its size and the number of the target.
fn packet<const N: usize>(second: u32, rest: &[u8]) -> [u8; N] {
    let mut b = [0; N];
    b[..4].copy_from_slice(&(N as u32).to_le_bytes());
    b[4..8].copy_from_slice(&second.to_le_bytes());
    b[8..8 + rest.len()].copy_from_slice(rest);
    b
}

pub fn version() -> [u8; 8] {
    packet(1, &[])
}
/// For UNPLUG and WAIT_READY.
pub fn target(serial: u32) -> [u8; 8] {
    packet(serial, &[])
}
/// For USER_INDEX: the answer comes in the last four.
pub fn index(serial: u32) -> [u8; 12] {
    packet(serial, &[])
}

pub fn plugin(serial: u32, xbox: bool) -> [u8; 16] {
    // The ids of a wired Xbox 360 controller and of the first DualShock 4.
    let [kind, vid, pid]: [u16; 3] = if xbox { [0, 0x045e, 0x028e] } else { [2, 0x054c, 0x05c4] };
    let mut rest = [0; 8];
    rest[..2].copy_from_slice(&kind.to_le_bytes());
    rest[4..6].copy_from_slice(&vid.to_le_bytes());
    rest[6..].copy_from_slice(&pid.to_le_bytes());
    packet(serial, &rest)
}

/// `XUSB_REPORT`, the same as `XINPUT_GAMEPAD`.
pub fn xbox_report(p: &Pad) -> [u8; 12] {
    let buttons = bits(p.buttons, &[
        (1 << 12, 0), (1 << 13, 1), (1 << 14, 2), (1 << 15, 3), (1 << 9, 4), (1 << 8, 5), (1 << 10, 6), (1 << 11, 7),
        (1 << 4, 8), (1 << 5, 9), (1 << 16, 10), (1 << 0, 12), (1 << 1, 13), (1 << 2, 14), (1 << 3, 15),
    ]) as u16;
    let mut b = [0; 12];
    b[..2].copy_from_slice(&buttons.to_le_bytes());
    b[2..4].copy_from_slice(&p.triggers);
    for (i, s) in p.sticks.iter().enumerate() {
        b[4 + i * 2..6 + i * 2].copy_from_slice(&s.to_le_bytes());
    }
    b
}

/// The buttons of an `XINPUT_GAMEPAD`, the other way round.
pub fn from_xbox(buttons: u16, triggers: [u8; 2], sticks: [i16; 4]) -> Pad {
    let mut out = bits(buttons as u32, &[
        (1, 12), (2, 13), (4, 14), (8, 15), (0x10, 9), (0x20, 8), (0x40, 10), (0x80, 11), (0x100, 4), (0x200, 5), (0x400, 16), (0x1000, 0), (0x2000, 1), (0x4000, 2), (0x8000, 3),
    ]);
    out |= bits((triggers[0] > 0) as u32 | ((triggers[1] > 0) as u32) << 1, &[(1, 6), (2, 7)]);
    Pad { buttons: out, sticks, triggers }
}

/// `DS4_REPORT`: down is positive and 128 is the centre.
pub fn sony_report(p: &Pad) -> [u8; 9] {
    let hat = match p.buttons >> 12 & 15 {
        1 => 0,
        9 => 1,
        8 => 2,
        10 => 3,
        2 => 4,
        6 => 5,
        4 => 6,
        5 => 7,
        _ => 8,
    };
    let buttons = hat
        | bits(p.buttons, &[(1 << 2, 4), (1 << 0, 5), (1 << 1, 6), (1 << 3, 7), (1 << 4, 8), (1 << 5, 9), (1 << 6, 10), (1 << 7, 11), (1 << 8, 12), (1 << 9, 13), (1 << 10, 14), (1 << 11, 15)]);
    let axis = |v: i32| ((v.clamp(-32768, 32767) + 32768) >> 8) as u8;
    let s = p.sticks.map(i32::from);
    let [low, high, ..] = buttons.to_le_bytes();
    [axis(s[0]), axis(-s[1]), axis(s[2]), axis(-s[3]), low, high, bits(p.buttons, &[(1 << 16, 0), (1 << 17, 1)]) as u8, p.triggers[0], p.triggers[1]]
}

pub fn report(serial: u32, xbox: bool, p: &Pad) -> [u8; 20] {
    if xbox { packet(serial, &xbox_report(p)) } else { packet(serial, &sony_report(p)) }
}

/// Request for the vibration a game asks for: `XUSB_REQUEST_NOTIFICATION` is 12 bytes and `DS4_REQUEST_NOTIFICATION`, 16.
pub fn listen(serial: u32, xbox: bool) -> Vec<u8> {
    if xbox { packet::<12>(serial, &[]).to_vec() } else { packet::<16>(serial, &[]).to_vec() }
}
/// The big motor and the small one.
pub fn motors(answer: &[u8], xbox: bool) -> [u8; 2] {
    if xbox { [answer[8], answer[9]] } else { [answer[9], answer[8]] }
}

/// HidHide: `CTL_CODE(32769, n, METHOD_BUFFERED, FILE_READ_DATA)`. Each one is followed by the order that sets it.
const fn hide_code(function: u32) -> u32 {
    32769 << 16 | READ << 14 | function << 2
}
pub const APPS: u32 = hide_code(2048);
pub const DEVICES: u32 = hide_code(2050);
pub const ACTIVE: u32 = hide_code(2052);
pub const INVERSE: u32 = hide_code(2054);
pub const SET: u32 = 1 << 2;

pub fn to_multi(list: &[String]) -> Vec<u16> {
    list.iter().flat_map(|s| s.encode_utf16().chain([0])).chain([0]).collect()
}
pub fn from_multi(text: &[u16]) -> Vec<String> {
    text.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

/// What HidHide has.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Lists {
    pub devices: Vec<String>,
    pub apps: Vec<String>,
    pub active: bool,
    /// The list of programs is of those that do not see the devices, and not of those that do.
    pub inverse: bool,
}

/// What this program has added to HidHide. It is saved before doing it, so it can be undone after a crash.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Mark {
    pub devices: Vec<String>,
    pub app: Option<String>,
    /// It was turned off.
    pub activated: bool,
}

fn has(list: &[String], s: &str) -> bool {
    list.iter().any(|l| l.to_lowercase() == s.to_lowercase())
}

impl Lists {
    /// Hides `paths` from every program but this one, touching nothing else.
    pub fn hide(&mut self, mark: &mut Mark, app: &str, paths: &[String]) -> Result<()> {
        if self.inverse && has(&self.apps, app) {
            return Err(Error::Busy("HidHide has the inverse mode on and AllPeripheral in its list. Take it out of the list".into()));
        }
        if !self.active && !self.devices.is_empty() && !mark.activated {
            // Turning it on would hide those too.
            return Err(Error::Busy("HidHide is off but has devices in its list. Turn it on or empty the list".into()));
        }
        for p in paths.iter().filter(|p| !p.is_empty()) {
            if !has(&self.devices, p) {
                self.devices.push(p.clone());
                mark.devices.push(p.clone());
            }
        }
        if !self.inverse && !has(&self.apps, app) {
            self.apps.push(app.into());
            mark.app = Some(app.into());
        }
        mark.activated |= !self.active;
        self.active = true;
        Ok(())
    }

    /// Takes out what the mark says was added, except what is still in use.
    pub fn show(&mut self, mark: &mut Mark, keep: &[String]) {
        let (stay, go): (Vec<_>, Vec<_>) = mark.devices.drain(..).partition(|d| has(keep, d));
        self.devices.retain(|d| !has(&go, d));
        mark.devices = stay;
        if !mark.devices.is_empty() {
            return;
        }
        if let Some(app) = mark.app.take() {
            self.apps.retain(|a| !has(std::slice::from_ref(&app), a));
        }
        // If someone has added others meanwhile, turning it off would show them.
        if std::mem::take(&mut mark.activated) && self.devices.is_empty() {
            self.active = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::pads::bit;

    fn on(names: &[&str]) -> u32 {
        names.iter().map(|n| bit(n).unwrap()).sum()
    }

    /// The codes and sizes that the header of ViGEmClient gives.
    #[test]
    fn vigem() {
        assert_eq!([PLUGIN, UNPLUG, CHECK_VERSION, WAIT_READY], [0x2aa004, 0x2aa008, 0x2aa00c, 0x2aa010]);
        assert_eq!([notify(true), submit(true), submit(false), notify(false), USER_INDEX], [0x2ae804, 0x2aa808, 0x2aa80c, 0x2aa810, 0x2ae81c]);
        assert_eq!(version(), [8, 0, 0, 0, 1, 0, 0, 0]);
        assert_eq!(plugin(3, true), [16, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0x5e, 4, 0x8e, 2]);
        assert_eq!(plugin(1, false)[8..], [2, 0, 0, 0, 0x4c, 5, 0xc4, 5]);
        assert_eq!((index(1)[0], listen(1, true).len(), listen(1, false).len()), (12, 12, 16));
        let mut answer = [0; 16];
        answer[8..10].copy_from_slice(&[7, 9]);
        assert_eq!((motors(&answer, true), motors(&answer, false)), ([7, 9], [9, 7]));
    }

    #[test]
    fn reports() {
        let p = Pad { buttons: on(&["a", "guide", "up", "left", "lb"]), sticks: [1, -2, 32767, -32768], triggers: [3, 4] };
        assert_eq!(report(1, true, &p), [20, 0, 0, 0, 1, 0, 0, 0, 5, 0x15, 3, 4, 1, 0, 0xfe, 0xff, 0xff, 0x7f, 0, 0x80]);
        let back = from_xbox(0x1505, [3, 4], p.sticks);
        assert_eq!(back, Pad { buttons: p.buttons | on(&["lt", "rt"]), ..p });
        assert_eq!(report(2, false, &p), [20, 0, 0, 0, 2, 0, 0, 0, 128, 128, 255, 255, 0x27, 1, 1, 3, 4, 0, 0, 0]);
        assert_eq!(sony_report(&Pad::default()), [128, 128, 128, 128, 8, 0, 0, 0, 0]);
        // Both ends of the pad at once are nothing.
        assert_eq!(sony_report(&Pad { buttons: on(&["up", "down"]), ..Default::default() })[4], 8);
    }

    #[test]
    fn hidhide() {
        assert_eq!([APPS, APPS + SET, DEVICES, ACTIVE, INVERSE], [0x8001_6000, 0x8001_6004, 0x8001_6008, 0x8001_6010, 0x8001_6018]);
        let two = ["a".to_string(), "ñ".to_string()];
        assert_eq!(to_multi(&two), [97, 0, 241, 0, 0]);
        assert_eq!(from_multi(&to_multi(&two)), two);
        assert_eq!((to_multi(&[]), from_multi(&[0, 0])), (vec![0], vec![]));
    }

    #[test]
    fn hidhide_ends_as_it_was() {
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let (off, on) = (Lists::default(), Lists { devices: v(&["HID\\OTHER"]), apps: v(&["other.exe"]), active: true, inverse: false });
        for start in [off.clone(), on, Lists { inverse: true, ..off.clone() }] {
            let (mut now, mut mark) = (start.clone(), Mark::default());
            now.hide(&mut mark, "me.exe", &v(&["HID\\1", "USB\\1"])).unwrap();
            assert!(now.active && has(&now.devices, "hid\\1") && has(&now.apps, "me.exe") != start.inverse);
            now.hide(&mut mark, "me.exe", &v(&["HID\\2"])).unwrap();
            // One of the two controllers goes.
            now.show(&mut mark, &v(&["HID\\2"]));
            assert!(now.active && !has(&now.devices, "HID\\1") && has(&now.devices, "HID\\2"));
            now.show(&mut mark, &[]);
            assert_eq!((now, mark), (start, Mark::default()));
        }
        // What was already there stays there.
        let start = Lists { devices: v(&["HID\\1"]), apps: v(&["me.exe"]), active: true, inverse: false };
        let (mut now, mut mark) = (start.clone(), Mark::default());
        now.hide(&mut mark, "ME.exe", &v(&["hid\\1"])).unwrap();
        now.show(&mut mark, &[]);
        assert_eq!(now, start);
        // It would hide what the user had stopped hiding, or itself.
        assert!(Lists { active: false, ..start.clone() }.hide(&mut Mark::default(), "me.exe", &v(&["HID\\2"])).is_err());
        assert!(Lists { inverse: true, ..start }.hide(&mut Mark::default(), "me.exe", &v(&["HID\\2"])).is_err());
    }
}
