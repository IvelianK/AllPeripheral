// SPDX-FileCopyrightText: 2016-2025 Denis Arnst and HeadsetControl contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Headsets from several brands. Protocols from HeadsetControl (GPL-3.0-only).

pub mod asus;
pub mod audeze;
pub mod barracuda;
pub mod blackshark;
pub mod blackshark_x;
pub mod corsair;
pub mod dac;
pub mod hyperx;
pub mod jbl;
pub mod logitech;
pub mod mchose;
pub mod models;
pub mod others;
pub mod razer;
pub mod scape;
pub mod shokz;
pub mod shure;
pub mod sony;
pub mod steelseries;
pub mod turtle;

use crate::device::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};
use models::MODELS;
use serde_json::{Value, json};
use std::{cell::{Cell, RefCell}, ffi::CString, thread::sleep, time::{Duration, Instant}};

pub struct Model {
    pub vid: u16,
    pub pid: u16,
    pub name: &'static str,
    pub at: At,
    pub proto: Proto,
}

/// HID collection used to talk to the device.
#[derive(Clone, Copy)]
pub enum At {
    Usage(u16, u16),
    Page(u16),
    /// 0 means the first one that shows up.
    Interface(i32),
    /// Any page of the maker, when the source does not say which.
    Private,
    /// Usage page, usage and interface.
    Exact(u16, u16, i32),
}

#[derive(Clone, Copy)]
pub enum Proto {
    Asus(asus::Variant),
    SteelSeries(steelseries::Variant),
    HyperX(hyperx::Variant),
    Corsair(corsair::Variant),
    Dac(dac::Variant),
    Sony(sony::Variant),
    Audeze { first: bool },
    Barracuda { first: bool },
    BlackShark(blackshark::Variant),
    /// BlackShark V3 X; `all` for the Xbox version, with more than the battery.
    BlackSharkX { all: bool },
    Jbl(jbl::Variant),
    Logitech(logitech::Variant),
    Mchose(mchose::Variant),
    Razer(razer::Variant),
    Scape { dongle: bool },
    Shokz,
    Shure,
    Turtle(turtle::Variant),
    Other(others::Variant),
}

#[cfg(test)]
pub(crate) fn fake(i: usize, port: Box<dyn Port>) -> Box<dyn Driver> {
    Box::new(Headset::new(&MODELS[i], Io::new(port, None)))
}

fn find(vid: u16, pid: u16) -> Option<&'static Model> {
    MODELS.iter().find(|m| (m.vid, m.pid) == (vid, pid))
}

fn fits(at: At, page: u16, usage: u16, interface: i32) -> bool {
    match at {
        At::Usage(p, u) => (page, usage) == (p, u),
        At::Interface(n) => n == 0 || interface == n,
        At::Page(p) => page == p,
        At::Private => page >= 0xff00,
        At::Exact(p, u, n) => (page, usage, interface) == (p, u, n),
    }
}

fn locate<'a>(all: &'a [DeviceInfo], m: &Model, at: At) -> Option<&'a DeviceInfo> {
    all.iter().find(|d| (d.vendor_id(), d.product_id()) == (m.vid, m.pid) && fits(at, d.usage_page(), d.usage(), d.interface_number()))
}

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    // Logitech devices that speak HID++ 2.0 are handled by `crate::logitech`.
    let taken = |m: &Model| m.vid == 0x046d && all.iter().any(|d| (d.vendor_id(), d.product_id()) == (m.vid, m.pid) && crate::logitech::link(d).is_some());
    MODELS.iter().filter(move |m| !taken(m)).filter_map(|m| locate(all, m, m.at)).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let model = find(d.vendor_id(), d.product_id()).ok_or(Error::Offline)?;
    let hid = |d: &DeviceInfo| -> Result<Box<dyn Port>> { Ok(Box::new(Hid { dev: crate::device::open(api, d).map_err(io)?, path: d.path().into() })) };
    let side = match model.proto {
        Proto::Corsair(corsair::Variant::Void { .. }) => locate(all, model, corsair::VOID_SIDETONE).and_then(|d| hid(d).ok()),
        _ => None,
    };
    Ok(vec![Box::new(Headset::new(model, Io::new(hid(d)?, side)))])
}

