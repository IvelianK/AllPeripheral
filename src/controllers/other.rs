// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! macOS: only the controllers that speak HID, and nothing virtual.

use super::{Found, Source, pads::Pad};
use crate::{device::{Error, Result, invalid}, macros::Event};

pub fn list(_: &[u32]) -> Vec<Found> {
    vec![]
}
pub fn open(_: &Found, _: bool) -> Result<Box<dyn Source>> {
    Err(Error::Offline)
}
pub fn changed(_: &mut u64) -> bool {
    true
}
pub fn drivers() -> (bool, bool) {
    (false, false)
}

pub struct Virtual;
impl Virtual {
    pub fn new(_: bool) -> Result<Self> {
        invalid("the emulation does not work on this system")
    }
    /// Only XInput numbers them.
    pub fn slot(&self) -> Option<u32> {
        None
    }
    pub fn send(&mut self, _: &Pad, _: bool) -> Result<()> {
        Ok(())
    }
    pub fn rumble(&mut self) -> Option<[u8; 2]> {
        None
    }
}

pub struct Keys;
impl Keys {
    pub fn new() -> Result<Self> {
        invalid("the emulation does not work on this system")
    }
    pub fn send(&self, _: &Event) -> bool {
        false
    }
}
