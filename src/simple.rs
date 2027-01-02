// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Every other keyboard, mouse and headset. This program cannot change anything in them and never opens them, but their keys can
//! launch what it does, like those of the devices it knows that keep no functions of their own.

use crate::{controllers, device::{Form, Key, Kind, Setting}, firmware::links as makers, keyboards, keys, usages};
use hidapi::{BusType, DeviceInfo};
use serde_json::json;
use std::{collections::BTreeMap, sync::LazyLock};

pub type Id = (u16, u16);

/// A collection of a device, as the system lists it.
#[derive(Clone)]
pub struct Seen {
    pub id: Id,
    pub page: u16,
    pub usage: u16,
    pub bus: BusType,
    pub interface: i32,
    pub name: String,
}

impl Seen {
    pub fn new(d: &DeviceInfo) -> Self {
        // Over Bluetooth its owner may have named it.
        let name = d.product_string().filter(|_| matches!(d.bus_type(), BusType::Usb)).filter(|n| !d.serial_number().is_some_and(|s| s.len() > 3 && n.contains(s)));
        let name = name.unwrap_or_default().chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().into();
        Seen { id: (d.vendor_id(), d.product_id()), page: d.usage_page(), usage: d.usage(), bus: d.bus_type(), interface: d.interface_number(), name }
    }
}

/// They only make what is set up elsewhere, or what types by itself: Nintendo, 8BitDo, Elgato, Anker, Insta360, OBSBOT and Yubico.
const OTHERS: [u16; 7] = [0x057e, 0x2dc8, 0x0fd9, 0x291a, 0x2e1a, 0x3564, 0x1050];
const NOT_THESE: [&str; 15] = ["hub", "dock", "virtual", "monitor", "camera", "webcam", "scanner", "barcode", "yubikey", "security key", "kvm", "tablet", "remote", "controller", "gamepad"];

/// What it is, going by what it says of itself: a receiver can be a keyboard and a mouse.
fn kinds(id: Id, all: &[&Seen]) -> Vec<&'static str> {
    let name = all.iter().map(|s| s.name.to_lowercase()).collect::<Vec<_>>().join(" ");
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    let is = |page, usages: &[u16]| all.iter().any(|s| s.page == page && usages.contains(&s.usage));
    // The programs of the makers add devices that do not exist: those hang from no real bus.
    let real = all.iter().any(|s| matches!(s.bus, BusType::Usb | BusType::Bluetooth));
    // Logitech keeps these numbers for its cameras.
    let camera = id.0 == 0x046d && (0x0800..=0x09ff).contains(&id.1);
    let pen = is(0x0d, &[1, 2]);
    if !real || camera || pen || OTHERS.contains(&id.0) || is(1, &[4, 5]) || controllers::known(id) || has(&NOT_THESE) {
        return vec![];
    }
    let (keyboard, mouse) = (is(1, &[6, 7]), is(1, &[2]));
    let called = has(&["headset", "headphone", "earphone", "earbud"]);
    if called || !keyboard && !mouse && (all.iter().any(|s| s.page == 0x0b) || is(0x0c, &[1]) && has(&["audio", "sound"])) {
        return vec!["headset"];
    }
    let both = || [("keyboard", keyboard), ("mouse", mouse)].into_iter().filter(|k| k.1).map(|k| k.0).collect();
    match (has(&["keyboard", "keypad", "numpad"]), has(&["mouse", "mice", "trackball"])) {
        (true, false) if keyboard => vec!["keyboard"],
        (false, true) if mouse => vec!["mouse"],
        (true, true) => both(),
        _ if has(&["receiver", "dongle", "2.4g", "wireless"]) => both(),
        // A keyboard can also be a mouse, and the other way round: it starts with what it is.
        _ => {
            let first = all.iter().filter(|s| s.page == 1 && matches!(s.usage, 2 | 6 | 7)).min_by_key(|s| (s.interface, s.usage == 2));
            first.map(|s| if s.usage == 2 { "mouse" } else { "keyboard" }).into_iter().collect()
        }
    }
}