pub(crate) fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}

pub(crate) fn rejected<T>(e: &str) -> Result<T> {
    Err(Error::Rejected(e.into()))
}

pub(crate) trait Port {
    fn write(&self, data: &[u8]) -> Result<()>;
    fn feature(&self, data: &[u8]) -> Result<()>;
    /// The first byte of `buf` holds the report number.
    fn get_feature(&self, buf: &mut [u8]) -> Result<usize>;
    /// 0 if nothing arrives in time.
    fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize>;
    fn input(&self, buf: &mut [u8]) -> Result<usize>;
    fn pause(&self, ms: u64) {
        sleep(Duration::from_millis(ms));
    }
}

pub(crate) struct Hid {
    pub(crate) dev: HidDevice,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) path: CString,
}

impl Port for Hid {
    fn write(&self, data: &[u8]) -> Result<()> {
        self.dev.write(data).map(drop).map_err(io)
    }
    fn feature(&self, data: &[u8]) -> Result<()> {
        self.dev.send_feature_report(data).map_err(io)
    }
    fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
        self.dev.get_feature_report(buf).map_err(io)
    }
    fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
        self.dev.read_timeout(buf, ms).map_err(io)
    }
    #[cfg(not(windows))]
    fn input(&self, buf: &mut [u8]) -> Result<usize> {
        self.dev.get_input_report(buf).map_err(io)
    }
    /// hidapi does not offer it with its native Windows implementation.
    #[cfg(windows)]
    fn input(&self, buf: &mut [u8]) -> Result<usize> {
        use std::{fs::OpenOptions, os::windows::io::AsRawHandle, ptr::null_mut};
        use windows_sys::Win32::System::IO::DeviceIoControl;
        const IOCTL_HID_GET_INPUT_REPORT: u32 = 0x000b_01a2;
        let path = self.path.to_str().map_err(io)?;
        let f = OpenOptions::new().read(true).write(true).open(path).map_err(io)?;
        let mut n = 0;
        // SAFETY: `f` and `buf` outlive the call, which is synchronous, and the size is that of `buf`.
        let ok = unsafe {
            let p = buf.as_mut_ptr().cast();
            DeviceIoControl(f.as_raw_handle(), IOCTL_HID_GET_INPUT_REPORT, p, buf.len() as u32, p, buf.len() as u32, &mut n, null_mut())
        };
        if ok == 0 { Err(io(std::io::Error::last_os_error())) } else { Ok((n as usize).min(buf.len())) }
    }
}

const WAIT: u64 = 2000;

pub struct Io {
    pub(crate) main: Box<dyn Port>,
    side: Option<Box<dyn Port>>,
    /// Number of the last command, in protocols that number them.
    seq: Cell<u16>,
    /// Last notification, for models that only send changes.
    last: RefCell<Vec<u8>>,
}

impl Io {
    pub(crate) fn new(main: Box<dyn Port>, side: Option<Box<dyn Port>>) -> Self {
        Io { main, side, seq: Cell::new(0), last: RefCell::default() }
    }

    /// Discards whatever is queued, capped in case the device never stops sending.
    pub(crate) fn drain(&self, ms: i32) -> Result<()> {
        let mut b = [0; 256];
        for _ in 0..256 {
            if self.main.read(&mut b, ms)? == 0 {
                break;
            }
        }
        Ok(())
    }

    /// Zero-pads up to `len`.
    pub(crate) fn send(&self, data: &[u8], len: usize) -> Result<()> {
        self.main.write(&padded(data, len))
    }

