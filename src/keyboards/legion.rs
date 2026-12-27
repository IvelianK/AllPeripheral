// SPDX-FileCopyrightText: 2022 Bartosz Cichecki and Lenovo Legion Toolkit contributors
// SPDX-FileCopyrightText: 2022 Adam Honse and OpenRGB contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Lenovo Legion 7 laptops with a light per key: six onboard profiles, effects and colors. Protocol per Lenovo Legion
//! Toolkit (GPL-3.0); models per OpenRGB (GPL-2.0-or-later).
//!
//! A profile is a list of groups: an effect, its colors and the lights it runs on.

use super::*;
use std::collections::BTreeMap;

const MODELS: [(u16, &str); 6] = [
    (0xc977, "Lenovo Legion 7 Slim Gen 7"),
    (0xc978, "Lenovo Legion 7 Gen 7"),
    (0xc987, "Lenovo Legion 7 Slim Gen 8"),
    (0xc988, "Lenovo Legion 7 Gen 8"),
    (0xc997, "Lenovo Legion 7 Gen 9"),
    (0xc998, "Lenovo Legion 7 Gen 9"),
];
const LEN: usize = 960;
/// Where the groups start in a profile.
const GROUPS: usize = 7;
const PROFILES: u8 = 6;

mod op {
    pub const GET_LOGO: u8 = 0xa5;
    pub const LOGO: u8 = 0xa6;
    pub const SIZE: u8 = 0xc4;
    pub const ROW: u8 = 0xc5;
    pub const PROFILE: u8 = 0xc8;
    pub const GET_PROFILE: u8 = 0xca;
    pub const GROUPS: u8 = 0xcb;
    pub const GET_GROUPS: u8 = 0xcc;
    pub const GET_BRIGHTNESS: u8 = 0xcd;
    pub const BRIGHTNESS: u8 = 0xce;
    pub const COMPATIBLE: u8 = 0xd1;
}

const STATIC: u8 = 11;
const SPIRAL: u8 = 1;
/// They do not run on lights that are not keys.
const ONLY_KEYS: [u8; 2] = [8, 12];
/// They take all the lights over: the two that follow the sound and the one that follows the screen.
const EVERYTHING: [u8; 3] = [9, 10, 13];

const EFFECTS: [Fx; 13] = [
    fx("static", "Static", STATIC, 1, 0),
    fx("custom", "Per key", STATIC, 0, KEYS),
    fx("spiral", "Spiral", SPIRAL, 0, SPEED | DIR),
    fx("rainbow", "Rainbow wave", 2, 0, SPEED | DIR),
    fx("rainbow-vertical", "Vertical rainbow wave", 2 | VERTICAL, 0, SPEED | DIR),
    fx("shift", "Color shift", 3, 2, SPEED),
    fx("pulse", "Pulse", 4, 2, SPEED),
    fx("wave", "Color wave", 5, 2, SPEED | DIR),
    fx("wave-vertical", "Vertical color wave", 5 | VERTICAL, 2, SPEED | DIR),
    fx("morph", "Morph", 6, 2, SPEED),
    fx("rain", "Rain", 7, 2, SPEED),
    fx("ripple", "Reactive ripple", 8, 2, SPEED),
    fx("reactive", "Reactive", 12, 2, SPEED),
];

