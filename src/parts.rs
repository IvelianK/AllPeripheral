// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The sections with a page of their own. Each one can be turned off, and then it does nothing at all.

use crate::{cameras, controllers, device::{Result, invalid}, firmware, service::Service, sound};
use serde_json::Value;
use std::sync::Arc;

/// Everything that can be turned off in the preferences.
pub const ALL: &[&str] = &["shortcuts", "soft", "sound", "mics", "lights", "controllers", "cameras", "firmware"];

#[derive(Default)]
pub struct Parts {
    pub controllers: controllers::State,
    pub sound: sound::State,
    pub cameras: cameras::State,
    pub firmware: firmware::State,
}

macro_rules! each {
    ($name:expr, $f:ident($($a:expr),*), $none:expr) => {
        match $name {
            "controllers" => controllers::$f($($a),*),
            "sound" => sound::$f($($a),*),
            "cameras" => cameras::$f($($a),*),
            "firmware" => firmware::$f($($a),*),
            _ => $none,
        }
    };
}

/// The page of the microphones is another view of the sound, and has nothing running of its own.
fn served(name: &str) -> &str {
    if name == "mics" { "sound" } else { name }
}

pub fn view(s: &Arc<Service>, name: &str) -> Result<Value> {
    if !s.ui().has(name) {
        return invalid("that section is turned off");
    }
    each!(served(name), view(s), invalid("that section does not exist"))
}

pub fn act(s: &Arc<Service>, name: &str, v: &Value) -> Result<()> {
    if !s.ui().has(name) {
        return invalid("that section is turned off");
    }
    each!(served(name), act(s, v), invalid("that section does not exist"))
}

pub fn begin(s: &Arc<Service>, name: &str) {
    each!(name, begin(s), ())
}

pub fn end(s: &Service, name: &str) {
    each!(name, end(s), ())
}
