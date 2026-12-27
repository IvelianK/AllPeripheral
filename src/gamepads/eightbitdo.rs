// SPDX-FileCopyrightText: 2026 Miguel Sanz
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origin, version and the original's MIT license: THIRD_PARTY.md.
//! 8BitDo Ultimate 2 Wireless: its three profiles. Protocol per 8bitdo-ultimate2-linux (MIT).

use super::*;
use std::ops::Range;

/// It is not the one in use, so it is not what a scene changes.
const PROFILE: &str = "edited_profile";

const NAME: &str = "8BitDo Ultimate 2 Wireless";
const VID: u16 = 0x2dc8;
/// Product and usage page: over the cable and through its receiver.
pub const IDS: [(u16, u16); 2] = [(0x310b, 0xff7a), (0x6013, 0xffa0)];
const REPORT: usize = 64;
/// Largest piece of the record in a report.
const CHUNK: usize = 45;

const WRITE: u16 = 1;
const READ: u16 = 2;
const COMMIT: u16 = 6;
/// Stops the input reports while it is written.
const INPUT: u16 = 7;
const SET_THEME: u16 = 0x40;
const GET_THEME: u16 = 0x41;

/// The three profiles and what they share.
const SIZE: usize = 1592;
const MODE: usize = 16;
const CURRENT: usize = 18;
const ON: [u8; 4] = 0x2020_0911u32.to_le_bytes();
const DISABLED: [u8; 4] = 0x2019_0000u32.to_le_bytes();

/// A part of a profile, with its own mark of being in use at the start: where the one of the first profile is, and its size.
type Part = (usize, usize);
const FLAG: Part = (0, 4);
const TITLE: Part = (20, 32);
const RUMBLE: Part = (116, 12);
const STICKS: Part = (152, 8);
const TRIGGERS: Part = (176, 8);
const SPECIAL: Part = (200, 8);
const MAPPING: Part = (224, 92);
const MACROS: Part = (500, 216);
const TRIGGER_RUMBLE: Part = (1148, 8);
const MOTION: Part = (1172, 12);
const DYNAMIC: Part = (1208, 12);
const WHEEL: Part = (1244, 16);
const CUSTOM: Part = (1292, 100);
const PARTS: [Part; 9] = [RUMBLE, STICKS, TRIGGERS, SPECIAL, MAPPING, TRIGGER_RUMBLE, DYNAMIC, WHEEL, CUSTOM];

#[derive(Clone, Copy)]
enum Field {
    /// A float from 0 to 1.
    Float,
    /// A byte that goes up to this. The start and the end of a range are together.
    Byte(u8),
    /// A percentage that starts at 1.
    Percent,
    /// Bit of the special functions.
    Bit(u16),
}
use Field::*;

#[rustfmt::skip]
const FIELDS: [(&str, &str, &str, Part, usize, Field); 22] = [
    ("stick_left_start", "Sticks", "Left stick: dead zone", STICKS, 4, Byte(128)),
    ("stick_left_end", "Sticks", "Left stick: where it reaches the maximum", STICKS, 5, Byte(128)),
    ("stick_right_start", "Sticks", "Right stick: dead zone", STICKS, 6, Byte(128)),
    ("stick_right_end", "Sticks", "Right stick: where it reaches the maximum", STICKS, 7, Byte(128)),
    ("stick_left_invert_x", "Sticks", "Left stick: invert horizontally", SPECIAL, 4, Bit(1)),
    ("stick_left_invert_y", "Sticks", "Left stick: invert vertically", SPECIAL, 4, Bit(2)),
    ("stick_right_invert_x", "Sticks", "Right stick: invert horizontally", SPECIAL, 4, Bit(4)),
    ("stick_right_invert_y", "Sticks", "Right stick: invert vertically", SPECIAL, 4, Bit(8)),
    ("stick_swap", "Sticks", "Swap the sticks", SPECIAL, 4, Bit(0x10)),
    ("stick_dpad", "Sticks", "Swap the left stick and the directional pad", SPECIAL, 4, Bit(0x100)),
    ("trigger_left_start", "Triggers", "Left trigger: dead zone", TRIGGERS, 4, Byte(255)),
    ("trigger_left_end", "Triggers", "Left trigger: where it reaches the maximum", TRIGGERS, 5, Byte(255)),
    ("trigger_right_start", "Triggers", "Right trigger: dead zone", TRIGGERS, 6, Byte(255)),
    ("trigger_right_end", "Triggers", "Right trigger: where it reaches the maximum", TRIGGERS, 7, Byte(255)),
    ("trigger_swap", "Triggers", "Swap the triggers", SPECIAL, 4, Bit(0x80)),
    ("vibration_left", "Vibration", "Left motor", RUMBLE, 4, Float),
    ("vibration_right", "Vibration", "Right motor", RUMBLE, 8, Float),
    ("vibration_trigger", "Vibration", "Vibration of the triggers", SPECIAL, 4, Bit(0x8000)),
    ("vibration_trigger_left_start", "Vibration", "Left trigger: least vibration", TRIGGER_RUMBLE, 4, Percent),
    ("vibration_trigger_left_end", "Vibration", "Left trigger: most vibration", TRIGGER_RUMBLE, 5, Percent),
    ("vibration_trigger_right_start", "Vibration", "Right trigger: least vibration", TRIGGER_RUMBLE, 6, Percent),
    ("vibration_trigger_right_end", "Vibration", "Right trigger: most vibration", TRIGGER_RUMBLE, 7, Percent),
];

