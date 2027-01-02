// SPDX-FileCopyrightText: 2020 Adam Honse (CalcProgrammer1)
// SPDX-FileCopyrightText: 2026 NGENUITY for Linux contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! HyperX Alloy Origins: onboard profile, brightness and game mode. Protocol per NGENUITY for Linux (GPL-3.0-or-later).
//!
//! The lights of its profiles, its functions and its macros are left out: they are written whole and cannot be read, so nothing could
//! restore them. The ones it shows while it receives colors touch no profile, and follow OpenRGB (GPL-2.0-or-later).

use super::*;

const IDS: [(u16, u16); 2] = [(0x03f0, 0x0591), (0x0951, 0x16e5)];
const NAME: &str = "HyperX Alloy Origins";
const MODEL: &Model = &Model { vid: 0x0951, pid: 0x16e5, name: NAME, at: (3, 0, 0), size: Size::Full, proto: Proto::Plain(hyperx::ORIGINS) };
const PROFILES: u8 = 3;
/// In use. It has the code that would belong to a fourth profile.
const CURRENT: u8 = 3;
const COMMIT: u8 = 2;
const READ: u8 = 0x26;
const WRITE: u8 = 0x27;

/// Bytes of a profile.
mod at {
    pub const ID: usize = 0;
    pub const GAME: usize = 4;
    pub const LOCKS: usize = 8;
    pub const BRIGHTNESS: usize = 12;
}

const PROFILE: &str = "origins_profile";
const BRIGHTNESS: &str = "origins_brightness";
const EFFECT: &str = "effect";
const GAME: &str = "origins_game";
const LOCKS: [(&str, &str, u8); 4] = [("origins_alt_tab", "Lock Alt+Tab", 1), ("origins_alt_f4", "Lock Alt+F4", 2), ("origins_shift_tab", "Lock Shift+Tab", 4), ("origins_ctrl_esc", "Lock Ctrl+Esc", 8)];

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let ours = IDS.contains(&(d.vendor_id(), d.product_id())) && fits((3, 0, 0), (d.interface_number(), d.usage_page(), d.usage()));
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    Ok(vec![Box::new(AlloyOrigins::new(crate::device::open(api, d).map_err(io)?))])
}

#[cfg(test)]
pub fn ids() -> impl Iterator<Item = (u16, u16)> {
    IDS.into_iter()
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    IDS.into_iter().map(|(v, p)| (v, p, NAME.into(), vec!["profile", "brightness", "game", "light", "keys"]))
}

#[cfg(test)]
pub fn fake(port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(AlloyOrigins::new(port))
}

struct AlloyOrigins<P: Port>(Lights<P>);

impl<P: Port> AlloyOrigins<P> {
    fn new(io: P) -> Self {
        AlloyOrigins(Lights::new(MODEL, io, 0))
    }

    fn send(&self, data: &[u8]) -> Result<()> {
        self.0.io.feature(&packet(65, &[(1, data)]))?;
        self.0.io.pause(10);
        Ok(())
    }

    fn receive(&self) -> Result<Vec<u8>> {
        let mut b = vec![0; 65];
        let n = self.0.io.get_feature(&mut b)?;
        if n < 65 { Err(Error::Offline) } else { Ok(b[1..].to_vec()) }
    }

    /// Waits until the keyboard repeats the command and accepts it.
    fn accepted(&self, command: u8) -> Result<()> {
        for _ in 0..20 {
            let r = self.receive()?;
            if r[..2] == [4, command] && r[3] == 1 {
                return Ok(());
            }
            self.0.io.pause(10);
        }
        Err(Error::Offline)
    }

    fn order(&self, command: u8) -> Result<()> {
        self.send(&[4, command, 0, 0, 0, 0, 0, 0, 1])?;
        self.accepted(command)
    }

    fn load(&self, slot: u8) -> Result<Vec<u8>> {
        self.order(READ + 16 * slot)?;
        let b = self.receive()?;
        let known = b[at::ID] <= CURRENT && (slot == CURRENT || b[at::ID] == slot) && b[at::GAME] <= 1 && b[at::LOCKS] < 0x10 && b.iter().any(|x| *x != 0);
        if known { Ok(b) } else { Err(Error::Rejected("unknown response".into())) }
    }

    fn store(&self, slot: u8, block: &[u8]) -> Result<()> {
        let mut block = block.to_vec();
        block[62..].copy_from_slice(&[0xaa, 0x55]);
        self.order(WRITE + 16 * slot)?;
        self.send(&block)?;
        self.send(&[4, COMMIT])?;
        self.accepted(COMMIT)
    }