/// Key of `keys` and light. The laptop says which ones it has.
#[rustfmt::skip]
const LIGHTS: [(u8, u16); 102] = [
    (110, 0x01), (112, 0x02), (113, 0x03), (114, 0x04), (115, 0x05), (116, 0x06), (117, 0x07), (118, 0x08), (119, 0x09), (120, 0x0a), (121, 0x0b), (122, 0x0c), (123, 0x0d),
    (75, 0x0e), (124, 0x0f), (76, 0x10), (80, 0x11), (81, 0x12), (85, 0x13), (86, 0x14),
    (1, 0x16), (2, 0x17), (3, 0x18), (4, 0x19), (5, 0x1a), (6, 0x1b), (7, 0x1c), (8, 0x1d), (9, 0x1e), (10, 0x1f), (11, 0x20), (12, 0x21), (13, 0x22), (15, 0x38),
    (90, 0x26), (95, 0x27), (100, 0x28), (105, 0x29),
    (16, 0x40), (17, 0x42), (18, 0x43), (19, 0x44), (20, 0x45), (21, 0x46), (22, 0x47), (23, 0x48), (24, 0x49), (25, 0x4a), (26, 0x4b), (27, 0x4c), (28, 0x4d),
    (91, 0x4f), (96, 0x50), (101, 0x51), (106, 0x68),
    (30, 0x55), (31, 0x6d), (32, 0x6e), (33, 0x58), (34, 0x59), (35, 0x5a), (36, 0x71), (37, 0x72), (38, 0x5b), (39, 0x5c), (40, 0x5d), (41, 0x5f), (42, ISO), (43, 0x77),
    (92, 0x79), (97, 0x7b), (102, 0x7c),
    (44, 0x6a), (45, 0x4e), (46, 0x82), (47, 0x83), (48, 0x6f), (49, 0x70), (50, 0x87), (51, 0x88), (52, 0x73), (53, 0x74), (54, 0x75), (55, 0x76), (57, 0x8d),
    (93, 0x8e), (98, 0x90), (103, 0x92), (108, 0xa7),
    (58, 0x7f), (59, 0x80), (127, 0x96), (60, 0x97), (61, 0x98), (62, 0x9a), (64, 0x9b), (83, 0x9d), (79, 0x9c), (84, 0x9f), (89, 0xa1),
    (99, 0xa3), (104, 0xa5),
];
/// Only ISO keyboards have it. On the others, the key next to the left Shift is the backslash.
const ISO: u16 = 0xa8;
const LOGO: u16 = 0x05dd;

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let ours = d.vendor_id() == 0x048d && MODELS.iter().any(|m| m.0 == d.product_id()) && (d.usage_page(), d.usage()) == (0xff89, 7);
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = MODELS.iter().position(|m| m.0 == d.product_id()).ok_or(Error::Offline)?;
    Ok(vec![Box::new(Legion::new(crate::device::open(api, d).map_err(io)?, model))])
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    [true, false].map(|iso| (format!("Legion, ISO {iso}"), drawing(&LIGHTS.iter().map(|l| l.1).filter(|l| iso || *l != ISO).collect::<Vec<_>>()).0)).into()
}

#[cfg(test)]
pub fn ids() -> impl Iterator<Item = (u16, u16)> {
    MODELS.into_iter().map(|m| (0x048d, m.0))
}

#[cfg(test)]
pub fn count() -> usize {
    MODELS.len()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    MODELS.into_iter().map(|(pid, name)| (0x048d, pid, name.into(), vec!["profile", "light", "keys"]))
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Legion::new(port, i))
}

#[derive(Clone, PartialEq, Debug)]
struct Group {
    code: u8,
    speed: u8,
    spin: u8,
    direction: u8,
    /// 0 none, 1 random, 2 those of the list.
    palette: u8,
    colors: Vec<Rgb>,
    lights: Vec<u16>,
}

fn decode(r: &[u8]) -> Option<Vec<Group>> {
    let mut out: Vec<Group> = vec![];
    let mut r = r.get(GROUPS..)?.iter().copied();
    while let Some(n) = r.next().filter(|n| *n != 0) {
        let head: Vec<u8> = r.by_ref().take(13).collect();
        let [6, 1, code, 2, speed, 3, spin, 4, direction, 5, palette, 6, 0] = head[..] else { return None };
        if n as usize != out.len() + 1 {
            return None;
        }
        let count = r.next()? as usize;
        let colors: Vec<u8> = r.by_ref().take(3 * count).collect();
        let keys = r.next()? as usize;
        let lights: Vec<u8> = r.by_ref().take(2 * keys).collect();
        if (colors.len(), lights.len()) != (3 * count, 2 * keys) {
            return None;
        }
        out.push(Group {
            code,
            speed,
            spin,
            direction,
            palette,
            colors: colors.chunks(3).map(|c| [c[0], c[1], c[2]]).collect(),
            lights: lights.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect(),
        });
    }
    Some(out)
}

fn encode(profile: u8, groups: &[Group]) -> Result<Vec<u8>> {
    let mut b = vec![7, op::GROUPS, 0, 3, profile, 1, 1];
    for (n, g) in (1..).zip(groups) {
        b.extend([n, 6, 1, g.code, 2, g.speed, 3, g.spin, 4, g.direction, 5, g.palette, 6, 0, g.colors.len() as u8]);
        b.extend(g.colors.concat());
        b.push(g.lights.len() as u8);
        b.extend(g.lights.iter().flat_map(|l| l.to_le_bytes()));
    }
    // At least one zero marks the end of the list.
    if b.len() >= LEN || groups.iter().any(|g| g.lights.len() > 255) {
        return invalid("too many different colors for the keyboard memory");
    }
    b[2] = b.len() as u8;
    b.resize(LEN, 0);
    Ok(b)
}

