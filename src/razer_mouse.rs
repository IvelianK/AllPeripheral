// SPDX-FileCopyrightText: 2015 Terri Cain and OpenRazer contributors
// SPDX-FileCopyrightText: 2024 geezmolycos
// SPDX-FileCopyrightText: 2026 Rz3 contributors
// SPDX-FileCopyrightText: 2026 RazerMac contributors
// SPDX-FileCopyrightText: 2026 edualb, opdude and DIRT8IKE (OpenRazer pull requests 2904, 2956 and 2959)
// SPDX-FileCopyrightText: 2026 MatthewSaintbull
// SPDX-FileCopyrightText: 2026 DhanwanthParameswar
// SPDX-FileCopyrightText: 2026 Brian Floersch and OpenSnek contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT AND Apache-2.0
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Razer mice. Protocol per OpenRazer (GPL-2.0-or-later); onboard profiles and wheel levels per rz3, lift-off per freenapse, razerqdhid and RazerMac, and Basilisk V4 Pro per basilisk-v4-pro-macos (all MIT).

use crate::{device::*, keyboards::Port, mice, macros::Macro, razer, razer_buttons, razer_macros, razer_mice::MODELS};
use hidapi::{DeviceInfo, HidApi};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Transaction ids depend on the model; 0 means it lacks that feature.
pub struct Model {
    pub pid: u16,
    pub name: &'static str,
    pub tid: u8,
    pub poll_tid: u8,
    /// Uses the polling command that goes up to 8000 Hz.
    pub fast: bool,
    /// Empty if it cannot be changed.
    pub rates: &'static [u16],
    /// 0 if it cannot be changed.
    pub max_dpi: u16,
    pub battery: u8,
    pub idle: u8,
    /// Interface the commands go to.
    pub iface: i32,
    pub stages: u8,
    pub low: u8,
    /// Wheel with free spin, acceleration and automatic switching.
    pub wheel: bool,
    pub dock: u8,
    pub dock_bright: u8,
    /// Function of the receiver's indicator light, and of the three lights on those that have three.
    pub led_mode: u8,
    pub led_modes: u8,
    pub lights: &'static [Light],
}

pub struct Light {
    pub led: u8,
    /// Commands, and read and write transactions.
    pub bright: Option<(Fam, u8, u8)>,
    pub fx: &'static [(Fx, Fam, u8)],
}

/// Lighting command set.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fam {
    /// 03 00, 03 01 and 03 02, per zone.
    Led,
    /// 03 0A, for the whole mouse.
    Std,
    /// 03 0D.
    Mouse,
    /// 0F 02.
    Ext,
    /// 0F 02 without zone and static color per frame.
    Trinity,
    Mobile,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fx {
    Off,
    On,
    /// Steady on, no color choice.
    OnFixed,
    Static,
    Spectrum,
    Wave,
    Reactive,
    Breath,
    /// Breathing with no color choice.
    BreathOn,
    Blink,
}
use Fx::*;

fn find(pid: u16) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.pid == pid)
}

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let port = (d.interface_number(), d.usage_page(), d.usage());
    let ours = d.vendor_id() == 0x1532 && find(d.product_id()).is_some_and(|m| port == usage(m));
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

/// Interface per OpenRazer; usage page of interface 3 per OpenRGB.
fn usage(m: &Model) -> (i32, u16, u16) {
    if m.iface == 3 { (3, 0x0c, 1) } else { (m.iface, 1, 2) }
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = find(d.product_id()).ok_or(Error::Offline)?;
    let hid = crate::device::open(api, d).map_err(|e| Error::Io(e.to_string()))?;
    Ok(vec![Box::new(Mouse { hid: Box::new(hid), model, macros: BTreeMap::new() })])
}

#[cfg(test)]
pub fn fake(i: usize, hid: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Mouse { hid: Box::new(hid), model: &MODELS[i], macros: BTreeMap::new() })
}

#[cfg(test)]
pub fn offers(m: &Model) -> Vec<&'static str> {
    let extra = [
        (m.idle != 0, "sleep"), (m.battery != 0, "battery"), (m.low != 0, "low_battery"), (m.wheel, "wheel"), (m.tid == 0x1f, "profile buttons macros"), (m.lift().is_some(), "lod"),
        (!m.lights.is_empty() || m.dock != 0 || m.dock_bright != 0 || m.led_mode != 0 || m.led_modes != 0, "light"),
    ];
    [(m.max_dpi != 0, "dpi"), (!m.rates.is_empty(), "rate")].into_iter().chain(extra).filter(|e| e.0).map(|e| e.1).collect()
}

struct Mouse {
    hid: Box<dyn Port>,
    model: &'static Model,
    macros: BTreeMap<u8, Macro>,
}

/// How the sensor takes its lift-off distance.
#[derive(Clone, Copy, PartialEq)]
enum Lift {
    /// The same for lifting and landing. The byte comes before it, and depends on the model.
    Plain(u8),
    /// The same for both, or one of three fixed pairs.
    Pairs,
    /// Also one for each, which can be read back.
    Split,
}

impl Model {
    /// Mice up to 2013 take the DPI in one byte, 255 being 6750.
    fn dpi_in_a_byte(&self) -> bool {
        matches!(self.pid, 0x0015 | 0x001f | 0x0020 | 0x002e | 0x0036..=0x0038 | 0x0041)
    }
    fn basilisk_v4_pro(&self) -> bool {
        matches!(self.pid, 0x00e2 | 0x00e3)
    }
    /// The Basilisk V4 Pro and the Naga V3 Pro set the wheel mode with another command.
    fn haptic(&self) -> bool {
        self.basilisk_v4_pro() || matches!(self.pid, 0x00e7 | 0x00e8)
    }
    /// The Naga V2 Pro has a list of wheel feels to go through instead of modes.
    fn feels(&self) -> bool {
        matches!(self.pid, 0x00a7 | 0x00a8)
    }
    /// The Basilisk V4 HyperSpeed only knows the polling rate of each onboard profile.
    fn rate_by_profile(&self) -> bool {
        matches!(self.pid, 0x00ea | 0x00eb)
    }
    fn wheel_settings(&self) -> impl Iterator<Item = (&'static str, u8)> {
        let (wheel, feels) = (self.wheel, self.feels());
        WHEEL.into_iter().filter(move |(id, _)| wheel && (!feels || *id == "wheel_accel"))
    }
    /// Basilisk V3 Pro 35K, the one rz3 was tested on.
    fn basilisk_35k(&self) -> bool {
        matches!(self.pid, 0x00cc | 0x00cd | 0x00d6 | 0x00d7)
    }
    /// Command and size.
    fn wheel_order(&self, id: &str, cmd: u8) -> (u8, u8) {
        match id {
            "wheel_mode" if self.haptic() => (0x30, 2),
            "wheel_smart" if self.haptic() => (cmd, 0x50),
            _ => (cmd, 2),
        }
    }
    fn fine_notches(&self) -> bool {
        self.haptic() || self.basilisk_35k()
    }
    fn wheel_levels(&self) -> impl Iterator<Item = (&'static str, u8)> {
        let (all, smart) = (self.basilisk_v4_pro() || self.basilisk_35k(), self.pid == 0x00cb);
        LEVELS.into_iter().filter(move |(id, _)| all || smart && *id == "wheel_smart_level")
    }
    fn lift(&self) -> Option<Lift> {
        match self.pid {
            0x0099 => Some(Lift::Pairs),
            0x00c0 | 0x00c1 => Some(Lift::Plain(0)),
            0x00be | 0x00bf => Some(Lift::Split),
            0x00e2 | 0x00e3 => Some(Lift::Plain(1)),
            _ => None,
        }
    }
    /// The Naga V2 HyperSpeed takes what is sent with another number too, but does not use it until it is turned off and on.
    fn button_tid(&self, class: u8, cmd: u8, args: &[u8]) -> u8 {
        const SIDE: [u8; 12] = [7, 0x1c, 0x1d, 0x1e, 0, 1, 2, 3, 8, 4, 5, 6];
        match args {
            [_, id @ 0x40..=0x4b, ..] if self.pid == 0x00b4 && (class, cmd) == (2, 0x0c) => SIDE[*id as usize - 0x40],
            _ => 0x1f,
        }
    }
    fn rotates(&self) -> bool {
        matches!(self.pid, 0x00be..=0x00c1)
    }
    /// Models whose effects have been read back.
    fn tells_effect(&self) -> bool {
        self.fine_notches() || matches!(self.pid, 0x0085 | 0x00a7 | 0x00a8 | 0x00c7 | 0x00c8 | 0x00ea | 0x00eb)
    }
    /// The receiver of the DeathAdder V4 Pro.
    fn dome(&self) -> bool {
        self.pid == 0x00bf
    }
}

