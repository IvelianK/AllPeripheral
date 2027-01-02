// SPDX-FileCopyrightText: 2022 Chris M (Dr_No) and OpenRGB contributors
// SPDX-FileCopyrightText: 2023-2026 Nikola Jurkovic
// SPDX-FileCopyrightText: 2026 Emlynix s.r.o.
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Corsair "Bragi" keyboards: lights, polling rate, brightness, game mode and battery. The protocol is the one of the mice.
//!
//! The keyboard stays in hardware mode, with the lights and functions it keeps, until it is given a light. Its lights only obey in
//! software mode, where it goes on typing but leaves the media keys, the wheel and what `Fn` does to a program.

use super::*;
use std::time::Instant;

pub struct Model {
    pid: u16,
    name: &'static str,
    /// Bytes of each report.
    size: usize,
    board: Size,
    lights: Wire,
}

/// How the colors travel, and how many lights there are.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Wire {
    /// All the reds, all the greens and all the blues.
    Planes(usize),
    /// One color after another. Those that do not know this way take `Planes`.
    Colors(usize),
    /// A single color, with its level for each light.
    Levels(usize),
}
use Wire::*;

const fn m(pid: u16, name: &'static str, size: usize, board: Size, lights: Wire) -> Model {
    Model { pid, name, size, board, lights }
}

use Size::*;

const MODELS: [Model; 37] = [
    m(0x1b6e, "Corsair K57 RGB Wireless", 64, Full, Planes(137)),
    m(0x1b73, "Corsair K70 RGB TKL", 1024, NoPad, Colors(129)),
    m(0x1b7c, "Corsair K100 RGB", 1024, Full, Colors(193)),
    m(0x1b7d, "Corsair K100 RGB", 1024, Full, Colors(193)),
    m(0x1b83, "Corsair K60 PRO", 64, Full, Levels(123)),
    m(0x1b89, "Corsair K95 RGB PLATINUM XT", 64, Full, Colors(156)),
    m(0x1b8d, "Corsair K60 RGB PRO SE", 64, Full, Planes(123)),
    m(0x1ba0, "Corsair K60 RGB PRO", 64, Full, Planes(123)),
    m(0x1ba4, "Corsair K55 RGB PRO", 64, Full, Planes(6)),
    m(0x1bab, "Corsair K100 AIR Wireless", 1024, Full, Colors(137)),
    m(0x1bad, "Corsair K60 RGB PRO Low Profile", 64, Full, Planes(123)),
    m(0x1baf, "Corsair K65 RGB MINI", 1024, Mini, Colors(123)),
    m(0x1bb3, "Corsair K70 PRO", 1024, Full, Colors(142)),
    m(0x1bb6, "Corsair K70 PRO MINI Wireless", 1024, Mini, Colors(123)),
    m(0x1bb9, "Corsair K70 RGB TKL Champion Series", 1024, NoPad, Colors(129)),
    m(0x1bc0, "Corsair K70 MAX", 128, Full, Colors(142)),
    m(0x1bc3, "Corsair K65 RGB MINI", 1024, Mini, Colors(123)),
    m(0x1bc4, "Corsair K70 PRO", 128, Full, Colors(142)),
    m(0x1bc5, "Corsair K100 RGB", 1024, Full, Colors(193)),
    m(0x1bc7, "Corsair K60 RGB PRO TKL", 64, NoPad, Colors(123)),
    m(0x1bcf, "Corsair K65 RGB MINI", 1024, Mini, Colors(123)),
    m(0x1bd3, "Corsair K70 PRO MINI Wireless", 1024, Mini, Colors(123)),
    m(0x1bd4, "Corsair K70 PRO", 1024, Full, Colors(142)),
    m(0x1bd7, "Corsair K65 PRO MINI", 128, Mini, Colors(130)),
    m(0x1bed, "Corsair K60 RGB PRO TKL", 64, NoPad, Colors(123)),
    m(0x1bfd, "Corsair K70 CORE RGB", 64, Full, Colors(123)),
    m(0x1bfe, "Corsair K55 CORE RGB", 64, Full, Colors(11)),
    m(0x1bff, "Corsair K70 CORE RGB", 64, Full, Colors(123)),
    m(0x2b01, "Corsair K70 CORE RGB TKL", 64, NoPad, Colors(125)),
    m(0x2b02, "Corsair K70 CORE RGB TKL Wireless", 64, NoPad, Colors(125)),
    m(0x2b04, "Corsair MAKR 75", 512, NoPad, Colors(146)),
    m(0x2b05, "Corsair K55 CORE RGB", 64, Full, Colors(11)),
    m(0x2b0a, "Corsair K70 CORE RGB", 64, Full, Colors(123)),
    m(0x2b10, "Corsair K65 PLUS Wireless", 64, NoPad, Colors(123)),
    m(0x2b11, "Corsair K65 PLUS Wireless", 64, NoPad, Colors(123)),
    m(0x2b14, "Corsair K70 PRO TKL", 256, NoPad, Colors(131)),
    m(0x2b20, "Corsair K55 CORE RGB TKL", 64, NoPad, Colors(9)),
];