    /// Both in the profile and in what is in use, which is a copy of it.
    fn change(&self, edit: impl Fn(&mut [u8])) -> Result<()> {
        let id = self.load(CURRENT)?[at::ID];
        let slots = if id == CURRENT { vec![CURRENT] } else { vec![id, CURRENT] };
        for slot in slots {
            let old = self.load(slot)?;
            let mut new = old.clone();
            edit(&mut new);
            if new != old {
                self.store(slot, &new)?;
            }
        }
        Ok(())
    }
}

fn percent(byte: u8) -> u8 {
    (byte as f64 * 100.0 / 255.0).round() as u8
}

impl<P: Port> Driver for AlloyOrigins<P> {
    fn id(&self) -> String {
        "hyperx-alloy-origins".into()
    }
    fn name(&self) -> String {
        NAME.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }
    fn again(&mut self) -> Option<Duration> {
        self.0.again()
    }
    fn reloads(&self, id: &str) -> bool {
        id == PROFILE
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let b = self.load(CURRENT)?;
        let mut out = vec![];
        let mut s = |id, group, label: &str, kind, value, help| out.push(Setting { id, group, label: label.into(), kind, value, help });
        let options = (0..PROFILES).map(|n| opt(n, format!("Profile {}", n + 1))).collect();
        // Without a value while another program controls the lights.
        let value = if b[at::ID] < PROFILES { json!(b[at::ID]) } else { Value::Null };
        s(PROFILE, "Profile", "Profile", Kind::Choice { options }, value, "Everything else is saved to the selected profile.");
        s(BRIGHTNESS, "Lighting", "Brightness", Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, json!(percent(b[at::BRIGHTNESS])), "");
        s(GAME, "Game mode", "Game mode", Kind::Toggle, json!(b[at::GAME] == 1), "While it is on, the shortcuts locked below do nothing.");
        for (id, label, bit) in LOCKS {
            s(id, "Game mode", label, Kind::Toggle, json!(b[at::LOCKS] & bit != 0), "");
        }
        // Its own brightness is the one above.
        out.extend(self.0.read()?.into_iter().take(1));
        Ok(out)
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let on = || v.as_bool().ok_or(Error::Invalid("expected true or false".into()));
        let lock = LOCKS.iter().find(|l| l.0 == id);
        match id {
            PROFILE => {
                let to = whole(v, 0, PROFILES - 1)?;
                if self.load(CURRENT)?[at::ID] == to { Ok(()) } else { self.store(CURRENT, &self.load(to)?) }
            }
            BRIGHTNESS => {
                let to = whole(v, 0, 100)?;
                self.change(|b| {
                    if percent(b[at::BRIGHTNESS]) != to {
                        b[at::BRIGHTNESS] = (to as u16 * 255 / 100) as u8;
                    }
                })
            }
            EFFECT => self.0.write(id, v),
            GAME => {
                let on = on()?;
                self.change(|b| b[at::GAME] = on.into())
            }
            _ => {
                let Some((.., bit)) = lock else { return invalid("unknown setting") };
                let on = on()?;
                self.change(|b| b[at::LOCKS] = b[at::LOCKS] & !bit | if on { *bit } else { 0 })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct State {
        blocks: Vec<Vec<u8>>,
        /// What the next reads return: how many times it says that it is busy, the echo and the data.
        answers: Vec<Vec<u8>>,
        target: Option<usize>,
        pending: Option<(usize, Vec<u8>)>,
        log: Vec<u8>,
        busy: usize,
        /// Colors received since the last announcement.
        lit: Vec<Rgb>,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn feature(&self, d: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((d.len(), d[0]), (65, 0));
            if let Some(slot) = s.target.take() {
                assert_eq!(d[63..], [0xaa, 0x55]);
                s.pending = Some((slot, d[1..].to_vec()));
                return Ok(());
            }
            if d[1..3] == [4, 0xf2] {
                (s.lit, s.blocks[3][0]) = (vec![], CURRENT);
                return Ok(());
            }
            if d[1] == 0x81 {
                s.lit.extend(d[1..].chunks(4).map(|c| [c[1], c[2], c[3]]));
                return Ok(());
            }
            assert_eq!(d[1], 4);
            let slot = d[2] as usize / 16 - if d[2] == COMMIT { 0 } else { 2 };
            s.answers = vec![vec![0xee; 64]; s.busy];
            // The answer to another command, still in the queue.
            s.answers.push([vec![4, !d[2], 0, 1], vec![0; 60]].concat());
            s.answers.push(packet(64, &[(0, &[4, d[2], 0, 1])]));
            match d[2] {
                0x26 | 0x36 | 0x46 | 0x56 => {
                    assert_eq!(d[9], 1);
                    s.answers.push(s.blocks[slot].clone());
                }
                0x27 | 0x37 | 0x47 | 0x57 => {
                    s.target = Some(slot);
                    s.log.push(d[2]);
                }
                COMMIT => {
                    let (slot, b) = s.pending.take().unwrap();
                    s.blocks[slot] = b;
                }
                c => panic!("{c:x}"),
            }
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            let s = &mut *self.0.borrow_mut();
            b[1..].copy_from_slice(&s.answers.remove(0));
            Ok(65)
        }
        fn pause(&self, _: u64) {}
    }

    fn fake() -> Fake {
        let block = |id: u8, brightness| packet(64, &[(0, &[id, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, brightness, 7]), (62, &[0xaa, 0x55])]);
        Fake(RefCell::new(State { blocks: vec![block(0, 255), block(1, 127), block(2, 0), block(0, 255)], busy: 2, ..Default::default() }))
    }

    fn values(k: &mut AlloyOrigins<&Fake>) -> Vec<Value> {
        k.read().unwrap().into_iter().take(7).map(|s| s.value).collect()
    }

    #[test]
    fn profile_and_settings() {
        let f = fake();
        let mut k = AlloyOrigins::new(&f);
        assert_eq!(values(&mut k), [json!(0), json!(100), json!(false), json!(true), json!(false), json!(false), json!(false)]);
        k.write(PROFILE, &json!(1)).unwrap();
        assert_eq!(values(&mut k)[..2], [json!(1), json!(50)]);
        for (id, v) in [(BRIGHTNESS, json!(33)), (GAME, json!(true)), ("origins_ctrl_esc", json!(true)), ("origins_alt_tab", json!(false))] {
            k.write(id, &v).unwrap();
        }
        assert_eq!(values(&mut k), [json!(1), json!(33), json!(true), json!(false), json!(false), json!(false), json!(true)]);
        let s = f.0.borrow();
        assert_eq!((&s.blocks[1], &s.blocks[1][..14]), (&s.blocks[3], &[1, 0, 0, 0, 1, 0, 0, 0, 8, 0, 0, 0, 84, 7][..]));
        assert_eq!((s.blocks[0][12], s.blocks[2][12]), (255, 0));
    }

    #[test]
    fn only_what_changes_is_written() {
        let f = fake();
        let mut k = AlloyOrigins::new(&f);
        for (id, v) in [(PROFILE, json!(0)), (BRIGHTNESS, json!(100)), (GAME, json!(false)), ("origins_alt_tab", json!(true))] {
            k.write(id, &v).unwrap();
        }
        for (id, v) in [(PROFILE, json!(3)), (BRIGHTNESS, json!(101)), (GAME, json!(1)), ("other", json!(true))] {
            assert!(k.write(id, &v).is_err());
        }
        assert!(f.0.borrow().log.is_empty());
        // While another program controls the lights there is no profile to save to.
        f.0.borrow_mut().blocks[3][0] = 3;
        assert_eq!(values(&mut k)[0], Value::Null);
        k.write(GAME, &json!(true)).unwrap();
        assert_eq!((&f.0.borrow().log[..], f.0.borrow().blocks[0][4]), (&[0x57][..], 0));
        f.0.borrow_mut().blocks[3][0] = 4;
        assert!(k.read().is_err());
    }

    #[test]
    fn lights_while_they_are_sent() {
        let f = fake();
        let mut k = AlloyOrigins::new(&f);
        assert_eq!(k.again(), None);
        k.write(EFFECT, &json!({ "effect": "keys", "keys": { "110": "#010203" } })).unwrap();
        // Escape is the first light and right control is the 84th, counting the gaps.
        assert_eq!((f.0.borrow().lit.len(), f.0.borrow().lit[0], f.0.borrow().lit[83]), (144, [1, 2, 3], [0; 3]));
        assert_eq!(values(&mut k)[0], Value::Null);
        f.0.borrow_mut().lit.clear();
        assert_eq!(k.again(), Some(Duration::from_millis(50)));
        assert_eq!(f.0.borrow().lit[0], [1, 2, 3]);
        k.write(EFFECT, &json!({ "effect": "own" })).unwrap();
        assert_eq!(k.again(), None);
    }

    #[test]
    fn every_percentage_comes_back() {
        assert!((0..=100u16).all(|p| percent((p * 255 / 100) as u8) == p as u8));
    }

    #[test]
    fn what_is_offered_and_only_that() {
        crate::fuzz::contract(&mut AlloyOrigins::new(&fake()), &[]);
    }
}