fn rate_code(hz: u16, fast: bool) -> u8 {
    (if fast { 8000 } else { 1000 } / hz) as u8
}

/// Transaction, class, command and full data.
type Order = (u8, u8, u8, Vec<u8>);

fn fx_opt(fx: Fx, fam: Fam) -> EffectOpt {
    let (value, label, colors) = match fx {
        Off => ("off", "Off", 0),
        On | OnFixed => ("on", "On", 0),
        Static => ("static", "Static", 1),
        Spectrum => ("spectrum", "Spectrum", 0),
        Wave => ("wave", "Wave", 0),
        Reactive => ("reactive", "Reactive", 1),
        Breath => ("breathing", "Breathing", if fam == Fam::Led { 1 } else { 2 }),
        BreathOn => ("breathing", "Breathing", 0),
        Blink => ("blink", "Blink", 1),
    };
    EffectOpt { value, label, colors, speed: fx == Reactive, direction: fx == Wave, keys: false, exact: false }
}

fn effect(l: &Light, v: &Value) -> Result<Vec<Order>> {
    let Some((fx, fam, tid)) = l.fx.iter().copied().find(|(fx, fam, _)| v["effect"] == fx_opt(*fx, *fam).value) else { return invalid("unknown effect") };
    let o = fx_opt(fx, fam);
    let colors = match &v["colors"] {
        Value::Null => &[][..],
        Value::Array(a) => a,
        _ => return invalid("expected a list of colors"),
    };
    if colors.len() > o.colors as usize || (o.colors == 1 && colors.is_empty()) {
        return invalid("wrong number of colors");
    }
    let rgb = colors.iter().map(color).collect::<Result<Vec<_>>>()?.concat();
    let n = colors.len() as u8;
    let speed = if o.speed { number(v.get("speed").unwrap_or(&json!(2)), 1.0, 4.0)? as u8 } else { 0 };
    let dir = if o.direction { number(v.get("direction").unwrap_or(&json!(1)), 1.0, 2.0)? as u8 } else { 0 };
    let led = l.led;
    // Whatever is missing up to the command size is zeros.
    let one = |class, id, size, head: &[u8]| {
        let mut a = [head, &rgb].concat();
        a.resize(size, 0);
        vec![(tid, class, id, a)]
    };
    let unknown = || invalid("unknown effect");
    Ok(match fam {
        Fam::Led => {
            let state = |on| (tid, 3, 0, vec![1, led, on]);
            let code = match fx {
                Off => return Ok(vec![state(0)]),
                On => return Ok(vec![state(1)]),
                Static | OnFixed => 0,
                Blink => 1,
                Breath | BreathOn => 2,
                Spectrum => 4,
                _ => return unknown(),
            };
            let mut out = vec![state(1)];
            if n > 0 {
                out.push((tid, 3, 1, [&[1, led][..], &rgb].concat()));
            }
            out.push((tid, 3, 2, vec![1, led, code]));
            out
        }
        Fam::Std => match fx {
            Off => one(3, 0x0a, 1, &[0]),
            Static => one(3, 0x0a, 4, &[6]),
            Spectrum => one(3, 0x0a, 1, &[4]),
            Wave => one(3, 0x0a, 2, &[1, dir]),
            Reactive => one(3, 0x0a, 5, &[2, speed]),
            Breath => one(3, 0x0a, 8, &[3, if n == 0 { 3 } else { n }]),
            _ => return unknown(),
        },
        Fam::Mouse => {
            // With this family, whatever affects the whole mouse goes to the backlight.
            let led = if led == 0 { 5 } else { led };
            match fx {
                Off => one(3, 0x0d, 3, &[1, led, 0]),
                Static => one(3, 0x0d, 6, &[1, led, 6]),
                Spectrum => one(3, 0x0d, 3, &[1, led, 4]),
                Reactive => one(3, 0x0d, 7, &[1, led, 2, speed]),
                Breath => one(3, 0x0d, 10, &[1, led, 3, if n == 0 { 3 } else { n }]),
                _ => return unknown(),
            }
        }
        Fam::Trinity | Fam::Mobile if fx == Static => {
            let zones = if fam == Fam::Trinity { 3 } else { 2 };
            vec![(tid, 0x0f, 2, vec![0, 0, 8, 0, 0, 0]), (tid, 0x0f, 3, [&[0, 0, 0, 0, zones - 1][..], &rgb.repeat(zones as usize)].concat())]
        }
        Fam::Ext | Fam::Trinity | Fam::Mobile => {
            let store = (fam == Fam::Ext) as u8;
            match fx {
                Off => one(0x0f, 2, 6, &[store, led, 0]),
                Static => one(0x0f, 2, 9, &[store, led, 1, 0, 0, 1]),
                Spectrum => one(0x0f, 2, 6, &[store, led, 3]),
                Wave => one(0x0f, 2, 6, &[store, led, 4, dir, 0x28]),
                Reactive => one(0x0f, 2, 9, &[store, led, 5, 0, speed, 1]),
                Breath => one(0x0f, 2, 6 + 3 * n as usize, &[store, led, 2, n, 0, n]),
                _ => return unknown(),
            }
        }
    })
}

/// Ids and name of each zone.
fn zone(led: u8) -> (&'static str, &'static str, &'static str, &'static str) {
    match led {
        1 => ("light_wheel", "bright_wheel", "Wheel effect", "Wheel brightness"),
        4 => ("light_logo", "bright_logo", "Logo effect", "Logo brightness"),
        5 => ("light_back", "bright_back", "Backlight effect", "Backlight brightness"),
        0x0a => ("light_strip", "bright_strip", "Side strip effect", "Side strip brightness"),
        0x10 => ("light_right", "bright_right", "Right side effect", "Right side brightness"),
        0x11 => ("light_left", "bright_left", "Left side effect", "Left side brightness"),
        _ => ("light_all", "bright_all", "Effect", "Brightness"),
    }
}

const STAGES: [&str; 5] = ["dpi_1", "dpi_2", "dpi_3", "dpi_4", "dpi_5"];

/// DPI stages. The device stores and receives them all together.
#[derive(Clone, PartialEq, Debug)]
struct Stages {
    /// The first one is 1.
    active: u8,
    dpi: Vec<(u16, u16)>,
}

impl Stages {
    /// Memory, active stage, number of stages and seven bytes per stage.
    fn parse(r: &[u8]) -> Option<Self> {
        let n = r[2] as usize;
        let dpi: Vec<_> = r[3..].as_chunks::<7>().0.iter().take(n).map(|c| (u16::from_be_bytes([c[1], c[2]]), u16::from_be_bytes([c[3], c[4]]))).collect();
        let ok = (1..=STAGES.len()).contains(&n) && (1..=n).contains(&(r[1] as usize)) && dpi.iter().all(|(x, y)| *x >= 100 && *y >= 100);
        ok.then_some(Stages { active: r[1], dpi })
    }

    fn encode(&self, slot: u8) -> Vec<u8> {
        let mut b = vec![slot, self.active, self.dpi.len() as u8];
        for (i, (x, y)) in self.dpi.iter().enumerate() {
            b.push(i as u8);
            b.extend(x.to_be_bytes());
            b.extend(y.to_be_bytes());
            b.extend([0, 0]);
        }
        b.resize(0x26, 0);
        b
    }

    fn change(&mut self, id: &str, v: &Value, max: u16) -> Result<()> {
        let n = self.dpi.len();
        let whole = |hi: usize| v.as_u64().filter(|k| (1..=hi as u64).contains(k)).map(|k| k as usize).ok_or(Error::Invalid("unknown stage".into()));
        match (id, STAGES.iter().take(n).position(|s| *s == id)) {
            ("dpi_stage", _) => self.active = whole(n)? as u8,
            ("dpi_count", _) => {
                let k = whole(STAGES.len())?;
                self.dpi.resize(k, self.dpi[n - 1]);
                self.active = self.active.min(k as u8);
            }
            (_, Some(i)) => {
                let ((x, y), new) = (self.dpi[i], dpi(v, max)?);
                self.dpi[i] = (new, mice::vertical(x, y, new));
            }
            _ => return invalid("unknown setting"),
        }
        Ok(())
    }
}

fn dpi(v: &Value, max: u16) -> Result<u16> {
    let n = number(v, 100.0, max as f64)?;
    if n.fract() != 0.0 { invalid("DPI must be a whole number") } else { Ok(n as u16) }
}