const VID: u16 = 0x1b1c;
const SET: u8 = 1;
const GET: u8 = 2;
const CLOSE: u8 = 5;
const WRITE: u8 = 6;
const MORE: u8 = 7;
const OPEN: u8 = 0x0d;
const ALIVE: u8 = 0x12;
/// Where the colors go, for each `Wire`.
const PLANES: u8 = 1;
const COLORS: u8 = 0x22;
const LEVELS: u8 = 0x10;
/// Left alone, it goes back to its own lights in a minute.
const BEAT: Duration = Duration::from_secs(20);
mod property {
    pub const RATE: u8 = 1;
    pub const BRIGHTNESS: u8 = 2;
    pub const MODE: u8 = 3;
    pub const BATTERY: u8 = 0x0f;
    pub const CHARGING: u8 = 0x10;
    /// From 0 to 3, for those without the other.
    pub const STEPS: u8 = 0x44;
    pub const GAME: u8 = 0x45;
    pub const LOCKS: u8 = 0x4a;
}
const RATE: &str = "bragi_rate";
const BRIGHTNESS: &str = "bragi_brightness";
const STEPS: &str = "bragi_steps";
const GAME: &str = "bragi_game";
const LIGHT_HELP: &str = "While AllPeripheral runs these lights, the media keys, the wheel and the functions of Fn may not work. Default gives them back, with the lights of the keyboard.";
/// What the game mode blocks, with its bit.
const LOCKS: [(&str, &str, u8); 4] = [("bragi_win_lock", "Lock the Windows key", 1), ("bragi_alt_tab", "Lock Alt+Tab", 2), ("bragi_alt_f4", "Lock Alt+F4", 4), ("bragi_shift_tab", "Lock Shift+Tab", 8)];
/// The code is the position, from 1.
const RATES: [&str; 7] = ["125 Hz", "250 Hz", "500 Hz", "1000 Hz", "2000 Hz", "4000 Hz", "8000 Hz"];

fn model(d: &DeviceInfo) -> Option<&'static Model> {
    MODELS.iter().find(|m| (VID, m.pid) == (d.vendor_id(), d.product_id()) && fits((1, 0xff42, 0), (d.interface_number(), d.usage_page(), d.usage())))
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    model(d).map(|_| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = model(d).ok_or(Error::Offline)?;
    Ok(vec![Box::new(Bragi::new(crate::device::open(api, d).map_err(io)?, model))])
}

#[cfg(test)]
pub fn count() -> usize {
    MODELS.len()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    MODELS.iter().map(|m| (VID, m.pid, m.name.into(), if m.name.contains("Wireless") || m.pid == 0x2b04 { vec!["lights", "rate", "game", "battery"] } else { vec!["lights", "rate", "game"] }))
}

#[cfg(test)]
pub fn fake(i: usize, io: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Bragi::new(io, &MODELS[i]))
}

struct Bragi<P: Port> {
    io: P,
    model: &'static Model,
    /// The light it was given. While there is one, it is in software mode.
    last: Option<Value>,
    wire: Wire,
    beat: Instant,
    /// It stopped answering, so its lights may be gone.
    lost: bool,
}