/// Place of each button in the record, plus one.
const ROWS: [&[(u8, &str)]; 3] = [
    &[(7, "LT"), (5, "LB"), (21, "L4"), (22, "R4"), (6, "RB"), (8, "RT")],
    &[(15, "↑"), (16, "↓"), (17, "←"), (18, "→"), (1, "A"), (2, "B"), (3, "X"), (4, "Y")],
    &[(9, "L3"), (20, "PL"), (11, "\u{2212}"), (13, "Star"), (14, "Home"), (12, "+"), (19, "PR"), (10, "R3")],
];
/// What each of them does in a new profile. The ones on the back and next to the bumpers do nothing.
const FACTORY: [u32; 22] = [0x2000, 0x1000, 0x10, 0x20, 0x400, 0x800, 0x4000, 0x8000, 2, 4, 8, 1, 0x1_0000, 0x2_0000, 0x200, 0x100, 0x80, 0x40, 0, 0, 0, 0];

fn actions() -> Vec<Action> {
    const BUTTONS: [(&str, u32); 21] = [
        ("A", 0x2000), ("B", 0x1000), ("X", 0x10), ("Y", 0x20), ("LB", 0x400), ("RB", 0x800), ("LT", 0x4000), ("RT", 0x8000), ("L3", 2), ("R3", 4), ("\u{2212}", 8), ("+", 1), ("Menu", 0x1_0000), ("Home", 0x2_0000),
        ("↑", 0x200), ("↓", 0x100), ("←", 0x80), ("→", 0x40), ("Screenshot", 0x40_0000), ("Turbo", 0x80_0000), ("Automatic turbo", 0x100_0000),
    ];
    const STICKS: [(&str, u32); 8] = [
        ("Left stick ↑", 0x0800_0010), ("Left stick ↓", 0x0800_0020), ("Left stick ←", 0x0800_0040), ("Left stick →", 0x0800_0080),
        ("Right stick ↑", 0x0800_0001), ("Right stick ↓", 0x0800_0002), ("Right stick ←", 0x0800_0004), ("Right stick →", 0x0800_0008),
    ];
    let buttons = BUTTONS.iter().map(|(l, c)| action("Buttons", l, *c));
    [action("Special", "Off", 0)].into_iter().chain(buttons).chain(STICKS.iter().map(|(l, c)| action("Sticks", l, *c))).collect()
}

const fn effect(value: &'static str, label: &'static str, colors: u8, speed: bool) -> EffectOpt {
    EffectOpt { value, label, colors, speed, direction: false, keys: false, exact: true }
}
const EFFECTS: [EffectOpt; 4] = [effect("off", "Off", 0, false), effect("static", "Static", 1, false), effect("dynamic", "Dynamic", 2, false), effect("wheel", "Hot wheel", 2, true)];
const SPEEDS: [u8; 3] = [1, 7, 15];

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    all.iter().filter(|d| d.vendor_id() == VID && IDS.contains(&(d.product_id(), d.usage_page()))).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    #[cfg(target_os = "linux")]
    let awake = joystick(key).ok_or(Error::Offline)?;
    let io = open_path(api, d)?;
    Ok(vec![Box::new(Pad {
        io,
        pid: d.product_id(),
        slot: None,
        #[cfg(target_os = "linux")]
        _awake: Some(awake),
    })])
}

/// The controller only answers while something reads it as a joystick. Windows always does; here, whoever has it open. Otherwise it
/// stops until it is plugged in again.
#[cfg(target_os = "linux")]
fn joystick(hidraw: &str) -> Option<std::fs::File> {
    let name = std::path::Path::new(hidraw).file_name()?;
    let interface = std::fs::canonicalize(std::path::Path::new("/sys/class/hidraw").join(name).join("device")).ok()?;
    let usb = interface.parent()?.parent()?;
    let mut nodes: Vec<_> = std::fs::read_dir("/sys/class/input").ok()?.flatten().map(|e| e.path()).filter(|p| std::fs::canonicalize(p.join("device")).is_ok_and(|d| d.starts_with(usb))).filter_map(|p| p.file_name()?.to_str().map(String::from)).filter(|n| n.starts_with("js") || n.starts_with("event")).collect();
    // The `js` ones first.
    nodes.sort_by_key(|n| !n.starts_with("js"));
    nodes.iter().find_map(|n| std::fs::File::open(format!("/dev/input/{n}")).ok())
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, &'static str, Vec<&'static str>)> {
    IDS.into_iter().map(|i| (VID, i.0, NAME, vec!["edited_profile buttons effect battery stick_left_start trigger_left_start vibration_left"]))
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Pad { pid: IDS[i].0, ..Pad::new(port) })
}

struct Pad<P: Port> {
    io: P,
    pid: u16,
    /// The one being changed, if it is not the one in use.
    slot: Option<u8>,
    #[cfg(target_os = "linux")]
    _awake: Option<std::fs::File>,
}