struct Legion<P: Port> {
    hid: P,
    model: usize,
    /// Lights of the keys and of the rest, once read.
    lights: Option<(Vec<u16>, Vec<u16>)>,
    /// The last colors were set key by key, even if they are all the same.
    drawn: bool,
}

impl<P: Port> Legion<P> {
    fn new(hid: P, model: usize) -> Self {
        Self { hid, model, lights: None, drawn: false }
    }

    fn ask(&self, op: u8, args: &[u8]) -> Result<Vec<u8>> {
        self.hid.feature(&packet(LEN, &[(0, &[7, op, 0xc0, 3]), (4, args)]))?;
        let mut b = vec![0; LEN];
        b[0] = 7;
        let n = self.hid.get_feature(&mut b)?;
        if n < LEN {
            return Err(Error::Offline);
        }
        if b[1] != op {
            return Err(Error::Rejected("unknown response".into()));
        }
        Ok(b)
    }

    fn set(&self, op: u8, value: u8) -> Result<()> {
        self.hid.feature(&packet(LEN, &[(0, &[7, op, 0xc0, 3, value])]))?;
        self.hid.pause(100);
        Ok(())
    }

    fn profile(&self) -> Result<u8> {
        Ok(self.ask(op::GET_PROFILE, &[])?[4])
    }

    fn groups(&self, profile: u8) -> Result<Vec<Group>> {
        let r = self.ask(op::GET_GROUPS, &[profile])?;
        if r[4] != profile {
            return Err(Error::Rejected("unknown response".into()));
        }
        decode(&r).ok_or(Error::Rejected("unknown response".into()))
    }

    /// The matrix has a row per line of the keyboard and, in the big ones, more for the lights around it.
    fn lights(&mut self) -> Result<&(Vec<u16>, Vec<u16>)> {
        if self.lights.is_none() {
            if self.ask(op::COMPATIBLE, &[])?[4] != 0 {
                return Err(Error::Rejected("unknown response".into()));
            }
            let r = self.ask(op::SIZE, &[7])?;
            let (rows, columns) = (r[5], r[6] as usize);
            if !(1..=16).contains(&rows) || !(1..=32).contains(&columns) {
                return Err(Error::Rejected("unknown response".into()));
            }
            let mut all = vec![];
            for (kind, row) in (0..rows).map(|n| (7, n)).chain([(8, 0)]) {
                let r = self.ask(op::ROW, &[kind, row])?;
                all.extend(r[6..].chunks(3).take(columns).map(|c| u16::from_le_bytes([c[1], c[2]])));
            }
            all.retain(|l| *l != 0);
            all.sort();
            all.dedup();
            self.lights = Some(all.into_iter().partition(|l| *l < 0x100));
        }
        self.lights.as_ref().ok_or(Error::Offline)
    }
}

/// The keys of the keyboard and their lights.
fn drawing(lights: &[u16]) -> (Vec<Key>, BTreeMap<u8, u16>) {
    let iso = lights.contains(&ISO);
    let map: BTreeMap<u8, u16> = LIGHTS.into_iter().map(|(id, l)| if iso || id != 45 { (id, l) } else { (42, l) }).filter(|(_, l)| lights.contains(l)).collect();
    let mut keys: Vec<Key> = keys::board(keys::Board::Full).into_iter().filter(|k| map.contains_key(&k.id)).collect();
    keys::arrange(&mut keys, [], iso.then_some(keys::Plate::Iso));
    (keys, map)
}