/// Light of a key, by its HID usage.
fn led(usage: u8) -> Option<usize> {
    match usage {
        4..=0x65 => Some(usage as usize),
        0xe0..=0xe7 => Some(105 + usage as usize - 0xe0),
        _ => None,
    }
}

impl Model {
    /// Those with fewer lights have them by zones.
    fn keys(&self) -> Vec<Key> {
        if !matches!(self.lights, Planes(100..) | Colors(100..)) {
            return vec![];
        }
        let gone = |u: &u8| self.board != Full && matches!(u, 0x53..=0x63) || self.board == Mini && matches!(u, 0x35 | 0x3a..=0x52);
        let mut keys = keys::all();
        keys.retain(|k| usages(k.id).iter().any(|u| led(*u).is_some() && !gone(u)));
        let slots: Vec<(u8, usize)> = keys.iter().flat_map(|k| usages(k.id).iter().filter_map(|u| Some((k.id, led(*u)?)))).collect();
        keys::arrange(&mut keys, slots, None);
        keys
    }
}

impl<P: Port> Bragi<P> {
    fn new(io: P, model: &'static Model) -> Self {
        Bragi { io, model, last: None, wire: model.lights, beat: Instant::now(), lost: false }
    }

    /// The colors of `v`, one for each light. `None` is those of the keyboard.
    fn colors(&self, v: &Value) -> Result<Option<Vec<Rgb>>> {
        let (Planes(n) | Colors(n) | Levels(n)) = self.wire;
        Ok(Some(match v["effect"].as_str() {
            Some("default") => return Ok(None),
            Some("off") => vec![[0; 3]; n],
            Some("static") => vec![color(&v["colors"][0])?; n],
            Some("keys") => {
                let (known, mut out) = (self.model.keys(), vec![[0; 3]; n]);
                let Some(map) = v["keys"].as_object().filter(|_| !known.is_empty()) else { return invalid("key colors are missing") };
                for (id, c) in map {
                    let Some(k) = known.iter().find(|k| k.id.to_string() == *id) else { return invalid("unknown key") };
                    let c = color(c)?;
                    usages(k.id).iter().filter_map(|u| led(*u)).for_each(|i| out[i] = c);
                }
                out
            }
            _ => return invalid("unknown effect"),
        }))
    }

    /// Hands the lights over to this program.
    fn take(&mut self) -> Result<()> {
        self.put(property::MODE, 2)?;
        let (Planes(n) | Colors(n) | Levels(n)) = self.wire;
        let ways = match self.wire {
            Planes(_) => vec![(PLANES, Planes(n))],
            Colors(_) => vec![(COLORS, Colors(n)), (PLANES, Planes(n))],
            Levels(_) => vec![(LEVELS, Levels(n))],
        };
        // Another program may have left it open.
        self.call(CLOSE, 1, 0)?;
        for (place, wire) in ways {
            if self.order(OPEN, &[0, place])?.is_some() {
                self.wire = wire;
                return Ok(());
            }
        }
        self.give_back()?;
        Err(Error::Rejected("the keyboard does not support the change".into()))
    }

    fn give_back(&mut self) -> Result<()> {
        self.call(CLOSE, 1, 0)?;
        self.put(property::MODE, 1)?;
        self.last = None;
        Ok(())
    }

    fn paint(&mut self, colors: &[Rgb]) -> Result<()> {
        let data: Vec<u8> = match self.wire {
            Planes(_) => (0..3).flat_map(|i| colors.iter().map(move |c| c[i])).collect(),
            Colors(_) => [0x12, 0].into_iter().chain(colors.iter().flatten().copied()).collect(),
            Levels(_) => colors.iter().map(|c| c[0].max(c[1]).max(c[2])).collect(),
        };
        let size = self.model.size;
        let [a, b] = (data.len() as u16).to_le_bytes();
        let (first, rest) = data.split_at(data.len().min(size - 7));
        drain(&self.io)?;
        self.io.write(&packet(size + 1, &[(1, &[8, WRITE, 0, a, b]), (8, first)]))?;
        match self.answer(WRITE, 700)? {
            Some([0, ..]) => {}
            Some(_) => return Err(Error::Rejected("the keyboard does not support the change".into())),
            None => return Err(Error::Offline),
        }
        for part in rest.chunks(size - 3) {
            self.io.write(&packet(size + 1, &[(1, &[8, MORE, 0]), (4, part)]))?;
            // Not all of them answer to these.
            self.answer(MORE, 10)?;
        }
        self.beat = Instant::now();
        Ok(())
    }

