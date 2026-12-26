// SPDX-FileCopyrightText: 2024 geezmolycos
// SPDX-FileCopyrightText: 2026 Lancc
// SPDX-FileCopyrightText: 2026 opdude (OpenRazer pull request 2962)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Macros in the memory of a Razer mouse, common to all its onboard profiles. Commands per razerqdhid and NagaLite (MIT) and OpenRazer (GPL-2.0-or-later).

use crate::{device::*, keyboards::Port, keymap, macros::{self, Event, Macro}, razer, usages};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const MAX: u8 = 50;
const CHUNK: usize = 72;
/// Memory is given out in blocks, and each macro takes one more for itself.
const BLOCK: usize = 256;

type Known = BTreeMap<u8, Macro>;

fn ask(hid: &dyn Port, cmd: u8, size: usize, args: &[u8]) -> Result<Vec<u8>> {
    match razer::request(hid, 0x1f, 6, cmd, size as u8, args) {
        // It has taken the piece even if it still says it is busy. What was written is read back later.
        Err(razer::Error::Busy) if cmd == 9 => Ok(vec![]),
        r => Ok(r?),
    }
}

fn be16(b: &[u8]) -> usize {
    u16::from_be_bytes([b[0], b[1]]) as usize
}

fn be32(b: &[u8]) -> usize {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize
}

fn free(hid: &dyn Port) -> Result<usize> {
    let r = ask(hid, 0x8e, 14, &[])?;
    let (total, free) = (be32(&r[2..]), be32(&r[6..]));
    if be16(&r) > 0 && total > 0 && free <= total { Ok(free) } else { Err(Error::Rejected("the settings block does not have the expected format".into())) }
}

