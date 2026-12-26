// SPDX-FileCopyrightText: 2002 Marko Friedemann and contributors (Linux kernel)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Linux: the kernel already knows most controllers. They are read through evdev, and the virtual ones are made with uinput.

use super::{Found, Source, Where, models::Layout, pads::{Input, LT, Pad, RT}};
use crate::{device::{Error, Result}, macros::Event, usages};
use libc::{c_int, ff_effect, input_absinfo, input_event, input_id, uinput_abs_setup, uinput_ff_erase, uinput_ff_upload, uinput_setup};
use std::{collections::HashMap, fs::{self, File, OpenOptions}, hash::{DefaultHasher, Hash, Hasher}, io::{Read, Write}, mem, os::{fd::AsRawFd, unix::fs::OpenOptionsExt}, path::Path, time::{Duration, Instant}};

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const EV_FF: u16 = 0x15;
const EV_UINPUT: u16 = 0x101;
const SYN_DROPPED: u16 = 3;
const REL_WHEEL: u16 = 8;
const FF_RUMBLE: u16 = 0x50;
const KEY_BYTES: usize = 96;
/// Its own ones, so as not to take them for real.
const NAME: &str = "AllPeripheral virtual";

fn io(e: std::io::Error) -> Error {
    if e.raw_os_error() == Some(libc::ENODEV) { Error::Offline } else { Error::Io(e.to_string()) }
}

/// Calls the driver with a pointer to `v`.
fn ioctl<T>(f: &File, request: u64, v: &mut T) -> Result<()> {
    // SAFETY: every request here takes a pointer to a structure of this type, which lives through the call.
    if unsafe { libc::ioctl(f.as_raw_fd(), request as _, v as *mut T) } < 0 { Err(io(std::io::Error::last_os_error())) } else { Ok(()) }
}
/// Calls the driver with a number, or with nothing if it takes nothing.
fn ioctl_int(f: &File, request: u64, v: c_int) -> Result<()> {
    // SAFETY: every request here takes an integer by value.
    if unsafe { libc::ioctl(f.as_raw_fd(), request as _, v) } < 0 { Err(io(std::io::Error::last_os_error())) } else { Ok(()) }
}

/// `_IOC(direction, type, number, size)`: 1 writes, 2 reads.
const fn ioc(direction: u64, kind: u8, number: u64, size: usize) -> u64 {
    direction << 30 | (size as u64) << 16 | (kind as u64) << 8 | number
}

fn text(at: &Path, name: &str) -> String {
    fs::read_to_string(at.join(name)).unwrap_or_default().trim().to_string()
}

/// Whether one of the masks of `/sys/class/input/…/capabilities` has a bit. The last word is the lowest.
fn capable(mask: &str, bit: usize) -> bool {
    let wide = usize::BITS as usize;
    mask.split_whitespace().rev().nth(bit / wide).and_then(|w| usize::from_str_radix(w, 16).ok()).is_some_and(|w| w >> (bit % wide) & 1 != 0)
}

pub fn list(_: &[u32]) -> Vec<Found> {
    let mut nodes: Vec<_> = fs::read_dir("/sys/class/input").into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("event"))).collect();
    nodes.sort();
    nodes.iter().filter_map(|n| look(n)).collect()
}

fn look(node: &Path) -> Option<Found> {
    let real = fs::canonicalize(node).ok()?;
    // Those made with uinput, by this program or by another. The ones over Bluetooth hang from `uhid`.
    if real.to_string_lossy().contains("/devices/virtual/input/") {
        return None;
    }
    let device = node.join("device");
    let keys = text(&device, "capabilities/key");
    let id = |name: &str| u16::from_str_radix(&text(&device, name), 16).ok();
    let (vid, pid) = (id("id/vendor")?, id("id/product")?);
    // BTN_JOYSTICK or BTN_SOUTH, and some axis: a Wii Remote is the only one with none.
    let axes = !text(&device, "capabilities/abs").split_whitespace().all(|w| w.bytes().all(|b| b == b'0'));
    if !capable(&keys, 0x120) && !capable(&keys, 0x130) || !axes && vid != 0x057e {
        return None;
    }
    let bluetooth = match id("id/bustype") {
        Some(3) => Some(false),
        Some(5) => Some(true),
        _ => None,
    };
    let battery = fs::read_dir(device.join("device/power_supply")).into_iter().flatten().flatten().find_map(|p| Some((text(&p.path(), "capacity").parse().ok()?, text(&p.path(), "status") == "Charging")));
    Some(Found::new(vid, pid, &text(&device, "name"), bluetooth, battery, Where::Evdev(Path::new("/dev/input").join(node.file_name()?))))
}

