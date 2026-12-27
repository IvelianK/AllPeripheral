// SPDX-FileCopyrightText: 2013-2024 Red Hat, Inc. and libratbag contributors
// SPDX-FileCopyrightText: 2012-2013 Daniel Pavel, 2014-2024 Solaar contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Onboard memory of Logitech mice (feature 0x8100). Commands based on libratbag (MIT) and Solaar (GPL-2.0-or-later).
//!
//! Each profile is a sector with its checksum. The requested field changes and the rest is written back as is.
//! Format 7, used by the PRO X SUPERLIGHT 2c, was read from a real device.

use crate::device::*;
use crate::{logitech::{Logitech, RATE}, logitech_macros::{Area, pointer}, macros, usages};
use serde_json::{Map, Value, json};
use std::sync::LazyLock;

pub const MEMORY: u16 = 0x8100;
const MACROS: &str = "memory_macros";
const SLOTS: usize = 5;
const LEVELS: usize = 5;
const LEFT: [u8; 4] = [0x80, 1, 0, 1];
const OFF: [u8; 4] = [0xff; 4];

struct Ids {
    group: &'static str,
    buttons: &'static str,
    rate: &'static str,
    level: &'static str,
    levels: [&'static str; LEVELS],
    /// Only where X, Y and lift-off distance are stored apart.
    vertical: [&'static str; LEVELS],
    lod: &'static str,
}

/// The ids live as long as the program: built once.
static IDS: LazyLock<Vec<Ids>> = LazyLock::new(|| {
    let s = |t: String| &*t.leak();
    (1..=SLOTS)
        .map(|n| Ids {
            group: s(format!("Onboard profile {n}")),
            buttons: s(format!("memory_{n}_buttons")),
            rate: s(format!("memory_{n}_rate")),
            level: s(format!("memory_{n}_level")),
            levels: std::array::from_fn(|i| s(format!("memory_{n}_dpi_{}", i + 1))),
            vertical: std::array::from_fn(|i| s(format!("memory_{n}_dpi_y_{}", i + 1))),
            lod: s(format!("memory_{n}_lod")),
        })
        .collect()
});

/// Where each field sits in a profile.
#[derive(Clone, Copy)]
struct Layout {
    level: usize,
    dpi: usize,
    /// Bytes per stage: 2 with a single value; 5 with X, Y and lift-off distance.
    step: usize,
    buttons: usize,
    shift: usize,
}

fn layout(format: u8) -> Option<Layout> {
    match format {
        1..=5 => Some(Layout { level: 1, dpi: 3, step: 2, buttons: 32, shift: 96 }),
        7 => Some(Layout { level: 2, dpi: 4, step: 5, buttons: 48, shift: 112 }),
        _ => None,
    }
}

pub struct Memory {
    layout: Layout,
    size: usize,
    buttons: usize,
    shift: bool,
    /// The polling feature goes by index, not by milliseconds.
    indexed: bool,
    /// Enabled profiles, from 1 up, with their contents.
    profiles: Vec<(u8, Vec<u8>)>,
    /// Sectors that belong to no profile.
    macros: Area,
}

/// CRC-CCITT.
pub fn crc(seed: u16, data: &[u8]) -> u16 {
    data.iter().fold(seed, |crc, b| (0..8).fold(crc ^ (*b as u16) << 8, |c, _| if c & 0x8000 != 0 { c << 1 ^ 0x1021 } else { c << 1 }))
}

pub fn sealed(sector: &[u8]) -> bool {
    sector.split_last_chunk::<2>().is_some_and(|(data, sum)| crc(0xffff, data).to_be_bytes() == *sum)
}

pub fn seal(sector: &mut [u8]) {
    if let Some((data, sum)) = sector.split_last_chunk_mut::<2>() {
        *sum = crc(0xffff, data).to_be_bytes();
    }
}

/// Enabled profiles per the directory: 4-byte entries up to 0xFFFF.
fn enabled(dir: &[u8]) -> Vec<u8> {
    dir.as_chunks::<4>().0.iter().take_while(|e| e[..2] != [0xff; 2]).filter(|e| e[0] == 0 && (1..=SLOTS as u8).contains(&e[1]) && e[2] == 1).map(|e| e[1]).collect()
}

fn valid(b: &[u8; 4]) -> bool {
    match b {
        [0x80, 1, hi, lo] => u16::from_be_bytes([*hi, *lo]).is_power_of_two(),
        [0x80, 0, 0, 0] | [0x80, 2, ..] => true,
        [0x80, 3, hi, lo] => [*hi, *lo] != [0; 2],
        [0x90, 1..=0x0c | 0x10 | 0x11, ..] => true,
        b => *b == OFF,
    }
}

fn text(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse(v: &Value) -> Option<[u8; 4]> {
    let s = v.as_str().filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    Some(u32::from_str_radix(s, 16).ok()?.to_be_bytes())
}

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: &str, value: String| out.push(Action { group, label: label.into(), value });
    add("Special", "Disabled", text(&OFF));
    for (i, l) in ["Left click", "Right click", "Middle click", "Back", "Forward"].iter().enumerate() {
        add("Mouse", l, format!("8001{:04x}", 1 << i));
    }
    for (code, l) in [(0x11, "Scroll up"), (0x10, "Scroll down"), (1, "Scroll left"), (2, "Scroll right")] {
        add("Mouse", l, format!("90{code:02x}0000"));
    }
    for (code, l) in [(3, "DPI up"), (4, "DPI down"), (5, "Cycle DPI"), (6, "Default DPI"), (7, "DPI shift"), (8, "Next profile"), (9, "Previous profile"), (0x0a, "Cycle profile"), (0x0b, "G-Shift"), (0x0c, "Show battery")] {
        add("Mouse functions", l, format!("90{code:02x}0000"));
    }
    for u in usages::all() {
        let value = if u.key >= usages::MODIFIERS { format!("8002{:02x}00", 1 << (u.key - usages::MODIFIERS)) } else { format!("800200{:02x}", u.key) };
        add(u.group, &u.label, value);
    }
    for (u, l) in [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop")] {
        add("Media", l, format!("8003{u:04x}"));
    }
    out
}

fn keys(n: usize) -> Vec<Key> {
    const FIVE: [&str; 5] = ["Left", "Right", "Middle", "Back", "Forward"];
    const MORE: [&str; 16] = [
        "Button 1", "Button 2", "Button 3", "Button 4", "Button 5", "Button 6", "Button 7", "Button 8", "Button 9", "Button 10", "Button 11", "Button 12", "Button 13", "Button 14", "Button 15", "Button 16",
    ];
    let names = if n == 5 { &FIVE[..] } else { &MORE[..] };
    names.iter().take(n).enumerate().map(|(i, label)| Key::new(i as u8 + 1, label, (i / 8) as u8, (i % 8) as f32 * 2.0, 2.0)).collect()
}

impl Memory {
    pub fn read(l: &Logitech) -> Result<Option<Self>> {
        let d = l.ask(MEMORY, 0, &[])?;
        let size = u16::from_be_bytes([d[7], d[8]]) as usize;
        let Some(layout) = layout(d[1]).filter(|_| d[0] == 1 && (255..=1024).contains(&size)) else { return Ok(None) };
        let mut m = Memory { layout, size, buttons: d[5].min(if layout.step == 5 { 12 } else { 16 }) as usize, shift: d[9] & 3 == 2, indexed: l.has(RATE), profiles: vec![], macros: Area { sectors: vec![] } };
        let dir = m.sector(l, 0)?;
        if sealed(&dir) {
            for n in enabled(&dir) {
                let p = m.sector(l, n)?;
                if sealed(&p) {
                    m.profiles.push((n, p));
                }
            }
        }
        // Only one macro format is known.
        if d[2] == 1 && !m.profiles.is_empty() {
            let sectors = (d[3] + 1..d[6]).map(|n| Ok((n, m.glance(l, n)?))).collect::<Result<_>>()?;
            m.macros = Area { sectors };
        }
        Ok(Some(m).filter(|m| !m.profiles.is_empty()))
    }

    /// A sector that starts blank is assumed fully blank, to avoid reading all memory. Checked before writing.
    fn glance(&self, l: &Logitech, n: u8) -> Result<Vec<u8>> {
        let start = &l.ask(MEMORY, 5, &[0, n, 0, 0])?[..16];
        if start.iter().all(|b| *b == start[0]) && [0, 0xff].contains(&start[0]) { Ok(vec![start[0]; self.size]) } else { self.sector(l, n) }
    }

    fn sector(&self, l: &Logitech, n: u8) -> Result<Vec<u8>> {
        let mut out = vec![0; self.size];
        for off in (0..self.size).step_by(16) {
            // Reading past the end is not allowed.
            let off = off.min(self.size - 16);
            let [hi, lo] = (off as u16).to_be_bytes();
            out[off..off + 16].copy_from_slice(&l.ask(MEMORY, 5, &[0, n, hi, lo])?[..16]);
        }
        Ok(out)
    }

    /// Writes a sector and checks it reads back the same.
    fn store(&self, l: &Logitech, n: u8, mut data: Vec<u8>) -> Result<Vec<u8>> {
        seal(&mut data);
        let send = || -> Result<()> {
            let [hi, lo] = (self.size as u16).to_be_bytes();
            l.once(MEMORY, 6, &[0, n, 0, 0, hi, lo])?;
            for part in data.chunks(16) {
                let mut b = [0xff; 16];
                b[..part.len()].copy_from_slice(part);
                l.once(MEMORY, 7, &b)?;
            }
            l.once(MEMORY, 8, &[]).map(drop)
        };
        // Commands are sequential: if one is lost, the whole sector is rewritten.
        let mut last = Error::Offline;
        for _ in 0..3 {
            match send().and_then(|()| self.sector(l, n)) {
                Ok(now) if now == data => return Ok(data),
                Ok(_) => last = Error::Rejected("the mouse did not store the change".into()),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn dpi(&self, p: &[u8], level: usize) -> u16 {
        self.word(p, self.layout.dpi + level * self.layout.step)
    }

    fn vertical(&self, p: &[u8], level: usize) -> u16 {
        self.word(p, self.layout.dpi + level * self.layout.step + 2)
    }

    fn word(&self, p: &[u8], i: usize) -> u16 {
        match u16::from_le_bytes([p[i], p[i + 1]]) {
            0xffff => 0,
            n => n,
        }
    }

    fn button(&self, p: &[u8], i: usize, shift: bool) -> [u8; 4] {
        let at = if shift { self.layout.shift } else { self.layout.buttons } + i * 4;
        [p[at], p[at + 1], p[at + 2], p[at + 3]]
    }

    /// Is it a function that can be set and unset again?
    fn known(&self, b: &[u8; 4]) -> bool {
        valid(b) || (b[0] == 0 && (self.macros.foreign(b[1]) || self.macros.list().iter().any(|(_, used)| pointer(used[0]) == *b)))
    }

    /// Existing macros, plus other programs' macros already bound to a button.
    fn macro_actions(&self) -> Vec<Action> {
        let mut out: Vec<Action> = self.macros.list().into_iter().map(|(m, used)| Action { group: "Macros", label: m.name, value: text(&pointer(used[0])) }).collect();
        for b in self.pressed().filter(|b| b[0] == 0 && self.macros.foreign(b[1])) {
            if out.iter().all(|a| a.value != text(&b)) {
                out.push(Action { group: "Macros", label: "Macro from another program".into(), value: text(&b) });
            }
        }
        out
    }

    /// What each button does, across all profiles and layers.
    fn pressed(&self) -> impl Iterator<Item = [u8; 4]> {
        let layers = if self.shift { &[false, true][..] } else { &[false] };
        self.profiles.iter().flat_map(move |(_, p)| layers.iter().flat_map(move |s| (0..self.buttons).map(move |i| self.button(p, i, *s))))
    }

    /// `link`: 0 wired, 1 receiver. `rates` are the mouse's supported rates and `max` its highest DPI.
    pub fn settings(&self, active: u8, link: u8, rates: &[Opt], max: f64) -> Vec<Setting> {
        let s = |id, group, label: String, kind, value, help| Setting { id, group, label, kind, value, help };
        let options = self.profiles.iter().map(|(n, _)| opt(*n, format!("Profile {n}"))).collect();
        let mut out = vec![s("profile", "Mouse memory", "Active onboard profile".into(), Kind::Choice { options }, json!(active), "Onboard profiles work without any software, on other computers too.")];
        let mut actions = actions();
        if self.macros.max() > 0 {
            let list: Vec<_> = self.macros.list().into_iter().map(|m| m.0).collect();
            out.push(s(MACROS, "Macros", "Mouse macros".into(), Kind::Macros { keys: usages::all(), max: self.macros.max(), repeat: true, taken: vec![] }, json!(list), "Assign them to a button in an onboard profile. Saved in the mouse, unencrypted: do not record passwords. Many online games ban macros."));
        }
        actions.extend(self.macro_actions());
        for (n, p) in &self.profiles {
            let ids = &IDS[*n as usize - 1];
            let map: Map<String, Value> = (0..self.buttons)
                .map(|i| {
                    let mut v = json!({ "n": text(&self.button(p, i, false)) });
                    if self.shift {
                        v["f"] = text(&self.button(p, i, true)).into();
                    }
                    ((i + 1).to_string(), v)
                })
                .collect();
            let layers = if self.shift { vec!["Normal", "With G-Shift"] } else { vec!["Normal"] };
            out.push(s(ids.buttons, ids.group, "Button assignments".into(), Kind::KeyMap { keys: keys(self.buttons), actions: actions.clone(), layers, combo: "8002" }, map.into(), "At least one button must remain left click."));
            for i in 0..LEVELS {
                out.push(s(ids.levels[i], ids.group, format!("DPI, stage {}", i + 1), Kind::Range { min: 0.0, max, step: 50.0, unit: "" }, json!(self.dpi(p, i)), if i == 0 { "0 means the stage is not used." } else { "" }));
            }
            if self.layout.step == 5 {
                for i in (0..LEVELS).filter(|i| self.dpi(p, *i) > 0) {
                    out.push(s(ids.vertical[i], ids.group, format!("Vertical DPI, stage {}", i + 1), Kind::Range { min: 50.0, max, step: 50.0, unit: "" }, json!(self.vertical(p, i)), "While it matches the DPI, it changes with it."));
                }
                let lod = p[self.layout.dpi + (p[self.layout.level] as usize).min(LEVELS - 1) * 5 + 4];
                out.push(s(ids.lod, ids.group, "Lift-off distance".into(), Kind::Choice { options: vec![opt(0, "Low"), opt(1, "Medium"), opt(2, "High")] }, json!(lod), ""));
            }
            let used = (0..LEVELS).filter(|i| self.dpi(p, *i) > 0).map(|i| opt(i, format!("Stage {}", i + 1))).collect();
            out.push(s(ids.level, ids.group, "DPI stage at power-on".into(), Kind::Choice { options: used }, json!(p[self.layout.level]), ""));
            if !rates.is_empty() {
                let options = rates.iter().filter(|r| r.value.as_u64().is_some_and(|r| self.stored(r as u8).is_some())).cloned().collect();
                let now = (0..=255).find(|r| self.stored(*r) == Some(p[self.rate(link)]));
                out.push(s(ids.rate, ids.group, "Polling rate".into(), Kind::Choice { options }, json!(now), ""));
            }
        }
        out
    }

    fn rate(&self, link: u8) -> usize {
        // Verified on a PRO X SUPERLIGHT 2c: the first byte is the receiver's.
        if self.layout.step == 5 { 1 - link.min(1) as usize } else { 0 }
    }

    /// A rate as the profile keeps it: an index in format 7, milliseconds before. `None` if it does not fit there.
    fn stored(&self, r: u8) -> Option<u8> {
        match (self.indexed, self.layout.step == 5) {
            (true, false) => (r <= 3).then(|| 8 >> r),
            (false, true) => (0..=3).find(|i| 8 >> i == r),
            _ => Some(r),
        }
    }

    /// `false` if the setting does not belong to memory.
    pub fn write(&mut self, l: &Logitech, link: u8, rates: &[Opt], id: &str, v: &Value, dpi_ok: impl Fn(u16) -> bool) -> Result<bool> {
        if id == MACROS && self.macros.max() > 0 {
            return self.write_macros(l, &macros::parse(v, self.macros.max(), true)?).map(|()| true);
        }
        let Some((n, p, new)) = self.changed(l, link, rates, id, v, dpi_ok)? else { return Ok(false) };
        self.replace(l, n, &p, new)?;
        Ok(true)
    }

    /// Refuses what `write` would refuse, without sending anything.
    pub fn check(&mut self, l: &Logitech, link: u8, rates: &[Opt], id: &str, v: &Value, dpi_ok: impl Fn(u16) -> bool) -> Result<()> {
        if id == MACROS && self.macros.max() > 0 {
            let want = macros::parse(v, self.macros.max(), true)?;
            self.unused(l, &want)?;
            return self.checked_plan(l, &want).map(drop);
        }
        self.changed(l, link, rates, id, v, dpi_ok).map(drop)
    }

    /// The profile a setting belongs to, as it is and as it would be.
    #[allow(clippy::type_complexity)]
    fn changed(&self, l: &Logitech, link: u8, rates: &[Opt], id: &str, v: &Value, dpi_ok: impl Fn(u16) -> bool) -> Result<Option<(u8, Vec<u8>, Vec<u8>)>> {
        let Some((n, ids)) = (1..).zip(IDS.iter()).find(|(_, i)| i.buttons == id || i.rate == id || i.level == id || i.lod == id || i.levels.contains(&id) || i.vertical.contains(&id)) else { return Ok(None) };
        if !self.has(n) {
            return invalid("that onboard profile is not enabled");
        }
        // Reread in case another program changed it.
        let p = self.sector(l, n)?;
        if !sealed(&p) {
            return Err(Error::Rejected("the onboard profile does not read correctly".into()));
        }
        let new = self.edit(p.clone(), ids, link, rates, id, v, dpi_ok)?;
        Ok(Some((n, p, new)))
    }

    /// What the mouse was using while a program managed it goes to the stage it starts with.
    pub fn adopt(&mut self, l: &Logitech, n: u8, link: u8, [x, y]: [u16; 2], lod: u8, rate: Option<u8>) -> Result<()> {
        let p = self.sector(l, n)?;
        if !sealed(&p) || p[self.layout.level] as usize >= LEVELS {
            return Err(Error::Rejected("the onboard profile does not read correctly".into()));
        }
        let mut new = p.clone();
        let at = self.layout.dpi + p[self.layout.level] as usize * self.layout.step;
        // Zero is not a DPI: it would leave the stage unused.
        if x > 0 {
            new[at..at + 2].copy_from_slice(&x.to_le_bytes());
        }
        if x > 0 && self.layout.step == 5 {
            new[at + 2..at + 4].copy_from_slice(&y.to_le_bytes());
            new[at + 4] = lod;
        }
        if let Some(r) = rate.and_then(|r| self.stored(r)) {
            new[self.rate(link)] = r;
        }
        self.replace(l, n, &p, new)
    }

    fn replace(&mut self, l: &Logitech, n: u8, p: &[u8], new: Vec<u8>) -> Result<()> {
        if new != p {
            let new = self.store(l, n, new)?;
            if let Some(p) = self.profiles.iter_mut().find(|p| p.0 == n) {
                p.1 = new;
            }
            // So it uses the new data right away.
            if l.ask(MEMORY, 4, &[])?[..2] == [0, n] {
                l.ask(MEMORY, 3, &[0, n])?;
            }
        }
        Ok(())
    }

    /// Refuses to delete a macro that a button uses.
    fn unused(&mut self, l: &Logitech, want: &[macros::Macro]) -> Result<()> {
        let gone: Vec<_> = self.macros.list().into_iter().filter(|(m, _)| want.iter().all(|w| w.id != m.id)).collect();
        if !gone.is_empty() {
            // Reread in case another program changed the buttons.
            self.profiles = self.profiles.iter().map(|(n, _)| Ok((*n, self.sector(l, *n)?))).collect::<Result<_>>()?;
        }
        if let Some((m, _)) = gone.iter().find(|(_, used)| self.pressed().any(|b| b == pointer(used[0]))) {
            return invalid(&format!("\"{}\" is assigned to a button; change it before deleting the macro", m.name));
        }
        Ok(())
    }

    fn write_macros(&mut self, l: &Logitech, want: &[macros::Macro]) -> Result<()> {
        self.unused(l, want)?;
        for (n, data) in self.checked_plan(l, want)? {
            let data = self.store(l, n, data)?;
            if let Some(s) = self.macros.sectors.iter_mut().find(|s| s.0 == n) {
                s.1 = data;
            }
        }
        Ok(())
    }

    /// What will be overwritten is reread first. If it differs from what was expected, the plan is recomputed.
    fn checked_plan(&mut self, l: &Logitech, want: &[macros::Macro]) -> Result<Vec<(u8, Vec<u8>)>> {
        for _ in 0..4 {
            let plan = self.macros.plan(want)?;
            let mut same = true;
            for (n, _) in &plan {
                let now = self.sector(l, *n)?;
                if let Some(s) = self.macros.sectors.iter_mut().find(|s| s.0 == *n && s.1 != now) {
                    s.1 = now;
                    same = false;
                }
            }
            if same {
                return Ok(plan);
            }
        }
        Err(Error::Rejected("another program is changing the mouse memory".into()))
    }

    #[allow(clippy::too_many_arguments)]
    fn edit(&self, mut p: Vec<u8>, ids: &Ids, link: u8, rates: &[Opt], id: &str, v: &Value, dpi_ok: impl Fn(u16) -> bool) -> Result<Vec<u8>> {
        if id == ids.buttons {
            let Some(changes) = v.as_object() else { return invalid("expected an object") };
            for (key, layers) in changes {
                let Some(i) = key.parse::<usize>().ok().filter(|i| (1..=self.buttons).contains(i)) else { return invalid("unknown button") };
                let Some(layers) = layers.as_object() else { return invalid("expected one object per button") };
                for (layer, v) in layers {
                    let shift = match layer.as_str() {
                        "n" => false,
                        "f" if self.shift => true,
                        _ => return invalid("unknown layer"),
                    };
                    let old = self.button(&p, i - 1, shift);
                    if *v == text(&old) {
                        continue;
                    }
                    let Some(new) = parse(v).filter(|b| self.known(b)) else { return invalid("unknown function") };
                    if !self.known(&old) {
                        return invalid("that button does something this app could not restore");
                    }
                    let at = if shift { self.layout.shift } else { self.layout.buttons } + (i - 1) * 4;
                    p[at..at + 4].copy_from_slice(&new);
                }
            }
            if !(0..self.buttons).any(|i| self.button(&p, i, false) == LEFT) {
                return invalid("no button would be left click");
            }
        } else if let Some(i) = ids.levels.iter().position(|l| *l == id) {
            let n = number(v, 0.0, 65534.0)?;
            if n.fract() != 0.0 || (n > 0.0 && !dpi_ok(n as u16)) {
                return invalid("the sensor does not support that DPI");
            }
            if n == 0.0 && p[self.layout.level] as usize == i {
                return invalid("this stage is used at power-on; pick another before removing it");
            }
            let at = self.layout.dpi + i * self.layout.step;
            if self.layout.step == 5 {
                let y = if n == 0.0 { 0 } else { crate::mice::vertical(self.dpi(&p, i), self.vertical(&p, i), n as u16) };
                p[at + 2..at + 4].copy_from_slice(&y.to_le_bytes());
            }
            p[at..at + 2].copy_from_slice(&(n as u16).to_le_bytes());
        } else if let Some(i) = ids.vertical.iter().position(|l| *l == id).filter(|_| self.layout.step == 5) {
            let n = number(v, 1.0, 65534.0)?;
            if self.dpi(&p, i) == 0 {
                return invalid("that stage is not used");
            }
            if n.fract() != 0.0 || !dpi_ok(n as u16) {
                return invalid("the sensor does not support that DPI");
            }
            let at = self.layout.dpi + i * 5 + 2;
            p[at..at + 2].copy_from_slice(&(n as u16).to_le_bytes());
        } else if id == ids.lod && self.layout.step == 5 {
            let Some(n @ 0..=2) = v.as_u64() else { return invalid("unknown lift-off distance") };
            (0..LEVELS).for_each(|i| p[self.layout.dpi + i * 5 + 4] = n as u8);
        } else if id == ids.level {
            match v.as_u64() {
                Some(i) if i < LEVELS as u64 && self.dpi(&p, i as usize) > 0 => p[self.layout.level] = i as u8,
                _ => return invalid("that stage is not used"),
            }
        } else if id != ids.rate {
            return invalid("unknown setting");
        } else {
            match rates.iter().find(|r| r.value == *v).and_then(|r| self.stored(r.value.as_u64()? as u8)) {
                Some(r) => p[self.rate(link)] = r,
                None => return invalid("unsupported rate"),
            }
        }
        Ok(p)
    }

    /// There is always one: without enabled profiles there is no `Memory`.
    pub fn first(&self) -> u8 {
        self.profiles[0].0
    }

    pub fn has(&self, n: u8) -> bool {
        self.profiles.iter().any(|p| p.0 == n)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Profile 1 of a real PRO X SUPERLIGHT 2c.
    pub fn real() -> Vec<u8> {
        let hex = |s: &str| -> Vec<u8> { (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect() };
        let mut p = hex("0303000040064006020000000002000000000200000000020000000002000000");
        p.extend(hex("00ff00ffff00ffffffffffff3c002c0180010001800100028001000480010008"));
        p.extend(hex("80010010ffffffffffffffffffffffffffffffffffffffffffffffffffffffff"));
        p.extend(hex("ffffffffffffffffffffffffffffffff80010001800100028001000480010008"));
        p.extend(hex("80010010ffffffffffffffffffffffffffffffffffffffffffffffffffffffff"));
        p.extend(hex("500052004f00460049004c0045005f004e0041004d0045005f00440045004600"));
        p.extend(hex("410055004c00540000000000000000000300000000001f400000000300000000"));
        p.extend(hex("001f400000000300000000001f403200000300000000001f4032000003cb46"));
        p
    }

    fn memory() -> Memory {
        Memory { layout: layout(7).unwrap(), size: 255, buttons: 5, shift: true, indexed: true, profiles: vec![(1, real())], macros: Area { sectors: vec![(6, vec![0xff; 255])] } }
    }

    #[test]
    fn real_profile() {
        let p = real();
        assert!(p.len() == 255 && sealed(&p));
        let mut q = p.clone();
        q[4] ^= 1;
        assert!(!sealed(&q) && !sealed(&[]));
        q[4] ^= 1;
        seal(&mut q);
        assert_eq!(p, q);
        assert_eq!(enabled(&[0, 1, 1, 0xff, 0, 2, 1, 0xff, 0, 5, 0, 0xff, 0xff, 0xff, 0xff, 0xff]), [1, 2]);
        let m = memory();
        assert_eq!(((0..5).map(|i| m.dpi(&p, i)).collect::<Vec<_>>(), m.button(&p, 4, false), m.button(&p, 0, true)), (vec![1600, 0, 0, 0, 0], [0x80, 1, 0, 0x10], LEFT));
    }

    #[test]
    fn edits() {
        let m = memory();
        let ids = &IDS[0];
        let rates = [opt(3, "1000 Hz"), opt(5, "4000 Hz")];
        let edit = |id: &str, v: Value| m.edit(real(), ids, 1, &rates, id, &v, |n| n % 50 == 0 && n <= 32000);
        let diff = |p: Vec<u8>| real().iter().zip(&p).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (_, b))| (i, *b)).collect::<Vec<_>>();
        assert_eq!(diff(edit(ids.buttons, json!({"5": {"n": "80020068"}})).unwrap()), [(65, 2), (67, 0x68)]);
        assert_eq!(diff(edit(ids.buttons, json!({"1": {"f": "900b0000"}})).unwrap()), [(112, 0x90), (113, 0x0b), (115, 0)]);
        assert_eq!(diff(edit(ids.levels[1], json!(800)).unwrap()), [(9, 0x20), (10, 3), (11, 0x20), (12, 3)]);
        assert_eq!(diff(edit(ids.levels[0], json!(3200)).unwrap()), [(4, 0x80), (5, 0x0c), (6, 0x80), (7, 0x0c)]);
        assert_eq!(diff(edit(ids.vertical[0], json!(800)).unwrap()), [(6, 0x20), (7, 3)]);
        assert_eq!(diff(edit(ids.lod, json!(0)).unwrap()), [8, 13, 18, 23, 28].map(|i| (i, 0)));
        assert!(edit(ids.vertical[1], json!(800)).is_err() && edit(ids.lod, json!(3)).is_err());
        assert_eq!(diff(edit(ids.rate, json!(5)).unwrap()), [(0, 5)]);
        assert_eq!(diff(edit(ids.level, json!(0)).unwrap()), []);
        for (id, v) in [
            (ids.buttons, json!({"1": {"n": "80010002"}})), (ids.buttons, json!({"6": {"n": "80010001"}})), (ids.buttons, json!({"0": {}})), (ids.buttons, json!({"5": {"n": "00060000"}})), (ids.buttons, json!({"5": {"x": "80010001"}})),
            (ids.buttons, json!({"5": {"n": null}})), (ids.buttons, json!(null)), (ids.levels[0], json!(0)), (ids.levels[1], json!(801)), (ids.levels[1], json!(70000)), (ids.level, json!(1)), (ids.level, json!(9)), (ids.rate, json!(4)), (ids.rate, json!(null)),
        ] {
            assert!(edit(id, v.clone()).is_err(), "{id} {v}");
        }
    }

    #[test]
    fn rates_in_the_unit_of_the_profile() {
        let ids = &IDS[0];
        // libratbag and Solaar: milliseconds up to format 5.
        for (format, indexed, rates, want) in [(5, true, [opt(0, ""), opt(3, ""), opt(5, "")], [Some(8), Some(1), None]), (5, false, [opt(1, ""), opt(2, ""), opt(8, "")], [Some(1), Some(2), Some(8)]), (7, false, [opt(1, ""), opt(8, ""), opt(3, "")], [Some(3), Some(0), None])] {
            let mut m = Memory { layout: layout(format).unwrap(), indexed, ..memory() };
            for (r, byte) in rates.iter().zip(want) {
                let p = m.edit(real(), ids, 1, &rates, ids.rate, &r.value, |_| true);
                assert_eq!(p.as_ref().ok().map(|p| p[0]), byte, "{format} {indexed} {}", r.value);
                let Ok(p) = p else { continue };
                m.profiles[0].1 = p;
                let s = m.settings(1, 1, &rates, 32000.0).into_iter().find(|s| s.id == ids.rate).unwrap();
                assert!(s.value == r.value && matches!(s.kind, Kind::Choice { options } if options.len() == want.iter().flatten().count()));
            }
        }
    }

    #[test]
    fn buttons_with_macro() {
        let mut m = memory();
        let ids = &IDS[0];
        let to = |m: &Memory, v: &str| m.edit(real(), ids, 1, &[], ids.buttons, &json!({"5": {"n": v}}), |_| true);
        assert!(to(&m, "00060000").is_err());
        let mine = macros::parse(&json!([{"id": 1, "name": "One", "events": [{"t": "wheel", "up": true}]}]), 1, true).unwrap();
        let mut data = m.macros.plan(&mine).unwrap().remove(0).1;
        seal(&mut data);
        m.macros.sectors[0].1 = data;
        let p = to(&m, "00060000").unwrap();
        assert!(to(&m, "00060001").is_err() && to(&m, "00070000").is_err());
        m.profiles[0].1 = p;
        assert_eq!(m.macro_actions().iter().map(|a| (a.label.as_str(), a.value.as_str())).collect::<Vec<_>>(), [("One", "00060000")]);
        // Another program's macro can be removed from a button and put back.
        m.macros.sectors[0].1[0] = 0x45;
        assert_eq!(m.macro_actions()[0].label, "Macro from another program");
        assert!(to(&m, "00060003").is_ok() && m.macros.max() == 0);
    }

    #[test]
    fn functions() {
        let all = actions();
        for (i, a) in all.iter().enumerate() {
            assert!(parse(&json!(a.value)).is_some_and(|b| valid(&b)), "{a:?}");
            assert!(all[..i].iter().all(|b| b.value != a.value), "{a:?}");
        }
        assert_eq!(IDS[1].levels[4], "memory_2_dpi_5");
    }
}