/// CRC-16/MODBUS.
pub(super) fn crc(data: &[u8]) -> u16 {
    data.iter().fold(0xffff, |c, b| (0..8).fold(c ^ *b as u16, |c, _| if c & 1 != 0 { c >> 1 ^ 0xa001 } else { c >> 1 }))
}

/// Where a part of a profile is.
fn range((at, size): Part, slot: u8) -> Range<usize> {
    let at = at + size * slot as usize;
    at..at + size
}

fn is_on(record: &[u8], part: Part, slot: u8) -> bool {
    record[range(part, slot)][..4] == ON
}

/// What a part has in a new profile.
fn fresh(part: Part) -> Vec<u8> {
    let mut out = ON.to_vec();
    let rgb = |c: [u8; 3]| [c[2], c[1], c[0], 0];
    match part {
        RUMBLE => out.extend([1f32.to_le_bytes(); 2].concat()),
        STICKS => out.extend([17, 128, 17, 128]),
        TRIGGERS => out.extend([0, 255, 0, 255]),
        MAPPING => out.extend(FACTORY.iter().flat_map(|c| c.to_le_bytes())),
        TRIGGER_RUMBLE => out.extend([1, 100, 1, 100]),
        DYNAMIC => out.extend([rgb([0x26, 0, 0x32]), rgb([8, 0x4e, 0x50])].concat()),
        WHEEL => out.extend([rgb([0xcc, 0x62, 0]), rgb([0xcc, 0, 0]), [7, 0, 0, 0]].concat()),
        CUSTOM => out.extend([rgb([0x7e, 0x32, 0]); 24].concat()),
        _ => {}
    }
    out.resize(part.1, 0);
    out
}

/// Whether there is a profile, even if it is disabled. In an empty one the mark is erased or zero.
fn kept(record: &[u8], slot: u8) -> bool {
    !matches!(record[range(FLAG, slot)], [0, 0, 0, 0] | [0xff, 0xff, 0xff, 0xff])
}

/// A part as it is, or as a new profile would have it if it is not in use.
fn part_of(record: &[u8], part: Part, slot: u8) -> Vec<u8> {
    if kept(record, slot) && is_on(record, part, slot) { record[range(part, slot)].to_vec() } else { fresh(part) }
}

/// Makes a profile that was not in use, like the original program does.
fn create(record: &mut [u8], slot: u8) {
    record[range(FLAG, slot)].copy_from_slice(&ON);
    let name: Vec<u8> = format!("Profile {}", slot + 1).encode_utf16().flat_map(u16::to_be_bytes).collect();
    let title = &mut record[range(TITLE, slot)];
    title.fill(0);
    title[..name.len()].copy_from_slice(&name);
    for p in PARTS {
        record[range(p, slot)].copy_from_slice(&fresh(p));
    }
    let motion = &mut record[range(MOTION, slot)];
    motion[..4].copy_from_slice(&DISABLED);
    motion[9..11].copy_from_slice(&[10, 40]);
    let macros = &mut record[range(MACROS, slot)];
    macros.fill(0);
    macros[..4].copy_from_slice(&ON);
    for m in macros[8..].chunks_mut(52) {
        m[32] = 3;
    }
}

/// Whether each of the lights has the same color.
fn plain(p: &[u8]) -> bool {
    p[4..].chunks(4).all(|c| c == &p[4..8])
}

fn shown(record: &[u8], slot: u8, part: Part, at: usize, form: Field) -> Value {
    let p = part_of(record, part, slot);
    match form {
        Float => {
            let v = f32::from_le_bytes([p[at], p[at + 1], p[at + 2], p[at + 3]]);
            if (0.0..=1.0).contains(&v) { json!((v as f64 * 100.0).round()) } else { Value::Null }
        }
        Byte(max) => json!((p[at] as f64 * 100.0 / max as f64).round().min(100.0)),
        Percent => json!((p[at] as f64).clamp(1.0, 100.0)),
        Bit(bit) => json!(u16::from_le_bytes([p[at], p[at + 1]]) & bit != 0),
    }
}

fn put(p: &mut [u8], at: usize, form: Field, v: &Value) -> Result<()> {
    match form {
        Float => p[at..at + 4].copy_from_slice(&((number(v, 0.0, 100.0)? / 100.0) as f32).to_le_bytes()),
        Byte(max) => p[at] = (number(v, 0.0, 100.0)? * max as f64 / 100.0).round() as u8,
        Percent => p[at] = number(v, 1.0, 100.0)?.round() as u8,
        Bit(bit) => {
            let old = u16::from_le_bytes([p[at], p[at + 1]]);
            p[at..at + 2].copy_from_slice(&if toggle(v)? { old | bit } else { old & !bit }.to_le_bytes());
        }
    }
    if matches!(form, Byte(_) | Percent) && p[at & !1] >= p[at | 1] {
        return invalid("the start must be below the end");
    }
    Ok(())
}

impl<P: Port> Pad<P> {
    #[cfg(test)]
    fn new(io: P) -> Self {
        Pad {
            io,
            pid: IDS[1].0,
            slot: None,
            #[cfg(target_os = "linux")]
            _awake: None,
        }
    }

