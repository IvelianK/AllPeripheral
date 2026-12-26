// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! What is plugged in and cannot be set up, and why. It opens nothing.

use crate::{controllers, device::Error, firmware::links};
use hidapi::{BusType, DeviceInfo};
use serde::Serialize;
use std::collections::BTreeMap;

type Id = (u16, u16);

/// A collection of a device, as the system lists it.
#[derive(Clone)]
pub(super) struct Seen {
    id: Id,
    page: u16,
    usage: u16,
    bus: BusType,
    name: String,
}

impl Seen {
    pub fn new(d: &DeviceInfo) -> Self {
        // Over Bluetooth its owner may have named it.
        let name = d.product_string().filter(|_| matches!(d.bus_type(), BusType::Usb)).filter(|n| !d.serial_number().is_some_and(|s| s.len() > 3 && n.contains(s)));
        let name = name.unwrap_or_default().chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().into();
        Seen { id: (d.vendor_id(), d.product_id()), page: d.usage_page(), usage: d.usage(), bus: d.bus_type(), name }
    }
}

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub(super) enum Why {
    Unsupported,
    Busy,
    Permission,
    Failed,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Unusable {
    /// `1532:0099`.
    id: String,
    name: String,
    why: Why,
}

/// Makers of ours that also make simple keyboards, or only things that are set up elsewhere: Dell, Microsoft, Nintendo, 8BitDo, Elgato, Anker, Insta360 and OBSBOT.
const OTHERS: [u16; 8] = [0x413c, 0x045e, 0x057e, 0x2dc8, 0x0fd9, 0x291a, 0x2e1a, 0x3564];

/// Whether something this program is for, going by what it says of itself.
fn peripheral(id: Id, all: &[&Seen]) -> bool {
    let name = all.iter().map(|s| s.name.to_lowercase()).collect::<Vec<_>>().join(" ");
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let is = |page, usages: &[u16]| all.iter().any(|s| s.page == page && usages.contains(&s.usage));
    // The programs of the makers add devices that do not exist: those hang from no real bus.
    let real = all.iter().any(|s| matches!(s.bus, BusType::Usb | BusType::Bluetooth));
    let controller = is(1, &[4, 5]) || controllers::known(id);
    // Logitech keeps these numbers for its cameras.
    let camera = has(&["camera", "webcam"]) || (id.0 == 0x046d && (0x0800..=0x09ff).contains(&id.1));
    let sound = all.iter().any(|s| s.page == 0x0b) || has(&["headset", "headphone", "earbud"]);
    real && !controller && !camera && !has(&["hub", "dock", "virtual", "monitor"]) && (is(1, &[2, 6, 7]) || sound)
}

fn named((vid, pid): Id, all: &[&Seen]) -> String {
    let name = all.iter().map(|s| s.name.as_str()).find(|n| !n.is_empty()).unwrap_or_default();
    match links::find("", Some((vid, pid))).filter(|_| links::find(name, None).is_none()) {
        Some(maker) => format!("{} {name}", maker.names[0]).trim().into(),
        None if name.is_empty() => format!("{vid:04x}:{pid:04x}"),
        None => name.into(),
    }
}

/// One for each model. `links` are the connections of the drivers, each with what went wrong; `shown`, the names of the devices on view.
pub(super) fn list(seen: &[Seen], links: &[(Id, Option<Why>)], shown: &[String]) -> Vec<Unusable> {
    let mut models: BTreeMap<Id, Vec<&Seen>> = BTreeMap::new();
    seen.iter().for_each(|s| models.entry(s.id).or_default().push(s));
    models.into_iter().filter_map(|(id, all)| {
        let mut mine = links.iter().filter(|l| l.0 == id).map(|l| l.1).peekable();
        let why = if mine.peek().is_some() {
            // With one that works, the model is attended to.
            mine.collect::<Option<Vec<_>>>()?[0]
        } else if links::known(id.0) && !OTHERS.contains(&id.0) && peripheral(id, &all) {
            Why::Unsupported
        } else {
            return None;
        };
        let name = named(id, &all);
        // The cable of a mouse that is also here through its receiver.
        let twice = why == Why::Unsupported && shown.iter().any(|s| s.eq_ignore_ascii_case(&name));
        (!twice).then(|| Unusable { id: format!("{:04x}:{:04x}", id.0, id.1), name, why })
    }).collect()
}

/// Why a device did not open. One that is off or asleep is not a problem.
pub(super) fn why(e: &Error) -> Option<Why> {
    match e {
        Error::Offline => None,
        Error::Io(text) => Some(reason(text, cfg!(windows))),
        _ => Some(Why::Unsupported),
    }
}

/// The number of the error is the same in every language.
fn reason(text: &str, windows: bool) -> Why {
    let code = text.rsplit_once("(os error ").and_then(|(_, n)| n.split(')').next()?.parse::<u32>().ok());
    match code {
        // Denied or shared: on Windows it takes no permission, so somebody else has it.
        Some(5 | 32) if windows => Why::Busy,
        Some(1 | 13) if !windows => Why::Permission,
        Some(16) if !windows => Why::Busy,
        _ if text.contains("0xE00002C5") => Why::Busy,
        _ if text.contains("0xE00002E2") => Why::Permission,
        _ => Why::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(vid: u16, pid: u16, at: &[(u16, u16)], name: &str) -> Vec<Seen> {
        at.iter().map(|(page, usage)| Seen { id: (vid, pid), page: *page, usage: *usage, bus: BusType::Usb, name: name.into() }).collect()
    }

    const KEYBOARD: &[(u16, u16)] = &[(1, 6), (0x0c, 1), (1, 2), (0xff00, 1)];

    #[test]
    fn one_for_each_device_and_only_what_nobody_attends_to() {
        let all = [
            seen(0x1532, 0xfff0, KEYBOARD, "Razer Future Board"),
            seen(0x046d, 0xc0ff, &[(1, 2)], "G999 Mouse"),
            // Attended to, off or with one of its two connections in use.
            seen(0x1532, 0x02a7, KEYBOARD, "Razer Huntsman V3 Pro TKL"),
            // Ours, and it did not open.
            seen(0x1038, 0x22a1, &[(0xffc0, 1)], "Arctis Nova 7"),
            seen(0x1234, 0x0001, &[(0xff60, 0x61)], ""),
        ].concat();
        let links = [((0x1532, 0x02a7), Some(Why::Busy)), ((0x1532, 0x02a7), None), ((0x1038, 0x22a1), Some(Why::Busy)), ((0x1234, 1), Some(Why::Permission))];
        let found = list(&all, &links, &[]);
        let brief: Vec<_> = found.iter().map(|u| (u.id.as_str(), u.name.as_str(), u.why)).collect();
        assert_eq!(brief, [
            ("046d:c0ff", "Logitech G999 Mouse", Why::Unsupported),
            ("1038:22a1", "SteelSeries Arctis Nova 7", Why::Busy),
            ("1234:0001", "1234:0001", Why::Permission),
            ("1532:fff0", "Razer Future Board", Why::Unsupported),
        ]);
        assert!(list(&[], &links, &[]).is_empty());
        // By cable, a mouse that is already on view through its receiver.
        assert_eq!(list(&all[..4], &[], &["razer future board".into()]), []);
    }

    #[test]
    fn no_false_alarms() {
        let mut fake = seen(0x046d, 0xc232, KEYBOARD, "");
        fake.iter_mut().for_each(|s| s.bus = BusType::Unknown);
        for quiet in [
            fake,
            seen(0x046d, 0xc232, KEYBOARD, "Logitech Gaming Virtual Keyboard"),
            seen(0x1b1c, 0x0fff, KEYBOARD, "Corsair USB HUB"),
            seen(0x1532, 0x0fff, KEYBOARD, "Razer Mouse Dock"),
            seen(0x046d, 0x085e, &[(0x0b, 5)], "Logitech BRIO"),
            seen(0x1532, 0x0a14, &[(1, 5), (1, 6)], "Razer Wolverine"),
            // Lights of a motherboard, a cooler and a pad of buttons.
            seen(0x0b05, 0x19af, &[(0xff72, 0xa1)], "AURA LED Controller"),
            seen(0x1e71, 0x2007, &[(0xff00, 1)], "NZXT Kraken"),
            seen(0x0fd9, 0x0080, &[(0x0c, 1)], "Stream Deck"),
            seen(0x413c, 0x2113, KEYBOARD, "Dell KB216 Wired Keyboard"),
            // Nobody we know, or a chip that many brands use.
            seen(0x1234, 0x0001, KEYBOARD, "Keyboard"),
            seen(0x258a, 0x0fff, KEYBOARD, "Gaming Keyboard"),
        ] {
            assert_eq!(list(&quiet, &[], &[]), [], "{}", quiet[0].name);
        }
    }

    #[test]
    fn over_bluetooth_only_the_brand() {
        let mut all = seen(0x046d, 0xb0ff, &[(1, 2)], "");
        all[0].bus = BusType::Bluetooth;
        assert_eq!(list(&all, &[], &[]), [Unusable { id: "046d:b0ff".into(), name: "Logitech".into(), why: Why::Unsupported }]);
    }

    #[test]
    fn reasons() {
        assert_eq!(why(&Error::Offline), None);
        assert_eq!(why(&Error::Rejected("another protocol".into())), Some(Why::Unsupported));
        for (text, windows, want) in [
            ("Acceso denegado. (os error 5)", true, Why::Busy),
            ("The process cannot access the file. (os error 32)", true, Why::Busy),
            ("hidapi error: failed to open device with path /dev/hidraw0: Permission denied (os error 13)", false, Why::Permission),
            ("Device or resource busy (os error 16)", false, Why::Busy),
            ("I/O error (os error 5)", false, Why::Failed),
            ("(os error ", true, Why::Failed),
            ("", true, Why::Failed),
            ("failed to open IOHIDDevice: (0xE00002C5) exclusive access", false, Why::Busy),
        ] {
            assert_eq!(reason(text, windows), want, "{text}");
        }
    }
}
