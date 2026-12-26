// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Firmware: which version each device has and where its maker publishes new ones. It never writes any itself: on Linux it can ask fwupd to.

#[cfg(target_os = "linux")]
mod fwupd;
pub mod links;

use crate::{cameras, device::{self, Error, Result, invalid}, service::{Service, lock}};
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::{Arc, Mutex}, time::{Duration, Instant}};

type Id = (u16, u16);

#[derive(Clone, PartialEq, Debug)]
struct Usb {
    id: Id,
    name: String,
    /// `bcdDevice`: many makers put the version of the firmware here, but nothing forces them to.
    release: u16,
}

/// What only lives while the program runs.
#[derive(Default)]
pub struct State {
    usb: Mutex<Option<(Instant, Vec<Usb>)>>,
    #[cfg(target_os = "linux")]
    fwupd: Arc<Mutex<fwupd::Fwupd>>,
}

impl State {
    /// Meanwhile nobody else must talk to the devices.
    pub fn writing(&self) -> bool {
        #[cfg(target_os = "linux")]
        return lock(&self.fwupd).writing();
        #[cfg(not(target_os = "linux"))]
        false
    }
}

/// What is plugged in. It opens nothing.
fn plugged() -> Result<Vec<Usb>> {
    let api = device::hid().map_err(|e| Error::Rejected(e.to_string()))?;
    let mut out: Vec<Usb> = vec![];
    for d in api.device_list() {
        let (id, name) = ((d.vendor_id(), d.product_id()), d.product_string().unwrap_or_default().trim());
        match out.iter_mut().find(|u| u.id == id) {
            // Not all of its interfaces have to say its name.
            Some(u) if u.name.is_empty() => u.name = name.into(),
            Some(_) => {}
            None => out.push(Usb { id, name: name.into(), release: d.release_number() }),
        }
    }
    Ok(out)
}

/// The ids of a device of ours always start with those of its USB.
fn usb_id(id: &str) -> Option<Id> {
    let hex = |s: &str| (s.len() == 4).then(|| u16::from_str_radix(s, 16).ok()).flatten();
    let mut parts = id.split('-');
    Some((hex(parts.next()?)?, hex(parts.next()?)?))
}

fn entry(name: &str, id: Option<Id>, firmware: Option<&str>, usb: &[Usb]) -> Value {
    let release = usb.iter().find(|u| Some(u.id) == id).map(|u| u.release).filter(|r| *r != 0).map(|r| format!("{:x}.{:02x}", r >> 8, r & 0xff));
    let maker = links::find(name, id);
    json!({
        "name": name, "id": id.map(|(v, p)| format!("{v:04x}:{p:04x}")),
        "version": firmware.map(str::to_string).or(release), "usb": firmware.is_none(),
        "maker": maker.map(|m| m.names[0]), "url": maker.map(|m| m.url), "front": maker.is_some_and(|m| m.front),
    })
}

/// Ours first, then the cameras and then whatever else is plugged in from a maker we know.
fn list(ours: &[(String, String, Option<String>)], cameras: &[(String, Option<Id>)], usb: &[Usb]) -> Vec<Value> {
    let mut seen: BTreeSet<Id> = BTreeSet::new();
    let mut out = vec![];
    for (id, name, firmware) in ours {
        let id = usb_id(id);
        seen.extend(id);
        out.push(entry(name, id, firmware.as_deref(), usb));
    }
    for (name, id) in cameras {
        if id.is_none_or(|id| seen.insert(id)) {
            out.push(entry(name, *id, None, usb));
        }
    }
    for u in usb.iter().filter(|u| links::known(u.id.0) && !seen.contains(&u.id)) {
        let maker = links::find(&u.name, Some(u.id)).map_or("", |m| m.names[0]);
        out.push(entry(if u.name.is_empty() { maker } else { &u.name }, Some(u.id), None, usb));
    }
    out
}