pub fn named((vid, pid): Id, all: &[&Seen]) -> String {
    let name = all.iter().map(|s| s.name.as_str()).find(|n| !n.is_empty()).unwrap_or_default();
    match makers::find("", Some((vid, pid))).filter(|_| makers::find(name, None).is_none()) {
        Some(maker) => format!("{} {name}", maker.names[0]).trim().into(),
        None if name.is_empty() => format!("{vid:04x}:{pid:04x}"),
        None => name.into(),
    }
}

/// The collections of each model.
pub fn models(seen: &[Seen]) -> BTreeMap<Id, Vec<&Seen>> {
    let mut models: BTreeMap<Id, Vec<&Seen>> = BTreeMap::new();
    seen.iter().for_each(|s| models.entry(s.id).or_default().push(s));
    models
}

/// Number, name and category of those that are not in `taken`, one for each thing they are.
pub fn found(seen: &[Seen], taken: &[Id]) -> Vec<(String, String, &'static str)> {
    let all = models(seen).into_iter().filter(|(id, _)| !taken.contains(id));
    all.flat_map(|(id, all)| kinds(id, &all).into_iter().map(move |kind| (format!("{:04x}-{:04x}-simple-{kind}", id.0, id.1), named(id, &all), kind)).collect::<Vec<_>>()).collect()
}

/// The key each one sends, or zero if it launches nothing by itself.
fn sending(mut keys: Vec<Key>) -> Vec<Key> {
    for k in &mut keys {
        // The last one is not that of a US keyboard, which no shortcut can take.
        k.sends = Some(keyboards::usages(k.id).last().copied().filter(|u| *u < usages::MODIFIERS).unwrap_or(0));
    }
    keys
}

fn controls(all: Vec<usages::Usage>, form: Form) -> Vec<Key> {
    all.into_iter().zip(0u8..).map(|(u, i)| Key { form, sends: Some(u.key), ..Key::new(u.key, crate::device::intern(&u.label), 0u8, i as f32 * 2.5, 2.5) }).collect()
}