    /// Waits for the first report matching `accept`; the rest are discarded.
    pub(crate) fn receive(&self, ms: u64, accept: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            let left = end.saturating_duration_since(Instant::now()).as_millis() as i32;
            let mut b = [0; 256];
            let n = if left > 0 { self.main.read(&mut b, left)? } else { 0 };
            if n == 0 {
                return Err(Error::Offline);
            }
            if accept(&b[..n]) {
                return Ok(b[..n].to_vec());
            }
        }
    }

    /// Sends and waits for the response, which must carry at least `min` bytes.
    pub(crate) fn ask(&self, data: &[u8], len: usize, min: usize, accept: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
        self.drain(0)?;
        self.send(data, len)?;
        // Devices can answer with less than asked for: `accept` sees zeros in what is missing.
        let r = self.receive(WAIT, |r| if r.len() < min { accept(&padded(r, min)) } else { accept(r) })?;
        if r.len() < min { rejected("incomplete response") } else { Ok(r) }
    }
}

pub(crate) fn padded(data: &[u8], len: usize) -> Vec<u8> {
    let mut b = data.to_vec();
    b.resize(len.max(data.len()), 0);
    b
}

/// Value already checked against the setting that describes it.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Input {
    /// A toggle arrives as 0 or 1.
    pub n: u16,
    pub(crate) bands: Vec<f64>,
    pub effect: &'static str,
    pub color: [u8; 3],
    /// Second color, if the effect has one.
    pub(crate) color2: [u8; 3],
    /// 1 to 3, slowest to fastest, if the effect supports it.
    pub speed: u8,
    /// 1 or 2, if the effect supports it.
    pub direction: u8,
    /// Layer, button and new function.
    pub(crate) buttons: Vec<(usize, usize, u32)>,
    pub(crate) macros: Vec<crate::macros::Macro>,
}

pub fn check(kind: &Kind, v: &Value) -> Result<Input> {
    let mut i = Input::default();
    match kind {
        Kind::Toggle => match v.as_bool() {
            Some(on) => i.n = on as u16,
            None => return invalid("expected true or false"),
        },
        Kind::Range { min, max, step, .. } => {
            let n = number(v, *min, *max)?;
            if (n - min) % step != 0.0 {
                return Err(Error::Invalid(format!("expected a multiple of {step}")));
            }
            // A negative one keeps its two's complement.
            i.n = n as i32 as u16;
        }
        Kind::Choice { options } => match v.as_u64().or(v.as_bool().map(u64::from)).filter(|_| options.iter().any(|o| o.value == *v)) {
            Some(n) => i.n = n as u16,
            None => return invalid("unknown option"),
        },
        Kind::Bands { labels, min, max } => {
            let Some(a) = v.as_array().filter(|a| a.len() == labels.len()) else { return invalid("wrong number of bands") };
            i.bands = a.iter().map(|g| number(g, *min as f64, *max as f64)).collect::<Result<_>>()?;
        }
        Kind::Effect { options, .. } => {
            let Some(o) = options.iter().find(|o| v["effect"] == o.value) else { return invalid("unknown effect") };
            i.effect = o.value;
            if o.colors > 0 {
                i.color = color(&v["colors"][0])?;
            }
            if o.colors > 1 {
                i.color2 = color(&v["colors"][1])?;
            }
            if o.speed {
                i.speed = number(v.get("speed").unwrap_or(&json!(2)), 1.0, 3.0)? as u8;
            }
            if o.direction {
                i.direction = number(v.get("direction").unwrap_or(&json!(1)), 1.0, 2.0)? as u8;
            }
        }
        _ => return invalid("unknown setting"),
    }
    Ok(i)
}

struct Headset {
    model: &'static Model,
    io: Io,
    /// What the last read described; writes are checked against it.
    seen: Vec<Setting>,
    /// Since when it has not answered.
    offline: Option<Instant>,
}

impl Headset {
    fn new(model: &'static Model, io: Io) -> Self {
        Headset { model, io, seen: Vec::new(), offline: None }
    }

    /// Each preset in its memory has its own equalizer.
    fn presets(&self) -> bool {
        matches!(self.model.proto, Proto::Logitech(logitech::Variant::A50Gen4 | logitech::Variant::MixAmp) | Proto::Dac(dac::Variant::Fiio(_)))
    }
}

