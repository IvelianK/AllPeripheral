// SPDX-FileCopyrightText: 2017 Clément Vuchener
// SPDX-FileCopyrightText: 2026 The G604 configurator authors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Macros in Logitech mouse memory. Instructions based on hidpp, by Clément Vuchener (GPL-3.0-or-later).
//!
//! Each macro starts in its own sector, so its address does not change when others are edited; if it does not fit, it jumps to more.
//! After the last instruction of each sector comes a mark with the name, which the mouse never executes.
//! A sector with anything else belongs to another program and is left alone.

use crate::{device::{Result, invalid}, macros::{Event, Macro, Repeat}, usages::MODIFIERS};

const MARK: &[u8; 2] = b"AP";
const HEAD: u8 = 1;
const REST: u8 = 2;
const JUMP: usize = 5;
/// Mark, kind and name length.
const TAIL: usize = 4;

pub struct Area {
    pub sectors: Vec<(u8, Vec<u8>)>,
}

enum Part {
    Blank,
    Ours { head: bool, events: Vec<Event>, next: Option<u8>, repeat: Repeat, name: String },
    Foreign,
}

fn instruction(e: &Event) -> Vec<u8> {
    let key = |op, key: u8| if key >= MODIFIERS { vec![op, 1 << (key - MODIFIERS), 0] } else { vec![op, 0, key] };
    match *e {
        Event::Down { key: k } => key(0x43, k),
        Event::Up { key: k } => key(0x44, k),
        Event::Press { button } => vec![0x41, 0, 1 << (button - 1)],
        Event::Release { button } => vec![0x42, 0, 1 << (button - 1)],
        Event::Wheel { up } => vec![0x20, if up { 1 } else { 0xff }],
        Event::Wait { ms } => vec![0x40, (ms >> 8) as u8, ms as u8],
    }
}

fn part(sector: &[u8]) -> Part {
    let Some((body, _)) = sector.split_last_chunk::<2>() else { return Part::Foreign };
    if [0, 0xff].iter().any(|b| body.iter().all(|x| x == b)) {
        return Part::Blank;
    }
    ours(body).filter(|_| crate::logitech_memory::sealed(sector)).unwrap_or(Part::Foreign)
}

fn ours(mut b: &[u8]) -> Option<Part> {
    let mut events = vec![];
    let (next, repeat) = loop {
        let bit = |n: u8| n.is_power_of_two().then(|| n.trailing_zeros() as u8);
        let key = |m: u8, k: u8| if m == 0 && (1..MODIFIERS).contains(&k) { Some(k) } else { bit(m).filter(|_| k == 0).map(|n| MODIFIERS + n) };
        let (event, rest) = match b {
            [0xff, rest @ ..] => {
                b = rest;
                break (None, Repeat::Once);
            }
            [op @ (2 | 3), 0xff, rest @ ..] => {
                b = rest;
                break (None, if *op == 2 { Repeat::Held } else { Repeat::Toggle });
            }
            [0x60, 0, page, 0, 0, rest @ ..] => {
                b = rest;
                break (Some(*page), Repeat::Once);
            }
            [0x20, 1, rest @ ..] => (Event::Wheel { up: true }, rest),
            [0x20, 0xff, rest @ ..] => (Event::Wheel { up: false }, rest),
            [0x40, hi, lo, rest @ ..] => (Event::Wait { ms: u16::from_be_bytes([*hi, *lo]) as u32 }, rest),
            [0x41, 0, n, rest @ ..] => (Event::Press { button: bit(*n)? + 1 }, rest),
            [0x42, 0, n, rest @ ..] => (Event::Release { button: bit(*n)? + 1 }, rest),
            [0x43, m, k, rest @ ..] => (Event::Down { key: key(*m, *k)? }, rest),
            [0x44, m, k, rest @ ..] => (Event::Up { key: key(*m, *k)? }, rest),
            _ => return None,
        };
        events.push(event);
        b = rest;
    };
    let (kind, n) = (b.strip_prefix(MARK)?.first()?, *b.get(3)? as usize);
    let name = String::from_utf8(b.get(TAIL..TAIL + n)?.to_vec()).ok()?;
    matches!(*kind, HEAD | REST).then_some(Part::Ours { head: *kind == HEAD, events, next, repeat, name })
}