    /// Sends a command and waits for the data of its answer. `place`: size of the record and where the data goes in it.
    fn ask(&self, command: u16, sub: u16, crc: u16, place: [usize; 2], data: &[u8], ms: i32) -> Result<Vec<u8>> {
        for _ in 0..64 {
            if self.io.read(&mut [0; REPORT + 1], 0)? == 0 {
                break;
            }
        }
        let mut b = vec![0x81, 4];
        for n in [command, sub, data.len() as u16, crc] {
            b.extend(n.to_le_bytes());
        }
        b.extend(place.iter().flat_map(|n| (*n as u32).to_le_bytes()));
        b.extend(data);
        b.resize(REPORT, 0);
        self.io.write(&b)?;
        let [lo, hi] = command.to_le_bytes();
        for _ in 0..16 {
            let mut r = [0; REPORT + 1];
            let n = self.io.read(&mut r, ms)?;
            if n == 0 {
                break;
            }
            if r[..6] != [2, 4, 4, 0, lo, hi] {
                continue;
            }
            let size = u16::from_le_bytes([r[6], r[7]]) as usize;
            // The answer to a write gives how much it took, without the data.
            if command == READ && 18 + size > n || size > CHUNK {
                return Err(Error::Rejected("unknown response".into()));
            }
            return Ok(r[18..18 + size].to_vec());
        }
        Err(Error::Offline)
    }

    /// Some requests get no answer: they are repeated.
    fn piece(&self, command: u16, offset: usize, data: &[u8]) -> Result<Vec<u8>> {
        for _ in 0..5 {
            match self.ask(command, 0, crc(data), [SIZE, offset], data, 500) {
                Ok(r) if (1..=data.len()).contains(&r.len()) => return Ok(r),
                Ok(_) => return Err(Error::Rejected("unknown response".into())),
                Err(Error::Offline) => {}
                e => return e,
            }
        }
        Err(Error::Offline)
    }

    fn record(&self) -> Result<Vec<u8>> {
        let mut out = vec![];
        while out.len() < SIZE {
            let len = CHUNK.min(SIZE - out.len());
            out.extend(self.piece(READ, out.len(), &[0; CHUNK][..len])?);
        }
        // In the other modes it does not use these profiles.
        if out[MODE..MODE + 2] != [3, 0] || out[CURRENT] > 3 || out[CURRENT + 1] != 0 {
            return Err(Error::Rejected("the controller has to be in X-input mode".into()));
        }
        Ok(out)
    }

    fn slot(&self, record: &[u8]) -> u8 {
        self.slot.unwrap_or(if record[CURRENT] < 3 { record[CURRENT] } else { 0 })
    }

    /// Changes a part of the profile and saves what is different.
    fn change(&self, part: Part, edit: impl FnOnce(&mut [u8]) -> Result<()>) -> Result<()> {
        let old = self.record()?;
        // A late answer to a repeated request passes for the next one, and nothing in it tells.
        if self.record()? != old {
            return Err(Error::Rejected("unknown response".into()));
        }
        let slot = self.slot(&old);
        let mut new = old.clone();
        let mark = &old[range(FLAG, slot)];
        if !kept(&old, slot) {
            create(&mut new, slot);
        } else if mark == DISABLED {
            new[range(FLAG, slot)].copy_from_slice(&ON);
        } else if mark != ON {
            return Err(Error::Rejected("unknown response".into()));
        }
        // One that is not in use, but has something in it.
        let there = &old[range(part, slot)];
        let used = kept(&old, slot);
        if used && there[..4] != ON && there[..4] != DISABLED && there[..4] != [0; 4] && there[..4] != [0xff; 4] {
            return Err(Error::Rejected("unknown response".into()));
        }
        if used && there[..4] != ON && there[4..] != fresh(part)[4..] && there[4..].iter().any(|b| *b != 0 && *b != 0xff) {
            return invalid(OTHERS);
        }
        let mut p = part_of(&old, part, slot);
        edit(&mut p)?;
        new[range(part, slot)].copy_from_slice(&p);
        let different = |i: &usize| old[*i] != new[*i];
        let (Some(from), Some(last)) = ((0..SIZE).find(different), (0..SIZE).rfind(different)) else { return Ok(()) };
        let input = |on| self.ask(INPUT, on, 0, [0; 2], &[], 500).is_ok();
        input(0);
        // Without an answer it can have taken a piece or not, and a late one passes for that of another.
        let all = |r: &[u8]| self.save(r, 0, SIZE).and_then(|()| self.is(r));
        let saved = match self.save(&new, from, last + 1).and_then(|()| self.is(&new)) {
            Err(Error::Rejected(_)) => all(&new).inspect_err(|_| _ = all(&old)),
            r => r,
        };
        // Whatever happens, it has to work as a controller again.
        let _ = (0..3).any(|_| input(1));
        saved
    }

    fn save(&self, new: &[u8], mut from: usize, to: usize) -> Result<()> {
        while from < to {
            from += self.piece(WRITE, from, &new[from..to.min(from + CHUNK)])?.len();
        }
        self.io.pause(100);
        // It writes to its permanent memory. What it has is seen after.
        match self.ask(COMMIT, 0x123, 0, [0; 2], &[], 3000) {
            Err(Error::Offline) => Ok(()),
            r => r.map(drop),
        }
    }