impl Driver for Headset {
    fn id(&self) -> String {
        format!("{:04x}-{:04x}", self.model.vid, self.model.pid)
    }
    fn name(&self) -> String {
        self.model.name.into()
    }
    fn category(&self) -> &'static str {
        "headset"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let io = &self.io;
        let r = match self.model.proto {
            Proto::SteelSeries(v) => steelseries::read(io, v),
            Proto::HyperX(v) => hyperx::read(io, v),
            Proto::Corsair(v) => corsair::read(io, v),
            Proto::Dac(v) => dac::read(io, v),
            Proto::Sony(v) => sony::read(io, v),
            Proto::Asus(v) => asus::read(io, v),
            Proto::Audeze { first } => audeze::read(io, first),
            Proto::Barracuda { first } => barracuda::read(io, first),
            Proto::BlackSharkX { all } => blackshark_x::read(io, all),
            Proto::BlackShark(v) => blackshark::read(io, v),
            Proto::Jbl(v) => jbl::read(io, v),
            Proto::Logitech(v) => logitech::read(io, v),
            Proto::Mchose(v) => mchose::read(io, v),
            Proto::Razer(v) => razer::read(io, v),
            Proto::Turtle(v) => turtle::read(io, v),
            Proto::Scape { dongle } => scape::read(io, dongle),
            Proto::Shokz => shokz::read(io),
            Proto::Shure => shure::read(io),
            Proto::Other(v) => others::read(io, v),
        };
        self.offline = matches!(r, Err(Error::Offline)).then(Instant::now);
        self.seen = r.clone().unwrap_or_default();
        r
    }

    fn read_battery(&mut self, last: &[Setting]) -> Result<Option<Vec<Setting>>> {
        let io = &self.io;
        let r = match self.model.proto {
            Proto::SteelSeries(v) => steelseries::charge(io, v),
            Proto::HyperX(v) => hyperx::charge(io, v),
            Proto::Corsair(v) => corsair::charge(io, v),
            Proto::Audeze { .. } => battery(audeze::level(io, audeze::HEADSET)).map(|s| vec![s]),
            Proto::BlackShark(v) => blackshark::charge(io, v),
            Proto::Logitech(v) => logitech::charge(io, v),
            Proto::Turtle(turtle::Variant::Stealth600 { wired }) => battery(audeze::level(io, if wired { 0 } else { audeze::HEADSET })).map(|s| vec![s]),
            _ => return Ok(None),
        };
        self.offline = matches!(r, Err(Error::Offline)).then(Instant::now);
        Ok(recharged_with(last, r?))
    }

    fn reloads(&self, id: &str) -> bool {
        id == "preset" && self.presets()
    }

    fn per_profile(&self, id: &str) -> bool {
        id.starts_with("eq") || !self.presets()
    }

    /// Each change of an adapter wears its memory, so only the user makes them.
    fn stored(&self, _: &str) -> bool {
        matches!(self.model.proto, Proto::Dac(_))
    }

    /// The receiver stays connected while the headset is off. If it was off and something arrives, it is worth retrying.
    fn reconnected(&mut self) -> bool {
        // Those that only report changes would lose it, and have nothing to apply.
        if matches!(self.model.proto, Proto::Sony(sony::Variant::InzoneBuds | sony::Variant::Pulse3D)) {
            return false;
        }
        let waited = self.offline.is_some_and(|t| t.elapsed() > Duration::from_secs(10));
        waited && self.io.main.read(&mut [0; 256], 0).is_ok_and(|n| n > 0)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if self.seen.is_empty() {
            self.read()?;
        }
        let Some(s) = self.seen.iter().find(|s| s.id == id) else { return invalid("unknown setting") };
        let (io, i) = (&self.io, check(&s.kind, v)?);
        match self.model.proto {
            Proto::SteelSeries(v) => steelseries::write(io, v, id, &i),
            Proto::HyperX(v) => hyperx::write(io, v, id, &i),
            Proto::Corsair(v) => corsair::write(io, v, id, &i),
            Proto::Dac(v) => dac::write(io, v, id, &i),
            Proto::Sony(v) => sony::write(io, v, id, &i),
            Proto::Asus(v) => asus::write(io, v, id, &i),
            Proto::Audeze { .. } => audeze::write(io, id, &i),
            Proto::Barracuda { .. } => barracuda::write(io, id, &i),
            Proto::BlackSharkX { .. } => blackshark_x::write(io, id, &i),
            Proto::BlackShark(v) => blackshark::write(io, v, id, &i),
            Proto::Jbl(v) => jbl::write(io, v, id, &i),
            Proto::Logitech(v) => logitech::write(io, v, id, &i),
            Proto::Mchose(v) => mchose::write(io, v, id, &i),
            Proto::Razer(v) => razer::write(io, v, id, &i),
            Proto::Turtle(v) => turtle::write(io, v, id, &i),
            Proto::Scape { dongle } => scape::write(io, dongle, id, &i),
            Proto::Shokz => shokz::write(io, id, &i),
            Proto::Shure => shure::write(io, id, &i),
            Proto::Other(v) => others::write(io, v, id, &i),
        }
    }
}

