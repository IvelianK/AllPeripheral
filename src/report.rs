// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! A text to paste into a device report. No serial numbers, no setting values, and no names of
//! Bluetooth devices, which often carry the name of their owner.

use crate::{device::Kind, service::View};
use hidapi::{BusType, HidApi};
use std::{collections::{BTreeMap, BTreeSet}, env::consts};

/// Some errors quote the name of a macro, which is the user's.
fn unnamed(e: &str) -> String {
    match (e.find('"'), e.rfind('"')) {
        (Some(a), Some(b)) if a < b => format!("{}\"...\"{}", &e[..a], &e[b + 1..]),
        _ => e.into(),
    }
}

pub fn text(views: &BTreeMap<String, View>) -> String {
    let mut out = format!("AllPeripheral {}, {} {}\n", env!("CARGO_PKG_VERSION"), consts::OS, consts::ARCH);
    for (id, v) in views {
        out += &format!("\n{} [{id}]{}\n", v.name, if v.verified { "" } else { ", untested model" });
        if let Some(e) = &v.error {
            out += &format!("  error: {}\n", unnamed(&e.to_string()));
        }
        for s in &v.settings {
            let state = match (&s.kind, v.unread.contains(&s.id)) {
                (_, true) => ": cannot be read".into(),
                (Kind::Info, _) => format!(": {}", s.value.as_str().unwrap_or("")),
                _ => String::new(),
            };
            out += &format!("  {}{state}\n", s.id);
        }
    }
    out += "\nHID interfaces\n";
    match HidApi::new() {
        Ok(api) => {
            let list: BTreeSet<_> = api.device_list().map(|d| {
                let name = if matches!(d.bus_type(), BusType::Usb) { d.product_string().unwrap_or("").trim() } else { "(not USB)" };
                format!("  {:04x}:{:04x} if{} {:04x}/{:04x} {name}\n", d.vendor_id(), d.product_id(), d.interface_number(), d.usage_page(), d.usage())
            }).collect();
            out.extend(list);
        }
        Err(e) => out += &format!("  {e}\n"),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_names() {
        assert_eq!(unnamed("macro \"my \"bank\"\" is assigned"), "macro \"...\" is assigned");
        assert_eq!((unnamed("no \"pair"), unnamed("")), ("no \"pair".into(), String::new()));
    }
}