    /// What follows the order in its answer: how it went and a value.
    fn answer(&self, cmd: u8, ms: i32) -> Result<Option<[u8; 5]>> {
        let mut r = vec![0; self.model.size + 1];
        // Notices of pressed keys arrive in between, and start with another number.
        for _ in 0..16 {
            match self.io.read(&mut r, ms)? {
                0 => break,
                7.. if r[..2] == [0, cmd] => return Ok(Some([r[2], r[3], r[4], r[5], r[6]])),
                _ => {}
            }
        }
        Ok(None)
    }

    /// `None` if the keyboard refuses it.
    fn order(&self, cmd: u8, data: &[u8]) -> Result<Option<u32>> {
        drain(&self.io)?;
        self.io.write(&packet(self.model.size + 1, &[(1, &[8, cmd]), (3, data)]))?;
        let [status, value @ ..] = self.answer(cmd, 700)?.ok_or(Error::Offline)?;
        Ok((status == 0).then(|| u32::from_le_bytes(value)))
    }

    fn call(&self, cmd: u8, prop: u8, value: u16) -> Result<Option<u32>> {
        let [a, b] = value.to_le_bytes();
        self.order(cmd, &[prop, 0, a, b])
    }

    fn get(&self, prop: u8) -> Result<Option<u32>> {
        self.call(GET, prop, 0)
    }

    fn put(&self, prop: u8, value: u16) -> Result<()> {
        self.call(SET, prop, value)?.map(drop).ok_or(Error::Rejected("the keyboard does not support the change".into()))
    }
}