const SOUND: &str = "Sound";
const MIC: &str = "Microphone";
const POWER: &str = "Power";
pub(crate) const LIGHT: &str = "Lighting";
const LINK: &str = "Bluetooth";

/// No value: the device does not let it be read.
pub(crate) fn unread(id: &'static str, group: &'static str, label: &str, kind: Kind, help: &'static str) -> Setting {
    Setting { id, group, label: label.into(), kind, value: Value::Null, help }
}

pub(crate) fn with(s: Setting, value: impl Into<Value>) -> Setting {
    Setting { value: value.into(), ..s }
}

/// Without a value if it is not one of those the setting describes.
fn known(s: Setting, v: impl Into<Value>) -> Setting {
    let v = v.into();
    if check(&s.kind, &v).is_ok() { with(s, v) } else { s }
}

/// A list rather than a toggle, which would look off with no value.
fn toggle(id: &'static str, group: &'static str, label: &str) -> Setting {
    unread(id, group, label, Kind::Choice { options: vec![opt(true, "On"), opt(false, "Off")] }, "")
}

fn range(id: &'static str, group: &'static str, label: &str, max: u16) -> Setting {
    unread(id, group, label, Kind::Range { min: 0.0, max: max as f64, step: 1.0, unit: "" }, "")
}

/// Options are numbered from 0.
pub(crate) fn choice(id: &'static str, group: &'static str, label: &str, options: &[&str]) -> Setting {
    unread(id, group, label, Kind::Choice { options: options.iter().enumerate().map(|(i, l)| opt(i, *l)).collect() }, "")
}

fn sidetone(max: u16) -> Setting {
    range("sidetone", SOUND, "Sidetone", max)
}

fn sidetone_toggle() -> Setting {
    toggle("sidetone", SOUND, "Sidetone")
}

fn idle(max: u16, step: u16) -> Setting {
    unread("idle", POWER, "Power off when idle after", Kind::Range { min: 0.0, max: max as f64, step: step as f64, unit: "min" }, "With 0 it never powers off on its own.")
}

fn idle_choice(minutes: &[u16]) -> Setting {
    let options = minutes.iter().map(|m| opt(*m, if *m == 0 { "Never".into() } else { format!("{m} min") })).collect();
    unread("idle", POWER, "Power off when idle after", Kind::Choice { options }, "")
}

const OCTAVES: [u16; 10] = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

fn octaves() -> Vec<String> {
    OCTAVES.iter().map(|f| format!("{f} Hz")).collect()
}

fn bands(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("Band {i}")).collect()
}

fn eq(labels: Vec<String>, max: i8) -> Setting {
    unread("eq", SOUND, "Equalizer", Kind::Bands { labels, min: -max, max }, "")
}

pub(crate) fn info(id: &'static str, label: &str, text: impl Into<String>) -> Setting {
    with(unread(id, "Information", label, Kind::Info, ""), text.into())
}

/// Level, if known, and whether it is charging.
type Battery = (Option<u32>, bool);