    fn is(&self, record: &[u8]) -> Result<()> {
        if self.record()? == record { Ok(()) } else { Err(Error::Rejected("it did not save the change".into())) }
    }

    fn mapping(record: &[u8], slot: u8) -> Setting {
        let (codes, actions) = (part_of(record, MAPPING, slot), actions());
        let known: Vec<u32> = actions.iter().filter_map(|a| u32::from_str_radix(&a.value, 16).ok()).collect();
        assignments(&ROWS, actions, "none", |id| Some(u32::from_le_bytes(codes[4 * id as usize..][..4].try_into().ok()?)).filter(|c| known.contains(c)))
    }

    fn effect(&self, record: &[u8], slot: u8) -> Result<Value> {
        let rgb = |p: &[u8], at: usize| hex(&[p[at + 2], p[at + 1], p[at]]);
        Ok(match self.ask(GET_THEME, 0, crc(&[]), [0; 2], &[], 500)?.first() {
            Some(5) => json!({ "effect": "off" }),
            Some(4) => {
                let p = part_of(record, CUSTOM, slot);
                if plain(&p) { json!({ "effect": "static", "colors": [rgb(&p, 4)] }) } else { Value::Null }
            }
            Some(2) => {
                let p = part_of(record, DYNAMIC, slot);
                json!({ "effect": "dynamic", "colors": [rgb(&p, 4), rgb(&p, 8)] })
            }
            Some(3) => {
                let p = part_of(record, WHEEL, slot);
                json!({ "effect": "wheel", "colors": [rgb(&p, 4), rgb(&p, 8)], "speed": if p[12] < 4 { 1 } else if p[12] < 11 { 2 } else { 3 } })
            }
            _ => Value::Null,
        })
    }

    fn light(&self, v: &Value) -> Result<()> {
        let (id, colors) = look(&EFFECTS, v)?;
        let speed = pace(v, SPEEDS)?;
        let rgb: Vec<u8> = colors.iter().flat_map(|c| [c[2], c[1], c[0], 0]).collect();
        let theme = match id {
            "static" => {
                self.change(CUSTOM, |p| {
                    if !plain(p) {
                        return invalid("those lights come from another program and could not be restored");
                    }
                    p[4..].copy_from_slice(&rgb.repeat(24));
                    Ok(())
                })?;
                4
            }
            "dynamic" | "wheel" => {
                let wheel = id == "wheel";
                self.change(if wheel { WHEEL } else { DYNAMIC }, |p| {
                    p[4..12].copy_from_slice(&rgb);
                    if wheel {
                        p[12] = speed;
                    }
                    Ok(())
                })?;
                if wheel { 3 } else { 2 }
            }
            _ => 5,
        };
        self.ask(SET_THEME, theme, crc(&[]), [0; 2], &[], 500).map(drop)
    }

    /// Only the receiver answers.
    fn battery(&self) -> Result<Option<u8>> {
        let mut b = [0; REPORT];
        b[..7].copy_from_slice(&[0x81, 4, 0x21, 1, 0, 0, 6]);
        self.io.write(&b)?;
        for _ in 0..8 {
            let mut r = [0; REPORT + 1];
            match self.io.read(&mut r, 250)? {
                0 => break,
                19.. if r[..6] == [2, 4, 4, 0, 0x21, 1] => return Ok(Some(r[18]).filter(|b| *b <= 100)),
                _ => {}
            }
        }
        Ok(None)
    }
}