impl<P: Port> Driver for Bragi<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.model.pid)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut out = vec![];
        // It also tells whether it is there.
        let rate = self.get(property::RATE)?;
        if self.get(property::MODE)?.is_some() {
            let e = |value, label, colors, keys| EffectOpt { value, label, colors, keys, ..Default::default() };
            let keys = self.model.keys();
            let plain = if matches!(self.model.lights, Levels(_)) { e("static", "On", 0, false) } else { e("static", "Static", 1, false) };
            let options = [e("off", "Off", 0, false), plain].into_iter().chain((!keys.is_empty()).then(|| e("keys", "Per key", 0, true))).chain([e("default", "Default", 0, false)]).collect();
            out.push(Setting { id: "effect", group: "Lighting", label: "Effect".into(), kind: Kind::Effect { options, keys }, value: self.last.clone().unwrap_or_default(), help: LIGHT_HELP });
        }
        let mut s = |id, group, label: &str, kind, value| out.push(Setting { id, group, label: label.into(), kind, value, help: "" });
        // The source gives those with the shortest reports 1000 Hz at most.
        if let Some(now) = rate {
            let top = if self.model.size > 64 { RATES.len() } else { 4 };
            let value = if (1..=top as u32).contains(&now) { json!(now) } else { Value::Null };
            s(RATE, "Performance", "Polling rate", Kind::Choice { options: (1u8..).zip(&RATES[..top]).map(|(n, l)| opt(n, *l)).collect() }, value);
        }
        if let Some(now @ 0..=1000) = self.get(property::BRIGHTNESS)? {
            s(BRIGHTNESS, "Lighting", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, json!((now as f64 / 10.0).round()));
        } else if let Some(now @ 0..=3) = self.get(property::STEPS)? {
            s(STEPS, "Lighting", "Brightness", Kind::Range { min: 0.0, max: 3.0, step: 1.0, unit: "" }, json!(now));
        }
        if let (Some(on @ 0..=1), Some(locks @ 0..=0x0f)) = (self.get(property::GAME)?, self.get(property::LOCKS)?) {
            s(GAME, "Performance", "Game mode", Kind::Toggle, json!(on == 1));
            for (id, label, bit) in LOCKS {
                s(id, "Performance", label, Kind::Toggle, json!(locks & bit as u32 != 0));
            }
        }
        if let Some(level @ 0..=1000) = self.get(property::BATTERY)? {
            let charging = if self.get(property::CHARGING)? == Some(1) { ", charging" } else { "" };
            s("battery", "Information", "Battery", Kind::Info, json!(format!("{} %{charging}", (level + 5) / 10)));
        }
        if out.is_empty() { Err(Error::Rejected("unknown response".into())) } else { Ok(out) }
    }

    fn read_battery(&mut self, last: &[Setting]) -> Result<Option<Vec<Setting>>> {
        self.get(property::RATE)?;
        let Some(level @ 0..=1000) = self.get(property::BATTERY)? else { return Ok(None) };
        let charging = if self.get(property::CHARGING)? == Some(1) { ", charging" } else { "" };
        Ok(recharged(last, [("battery", json!(format!("{} %{charging}", (level + 5) / 10)))]))
    }

    /// The lights are kept on the way.
    fn reconnected(&mut self) -> bool {
        if self.last.is_none() || self.beat.elapsed() < BEAT {
            return false;
        }
        self.beat = Instant::now();
        let gone = self.order(ALIVE, &[]).is_err();
        std::mem::replace(&mut self.lost, gone) && !gone
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let on = || v.as_bool().ok_or(Error::Invalid("expected true or false".into()));
        match id {
            RATE => self.put(property::RATE, whole(v, 1, if self.model.size > 64 { RATES.len() as u8 } else { 4 })?.into()),
            BRIGHTNESS => self.put(property::BRIGHTNESS, whole(v, 0, 100)? as u16 * 10),
            STEPS => self.put(property::STEPS, whole(v, 0, 3)?.into()),
            GAME => self.put(property::GAME, on()?.into()),
            "effect" => {
                let v = match self.wire {
                    Levels(_) if v["effect"] == "static" => &json!({ "effect": "static", "colors": ["#ffffff"] }),
                    _ => v,
                };
                let Some(colors) = self.colors(v)? else { return self.give_back() };
                if self.last.is_none() {
                    self.take()?;
                }
                // Something else may have taken the lights away since.
                if let Err(Error::Rejected(_)) = self.paint(&colors) {
                    self.take()?;
                    self.paint(&colors)?;
                }
                self.last = Some(v.clone());
                Ok(())
            }
            _ => {
                let Some((_, _, bit)) = LOCKS.iter().find(|l| l.0 == id) else { return invalid("unknown setting") };
                let on = on()?;
                let Some(now @ 0..=0x0f) = self.get(property::LOCKS)? else { return Err(Error::Rejected("unknown response".into())) };
                self.put(property::LOCKS, now as u16 & !(*bit as u16) | if on { *bit as u16 } else { 0 })
            }
        }
    }
}

impl<P: Port> Drop for Bragi<P> {
    fn drop(&mut self) {
        if self.last.is_some() {
            let _ = self.give_back();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

    #[derive(Default)]
    struct State {
        properties: BTreeMap<u8, u32>,
        replies: Vec<Vec<u8>>,
        writes: Vec<Vec<u8>>,
        /// The places for lights it does not know.
        refused: Vec<u8>,
        open: Option<u8>,
        /// Bytes announced, and the ones that have arrived.
        colors: (usize, Vec<u8>),
        off: bool,
    }
    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<State>>);

    impl Port for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert!(b[..2] == [0, 8]);
            if s.off {
                return Ok(());
            }
            let reply = |status: u8, v: u32| [&[0, b[2], status], &v.to_le_bytes()[..], &[0; 57]].concat();
            let hardware = s.properties.get(&3) != Some(&2);
            let r = match (b[2], s.properties.get_mut(&b[3])) {
                (CLOSE, _) => reply(if s.open.take().is_some() { 0 } else { 3 }, 0),
                (OPEN, _) if s.refused.contains(&b[4]) => reply(1, 0),
                (OPEN, _) => {
                    assert!(b[3] == 0 && s.open.replace(b[4]).is_none());
                    reply(0, 0)
                }
                (WRITE | MORE, _) if s.open.is_none() || hardware => reply(3, 0),
                (WRITE, _) => {
                    s.colors = (u16::from_le_bytes([b[4], b[5]]).into(), b[8..].to_vec());
                    reply(0, 0)
                }
                (MORE, _) => {
                    s.colors.1.extend(&b[4..]);
                    return Ok(());
                }
                (ALIVE, _) => reply(0, 0),
                (_, None) => reply(5, 0),
                (GET, Some(v)) => reply(0, *v),
                (_, Some(v)) => {
                    *v = u16::from_le_bytes([b[5], b[6]]).into();
                    s.writes.push(b.to_vec());
                    reply(0, 0)
                }
            };
            // Taken from the end: a key is pressed before the reply.
            s.replies = vec![r, vec![3, b[2], 0, 0, 0, 0, 0, 0]];
            Ok(())
        }
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms == 0 { None } else { self.0.borrow_mut().replies.pop() }.unwrap_or_default();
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