const WHEEL: [(&str, u8); 3] = [("wheel_mode", 0x14), ("wheel_accel", 0x16), ("wheel_smart", 0x17)];
const LEVELS: [(&str, u8); 2] = [("wheel_accel_level", 0x22), ("wheel_smart_level", 0x23)];
/// Class and sensor number that every sensor command carries.
const SENSOR: [u8; 2] = [0, 4];
/// Sensor modes: one distance, or one for lifting and another for landing. The rest use a surface calibration.
const SMART: u8 = 1;
const PAIRS: u8 = 2;
const SPLIT: u8 = 4;
/// Wheel feel drawn by the user.
const CUSTOM: u8 = 6;
const LEDS: [&str; 3] = ["dongle_led_1", "dongle_led_2", "dongle_led_3"];

impl Mouse {
    fn send(&self, orders: Vec<Order>) -> Result<()> {
        for (tid, class, id, args) in orders {
            self.ask(tid, class, id, args.len() as u8, &args)?;
        }
        Ok(())
    }

    /// Where what the mouse stores goes: the onboard profile in use.
    fn slot(&self) -> Result<u8> {
        if self.model.tid != 0x1f {
            return Ok(1);
        }
        razer_buttons::slot(&|c, n, a| self.ask(0x1f, c, n, a.len() as u8, a))
    }

    /// The onboard profiles that exist.
    fn profiles(&self) -> Vec<u8> {
        let r = if self.model.tid == 0x1f { self.ask(0x1f, 5, 0x81, 80, &[]).unwrap_or_default() } else { vec![] };
        let mut ids: Vec<u8> = r.into_iter().skip(1).take_while(|id| *id != 0).collect();
        ids.sort();
        ids.dedup();
        if ids.iter().all(|id| *id <= 5) { ids } else { vec![] }
    }

    fn stages(&self, slot: u8) -> Result<Stages> {
        let r = self.ask(self.model.stages, 4, 0x86, 0x26, &[slot])?;
        Stages::parse(&r).ok_or(Error::Rejected("unreadable DPI stages".into()))
    }