fn describe(groups: &[Group], lights: &[u16], drawing: &BTreeMap<u8, u16>, drawn: bool) -> Value {
    if groups.iter().any(|g| EVERYTHING.contains(&g.code)) {
        return Value::Null;
    }
    let mine: Vec<&Group> = groups.iter().filter(|g| g.lights.iter().any(|l| lights.contains(l))).collect();
    let Some(first) = mine.first() else { return json!({ "effect": "off" }) };
    let whole = mine.len() == 1 && lights.iter().all(|l| first.lights.contains(l) || !drawing.is_empty() && !drawing.values().any(|d| d == l));
    if mine.iter().any(|g| g.palette == 2 && g.colors.is_empty() || g.code == STATIC && (g.palette, g.colors.len()) != (2, 1)) {
        return Value::Null;
    }
    if first.code == STATIC && (drawn || !whole) {
        if drawing.is_empty() || mine.iter().any(|g| g.code != STATIC) {
            return Value::Null;
        }
        let color = |l: &u16| mine.iter().find(|g| g.lights.contains(l)).map_or([0; 3], |g| g.colors[0]);
        return json!({ "effect": "custom", "keys": drawing.iter().map(|(id, l)| (id.to_string(), json!(hex(&color(l))))).collect::<serde_json::Map<_, _>>() });
    }
    let vertical = if matches!(first.direction, 1 | 2) { VERTICAL } else { 0 };
    let Some(e) = EFFECTS.iter().find(|e| e.code == first.code | vertical && e.flags & KEYS == 0) else { return Value::Null };
    let colors = if first.palette == 2 { &first.colors[..] } else { &[] };
    if !whole || colors.len() > e.colors as usize {
        return Value::Null;
    }
    let mut v = json!({ "effect": e.id });
    if e.colors > 0 {
        v["colors"] = colors.iter().map(|c| hex(c)).collect();
    }
    if e.flags & SPEED != 0 {
        v["speed"] = first.speed.into();
    }
    if e.flags & DIR != 0 {
        v["direction"] = (if first.code == SPIRAL { first.spin } else { [0, 2, 1, 2, 1][(first.direction as usize).min(4)] }).into();
    }
    v
}

/// The groups that replace those of these lights.
fn ask_for(v: &Value, options: &[Fx], lights: &[u16], drawing: &BTreeMap<u8, u16>) -> Result<Vec<Group>> {
    if v["effect"] == "off" {
        return Ok(vec![]);
    }
    let Some(e) = options.iter().find(|e| v["effect"] == e.id) else { return invalid("unknown effect") };
    let plain = Group { code: e.code & !VERTICAL, speed: 0, spin: 0, direction: 0, palette: 2, colors: vec![], lights: lights.into() };
    if e.flags & KEYS != 0 {
        let Some(keys) = v["keys"].as_object() else { return invalid("expected one color per key") };
        let mut by: BTreeMap<Rgb, Vec<u16>> = BTreeMap::new();
        for id in keys.keys() {
            if !drawing.keys().any(|k| k.to_string() == *id) {
                return invalid("unknown key");
            }
        }
        for (id, l) in drawing {
            by.entry(keys.get(&id.to_string()).map_or(Ok([0; 3]), color)?).or_default().push(*l);
        }
        // The keys that are not in the drawing go with most of the others.
        if let Some(most) = by.values_mut().max_by_key(|l| l.len()) {
            most.extend(lights.iter().filter(|l| !drawing.values().any(|d| d == *l)));
        }
        return Ok(by.into_iter().map(|(c, lights)| Group { colors: vec![c], lights, ..plain.clone() }).collect());
    }
    let colors = match &v["colors"] {
        Value::Null => vec![],
        Value::Array(a) if a.len() <= e.colors as usize => a.iter().map(color).collect::<Result<Vec<_>>>()?,
        _ => return invalid("too many colors for this effect"),
    };
    if e.code == STATIC && colors.is_empty() {
        return invalid("this effect needs a color");
    }
    let speed = if e.flags & SPEED != 0 { whole(v.get("speed").unwrap_or(&json!(2)), 1, 3)? } else { 0 };
    let back = e.flags & DIR != 0 && whole(v.get("direction").unwrap_or(&json!(1)), 1, 2)? == 2;
    let (mut spin, mut direction) = (0, 0);
    match (e.flags & DIR != 0, e.code) {
        (false, _) => {}
        (_, SPIRAL) => spin = 1 + back as u8,
        (_, c) if c & VERTICAL != 0 => direction = 2 - back as u8,
        _ => direction = 4 - back as u8,
    }
    let palette = match (e.colors, colors.len()) {
        (0, _) => 0,
        (_, 0) => 1,
        _ => 2,
    };
    Ok(vec![Group { speed, spin, direction, palette, colors, ..plain }])
}

fn options(case: bool) -> Vec<Fx> {
    EFFECTS.into_iter().filter(|e| !case || e.flags & KEYS == 0 && !ONLY_KEYS.contains(&e.code)).collect()
}

