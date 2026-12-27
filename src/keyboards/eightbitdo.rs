// SPDX-FileCopyrightText: 2024-2026 Gonçalo Ribeiro
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-only
// Adapted to Rust in 2026. Origin and version: THIRD_PARTY.md.
//! 8BitDo Retro keyboards: what each key does. Protocol per 8bitdo-kbd-mapper (GPL-3.0).

use super::*;
use drunkdeer::changes;
use serde_json::Map;

const VID: u16 = 0x2dc8;
const MODELS: [(u16, &str); 2] = [(0x5200, "8BitDo Retro Mechanical Keyboard"), (0x5209, "8BitDo Retro 108 Mechanical Keyboard")];
/// Report and data.
const SIZE: usize = 33;
const OK: &[u8] = &[0x54, 0xe4, 8];
/// Without a profile its button does nothing. The name is `profile1`.
const CREATE: &[u8] = &[0x52, 0x70, 0x10, 0, 0, b'p', 0, b'r', 0, b'o', 0, b'f', 0, b'i', 0, b'l', 0, b'e', 0, b'1'];

/// Page and usage. Modifiers and media keys go with their two bytes swapped.
type Function = [u8; 3];

pub fn link(d: &DeviceInfo) -> Option<Link> {
    let ours = d.vendor_id() == VID && MODELS.iter().any(|m| m.0 == d.product_id()) && (d.usage_page(), d.usage()) == (0x8c, 1);
    ours.then(|| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let (pid, name) = MODELS.into_iter().find(|m| m.0 == d.product_id()).ok_or(Error::Offline)?;
    Ok(vec![Box::new(Retro { io: crate::device::open(api, d).map_err(io)?, pid, name })])
}

#[cfg(test)]
pub fn listed() -> impl Iterator<Item = (u16, u16, String, Vec<&'static str>)> {
    MODELS.iter().map(|m| (VID, m.0, m.1.into(), vec!["keymap"]))
}

#[cfg(test)]
pub fn drawn() -> Vec<(String, Vec<Key>)> {
    MODELS.iter().map(|m| (m.1.into(), keys().into_iter().map(|k| k.0).collect())).collect()
}

#[cfg(test)]
pub fn fake(port: impl Port + 'static) -> Box<dyn Driver> {
    Box::new(Retro { io: port, pid: MODELS[0].0, name: MODELS[0].1 })
}

/// Number the keyboard gives to the key with this usage. Those of the numeric pad are not known.
fn number_of(usage: u8) -> Option<u8> {
    match usage {
        4..=0x31 | 0x33..=0x52 => Some(usage),
        0xe0..=0xe6 => Some(usage - 0xe0 + 0x64),
        // The two big buttons that are Win and Menu until told otherwise.
        0xe7 => Some(0x6c),
        0x65 => Some(0x6d),
        _ => None,
    }
}

fn keys() -> Vec<(Key, usize)> {
    // It has Win where others have Fn.
    let own = |k: Key| if k.id == keys::FN { Key { id: 128, label: "Right Win", ..k } } else { k };
    keys::board(keys::Board::Tkl).into_iter().map(own).filter_map(|k| Some((number_of(*usages(k.id).first()?)? as usize, k))).map(|(n, k)| (k, n)).collect()
}

/// What sends the usual key. F13 to F24 are not where the standard says.
fn press(usage: u8) -> Option<Function> {
    match usage {
        4..=0x65 => Some([7, 0, usage]),
        0x68..=0x73 => Some([7, 0, usage + 0x0e]),
        crate::usages::MODIFIERS.. => Some([7, usage, 0]),
        _ => None,
    }
}

fn actions() -> Vec<Action> {
    let mut out = vec![];
    let mut add = |group, label: String, f: Function| out.push(Action { group, label, value: text(f) });
    add("Special", "Off".into(), [7, 0, 0]);
    for u in crate::usages::all() {
        if let Some(f) = press(u.key) {
            add(u.group, u.label, f);
        }
    }
    for (u, l) in [(0xe9, "Volume up"), (0xea, "Volume down"), (0xe2, "Mute"), (0xcd, "Play/pause"), (0xb5, "Next track"), (0xb6, "Previous track"), (0x192, "Calculator")] {
        let [lo, hi] = u16::to_le_bytes(u);
        add("Media", l.into(), [0x0c, lo, hi]);
    }
    for (b, l) in [(1, "Left click"), (2, "Right click"), (4, "Middle click"), (8, "Back"), (0x10, "Forward")] {
        add("Mouse", l.into(), [1, b, 0]);
    }
    out
}

fn text(f: Function) -> String {
    f.iter().map(|b| format!("{b:02x}")).collect()
}

struct Retro<P: Port> {
    io: P,
    pid: u16,
    name: &'static str,
}

impl<P: Port> Retro<P> {
    fn send(&self, data: &[u8]) -> Result<()> {
        self.io.write(&packet(SIZE, &[(0, data)]))
    }

    /// Next report that starts like this. In between, the keyboard says that it has nothing new.
    fn answer(&self, start: &[u8]) -> Result<[u8; SIZE]> {
        for _ in 0..16 {
            let mut b = [0; 64];
            match self.io.read(&mut b, 1000)? {
                0 => break,
                SIZE.. if b.starts_with(start) => return Ok(b[..SIZE].try_into().unwrap()),
                _ => {}
            }
        }
        Err(Error::Offline)
    }

    /// Goes before each request.
    fn attention(&self) -> Result<()> {
        drain(&self.io)?;
        self.send(&[0x52, 0x76, 0xff])?;
        self.answer(&[0x54]).map(drop)
    }

    fn has_profile(&self) -> Result<bool> {
        self.attention()?;
        self.send(&[0x52, 0x80])?;
        Ok(self.answer(&[0x54, 0x80])?[2..4] != [0, 0])
    }

    /// Keys with a function of their own.
    fn mapped(&self) -> Result<Vec<u8>> {
        self.attention()?;
        self.send(&[0x52, 0x81])?;
        let mut out = vec![];
        for _ in 0..16 {
            let b = self.answer(&[0x54, 0x81])?;
            out.extend(b[2..SIZE - 1].chunks(2).map(|c| c[0]).take_while(|k| *k != 0));
            if b[SIZE - 1] != 1 {
                return Ok(out);
            }
        }
        Err(Error::Rejected("unknown response".into()))
    }

    /// `None`: something this program does not know.
    fn load(&self) -> Result<Vec<(Key, usize, Option<Function>)>> {
        let mapped = if self.has_profile()? { self.mapped()? } else { vec![] };
        let known: Vec<_> = actions().into_iter().map(|a| a.value).collect();
        keys().into_iter().map(|(k, n)| {
            let f = if mapped.contains(&(n as u8)) {
                self.attention()?;
                self.send(&[0x52, 0x83, n as u8])?;
                let b = self.answer(&[0x54, 0x83, n as u8])?;
                let f = [b[3], b[4], b[5]];
                (b[6..9] == [0; 3] && known.contains(&text(f))).then_some(f)
            } else {
                press(usages(k.id)[0])
            };
            Ok((k, n, f))
        }).collect()
    }
}

impl<P: Port> Driver for Retro<P> {
    fn id(&self) -> String {
        format!("{VID:04x}-{:04x}", self.pid)
    }
    fn name(&self) -> String {
        self.name.into()
    }
    fn category(&self) -> &'static str {
        "keyboard"
    }
    fn stored(&self, _: &str) -> bool {
        true
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        let all = self.load()?;
        let value: Map<_, _> = all.iter().map(|(k, _, f)| (k.id.to_string(), f.map_or(json!({}), |f| json!({ "n": text(f) })))).collect();
        let kind = Kind::KeyMap { keys: all.into_iter().map(|k| k.0).collect(), actions: actions(), layers: vec!["Normal"], combo: "none" };
        let help = "They work while the light of the profile button, the one with the heart, is on. To change them, connect the cable and set the wireless switch to off.";
        Ok(vec![Setting { id: "keymap", group: "Keys", label: "Key assignments".into(), kind, value: value.into(), help }])
    }

    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        if id != "keymap" {
            return invalid("unknown setting");
        }
        let (now, actions) = (self.load()?, actions());
        let mut new = vec![];
        for (n, layers) in changes(&keys(), v)? {
            for (name, v) in layers {
                if name != "n" || !actions.iter().any(|a| *v == a.value) {
                    return invalid("unknown function");
                }
                match now.iter().find(|k| k.1 == n).and_then(|k| k.2) {
                    None => return invalid("that key has a function from another program that could not be restored"),
                    Some(f) if *v == text(f) => {}
                    _ => new.push((n as u8, u32::from_str_radix(v.as_str().unwrap_or_default(), 16).unwrap_or_default().to_be_bytes())),
                }
            }
        }
        if !new.is_empty() && !self.has_profile()? {
            self.attention()?;
            self.send(CREATE)?;
            self.answer(OK)?;
        }
        for (n, [_, page, a, b]) in new {
            self.attention()?;
            self.send(&[0x52, 0xfa, 3, 0x0c, 0, 0xaa, 9, 0x71, n, page, a, b])?;
            self.answer(OK)?;
            self.send(&[0x52, 0x76, 0xa5])?;
            self.answer(OK)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::{BTreeMap, VecDeque}};

    #[derive(Default)]
    struct State {
        profile: bool,
        /// What follows the key in an answer.
        map: BTreeMap<u8, [u8; 6]>,
        replies: VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
        asleep: bool,
    }
    struct Fake(RefCell<State>);

    impl Port for &Fake {
        fn write(&self, d: &[u8]) -> Result<()> {
            assert_eq!(d.len(), SIZE);
            let s = &mut *self.0.borrow_mut();
            if s.asleep {
                return Ok(());
            }
            s.sent.push(d.to_vec());
            let mut say = |b: &[u8]| s.replies.push_back(packet(SIZE, &[(0, b)]));
            // It says it has nothing new before some answers.
            say(&[0x54, 0x8a, 7, 1]);
            match d[1..] {
                [0x76, 0xff, ..] => {}
                [0x76, 0xa5, ..] => say(OK),
                [0x80, ..] => say(if s.profile { &[0x54, 0x80, 0x10, 0, 0, b'p'] } else { &[0x54, 0x80] }),
                [0x81, ..] => {
                    let keys: Vec<u8> = s.map.keys().flat_map(|k| [*k, 7]).collect();
                    let parts: Vec<_> = if keys.is_empty() { vec![&[][..]] } else { keys.chunks(30).collect() };
                    for (i, c) in parts.iter().enumerate() {
                        say(&packet(SIZE, &[(0, &[0x54, 0x81]), (2, c), (32, &[(i + 1 < parts.len()) as u8])]));
                    }
                }
                [0x83, k, ..] => say(&[&[0x54, 0x83, k][..], &s.map[&k]].concat()),
                [0x70, 0x10, 0, 0, b'p', ..] => {
                    s.profile = true;
                    say(OK);
                }
                [0xfa, 3, 0x0c, 0, 0xaa, 9, 0x71, k, ..] => {
                    assert!(s.profile);
                    s.map.insert(k, d[9..15].try_into().unwrap());
                    say(OK);
                }
                _ => panic!("{d:02x?}"),
            }
            Ok(())
        }
        fn read(&self, b: &mut [u8], _: i32) -> Result<usize> {
            let Some(r) = self.0.borrow_mut().replies.pop_front() else { return Ok(0) };
            b[..SIZE].copy_from_slice(&r);
            Ok(SIZE)
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn retro(f: &Fake) -> Retro<&Fake> {
        Retro { io: f, pid: MODELS[0].0, name: MODELS[0].1 }
    }

    /// Shared number of the key with this usage.
    fn at(usage: u8) -> String {
        keys().iter().find(|k| usages(k.0.id)[0] == usage).unwrap().0.id.to_string()
    }

    #[test]
    fn functions() {
        let f = Fake(RefCell::default());
        let mut d = retro(&f);
        let now = d.read().unwrap().remove(0).value;
        assert_eq!((now.as_object().unwrap().len(), &now[at(0x29)]["n"], &now[at(0xe0)]["n"]), (87, &json!("070029"), &json!("07e000")));
        // The changes the source writes down: Esc to A, and the big B turned off. The first one makes the profile.
        f.0.borrow_mut().sent.clear();
        d.write("keymap", &json!({ at(0x29): { "n": "070004" } })).unwrap();
        let sent = std::mem::take(&mut f.0.borrow_mut().sent);
        assert!(sent.iter().any(|s| *s == packet(SIZE, &[(0, CREATE)])));
        assert!(sent.iter().any(|s| *s == packet(SIZE, &[(0, &[0x52, 0xfa, 3, 0x0c, 0, 0xaa, 9, 0x71, 0x29, 7, 0, 4])])));
        d.write("keymap", &json!({ at(0xe7): { "n": "070000" } })).unwrap();
        let sent = std::mem::take(&mut f.0.borrow_mut().sent);
        assert!(!sent.iter().any(|s| s[1] == 0x70), "the profile is only made once");
        assert_eq!(f.0.borrow().map.keys().copied().collect::<Vec<_>>(), [0x29, 0x6c]);
        // Every function on every key comes back, also when the list takes several reports.
        for (i, a) in actions().iter().enumerate() {
            let k = keys()[i % 87].0.id.to_string();
            d.write("keymap", &json!({ &k: { "n": a.value } })).unwrap();
            assert_eq!(d.read().unwrap()[0].value[&k]["n"], a.value, "{a:?}");
        }
        assert!(f.0.borrow().map.len() > 80);
    }

    #[test]
    fn what_it_does_not_know() {
        let f = Fake(RefCell::new(State { profile: true, map: [(4, [1, 0, 0, 0, 2, 0]), (5, [9, 0, 4, 0, 0, 0])].into(), ..Default::default() }));
        let mut d = retro(&f);
        let v = d.read().unwrap().remove(0).value;
        assert_eq!((&v[at(4)], &v[at(5)]), (&json!({}), &json!({})));
        f.0.borrow_mut().sent.clear();
        for (k, v) in [(at(4), json!({ "n": "070005" })), (at(6), json!({ "n": "090005" })), (at(6), json!({ "n": null })), (at(6), json!({ "f": "070005" })), ("94".into(), json!({ "n": "070005" })), (at(6), json!(3))] {
            assert!(matches!(d.write("keymap", &json!({ &k: v })), Err(Error::Invalid(_))), "{k}");
        }
        assert!(f.0.borrow().sent.iter().all(|s| !matches!(s[1], 0x70 | 0xfa)));
        f.0.borrow_mut().asleep = true;
        assert_eq!(d.read().unwrap_err(), Error::Offline);
    }
}