    fn keyboard(pid: u16, properties: &[(u8, u32)]) -> (Bragi<Fake>, Fake) {
        let f = Fake::default();
        f.0.borrow_mut().properties = properties.iter().copied().collect();
        (Bragi::new(f.clone(), MODELS.iter().find(|m| m.pid == pid).unwrap()), f)
    }

    fn values(k: &mut Bragi<Fake>) -> Vec<(&'static str, Value)> {
        k.read().unwrap().into_iter().map(|s| (s.id, s.value)).collect()
    }

    #[test]
    fn properties() {
        let (mut k, f) = keyboard(0x1bb6, &[(1, 4), (2, 1000), (0x0f, 854), (0x10, 1), (0x45, 0), (0x4a, 1)]);
        assert_eq!(values(&mut k), [(RATE, json!(4)), (BRIGHTNESS, json!(100.0)), (GAME, json!(false)), ("bragi_win_lock", json!(true)), ("bragi_alt_tab", json!(false)), ("bragi_alt_f4", json!(false)), ("bragi_shift_tab", json!(false)), ("battery", json!("85 %, charging"))]);
        for (id, v) in [(RATE, json!(7)), (BRIGHTNESS, json!(33)), (GAME, json!(true)), ("bragi_alt_f4", json!(true)), ("bragi_win_lock", json!(false))] {
            k.write(id, &v).unwrap();
        }
        let s = f.0.borrow();
        assert_eq!(s.writes.iter().map(|w| w[..7].to_vec()).collect::<Vec<_>>(), [[0, 8, 1, 1, 0, 7, 0], [0, 8, 1, 2, 0, 0x4a, 1], [0, 8, 1, 0x45, 0, 1, 0], [0, 8, 1, 0x4a, 0, 5, 0], [0, 8, 1, 0x4a, 0, 4, 0]]);
        assert!(s.writes.iter().all(|w| w.len() == 1025));
    }

    #[test]
    fn what_it_lacks() {
        // A 1000 Hz keyboard without battery or brightness, and with a game mode this app does not know.
        let (mut k, f) = keyboard(0x1bfe, &[(1, 7), (0x45, 1), (0x4a, 0x13)]);
        assert_eq!(values(&mut k), [(RATE, Value::Null)]);
        for (id, v) in [(RATE, json!(5)), (RATE, json!(0)), (BRIGHTNESS, json!(50)), (BRIGHTNESS, json!(101)), ("bragi_win_lock", json!(true)), (GAME, json!(1)), ("x", json!(1))] {
            assert!(k.write(id, &v).is_err(), "{id} {v}");
        }
        assert!(f.0.borrow().writes.is_empty() && keyboard(0x1bfe, &[]).0.read().is_err());
    }

    fn shown(f: &Fake) -> Vec<u8> {
        let (len, data) = f.0.borrow().colors.clone();
        assert!(data.len() >= len && data.len() - len < 64 && data[len..].iter().all(|b| *b == 0));
        data[..len].to_vec()
    }