    /// A failure in these settings must not hide the rest.
    fn extras(&self, slot: u8, out: &mut Vec<Setting>) {
        let m = self.model;
        let mut s = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        let list = |a: &[(u8, &str)]| Kind::Choice { options: a.iter().map(|(v, l)| opt(*v, *l)).collect() };
        if m.stages != 0
            && let Ok(st) = self.stages(slot)
        {
            let nth = |n| Kind::Choice { options: (1..=n).map(|i| opt(i, format!("{i}"))).collect() };
            s("dpi_count", "DPI stages", "Number of stages", nth(STAGES.len()), json!(st.dpi.len()), "");
            for (i, (x, _)) in st.dpi.iter().enumerate() {
                s(STAGES[i], "DPI stages", &format!("Stage {}", i + 1), Kind::Range { min: 100.0, max: m.max_dpi as f64, step: 50.0, unit: "" }, json!(x), "");
            }
            s("dpi_stage", "DPI stages", "Active stage", nth(st.dpi.len()), json!(st.active), "");
        }
        for (id, cmd) in m.wheel_settings() {
            let (cmd, size) = m.wheel_order(id, cmd);
            let Ok(r) = self.ask(0x1f, 2, cmd | 0x80, size, &[1]) else { continue };
            let modes = &[(0, "Notched"), (1, "Free spin"), (2, "Fine notches")][..if m.fine_notches() { 3 } else { 2 }];
            match id {
                "wheel_mode" => s(id, "Wheel", "Mode", list(modes), json!(r[1]), ""),
                "wheel_accel" => s(id, "Wheel", "Acceleration", Kind::Toggle, json!(r[1] != 0), ""),
                _ => s(id, "Wheel", "Automatic mode switching", Kind::Toggle, json!(r[1] != 0), "Switches to free spin when the wheel is spun fast."),
            }
        }
        if m.feels()
            && let Ok((at, ids)) = self.feels()
        {
            let all = [(1, "Standard"), (2, "Distinct"), (3, "Precise"), (4, "Adaptive"), (5, "Smooth"), (CUSTOM, "Custom")];
            // The custom one is drawn in Synapse; without it there would be nothing to turn on.
            let known: Vec<_> = all.into_iter().filter(|(id, _)| *id != CUSTOM || ids.contains(id)).collect();
            s("wheel_feel", "Wheel", "Feel", list(&known), json!(ids[at]), "Choosing one also adds it to those the mouse button goes through.");
        }
        for (id, cmd) in m.wheel_levels() {
            let Ok(r) = self.ask(0x1f, 2, cmd | 0x80, 2, &[1]) else { continue };
            let label = if id == "wheel_accel_level" { "Acceleration strength" } else { "Speed that switches the mode" };
            s(id, "Wheel", label, Kind::Range { min: 0.0, max: 4.0, step: 1.0, unit: "" }, json!(r[1]), "");
        }
        if let Some(kind) = m.lift()
            && let Ok((mode, height, split)) = self.lifted()
        {
            let mut options = vec![(0, "1 mm"), (1, "2 mm"), (2, "3 mm")];
            if m.haptic() {
                options = vec![(0, "Low"), (1, "Medium"), (2, "High")];
            }
            match kind {
                Lift::Split => options.push((3, "Separate for lifting and landing")),
                Lift::Pairs => options.extend([(4, "1 mm lifting, 2 mm landing"), (5, "1 mm lifting, 3 mm landing"), (6, "2 mm lifting, 3 mm landing")]),
                Lift::Plain(_) => {}
            }
            let now = match mode {
                SMART if height < 3 => json!(height),
                PAIRS if kind == Lift::Pairs && height < 3 => json!(4 + height),
                SPLIT if kind == Lift::Split => json!(3),
                _ => Value::Null,
            };
            // Without knowing the two distances it could not be left as it was.
            if !now.is_null() {
                s("lod", "Performance", "Lift-off distance", list(&options), now, "");
            }
            if let (SPLIT, Some([lift, land])) = (mode, split) {
                let level = |min: u8, max: u8| Kind::Range { min: min as f64, max: max as f64, step: 1.0, unit: "" };
                s("lift", "Performance", "Lifting distance level", level(land + 1, 26), json!(lift), "Always above the landing one.");
                s("landing", "Performance", "Landing distance level", level(1, lift - 1), json!(land), "Always below the lifting one.");
            }
        }
        if m.rotates()
            && let Ok(r) = self.ask(0x1f, 0x0b, 0x94, 3, &[1])
            && (-30..=30).contains(&(r[2] as i8))
        {
            s("rotation", "Performance", "Sensor rotation", Kind::Range { min: -30.0, max: 30.0, step: 1.0, unit: "°" }, json!(if r[1] != 0 { r[2] as i8 } else { 0 }), "Makes up for holding the mouse at an angle.");
        }
        if m.basilisk_35k()
            && let Ok(r) = self.ask(0x1f, 7, 0x82, 1, &[])
            && r[0] <= 100
        {
            s("bright_battery", "Lighting", "Maximum brightness on battery", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, json!(r[0]), "");
        }
        if m.low != 0
            && let Ok(r) = self.ask(m.low, 7, 0x81, 1, &[])
        {
            s("low_battery", "Power", "Low battery warning at", Kind::Range { min: 5.0, max: 25.0, step: 1.0, unit: "%" }, json!((r[0] as f64 / 2.55).round()), "");
        }
        for l in m.lights {
            let (light, bright, effect, brightness) = zone(l.led);
            if let Some((fam, tid, _)) = l.bright {
                let b = self.ask(tid, if fam == Fam::Ext { 0x0f } else { 3 }, if fam == Fam::Ext { 0x84 } else { 0x83 }, 3, &[if fam == Fam::Ext { slot } else { 1 }, l.led]).ok();
                let value = b.map_or(Value::Null, |r| json!((r[2] as f64 / 2.55).round()));
                s(bright, "Lighting", brightness, Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, value, "");
            }
            let options: Vec<_> = l.fx.iter().map(|(fx, fam, _)| fx_opt(*fx, *fam)).collect();
            // The whole mouse at once can be written, not read.
            let now = if m.tells_effect() && l.led != 0 { self.ask(0x1f, 0x0f, 0x82, 0x0c, &[slot, l.led]).map_or(Value::Null, |r| effect_now(&r, l.led)) } else { Value::Null };
            let now = if options.iter().any(|o| now["effect"] == o.value) { now } else { Value::Null };
            let help = if now.is_null() { "The mouse does not allow reading its current effect." } else { "" };
            s(light, "Lighting", effect, Kind::Effect { options, keys: vec![] }, now, help);
        }
        if m.dock_bright != 0
            && let Ok(r) = self.ask(m.dock_bright, 7, 0x82, 1, &[])
        {
            s("dock_bright", "Charging dock", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, json!((r[0] as f64 / 2.55).round()), "");
        }
        if m.dock != 0 {
            let options = vec![EffectOpt { value: "mouse", label: "Same effect as the mouse", ..Default::default() }, EffectOpt { value: "static", label: "Static", colors: 1, ..Default::default() }];
            s("dock_light", "Charging dock", "Light while charging", Kind::Effect { options, keys: vec![] }, Value::Null, "The dock does not allow reading its current effect.");
        }
        if m.led_mode != 0
            && let Ok(r) = self.ask(m.led_mode, 7, 0x90, 1, &[])
        {
            s("dongle_led", "Receiver", "Indicator light", list(&[(1, "Connection"), (2, "Battery level"), (3, "Low battery only")]), json!(r[0]), "");
        }
        if m.led_modes != 0
            && let Ok(r) = self.ask(m.led_modes, 7, 0x95, 3, &[])
        {
            let modes = [(0, "Off"), (1, "Battery level"), (2, "Connection"), (3, "Polling rate"), (4, "DPI")];
            for (i, id) in LEDS.into_iter().enumerate() {
                s(id, "Receiver", &format!("Indicator light {}", i + 1), list(&modes), json!(r[i]), "");
            }
        }
        if m.dome()
            && let Ok(r) = self.ask(0x1f, 7, 0x96, 1, &[])
            && r[0] <= 4
        {
            s("dongle_bright", "Receiver", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 25.0, unit: "%" }, json!(r[0] as u16 * 25), "");
        }
    }

    /// Position of the wheel feel in use, and those the mouse goes through.
    fn feels(&self) -> Result<(usize, Vec<u8>)> {
        let r = self.ask(0x1f, 0x15, 0x87, 9, &[1])?;
        let ids: Vec<u8> = r[3..].iter().take(r[2] as usize).map(|id| id & 0x7f).collect();
        let ok = (1..=6).contains(&r[2]) && (1..=r[2]).contains(&r[1]) && ids.iter().enumerate().all(|(i, id)| (1..=CUSTOM).contains(id) && !ids[..i].contains(id));
        if ok { Ok((r[1] as usize - 1, ids)) } else { Err(Error::Rejected("the settings block does not have the expected format".into())) }
    }

    /// Mode, height and, when they are in use and the model tells them, the lifting and landing levels.
    fn lifted(&self) -> Result<(u8, u8, Option<[u8; 2]>)> {
        let r = self.ask(0x1f, 0x0b, 0x8b, 4, &SENSOR)?;
        if r[..2] != SENSOR {
            return Err(Error::Rejected("the settings block does not have the expected format".into()));
        }
        if r[2] != SPLIT || self.model.lift() != Some(Lift::Split) {
            return Ok((r[2], r[3], None));
        }
        let c = self.ask(0x1f, 0x0b, 0x85, 0x0b, &SENSOR)?;
        let levels = [c[3].saturating_add(1), c[4].saturating_add(1)];
        let ok = c[..2] == SENSOR && c[2] >= 2 && levels[0] <= 26 && levels[1] < levels[0];
        if ok { Ok((r[2], r[3], Some(levels))) } else { Err(Error::Rejected("the settings block does not have the expected format".into())) }
    }

    fn write_lift(&self, kind: Lift, id: &str, v: &Value) -> Result<()> {
        let order = |cmd, size, args: &[u8]| self.ask(0x1f, 0x0b, cmd, size, &[&SENSOR, args].concat());
        // Repeating the mode it already has is applied but answered with a failure: reading it back tells.
        let mode = |args: &[u8]| match order(0x0b, 4, args) {
            Err(Error::Rejected(e)) if e == "Failed(3)" => Ok(()),
            r => r.map(drop),
        };
        let levels = |[lift, land]: [u8; 2]| order(5, 0x0b, &[lift - 1, land - 1]).map(drop);
        if id == "lod" {
            return match (v.as_u64(), kind) {
                (Some(n @ 0..=2), _) => {
                    order(3, 3, &[if let Lift::Plain(state) = kind { state } else { 0 }])?;
                    mode(&[SMART, n as u8])
                }
                (Some(n @ 4..=6), Lift::Pairs) => {
                    order(3, 3, &[0])?;
                    mode(&[PAIRS, n as u8 - 4])
                }
                (Some(3), Lift::Split) => {
                    order(3, 3, &[1])?;
                    mode(&[SPLIT, 0])?;
                    // Synapse's own, for a mouse that never had any.
                    if self.lifted().is_err() { levels([13, 12]) } else { Ok(()) }
                }
                _ => invalid("unknown lift-off distance"),
            };
        }
        let Some([lift, land]) = self.lifted()?.2 else { return invalid("choose separate distances first") };
        let new = |min: u8, max: u8| {
            let n = number(v, min as f64, max as f64)?;
            if n.fract() == 0.0 { Ok(n as u8) } else { invalid("expected a whole number") }
        };
        levels(if id == "lift" { [new(land + 1, 26)?, land] } else { [lift, new(1, lift - 1)?] })
    }

    fn write_extra(&self, id: &str, v: &Value) -> Result<()> {
        let m = self.model;
        let pick = |max: u64| v.as_u64().filter(|n| *n <= max).map(|n| n as u8).ok_or(Error::Invalid("unknown option".into()));
        let level = || Ok::<_, Error>((number(v, 0.0, 100.0)? * 2.55).round() as u8);
        if let Some((_, cmd)) = m.wheel_settings().find(|w| w.0 == id) {
            let n = if id == "wheel_mode" { pick(1 + m.fine_notches() as u64)? } else { v.as_bool().ok_or(Error::Invalid("expected true or false".into()))? as u8 };
            let (cmd, size) = m.wheel_order(id, cmd);
            return self.ask(0x1f, 2, cmd, size, &[1, n]).map(drop);
        }
        if let Some((_, cmd)) = m.wheel_levels().find(|w| w.0 == id) {
            return self.send(vec![(0x1f, 2, cmd, vec![1, pick(4)?])]);
        }
        if let Some(l) = m.lights.iter().find(|l| zone(l.led).0 == id) {
            let mut orders = effect(l, v)?;
            let slot = self.slot()?;
            // Zero there is not a profile.
            orders.iter_mut().filter(|o| o.1 == 0x0f && o.2 == 2 && o.3[0] == 1).for_each(|o| o.3[0] = slot);
            return self.send(orders);
        }
        if let Some((l, (fam, _, tid))) = m.lights.iter().find_map(|l| l.bright.filter(|_| zone(l.led).1 == id).map(|b| (l, b))) {
            let (level, (class, cmd)) = (level()?, if fam == Fam::Ext { (0x0f, 4) } else { (3, 3) });
            return self.send(vec![(tid, class, cmd, vec![if fam == Fam::Ext { self.slot()? } else { 1 }, l.led, level])]);
        }
        match id {
            _ if m.stages != 0 && (id == "dpi_count" || id == "dpi_stage" || STAGES.contains(&id)) => {
                let slot = self.slot()?;
                let mut st = self.stages(slot)?;
                st.change(id, v, m.max_dpi)?;
                self.send(vec![(m.stages, 4, 6, st.encode(slot))])
            }
            "wheel_feel" if m.feels() => {
                let (_, mut ids) = self.feels()?;
                let id = pick(CUSTOM as u64)?;
                if let Some(at) = ids.iter().position(|i| *i == id) {
                    return self.send(vec![(0x1f, 0x15, 0, vec![1, at as u8 + 1])]);
                }
                if id == 0 || id == CUSTOM {
                    return invalid("unknown option");
                }
                ids.push(id);
                ids.sort();
                let at = ids.iter().position(|i| *i == id).unwrap_or(0) as u8 + 1;
                let mut args = vec![1, at, ids.len() as u8];
                args.extend(ids.iter().map(|id| 0x80 | id));
                args.resize(9, 0);
                self.send(vec![(0x1f, 0x15, 7, args)])
            }
            "lod" | "lift" | "landing" => match m.lift() {
                Some(kind) => self.write_lift(kind, id, v),
                None => invalid("unknown setting"),
            },
            "rotation" if m.rotates() => {
                let n = number(v, -30.0, 30.0)?;
                if n.fract() != 0.0 {
                    return invalid("expected a whole number");
                }
                self.send(vec![(0x1f, 0x0b, 0x14, vec![1, (n != 0.0) as u8, n as i8 as u8])])
            }
            "bright_battery" if m.basilisk_35k() => self.send(vec![(0x1f, 7, 2, vec![number(v, 0.0, 100.0)?.round() as u8])]),
            "dongle_bright" if m.dome() => self.send(vec![(0x1f, 7, 0x16, vec![(number(v, 0.0, 100.0)? / 25.0).round() as u8])]),
            "low_battery" if m.low != 0 => self.send(vec![(m.low, 7, 1, vec![low_raw(v)?])]),
            "dock_bright" if m.dock_bright != 0 => self.send(vec![(m.dock_bright, 7, 2, vec![level()?])]),
            "dock_light" if m.dock != 0 => self.send(dock(m.dock, v)?),
            "dongle_led" if m.led_mode != 0 => match pick(3)? {
                0 => invalid("unknown option"),
                n => self.send(vec![(m.led_mode, 7, 0x10, vec![n])]),
            },
            _ if m.led_modes != 0 && LEDS.contains(&id) => {
                let n = pick(4)?;
                let mut r = self.ask(m.led_modes, 7, 0x95, 3, &[])?[..3].to_vec();
                LEDS.iter().zip(&mut r).filter(|(l, _)| **l == id).for_each(|(_, b)| *b = n);
                self.send(vec![(m.led_modes, 7, 0x15, r)])
            }
            _ => invalid("unknown setting"),
        }
    }

    fn ask(&self, tid: u8, class: u8, id: u8, size: u8, args: &[u8]) -> Result<Vec<u8>> {
        Ok(razer::request(&*self.hid, tid, class, id, size, args)?)
    }
}