/// Splits a macro into sectors. Jumps are left at zero: their targets are not known yet.
fn split(m: &Macro, size: usize) -> Vec<Vec<u8>> {
    let room = size - 2;
    let mut left: &[Event] = &m.events;
    let mut out = vec![];
    loop {
        let kind = if out.is_empty() { HEAD } else { REST };
        let mut b: Vec<u8> = left.iter().flat_map(instruction).collect();
        b.extend(match m.repeat {
            Repeat::Once => None,
            Repeat::Held => Some(2),
            Repeat::Toggle => Some(3),
        });
        let last = b.len() + 1 + TAIL + m.name.len() <= room;
        if last {
            b.push(0xff);
            left = &[];
        } else {
            b.clear();
            while let Some((e, rest)) = left.split_first()
                && b.len() + instruction(e).len() + JUMP + TAIL <= room
            {
                b.extend(instruction(e));
                left = rest;
            }
            b.extend([0x60, 0, 0, 0, 0]);
        }
        let name = if last { m.name.as_bytes() } else { &[] };
        b.extend([MARK[0], MARK[1], kind, name.len() as u8]);
        b.extend(name);
        b.resize(size, 0xff);
        out.push(b);
        if last {
            return out;
        }
    }
}

fn link(sector: &mut [u8], to: u8) {
    // The jump ends right before the mark, which has no name in these sectors and is followed only by 0xFF bytes.
    let end = sector.iter().rposition(|b| *b != 0xff).map_or(0, |i| i + 1);
    sector[end - TAIL - 3] = to;
}

/// Where a macro starts, as a button function.
pub fn pointer(sector: u8) -> [u8; 4] {
    [0, sector, 0, 0]
}

impl Area {
    /// Writable sectors: blank ones and this app's. Macro `n` starts at the `n`th.
    fn slots(&self) -> Vec<u8> {
        self.sectors.iter().filter(|s| !matches!(part(&s.1), Part::Foreign)).map(|s| s.0).collect()
    }

    pub fn max(&self) -> u8 {
        self.slots().len() as u8
    }

    pub fn foreign(&self, sector: u8) -> bool {
        self.sectors.iter().any(|s| s.0 == sector && matches!(part(&s.1), Part::Foreign))
    }

    fn get(&self, sector: u8) -> Option<Part> {
        self.sectors.iter().find(|s| s.0 == sector).map(|s| part(&s.1))
    }

    /// Each macro with its sectors. Half-written ones are omitted and their space counts as free.
    pub fn list(&self) -> Vec<(Macro, Vec<u8>)> {
        let mut out = vec![];
        for (id, n) in (1..).zip(self.slots()) {
            let Some(Part::Ours { head: true, mut events, mut next, mut repeat, mut name }) = self.get(n) else { continue };
            let mut used = vec![n];
            while let Some(to) = next {
                match self.get(to) {
                    Some(Part::Ours { head: false, events: more, next: after, repeat: end, name: last }) if !used.contains(&to) => {
                        events.extend(more);
                        (next, repeat, name) = (after, end, last);
                        used.push(to);
                    }
                    _ => break,
                }
            }
            if next.is_none() {
                out.push((Macro { id, name, repeat, events }, used));
            }
        }
        out
    }

