// SPDX-FileCopyrightText: 2026 jake
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins, versions and the originals' MIT licenses: THIRD_PARTY.md.
//! ASUS ROG Falchion Ace 75 HE: actuation, besides the lights of `asus`. Protocol per omarchy-support-for-rog-falchion-ace-75-he
//! (MIT), tried on a real one. Rapid Trigger only changes with the switch on the keyboard.

use super::{asus_azoth::{SAVE, ask}, *};

const TRAVEL: &str = "travel";
/// Hundredths of a millimeter.
const RANGE: std::ops::RangeInclusive<u16> = 10..=350;

pub fn known(m: &Model) -> bool {
    (m.vid, m.pid) == (0x0b05, 0x1c7d)
}

pub struct Ace<P: Port>(pub Lights<P>);

impl<P: Port> Ace<P> {
    fn travel(&self) -> Result<u16> {
        ask(&self.0.io, &[0x25, 5]).map(|r| u16::from_le_bytes([r[4], r[5]]))
    }
}

impl<P: Port> Driver for Ace<P> {
    fn id(&self) -> String {
        self.0.id()
    }
    fn name(&self) -> String {
        self.0.name()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let now = self.travel()?;
        let value = if RANGE.contains(&now) { json!(now as f64 / 100.0) } else { Value::Null };
        let mut out = vec![Setting { id: TRAVEL, group: "Keys", label: "Actuation".into(), kind: Kind::Range { min: 0.1, max: 3.5, step: 0.01, unit: "mm" }, value, help: "" }];
        out.extend(self.0.read()?);
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if id != TRAVEL {
            return self.0.write(id, v);
        }
        let n = (number(v, 0.1, 3.5)? * 100.0).round() as u16;
        let [low, high] = n.to_le_bytes();
        self.0.io.write(&packet(65, &[(1, &[0x51, 0x50, 0, 0, low, high])]))?;
        self.0.io.pause(60);
        if self.travel()? != n {
            return Err(Error::Rejected("the keyboard did not confirm the change".into()));
        }
        ask(&self.0.io, &SAVE).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    /// Actuation, whether it refuses changes and what it received.
    type State = (u16, bool, Vec<Vec<u8>>);
    #[derive(Clone)]
    struct Fake(Rc<RefCell<State>>);

    impl Port for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            if b[1..3] == [0x51, 0x50] && !s.1 {
                s.0 = u16::from_le_bytes([b[5], b[6]]);
            }
            s.2.push(b[1..].to_vec());
            Ok(())
        }
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            let s = self.0.borrow();
            let Some(last) = s.2.last().filter(|_| ms > 0) else { return Ok(0) };
            b[..2].copy_from_slice(&last[..2]);
            b[4..6].copy_from_slice(&s.0.to_le_bytes());
            Ok(64)
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    #[test]
    fn actuation_and_lights() {
        let f = Fake(Rc::new(RefCell::new((200, false, vec![]))));
        let model = MODELS.iter().find(|m| known(m)).unwrap();
        let mut k = Ace(Lights::new(model, f.clone(), 0));
        assert_eq!(k.read().unwrap()[0].value, json!(2.0));
        f.0.borrow_mut().2.clear();
        k.write(TRAVEL, &json!(3.5)).unwrap();
        let sent: Vec<_> = f.0.borrow_mut().2.drain(..).map(|p| p[..6].to_vec()).collect();
        assert_eq!(sent, [[0x51, 0x50, 0, 0, 0x5e, 1], [0x25, 5, 0, 0, 0, 0], [0x50, 0x55, 0, 0, 0, 0]]);
        for bad in [json!(0), json!(3.6), json!("1"), json!(null)] {
            assert!(k.write(TRAVEL, &bad).is_err() && f.0.borrow().2.is_empty(), "{bad}");
        }
        k.write("effect", &json!({ "effect": "breathing", "colors": ["#00b3b3"], "speed": 3 })).unwrap();
        assert_eq!(f.0.borrow().2[0][..13], [0x51, 0x2c, 1, 0, 8, 100, 16, 0, 2, 0, 0xb3, 0xb3, 0]);
        *f.0.borrow_mut() = (200, true, vec![]);
        assert!(k.write(TRAVEL, &json!(1)).is_err());
        assert!(f.0.borrow().2.iter().all(|p| p[..2] != SAVE), "nothing is saved if it did not change");
    }
}