/// Whether something has been plugged in or taken out since `seen`.
pub fn changed(seen: &mut u64) -> bool {
    let mut names: Vec<_> = fs::read_dir("/dev/input").into_iter().flatten().flatten().map(|e| e.file_name()).collect();
    names.sort();
    let mut h = DefaultHasher::new();
    names.hash(&mut h);
    let now = h.finish();
    mem::replace(seen, now) != now
}

/// Which bit each key is. Xbox drivers call X what the rest call the button at the top.
fn button(code: u16, xbox: bool) -> Option<u8> {
    Some(match code {
        0x130 => 0,
        0x131 => 1,
        0x133 => if xbox { 2 } else { 3 },
        0x134 => if xbox { 3 } else { 2 },
        0x136 => 4,
        0x137 => 5,
        0x138 => 6,
        0x139 => 7,
        0x13a => 8,
        0x13b => 9,
        0x13d => 10,
        0x13e => 11,
        0x13c => 16,
        // The pad, as buttons, and the arrows of a Wii Remote.
        0x220 | 103 => 12,
        0x221 | 108 => 13,
        0x222 | 105 => 14,
        0x223 | 106 => 15,
        // 1, 2, minus and plus of the same.
        0x101 => 2,
        0x102 => 3,
        412 => 8,
        407 => 9,
        // Capture on a Switch controller, and the paddles of an Elite.
        0x135 => 17,
        0x2c0 | 0x2c4 => 21,
        0x2c1 | 0x2c5 => 22,
        _ => return None,
    })
}

/// What each axis is: 0 to 3 a stick, 4 and 5 a trigger, 6 and 7 the pad.
fn axis(code: u16, right_is_z: bool) -> Option<usize> {
    Some(match code {
        0 => 0,
        1 => 1,
        3 => 2,
        4 => 3,
        2 => if right_is_z { 2 } else { 4 },
        5 => if right_is_z { 3 } else { 5 },
        // ABS_GAS and ABS_BRAKE.
        9 => 5,
        10 => 4,
        0x10 => 6,
        0x11 => 7,
        _ => return None,
    })
}

struct Evdev {
    file: File,
    xbox: bool,
    right_is_z: bool,
    /// Whether it has triggers with travel.
    travel: bool,
    ranges: HashMap<u16, (i32, i32)>,
    pad: Pad,
    effect: i16,
    quiet: bool,
}

pub fn open(f: &Found, grab: bool) -> Result<Box<dyn Source>> {
    let Where::Evdev(path) = &f.at else { return Err(Error::Offline) };
    let xbox = f.kind.layout() == Layout::Xbox;
    let how = |write| OpenOptions::new().read(true).write(write).custom_flags(libc::O_NONBLOCK).open(path);
    let file = how(true).or_else(|_| how(false)).map_err(io)?;
    let mut ranges = HashMap::new();
    for code in [0u16, 1, 2, 3, 4, 5, 9, 10, 0x10, 0x11] {
        // SAFETY: a plain data structure.
        let mut a: input_absinfo = unsafe { mem::zeroed() };
        if ioctl(&file, ioc(2, b'E', 0x40 + code as u64, mem::size_of::<input_absinfo>()), &mut a).is_ok() && a.maximum > a.minimum {
            ranges.insert(code, (a.minimum, a.maximum));
        }
    }
    // Without ABS_RX, the right stick is Z and RZ.
    let right_is_z = !ranges.contains_key(&3);
    let travel = ranges.keys().any(|c| matches!(axis(*c, right_is_z), Some(4 | 5)));
    let mut e = Evdev { file, xbox, right_is_z, travel, ranges, pad: Pad::default(), effect: -1, quiet: true };
    if grab {
        ioctl_int(&e.file, ioc(1, b'E', 0x90, 4), 1).map_err(|_| Error::Busy("another program already has this controller for itself".into()))?;
    }
    e.sync()?;
    Ok(Box::new(e))
}

