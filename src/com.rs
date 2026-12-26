// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! COM objects of Windows, by the place of each method in its table.

use crate::device::{Error, Result};
use std::{ffi::c_void, mem, ptr};
use windows_sys::{Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize}, core::{GUID, HRESULT}};

pub type This = *mut c_void;

/// A COM object, released when dropped.
pub struct Com(pub This);

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: every object has `Release` third, and this one is still alive.
        unsafe { mem::transmute::<*const c_void, unsafe extern "system" fn(This) -> u32>(self.method(2))(self.0) };
    }
}

impl Com {
    pub fn new(class: &GUID, interface: &GUID) -> Result<Self> {
        let mut p = ptr::null_mut();
        // SAFETY: the identifiers and the pointer live through the call.
        check(unsafe { CoCreateInstance(class, ptr::null_mut(), CLSCTX_ALL, interface, &mut p) })?;
        Ok(Com(p))
    }

    /// The method in that place of its table.
    ///
    /// # Safety
    /// The object has at least that many methods.
    pub unsafe fn method(&self, slot: usize) -> *const c_void {
        // SAFETY: an object starts with the pointer to its table; the caller knows how many methods it has.
        unsafe { *(*(self.0 as *const *const *const c_void)).add(slot) }
    }

    /// The same object seen through another interface.
    pub fn query(&self, interface: &GUID) -> Result<Self> {
        let mut p = ptr::null_mut();
        call!(self, 0, interface => *const GUID, &mut p => *mut This)?;
        Ok(Com(p))
    }
}

/// Calls the method in that place, with its declared types. All return an `HRESULT`.
macro_rules! call {
    ($o:expr, $slot:literal, $($a:expr => $t:ty),*) => {
        // SAFETY: place and types are those of the header of the interface, and what is pointed to lives through the call.
        $crate::com::check(unsafe { std::mem::transmute::<*const std::ffi::c_void, unsafe extern "system" fn($crate::com::This $(, $t)*) -> windows_sys::core::HRESULT>($o.method($slot))($o.0 $(, $a)*) })
    };
}
pub(crate) use call;

pub fn check(r: HRESULT) -> Result<()> {
    if r >= 0 { Ok(()) } else { Err(Error::Io(format!("Windows, {r:#010x}"))) }
}

/// COM is set up in each thread that uses it.
pub struct Session(bool);
impl Session {
    pub fn new() -> Self {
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

/// Copies a string of the system.
///
/// # Safety
/// It must point to a string that ends in zero.
pub unsafe fn text(p: *const u16) -> String {
    // SAFETY: whoever calls says that it ends in zero.
    unsafe {
        let len = (0..).take_while(|i| *p.add(*i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }
}