fn menu(options: &[Fx]) -> Vec<EffectOpt> {
    let shown = options.iter().map(|e| EffectOpt { value: e.id, label: e.label, colors: e.colors, speed: e.flags & SPEED != 0, direction: e.flags & DIR != 0, keys: e.flags & KEYS != 0, exact: false });
    std::iter::once(EffectOpt { value: "off", label: "Off", ..Default::default() }).chain(shown).collect()
}

impl<P: Port> Driver for Legion<P> {
    fn id(&self) -> String {
        format!("048d-{:04x}", MODELS[self.model].0)
    }
    fn name(&self) -> String {
        MODELS[self.model].1.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }
    fn reloads(&self, id: &str) -> bool {
        id == "profile"
    }
    fn per_profile(&self, id: &str) -> bool {
        matches!(id, "effect" | "light_case")
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let (board, case) = self.lights()?.clone();
        let (keys, drawing) = drawing(&board);
        let profile = self.profile()?;
        let mine = (1..=PROFILES).contains(&profile);
        let mut out = vec![];
        let mut s = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        let options_of = (1..=PROFILES).map(|n| opt(n, format!("Profile {n}"))).collect();
        s("profile", "Keyboard memory", "Active onboard profile", Kind::Choice { options: options_of }, if mine { json!(profile) } else { Value::Null }, "The keyboard loads what it has in that profile, and then what you chose here for it. It can also be changed with Fn.");
        let bright = self.ask(op::GET_BRIGHTNESS, &[])?[4];
        if bright > 9 {
            return Err(Error::Rejected("unknown response".into()));
        }
        s("brightness", "Lighting", "Brightness", Kind::Range { min: 0.0, max: 9.0, step: 1.0, unit: "" }, json!(bright), "If Lenovo Vantage is open, it can change the lights back.");
        if mine {
            let groups = self.groups(profile)?;
            s("effect", "Lighting", "Effect", Kind::Effect { options: menu(&options(false)), keys }, describe(&groups, &board, &drawing, self.drawn), "");
            if !case.is_empty() {
                s("light_case", "Lighting", "Lights around the keyboard", Kind::Effect { options: menu(&options(true)), keys: vec![] }, describe(&groups, &case, &BTreeMap::new(), false), "");
            }
        }
        if case.contains(&LOGO) {
            s("light_logo", "Lighting", "Logo", Kind::Toggle, json!(self.ask(op::GET_LOGO, &[])?[4] == 1), "");
        }
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match id {
            "profile" => self.set(op::PROFILE, whole(v, 1, PROFILES)?),
            "brightness" => self.set(op::BRIGHTNESS, whole(v, 0, 9)?),
            "light_logo" => match v.as_bool() {
                Some(on) => self.set(op::LOGO, on.into()),
                None => invalid("expected true or false"),
            },
            "effect" | "light_case" => {
                let (board, case) = self.lights()?.clone();
                let (lights, drawing) = if id == "effect" { (&board, drawing(&board).1) } else { (&case, BTreeMap::new()) };
                let new = ask_for(v, &options(id != "effect"), lights, &drawing)?;
                let profile = self.profile()?;
                if !(1..=PROFILES).contains(&profile) {
                    return invalid("choose a profile first");
                }
                let mut groups = self.groups(profile)?;
                groups.retain(|g| !EVERYTHING.contains(&g.code));
                groups.iter_mut().for_each(|g| g.lights.retain(|l| !lights.contains(l)));
                groups.retain(|g| !g.lights.is_empty());
                groups.extend(new);
                self.hid.feature(&encode(profile, &groups)?)?;
                self.hid.pause(100);
                if id == "effect" {
                    self.drawn = v["effect"] == "custom";
                }
                Ok(())
            }
            _ => invalid("unknown setting"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct State {
        profile: u8,
        brightness: u8,
        logo: u8,
        /// What each profile holds, as it was written.
        stored: Vec<Vec<u8>>,
        rows: Vec<Vec<u16>>,
        case: Vec<u16>,
        answer: Vec<u8>,
        writes: usize,
        foreign: bool,
        stale: bool,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn feature(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0], d[3]), (LEN, 7, 3));
            assert!(d[1] == op::GROUPS || d[2] == 0xc0);
            let mut a = packet(LEN, &[(0, &[7, d[1]])]);
            match d[1] {
                op::COMPATIBLE => a[4] = s.foreign.into(),
                op::SIZE => a[5..7].copy_from_slice(&[s.rows.len() as u8, 20]),
                op::ROW => {
                    let row = if d[4] == 8 { &s.case } else { &s.rows[d[5] as usize] };
                    for (n, l) in row.iter().enumerate() {
                        a[6 + 3 * n..][..3].copy_from_slice(&[n as u8, *l as u8, (l >> 8) as u8]);
                    }
                }
                op::GET_PROFILE => a[4] = s.profile,
                op::GET_BRIGHTNESS => a[4] = s.brightness,
                op::GET_LOGO => a[4] = s.logo,
                op::GET_GROUPS => {
                    a = s.stored[d[4] as usize - 1].clone();
                    a[1] = d[1];
                    a[4] = d[4];
                }
                op::PROFILE => (s.profile, s.writes) = (d[4], s.writes + 1),
                op::BRIGHTNESS => (s.brightness, s.writes) = (d[4], s.writes + 1),
                op::LOGO => (s.logo, s.writes) = (d[4], s.writes + 1),
                op::GROUPS => {
                    assert_eq!(d[4..7], [s.profile, 1, 1]);
                    s.writes += 1;
                    s.stored[d[4] as usize - 1] = d.to_vec();
                }
                c => panic!("{c:x}"),
            }
            a[1] ^= s.stale as u8;
            s.answer = a;
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            assert_eq!(b[0], 7);
            b.copy_from_slice(&self.0.borrow().answer);
            Ok(LEN)
        }
        fn pause(&self, _: u64) {}
    }

