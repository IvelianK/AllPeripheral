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
    #[serde(flatten)]
    pub more: More,
}

/// What only microphones have here.
#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct More {
    /// The USB numbers of what it is part of, like "046d-0aba".
    #[serde(skip)]
    pub usb: Option<String>,
    /// The same for everything that is in one physical device, and only for that.
    #[serde(skip)]
    pub body: Option<String>,
    /// The volume in decibels.
    pub level: Option<Gain>,
    /// An amplifier of its own besides the volume, if its driver has it.
    pub boost: Option<Gain>,
    /// The automatic gain of its driver.
    pub agc: Option<bool>,
}

/// In decibels.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    pub now: f32,
    pub min: f32,
    pub max: f32,
    pub step: f32,
}

impl Gain {
    /// The nearest value it can have.
    #[cfg(any(windows, test))]
    fn fit(&self, v: f32) -> f32 {
        let v = if self.step > 0.0 { self.min + ((v - self.min) / self.step).round() * self.step } else { v };
        v.clamp(self.min, self.max)
    }
}

/// Which level on the way of a microphone is a boost: it only raises, and it is not the volume itself.
#[cfg(any(windows, test))]
fn boost(levels: &[Gain], volume: &Gain) -> Option<usize> {
    let near = |a: f32, b: f32| (a - b).abs() < 0.1;
    levels.iter().position(|l| l.min > -0.1 && l.max - l.min > 0.1 && !(near(l.min, volume.min) && near(l.max, volume.max)))
}

/// The USB numbers in the path Windows gives to a device: `\\?\usb#vid_046d&pid_0aba&mi_00#…`.
#[cfg(any(windows, test))]
fn usb(path: &str) -> Option<String> {
    let path = path.to_ascii_lowercase();
    let after = |key: &str| path.split_once(key)?.1.get(..4).filter(|n| n.bytes().all(|b| b.is_ascii_hexdigit()));
    Some(format!("{}-{}", after("usb#vid_")?, after("&pid_")?))
}

fn lacking() -> Error {
    Error::Busy("this microphone does not have that control".into())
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

#[cfg(not(windows))]
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}

