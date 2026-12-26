// SPDX-FileCopyrightText: 2026 Brendan Welsh
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the original's MIT license: THIRD_PARTY.md.
//! Cameras through DirectShow: only the filter of each camera, without building a graph, so it is never turned on.

use super::*;
use crate::com::{Com, Session, This, call};
use std::{collections::HashMap, ffi::c_void, mem, ptr};
use windows_sys::{Win32::System::Variant::{VARIANT, VT_BSTR, VariantClear}, core::{GUID, HRESULT}};

const DEVICES: GUID = GUID::from_u128(0x62be5d10_60eb_11d0_bd3b_00a0c911ce86);
const ICREATE_DEV_ENUM: GUID = GUID::from_u128(0x29840822_5b84_11d0_bd3b_00a0c911ce86);
const VIDEO_INPUT: GUID = GUID::from_u128(0x860bb310_5d01_11d0_bd3b_00a0c911ce86);
const IPROPERTY_BAG: GUID = GUID::from_u128(0x55272a00_42cb_11ce_8135_00aa004bb851);
const IBASE_FILTER: GUID = GUID::from_u128(0x56a86895_0ad4_11ce_b03a_0020af0ba770);
const IAM_VIDEO_PROC_AMP: GUID = GUID::from_u128(0xc6e13360_30ac_11d0_a18c_00a0c9118956);
const IAM_CAMERA_CONTROL: GUID = GUID::from_u128(0xc6e13370_30ac_11d0_a18c_00a0c9118956);
const IKS_TOPOLOGY_INFO: GUID = GUID::from_u128(0x720d4ac0_7533_11d0_a5d6_28db04c10000);
const IKS_CONTROL: GUID = GUID::from_u128(0x28f54685_06fd_11d2_b27a_00a0c9223196);
const EXTENSION: GUID = GUID::from_u128(0x941c7ac0_c559_11d0_8a2b_00a0c9255ac1);
const MORE_DATA: HRESULT = 0x800700ea_u32 as i32;

const AUTO: i32 = 1;
const MANUAL: i32 = 2;
/// Whether it belongs to the lens or to the picture, its number, and its unit.
const CONTROLS: &[(&str, bool, i32, &str)] = &[
    ("exposure", true, 4, "log2"), ("iris", true, 5, ""), ("gain", false, 9, ""), ("backlight", false, 8, ""), ("exposure_priority", true, 19, ""), ("flicker", false, 13, ""),
    ("brightness", false, 0, ""), ("contrast", false, 1, ""), ("saturation", false, 3, ""), ("white", false, 7, "K"), ("hue", false, 2, ""), ("gamma", false, 5, ""), ("sharpness", false, 4, ""), ("color", false, 6, ""),
    ("focus", true, 6, ""), ("zoom", true, 3, ""), ("digital_zoom", false, 10, ""), ("digital_zoom_max", false, 11, ""), ("pan", true, 0, "°"), ("tilt", true, 1, "°"), ("roll", true, 2, "°"),
];

/// Goes through the cameras while `f` does not ask to stop.
fn each(mut f: impl FnMut(&Com, Found) -> bool) -> Result<()> {
    let all = Com::new(&DEVICES, &ICREATE_DEV_ENUM)?;
    let mut list = ptr::null_mut();
    call!(all, 3, &VIDEO_INPUT => *const GUID, &mut list => *mut This, 0 => u32)?;
    // Without cameras there is no list.
    if list.is_null() {
        return Ok(());
    }
    let list = Com(list);
    loop {
        let (mut m, mut n) = (ptr::null_mut(), 0);
        call!(list, 3, 1 => u32, &mut m => *mut This, &mut n => *mut u32)?;
        if n == 0 || m.is_null() {
            return Ok(());
        }
        let m = Com(m);
        let mut bag = ptr::null_mut();
        // It may be unplugged halfway: the rest still counts.
        if call!(m, 9, ptr::null_mut() => This, ptr::null_mut() => This, &IPROPERTY_BAG => *const GUID, &mut bag => *mut This).is_err() {
            continue;
        }
        let bag = Com(bag);
        // The ones made by programs have no path.
        let path = text(&bag, "DevicePath").unwrap_or_default();
        let name = text(&bag, "FriendlyName").unwrap_or_default();
        if !name.is_empty() && !f(&m, Found { id: usb_id(&path), name, path }) {
            return Ok(());
        }
    }
}