impl Evdev {
    /// Reads how everything is now, at the start or after losing events.
    fn sync(&mut self) -> Result<()> {
        self.pad = Pad::default();
        let mut keys = [0u8; KEY_BYTES];
        ioctl(&self.file, ioc(2, b'E', 0x18, KEY_BYTES), &mut keys)?;
        for code in (0..KEY_BYTES as u16 * 8).filter(|c| keys[*c as usize / 8] >> (c % 8) & 1 != 0) {
            self.take(EV_KEY, code, 1);
        }
        for code in self.ranges.keys().copied().collect::<Vec<_>>() {
            // SAFETY: a plain data structure.
            let mut a: input_absinfo = unsafe { mem::zeroed() };
            ioctl(&self.file, ioc(2, b'E', 0x40 + code as u64, mem::size_of::<input_absinfo>()), &mut a)?;
            self.take(EV_ABS, code, a.value);
        }
        Ok(())
    }

    fn take(&mut self, kind: u16, code: u16, value: i32) {
        let mut press = |bit: u32, on: bool| if on { self.pad.buttons |= bit } else { self.pad.buttons &= !bit };
        match kind {
            EV_KEY => {
                if let Some(b) = button(code, self.xbox) {
                    press(1 << b, value != 0);
                    if !self.travel && (b == 6 || b == 7) {
                        self.pad.triggers[b as usize - 6] = if value != 0 { 255 } else { 0 };
                    }
                }
            }
            EV_ABS => {
                let (Some(&(min, max)), Some(i)) = (self.ranges.get(&code), axis(code, self.right_is_z)) else { return };
                // From 0 to 65535, whatever its range is.
                let v = (value.clamp(min, max) as i64 - min as i64) * 65535 / (max as i64 - min as i64);
                match i {
                    0..=3 => {
                        // The middle of 0-255 is 127.5, and it rests at 127 or 128.
                        let v = (v - 32768) as i32;
                        let v = if v.abs() < 300 && (max as i64 - min as i64) < 1024 { 0 } else { v };
                        self.pad.sticks[i] = if i % 2 == 1 { -v } else { v }.clamp(-32767, 32767) as i16;
                    }
                    4 | 5 => {
                        self.pad.triggers[i - 4] = (v >> 8) as u8;
                        press([LT, RT][i - 4], v >> 8 > 0);
                    }
                    _ => {
                        let (low, high) = if i == 6 { (1 << 14, 1 << 15) } else { (1 << 12, 1 << 13) };
                        press(low, v < 16384);
                        press(high, v > 49152);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The next event, or nothing if there is none yet.
fn next(f: &File) -> Result<Option<input_event>> {
    let mut b = [0u8; mem::size_of::<input_event>()];
    match (&*f).read(&mut b) {
        // SAFETY: the kernel writes whole events, which are plain data.
        Ok(n) if n == b.len() => Ok(Some(unsafe { mem::transmute::<[u8; mem::size_of::<input_event>()], input_event>(b) })),
        Ok(_) => Err(Error::Offline),
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(io(e)),
    }
}

fn put(f: &File, kind: u16, code: u16, value: i32) -> Result<()> {
    // SAFETY: a plain data structure, and then its bytes, which it fills whole.
    let bytes = unsafe {
        let mut e: input_event = mem::zeroed();
        (e.type_, e.code, e.value) = (kind, code, value);
        mem::transmute::<input_event, [u8; mem::size_of::<input_event>()]>(e)
    };
    (&*f).write_all(&bytes).map_err(io)
}

impl Source for Evdev {
    fn read(&mut self, ms: i32) -> Result<Option<Input>> {
        let end = Instant::now() + Duration::from_millis(ms.max(0) as u64);
        loop {
            while let Some(e) = next(&self.file)? {
                match (e.type_, e.code) {
                    (EV_SYN, SYN_DROPPED) => self.sync()?,
                    (EV_SYN, _) => return Ok(Some(Input { pad: self.pad, ..Default::default() })),
                    (kind, code) => self.take(kind, code, e.value),
                }
            }
            let left = end.saturating_duration_since(Instant::now()).as_millis() as c_int;
            if left == 0 {
                return Ok(None);
            }
            let mut p = libc::pollfd { fd: self.file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: one element, which lives through the call.
            unsafe { libc::poll(&mut p, 1, left) };
        }
    }

    fn rumble(&mut self, strong: u8, weak: u8) -> Result<()> {
        if self.quiet && (strong, weak) == (0, 0) {
            return Ok(());
        }
        // SAFETY: a plain data structure.
        let mut e: ff_effect = unsafe { mem::zeroed() };
        (e.type_, e.id) = (FF_RUMBLE, self.effect);
        // With no length it goes on until it is told to stop.
        e.u[0] = ((strong as u64 * 257) | ((weak as u64 * 257) << 16)) as _;
        ioctl(&self.file, ioc(1, b'E', 0x80, mem::size_of::<ff_effect>()), &mut e)?;
        self.effect = e.id;
        self.quiet = (strong, weak) == (0, 0);
        put(&self.file, EV_FF, e.id as u16, !self.quiet as i32)
    }
}

const UINPUT: &str = "/dev/uinput";

fn uinput(name: &str, vid: u16, pid: u16, bits: &[(u64, u16)], axes: &[(u16, i32, i32)], effects: u32) -> Result<File> {
    let f = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(UINPUT).map_err(|e| Error::Busy(format!("this user cannot use {UINPUT} ({e})")))?;
    for (request, bit) in bits {
        ioctl_int(&f, ioc(1, b'U', *request, 4), *bit as c_int)?;
    }
    // SAFETY: plain data structures.
    let mut setup: uinput_setup = unsafe { mem::zeroed() };
    setup.id = input_id { bustype: 3, vendor: vid, product: pid, version: 0x110 };
    setup.ff_effects_max = effects;
    for (to, from) in setup.name.iter_mut().zip(format!("{NAME} {name}").bytes().take(79)) {
        *to = from as _;
    }
    ioctl(&f, ioc(1, b'U', 3, mem::size_of::<uinput_setup>()), &mut setup)?;
    for (code, min, max) in axes {
        // SAFETY: a plain data structure.
        let mut a: uinput_abs_setup = unsafe { mem::zeroed() };
        a.code = *code;
        (a.absinfo.minimum, a.absinfo.maximum) = (*min, *max);
        ioctl(&f, ioc(1, b'U', 4, mem::size_of::<uinput_abs_setup>()), &mut a)?;
    }
    ioctl_int(&f, ioc(0, b'U', 1, 0), 0)?;
    // It goes away on its own when the file is closed.
    Ok(f)
}

const SET_EV: u64 = 100;
const SET_KEY: u64 = 101;
const SET_REL: u64 = 102;
const SET_ABS: u64 = 103;
const SET_FF: u64 = 107;

/// BTN_ codes of the buttons that are not triggers nor the pad, by bit.
const CODES: [(u8, u16); 11] = [(0, 0x130), (1, 0x131), (2, 0x133), (3, 0x134), (4, 0x136), (5, 0x137), (8, 0x13a), (9, 0x13b), (10, 0x13d), (11, 0x13e), (16, 0x13c)];
const AXES: [(u16, i32, i32); 8] = [(0, -32768, 32767), (1, -32768, 32767), (3, -32768, 32767), (4, -32768, 32767), (2, 0, 255), (5, 0, 255), (0x10, -1, 1), (0x11, -1, 1)];

fn code_of(code: u16, xbox: bool) -> u16 {
    match (xbox, code) {
        (false, 0x133) => 0x134,
        (false, 0x134) => 0x133,
        _ => code,
    }
}

fn values(p: &Pad) -> [i32; 8] {
    let s = p.sticks.map(i32::from);
    let on = |b: u32| (p.buttons >> b & 1) as i32;
    [s[0], (-s[1]).min(32767), s[2], (-s[3]).min(32767), p.triggers[0] as i32, p.triggers[1] as i32, on(15) - on(14), on(13) - on(12)]
}

pub struct Virtual {
    file: File,
    xbox: bool,
    last: Pad,
    /// Vibrations the game has uploaded: both motors and how long.
    effects: HashMap<i16, ([u8; 2], u16)>,
    until: Option<Instant>,
}

impl Virtual {
    pub fn new(xbox: bool) -> Result<Self> {
        let mut bits = vec![(SET_EV, EV_KEY), (SET_EV, EV_ABS), (SET_EV, EV_FF), (SET_FF, FF_RUMBLE)];
        bits.extend(CODES.iter().map(|(_, c)| (SET_KEY, *c)));
        bits.extend(AXES.iter().map(|(c, ..)| (SET_ABS, *c)));
        let (vid, pid) = if xbox { (0x045e, 0x028e) } else { (0x054c, 0x05c4) };
        Ok(Virtual { file: uinput("controller", vid, pid, &bits, &AXES, 16)?, xbox, last: Pad::default(), effects: HashMap::new(), until: None })
    }

    /// Only XInput numbers them.
    pub fn slot(&self) -> Option<u32> {
        None
    }

    pub fn send(&mut self, p: &Pad, always: bool) -> Result<()> {
        if *p == self.last && !always {
            return Ok(());
        }
        for (bit, code) in CODES {
            let now = p.buttons >> bit & 1;
            if now != self.last.buttons >> bit & 1 {
                put(&self.file, EV_KEY, code_of(code, self.xbox), now as i32)?;
            }
        }
        for ((code, ..), (now, old)) in AXES.iter().zip(values(p).iter().zip(values(&self.last))) {
            if *now != old {
                put(&self.file, EV_ABS, *code, *now)?;
            }
        }
        self.last = *p;
        put(&self.file, EV_SYN, 0, 0)
    }

    pub fn rumble(&mut self) -> Option<[u8; 2]> {
        let mut out = None;
        while let Ok(Some(e)) = next(&self.file) {
            match (e.type_, e.code) {
                // The game waits until it is answered.
                (EV_UINPUT, 1) => {
                    // SAFETY: a plain data structure.
                    let mut u: uinput_ff_upload = unsafe { mem::zeroed() };
                    u.request_id = e.value as u32;
                    if ioctl(&self.file, ioc(3, b'U', 200, mem::size_of::<uinput_ff_upload>()), &mut u).is_ok() {
                        let raw = u.effect.u[0] as u64;
                        self.effects.insert(u.effect.id, ([(raw >> 8) as u8, (raw >> 24) as u8], u.effect.replay.length));
                        u.retval = 0;
                        let _ = ioctl(&self.file, ioc(1, b'U', 201, mem::size_of::<uinput_ff_upload>()), &mut u);
                    }
                }
                (EV_UINPUT, 2) => {
                    // SAFETY: a plain data structure.
                    let mut u: uinput_ff_erase = unsafe { mem::zeroed() };
                    u.request_id = e.value as u32;
                    if ioctl(&self.file, ioc(3, b'U', 202, mem::size_of::<uinput_ff_erase>()), &mut u).is_ok() {
                        self.effects.remove(&(u.effect_id as i16));
                        u.retval = 0;
                        let _ = ioctl(&self.file, ioc(1, b'U', 203, mem::size_of::<uinput_ff_erase>()), &mut u);
                    }
                }
                (EV_FF, id) => {
                    if let Some((motors, ms)) = self.effects.get(&(id as i16)) {
                        out = Some(if e.value > 0 { *motors } else { [0; 2] });
                        self.until = (e.value > 0 && *ms > 0).then(|| Instant::now() + Duration::from_millis(*ms as u64));
                    }
                }
                _ => {}
            }
        }
        if out.is_none() && self.until.is_some_and(|t| Instant::now() >= t) {
            self.until = None;
            out = Some([0; 2]);
        }
        out
    }
}

/// KEY_ codes are those of the first set of scan codes, except the extended ones.
fn key_code(usage: u8) -> Option<u16> {
    const EXTENDED: [(u16, u16); 19] = [
        (0, 119), (0xe01c, 96), (0xe01d, 97), (0xe035, 98), (0xe037, 99), (0xe038, 100), (0xe047, 102), (0xe048, 103), (0xe049, 104), (0xe04b, 105), (0xe04d, 106), (0xe04f, 107), (0xe050, 108), (0xe051, 109), (0xe052, 110),
        (0xe053, 111), (0xe05b, 125), (0xe05c, 126), (0xe05d, 127),
    ];
    // F13 to F24 go apart too.
    if (0x68..=0x73).contains(&usage) {
        return Some(usage as u16 - 0x68 + 183);
    }
    match usages::scancode(usage) {
        code @ 1..0x59 => Some(code),
        code => EXTENDED.iter().find(|(c, _)| *c == code).map(|(_, k)| *k),
    }
}

/// A keyboard with a wheel and mouse buttons that only exists while something uses it.
pub struct Keys(File);

impl Keys {
    pub fn new() -> Result<Self> {
        let mut bits = vec![(SET_EV, EV_KEY), (SET_EV, EV_REL), (SET_REL, 0), (SET_REL, 1), (SET_REL, REL_WHEEL)];
        bits.extend(usages::all().iter().filter_map(|u| key_code(u.key)).chain(0x110..=0x114).map(|c| (SET_KEY, c)));
        uinput("keyboard and mouse", 0, 0, &bits, &[], 0).map(Keys)
    }

    pub fn send(&self, e: &Event) -> bool {
        // Left, right and middle, and then side and extra, which are back and forward.
        let mouse = |b: u8| 0x110 + b.saturating_sub(1) as u16;
        let what = match *e {
            Event::Down { key } => key_code(key).map(|c| (EV_KEY, c, 1)),
            Event::Up { key } => key_code(key).map(|c| (EV_KEY, c, 0)),
            Event::Press { button } => Some((EV_KEY, mouse(button), 1)),
            Event::Release { button } => Some((EV_KEY, mouse(button), 0)),
            Event::Wheel { up } => Some((EV_REL, REL_WHEEL, if up { 1 } else { -1 })),
            Event::Wait { .. } => None,
        };
        what.is_none_or(|(kind, code, value)| put(&self.0, kind, code, value).and_then(|()| put(&self.0, EV_SYN, 0, 0)).is_ok())
    }
}

/// Whether this user can simulate input, and nothing: the hiding is done by the kernel.
pub fn drivers() -> (bool, bool) {
    // SAFETY: the text ends in zero.
    (unsafe { libc::access(c"/dev/uinput".as_ptr(), libc::R_OK | libc::W_OK) } == 0, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::pads::bit;

    /// The numbers of `input.h` and `uinput.h`.
    #[test]
    fn numbers() {
        assert_eq!(ioc(1, b'E', 0x90, 4), 0x4004_4590);
        assert_eq!(ioc(0, b'U', 1, 0), 0x5501);
        assert_eq!(ioc(1, b'U', 100, 4), 0x4004_5564);
        assert_eq!((mem::size_of::<input_event>(), mem::size_of::<uinput_setup>(), mem::size_of::<uinput_abs_setup>(), mem::size_of::<input_absinfo>()), (24, 92, 28, 24));
        assert_eq!((mem::size_of::<ff_effect>(), mem::size_of::<uinput_ff_upload>(), mem::size_of::<uinput_ff_erase>()), (48, 104, 12));
        assert!(capable("7cdb000000000000 0 0 0 0", 0x130) && !capable("7cdb000000000000 0 0 0 0", 0x120) && !capable("", 5));
        for u in usages::all() {
            assert!(key_code(u.key).is_some_and(|c| c < 768), "{}", u.label);
        }
        assert_eq!([4, 0x52, 0x68, 0x48].map(key_code), [Some(30), Some(103), Some(183), Some(119)]);
    }

    fn evdev(xbox: bool, ranges: &[(u16, i32, i32)]) -> Evdev {
        let ranges: HashMap<_, _> = ranges.iter().map(|(c, a, b)| (*c, (*a, *b))).collect();
        let right_is_z = !ranges.contains_key(&3);
        let travel = ranges.keys().any(|c| matches!(axis(*c, right_is_z), Some(4 | 5)));
        Evdev { file: File::open("/dev/null").unwrap(), xbox, right_is_z, travel, ranges, pad: Pad::default(), effect: -1, quiet: true }
    }

    #[test]
    fn events() {
        let mut e = evdev(true, &AXES);
        for (kind, code, value) in [(EV_KEY, 0x133, 1), (EV_KEY, 0x13c, 1), (EV_ABS, 1, -32768), (EV_ABS, 5, 128), (EV_ABS, 0x10, 1), (EV_KEY, 0x133, 0), (EV_KEY, 0x134, 1)] {
            e.take(kind, code, value);
        }
        let on = |names: &[&str]| names.iter().map(|n| bit(n).unwrap()).sum::<u32>();
        assert_eq!(e.pad, Pad { buttons: on(&["y", "guide", "right", "rt"]), sticks: [0, 32767, 0, 0], triggers: [0, 128] });
        // A DualSense: 0-255 sticks, and the button at the top is 0x133.
        let mut e = evdev(false, &[(0, 0, 255), (3, 0, 255), (2, 0, 255)]);
        e.take(EV_KEY, 0x133, 1);
        e.take(EV_ABS, 0, 127);
        e.take(EV_ABS, 3, 255);
        assert_eq!((e.pad.buttons, e.pad.sticks), (on(&["y"]), [0, 0, 32767, 0]));
        // A Switch one: its triggers are buttons. A generic one: its right stick is Z.
        let mut e = evdev(false, &[(3, -10, 10)]);
        e.take(EV_KEY, 0x139, 1);
        assert_eq!(e.pad.triggers, [0, 255]);
        let mut e = evdev(false, &[(5, 0, 1000)]);
        e.take(EV_ABS, 5, 1000);
        assert_eq!(e.pad.sticks[3], -32767);
        let p = Pad { buttons: on(&["left", "up"]), sticks: [5, i16::MIN, 0, 7], triggers: [1, 2] };
        assert_eq!(values(&p), [5, 32767, 0, -7, 1, 2, -1, -1]);
    }

    /// Makes a virtual one and reads it back, so it needs permission: `cargo test -- --ignored there_and_back`.
    #[test]
    #[ignore]
    fn there_and_back() {
        let mut v = Virtual::new(true).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let mine = |n: &std::path::PathBuf| text(&n.join("device"), "name") == format!("{NAME} controller");
        let node = fs::read_dir("/sys/class/input").unwrap().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().contains("event")).find(mine).unwrap();
        assert_eq!(look(&node).map(|f| f.key), None, "its own ones are not controllers");
        let at = Where::Evdev(Path::new("/dev/input").join(node.file_name().unwrap()));
        let mut real = open(&Found::new(0x045e, 0x028e, "", None, None, at), true).unwrap();
        let p = Pad { buttons: ["x", "up", "lt", "guide"].iter().map(|n| bit(n).unwrap()).sum(), sticks: [100, -200, 32767, -32767], triggers: [77, 0] };
        v.send(&p, false).unwrap();
        assert_eq!(real.read(500).unwrap().unwrap().pad, p);
        // The vibration goes the other way. Whoever asks for it waits until it is answered.
        let game = std::thread::spawn(move || {
            let mut got = vec![];
            for _ in 0..100 {
                got.extend(v.rumble());
                std::thread::sleep(Duration::from_millis(5));
            }
            got
        });
        real.rumble(200, 100).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        real.rumble(0, 0).unwrap();
        let got = game.join().unwrap();
        assert_eq!((got.first(), got.last()), (Some(&[200, 100]), Some(&[0, 0])));
        let keys = Keys::new().unwrap();
        assert!(keys.send(&Event::Wheel { up: true }));
    }
}