    /// What to write to end up with these macros, in order: each one's start goes after its continuation.
    pub fn plan(&self, want: &[Macro]) -> Result<Vec<(u8, Vec<u8>)>> {
        if want.iter().flat_map(|m| &m.events).any(|e| matches!(e, Event::Wait { ms } if *ms > u16::MAX as u32)) {
            return invalid("this mouse does not support waits over 65535 ms; use two in a row");
        }
        let slots = self.slots();
        let now = self.list();
        let (kept, changed): (Vec<&Macro>, Vec<&Macro>) = want.iter().partition(|w| now.iter().any(|(m, _)| m == *w));
        let mut free = slots.clone();
        free.retain(|n| !now.iter().any(|(m, used)| kept.contains(&m) && used.contains(n)));
        let full = || invalid("the mouse memory cannot fit that many or such long macros");
        let mut homes = vec![];
        for m in &changed {
            let home = slots.get(m.id as usize - 1).copied().filter(|n| free.contains(n));
            let Some(home) = home else { return full() };
            free.retain(|n| *n != home);
            homes.push(home);
        }
        let mut out = vec![];
        for (m, home) in changed.iter().zip(homes) {
            let mut parts = split(m, self.sectors[0].1.len());
            if parts.len() - 1 > free.len() {
                return full();
            }
            // Take the last ones, leaving the first free for new macros.
            let places: Vec<u8> = std::iter::once(home).chain(free.split_off(free.len() + 1 - parts.len())).collect();
            for (p, to) in parts.iter_mut().zip(&places[1..]) {
                link(p, *to);
            }
            out.extend(places.into_iter().zip(parts).rev());
        }
        for n in free {
            if matches!(self.get(n), Some(Part::Ours { .. })) {
                out.push((n, vec![0xff; self.sectors[0].1.len()]));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logitech_memory::seal;

    fn area() -> Area {
        Area { sectors: (6..16).map(|n| (n, vec![0xff; 255])).collect() }
    }

    fn apply(a: &mut Area, want: &[Macro]) -> Vec<u8> {
        let plan = a.plan(want).unwrap();
        let order = plan.iter().map(|p| p.0).collect();
        for (n, mut data) in plan {
            assert_eq!(data.len(), 255);
            seal(&mut data);
            a.sectors.iter_mut().find(|s| s.0 == n).unwrap().1 = data;
        }
        assert_eq!(a.list().into_iter().map(|m| m.0).collect::<Vec<_>>(), want);
        order
    }

    fn mac(id: u8, name: &str, keys: usize) -> Macro {
        Macro { id, name: name.into(), repeat: Default::default(), events: (0..keys).flat_map(|_| [Event::Down { key: 4 }, Event::Wait { ms: 300 }, Event::Up { key: 4 }]).collect() }
    }

    #[test]
    fn bytes() {
        let e = vec![
            Event::Down { key: 0xe1 }, Event::Down { key: 4 }, Event::Wait { ms: 300 }, Event::Up { key: 4 }, Event::Up { key: 0xe1 },
            Event::Press { button: 5 }, Event::Release { button: 5 }, Event::Wheel { up: true }, Event::Wheel { up: false },
        ];
        let m = Macro { id: 1, name: "Ñ".into(), repeat: Default::default(), events: e };
        let p = split(&m, 255);
        assert_eq!(p.len(), 1);
        let want = [0x43, 2, 0, 0x43, 0, 4, 0x40, 1, 0x2c, 0x44, 0, 4, 0x44, 2, 0, 0x41, 0, 0x10, 0x42, 0, 0x10, 0x20, 1, 0x20, 0xff, 0xff, b'A', b'P', 1, 2, 0xc3, 0x91, 0xff];
        assert_eq!(p[0][..want.len()], want);
        assert_eq!(apply(&mut area(), &[m]), [6]);
    }

    #[test]
    fn repeat() {
        for (repeat, op) in [(Repeat::Held, 2), (Repeat::Toggle, 3)] {
            let short = Macro { repeat, ..mac(1, "Fire", 1) };
            assert_eq!(split(&short, 255)[0][9..13], [op, 0xff, b'A', b'P']);
            let mut a = area();
            for n in 1..80 {
                apply(&mut a, &[Macro { repeat, ..mac(1, "Long", n) }, Macro { id: 2, ..short.clone() }]);
            }
        }
    }

    #[test]
    fn several_sectors() {
        let mut a = area();
        // 252 bytes of instructions: they do not fit with the name, so they jump.
        assert_eq!(apply(&mut a, &[mac(1, "Long", 28), mac(2, "Short", 1)]), [15, 6, 7]);
        assert_eq!(a.sectors[0].1[243..252], [0x60, 0, 15, 0, 0, b'A', b'P', 1, 0]);
        // Editing one leaves the other alone, and deleting blanks what it frees.
        assert_eq!(apply(&mut a, &[mac(1, "Long", 28), mac(2, "Other", 2)]), [7]);
        assert_eq!(apply(&mut a, &[mac(1, "Long", 1), mac(2, "Other", 2)]), [6, 15]);
        assert_eq!(apply(&mut a, &[]), [6, 7]);
        assert!(apply(&mut a, &[]).is_empty());
        // Every size, with long names too.
        for n in 1..250 {
            apply(&mut a, &[mac(1, &"ñ".repeat(40), n)]);
        }
    }

    #[test]
    fn limits() {
        let mut a = area();
        assert!(a.plan(&[mac(1, "a", 300)]).is_err());
        assert!(a.plan(&[Macro { id: 1, name: "a".into(), repeat: Default::default(), events: vec![Event::Wait { ms: 65536 }] }]).is_err());
        let ten: Vec<Macro> = (1..=10).map(|i| mac(i, "a", 1)).collect();
        apply(&mut a, &ten);
        let mut more = ten.clone();
        more[9] = mac(10, "a", 50);
        assert!(a.plan(&more).is_err());
        assert_eq!(a.max(), 10);
    }

    #[test]
    fn foreign_data_is_left_alone() {
        let mut a = area();
        // A macro like G HUB's: without the mark.
        a.sectors[0].1[..7].copy_from_slice(&[0x43, 0, 4, 0x44, 0, 4, 0xff]);
        seal(&mut a.sectors[0].1);
        let before = a.sectors[0].1.clone();
        assert!(a.foreign(6) && !a.foreign(7) && a.max() == 9);
        assert_eq!(apply(&mut a, &[mac(1, "a", 1)]), [7]);
        assert_eq!(a.sectors[0].1, before);
        // With a bad checksum it is not ours either.
        a.sectors[1].1[1] ^= 1;
        assert!(a.foreign(7));
    }

    #[test]
    fn half_written() {
        let mut a = area();
        apply(&mut a, &[mac(1, "Long", 40)]);
        a.sectors[9].1.fill(0xff);
        assert!(a.list().is_empty() && a.max() == 10);
        assert_eq!(apply(&mut a, &[]), [6]);
    }
}
