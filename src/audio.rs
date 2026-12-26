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

#[cfg(not(target_os = "linux"))]
fn none() -> Error {
    Error::Busy("that audio device is not connected".into())
}

fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}

#[cfg(target_os = "linux")]
pub use linux::{choose, mute, muted, read, set_volume, silence};
#[cfg(target_os = "macos")]
pub use macos::{choose, mute, muted, read, set_volume, silence};
#[cfg(windows)]
pub use windows::{choose, mute, muted, read, set_volume, silence};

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

    fn volume(input: bool) -> Option<u8> {
        let d = current(input).ok()?;
        let all: Vec<f32> = channels(d, input).iter().filter_map(|a| get(d, a, 0f32).ok()).collect();
        all.into_iter().reduce(f32::max).map(|v| (v * 100.0).round() as u8)
    }

    pub fn set_volume(input: bool, n: u8) -> Result<()> {
        let d = current(input)?;
        let all = channels(d, input);
        if all.is_empty() {
            return Err(Error::Busy("the volume of that device cannot be changed from the system".into()));
        }
        all.iter().try_for_each(|a| set(d, a, (n.min(100) as f32 / 100.0).to_bits()))
    }

    pub fn silence(on: bool) -> Result<()> {
        set(current(false)?, &address(b"mute", OUTPUT), on as u32)
    }

    pub fn muted() -> Result<Option<bool>> {
        let mic = get(SYSTEM, &selector(true), 0u32).unwrap_or(0);
        Ok(if mic == 0 { None } else { get(mic, &address(b"mute", INPUT), 0u32).ok().map(|m| m != 0) })
    }

    pub fn choose(input: bool, id: &str, _: Role) -> Result<()> {
        let d = devices()?.into_iter().find(|d| string(*d, b"uid ").is_ok_and(|u| u == id)).ok_or_else(|| Error::Busy("that audio device is not connected".into()))?;
        set(SYSTEM, &selector(input), d)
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
