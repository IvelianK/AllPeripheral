// SPDX-FileCopyrightText: 2021 Edbgon
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Logitech X56, joystick and throttle: their light. Protocol per OpenRGB (GPL-2.0-or-later).

use super::*;

const VID: u16 = 0x0738;
const MODELS: [(u16, &str); 2] = [(0x2221, "Logitech X56 joystick"), (0xa221, "Logitech X56 throttle")];
#[cfg(test)]
pub const COUNT: usize = MODELS.len();
const OFF: EffectOpt = EffectOpt { value: "off", label: "Off", colors: 0, speed: false, direction: false, keys: false, exact: false };
const EFFECTS: [EffectOpt; 2] = [OFF, EffectOpt { value: "static", label: "Static", colors: 1, ..OFF }];
/// Report with the brightness and the color.
const LIGHT: u8 = 9;

/// Each one shows up with usages 1 and 3.
pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    let ours = |d: &&DeviceInfo| d.vendor_id() == VID && (d.interface_number(), d.usage_page(), d.usage()) == (2, 0xff00, 1);
    MODELS.iter().filter_map(move |m| all.iter().filter(ours).find(|d| d.product_id() == m.0)).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let (pid, name) = *MODELS.iter().find(|m| m.0 == d.product_id()).ok_or(Error::Offline)?;
    let io = crate::keyboards::with_report(api, all, d, LIGHT).map_or_else(|| open_path(api, d), Ok)?;
    Ok(vec![Box::new(X56 { io, pid, name, color: None, level: 100 })])
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, &'static str, Vec<&'static str>)> {
    MODELS.iter().map(|m| (VID, m.0, m.1, vec!["light"]))
}

#[cfg(test)]
pub fn fake(i: usize, io: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(X56 { io, pid: MODELS[i].0, name: MODELS[i].1, color: None, level: 100 })
}

struct X56<P: Port> {
    io: P,
    pid: u16,
    name: &'static str,
    /// What was last sent, because it goes along with the brightness.
    color: Option<[u8; 3]>,
    level: u8,
}

impl<P: Port> X56<P> {
    fn light(&self, [r, g, b]: [u8; 3], level: u8) -> Result<()> {
        for head in [&[LIGHT, 0, 2, level][..], &[LIGHT, 0, 3, r, g, b], &[1, 1]] {
            let mut report = [0; 64];
            report[..head.len()].copy_from_slice(head);
            self.io.feature(&report)?;
        }
        Ok(())
    }
}

impl<P: Port> Driver for X56<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.pid)
    }
    fn name(&self) -> String {
        self.name.into()
    }
    fn category(&self) -> &'static str {
        CATEGORY
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let mut level = percent("brightness", "Lighting", "Brightness", Value::Null);
        level.help = "Sent along with the effect: choose one first.";
        Ok(vec![setting("effect", "Lighting", "Effect", Kind::Effect { options: EFFECTS.to_vec(), keys: vec![] }, Value::Null), level])
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match id {
            "effect" => {
                let color = look(&EFFECTS, v)?.1.first().copied().unwrap_or_default();
                self.light(color, self.level)?;
                self.color = Some(color);
            }
            "brightness" => {
                let level = number(v, 0.0, 100.0)?.round() as u8;
                let Some(color) = self.color else { return invalid("choose an effect first: brightness is sent with it") };
                self.light(color, level)?;
                self.level = level;
            }
            _ => return invalid("unknown setting"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<Vec<Vec<u8>>>>);

    impl Port for Fake {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn feature(&self, d: &[u8]) -> Result<()> {
            assert_eq!(d.len(), 64);
            self.0.borrow_mut().push(d[..6].to_vec());
            Ok(())
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
    }

    #[test]
    fn light() {
        let f = Fake::default();
        let mut d = fake(0, f.clone());
        assert!(d.write("brightness", &json!(50)).is_err());
        d.write("effect", &json!({ "effect": "static", "colors": ["#010203"] })).unwrap();
        d.write("brightness", &json!(50)).unwrap();
        let sent = |level| [vec![9, 0, 2, level, 0, 0], vec![9, 0, 3, 1, 2, 3], vec![1, 1, 0, 0, 0, 0]];
        assert_eq!(*f.0.borrow(), [sent(100), sent(50)].concat());
        crate::fuzz::contract(&mut *d, &[]);
    }
}