/// On startup and when the section is turned on. It must return at once.
pub fn begin(_: &Arc<Service>) {}

/// When the section is turned off and on the way out. An update in progress belongs to fwupd, and goes on.
pub fn end(s: &Service) {
    *lock(&s.parts.firmware.usb) = None;
    #[cfg(target_os = "linux")]
    fwupd::forget(&s.parts.firmware.fwupd);
}

/// What the page shows. Only asked for while the page is open.
pub fn view(s: &Arc<Service>) -> Result<Value> {
    let ours: Vec<_> = s.views().into_iter().map(|(id, v)| {
        let firmware = v.settings.iter().find(|s| s.id == "firmware").and_then(|s| s.value.as_str()).map(str::to_string);
        (id, v.name, firmware)
    }).collect();
    let mut kept = lock(&s.parts.firmware.usb);
    if kept.as_ref().is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(15)) {
        *kept = Some((Instant::now(), plugged()?));
    }
    let cameras = if s.ui().has("cameras") { cameras::connected() } else { vec![] };
    let devices = list(&ours, &cameras, kept.as_ref().map_or(&[], |k| &k.1));
    #[cfg(target_os = "linux")]
    let fwupd = lock(&s.parts.firmware.fwupd).view();
    #[cfg(not(target_os = "linux"))]
    let fwupd = Value::Null;
    Ok(json!({ "devices": devices, "fwupd": fwupd }))
}

/// An order of the page. `do` says which.
pub fn act(s: &Arc<Service>, v: &Value) -> Result<()> {
    match v["do"].as_str() {
        Some("read") => {
            *lock(&s.parts.firmware.usb) = None;
            Ok(())
        }
        #[cfg(target_os = "linux")]
        Some("check") => fwupd::check(&s.parts.firmware.fwupd),
        #[cfg(target_os = "linux")]
        Some("install") => {
            let text = |k: &str| v[k].as_str().unwrap_or_default();
            fwupd::install(&s.parts.firmware.fwupd, text("id"), [text("name"), text("from"), text("version")])
        }
        _ => invalid("unknown order"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_of_each_one() {
        let usb = |id, name: &str, release| Usb { id, name: name.into(), release };
        let plugged = [usb((0x1532, 0x02a6), "", 0x0200), usb((0x046d, 0xc547), "USB Receiver", 0x0402), usb((0x057e, 0x2009), "Pro Controller", 0x0210), usb((0x1234, 1), "Scale", 0x0100), usb((0x2dc8, 0x3106), "", 0)];
        let ours = [("1532-02a6-x".to_string(), "Razer Huntsman V3 Pro".to_string(), Some("1.4".to_string())), ("046d-4099-01-pro".into(), "PRO X".into(), None)];
        let cameras = [("Razer Kiyo Pro".to_string(), Some((0x1532, 0x0e05)))];
        let all = list(&ours, &cameras, &plugged);
        let brief: Vec<_> = all.iter().map(|d| (d["name"].as_str().unwrap(), d["version"].as_str(), d["usb"].as_bool().unwrap(), d["maker"].as_str().unwrap())).collect();
        assert_eq!(brief, [
            ("Razer Huntsman V3 Pro", Some("1.4"), false, "Razer"),
            ("PRO X", None, true, "Logitech"),
            ("Razer Kiyo Pro", None, true, "Razer"),
            ("USB Receiver", Some("4.02"), true, "Logitech"),
            ("Pro Controller", Some("2.10"), true, "Nintendo"),
            ("8BitDo", None, true, "8BitDo"),
        ]);
    }

    #[test]
    fn ids_that_are_not_usb() {
        assert_eq!(usb_id("046d-c08b-ff-g502"), Some((0x046d, 0xc08b)));
        for bad in ["", "046d", "46d-c08b", "laptop-046d-c08b", "é46-c08b"] {
            assert_eq!(usb_id(bad), None, "{bad}");
        }
    }
}