impl Driver for Mouse {
    fn id(&self) -> String {
        format!("1532-{:04x}", self.model.pid)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "mouse"
    }
    fn stored(&self, id: &str) -> bool {
        matches!(id, "profile" | "macros") || razer_buttons::ours(id)
    }
    fn reloads(&self, id: &str) -> bool {
        id == "profile"
    }
    fn per_profile(&self, id: &str) -> bool {
        id == "rate" || id.starts_with("dpi") || id.starts_with("light_") || id.starts_with("bright_") && id != "bright_battery" || razer_buttons::ours(id)
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let m = self.model;
        let s = |id, group, label: &str, kind, value, help| Setting { id, group, label: label.into(), kind, value, help };
        let dpi = match (m.max_dpi, m.dpi_in_a_byte()) {
            (0, _) => None,
            (_, true) => Some((self.ask(m.tid, 4, 0x81, 3, &[])?[0] as f64 / 255.0 * 6750.0 / 50.0).round() as u16 * 50),
            _ => {
                let r = self.ask(m.tid, 4, 0x85, 7, &[0])?;
                Some(u16::from_be_bytes([r[1], r[2]]))
            }
        };
        // The fast ones put another byte before it.
        let rate = if m.rates.is_empty() { 0 } else if m.rate_by_profile() { self.ask(m.poll_tid, 0, 0x8e, 2, &[1])?[1] } else { self.ask(m.poll_tid, 0, if m.fast { 0xc0 } else { 0x85 }, 1, &[])?[m.fast as usize] };
        let options = m.rates.iter().map(|hz| opt(*hz, format!("{hz} Hz"))).collect();
        let hz = m.rates.iter().find(|hz| rate_code(**hz, m.fast) == rate);
        // If it does not say which one it uses, the rest is still shown; what goes to a profile is not written.
        let slot = match self.slot() {
            Err(Error::Rejected(_)) => 1,
            r => r?,
        };
        let profiles = self.profiles();
        let mut out = vec![];
        if profiles.len() > 1 && profiles.contains(&slot) {
            out.push(s("profile", mice::PROFILE, "Active profile", Kind::Choice { options: profiles.iter().map(|n| opt(*n, n.to_string())).collect() }, json!(slot), mice::OF_PROFILE));
        }
        if let Some(dpi) = dpi {
            out.push(s("dpi", "Performance", "DPI", Kind::Range { min: 100.0, max: m.max_dpi as f64, step: 50.0, unit: "" }, json!(dpi), ""));
        }
        if !m.rates.is_empty() {
            out.push(s("rate", "Performance", "Polling rate", Kind::Choice { options }, json!(hz), ""));
        }
        // With the cable plugged in some models do not answer this; it must not hide the rest.
        if m.idle != 0
            && let Ok(r) = self.ask(m.idle, 7, 0x83, 2, &[])
        {
            let min = u16::from_be_bytes([r[0], r[1]]) as f64 / 60.0;
            out.push(s("idle", "Power", "Sleep when idle after", Kind::Range { min: 1.0, max: 15.0, step: 1.0, unit: "min" }, json!(min.round()), ""));
        }
        if m.battery != 0
            && let Ok(r) = self.ask(m.battery, 7, 0x80, 2, &[])
        {
            let charging = self.ask(m.battery, 7, 0x84, 2, &[]).is_ok_and(|c| c[1] == 1);
            out.push(s("battery", "Information", "Battery", Kind::Info, json!(format!("{} %{}", r[1] as u16 * 100 / 255, if charging { ", charging" } else { "" })), ""));
        }
        self.extras(slot, &mut out);
        // Only the most recent mice have it.
        if m.tid == 0x1f {
            let taken = razer_macros::read(&*self.hid, &mut self.macros);
            let list: Vec<_> = self.macros.values().cloned().collect();
            if let Ok(b) = razer_buttons::read(&|c, n, a| self.ask(0x1f, c, n, a.len() as u8, a), &list) {
                out.push(b);
                if let Ok(taken) = taken {
                    out.push(razer_macros::setting(&self.macros, taken));
                }
            }
        }
        Ok(out)
    }

    fn read_battery(&mut self, last: &[Setting]) -> Result<Option<Vec<Setting>>> {
        let m = self.model;
        if m.battery == 0 || m.max_dpi == 0 || m.dpi_in_a_byte() {
            return Ok(None);
        }
        let r = self.ask(m.tid, 4, 0x85, 7, &[0])?;
        let mut now = vec![("dpi", json!(u16::from_be_bytes([r[1], r[2]])))];
        if last.iter().any(|s| s.id == "profile") {
            now.push(("profile", json!(self.slot()?)));
        }
        let Ok(r) = self.ask(m.battery, 7, 0x80, 2, &[]) else { return Ok(None) };
        let charging = self.ask(m.battery, 7, 0x84, 2, &[]).is_ok_and(|c| c[1] == 1);
        now.push(("battery", json!(format!("{} %{}", r[1] as u16 * 100 / 255, if charging { ", charging" } else { "" }))));
        Ok(recharged(last, now))
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let m = self.model;
        match id {
            "profile" => {
                let Some(n) = self.profiles().into_iter().find(|n| *v == *n) else { return invalid("unknown profile") };
                self.ask(0x1f, 5, 4, 1, &[n])?;
            }
            "dpi" if m.max_dpi != 0 => {
                let new = dpi(v, m.max_dpi)?;
                if m.dpi_in_a_byte() {
                    let (new, r) = ((new as f64 / 6750.0 * 255.0).round() as u16, self.ask(m.tid, 4, 0x81, 3, &[])?);
                    let y = mice::vertical(r[0].into(), r[1].into(), new);
                    return self.ask(m.tid, 4, 1, 3, &[new as u8, y as u8]).map(drop);
                }
                let r = self.ask(m.tid, 4, 0x85, 7, &[0])?;
                let [a, b] = new.to_be_bytes();
                let [c, d] = mice::vertical(u16::from_be_bytes([r[1], r[2]]), u16::from_be_bytes([r[3], r[4]]), new).to_be_bytes();
                self.ask(m.tid, 4, 5, 7, &[0, a, b, c, d])?;
            }
            "rate" if !m.rates.is_empty() => {
                let Some(hz) = m.rates.iter().find(|hz| v.as_u64() == Some(**hz as u64)) else { return invalid("unsupported rate") };
                let code = rate_code(*hz, m.fast);
                if m.rate_by_profile() {
                    self.ask(m.poll_tid, 0, 0x0e, 2, &[1, code])?;
                } else if m.fast {
                    self.ask(m.poll_tid, 0, 0x40, 2, &[0, code])?;
                    self.ask(m.poll_tid, 0, 0x40, 2, &[1, code])?;
                } else {
                    self.ask(m.poll_tid, 0, 5, 1, &[code])?;
                }
            }
            "idle" if m.idle != 0 => {
                let secs = (number(v, 1.0, 15.0)?.round() * 60.0) as u16;
                self.ask(m.idle, 7, 3, 2, &secs.to_be_bytes())?;
            }
            "macros" if m.tid == 0x1f => {
                let mut known = std::mem::take(&mut self.macros);
                let slots = Some(self.profiles()).filter(|s| !s.is_empty()).unwrap_or(vec![1]);
                let used = |id| {
                    for slot in &slots {
                        if razer_buttons::plays(&|c, n, a| self.ask(0x1f, c, n, a.len() as u8, a), *slot, id)? {
                            return Ok(true);
                        }
                    }
                    Ok(false)
                };
                let r = razer_macros::write(&*self.hid, &mut known, v, &used);
                self.macros = known;
                r?
            }
            _ if m.tid == 0x1f && razer_buttons::ours(id) => razer_buttons::write(&|c, n, a| self.ask(m.button_tid(c, n, a), c, n, a.len() as u8, a), id, v)?,
            _ => return self.write_extra(id, v),
        }
        Ok(())
    }
}

