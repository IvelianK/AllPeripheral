// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Game controllers: what is connected, tests, profiles and optional emulation.

mod models;
mod pads;
mod shape;

use crate::{device::{Result, invalid}, service::Service};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

/// What is kept between sessions.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Saved {}

/// What only lives while the program runs.
#[derive(Default)]
pub struct State;

/// On startup and when the section is turned on. It must return at once.
pub fn begin(_: &Arc<Service>) {}

/// When the section is turned off and on the way out. It releases everything it holds.
pub fn end(_: &Service) {}

/// What the page shows. Only asked for while the page is open.
pub fn view(_: &Arc<Service>) -> Result<Value> {
    Ok(json!({}))
}

/// An order of the page. `do` says which.
pub fn act(_: &Arc<Service>, _: &Value) -> Result<()> {
    invalid("unknown order")
}