    fn fake(iso: bool) -> Fake {
        let lights: Vec<u16> = LIGHTS.iter().map(|l| l.1).filter(|l| iso || *l != ISO).collect();
        let rows = lights.chunks(20).map(|r| r.to_vec()).collect();
        let group = |code, colors: &[Rgb], lights: &[u16]| Group { code, speed: 2, spin: 0, direction: 0, palette: if colors.is_empty() { 0 } else { 2 }, colors: colors.into(), lights: lights.into() };
        let mut stored = vec![encode(1, &[]).unwrap(); 6];
        stored[0] = encode(1, &[group(SPIRAL, &[], &lights), group(STATIC, &[[1, 2, 3]], &[LOGO, 0x3e9])]).unwrap();
        stored[1] = encode(2, &[group(9, &[[9; 3]], &[0x65])]).unwrap();
        Fake(RefCell::new(State { profile: 1, brightness: 5, logo: 1, stored, rows, case: vec![0x3e9, LOGO], answer: vec![], writes: 0, foreign: false, stale: false }))
    }

    fn legion(f: &Fake) -> Legion<&Fake> {
        Legion::new(f, 1)
    }

    fn value(k: &mut Legion<&Fake>, id: &str) -> Value {
        k.read().unwrap().into_iter().find(|s| s.id == id).unwrap().value
    }

    #[test]
    fn effects_come_back() {
        let f = fake(true);
        let mut k = legion(&f);
        assert_eq!(value(&mut k, "light_case"), json!({"effect": "static", "colors": ["#010203"]}));
        // Written by the program of the maker without a direction: it is shown as it is.
        assert_eq!(value(&mut k, "effect"), json!({"effect": "spiral", "speed": 2, "direction": 0}));
        for (id, case) in [("effect", false), ("light_case", true)] {
            for e in options(case) {
                let mut v = json!({"effect": e.id});
                if e.flags & KEYS != 0 {
                    v["keys"] = LIGHTS.iter().map(|(id, _)| (id.to_string(), json!(if *id < 40 { "#102030" } else { "#000000" }))).collect::<serde_json::Map<_, _>>().into();
                }
                for direction in 1..=2 {
                    if e.flags & DIR != 0 {
                        v["direction"] = json!(direction);
                    }
                    if e.flags & SPEED != 0 {
                        v["speed"] = json!(3);
                    }
                    for n in (e.code == STATIC) as usize..=e.colors as usize {
                        if e.colors > 0 {
                            v["colors"] = json!(["#ff0000", "#00ff80"][..n]);
                        }
                        k.write(id, &v).unwrap();
                        assert_eq!(value(&mut k, id), v);
                    }
                }
            }
        }
        // The keys were kept while the case changed.
        assert_eq!(value(&mut k, "effect")["effect"], "reactive");
        k.write("effect", &json!({"effect": "off"})).unwrap();
        assert_eq!(value(&mut k, "effect"), json!({"effect": "off"}));
        assert_eq!(value(&mut k, "light_case")["effect"], "rain");
    }