/// What a zone shows, from the record it was written with. Unknown if it is not one of ours.
fn effect_now(r: &[u8], led: u8) -> Value {
    if r[1] != led {
        return Value::Null;
    }
    let colors = |n: u8| (0..n.min(2) as usize).map(|i| format!("#{:02x}{:02x}{:02x}", r[6 + 3 * i], r[7 + 3 * i], r[8 + 3 * i])).collect::<Vec<_>>();
    match (r[2], r[3]) {
        (0, _) => json!({"effect": "off", "colors": []}),
        (1, _) => json!({"effect": "static", "colors": colors(1)}),
        (2, _) => json!({"effect": "breathing", "colors": colors(r[5])}),
        (3, _) => json!({"effect": "spectrum", "colors": []}),
        (4, dir @ 1..=2) => json!({"effect": "wave", "colors": [], "direction": dir}),
        (5, _) if (1..=4).contains(&r[4]) => json!({"effect": "reactive", "colors": colors(1), "speed": r[4]}),
        _ => Value::Null,
    }
}

/// Between 0x0C and 0x3F, like OpenRazer.
fn low_raw(v: &Value) -> Result<u8> {
    Ok((number(v, 5.0, 25.0)? * 2.55).floor() as u8)
}

fn dock(tid: u8, v: &Value) -> Result<Vec<Order>> {
    match (v["effect"].as_str(), v["colors"].as_array().map_or(&[][..], |a| a)) {
        (Some("mouse"), []) => Ok(vec![(tid, 3, 0x10, vec![0])]),
        // Like OpenRazer, the first command always uses transaction FF.
        (Some("static"), [c]) => Ok(vec![(0xff, 3, 0x10, vec![1]), (tid, 3, 1, [&[0, 3][..], &color(c)?].concat())]),
        _ => invalid("unknown effect"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

    #[test]
    fn table() {
        for (i, m) in MODELS.iter().enumerate() {
            assert!(MODELS[..i].iter().all(|o| o.pid != m.pid), "{} is duplicated", m.name);
            assert!((m.max_dpi == 0 || m.max_dpi >= 100) && (m.max_dpi != 0 || !m.rates.is_empty() || !m.lights.is_empty()) && m.tid != 0 && m.poll_tid != 0, "{}", m.name);
            assert!(m.iface == 0 || m.iface == 3);
            for (i, l) in m.lights.iter().enumerate() {
                assert!(m.lights[..i].iter().all(|o| zone(o.led).0 != zone(l.led).0) && l.bright.is_none_or(|(f, ..)| matches!(f, Fam::Std | Fam::Ext)), "{}", m.name);
                // Everything offered can be sent.
                for (fx, fam, _) in l.fx {
                    let o = fx_opt(*fx, *fam);
                    let v = json!({"effect": o.value, "colors": vec!["#010203"; o.colors as usize]});
                    assert!(effect(l, &v).is_ok_and(|a| a.iter().all(|(t, .., args)| *t != 0 && args.len() <= 80)), "{} {v}", m.name);
                    assert!(effect(l, &json!({"effect": o.value, "colors": ["#010203", "#010203", "#010203"]})).is_err());
                }
            }
        }
    }

    #[test]
    fn effects() {
        let l = |led, fx, fam, tid| Light { led, bright: None, fx: Box::leak(Box::new([(fx, fam, tid)])) };
        let one = json!({"effect": "static", "colors": ["#010203"]});
        assert_eq!(effect(&l(4, Static, Fam::Led, 0x3f), &one).unwrap(), [(0x3f, 3, 0, vec![1, 4, 1]), (0x3f, 3, 1, vec![1, 4, 1, 2, 3]), (0x3f, 3, 2, vec![1, 4, 0])]);
        assert_eq!(effect(&l(5, Static, Fam::Std, 0xff), &one).unwrap(), [(0xff, 3, 0x0a, vec![6, 1, 2, 3])]);
        assert_eq!(effect(&l(1, Static, Fam::Mouse, 0x3f), &one).unwrap(), [(0x3f, 3, 0x0d, vec![1, 1, 6, 1, 2, 3])]);
        assert_eq!(effect(&l(0x10, Static, Fam::Ext, 0x1f), &one).unwrap(), [(0x1f, 0x0f, 2, vec![1, 0x10, 1, 0, 0, 1, 1, 2, 3])]);
        assert_eq!(effect(&l(0, Static, Fam::Trinity, 0x1f), &one).unwrap(), [(0x1f, 0x0f, 2, vec![0, 0, 8, 0, 0, 0]), (0x1f, 0x0f, 3, vec![0, 0, 0, 0, 2, 1, 2, 3, 1, 2, 3, 1, 2, 3])]);
        assert_eq!(effect(&l(0, Static, Fam::Mobile, 0x1f), &one).unwrap()[1].3, [0, 0, 0, 0, 1, 1, 2, 3, 1, 2, 3]);
        let breath = |c: Value| json!({"effect": "breathing", "colors": c});
        let ext = l(4, Breath, Fam::Ext, 0x1f);
        assert_eq!(effect(&ext, &breath(json!([]))).unwrap()[0].3, [1, 4, 2, 0, 0, 0]);
        assert_eq!(effect(&ext, &breath(json!(["#010203", "#040506"]))).unwrap()[0].3, [1, 4, 2, 2, 0, 2, 1, 2, 3, 4, 5, 6]);
        assert_eq!(effect(&l(5, Breath, Fam::Std, 0x3f), &breath(json!([]))).unwrap()[0].3, [3, 3, 0, 0, 0, 0, 0, 0]);
        assert_eq!(effect(&l(0, Breath, Fam::Mouse, 0x1f), &breath(json!(["#010203"]))).unwrap()[0].3, [1, 5, 3, 1, 1, 2, 3, 0, 0, 0]);
        let react = json!({"effect": "reactive", "colors": ["#010203"], "speed": 3});
        assert_eq!(effect(&l(4, Reactive, Fam::Ext, 0x1f), &react).unwrap()[0].3, [1, 4, 5, 0, 3, 1, 1, 2, 3]);
        assert_eq!(effect(&l(4, Wave, Fam::Ext, 0x1f), &json!({"effect": "wave", "direction": 2})).unwrap()[0].3, [1, 4, 4, 2, 0x28, 0]);
        for v in [json!(null), json!({"effect": "static"}), json!({"effect": "wave"})] {
            assert!(effect(&l(4, Static, Fam::Ext, 0x1f), &v).is_err(), "{v}");
        }
    }

    #[test]
    fn stages() {
        let mut r = vec![0; 80];
        r[..17].copy_from_slice(&[1, 2, 2, 1, 3, 0x20, 3, 0x20, 0, 0, 2, 7, 8, 0x0e, 0x10, 0, 0]);
        let s = Stages::parse(&r).unwrap();
        assert_eq!(s, Stages { active: 2, dpi: vec![(800, 800), (1800, 3600)] });
        let mut t = s.clone();
        t.change("dpi_1", &json!(1600), 20000).unwrap();
        assert_eq!(t.encode(1)[..17], [1, 2, 2, 0, 6, 0x40, 6, 0x40, 0, 0, 1, 7, 8, 0x0e, 0x10, 0, 0]);
        assert_eq!(t.encode(1).len(), 0x26);
        t.change("dpi_count", &json!(1), 20000).unwrap();
        assert_eq!(t, Stages { active: 1, dpi: vec![(1600, 1600)] });
        for (id, v) in [("dpi_1", json!(50)), ("dpi_1", json!(30000)), ("dpi_2", json!(800)), ("dpi_stage", json!(2)), ("dpi_count", json!(6)), ("dpi_count", json!(null))] {
            assert!(t.change(id, &v, 20000).is_err(), "{id} {v}");
        }
        for bad in [vec![0; 80], vec![0xff; 80], [vec![1, 1, 6], vec![9; 77]].concat(), [vec![1, 3, 2], vec![9; 77]].concat()] {
            assert_eq!(Stages::parse(&bad), None);
        }
    }

    #[test]
    fn battery_and_dock() {
        for p in 5..=25 {
            let raw = low_raw(&json!(p)).unwrap();
            assert!((0x0c..=0x3f).contains(&raw) && (raw as f64 / 2.55).round() == p as f64);
        }
        assert_eq!(dock(0x1f, &json!({"effect": "static", "colors": ["#010203"]})).unwrap(), [(0xff, 3, 0x10, vec![1]), (0x1f, 3, 1, vec![0, 3, 1, 2, 3])]);
        assert_eq!(dock(0xff, &json!({"effect": "mouse"})).unwrap(), [(0xff, 3, 0x10, vec![0])]);
        assert!(dock(0xff, &json!(null)).is_err());
    }

    /// Answers a request with what was last written with the same command and first `keys` bytes.
    #[derive(Default)]
    struct State {
        /// Takes any order, also those it was not told about.
        open: bool,
        /// Says zeros of what it does not know.
        blank: bool,
        regs: BTreeMap<(u8, u8, Vec<u8>), Vec<u8>>,
        reply: Vec<u8>,
        sent: Vec<(u8, u8, Vec<u8>)>,
    }

    #[derive(Clone, Default)]
    struct Sim(Rc<RefCell<State>>);

    fn keys(class: u8, cmd: u8) -> usize {
        match (class, cmd) {
            (0x15, _) => 0,
            (0x0b, 0x14) | (4, 6) | (2, 0x10..) => 1,
            (0x0f | 0x0b, _) => 2,
            _ => 0,
        }
    }

    impl Sim {
        fn set(&self, class: u8, cmd: u8, args: &[u8]) {
            let mut r = args.to_vec();
            r.resize(80, 0);
            self.0.borrow_mut().regs.insert((class, cmd, args[..keys(class, cmd)].to_vec()), r);
        }
        fn sent(&self) -> Vec<(u8, u8, Vec<u8>)> {
            std::mem::take(&mut self.0.borrow_mut().sent)
        }
    }

    impl Port for Sim {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
        fn feature(&self, data: &[u8]) -> Result<()> {
            let (size, class, cmd, args) = (data[6] as usize, data[7], data[8], &data[9..89]);
            let key = (class, cmd & 0x7f, args[..keys(class, cmd & 0x7f)].to_vec());
            let mut r = data.to_vec();
            let known = self.0.borrow().regs.get(&key).cloned();
            r[1] = match known {
                // Going back to the mode it already has.
                Some(now) if (class, cmd) == (0x0b, 0x0b) && now[..4] == args[..4] => 3,
                Some(now) => {
                    if cmd < 0x80 {
                        // It is read back with one more byte in front.
                        if (class, cmd) == (0x0b, 5) { self.set(class, cmd, &[&[0, 4, 2], &args[2..]].concat()[..80]) } else { self.set(class, cmd, args) }
                        self.0.borrow_mut().sent.push((class, cmd, args[..size].to_vec()));
                    } else {
                        r[9..89].copy_from_slice(&now);
                    }
                    2
                }
                None if self.0.borrow().open && (cmd < 0x80 || self.0.borrow().blank) => {
                    if cmd < 0x80 {
                        self.set(class, cmd, args);
                    }
                    2
                }
                None => 5,
            };
            r[89] = r[3..89].iter().fold(0, |a, b| a ^ b);
            self.0.borrow_mut().reply = r;
            Ok(())
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            buf.copy_from_slice(&self.0.borrow().reply);
            Ok(buf.len())
        }
    }

    /// Any Razer device that keeps what it is told.
    pub(crate) fn keeper() -> impl Port + 'static {
        let s = Sim::default();
        (s.0.borrow_mut().open, s.0.borrow_mut().blank) = (true, true);
        s
    }

    /// With two onboard profiles, the second in use.
    fn sim(pid: u16) -> (Sim, Box<dyn Driver>) {
        let s = Sim::default();
        s.set(4, 5, &[0, 3, 0x20, 6, 0x40]);
        s.set(0, 0x40, &[1, 8]);
        s.set(0, 5, &[1]);
        s.set(5, 4, &[2]);
        s.set(5, 1, &[5, 1, 2]);
        for slot in [1, 2] {
            s.set(4, 6, &[slot, 1, 2, 0, slot, 0x90, 6, 0x40, 0, 0, 1, 3, 0x20, 3, 0x20]);
        }
        s.set(0x0b, 3, &[0, 4]);
        s.set(0x0b, 0x0b, &[0, 4, 1, 1]);
        (s.clone(), fake(MODELS.iter().position(|m| m.pid == pid).unwrap(), s))
    }

    fn value(d: &mut Box<dyn Driver>, id: &str) -> Option<Value> {
        d.read().unwrap().into_iter().find(|s| s.id == id).map(|s| s.value)
    }

    #[test]
    fn what_is_stored_goes_to_the_profile_in_use() {
        let (s, mut d) = sim(0x00e3);
        for slot in [1, 2] {
            s.set(0x0f, 4, &[slot, 4, 0xff]);
            s.set(0x0f, 2, &[slot, 4, 2, 2, 0, slot, 1, 2, 3, 4, 5, 6]);
        }
        assert_eq!(value(&mut d, "profile"), Some(json!(2)));
        assert_eq!(value(&mut d, "dpi_1"), Some(json!(0x290)));
        assert_eq!(value(&mut d, "light_logo"), Some(json!({"effect": "breathing", "colors": ["#010203", "#040506"]})));
        d.write("dpi_1", &json!(800)).unwrap();
        d.write("bright_logo", &json!(0)).unwrap();
        d.write("light_logo", &json!({"effect": "off", "colors": []})).unwrap();
        assert!(s.sent().iter().all(|o| o.2[0] == 2));
        assert_eq!(value(&mut d, "light_logo"), Some(json!({"effect": "off", "colors": []})));
        // An effect that is not offered is left as unknown.
        s.set(0x0f, 2, &[2, 4, 8]);
        assert_eq!(value(&mut d, "light_logo"), Some(json!(null)));
        d.write("profile", &json!(1)).unwrap();
        assert_eq!((s.sent(), value(&mut d, "dpi_1")), (vec![(5, 4, vec![1])], Some(json!(0x190))));
        assert!(d.write("profile", &json!(3)).is_err());
        assert!(d.reloads("profile") && d.per_profile("light_logo") && !d.per_profile("wheel_mode") && !d.per_profile("bright_battery") && !d.per_profile("lod"));
    }

    #[test]
    fn a_vertical_dpi_set_apart_is_kept() {
        let (s, mut d) = sim(0x00c0);
        d.write("dpi", &json!(1000)).unwrap();
        d.write("dpi_1", &json!(1000)).unwrap();
        let sent = s.sent();
        assert_eq!(sent[0].2, [0, 3, 0xe8, 6, 0x40, 0, 0]);
        assert_eq!(sent[1].2[..8], [2, 1, 2, 0, 3, 0xe8, 6, 0x40]);
    }

    #[test]
    fn older_mice() {
        let (s, mut d) = sim(0x0036);
        s.set(4, 1, &[30, 60]);
        s.set(3, 0, &[]);
        assert_eq!(value(&mut d, "dpi"), Some(json!(800)));
        d.write("dpi", &json!(5600)).unwrap();
        s.set(4, 1, &[30, 30]);
        d.write("dpi", &json!(1800)).unwrap();
        d.write("light_logo", &json!({"effect": "on", "colors": []})).unwrap();
        assert_eq!(s.sent(), [(4, 1, vec![212, 60, 0]), (4, 1, vec![68, 68, 0]), (3, 0, vec![1, 4, 1])]);
        assert!(d.write("dpi", &json!(5650)).is_err());
        for dpi in (100..=6400).step_by(50) {
            let raw = (dpi as f64 / 6750.0 * 255.0).round();
            assert_eq!((raw / 255.0 * 6750.0 / 50.0).round() * 50.0, dpi as f64);
        }
        let (_, mut d) = sim(0x0042);
        assert_eq!((value(&mut d, "dpi"), value(&mut d, "rate")), (None, Some(json!(1000))));
        assert!(d.write("dpi", &json!(800)).is_err());
        let (_, mut d) = sim(0x0046);
        assert_eq!((value(&mut d, "dpi"), value(&mut d, "rate")), (Some(json!(800)), None));
        assert!(d.write("rate", &json!(1000)).is_err());
    }

    #[test]
    fn wheel() {
        let (s, mut d) = sim(0x00cc);
        for cmd in [0x14, 0x22, 0x23] {
            s.set(2, cmd, &[1, 1]);
        }
        s.set(7, 2, &[85]);
        assert_eq!(["wheel_mode", "wheel_accel_level", "wheel_smart_level", "bright_battery"].map(|id| value(&mut d, id)), [1, 1, 1, 85].map(|n| Some(json!(n))));
        for (id, v) in [("wheel_mode", 2), ("wheel_accel_level", 4), ("wheel_smart_level", 0), ("bright_battery", 100)] {
            d.write(id, &json!(v)).unwrap();
            assert!(d.write(id, &json!(101)).is_err());
        }
        assert_eq!(s.sent(), [(2, 0x14, vec![1, 2]), (2, 0x22, vec![1, 4]), (2, 0x23, vec![1, 0]), (7, 2, vec![100])]);
        let (s, mut d) = sim(0x00e2);
        s.set(2, 0x30, &[1, 0]);
        s.set(2, 0x17, &[1, 0]);
        d.write("wheel_mode", &json!(2)).unwrap();
        d.write("wheel_smart", &json!(true)).unwrap();
        assert_eq!(s.sent().iter().map(|o| (o.1, o.2.len(), o.2[1])).collect::<Vec<_>>(), [(0x30, 2, 2), (0x17, 0x50, 1)]);
    }

    #[test]
    fn lift_off() {
        let (s, mut d) = sim(0x00bf);
        s.set(0x0b, 5, &[0, 4, 2, 9, 3]);
        assert_eq!((value(&mut d, "lod"), value(&mut d, "lift")), (Some(json!(1)), None));
        // Already there: the mouse answers with a failure.
        d.write("lod", &json!(1)).unwrap();
        assert!(d.write("lift", &json!(12)).is_err());
        d.write("lod", &json!(3)).unwrap();
        assert_eq!(["lod", "lift", "landing"].map(|id| value(&mut d, id)), [3, 10, 4].map(|n| Some(json!(n))));
        s.sent();
        d.write("lift", &json!(5)).unwrap();
        for (id, v) in [("lift", json!(4)), ("lift", json!(27)), ("landing", json!(10)), ("landing", json!(0)), ("landing", json!(1.5)), ("lod", json!(4))] {
            assert!(d.write(id, &v).is_err(), "{id} {v}");
        }
        assert_eq!(s.sent(), [(0x0b, 5, vec![0, 4, 4, 3, 0, 0, 0, 0, 0, 0, 0])]);
        // The Viper V3 Pro does not tell the two distances: nothing is offered while it uses them.
        let (s, mut d) = sim(0x00c1);
        assert_eq!(value(&mut d, "lod"), Some(json!(1)));
        assert!(d.write("lod", &json!(3)).is_err());
        s.set(0x0b, 0x0b, &[0, 4, 4, 0]);
        assert_eq!(value(&mut d, "lod"), None);
        let (s, mut d) = sim(0x00e2);
        d.write("lod", &json!(2)).unwrap();
        assert_eq!(s.sent(), [(0x0b, 3, vec![0, 4, 1]), (0x0b, 0x0b, vec![0, 4, 1, 2])]);
    }

    #[test]
    fn fixed_pairs_of_distances() {
        let (s, mut d) = sim(0x0099);
        assert_eq!(value(&mut d, "lod"), Some(json!(1)));
        d.write("lod", &json!(6)).unwrap();
        assert_eq!((s.sent(), value(&mut d, "lod")), (vec![(0x0b, 3, vec![0, 4, 0]), (0x0b, 0x0b, vec![0, 4, 2, 2])], Some(json!(6))));
        assert!(d.write("lod", &json!(3)).is_err() && d.write("lod", &json!(7)).is_err());
        // Calibrated with Synapse: left as it is.
        s.set(0x0b, 0x0b, &[0, 4, 5, 0]);
        assert_eq!(value(&mut d, "lod"), None);
    }

    #[test]
    fn wheel_feels() {
        let (s, mut d) = sim(0x00a8);
        assert_eq!(value(&mut d, "wheel_feel"), None);
        // The example of the pull request: 1, 3, 4 and 5, with the second in use.
        s.set(0x15, 7, &[1, 2, 4, 0x81, 0x83, 0x84, 0x85]);
        s.set(0x15, 0, &[1, 2]);
        s.set(2, 0x16, &[1, 1]);
        s.set(2, 0x17, &[1, 1]);
        assert_eq!(["wheel_feel", "wheel_accel", "wheel_smart"].map(|id| value(&mut d, id)), [Some(json!(3)), Some(json!(true)), None]);
        d.write("wheel_feel", &json!(5)).unwrap();
        d.write("wheel_feel", &json!(2)).unwrap();
        assert_eq!(s.sent(), [(0x15, 0, vec![1, 4]), (0x15, 7, vec![1, 2, 5, 0x81, 0x82, 0x83, 0x84, 0x85, 0])]);
        for v in [json!(0), json!(6), json!(7), json!(null)] {
            assert!(d.write("wheel_feel", &v).is_err(), "{v}");
        }
        s.set(0x15, 7, &[1, 2, 2, 0x81, 0x81]);
        assert_eq!(value(&mut d, "wheel_feel"), None);
    }

    #[test]
    fn newer_models() {
        let naga = find(0x00b4).unwrap();
        assert_eq!([0x40, 0x44, 0x4b, 0x34].map(|id| naga.button_tid(2, 0x0c, &[1, id, 0])), [7, 0, 6, 0x1f]);
        assert_eq!((naga.button_tid(2, 0x8c, &[1, 0x40, 0]), find(0x00a8).unwrap().button_tid(2, 0x0c, &[1, 0x40, 0])), (0x1f, 0x1f));
        assert!([0x0094, 0x0095].iter().all(|p| find(*p).is_some_and(|m| (m.idle, m.low, m.stages, m.battery) == (0xff, 0xff, 0x1f, 0x1f))));
        let (s, mut d) = sim(0x00ea);
        s.set(0, 0x0e, &[1, 2]);
        s.set(7, 0, &[0, 0x6c]);
        s.set(7, 4, &[0, 1]);
        assert_eq!((value(&mut d, "rate"), value(&mut d, "battery")), (Some(json!(500)), Some(json!("42 %, charging"))));
        d.write("rate", &json!(125)).unwrap();
        assert_eq!(s.sent(), [(0, 0x0e, vec![1, 8])]);
        let (s, mut d) = sim(0x00e7);
        s.set(2, 0x30, &[1, 0]);
        d.write("wheel_mode", &json!(2)).unwrap();
        assert_eq!((s.sent(), value(&mut d, "wheel_smart_level")), (vec![(2, 0x30, vec![1, 2])], None));
        let (s, mut d) = sim(0x00cb);
        s.set(2, 0x23, &[1, 3]);
        s.set(2, 0x22, &[1, 3]);
        assert_eq!((value(&mut d, "wheel_smart_level"), value(&mut d, "wheel_accel_level")), (Some(json!(3)), None));
    }

    #[test]
    fn rotation_and_receiver() {
        let (s, mut d) = sim(0x00bf);
        s.set(0x0b, 0x14, &[1, 1, 0xfb]);
        s.set(7, 0x16, &[3]);
        assert_eq!((value(&mut d, "rotation"), value(&mut d, "dongle_bright")), (Some(json!(-5)), Some(json!(75))));
        d.write("dongle_bright", &json!(50)).unwrap();
        d.write("rotation", &json!(-30)).unwrap();
        d.write("rotation", &json!(0)).unwrap();
        assert_eq!(s.sent(), [(7, 0x16, vec![2]), (0x0b, 0x14, vec![1, 1, 0xe2]), (0x0b, 0x14, vec![1, 0, 0])]);
        assert!(d.write("rotation", &json!(31)).is_err() && d.write("rotation", &json!(0.5)).is_err());
    }

    #[test]
    fn polling_codes() {
        assert_eq!([1000, 500, 125].map(|h| rate_code(h, false)), [1, 2, 8]);
        assert_eq!([8000, 4000, 2000, 1000, 500, 250, 125].map(|h| rate_code(h, true)), [1, 2, 4, 8, 0x10, 0x20, 0x40]);
    }

    #[test]
    fn what_is_offered_and_only_that() {
        for m in MODELS {
            let (s, mut d) = sim(m.pid);
            s.0.borrow_mut().open = true;
            s.set(0, 0x0e, &[1, 2]);
            s.set(4, 1, &[0x20]);
            crate::fuzz::contract(d.as_mut(), &[]);
        }
    }
}