/// The keys of a device that can launch something, if it does not keep functions of its own. They hold nothing: they are shortcuts.
pub fn launchers(category: &str, settings: &[Setting]) -> Option<Setting> {
    static BOARD: LazyLock<Vec<Key>> = LazyLock::new(|| {
        let mut keys = keys::all();
        keys::arrange(&mut keys, keys::slots(keys::Board::Full), None);
        sending(keys)
    });
    if settings.iter().any(|s| matches!(s.kind, Kind::KeyMap { .. }) || s.group == "Buttons") {
        return None;
    }
    let keys = match category {
        "keyboard" => settings.iter().find_map(|s| match &s.kind {
            Kind::Effect { keys, .. } | Kind::KeyTravel { keys, .. } if keys.len() > 20 => Some(sending(keys.clone())),
            _ => None,
        }).unwrap_or_else(|| BOARD.clone()),
        "mouse" => controls(usages::mouse(), Form::Key),
        "headset" => controls(usages::media().into_iter().filter(|u| u.group == "Media").collect(), Form::Key),
        _ => vec![],
    };
    (!keys.is_empty()).then(|| Setting { id: "launch", group: "Buttons", label: "Macros, shortcuts and scenes".into(), kind: Kind::KeyMap { keys, actions: vec![], layers: vec!["Normal"], combo: "none" }, value: json!({}), help: "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(vid: u16, pid: u16, at: &[(i32, u16, u16)], name: &str) -> Vec<Seen> {
        at.iter().map(|&(interface, page, usage)| Seen { id: (vid, pid), page, usage, bus: BusType::Usb, interface, name: name.into() }).collect()
    }
    const KEYBOARD: &[(i32, u16, u16)] = &[(0, 1, 6), (1, 0x0c, 1), (1, 1, 2), (2, 0xff00, 1)];
    const MOUSE: &[(i32, u16, u16)] = &[(0, 1, 2), (1, 1, 6), (1, 0x0c, 1)];

    #[test]
    fn whatever_the_brand() {
        for (all, name, want) in [
            (seen(0x1b1c, 0x0a00, KEYBOARD, "Vengeance K60"), "Corsair Vengeance K60", &["keyboard"][..]),
            (seen(0x258a, 0x0fff, KEYBOARD, "Gaming Keyboard"), "Gaming Keyboard", &["keyboard"]),
            (seen(0x1234, 1, KEYBOARD, ""), "1234:0001", &["keyboard"]),
            (seen(0x1234, 1, MOUSE, "USB Device"), "USB Device", &["mouse"]),
            (seen(0x1234, 1, KEYBOARD, "USB Gaming Mouse"), "USB Gaming Mouse", &["mouse"]),
            (seen(0x1234, 1, KEYBOARD, "2.4G Receiver"), "2.4G Receiver", &["keyboard", "mouse"]),
            (seen(0x1234, 1, &[(0, 1, 6)], "Wireless Device"), "Wireless Device", &["keyboard"]),
            (seen(0x0d8c, 0x0014, &[(3, 0x0c, 1)], "USB Audio Device"), "USB Audio Device", &["headset"]),
            (seen(0x1234, 1, &[(3, 0x0b, 5)], "Thing"), "Thing", &["headset"]),
        ] {
            let got = found(&all, &[]);
            assert!(got.iter().all(|f| f.1 == name && f.0.ends_with(f.2)), "{got:?}");
            assert_eq!(got.iter().map(|f| f.2).collect::<Vec<_>>(), want, "{name}");
            assert!(found(&all, &[all[0].id]).is_empty());
        }
    }

    #[test]
    fn what_is_not_one() {
        let mut fake = seen(0x046d, 0xc232, KEYBOARD, "");
        fake.iter_mut().for_each(|s| s.bus = BusType::Unknown);
        let mut pen = seen(0x1234, 2, MOUSE, "");
        pen.extend(seen(0x1234, 2, &[(1, 0x0d, 2)], ""));
        for quiet in [
            fake, pen,
            seen(0x046d, 0xc232, KEYBOARD, "Logitech Gaming Virtual Keyboard"),
            seen(0x1b1c, 0x0fff, KEYBOARD, "Corsair USB HUB"),
            seen(0x1532, 0x0fff, KEYBOARD, "Razer Mouse Dock"),
            seen(0x046d, 0x085e, &[(0, 0x0b, 5)], "Logitech BRIO"),
            seen(0x1532, 0x0a14, &[(0, 1, 5), (0, 1, 6)], "Razer Wolverine"),
            seen(0x1050, 0x0407, &[(0, 1, 6)], "YubiKey OTP"),
            seen(0x1234, 3, &[(0, 1, 6)], "Barcode Scanner"),
            // Lights of a motherboard, a cooler, a pad of buttons and a microphone.
            seen(0x0b05, 0x19af, &[(0, 0xff72, 0xa1)], "AURA LED Controller"),
            seen(0x1e71, 0x2007, &[(0, 0xff00, 1)], "NZXT Kraken"),
            seen(0x0fd9, 0x0080, &[(0, 0x0c, 1)], "Stream Deck"),
            seen(0x1234, 4, &[(0, 0x0c, 1)], "USB Microphone"),
        ] {
            assert!(found(&quiet, &[]).is_empty(), "{}", quiet[0].name);
        }
    }

    #[test]
    fn keys_that_launch() {
        let keys = |category, settings: &[Setting]| launchers(category, settings).map(|s| { let Kind::KeyMap { keys, .. } = s.kind else { panic!() }; keys });
        let all = keys("keyboard", &[]).unwrap();
        let sends = |label: &str| all.iter().find(|k| k.label == label).unwrap().sends;
        assert_eq!([sends("A"), sends("F5"), sends("Shift")], [Some(4), Some(0x3e), Some(0)]);
        let known: Vec<u8> = usages::all().iter().map(|u| u.key).collect();
        assert!(all.len() > 100 && all.iter().all(|k| matches!(k.sends, Some(u) if u == 0 || u != 0x31 && known.contains(&u))));
        assert_eq!(keys("mouse", &[]).map_or(0, |k| k.len()), usages::mouse().len());
        // Those that keep functions of their own do it better.
        let own = Setting { id: "buttons", group: "Buttons", label: "".into(), kind: Kind::Info, value: serde_json::Value::Null, help: "" };
        assert!(keys("mouse", &[own]).is_none() && keys("deck", &[]).is_none());
    }
}
