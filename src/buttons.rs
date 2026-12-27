// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Buttons that a Logitech device hands over to this program: instead of doing something, it says over HID++ that they
//! were pressed. Nothing is simulated and no hook is needed. Each one stands for a key from F13 to F24, which is never sent.

use crate::actions::Action;
use std::{collections::{BTreeMap, BTreeSet}, ffi::CString, sync::{Arc, Mutex, PoisonError, mpsc::Sender}, thread::{self, JoinHandle}};

/// HID usage of the key each control stands for.
type Held = Arc<Mutex<BTreeMap<u16, u8>>>;

/// What a button asks for.
#[derive(Debug, PartialEq)]
pub enum Press {
    Key(u8),
    /// Those of a deck say directly what they do.
    Do(Action),
}

static SINK: Mutex<Option<Sender<Press>>> = Mutex::new(None);

/// Where the presses go.
pub fn listen(to: Sender<Press>) {
    *SINK.lock().unwrap_or_else(PoisonError::into_inner) = Some(to);
}

pub fn act(a: Action) {
    press(Press::Do(a));
}

fn press(p: Press) {
    if let Some(s) = &*SINK.lock().unwrap_or_else(PoisonError::into_inner) {
        let _ = s.send(p);
    }
}

/// Those of one device. The thread that hears them starts with the first one.
#[derive(Default)]
pub struct Buttons {
    path: Option<CString>,
    addr: u8,
    held: Held,
    ear: Mutex<Option<JoinHandle<()>>>,
}

impl Buttons {
    pub fn new(path: CString, addr: u8) -> Self {
        Buttons { path: Some(path), addr, ..Default::default() }
    }

    pub fn key(&self, cid: u16) -> Option<u8> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner).get(&cid).copied()
    }

    /// Before asking the device: a button nobody listens to would be dead. `false` if it cannot be heard.
    pub fn hold(&self, cid: u16, key: u8, index: u8) -> bool {
        let mut ear = self.ear.lock().unwrap_or_else(PoisonError::into_inner);
        if ear.as_ref().is_none_or(JoinHandle::is_finished)
            && let Some(path) = &self.path
        {
            let Ok(port) = crate::device::reopen(path) else { return false };
            let (shared, addr) = (self.held.clone(), self.addr);
            *ear = Some(thread::spawn(move || {
                let mut down = BTreeSet::new();
                let mut b = [0; 64];
                // Until the device goes away or nobody else has the list.
                while let Ok(n) = port.read_timeout(&mut b, 1000)
                    && Arc::strong_count(&shared) > 1
                {
                    let held = shared.lock().unwrap_or_else(PoisonError::into_inner);
                    for cid in pressed(&b[..n], addr, index, &mut down) {
                        if let Some(key) = held.get(&cid) {
                            press(Press::Key(*key));
                        }
                    }
                }
            }));
        }
        self.held.lock().unwrap_or_else(PoisonError::into_inner).insert(cid, key);
        true
    }

    /// Whether it was one of these.
    pub fn free(&self, cid: u16) -> bool {
        self.held.lock().unwrap_or_else(PoisonError::into_inner).remove(&cid).is_some()
    }

    pub fn all(&self) -> Vec<u16> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner).keys().copied().collect()
    }
}

/// The report brings the buttons that are down, up to four. Gives back the new ones.
fn pressed(report: &[u8], addr: u8, index: u8, down: &mut BTreeSet<u16>) -> Vec<u16> {
    if report.len() < 12 || report[..4] != [0x11, addr, index, 0] {
        return vec![];
    }
    let now: BTreeSet<u16> = report[4..12].chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).filter(|c| *c != 0).collect();
    let new = now.difference(down).copied().collect();
    *down = now;
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_counts_once() {
        let mut down = BTreeSet::new();
        let mut hear = |b: &[u8]| {
            let mut r = b.to_vec();
            r.resize(20, 0);
            pressed(&r, 2, 9, &mut down)
        };
        assert_eq!(hear(&[0x11, 2, 9, 0, 0, 0xc3]), [0xc3]);
        assert_eq!(hear(&[0x11, 2, 9, 0, 0, 0xc3, 0, 0x53]), [0x53]);
        assert!(hear(&[0x11, 2, 9, 0, 0, 0xc3]).is_empty());
        // Another device, another feature and the reply to an order.
        for other in [[0x11, 1, 9, 0, 0, 0x56], [0x11, 2, 8, 0, 0, 0x56], [0x11, 2, 9, 0x31, 0, 0x56]] {
            assert!(hear(&other).is_empty());
        }
        assert!(hear(&[0x11, 2, 9, 0]).is_empty());
        assert_eq!(hear(&[0x11, 2, 9, 0, 0, 0xc3]), [0xc3]);
        assert!(pressed(&[0x11, 2, 9], 2, 9, &mut BTreeSet::new()).is_empty());
    }

    #[test]
    fn freed_when_told() {
        let b = Buttons::default();
        assert!(b.hold(0xc3, 0x68, 9) && b.key(0xc3) == Some(0x68) && b.all() == [0xc3]);
        assert!(b.free(0xc3) && !b.free(0xc3) && b.key(0xc3).is_none());
    }
}