impl<P: Port> Driver for Pad<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.pid)
    }
    fn name(&self) -> String {
        NAME.into()
    }
    fn category(&self) -> &'static str {
        CATEGORY
    }
    fn stored(&self, _: &str) -> bool {
        true
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }
    fn per_profile(&self, id: &str) -> bool {
        id != "battery"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let r = self.record()?;
        let slot = self.slot(&r);
        let options = (1..=3).map(|n| opt(n, n.to_string())).collect();
        let help = "This only chooses which one is changed here. The button of the controller chooses the one in use. Changing something in an empty profile fills the rest with the usual values.";
        let mut out = vec![Setting { help, ..setting(PROFILE, crate::mice::PROFILE, "Profile to edit", Kind::Choice { options }, json!(slot + 1)) }];
        out.push(setting("in_use", "Information", "Active profile", Kind::Info, if r[CURRENT] < 3 { json!((r[CURRENT] + 1).to_string()) } else { json!("None") }));
        if self.pid == IDS[1].0 && let Some(b) = self.battery()? {
            out.push(setting("battery", "Information", "Battery", Kind::Info, json!(format!("{b} %"))));
        }
        out.push(Self::mapping(&r, slot));
        for (id, group, label, part, at, form) in FIELDS {
            let value = shown(&r, slot, part, at, form);
            out.push(match form {
                Bit(_) => setting(id, group, label, Kind::Toggle, value),
                Percent => setting(id, group, label, Kind::Range { min: 1.0, max: 100.0, step: 1.0, unit: "%" }, value),
                _ => percent(id, group, label, value),
            });
        }
        out.push(setting("effect", "Lighting", "Effect", Kind::Effect { options: EFFECTS.to_vec(), keys: vec![] }, self.effect(&r, slot)?));
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if let Some((.., part, at, form)) = FIELDS.iter().find(|f| f.0 == id) {
            return self.change(*part, |p| put(p, *at, *form, v));
        }
        match id {
            PROFILE => {
                let n = number(v, 1.0, 3.0)?;
                if n.fract() != 0.0 {
                    return invalid("must be a whole number");
                }
                self.slot = Some(n as u8 - 1);
                Ok(())
            }
            BUTTONS => {
                let r = self.record()?;
                let changes = crate::mice::changes(&Self::mapping(&r, self.slot(&r)), v)?;
                if changes.is_empty() {
                    return Ok(());
                }
                self.change(MAPPING, |p| {
                    for (_, n, code) in changes {
                        p[4 + 4 * n..][..4].copy_from_slice(&code.to_le_bytes());
                    }
                    Ok(())
                })
            }
            "effect" => self.light(v),
            _ => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::VecDeque};

    struct State {
        record: Vec<u8>,
        pending: Vec<u8>,
        theme: u16,
        replies: VecDeque<Vec<u8>>,
        /// Command, sub-command, length and offset.
        log: Vec<[u16; 4]>,
        drop: usize,
        /// How many readings are left until the one that gets the answer of the one before.
        late: Option<usize>,
        refuse_commit: bool,
    }
    struct Fake(RefCell<State>);

    impl Fake {
        /// An erased record, in X-input mode and without a profile in use, like the one of the source's tests.
        fn new() -> Self {
            let mut record = vec![0xff; SIZE];
            record[MODE..CURRENT + 2].copy_from_slice(&[3, 0, 3, 0]);
            Fake(RefCell::new(State { pending: record.clone(), record, theme: 2, replies: VecDeque::new(), log: vec![], drop: 0, late: None, refuse_commit: false }))
        }
        fn at(&self, part: Part, slot: u8) -> Vec<u8> {
            self.0.borrow().record[range(part, slot)].to_vec()
        }
    }

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            assert_eq!((d.len(), d[0]), (REPORT, 0x81));
            let s = &mut *self.0.borrow_mut();
            if d[..7] == [0x81, 4, 0x21, 1, 0, 0, 6] {
                let mut r = vec![0; REPORT];
                r[..6].copy_from_slice(&[2, 4, 4, 0, 0x21, 1]);
                r[18] = 74;
                s.replies.push_back(r);
                return Ok(());
            }
            let n = |at: usize| u16::from_le_bytes([d[at], d[at + 1]]);
            let (command, sub, len, sum, offset) = (n(2), n(4), n(6) as usize, n(8), n(14) as usize);
            let data = &d[18..18 + len];
            assert!(matches!(command, COMMIT | INPUT) && sum == 0 || sum == crc(data), "{command}");
            s.log.push([command, sub, len as u16, offset as u16]);
            if s.drop > 0 {
                s.drop -= 1;
                return Ok(());
            }
            let mut size = len;
            let body = match command {
                READ => {
                    let was = s.late.is_some_and(|n| n == 0);
                    s.late = s.late.and_then(|n| n.checked_sub(1));
                    let from = if was { offset - 45 } else { offset };
                    s.record[from..from + len].to_vec()
                }
                WRITE => {
                    s.pending[offset..offset + len].copy_from_slice(data);
                    vec![]
                }
                COMMIT if s.refuse_commit => return Ok(()),
                COMMIT => {
                    assert_eq!(sub, 0x123);
                    s.record = s.pending.clone();
                    vec![]
                }
                INPUT => vec![],
                SET_THEME => {
                    s.theme = sub;
                    vec![]
                }
                GET_THEME => {
                    size = 1;
                    vec![s.theme as u8]
                }
                _ => panic!("{d:02x?}"),
            };
            let [lo, hi] = command.to_le_bytes();
            let mut r = vec![2, 4, 4, 0, lo, hi, size as u8, 0];
            r.resize(18, 0);
            r.extend(body);
            r.resize(REPORT, 0);
            // One of something else before it.
            s.replies.extend([vec![2, 0x22, 0], r]);
            Ok(())
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            let Some(r) = self.0.borrow_mut().replies.pop_front() else { return Ok(0) };
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn value(d: &mut Pad<&Fake>, id: &str) -> Value {
        d.read().unwrap().into_iter().find(|s| s.id == id).unwrap_or_else(|| panic!("{id}")).value
    }

    #[test]
    fn frames() {
        // The check value of CRC-16/MODBUS.
        assert_eq!(crc(b"123456789"), 0x4b37);
        let f = Fake::new();
        let mut d = Pad::new(&f);
        d.write("stick_left_start", &json!(20)).unwrap();
        let log = std::mem::take(&mut f.0.borrow_mut().log);
        // 1592 bytes in pieces of 45, twice, reports off, the piece, saved with its key and reports on.
        assert_eq!((&log[0], &log[35]), (&[READ, 0, 45, 0], &[READ, 0, 17, 1575]));
        // And it is read again.
        assert_eq!((log[72], log[log.len() - 38], log[log.len() - 1]), ([INPUT, 0, 0, 0], [COMMIT, 0x123, 0, 0], [INPUT, 1, 0, 0]));
        // Once the profile exists, only what changes.
        d.write("stick_left_start", &json!(30)).unwrap();
        let log = std::mem::take(&mut f.0.borrow_mut().log);
        assert_eq!(log.iter().filter(|l| l[0] == WRITE).collect::<Vec<_>>(), [&[WRITE, 0, 1, 156]]);
        d.write("stick_left_start", &json!(30)).unwrap();
        assert!(f.0.borrow().log.iter().all(|l| l[0] == READ), "nothing changed");
        for late in [5, 40] {
            f.0.borrow_mut().late = Some(late);
            assert!(d.write("stick_left_start", &json!(40)).is_err());
            assert!(f.0.borrow().log.iter().all(|l| l[0] == READ), "one piece came in the place of another");
        }
    }

    #[test]
    fn an_empty_profile_is_filled() {
        let f = Fake::new();
        let mut d = Pad::new(&f);
        assert_eq!((value(&mut d, "in_use"), value(&mut d, PROFILE), value(&mut d, "battery")), (json!("None"), json!(1), json!("74 %")));
        assert_eq!((value(&mut d, "stick_left_start"), value(&mut d, "trigger_right_end"), value(&mut d, BUTTONS)["1"]["n"].clone()), (json!(13.0), json!(100.0), json!("00002000")));
        d.write(PROFILE, &json!(2)).unwrap();
        d.write("vibration_left", &json!(50)).unwrap();
        assert_eq!(f.at(FLAG, 1), [0x11, 9, 0x20, 0x20]);
        assert_eq!(f.at(RUMBLE, 1), [0x11, 9, 0x20, 0x20, 0, 0, 0, 0x3f, 0, 0, 0x80, 0x3f]);
        assert_eq!(f.at(TITLE, 1)[..18], [0, b'P', 0, b'r', 0, b'o', 0, b'f', 0, b'i', 0, b'l', 0, b'e', 0, b' ', 0, b'2']);
        assert_eq!(f.at(STICKS, 1), [0x11, 9, 0x20, 0x20, 17, 128, 17, 128]);
        assert_eq!((f.at(MOTION, 1)[..4].to_vec(), f.at(MACROS, 1)[4]), (vec![0, 0, 0x19, 0x20], 0));
        // The others stay as they were.
        assert!([0, 2].iter().all(|s| f.at(FLAG, *s) == [0xff; 4] && f.at(MAPPING, *s) == [0xff; 92]));
        assert_eq!(f.0.borrow().record[MODE..CURRENT + 2], [3, 0, 3, 0]);
    }

    #[test]
    fn everything_comes_back() {
        let f = Fake::new();
        let mut d = Pad::new(&f);
        for (id, .., form) in FIELDS {
            for v in match form {
                Bit(_) => vec![json!(true), json!(false), json!(true)],
                _ if id.ends_with("_start") => vec![json!(1.0), json!(37.0), json!(49.0)],
                _ => vec![json!(50.0), json!(99.0), json!(77.0)],
            } {
                d.write(id, &v).unwrap();
                assert_eq!(value(&mut d, id), v, "{id}");
            }
        }
        assert_eq!(f.at(SPECIAL, 0)[4..], [0x9f, 0x81, 0, 0]);
        // A right paddle that presses A and a left stick upwards on L4: PR is the 19th and L4 the 21st.
        d.write(BUTTONS, &json!({ "19": { "n": "00002000" }, "21": { "n": "08000010" } })).unwrap();
        assert_eq!((&f.at(MAPPING, 0)[76..80], &f.at(MAPPING, 0)[84..88]), (&[0, 0x20, 0, 0][..], &[0x10, 0, 0, 8][..]));
        for a in actions() {
            d.write(BUTTONS, &json!({ "13": { "n": a.value } })).unwrap();
            assert_eq!(value(&mut d, BUTTONS)["13"]["n"], a.value);
        }
        for (v, theme) in [
            (json!({"effect": "dynamic", "colors": ["#102030", "#405060"]}), 2), (json!({"effect": "wheel", "colors": ["#112233", "#445566"], "speed": 3}), 3), (json!({"effect": "static", "colors": ["#0a0b0c"]}), 4), (json!({"effect": "off"}), 5),
        ] {
            d.write("effect", &v).unwrap();
            assert_eq!((value(&mut d, "effect"), f.0.borrow().theme), (v, theme));
        }
        assert_eq!(f.at(WHEEL, 0)[4..13], [0x33, 0x22, 0x11, 0, 0x66, 0x55, 0x44, 0, 15]);
        assert!(f.at(CUSTOM, 0)[4..].chunks(4).all(|c| c == [0x0c, 0x0b, 0x0a, 0]));
    }

    /// With a profile of each kind: in use, empty and disabled, with its marks as the source gives them.
    fn full() -> Fake {
        let f = Fake::new();
        let mut d = Pad::new(&f);
        d.write("stick_left_start", &json!(20)).unwrap();
        {
            let s = &mut *f.0.borrow_mut();
            let two: Vec<_> = [TITLE, MOTION, MACROS].into_iter().chain(PARTS).map(|p| (range(p, 2), s.record[range(p, 0)].to_vec())).collect();
            two.into_iter().for_each(|(at, b)| s.record[at].copy_from_slice(&b));
            s.record[range(FLAG, 2)].copy_from_slice(&DISABLED);
            s.record[range(TITLE, 2)][1] = b'Q';
            s.record[range(MAPPING, 2)][4..8].copy_from_slice(&0x1000u32.to_le_bytes());
            s.pending = s.record.clone();
        }
        f
    }

    #[test]
    fn a_disabled_profile_is_not_lost() {
        let f = full();
        let (title, mapping) = (f.at(TITLE, 2), f.at(MAPPING, 2));
        let mut d = Pad::new(&f);
        d.write(PROFILE, &json!(3)).unwrap();
        assert_eq!(value(&mut d, BUTTONS)["1"]["n"], "00001000");
        d.write("stick_right_start", &json!(20)).unwrap();
        assert_eq!((f.at(FLAG, 2), f.at(TITLE, 2), f.at(MAPPING, 2)), (ON.to_vec(), title, mapping));
        // The same with a part of it, and with lights that are not of one color.
        let put = |at: usize, b: &[u8]| {
            let s = &mut *f.0.borrow_mut();
            s.record[at..at + b.len()].copy_from_slice(b);
            s.pending = s.record.clone();
        };
        put(range(MAPPING, 2).start, &DISABLED);
        put(range(CUSTOM, 2).start + 20, &[1, 2, 3, 0]);
        f.0.borrow_mut().theme = 4;
        assert_eq!(value(&mut d, "effect"), json!(null));
        assert!(matches!(d.write(BUTTONS, &json!({ "2": { "n": "00000001" } })), Err(Error::Invalid(_))));
        assert!(matches!(d.write("effect", &json!({ "effect": "static", "colors": ["#0a0b0c"] })), Err(Error::Invalid(_))));
        put(range(FLAG, 2).start, &[1, 2, 3, 4]);
        assert!(matches!(d.write("stick_right_start", &json!(21)), Err(Error::Rejected(_))));
    }

    #[test]
    fn on_a_bad_day() {
        fn memory(f: &Fake) -> Vec<u8> {
            f.0.borrow().record.clone()
        }
        for slot in 0..3 {
            fn on<'a, P: Port + 'a>(io: P, slot: u8) -> Box<dyn Driver + 'a> {
                Box::new(Pad { slot: Some(slot), ..Pad::new(io) })
            }
            let poke = |f: &Fake, at: usize, b: u8| {
                let s = &mut *f.0.borrow_mut();
                s.record[at] = b;
                s.pending[at] = b;
            };
            crate::fuzz::contract(&mut *on(&full(), slot), &[]);
            // The one that is filled is the one that changes the most.
            if slot == 1 {
                crate::fuzz::ordeal(full, |io| on(io, slot), memory, &[]);
            }
            // An empty one is filled, and a color or a strength takes its four bytes.
            crate::fuzz::strangers(full, |f| on(f, slot), memory, poke, |at| range(RUMBLE, slot).contains(&at) || [DYNAMIC, WHEEL].iter().any(|p| [7, 11].iter().any(|n| range(*p, slot).start + n == at)) || slot == 1 && [TITLE, MOTION, MACROS].into_iter().chain(PARTS).any(|p| range(p, 1).contains(&at)));
            crate::fuzz::erased(full, |f| on(f, slot), memory, |f, b| (0..SIZE).for_each(|at| poke(f, at, b)), &[]);
        }
    }

    #[test]
    fn what_it_refuses() {
        let f = Fake::new();
        let mut d = Pad::new(&f);
        for (id, v) in [
            ("stick_left_start", json!(101)), ("stick_left_start", json!(100)), ("stick_right_end", json!(5)), ("vibration_left", json!(null)), ("stick_swap", json!(1)), (PROFILE, json!(4)), (PROFILE, json!(1.5)),
            (BUTTONS, json!({ "1": { "n": "00000003" } })), (BUTTONS, json!({ "23": { "n": "00000001" } })), ("effect", json!({ "effect": "dynamic", "colors": ["#102030"] })), ("effect", json!({ "effect": "wave" })), ("other", json!(1)),
        ] {
            assert!(matches!(d.write(id, &v), Err(Error::Invalid(_))), "{id} {v}");
        }
        assert!(f.0.borrow().log.iter().all(|l| l[0] == READ));
        // A combination from another program is not replaced.
        f.0.borrow_mut().drop = 3;
        d.write("stick_swap", &json!(true)).unwrap();
        f.0.borrow_mut().record[228..232].copy_from_slice(&0x3000u32.to_le_bytes());
        assert_eq!(value(&mut d, BUTTONS)["1"], json!({}));
        assert!(d.write(BUTTONS, &json!({ "1": { "n": "00000001" } })).is_err());
        // The reports are back on even if it does not save.
        f.0.borrow_mut().refuse_commit = true;
        assert!(matches!(d.write("stick_swap", &json!(false)), Err(Error::Rejected(_))));
        assert_eq!(f.0.borrow().log.last(), Some(&[INPUT, 1, 0, 0]));
        f.0.borrow_mut().record[MODE] = 1;
        assert!(matches!(d.read(), Err(Error::Rejected(_))));
        f.0.borrow_mut().drop = 99;
        assert_eq!(d.read().unwrap_err(), Error::Offline);
    }
}
