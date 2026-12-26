// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Audio devices of the system: which ones there are, which are the default, and the microphone on or off.

use crate::{actions::{Named, Role}, device::{Error, Result}};
use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Endpoint {
    pub id: String,
    pub name: String,
    /// Default for sound and default for calls. Only Windows tells them apart.
    pub sound: bool,
    pub calls: bool,
}

impl Endpoint {
    pub fn has(&self, role: Role) -> bool {
        (self.sound || !role.sound()) && (self.calls || !role.calls())
    }
}

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct Audio {
    pub outputs: Vec<Endpoint>,
    pub inputs: Vec<Endpoint>,
    /// Whether calls can have their own device.
    pub calls: bool,
    /// The default microphone. `None` if there is none or it cannot be silenced.
    pub muted: Option<bool>,
    /// From 0 to 100, of the default ones. `None` if the system does not let it be changed.
    pub volume: Option<u8>,
    pub gain: Option<u8>,
    /// The default output.
    pub silent: Option<bool>,
}

impl Audio {
    pub fn side(&self, input: bool) -> &[Endpoint] {
        if input { &self.inputs } else { &self.outputs }
    }

    /// By identifier or, if it changed, by name.
    pub fn find(&self, input: bool, d: &Named) -> Option<&Endpoint> {
        let all = self.side(input);
        all.iter().find(|e| e.id == d.id).or_else(|| all.iter().find(|e| e.name == d.name))
    }
}

/// How a device plays or records.
#[derive(Serialize, Clone, Copy, Default, Debug, PartialEq)]
pub struct Format {
    pub rate: u32,
    pub channels: Option<u16>,
    pub bits: Option<u16>,
}

/// One device with its own controls. What the system does not let be read is `None`.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Detail {
    #[serde(flatten)]
    pub at: Endpoint,
    pub volume: Option<u8>,
    pub muted: Option<bool>,
    /// From -100, only left, to 100, only right. Only with two channels.
    pub balance: Option<i8>,
    pub format: Option<Format>,
    /// Whether the processing of the driver and of the system is on. Only Windows says.
    pub enhanced: Option<bool>,
}

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct Details {
    pub outputs: Vec<Detail>,
    pub inputs: Vec<Detail>,
    pub calls: bool,
}

/// The balance of two channels: how much the quiet one is below the other.
fn balance(l: f32, r: f32) -> i8 {
    let top = l.max(r);
    if top <= 0.0 { 0 } else { ((r - l) / top * 100.0).round().clamp(-100.0, 100.0) as i8 }
}

/// Both channels for a balance, with the loud one at `top`.
fn split(top: f32, n: i8) -> [f32; 2] {
    let n = n.clamp(-100, 100) as f32 / 100.0;
    [top * (1.0 - n.max(0.0)), top * (1.0 + n.min(0.0))]
}

/// `{0.0.0.00000000}.{…}`: the last part names it in the registry and in Equalizer APO.
#[cfg(any(windows, test))]
pub fn guid(id: &str) -> Option<&str> {
    let g = &id[id.rfind('{')?..];
    let ok = g.len() == 38 && g.bytes().enumerate().all(|(i, c)| match i {
        0 => c == b'{',
        37 => c == b'}',
        9 | 14 | 19 | 24 => c == b'-',
        _ => c.is_ascii_hexdigit(),
    });
    ok.then_some(g)
}

fn uneven() -> Error {
    Error::Busy("this device has no balance, or its volume is at zero".into())
}

#[cfg(not(target_os = "linux"))]
fn none() -> Error {
    Error::Busy("that audio device is not connected".into())
}

fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}