    #[test]
    fn bytes_of_a_profile() {
        let f = fake(false);
        let mut k = legion(&f);
        k.write("effect", &json!({"effect": "wave", "colors": ["#0a0b0c"], "speed": 1, "direction": 2})).unwrap();
        let b = f.0.borrow().stored[0].clone();
        assert_eq!(b[..15], [7, 0xcb, b[2], 3, 1, 1, 1, 1, 6, 1, STATIC, 2, 2, 3, 0]);
        let second = 7 + 15 + 3 + 1 + 4;
        assert_eq!(b[second..][..19], [2, 6, 1, 5, 2, 1, 3, 0, 4, 3, 5, 2, 6, 0, 1, 10, 11, 12, 101]);
        assert_eq!(b[2], (second + 19 + 2 * 101) as u8);
    }

    #[test]
    fn layouts() {
        for (iso, slash) in [(false, 42), (true, 45)] {
            let f = fake(iso);
            let mut k = legion(&f);
            let s = k.read().unwrap().into_iter().find(|s| s.id == "effect").unwrap();
            let Kind::Effect { keys, .. } = s.kind else { panic!() };
            assert_eq!((keys.len(), keys.iter().any(|k| k.id == 45)), (if iso { 102 } else { 101 }, iso));
            k.write("effect", &json!({"effect": "custom", "keys": {slash.to_string(): "#ffffff"}})).unwrap();
            let g = decode(&f.0.borrow().stored[0]).unwrap();
            assert_eq!(g.iter().find(|g| g.colors == [[255; 3]]).unwrap().lights, [0x4e]);
        }
    }

    #[test]
    fn profiles_and_the_rest() {
        let f = fake(true);
        let mut k = legion(&f);
        for (id, v) in [("profile", json!(2)), ("brightness", json!(9)), ("light_logo", json!(false))] {
            k.write(id, &v).unwrap();
            assert_eq!(value(&mut k, id), v);
        }
        // An effect that takes all the lights over has to leave.
        assert_eq!(value(&mut k, "effect"), Value::Null);
        k.write("light_case", &json!({"effect": "off"})).unwrap();
        assert_eq!(value(&mut k, "effect"), json!({"effect": "off"}));
        f.0.borrow_mut().profile = 0;
        assert_eq!(k.read().unwrap().iter().map(|s| s.id).collect::<Vec<_>>(), ["profile", "brightness", "light_logo"]);
        assert!(k.write("effect", &json!({"effect": "off"})).is_err());
    }

    #[test]
    fn nothing_wrong_is_written() {
        let f = fake(true);
        let mut k = legion(&f);
        let many: serde_json::Map<_, _> = LIGHTS.iter().map(|(id, _)| (id.to_string(), json!(format!("#0000{id:02x}")))).collect();
        for v in [json!({"effect": "custom", "keys": many}), json!({"effect": "custom", "keys": {"14": "#000000"}}), json!({"effect": "custom"}), json!({"effect": "static"}), json!({"effect": "pulse", "speed": 4}), json!({"effect": "wave", "direction": 0}), json!({"effect": "static", "colors": ["#000000", "#000000"]}), json!(null)] {
            assert!(k.write("effect", &v).is_err(), "{v}");
        }
        assert!(k.write("light_case", &json!({"effect": "ripple"})).is_err());
        for (id, v) in [("profile", json!(0)), ("profile", json!(7)), ("brightness", json!(10)), ("light_logo", json!(1)), ("other", json!(1))] {
            assert!(k.write(id, &v).is_err());
        }
        // The answer to another command.
        f.0.borrow_mut().stale = true;
        assert!(k.write("light_case", &json!({"effect": "off"})).is_err() && k.read().is_err());
        f.0.borrow_mut().stale = false;
        f.0.borrow_mut().stored[0][8] = 5;
        assert!(k.write("effect", &json!({"effect": "off"})).is_err());
        f.0.borrow_mut().foreign = true;
        assert!(legion(&f).read().is_err());
        assert_eq!(f.0.borrow().writes, 0);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut legion(&fake(true)), &[]);
    }
}