/// An odd response must not hide the other settings; no response means the headset is off.
fn battery(r: Result<Battery>) -> Result<Setting> {
    let text = match r {
        Ok((Some(level), charging)) => format!("{} %{}", level.min(100), if charging { ", charging" } else { "" }),
        Ok((None, true)) => "Charging".into(),
        Ok((None, false)) => "Unknown".into(),
        Err(Error::Rejected(_)) => "Unknown".into(),
        Err(e) => return Err(e),
    };
    Ok(info("battery", "Battery", text))
}

fn chatmix(game: u32, chat: u32) -> Setting {
    info("chatmix", "Game/chat mix", format!("Game {game} %, chat {chat} %"))
}

fn mic_state(muted: bool) -> Setting {
    info("mic_state", "Microphone", if muted { "Muted" } else { "Active" })
}

fn percent(v: u8, lo: u8, hi: u8) -> u32 {
    (v.clamp(lo, hi) - lo) as u32 * 100 / (hi - lo) as u32
}

/// `null` if the device answers something unintelligible.
fn optional(r: Result<Value>) -> Result<Value> {
    match r {
        Err(Error::Rejected(_)) => Ok(Value::Null),
        r => r,
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::{collections::VecDeque, rc::Rc};

    #[derive(Default)]
    pub struct Log {
        pub sent: Vec<Vec<u8>>,
        pub replies: VecDeque<Vec<u8>>,
    }

    /// Fake device: records what it receives and answers the planned replies in order.
    #[derive(Clone, Default)]
    pub struct Fake(pub Rc<RefCell<Log>>);

    impl Port for Fake {
        fn write(&self, data: &[u8]) -> Result<()> {
            self.0.borrow_mut().sent.push(data.to_vec());
            Ok(())
        }
        fn feature(&self, data: &[u8]) -> Result<()> {
            self.write(data)
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            self.input(buf)
        }
        fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
            // Up to 5 ms only drains the queue.
            if ms <= 5 { Ok(0) } else { self.input(buf) }
        }
        fn input(&self, buf: &mut [u8]) -> Result<usize> {
            let r = self.0.borrow_mut().replies.pop_front().unwrap_or_default();
            let n = r.len().min(buf.len());
            buf[..n].copy_from_slice(&r[..n]);
            Ok(n)
        }
        fn pause(&self, _: u64) {}
    }

    impl Fake {
        pub fn new<const N: usize>(replies: [&[u8]; N]) -> Self {
            let f = Fake::default();
            f.0.borrow_mut().replies = replies.iter().map(|r| r.to_vec()).collect();
            f
        }
        pub fn io(&self) -> Io {
            Io::new(Box::new(self.clone()), Some(Box::new(self.clone())))
        }
        /// What was sent since last time, without trailing zeros, with the size of each report.
        pub fn sent(&self) -> Vec<(Vec<u8>, usize)> {
            let sent = std::mem::take(&mut self.0.borrow_mut().sent);
            sent.into_iter().map(|b| (b[..b.iter().rposition(|x| *x != 0).map_or(0, |i| i + 1)].to_vec(), b.len())).collect()
        }
    }

    /// What is read, once it is seen that with any one of the answers wrong it does not stop the program.
    #[track_caller]
    pub fn read_all(f: &Fake, read: impl Fn(&Io) -> Result<Vec<Setting>>) -> Vec<Setting> {
        let Log { replies, sent } = f.0.take();
        for (at, how) in (0..replies.len()).flat_map(|at| (0..crate::fuzz::SPOILS).map(move |how| (at, how))) {
            f.0.borrow_mut().replies = replies.clone();
            crate::fuzz::spoil(&mut f.0.borrow_mut().replies[at], how);
            let _ = read(&f.io());
        }
        *f.0.borrow_mut() = Log { sent, replies };
        read(&f.io()).unwrap()
    }

    /// Answers each command as it was answered before.
    #[derive(Default)]
    struct Same {
        script: RefCell<VecDeque<Vec<u8>>>,
        known: RefCell<std::collections::BTreeMap<Vec<u8>, VecDeque<Vec<u8>>>>,
        sent: RefCell<Vec<Vec<u8>>>,
    }

    impl Port for Rc<Same> {
        fn write(&self, data: &[u8]) -> Result<()> {
            self.sent.borrow_mut().push(data.to_vec());
            Ok(())
        }
        fn feature(&self, data: &[u8]) -> Result<()> {
            self.write(data)
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            self.input(buf)
        }
        fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
            if ms <= 5 { Ok(0) } else { self.input(buf) }
        }
        fn input(&self, buf: &mut [u8]) -> Result<usize> {
            let last = self.sent.borrow().last().cloned().unwrap_or_default();
            let mut known = self.known.borrow_mut();
            let known = known.entry(last).or_default();
            let r = match self.script.borrow_mut().pop_front() {
                Some(r) => {
                    known.push_back(r.clone());
                    r
                }
                None => known.pop_front().unwrap_or_default(),
            };
            let n = r.len().min(buf.len());
            buf[..n].copy_from_slice(&r[..n]);
            Ok(n)
        }
        fn pause(&self, _: u64) {}
    }

    /// `charge` sees the same as `read`, also with the headset off. Returns the orders of each one.
    #[track_caller]
    pub fn alone(f: &Fake, read: impl Fn(&Io) -> Result<Vec<Setting>>, charge: impl Fn(&Io) -> Result<Vec<Setting>>) -> (usize, usize) {
        let same = Rc::new(Same { script: f.0.borrow().replies.clone().into(), ..Default::default() });
        let io = Io::new(Box::new(same.clone()), Some(Box::new(same.clone())));
        let last = read(&io).unwrap();
        let whole = same.sent.take().len();
        same.script.take();
        assert_eq!(json!(recharged_with(&last, charge(&io).unwrap())), json!(last));
        assert_eq!(charge(&Fake::default().io()).err(), read(&Fake::default().io()).err());
        (whole, same.sent.take().len())
    }

    pub fn n(n: u16) -> Input {
        Input { n, ..Default::default() }
    }

    pub fn gains(bands: Vec<f64>) -> Input {
        Input { bands, ..Default::default() }
    }

    /// Ids are unique and everything described can be written.
    #[track_caller]
    pub fn writable(s: &[Setting], write: impl Fn(&str, &Input) -> Result<()>) {
        for (i, a) in s.iter().enumerate() {
            assert!(s[..i].iter().all(|b| a.id != b.id), "{} repeated", a.id);
            let v = match &a.kind {
                Kind::Info => continue,
                Kind::Range { max, .. } => json!(max),
                Kind::Choice { options } => options[options.len() - 1].value.clone(),
                Kind::Bands { labels, max, .. } => vec![*max; labels.len()].into(),
                Kind::Effect { .. } => json!({"effect": "static", "colors": ["#010203"]}),
                k => panic!("{k:?}"),
            };
            let r = write(a.id, &check(&a.kind, &v).unwrap());
            assert!(!matches!(r, Err(Error::Invalid(_))), "{}: {r:?}", a.id);
        }
    }

    pub fn text(s: &[Setting], id: &str) -> Value {
        s.iter().find(|s| s.id == id).unwrap().value.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::{fake::*, *};

    #[test]
    fn table() {
        let razer = crate::razer_mice::MODELS.iter().map(|m| m.pid).chain(crate::razer_boards::MODELS.iter().map(|m| m.pid)).map(|p| (0x1532, p));
        let mut ids: Vec<(u16, u16)> = MODELS.iter().map(|m| (m.vid, m.pid)).chain(razer).collect();
        ids.sort_unstable();
        for p in ids.windows(2) {
            assert_ne!(p[0], p[1], "{:04x?} repeated", p[0]);
        }
        assert!(MODELS.iter().all(|m| !m.name.is_empty()));
    }

    #[test]
    fn collection() {
        assert!(fits(At::Usage(0xffc0, 1), 0xffc0, 1, 5) && !fits(At::Usage(0xffc0, 1), 0xffc0, 2, 3));
        assert!(fits(At::Interface(4), 0, 0, 4) && !fits(At::Interface(4), 0, 0, 3) && fits(At::Interface(0), 0, 0, 2));
        assert!(fits(At::Exact(0x0c, 1, 3), 0x0c, 1, 3) && !fits(At::Exact(0x0c, 1, 3), 0x0c, 1, 4) && !fits(At::Exact(0x0c, 1, 3), 0x0c, 2, 3));
    }

    /// Those that need no answer to be used, which are most of the ones that only have lights.
    #[test]
    fn what_is_offered_and_only_that() {
        let silent = |m| Headset::new(m, Fake::new([]).io());
        let mut lights = 0;
        for m in MODELS {
            let Ok(seen) = silent(m).read() else { continue };
            let asks = |s: &Setting| !matches!(s.kind, Kind::Info) && silent(m).write(s.id, &crate::fuzz::good(s)[0]) == Err(Error::Offline);
            if seen.iter().any(asks) {
                continue;
            }
            lights += seen.iter().any(|s| s.group == LIGHT) as usize;
            crate::fuzz::contract(&mut silent(m), &[]);
        }
        assert!(lights > 10, "{lights}");
    }

    #[test]
    fn check_before_sending() {
        let r = |min, max, step| Kind::Range { min, max, step, unit: "" };
        assert_eq!(check(&r(0.0, 90.0, 5.0), &json!(15)).unwrap().n, 15);
        for v in [json!(91), json!(-1), json!(7), json!(0.5), json!(null), json!("5"), json!(true)] {
            assert!(check(&r(0.0, 90.0, 5.0), &v).is_err(), "{v}");
        }
        let c = choice("x", "", "", &["a", "b"]).kind;
        assert_eq!(check(&c, &json!(1)).unwrap().n, 1);
        for v in [json!(2), json!(-1), json!(1.5), json!(null), json!("1")] {
            assert!(check(&c, &v).is_err(), "{v}");
        }
        let b = eq(bands(2), 6).kind;
        assert_eq!(check(&b, &json!([-6, 6])).unwrap().bands, [-6.0, 6.0]);
        for v in [json!([0]), json!([0, 7]), json!([0, null]), json!([0, 0, 0]), json!(null), json!({})] {
            assert!(check(&b, &v).is_err(), "{v}");
        }
        assert!(check(&Kind::Toggle, &json!(1)).is_err());
        assert!(check(&Kind::Info, &json!("x")).is_err());
    }

    /// Empty, truncated or nonsensical responses: it may fail, but never go out of range, and only what was described gets written.
    #[test]
    fn odd_responses() {
        let heads: [&[u8]; 14] = [&[], &[0xff], &[0x55, 0x65], &[0x0b, 0, 0xbb, 2], &[6, 0xff, 0xbb, 2], &[0x64], &[1, 1, 2], &[1, 0, 2], &[0xb0], &[1, 0xb0], &[2, 63, 4, 0xff, 0, 0, 0x96, 0xc3, 0x14], &[7, 59, 0x80, 5, 0x5b], &[1, 0xeb, 0xfe], &[5, 0, 8, 0, 0xc6]];
        for m in MODELS {
            for head in heads {
                for (len, fill) in (0..=64).map(|l| (l, 0)).chain((0..=64).map(|l| (l, 0xff))).chain([(107, 1)]) {
                    let f = Fake::default();
                    let mut r = head.to_vec();
                    r.resize(len, fill);
                    f.0.borrow_mut().replies = vec![r; 40].into();
                    let mut h = Headset::new(m, f.io());
                    let _ = h.read();
                    let _ = h.write("sidetone", &json!(1));
                }
            }
        }
    }

    #[test]
    fn values_out_of_range() {
        for m in MODELS {
            let f = Fake::default();
            f.0.borrow_mut().replies = vec![vec![1; 64]; 400].into();
            let mut h = Headset::new(m, f.io());
            let Ok(s) = h.read() else { continue };
            f.sent();
            for a in &s {
                for v in [json!(null), json!(1000), json!(-1), json!("x"), json!([99])] {
                    assert!(matches!(h.write(a.id, &v), Err(Error::Invalid(_))), "{} {} {v}", m.name, a.id);
                }
            }
            assert!(f.sent().is_empty(), "{}: nothing invalid is sent", m.name);
        }
    }
}