#[cfg(target_os = "linux")]
pub use linux::{choose, details, mute, muted, read, set_balance, set_level, set_volume, silence, turn_off};
#[cfg(target_os = "macos")]
pub use macos::{choose, details, mute, muted, read, set_balance, set_level, set_volume, silence, turn_off};
#[cfg(windows)]
pub use windows::{choose, details, mute, muted, read, set_balance, set_level, set_volume, silence, turn_off};

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{ffi::c_void, mem, ptr};
    use windows_sys::{Win32::{Foundation::PROPERTYKEY, System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, StructuredStorage::{PROPVARIANT, PropVariantClear}}}, core::{GUID, HRESULT}};

    const ENUMERATOR: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
    const IENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
    const IVOLUME: GUID = GUID::from_u128(0x5cdf2c82_841e_4546_9722_0cf74078229a);
    // Windows has no documented way to choose the default device. This is the interface its own settings use, unchanged since Windows 7.
    const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IPOLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    const NOT_FOUND: HRESULT = 0x80070490_u32 as i32;
    /// Console, multimedia and communications.
    const CONSOLE: i32 = 0;
    const MEDIA: i32 = 1;
    const CALLS: i32 = 2;

    type This = *mut c_void;

    /// A COM object, released when dropped.
    struct Com(This);

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: every object has `Release` third, and this one is still alive.
            unsafe { mem::transmute::<*const c_void, unsafe extern "system" fn(This) -> u32>(self.method(2))(self.0) };
        }
    }

    impl Com {
        fn new(class: &GUID, interface: &GUID) -> Result<Self> {
            let mut p = ptr::null_mut();
            // SAFETY: the identifiers and the pointer live through the call.
            check(unsafe { CoCreateInstance(class, ptr::null_mut(), CLSCTX_ALL, interface, &mut p) })?;
            Ok(Com(p))
        }

        /// The method in that place of its table.
        unsafe fn method(&self, slot: usize) -> *const c_void {
            // SAFETY: an object starts with the pointer to its table; the caller knows how many methods it has.
            unsafe { *(*(self.0 as *const *const *const c_void)).add(slot) }
        }
    }

    /// Calls the method in that place, with its declared types. All return an `HRESULT`.
    macro_rules! call {
        ($o:expr, $slot:literal, $($a:expr => $t:ty),*) => {
            // SAFETY: place and types are those of the header of the interface, and what is pointed to lives through the call.
            check(unsafe { mem::transmute::<*const c_void, unsafe extern "system" fn(This $(, $t)*) -> HRESULT>($o.method($slot))($o.0 $(, $a)*) })
        };
    }

    fn check(r: HRESULT) -> Result<()> {
        if r >= 0 { Ok(()) } else { Err(io(format!("audio, {r:#010x}"))) }
    }

    /// COM is set up in each thread that uses it.
    struct Session(bool);
    impl Session {
        fn new() -> Self {
            // SAFETY: undone when dropped, unless the thread already had it another way.
            Session(unsafe { CoInitializeEx(ptr::null(), COINIT_MULTITHREADED as u32) } >= 0)
        }
    }
    impl Drop for Session {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: pairs with the successful call in `new`.
                unsafe { CoUninitialize() }
            }
        }
    }

    /// Takes a string of the system and frees it.
    fn take(p: *mut u16) -> String {
        // SAFETY: a null-terminated string allocated by COM for whoever asked.
        unsafe {
            let len = (0..).take_while(|i| *p.add(*i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            CoTaskMemFree(p as _);
            s
        }
    }

    fn id(device: &Com) -> Result<String> {
        let mut p = ptr::null_mut();
        call!(device, 5, &mut p => *mut *mut u16)?;
        Ok(take(p))
    }

    fn name(device: &Com) -> Result<String> {
        let mut store = ptr::null_mut();
        call!(device, 4, 0 => u32, &mut store => *mut This)?;
        let store = Com(store);
        // SAFETY: plain data struct, empty when zeroed.
        let mut v: PROPVARIANT = unsafe { mem::zeroed() };
        call!(store, 5, &NAME => *const PROPERTYKEY, &mut v => *mut PROPVARIANT)?;
        // SAFETY: the type says which field is in use; clearing it frees the string.
        unsafe {
            let inner = &v.Anonymous.Anonymous;
            const VT_LPWSTR: u16 = 31;
            let p = inner.Anonymous.pwszVal;
            let s = if inner.vt == VT_LPWSTR && !p.is_null() {
                let len = (0..).take_while(|i| *p.add(*i) != 0).count();
                String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
            } else {
                String::new()
            };
            PropVariantClear(&mut v);
            Ok(s)
        }
    }

    fn default(all: &Com, input: bool, role: i32) -> Result<Option<Com>> {
        let mut d = ptr::null_mut();
        // SAFETY: as in `call!`, but not finding one is not a failure.
        let r = unsafe { mem::transmute::<*const c_void, unsafe extern "system" fn(This, i32, i32, *mut This) -> HRESULT>(all.method(4))(all.0, input as i32, role, &mut d) };
        if r == NOT_FOUND {
            return Ok(None);
        }
        check(r)?;
        Ok(Some(Com(d)))
    }

    fn list(all: &Com, input: bool) -> Result<Vec<Endpoint>> {
        const ACTIVE: u32 = 1;
        let chosen = |role| default(all, input, role)?.map(|d| id(&d)).transpose();
        let (sound, calls) = (chosen(MEDIA)?, chosen(CALLS)?);
        let (mut found, mut n) = (ptr::null_mut(), 0);
        call!(all, 3, input as i32 => i32, ACTIVE => u32, &mut found => *mut This)?;
        let found = Com(found);
        call!(found, 3, &mut n => *mut u32)?;
        let mut out = vec![];
        for i in 0..n {
            let mut d = ptr::null_mut();
            // It may be unplugged halfway: the rest still counts.
            if call!(found, 4, i => u32, &mut d => *mut This).is_err() {
                continue;
            }
            let d = Com(d);
            if let (Ok(id), Ok(name)) = (id(&d), name(&d)) {
                out.push(Endpoint { sound: sound.as_ref() == Some(&id), calls: calls.as_ref() == Some(&id), name: if name.is_empty() { id.clone() } else { name }, id });
            }
        }
        Ok(out)
    }

    /// The microphones in use, with their volume controls. The same one twice does no harm.
    fn microphones(all: &Com) -> Result<Vec<Com>> {
        let mut out = vec![];
        for role in [CONSOLE, CALLS] {
            if let Some(d) = default(all, true, role)? {
                out.push(knob(&d)?);
            }
        }
        Ok(out)
    }

    /// The volume control of a device.
    fn knob(d: &Com) -> Result<Com> {
        let mut v = ptr::null_mut();
        call!(d, 3, &IVOLUME => *const GUID, CLSCTX_ALL => u32, ptr::null() => *const c_void, &mut v => *mut This)?;
        Ok(Com(v))
    }

    /// Of the default device for sound.
    fn main(all: &Com, input: bool) -> Result<Option<Com>> {
        default(all, input, MEDIA)?.map(|d| knob(&d)).transpose()
    }

    fn level(k: &Com) -> Result<u8> {
        let mut v = 0f32;
        call!(k, 9, &mut v => *mut f32)?;
        Ok((v * 100.0).round() as u8)
    }

    fn off(k: &Com) -> Result<bool> {
        let mut on = 0;
        call!(k, 15, &mut on => *mut i32)?;
        Ok(on != 0)
    }

    /// The volume control of the device with that identifier.
    fn at(all: &Com, id: &str) -> Result<Com> {
        let id: Vec<u16> = id.encode_utf16().chain([0]).collect();
        let mut d = ptr::null_mut();
        call!(all, 5, id.as_ptr() => *const u16, &mut d => *mut This)?;
        knob(&Com(d))
    }

    /// Left and right, if there are just those two.
    fn sides(k: &Com) -> Option<[f32; 2]> {
        let mut n = 0u32;
        call!(k, 5, &mut n => *mut u32).ok()?;
        let one = |c: u32| {
            let mut v = 0f32;
            call!(k, 13, c => u32, &mut v => *mut f32).ok().map(|_| v)
        };
        if n == 2 { Some([one(0)?, one(1)?]) } else { None }
    }

    /// The format as Windows keeps it: eight bytes of its own and a `WAVEFORMATEX`.
    pub(super) fn format(b: &[u8]) -> Option<Format> {
        let n = |at: usize| Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]));
        let rate = n(12)? as u32 | (n(14)? as u32) << 16;
        (rate > 0).then_some(Format { rate, channels: Some(n(10)?), bits: Some(n(22)?).filter(|b| *b > 0) })
    }

    // Value names from Equalizer APO, DeviceAPOInfo.cpp.
    fn kept(input: bool, id: &str) -> (Option<Format>, Option<bool>) {
        let Some(g) = guid(id) else { return (None, None) };
        let Ok(key) = windows_registry::LOCAL_MACHINE.open(format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\{}\{g}", if input { "Capture" } else { "Render" })) else { return (None, None) };
        let shape = key.open("Properties").and_then(|k| k.get_value("{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0")).ok().and_then(|v| format(&v));
        let enhanced = key.open("FxProperties").ok().map(|k| k.get_u32("{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5").unwrap_or(0) == 0);
        (shape, enhanced)
    }

    pub fn details() -> Result<Details> {
        let _com = Session::new();
        let all = Com::new(&ENUMERATOR, &IENUMERATOR)?;
        let side = |input| -> Result<Vec<Detail>> {
            Ok(list(&all, input)?.into_iter().map(|e| {
                let k = at(&all, &e.id).ok();
                let k = k.as_ref();
                let (format, enhanced) = kept(input, &e.id);
                Detail { volume: k.and_then(|k| level(k).ok()), muted: k.and_then(|k| off(k).ok()), balance: k.and_then(sides).map(|[l, r]| balance(l, r)), format, enhanced, at: e }
            }).collect())
        };
        Ok(Details { outputs: side(false)?, inputs: side(true)?, calls: true })
    }

    /// Windows moves every channel at once, so the balance stays.
    pub fn set_level(_input: bool, id: &str, n: u8) -> Result<()> {
        let _com = Session::new();
        let k = at(&Com::new(&ENUMERATOR, &IENUMERATOR)?, id)?;
        call!(k, 7, n.min(100) as f32 / 100.0 => f32, ptr::null() => *const GUID)
    }

    pub fn turn_off(_input: bool, id: &str, on: bool) -> Result<()> {
        let _com = Session::new();
        let k = at(&Com::new(&ENUMERATOR, &IENUMERATOR)?, id)?;
        call!(k, 14, on as i32 => i32, ptr::null() => *const GUID)
    }

    pub fn set_balance(_input: bool, id: &str, n: i8) -> Result<()> {
        let _com = Session::new();
        let k = at(&Com::new(&ENUMERATOR, &IENUMERATOR)?, id)?;
        let [l, r] = sides(&k).filter(|[l, r]| l.max(*r) > 0.0).ok_or_else(uneven)?;
        for (c, v) in split(l.max(r), n).into_iter().enumerate() {
            call!(k, 11, c as u32 => u32, v => f32, ptr::null() => *const GUID)?;
        }
        Ok(())
    }

    pub fn set_volume(input: bool, n: u8) -> Result<()> {
        let _com = Session::new();
        let k = main(&Com::new(&ENUMERATOR, &IENUMERATOR)?, input)?.ok_or_else(none)?;
        call!(k, 7, n.min(100) as f32 / 100.0 => f32, ptr::null() => *const GUID)
    }

    pub fn silence(on: bool) -> Result<()> {
        let _com = Session::new();
        let k = main(&Com::new(&ENUMERATOR, &IENUMERATOR)?, false)?.ok_or_else(none)?;
        call!(k, 14, on as i32 => i32, ptr::null() => *const GUID)
    }

    fn silent(all: &Com) -> Result<Option<bool>> {
        let mut out = None;
        for m in microphones(all)? {
            out = Some(out.unwrap_or(true) && off(&m)?);
        }
        Ok(out)
    }

    pub fn muted() -> Result<Option<bool>> {
        let _com = Session::new();
        silent(&Com::new(&ENUMERATOR, &IENUMERATOR)?)
    }

    pub fn read() -> Result<Audio> {
        let _com = Session::new();
        let all = Com::new(&ENUMERATOR, &IENUMERATOR)?;
        let muted = silent(&all).unwrap_or(None);
        let (out, mic) = (main(&all, false).unwrap_or(None), main(&all, true).unwrap_or(None));
        let of = |k: &Option<Com>| k.as_ref().and_then(|k| level(k).ok());
        Ok(Audio { outputs: list(&all, false)?, inputs: list(&all, true)?, calls: true, muted, volume: of(&out), gain: of(&mic), silent: out.as_ref().and_then(|k| off(k).ok()) })
    }

    pub fn choose(_input: bool, id: &str, role: Role) -> Result<()> {
        let _com = Session::new();
        let policy = Com::new(&POLICY, &IPOLICY)?;
        let id: Vec<u16> = id.encode_utf16().chain([0]).collect();
        for (r, wanted) in [(CONSOLE, role.sound()), (MEDIA, role.sound()), (CALLS, role.calls())] {
            if wanted {
                call!(policy, 13, id.as_ptr() => *const u16, r => i32)?;
            }
        }
        Ok(())
    }

    pub fn mute(on: bool) -> Result<()> {
        let _com = Session::new();
        let all = Com::new(&ENUMERATOR, &IENUMERATOR)?;
        for m in microphones(&all)? {
            call!(m, 14, on as i32 => i32, ptr::null() => *const GUID)?;
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::device::invalid;
    use serde_json::Value;
    use std::process::Command;

    /// `pactl` works with PipeWire and with PulseAudio.
    fn pactl(args: &[&str]) -> Result<String> {
        let out = Command::new("pactl").args(args).env("LC_ALL", "C.UTF-8").output().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::Busy("pactl is not installed".into()),
            _ => io(e),
        })?;
        if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).trim().to_string()) } else { Err(io(String::from_utf8_lossy(&out.stderr).trim())) }
    }

    pub(super) fn parse(json: &str, default: &str) -> Result<Vec<Endpoint>> {
        let all: Vec<Value> = serde_json::from_str(json).map_err(io)?;
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        Ok(all.iter().filter_map(|d| {
            let id = text(&d["name"]);
            // What an output is playing can also be recorded: it is not a microphone.
            if id.is_empty() || id.ends_with(".monitor") || d["properties"]["device.class"] == "monitor" {
                return None;
            }
            let name = Some(text(&d["description"])).filter(|n| !n.is_empty() && n != "(null)").unwrap_or_else(|| id.clone());
            Some(Endpoint { sound: id == default, calls: id == default, name, id })
        }).collect())
    }

    pub fn read() -> Result<Audio> {
        let list = |what: &str, default: &str| parse(&pactl(&["--format=json", "list", what])?, &pactl(&[default])?);
        let (outputs, inputs) = (list("sinks", "get-default-sink")?, list("sources", "get-default-source")?);
        let muted = if inputs.iter().any(|i| i.sound) { muted().unwrap_or(None) } else { None };
        let of = |what| pactl(&[what, if what == "get-sink-volume" { "@DEFAULT_SINK@" } else { "@DEFAULT_SOURCE@" }]).ok().and_then(|s| percent(&s));
        let (volume, gain) = (if outputs.iter().any(|o| o.sound) { of("get-sink-volume") } else { None }, if inputs.iter().any(|i| i.sound) { of("get-source-volume") } else { None });
        let silent = volume.and_then(|_| pactl(&["get-sink-mute", "@DEFAULT_SINK@"]).ok()).map(|s| s.ends_with("yes"));
        Ok(Audio { outputs, inputs, calls: false, muted, volume, gain, silent })
    }

    /// Each channel, from 0 up: 1 is all the way.
    pub(super) fn sides(d: &Value) -> Vec<f32> {
        d["volume"].as_object().map(|m| m.values().filter_map(|v| Some(v["value"].as_f64()? as f32 / 65536.0)).collect()).unwrap_or_default()
    }

    /// "s16le 2ch 48000Hz".
    pub(super) fn format(s: &str) -> Option<Format> {
        let mut p = s.split(' ');
        let bits = p.next()?.trim_start_matches(|c: char| !c.is_ascii_digit()).split(|c: char| !c.is_ascii_digit()).next()?.parse().ok();
        let channels = p.next()?.strip_suffix("ch")?.parse().ok();
        Some(Format { rate: p.next()?.strip_suffix("Hz")?.parse().ok()?, channels, bits })
    }

    pub(super) fn detail(json: &str, default: &str) -> Result<Vec<Detail>> {
        let all: Vec<Value> = serde_json::from_str(json).map_err(io)?;
        Ok(parse(json, default)?.into_iter().map(|at| {
            let d = all.iter().find(|d| d["name"] == *at.id).unwrap_or(&Value::Null);
            let v = sides(d);
            // The names come sorted: left before right.
            let two = v.len() == 2 && d["volume"]["front-left"].is_object() && d["volume"]["front-right"].is_object();
            Detail { volume: v.iter().copied().reduce(f32::max).map(|v| (v * 100.0).round().min(100.0) as u8), muted: d["mute"].as_bool(), balance: two.then(|| balance(v[0], v[1])), format: d["sample_specification"].as_str().and_then(format), enhanced: None, at }
        }).collect())
    }

    fn side(input: bool) -> Result<Vec<Detail>> {
        let (what, default) = if input { ("sources", "get-default-source") } else { ("sinks", "get-default-sink") };
        detail(&pactl(&["--format=json", "list", what])?, &pactl(&[default])?)
    }

    pub fn details() -> Result<Details> {
        Ok(Details { outputs: side(false)?, inputs: side(true)?, calls: false })
    }

    /// The orders for a volume: one number for all, or one for each side.
    fn spread(input: bool, id: &str, top: f32, balance: Option<i8>) -> Result<()> {
        let each: Vec<String> = match balance {
            Some(b) => split(top, b).iter().map(|v| format!("{}%", v.round())).collect(),
            None => vec![format!("{}%", top.round())],
        };
        let mut args = vec![if input { "set-source-volume" } else { "set-sink-volume" }, id];
        args.extend(each.iter().map(|s| &**s));
        pactl(&args).map(drop)
    }

    fn one(input: bool, id: &str) -> Result<Detail> {
        side(input)?.into_iter().find(|d| d.at.id == id && !id.starts_with('-')).ok_or_else(|| Error::Busy("that audio device is not connected".into()))
    }

    pub fn set_level(input: bool, id: &str, n: u8) -> Result<()> {
        spread(input, id, n.min(100) as f32, one(input, id)?.balance)
    }

    pub fn set_balance(input: bool, id: &str, n: i8) -> Result<()> {
        let d = one(input, id)?;
        match (d.volume, d.balance) {
            (Some(v), Some(_)) if v > 0 => spread(input, id, v as f32, Some(n)),
            _ => Err(uneven()),
        }
    }

    pub fn turn_off(input: bool, id: &str, on: bool) -> Result<()> {
        one(input, id)?;
        pactl(&[if input { "set-source-mute" } else { "set-sink-mute" }, id, if on { "1" } else { "0" }]).map(drop)
    }

    /// "Volume: front-left: 32768 /  50% / -18.06 dB, …". Above 100 it is amplified.
    pub(super) fn percent(s: &str) -> Option<u8> {
        s.split('%').next()?.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse::<u16>().ok().map(|n| n.min(100) as u8)
    }

    pub fn set_volume(input: bool, n: u8) -> Result<()> {
        let (what, at) = if input { ("set-source-volume", "@DEFAULT_SOURCE@") } else { ("set-sink-volume", "@DEFAULT_SINK@") };
        pactl(&[what, at, &format!("{}%", n.min(100))]).map(drop)
    }

    pub fn silence(on: bool) -> Result<()> {
        pactl(&["set-sink-mute", "@DEFAULT_SINK@", if on { "1" } else { "0" }]).map(drop)
    }

    /// "Mute: yes", in English because it is asked so.
    pub fn muted() -> Result<Option<bool>> {
        Ok(pactl(&["get-source-mute", "@DEFAULT_SOURCE@"]).ok().map(|s| s.ends_with("yes")))
    }

    pub fn choose(input: bool, id: &str, _: Role) -> Result<()> {
        if id.starts_with('-') {
            return invalid("unknown audio device");
        }
        pactl(&[if input { "set-default-source" } else { "set-default-sink" }, id]).map(drop)
    }

    pub fn mute(on: bool) -> Result<()> {
        pactl(&["set-source-mute", "@DEFAULT_SOURCE@", if on { "1" } else { "0" }]).map(drop)
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use std::{ffi::{CStr, c_char, c_void}, ptr};

    #[repr(C)]
    struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }
    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectHasProperty(object: u32, address: *const Address) -> u8;
        fn AudioObjectGetPropertyDataSize(object: u32, address: *const Address, qualifiers: u32, qualifier: *const c_void, size: *mut u32) -> i32;
        fn AudioObjectGetPropertyData(object: u32, address: *const Address, qualifiers: u32, qualifier: *const c_void, size: *mut u32, data: *mut c_void) -> i32;
        fn AudioObjectSetPropertyData(object: u32, address: *const Address, qualifiers: u32, qualifier: *const c_void, size: u32, data: *const c_void) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringGetCString(string: *const c_void, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(object: *const c_void);
    }

    const SYSTEM: u32 = 1;
    const GLOBAL: &[u8; 4] = b"glob";
    const INPUT: &[u8; 4] = b"inpt";
    const OUTPUT: &[u8; 4] = b"outp";

    fn address(selector: &[u8; 4], scope: &[u8; 4]) -> Address {
        Address { selector: u32::from_be_bytes(*selector), scope: u32::from_be_bytes(*scope), element: 0 }
    }

    fn check(r: i32) -> Result<()> {
        if r == 0 { Ok(()) } else { Err(io(format!("audio, {r}"))) }
    }

    fn size(object: u32, a: &Address) -> Result<u32> {
        let mut n = 0;
        // SAFETY: everything lives through the call.
        check(unsafe { AudioObjectGetPropertyDataSize(object, a, 0, ptr::null(), &mut n) })?;
        Ok(n)
    }

    /// A property of fixed size, read into its type.
    fn get<T: Copy>(object: u32, a: &Address, mut value: T) -> Result<T> {
        let mut n = size_of::<T>() as u32;
        // SAFETY: it writes at most the size it is given, that of the value.
        check(unsafe { AudioObjectGetPropertyData(object, a, 0, ptr::null(), &mut n, &mut value as *mut T as _) })?;
        Ok(value)
    }

    fn set(object: u32, a: &Address, value: u32) -> Result<()> {
        // SAFETY: a number of 32 bits, with its size.
        check(unsafe { AudioObjectSetPropertyData(object, a, 0, ptr::null(), 4, &value as *const u32 as _) })
    }

    fn string(object: u32, selector: &[u8; 4]) -> Result<String> {
        let s = get(object, &address(selector, GLOBAL), ptr::null::<c_void>())?;
        if s.is_null() {
            return Err(io("audio device without a name"));
        }
        let mut b = [0 as c_char; 1024];
        const UTF8: u32 = 0x0800_0100;
        // SAFETY: the string is ours to release, and the buffer is as big as it is told.
        unsafe {
            let ok = CFStringGetCString(s, b.as_mut_ptr(), b.len() as isize, UTF8) != 0;
            CFRelease(s);
            if ok { Ok(CStr::from_ptr(b.as_ptr()).to_string_lossy().into_owned()) } else { Err(io("audio device without a name")) }
        }
    }

    fn devices() -> Result<Vec<u32>> {
        let a = address(b"dev#", GLOBAL);
        let mut n = size(SYSTEM, &a)?;
        let mut all = vec![0u32; n as usize / 4];
        // SAFETY: the buffer has the size it is given, and `n` ends up with what was written.
        check(unsafe { AudioObjectGetPropertyData(SYSTEM, &a, 0, ptr::null(), &mut n, all.as_mut_ptr() as _) })?;
        all.truncate(n as usize / 4);
        Ok(all)
    }

    fn selector(input: bool) -> Address {
        address(if input { b"dIn " } else { b"dOut" }, GLOBAL)
    }

    pub fn read() -> Result<Audio> {
        let all = devices()?;
        let list = |input: bool| {
            let default = get(SYSTEM, &selector(input), 0u32).unwrap_or(0);
            let streams = address(b"stm#", if input { INPUT } else { OUTPUT });
            all.iter().filter(|d| size(**d, &streams).is_ok_and(|n| n > 0)).filter_map(|d| Some(Endpoint { id: string(*d, b"uid ").ok()?, name: string(*d, b"lnam").ok()?, sound: *d == default, calls: *d == default })).collect()
        };
        Ok(Audio { outputs: list(false), inputs: list(true), calls: false, muted: muted()?, volume: volume(false), gain: volume(true), silent: current(false).ok().and_then(|d| get(d, &address(b"mute", OUTPUT), 0u32).ok()).map(|m| m != 0) })
    }

    fn current(input: bool) -> Result<u32> {
        get(SYSTEM, &selector(input), 0u32).ok().filter(|d| *d != 0).ok_or_else(none)
    }

    /// Element 0 is the whole device; many only have one for each channel.
    fn channels(d: u32, input: bool) -> Vec<Address> {
        let at = |element| Address { element, ..address(b"volm", if input { INPUT } else { OUTPUT }) };
        // SAFETY: the address lives through the call.
        let has = |a: &Address| unsafe { AudioObjectHasProperty(d, a) != 0 };
        if has(&at(0)) { vec![at(0)] } else { [at(1), at(2)].into_iter().filter(has).collect() }
    }

    fn at(id: &str) -> Result<u32> {
        devices()?.into_iter().find(|d| string(*d, b"uid ").is_ok_and(|u| u == id)).ok_or_else(none)
    }

    /// Left and right, if there are just those two.
    fn sides(d: u32, input: bool) -> Option<[f32; 2]> {
        let one = |element| get(d, &Address { element, ..address(b"volm", if input { INPUT } else { OUTPUT }) }, 0f32).ok();
        Some([one(1)?, one(2)?])
    }

    pub fn details() -> Result<Details> {
        let now = read()?;
        let side = |input: bool, all: Vec<Endpoint>| all.into_iter().map(|e| {
            let d = at(&e.id).ok();
            Detail {
                volume: d.and_then(|d| level(d, input)),
                muted: d.and_then(|d| get(d, &address(b"mute", if input { INPUT } else { OUTPUT }), 0u32).ok()).map(|m| m != 0),
                balance: d.and_then(|d| sides(d, input)).map(|[l, r]| balance(l, r)),
                format: d.and_then(|d| get(d, &address(b"nsrt", GLOBAL), 0f64).ok()).map(|r| Format { rate: r as u32, ..Default::default() }),
                enhanced: None,
                at: e,
            }
        }).collect();
        Ok(Details { outputs: side(false, now.outputs), inputs: side(true, now.inputs), calls: false })
    }

    pub fn set_level(input: bool, id: &str, n: u8) -> Result<()> {
        let d = at(id)?;
        let top = n.min(100) as f32 / 100.0;
        match (channels(d, input).len(), sides(d, input)) {
            (2, Some([l, r])) => both(d, input, split(top, balance(l, r))),
            _ => put(d, input, top),
        }
    }

    fn both(d: u32, input: bool, v: [f32; 2]) -> Result<()> {
        [1, 2].into_iter().zip(v).try_for_each(|(element, v)| set(d, &Address { element, ..address(b"volm", if input { INPUT } else { OUTPUT }) }, v.to_bits()))
    }

    pub fn set_balance(input: bool, id: &str, n: i8) -> Result<()> {
        let d = at(id)?;
        let [l, r] = sides(d, input).filter(|[l, r]| l.max(*r) > 0.0).ok_or_else(uneven)?;
        both(d, input, split(l.max(r), n))
    }

    pub fn turn_off(input: bool, id: &str, on: bool) -> Result<()> {
        set(at(id)?, &address(b"mute", if input { INPUT } else { OUTPUT }), on as u32)
    }

    fn volume(input: bool) -> Option<u8> {
        level(current(input).ok()?, input)
    }

    fn level(d: u32, input: bool) -> Option<u8> {
        let all: Vec<f32> = channels(d, input).iter().filter_map(|a| get(d, a, 0f32).ok()).collect();
        all.into_iter().reduce(f32::max).map(|v| (v * 100.0).round() as u8)
    }

    pub fn set_volume(input: bool, n: u8) -> Result<()> {
        put(current(input)?, input, n.min(100) as f32 / 100.0)
    }

    fn put(d: u32, input: bool, v: f32) -> Result<()> {
        let all = channels(d, input);
        if all.is_empty() {
            return Err(Error::Busy("the volume of that device cannot be changed from the system".into()));
        }
        all.iter().try_for_each(|a| set(d, a, v.to_bits()))
    }

    pub fn silence(on: bool) -> Result<()> {
        set(current(false)?, &address(b"mute", OUTPUT), on as u32)
    }

    pub fn muted() -> Result<Option<bool>> {
        let mic = get(SYSTEM, &selector(true), 0u32).unwrap_or(0);
        Ok(if mic == 0 { None } else { get(mic, &address(b"mute", INPUT), 0u32).ok().map(|m| m != 0) })
    }

    pub fn choose(input: bool, id: &str, _: Role) -> Result<()> {
        set(SYSTEM, &selector(input), at(id)?)
    }

    pub fn mute(on: bool) -> Result<()> {
        let mic = get(SYSTEM, &selector(true), 0u32)?;
        let a = address(b"mute", INPUT);
        // SAFETY: the address lives through the call.
        if mic == 0 || unsafe { AudioObjectHasProperty(mic, &a) } == 0 {
            return Err(Error::Busy("this microphone cannot be muted from the system".into()));
        }
        set(mic, &a, on as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_identifier_and_then_by_name() {
        let e = |id: &str, name: &str| Endpoint { id: id.into(), name: name.into(), sound: false, calls: true };
        let a = Audio { outputs: vec![e("1", "Speakers"), e("2", "Headset")], ..Default::default() };
        let find = |id: &str, name: &str| a.find(false, &Named { id: id.into(), name: name.into() }).map(|e| e.id.clone());
        assert_eq!([find("2", "Speakers"), find("9", "Headset"), find("9", "TV")], [Some("2".into()), Some("2".into()), None]);
        assert!(a.outputs[0].has(Role::Calls) && !a.outputs[0].has(Role::Sound) && !a.outputs[0].has(Role::Both));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn list_of_pactl() {
        let got = linux::parse(r#"[{"name":"alsa_input.usb","description":"PRO X","properties":{"device.class":"sound"}},{"name":"alsa_output.usb.monitor","description":"Monitor of PRO X","properties":{"device.class":"monitor"}},{"name":"x","description":"(null)"}]"#, "alsa_input.usb").unwrap();
        assert_eq!(got.iter().map(|e| (&*e.name, e.sound)).collect::<Vec<_>>(), [("PRO X", true), ("x", false)]);
        assert!(linux::parse("no", "").is_err());
        let volume = |s| linux::percent(s);
        assert_eq!([volume("Volume: front-left: 32768 /  50% / -18.06 dB,   front-right: 65536 / 100% / 0.00 dB"), volume("Volume: mono: 98304 / 150% / 10 dB"), volume(""), volume("x%")], [Some(50), Some(100), None, None]);
    }

    #[test]
    fn two_sides() {
        for n in [-100, -30, 0, 45, 100] {
            let [l, r] = split(0.6, n);
            assert_eq!((balance(l, r), l.max(r)), (n, 0.6));
        }
        assert_eq!(balance(0.0, 0.0), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn detail_of_pactl() {
        let got = linux::detail(r#"[{"name":"a","description":"A","mute":true,"sample_specification":"s24le 2ch 48000Hz","volume":{"front-left":{"value":32768,"value_percent":"50%"},"front-right":{"value":65536,"value_percent":"100%"}}},{"name":"b","description":"B","mute":false,"sample_specification":"float32le 1ch 44100Hz","volume":{"mono":{"value":98304}}},{"name":"c"}]"#, "a").unwrap();
        assert_eq!((got[0].volume, got[0].muted, got[0].balance, got[0].format), (Some(100), Some(true), Some(50), Some(Format { rate: 48000, channels: Some(2), bits: Some(24) })));
        assert_eq!((got[1].volume, got[1].balance, got[1].format.unwrap().bits), (Some(100), None, Some(32)));
        assert_eq!((got[2].volume, got[2].muted, got[2].format), (None, None, None));
    }

    #[test]
    fn only_a_guid() {
        assert_eq!(guid("{0.0.0.00000000}.{15da89ff-beec-429d-bdd1-5480b0a2c70e}"), Some("{15da89ff-beec-429d-bdd1-5480b0a2c70e}"));
        assert_eq!([guid(""), guid("{15da89ff-beec-429d-bdd1-5480b0a2c70e}\nDevice: all"), guid("{x}")], [None; 3]);
    }

    #[cfg(windows)]
    #[test]
    fn what_windows_keeps() {
        let b = [0x41, 0, 0, 0, 1, 0, 0, 0, 0xFE, 0xFF, 2, 0, 0x80, 0xBB, 0, 0, 0, 0xEE, 2, 0, 4, 0, 0x10, 0, 0x16, 0];
        assert_eq!(windows::format(&b), Some(Format { rate: 48000, channels: Some(2), bits: Some(16) }));
        assert_eq!(windows::format(&b[..20]), None);
    }

    /// Reads the devices of this computer and chooses the ones it already has: `cargo test -- --ignored real_audio --nocapture`.
    #[test]
    #[ignore]
    fn real_audio() {
        let before = read().unwrap();
        println!("{before:#?}");
        for input in [false, true] {
            for (role, chosen) in [(Role::Sound, before.side(input).iter().find(|e| e.sound)), (Role::Calls, before.side(input).iter().find(|e| e.calls))] {
                if let Some(e) = chosen {
                    choose(input, &e.id, role).unwrap();
                }
            }
        }
        if let Some(m) = before.muted {
            mute(!m).unwrap();
            let now = read().unwrap().muted;
            mute(m).unwrap();
            assert_eq!(now, Some(!m));
        }
        assert_eq!(read().unwrap(), before);
    }
}
