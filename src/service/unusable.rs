// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! What this program knows but could not open, and why. What it does not know is in `simple`.

use crate::{device::Error, simple::{Id, Seen, models, named}};
use serde::Serialize;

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

/// One for each model. `links` are the connections of the drivers, each with what went wrong.
pub(super) fn list(seen: &[Seen], links: &[(Id, Option<Why>)]) -> Vec<Unusable> {
    models(seen).into_iter().filter_map(|(id, all)| {
        // With one that works, the model is attended to.
        let why = *links.iter().filter(|l| l.0 == id).map(|l| l.1).collect::<Option<Vec<_>>>()?.first()?;
        Some(Unusable { id: format!("{:04x}:{:04x}", id.0, id.1), name: named(id, &all), why })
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

pub(super) fn code(text: &str) -> Option<i32> {
    text.rsplit_once("(os error ").and_then(|(_, n)| n.split(')').next()?.parse().ok())
}

/// The number of the error is the same in every language.
fn reason(text: &str, windows: bool) -> Why {
    match code(text) {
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

    #[test]
    fn one_for_each_device_and_only_what_failed() {
        let seen = |vid, pid, name: &str| [(1, 6), (0xff00, 1)].map(|(page, usage)| Seen { id: (vid, pid), page, usage, bus: hidapi::BusType::Usb, interface: 0, name: name.into() });
        let all = [seen(0x1532, 0xfff0, "Razer Future Board"), seen(0x1532, 0x02a7, "Razer Huntsman V3 Pro TKL"), seen(0x1038, 0x22a1, "Arctis Nova 7"), seen(0x1234, 1, "")].concat();
        let links = [((0x1532, 0x02a7), Some(Why::Busy)), ((0x1532, 0x02a7), None), ((0x1038, 0x22a1), Some(Why::Busy)), ((0x1234, 1), Some(Why::Permission))];
        let found = list(&all, &links);
        let brief: Vec<_> = found.iter().map(|u| (u.id.as_str(), u.name.as_str(), u.why)).collect();
        assert_eq!(brief, [("1038:22a1", "SteelSeries Arctis Nova 7", Why::Busy), ("1234:0001", "1234:0001", Why::Permission)]);
        assert!(list(&[], &links).is_empty());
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