#[cfg(target_os = "linux")]
pub use linux::{choose, details, mute, muted, read, set_agc, set_balance, set_boost, set_gain, set_level, set_volume, silence, turn_off};
#[cfg(target_os = "macos")]
pub use macos::{choose, details, mute, muted, read, set_agc, set_balance, set_boost, set_gain, set_level, set_volume, silence, turn_off};
#[cfg(windows)]
pub use windows::{choose, details, mute, muted, read, set_agc, set_balance, set_boost, set_gain, set_level, set_volume, silence, turn_off};

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::com::{self, Com, Session, This, call, check};
    use std::{ffi::c_void, mem, ptr};
    use windows_sys::{Win32::{Foundation::PROPERTYKEY, System::Com::{CLSCTX_ALL, CoTaskMemFree, StructuredStorage::{PROPVARIANT, PropVariantClear}}}, core::{GUID, HRESULT}};

    const ENUMERATOR: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
    const IENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
    const IVOLUME: GUID = GUID::from_u128(0x5cdf2c82_841e_4546_9722_0cf74078229a);
    // Windows has no documented way to choose the default device. This is the interface its own settings use, unchanged since Windows 7.
    const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IPOLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    const CONTAINER: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };
    const ITOPOLOGY: GUID = GUID::from_u128(0x2a07407e_6497_4a18_9787_32f79bd0d98f);
    const ICONNECTOR: GUID = GUID::from_u128(0x9c2c4058_23f5_41de_877a_df3af236a09e);
    const IPART: GUID = GUID::from_u128(0xae2de0e4_5bca_4f2d_aa46_5d13f8fdb3a9);
    const ILEVEL: GUID = GUID::from_u128(0x7fb7b48f_531d_44a2_bcb3_5ad5a134b3dc);
    const IAGC: GUID = GUID::from_u128(0x85401fd4_6de4_4b9d_9869_2d6753a82f3c);
    const NOT_FOUND: HRESULT = 0x80070490_u32 as i32;
    /// Console, multimedia and communications.
    const CONSOLE: i32 = 0;
    const MEDIA: i32 = 1;
    const CALLS: i32 = 2;

    /// Takes a string of the system and frees it.
    fn take(p: *mut u16) -> String {
        // SAFETY: a null-terminated string allocated by COM for whoever asked.
        unsafe {
            let s = com::text(p);
            CoTaskMemFree(p as _);
            s
        }
    }

    fn id(device: &Com) -> Result<String> {
        let mut p = ptr::null_mut();
        call!(device, 5, &mut p => *mut *mut u16)?;
        Ok(take(p))
    }

    /// A text or an identifier of the device. Empty if it is neither.
    fn property(device: &Com, key: &PROPERTYKEY) -> Result<String> {
        let mut store = ptr::null_mut();
        call!(device, 4, 0 => u32, &mut store => *mut This)?;
        let store = Com(store);
        // SAFETY: plain data struct, empty when zeroed.
        let mut v: PROPVARIANT = unsafe { mem::zeroed() };
        call!(store, 5, key => *const PROPERTYKEY, &mut v => *mut PROPVARIANT)?;
        // SAFETY: the type says which field is in use; clearing it frees what it points to.
        unsafe {
            let inner = &v.Anonymous.Anonymous;
            const VT_LPWSTR: u16 = 31;
            const VT_CLSID: u16 = 72;
            let s = match inner.vt {
                VT_LPWSTR if !inner.Anonymous.pwszVal.is_null() => com::text(inner.Anonymous.pwszVal),
                VT_CLSID if !inner.Anonymous.puuid.is_null() => {
                    let g = *inner.Anonymous.puuid;
                    format!("{:x}-{:x}-{:x}-{:x?}", g.data1, g.data2, g.data3, g.data4)
                }
                _ => String::new(),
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
            if let (Ok(id), Ok(name)) = (id(&d), property(&d, &NAME)) {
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

    fn decibels(k: &Com) -> Option<Gain> {
        let (mut now, mut min, mut max, mut step) = (0f32, 0f32, 0f32, 0f32);
        call!(k, 8, &mut now => *mut f32).ok()?;
        call!(k, 20, &mut min => *mut f32, &mut max => *mut f32, &mut step => *mut f32).ok()?;
        Some(Gain { now, min, max, step })
    }

    /// The controls of the driver on the way from a microphone to the computer.
    #[derive(Default)]
    struct Way {
        usb: Option<String>,
        levels: Vec<(Gain, Com)>,
        agc: Option<(bool, Com)>,
    }

    /// As "Device Topologies" of the documentation of Windows walks it, without choosing anything. Nothing is recorded.
    fn way(d: &Com) -> Way {
        let mut out = Way::default();
        // Where it ends, there is nothing else to ask.
        let _ = walk(d, &mut out);
        out
    }

    fn walk(d: &Com, out: &mut Way) -> Result<()> {
        let mut p = ptr::null_mut();
        call!(d, 3, &ITOPOLOGY => *const GUID, CLSCTX_ALL => u32, ptr::null() => *const c_void, &mut p => *mut This)?;
        let topology = Com(p);
        let mut from = ptr::null_mut();
        call!(topology, 4, 0 => u32, &mut from => *mut This)?;
        let mut from = Com(from);
        let mut path = ptr::null_mut();
        if call!(from, 10, &mut path => *mut *mut u16).is_ok() {
            out.usb = usb(&take(path));
        }
        // From one filter of the driver to the next, and no more than any of them has.
        for _ in 0..8 {
            let mut to = ptr::null_mut();
            call!(from, 8, &mut to => *mut This)?;
            let mut part = Com(to).query(&IPART)?;
            let mut end = None;
            for _ in 0..64 {
                let (mut list, mut next, mut kind) = (ptr::null_mut(), ptr::null_mut(), 0);
                call!(part, 11, &mut list => *mut This)?;
                let list = Com(list);
                call!(list, 4, 0 => u32, &mut next => *mut This)?;
                part = Com(next);
                call!(part, 6, &mut kind => *mut i32)?;
                const CONNECTOR: i32 = 0;
                if kind == CONNECTOR {
                    end = Some(part.query(&ICONNECTOR)?);
                    break;
                }
                out.levels.extend(control(&part, &ILEVEL).and_then(|c| Some((range(&c)?, c))));
                if out.agc.is_none() {
                    out.agc = control(&part, &IAGC).and_then(|c| {
                        let mut on = 0;
                        call!(c, 3, &mut on => *mut i32).ok()?;
                        Some((on != 0, c))
                    });
                }
            }
            let Some(end) = end else { break };
            from = end;
        }
        Ok(())
    }

    /// What controls that part, if it is of that kind.
    fn control(part: &Com, kind: &GUID) -> Option<Com> {
        let mut c = ptr::null_mut();
        call!(part, 13, CLSCTX_ALL => u32, kind => *const GUID, &mut c => *mut This).ok()?;
        (!c.is_null()).then_some(Com(c))
    }

    /// Of the first channel: a boost has the same in all of them.
    fn range(c: &Com) -> Option<Gain> {
        let (mut now, mut min, mut max, mut step) = (0f32, 0f32, 0f32, 0f32);
        call!(c, 4, 0 => u32, &mut min => *mut f32, &mut max => *mut f32, &mut step => *mut f32).ok()?;
        call!(c, 5, 0 => u32, &mut now => *mut f32).ok()?;
        Some(Gain { now, min, max, step })
    }

    /// The boost of a microphone, apart from its volume.
    fn amplifier(way: Way, volume: Option<Gain>) -> Option<(Gain, Com)> {
        let Way { mut levels, .. } = way;
        let at = boost(&levels.iter().map(|l| l.0).collect::<Vec<_>>(), &volume?)?;
        Some(levels.swap_remove(at))
    }

    fn more(d: &Com, k: Option<&Com>) -> More {
        let way = way(d);
        let level = k.and_then(decibels);
        let (usb, agc) = (way.usb.clone(), way.agc.as_ref().map(|a| a.0));
        More { usb, body: property(d, &CONTAINER).ok().filter(|b| !b.is_empty()), level, boost: amplifier(way, level).map(|b| b.0), agc }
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

    fn device(all: &Com, id: &str) -> Result<Com> {
        let id: Vec<u16> = id.encode_utf16().chain([0]).collect();
        let mut d = ptr::null_mut();
        call!(all, 5, id.as_ptr() => *const u16, &mut d => *mut This)?;
        Ok(Com(d))
    }

    /// The volume control of the device with that identifier.
    fn at(all: &Com, id: &str) -> Result<Com> {
        knob(&device(all, id)?)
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
                let d = device(&all, &e.id).ok();
                let k = d.as_ref().and_then(|d| knob(d).ok());
                let k = k.as_ref();
                let (format, enhanced) = kept(input, &e.id);
                Detail { volume: k.and_then(|k| level(k).ok()), muted: k.and_then(|k| off(k).ok()), balance: k.and_then(sides).map(|[l, r]| balance(l, r)), format, enhanced, more: d.filter(|_| input).map(|d| more(&d, k)).unwrap_or_default(), at: e }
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

    /// The volume, in decibels: what Windows shows from 0 to 100 is not in proportion.
    pub fn set_gain(id: &str, n: f32) -> Result<()> {
        let _com = Session::new();
        let k = at(&Com::new(&ENUMERATOR, &IENUMERATOR)?, id)?;
        let g = decibels(&k).ok_or_else(lacking)?;
        call!(k, 6, n.clamp(g.min, g.max) => f32, ptr::null() => *const GUID)
    }

    pub fn set_boost(id: &str, n: f32) -> Result<()> {
        let _com = Session::new();
        let d = device(&Com::new(&ENUMERATOR, &IENUMERATOR)?, id)?;
        let (g, c) = amplifier(way(&d), decibels(&knob(&d)?)).ok_or_else(lacking)?;
        call!(c, 7, g.fit(n) => f32, ptr::null() => *const GUID)
    }

    pub fn set_agc(id: &str, on: bool) -> Result<()> {
        let _com = Session::new();
        let d = device(&Com::new(&ENUMERATOR, &IENUMERATOR)?, id)?;
        let (_, c) = way(&d).agc.ok_or_else(lacking)?;
        call!(c, 4, on as i32 => i32, ptr::null() => *const GUID)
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
        // If one fails, the other one must not stay open.
        let mut failed = Ok(());
        for role in [CONSOLE, CALLS] {
            let one = || match default(&all, true, role)? {
                Some(d) => call!(knob(&d)?, 14, on as i32 => i32, ptr::null() => *const GUID),
                None => Ok(()),
            };
            failed = failed.and(one());
        }
        failed
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::device::invalid;
    use serde_json::Value;
    use std::{process::Command, time::Duration};

    /// `pactl` works with PipeWire and with PulseAudio.
    fn pactl(args: &[&str]) -> Result<String> {
        let out = crate::ask::output(Command::new("pactl").args(args).env("LC_ALL", "C.UTF-8"), Duration::from_secs(5), 8_000_000).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::Busy("pactl is not installed".into()),
            _ => io(format!("pactl: {e}")),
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

    /// Without the interface at the end: "pci-0000:00:14.0-usb-0:3:1.0".
    fn body(path: &str) -> String {
        path.rsplit_once(':').filter(|_| path.contains("-usb-")).map_or(path, |p| p.0).into()
    }

    pub(super) fn detail(json: &str, default: &str) -> Result<Vec<Detail>> {
        let all: Vec<Value> = serde_json::from_str(json).map_err(io)?;
        // Volumes here are cubic: half of the way is 18 dB less. Above all the way it is amplified.
        let level = |v: f32| (v > 0.0).then(|| Gain { now: 60.0 * v.log10(), min: -60.0, max: 0.0, step: 0.0 });
        Ok(parse(json, default)?.into_iter().map(|at| {
            let d = all.iter().find(|d| d["name"] == *at.id).unwrap_or(&Value::Null);
            let v = sides(d);
            // The names come sorted: left before right.
            let two = v.len() == 2 && d["volume"]["front-left"].is_object() && d["volume"]["front-right"].is_object();
            let top = v.iter().copied().reduce(f32::max);
            let p = &d["properties"];
            // PipeWire writes 0x046d, and PulseAudio 046d.
            let number = |key: &str| p[key].as_str().and_then(|n| u16::from_str_radix(n.trim_start_matches("0x"), 16).ok());
            let usb = number("device.vendor.id").zip(number("device.product.id")).filter(|_| p["device.bus"] == "usb").map(|(v, p)| format!("{v:04x}-{p:04x}"));
            let more = More { usb, body: p["device.bus_path"].as_str().map(body), level: top.and_then(level), ..Default::default() };
            Detail { more, volume: top.map(|v| (v * 100.0).round().min(100.0) as u8), muted: d["mute"].as_bool(), balance: two.then(|| balance(v[0], v[1])), format: d["sample_specification"].as_str().and_then(format), enhanced: None, at }
        }).collect())
    }

    fn side(input: bool) -> Result<Vec<Detail>> {
        let (what, default) = if input { ("sources", "get-default-source") } else { ("sinks", "get-default-sink") };
        detail(&pactl(&["--format=json", "list", what])?, &pactl(&[default])?)
    }

    pub fn details() -> Result<Details> {
        Ok(Details { outputs: side(false)?, inputs: side(true)?, calls: false })
    }

    /// The volumes to ask for: one for all, or one for each side. A single one would put both sides at the same.
    pub(super) fn each(top: f32, balance: Option<i8>) -> Vec<String> {
        match balance {
            Some(b) => split(top, b).iter().map(|v| format!("{}%", v.round())).collect(),
            None => vec![format!("{}%", top.round())],
        }
    }

    fn spread(input: bool, id: &str, top: f32, balance: Option<i8>) -> Result<()> {
        let each = each(top, balance);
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

    /// With the scale of `detail`.
    pub(super) fn share(db: f32) -> f32 {
        (100.0 * 10f32.powf(db / 60.0)).clamp(0.0, 100.0)
    }

    pub fn set_gain(id: &str, n: f32) -> Result<()> {
        spread(true, id, share(n), one(true, id)?.balance)
    }

    pub fn set_boost(_: &str, _: f32) -> Result<()> {
        Err(lacking())
    }

    pub fn set_agc(_: &str, _: bool) -> Result<()> {
        Err(lacking())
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

    /// "Volume: front-left: 32768 /  50% / -18.06 dB, …": the loudest channel, as in `detail`. Above 100 it is amplified.
    pub(super) fn percent(s: &str) -> Option<u8> {
        let (all, _) = s.rsplit_once('%')?;
        all.split('%').filter_map(|p| p.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse::<u16>().ok()).max().map(|n| n.min(100) as u8)
    }

    pub fn set_volume(input: bool, n: u8) -> Result<()> {
        let d = side(input)?.into_iter().find(|d| d.at.sound).ok_or_else(|| Error::Busy("that audio device is not connected".into()))?;
        spread(input, &d.at.id, n.min(100) as f32, d.balance)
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
                more: More::default(),
                at: e,
            }
        }).collect();
        Ok(Details { outputs: side(false, now.outputs), inputs: side(true, now.inputs), calls: false })
    }

    pub fn set_level(input: bool, id: &str, n: u8) -> Result<()> {
        raise(at(id)?, input, n)
    }

    pub fn set_gain(_: &str, _: f32) -> Result<()> {
        Err(lacking())
    }

    pub fn set_boost(_: &str, _: f32) -> Result<()> {
        Err(lacking())
    }

    pub fn set_agc(_: &str, _: bool) -> Result<()> {
        Err(lacking())
    }

    /// The balance stays.
    fn raise(d: u32, input: bool, n: u8) -> Result<()> {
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
        raise(current(input)?, input, n)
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
        assert_eq!([volume("Volume: front-left: 32768 /  50% / -18.06 dB,   front-right: 65536 / 100% / 0.00 dB"), volume("Volume: mono: 98304 / 150% / 10 dB"), volume(""), volume("x%")], [Some(100), Some(100), None, None]);
        assert_eq!(volume("Volume: front-left: 65536 / 100% / 0.00 dB,   front-right: 13107 /  20% / -41.94 dB"), Some(100));
        assert_eq!((linux::each(40.0, Some(50)), linux::each(40.0, None)), (vec!["20%".to_string(), "40%".into()], vec!["40%".to_string()]));
    }

    /// A Realtek with its jack, a USB microphone that only has its volume, and one without controls.
    #[test]
    fn what_is_a_boost() {
        let g = |min, max, step| Gain { now: 0.0, min, max, step };
        let volume = g(-17.25, 30.0, 0.75);
        assert_eq!(boost(&[volume, g(0.0, 30.0, 10.0)], &volume), Some(1));
        assert_eq!(boost(&[g(0.0, 48.0, 1.0)], &g(0.0, 48.0, 1.0)), None);
        assert_eq!(boost(&[g(-34.5, 12.0, 1.5), g(0.0, 0.0, 0.0)], &volume), None);
        assert_eq!(boost(&[], &volume), None);
        let b = g(0.0, 30.0, 10.0);
        assert_eq!([-5.0, 4.0, 16.0, 99.0].map(|v| b.fit(v)), [0.0, 0.0, 20.0, 30.0]);
        assert_eq!(g(0.0, 30.0, 0.0).fit(4.5), 4.5);
    }

    #[test]
    fn numbers_of_a_path() {
        assert_eq!(usb(r"{2}.\\?\usb#vid_046D&pid_0ABA&mi_00#7&1a2b&0&0000#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\global").as_deref(), Some("046d-0aba"));
        for no in ["", r"{2}.\\?\hdaudio#func_01&ven_10ec&dev_0897", r"\\?\usb#vid_046d&pid_0", r"\\?\usb#vid_zzzz&pid_0aba#", "usb#vid_é&pid_0aba"] {
            assert_eq!(usb(no), None, "{no}");
        }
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
        // 150 % is 10.57 dB, as pactl says. The way back gives what there was.
        assert!((got[1].more.level.unwrap().now - 10.57).abs() < 0.01 && got[2].more == More::default());
        assert!((linux::share(-18.06) - 50.0).abs() < 0.1 && linux::share(20.0) == 100.0);
        let usb = |bus: &str, vendor: &str, path: &str| linux::detail(&format!(r#"[{{"name":"a","properties":{{"device.bus":"{bus}","device.vendor.id":"{vendor}","device.product.id":"0x0aba","device.bus_path":"{path}"}}}}]"#), "").unwrap().remove(0).more;
        for vendor in ["0x046d", "046d"] {
            let m = usb("usb", vendor, "pci-0000:00:14.0-usb-0:3:1.0");
            assert_eq!((m.usb.as_deref(), m.body.as_deref()), (Some("046d-0aba"), Some("pci-0000:00:14.0-usb-0:3")));
        }
        assert_eq!((usb("pci", "0x046d", "pci-0000:00:1f.3").usb, usb("usb", "x", "").usb), (None, None));
        assert_eq!(usb("pci", "1", "pci-0000:00:1f.3").body.as_deref(), Some("pci-0000:00:1f.3"));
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

    /// Only reads: `cargo test -- --ignored real_microphones --nocapture`.
    #[test]
    #[ignore]
    fn real_microphones() {
        println!("{:#?}", details().unwrap().inputs);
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