/// Numbers of the macros made with this app.
fn ours(hid: &dyn Port) -> Result<Vec<u8>> {
    let mut listed: Vec<[u8; 2]> = vec![];
    loop {
        let at = listed.len();
        let r = ask(hid, 0x8b, 0x44, &(at as u16).to_be_bytes())?;
        let total = be16(&r[2..]);
        if be16(&r) != at || total > 1000 {
            return Err(Error::Rejected("the settings block does not have the expected format".into()));
        }
        listed.extend(r[4..0x44].as_chunks::<2>().0.iter().take(total.saturating_sub(at)));
        if listed.len() >= total || listed.len() == at {
            break;
        }
    }
    // After deleting one, the mouse can list zeros in place of others that are still there.
    if listed.contains(&[0, 0]) {
        listed.clear();
        for id in (1..=MAX).map(keymap::macro_id) {
            match ask(hid, 0x88, 6, &id) {
                Ok(_) => listed.push(id),
                Err(Error::Rejected(_)) => {}
                Err(e) => return Err(e),
            }
        }
    }
    let mut out: Vec<u8> = listed.into_iter().filter(|id| (1..=MAX).any(|n| keymap::macro_id(n) == *id)).map(|id| id[1]).collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// `None` if it holds something this app does not write.
fn body(hid: &dyn Port, id: u8) -> Result<Option<Vec<Event>>> {
    let key = keymap::macro_id(id);
    let r = ask(hid, 0x88, 6, &key)?;
    let size = be32(&r[2..]);
    if r[..2] != key || size > macros::MAX_EVENTS * 5 {
        return Ok(None);
    }
    let mut out = vec![];
    while out.len() < size {
        let n = (size - out.len()).min(CHUNK);
        let r = ask(hid, 0x89, 80, &[&key[..], &(out.len() as u32).to_be_bytes(), &[n as u8]].concat())?;
        if r[6] as usize != n {
            return Ok(None);
        }
        out.extend(&r[7..7 + n]);
    }
    Ok(macros::decode(&out).filter(|e| macros::check(e).is_ok()))
}

fn store(hid: &dyn Port, m: &Macro) -> Result<()> {
    let (key, data) = (keymap::macro_id(m.id), macros::encode(&m.events));
    ask(hid, 8, 6, &[&key[..], &(data.len() as u32).to_be_bytes()].concat())?;
    hid.pause(25);
    for (i, part) in data.chunks(CHUNK).enumerate() {
        ask(hid, 9, 7 + part.len(), &[&key[..], &((i * CHUNK) as u32).to_be_bytes(), &[part.len() as u8], part].concat())?;
        hid.pause(25);
    }
    if body(hid, m.id)?.as_ref() == Some(&m.events) { Ok(()) } else { Err(Error::Rejected("the mouse did not store the macro".into())) }
}

fn delete(hid: &dyn Port, id: u8) -> Result<()> {
    ask(hid, 3, 2, &keymap::macro_id(id))?;
    hid.pause(60);
    Ok(())
}

/// Updates the known ones and returns the numbers that cannot be used. A mouse without memory for macros gives an error.
pub fn read(hid: &dyn Port, known: &mut Known) -> Result<Vec<u8>> {
    free(hid)?;
    let ids = ours(hid)?;
    known.retain(|id, _| ids.contains(id));
    let mut taken = vec![];
    for id in ids {
        if known.contains_key(&id) {
            continue;
        }
        match body(hid, id)? {
            Some(events) => drop(known.insert(id, Macro { id, name: format!("Macro {id}"), repeat: Default::default(), events })),
            None => taken.push(id),
        }
    }
    Ok(taken)
}

pub fn setting(known: &Known, taken: Vec<u8>) -> Setting {
    let kind = Kind::Macros { keys: usages::all(), max: MAX, repeat: false, taken };
    let help = "Stored unencrypted in the mouse memory; they work without any software. Then assign them to a button. Do not record passwords. Many online games ban macros.";
    Setting { id: "macros", group: "Macros", label: "Mouse macros".into(), kind, value: json!(known.values().collect::<Vec<_>>()), help }
}

/// `used` tells whether a button of any onboard profile plays it.
pub fn write(hid: &dyn Port, known: &mut Known, v: &Value, used: &dyn Fn(u8) -> Result<bool>) -> Result<()> {
    let want = macros::parse(v, MAX, false)?;
    let taken = read(hid, known)?;
    if let Some(m) = want.iter().find(|m| taken.contains(&m.id)) {
        return Err(Error::Invalid(format!("macro {} was made with another program and cannot be read", m.id)));
    }
    let gone: Vec<u8> = known.keys().copied().filter(|id| want.iter().all(|w| w.id != *id)).collect();
    for id in &gone {
        if used(*id)? {
            return invalid(&format!("\"{}\" is assigned to a button; change it before deleting the macro", known[id].name));
        }
    }
    let new: Vec<&Macro> = want.iter().filter(|w| known.get(&w.id).is_none_or(|m| m.events != w.events)).collect();
    let need: usize = new.iter().map(|m| (macros::encode(&m.events).len() + BLOCK).next_multiple_of(BLOCK)).sum();
    if need > 0 && need > free(hid)? {
        return invalid("the macro does not fit in the mouse");
    }
    for id in gone {
        delete(hid, id)?;
        known.remove(&id);
    }
    for m in new {
        let old = known.remove(&m.id);
        if old.is_some() {
            delete(hid, m.id)?;
        }
        if let Err(e) = store(hid, m) {
            let _ = delete(hid, m.id);
            if let Some(old) = old
                && store(hid, &old).is_ok()
            {
                known.insert(old.id, old);
            }
            return Err(e);
        }
    }
    *known = want.into_iter().map(|m| (m.id, m)).collect();
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[derive(Default)]
    pub struct Memory {
        pub macros: BTreeMap<u16, Vec<u8>>,
        pub sent: Vec<(u8, Vec<u8>)>,
        /// Lists zeros, as after deleting one.
        zeros: bool,
        /// Loses what it is sent.
        broken: bool,
        used: usize,
        reply: Vec<u8>,
    }

    #[derive(Clone, Default)]
    pub struct Mouse(pub Rc<RefCell<Memory>>);

    impl Memory {
        /// Status and arguments of the reply to a class 6 command.
        pub fn answer(&mut self, cmd: u8, a: &[u8]) -> (u8, Vec<u8>) {
            let (id, mut r) = (be16(a) as u16, a.to_vec());
            if cmd < 0x80 {
                self.sent.push((cmd, a.to_vec()));
            }
            match cmd {
                0x8e => r[..14].copy_from_slice(&[&[0, 0x64][..], &0x16000u32.to_be_bytes(), &(0x16000 - self.used as u32).to_be_bytes(), &[0; 4]].concat()),
                0x8b => {
                    r[2..4].copy_from_slice(&(self.macros.len() as u16).to_be_bytes());
                    for (i, k) in self.macros.keys().skip(id as usize).take(32).enumerate() {
                        r[4 + 2 * i..6 + 2 * i].copy_from_slice(&if self.zeros { 0 } else { *k }.to_be_bytes());
                    }
                }
                8 if !self.macros.contains_key(&id) => {
                    let size = be32(&a[2..]);
                    self.used += size.next_multiple_of(BLOCK);
                    self.macros.insert(id, vec![0; size]);
                }
                3 if self.macros.remove(&id).is_some() => {}
                0x88 | 0x89 | 9 if self.macros.contains_key(&id) => {
                    let m = self.macros.get_mut(&id).unwrap();
                    let (at, n) = (be32(&a[2..]), a[6] as usize);
                    match cmd {
                        0x88 => r[2..6].copy_from_slice(&(m.len() as u32).to_be_bytes()),
                        0x89 => r[7..7 + n].copy_from_slice(&m[at..at + n]),
                        _ => {
                            if !self.broken {
                                m[at..at + n].copy_from_slice(&a[7..7 + n]);
                            }
                            return (1, r);
                        }
                    }
                }
                _ => return (3, r),
            }
            (2, r)
        }
    }

    impl Port for Mouse {
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
        fn feature(&self, d: &[u8]) -> Result<()> {
            assert_eq!((d[2], d[7]), (0x1f, 6));
            let mut m = self.0.borrow_mut();
            let (status, args) = m.answer(d[8], &d[9..89]);
            let mut r = d.to_vec();
            r[1] = status;
            r[9..89].copy_from_slice(&args);
            r[89] = r[3..89].iter().fold(0, |a, b| a ^ b);
            m.reply = r;
            Ok(())
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            buf.copy_from_slice(&self.0.borrow().reply);
            Ok(buf.len())
        }
    }

    fn tap(id: u8, key: u8) -> Value {
        json!({"id": id, "name": format!("Tap {key}"), "events": [{"t": "down", "key": key}, {"t": "wait", "ms": 50}, {"t": "up", "key": key}]})
    }

    #[test]
    fn stored_and_read_back() {
        let (hid, mut known) = (Mouse::default(), Known::new());
        // Made with Synapse.
        hid.0.borrow_mut().macros.insert(0x0f7b, vec![1, 4, 2, 4]);
        write(&hid, &mut known, &json!([tap(1, 4), tap(2, 5)]), &|_| Ok(false)).unwrap();
        let sent = std::mem::take(&mut hid.0.borrow_mut().sent);
        assert_eq!(sent[0].1[..6], [0x41, 1, 0, 0, 0, 12]);
        assert_eq!((sent[1].0, &sent[1].1[..19]), (9, &[0x41, 1, 0, 0, 0, 0, 12, 1, 4, 0x11, 50, 2, 4, 0x11, 1, 0x11, 1, 0x11, 1][..]));
        // Another start of the app only loses the names.
        let mut again = Known::new();
        assert_eq!(read(&hid, &mut again), Ok(vec![]));
        assert_eq!((again.len(), &again[&1].name[..], &again[&2].events), (2, "Macro 1", &known[&2].events));
        // Nothing is written if only a name changes.
        let mut named = tap(1, 4);
        named["name"] = json!("Other");
        write(&hid, &mut known, &json!([named, tap(2, 5)]), &|_| Ok(false)).unwrap();
        assert!(hid.0.borrow().sent.is_empty() && known[&1].name == "Other");
        assert!(write(&hid, &mut known, &json!([]), &|id| Ok(id == 2)).is_err() && hid.0.borrow().sent.is_empty());
        write(&hid, &mut known, &json!([tap(2, 6)]), &|_| Ok(false)).unwrap();
        assert_eq!(hid.0.borrow().sent.iter().map(|s| (s.0, s.1[1])).collect::<Vec<_>>(), [(3, 1), (3, 2), (8, 2), (9, 2)]);
        assert_eq!(hid.0.borrow().macros[&0x0f7b], [1, 4, 2, 4]);
    }

    #[test]
    fn long_ones_go_in_pieces() {
        let (hid, mut known) = (Mouse::default(), Known::new());
        let mut long = tap(3, 4);
        long["events"] = Value::Array((0..100).flat_map(|_| [json!({"t": "down", "key": 5}), json!({"t": "up", "key": 5})]).collect());
        write(&hid, &mut known, &json!([long]), &|_| Ok(false)).unwrap();
        assert_eq!(hid.0.borrow().sent.iter().filter(|s| s.0 == 9).map(|s| (be32(&s.1[2..]), s.1[6])).collect::<Vec<_>>(), [(0, 72), (72, 72), (144, 72), (216, 72), (288, 72), (360, 46)]);
        known.clear();
        read(&hid, &mut known).unwrap();
        assert_eq!(known[&3].events.len(), 200);
    }

    #[test]
    fn a_list_with_holes_and_what_goes_wrong() {
        let (hid, mut known) = (Mouse::default(), Known::new());
        write(&hid, &mut known, &json!([tap(1, 4), tap(7, 5)]), &|_| Ok(false)).unwrap();
        hid.0.borrow_mut().zeros = true;
        assert_eq!((read(&hid, &mut known), known.len()), (Ok(vec![]), 2));
        // Moves the pointer.
        hid.0.borrow_mut().macros.insert(0x4109, vec![0x15, 0, 1, 0, 1]);
        assert_eq!(read(&hid, &mut known), Ok(vec![9]));
        assert!(write(&hid, &mut known, &json!([tap(1, 4), tap(7, 5), tap(9, 4)]), &|_| Ok(false)).is_err());
        hid.0.borrow_mut().broken = true;
        assert!(write(&hid, &mut known, &json!([tap(1, 4), tap(7, 5), tap(8, 4)]), &|_| Ok(false)).is_err());
        assert!(!hid.0.borrow().macros.contains_key(&0x4108));
        hid.0.borrow_mut().used = 0x16000;
        assert!(write(&hid, &mut known, &json!([tap(1, 6), tap(7, 5)]), &|_| Ok(false)).is_err());
        assert_eq!(known[&1].events[0], Event::Down { key: 4 });
    }
}