    #[test]
    fn lights() {
        let red = json!({"effect": "static", "colors": ["#ff8001"]});
        let a = keys::all().into_iter().find(|k| usages(k.id) == [4]).unwrap().id.to_string();
        let shift = keys::all().into_iter().find(|k| usages(k.id) == [0xe5]).unwrap().id.to_string();

        // The K60: every red, every green and every blue, and the light of each key is its HID usage.
        let (mut k, f) = keyboard(0x1ba0, &[(1, 4), (3, 1), (0x44, 3)]);
        assert_eq!(values(&mut k)[..1], [("effect", Value::Null)]);
        k.write("effect", &red).unwrap();
        assert_eq!((shown(&f), f.0.borrow().open), ([[255; 123], [128; 123], [1; 123]].concat(), Some(PLANES)));
        k.write("effect", &json!({"effect": "keys", "keys": {&a: "#0a0b0c", &shift: "#010203"}})).unwrap();
        let now = shown(&f);
        assert_eq!([4, 127, 250, 110, 233, 356].map(|i| now[i]), [10, 11, 12, 1, 2, 3]);
        assert_eq!((now.len(), now.iter().filter(|b| **b != 0).count()), (369, 6));
        k.write(STEPS, &json!(1)).unwrap();
        // Another program took them.
        f.0.borrow_mut().open = None;
        k.write("effect", &red).unwrap();
        for bad in [json!({"effect": "x"}), json!({"effect": "static"}), json!({"effect": "keys"}), json!({"effect": "keys", "keys": {"999": "#000000"}})] {
            assert!(k.write("effect", &bad).is_err(), "{bad}");
        }
        k.write("effect", &json!({"effect": "default"})).unwrap();
        assert_eq!((f.0.borrow().open, f.0.borrow().properties[&3]), (None, 1));
        assert_eq!(values(&mut k).remove(0).1, Value::Null);

        // One color after another, and the keyboard gets its lights back on closing.
        let (mut k, f) = keyboard(0x1bfd, &[(1, 4), (3, 1)]);
        k.write("effect", &red).unwrap();
        assert_eq!((shown(&f), f.0.borrow().open), ([&[0x12, 0][..], &[255, 128, 1].repeat(123)].concat(), Some(COLORS)));
        drop(k);
        assert_eq!((f.0.borrow().open, f.0.borrow().properties[&3]), (None, 1));

        // It does not know that way, or any.
        let (mut k, f) = keyboard(0x1b89, &[(1, 4), (3, 1)]);
        f.0.borrow_mut().refused = vec![COLORS];
        k.write("effect", &red).unwrap();
        assert_eq!((shown(&f).len(), f.0.borrow().open), (468, Some(PLANES)));
        let (mut k, f) = keyboard(0x1bfe, &[(1, 4), (3, 1)]);
        f.0.borrow_mut().refused = vec![COLORS, PLANES];
        assert!(k.write("effect", &red).is_err() && f.0.borrow().properties[&3] == 1);

        // A single color.
        let (mut k, f) = keyboard(0x1b83, &[(1, 4), (3, 1)]);
        k.write("effect", &json!({"effect": "static", "colors": []})).unwrap();
        assert_eq!((shown(&f), f.0.borrow().open), (vec![255; 123], Some(LEVELS)));
    }

    #[test]
    fn its_lights_are_kept() {
        let (mut k, f) = keyboard(0x1ba0, &[(1, 4), (3, 1)]);
        let late = |k: &mut Bragi<Fake>| {
            k.beat = Instant::now().checked_sub(BEAT).unwrap();
            k.reconnected()
        };
        assert!(!late(&mut k));
        k.write("effect", &json!({"effect": "off"})).unwrap();
        assert!(!late(&mut k) && !k.reconnected());
        f.0.borrow_mut().off = true;
        assert!(!late(&mut k) && !late(&mut k));
        f.0.borrow_mut().off = false;
        assert!(late(&mut k) && !late(&mut k));
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut keyboard(0x1ba0, &[(1, 4), (3, 1), (0x44, 3), (0x45, 0), (0x4a, 1)]).0, &[]);
        crate::fuzz::contract(&mut keyboard(0x1bb6, &[(1, 4), (2, 1000), (0x0f, 854), (0x10, 1), (0x45, 0), (0x4a, 1)]).0, &[]);
    }
}