fn text(bag: &Com, key: &str) -> Option<String> {
    let key: Vec<u16> = key.encode_utf16().chain([0]).collect();
    // SAFETY: plain data struct, empty when zeroed.
    let mut v: VARIANT = unsafe { mem::zeroed() };
    call!(bag, 3, key.as_ptr() => *const u16, &mut v => *mut VARIANT, ptr::null_mut() => This).ok()?;
    // SAFETY: the type says which field is in use; clearing it frees the string.
    unsafe {
        let inner = &v.Anonymous.Anonymous;
        let p = inner.Anonymous.bstrVal;
        let s = (inner.vt == VT_BSTR && !p.is_null()).then(|| {
            let len = (0..).take_while(|i| *p.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        });
        VariantClear(&mut v);
        s
    }
}

pub fn list() -> Result<Vec<Found>> {
    let _com = Session::new();
    let mut out = vec![];
    each(|_, f| {
        out.push(f);
        true
    })?;
    Ok(out)
}

pub fn open(want: &Found) -> Result<Box<dyn Port>> {
    let com = Session::new();
    let mut filter = None;
    each(|m, f| {
        if f != *want {
            return true;
        }
        let mut p = ptr::null_mut();
        filter = Some(call!(m, 8, ptr::null_mut() => This, ptr::null_mut() => This, &IBASE_FILTER => *const GUID, &mut p => *mut This).map(|()| Com(p)));
        false
    })?;
    let filter = filter.ok_or(Error::Offline)??;
    Ok(Box::new(Device { lens: filter.query(&IAM_CAMERA_CONTROL).ok(), picture: filter.query(&IAM_VIDEO_PROC_AMP).ok(), topology: filter.query(&IKS_TOPOLOGY_INFO).ok(), units: HashMap::new(), _filter: filter, _com: com }))
}

/// The session goes last: the objects are released before it ends.
struct Device {
    lens: Option<Com>,
    picture: Option<Com>,
    topology: Option<Com>,
    units: HashMap<u128, (u32, Com)>,
    _filter: Com,
    _com: Session,
}

/// `KSP_NODE`.
#[repr(C)]
struct Property {
    set: GUID,
    id: u32,
    flags: u32,
    node: u32,
    reserved: u32,
}

const GET: u32 = 1;
const SET: u32 = 2;
const TOPOLOGY: u32 = 0x1000_0000;

/// Bytes it answered with, or the error.
fn property(node: &(u32, Com), unit: u128, selector: u8, flags: u32, data: &mut [u8]) -> (HRESULT, u32) {
    let p = Property { set: GUID::from_u128(unit), id: selector as u32, flags: flags | TOPOLOGY, node: node.0, reserved: 0 };
    let mut n = 0;
    let at = if data.is_empty() { ptr::null_mut() } else { data.as_mut_ptr().cast::<c_void>() };
    // SAFETY: `KsProperty` is the first method after those of `IUnknown`; the lengths are those of what is pointed to.
    let r = unsafe { mem::transmute::<*const c_void, unsafe extern "system" fn(This, *const Property, u32, *mut c_void, u32, *mut u32) -> HRESULT>(node.1.method(3))(node.1.0, &p, size_of::<Property>() as u32, at, data.len() as u32, &mut n) };
    (r, n)
}

/// Asking for nothing, it answers how much there is.
fn probe(node: &(u32, Com), unit: u128, selector: u8) -> Option<usize> {
    match property(node, unit, selector, GET, &mut []) {
        (MORE_DATA, n) if n > 0 => Some(n as usize),
        _ => None,
    }
}

impl Device {
    fn side(&self, lens: bool) -> Result<&Com> {
        if lens { &self.lens } else { &self.picture }.as_ref().ok_or(Error::Offline)
    }

    fn node(&self, unit: u128) -> Result<&(u32, Com)> {
        self.units.get(&unit).ok_or(Error::Offline)
    }
}

impl Port for Device {
    fn standard(&mut self) -> Vec<Control> {
        CONTROLS.iter().filter_map(|&(id, lens, n, unit)| {
            let side = self.side(lens).ok()?;
            let (mut min, mut max, mut step, mut default, mut caps) = (0, 0, 0, 0, 0);
            call!(side, 3, n => i32, &mut min => *mut i32, &mut max => *mut i32, &mut step => *mut i32, &mut default => *mut i32, &mut caps => *mut i32).ok()?;
            if caps & MANUAL == 0 {
                return None;
            }
            let mut c = ranged(id, (min as i64, max as i64, step as i64), unit)?;
            c.default = Some(default as i64);
            let (mut value, mut flags) = (0, 0);
            let read = call!(side, 5, n => i32, &mut value => *mut i32, &mut flags => *mut i32).is_ok();
            c.value = read.then_some(value as i64);
            c.auto = (caps & AUTO != 0).then_some(read && flags & AUTO != 0);
            Some(c)
        }).collect()
    }

    fn write(&mut self, id: &str, value: Option<i64>) -> Result<()> {
        let Some(&(_, lens, n, _)) = CONTROLS.iter().find(|c| c.0 == id) else { return invalid("unknown control") };
        let side = self.side(lens)?;
        let (value, flags) = match value {
            Some(v) => (i32::try_from(v).map_err(|_| Error::Invalid("the camera does not accept that value".into()))?, MANUAL),
            // The number does not count, but some drivers check it.
            None => {
                let (mut v, mut f) = (0, 0);
                call!(side, 5, n => i32, &mut v => *mut i32, &mut f => *mut i32)?;
                (v, AUTO)
            }
        };
        call!(side, 4, n => i32, value => i32, flags => i32)
    }

    fn len(&mut self, unit: u128, selector: u8) -> Option<usize> {
        if let Some(node) = self.units.get(&unit) {
            return probe(node, unit, selector);
        }
        let t = self.topology.as_ref()?;
        let mut n = 0;
        call!(t, 8, &mut n => *mut u32).ok()?;
        for i in 0..n {
            let (mut kind, mut p) = (GUID::from_u128(0), ptr::null_mut());
            if call!(t, 9, i => u32, &mut kind => *mut GUID).is_err() || kind.data1 != EXTENSION.data1 || kind.data4 != EXTENSION.data4 || call!(t, 10, i => u32, &IKS_CONTROL => *const GUID, &mut p => *mut This).is_err() || p.is_null() {
                continue;
            }
            let node = (i, Com(p));
            if let Some(len) = probe(&node, unit, selector) {
                self.units.insert(unit, node);
                return Some(len);
            }
        }
        None
    }

    fn get(&mut self, unit: u128, selector: u8, len: usize) -> Result<Vec<u8>> {
        let mut b = vec![0; len];
        let (r, n) = property(self.node(unit)?, unit, selector, GET, &mut b);
        crate::com::check(r)?;
        b.truncate(n as usize);
        Ok(b)
    }

    fn put(&mut self, unit: u128, selector: u8, data: &[u8]) -> Result<()> {
        crate::com::check(property(self.node(unit)?, unit, selector, SET, &mut data.to_vec()).0)
    }
}
