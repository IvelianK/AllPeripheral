// SPDX-FileCopyrightText: 2026 Jyn (EasyRazer)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Razer keys by firmware ID and physical position, in an ISO layout.
//! IDs follow EasyRazer (GPL-3.0-or-later).

use crate::device::{Form, Key, Spot};
use std::collections::{BTreeMap, BTreeSet};

type Row = &'static [(u8, &'static str)];

const ROWS: [Row; 6] = [
    &[(110, "Esc"), (112, "F1"), (113, "F2"), (114, "F3"), (115, "F4"), (116, "F5"), (117, "F6"), (118, "F7"), (119, "F8"), (120, "F9"), (121, "F10"), (122, "F11"), (123, "F12")],
    &[(1, "`"), (2, "1"), (3, "2"), (4, "3"), (5, "4"), (6, "5"), (7, "6"), (8, "7"), (9, "8"), (10, "9"), (11, "0"), (12, "-"), (13, "="), (15, "Backspace"), (75, "Ins"), (80, "Home"), (85, "PgUp")],
    &[(16, "Tab"), (17, "Q"), (18, "W"), (19, "E"), (20, "R"), (21, "T"), (22, "Y"), (23, "U"), (24, "I"), (25, "O"), (26, "P"), (27, "["), (28, "]"), (76, "Del"), (81, "End"), (86, "PgDn")],
    &[(30, "Caps Lock"), (31, "A"), (32, "S"), (33, "D"), (34, "F"), (35, "G"), (36, "H"), (37, "J"), (38, "K"), (39, "L"), (40, ";"), (41, "'"), (42, "\\"), (43, "Enter")],
    &[(44, "Shift"), (45, "<"), (46, "Z"), (47, "X"), (48, "C"), (49, "V"), (50, "B"), (51, "N"), (52, "M"), (53, ","), (54, "."), (55, "/"), (57, "Right Shift"), (83, "↑")],
    &[(58, "Ctrl"), (127, "Win"), (60, "Alt"), (61, "Space"), (62, "AltGr"), (59, "Fn"), (129, "Menu"), (64, "Right Ctrl"), (79, "←"), (84, "↓"), (89, "→")],
];
const SYSTEM: Row = &[(124, "PrtSc"), (125, "Scroll Lock"), (126, "Pause")];
#[rustfmt::skip]
const NUMPAD: Row = &[
    (90, "Num Lock"), (95, "Num /"), (100, "Num *"), (105, "Num -"), (91, "Num 7"), (96, "Num 8"), (101, "Num 9"), (106, "Num +"),
    (92, "Num 4"), (97, "Num 5"), (102, "Num 6"), (93, "Num 1"), (98, "Num 2"), (103, "Num 3"), (108, "Num Enter"), (99, "Num 0"), (104, "Num ."),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Board {
    /// No numeric keypad, PrtSc, Scroll Lock or Pause.
    ProTkl,
    Tkl,
    Full,
}

pub fn board(b: Board) -> Vec<Key> {
    let more = [if b == Board::ProTkl { &[][..] } else { SYSTEM }, if b == Board::Full { NUMPAD } else { &[] }];
    let mut out: Vec<Key> = ROWS.iter().chain(&more).flat_map(|r| r.iter()).map(|&(id, label)| Key::new(id, label, 0u8, 0.0, 1.0)).collect();
    arrange(&mut out, slots(b), None);
    out
}

/// Cells of a board of that size, as `arrange` wants them.
pub fn slots(b: Board) -> Vec<(u8, usize)> {
    let system = if b == Board::ProTkl { &[][..] } else { SYSTEM };
    let main = ROWS.iter().enumerate().flat_map(|(r, row)| row.iter().enumerate().map(move |(c, k)| (k.0, r * WIDEST + c)));
    main.chain(system.iter().zip(13..).map(|(k, c)| (k.0, c))).collect()
}

/// The keys of every size and the second Windows key, which few have.
pub fn all() -> Vec<Key> {
    let mut out = board(Board::Full);
    out.push(Key::new(RIGHT_WIN, "Right Win", 0u8, 0.0, 1.0));
    out
}

/// Versions of the same keyboard. They move the keys next to Enter and to the left Shift.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Plate {
    Iso,
    Ansi,
    Jis,
}

const RIGHT_WIN: u8 = 128;
pub const WIDEST: usize = 32;
/// Editing keys in the order in which the small keyboards usually have them, from the row of the F keys down.
const EDITING: [u8; 9] = [124, 125, 126, 75, 76, 80, 85, 86, 81];
/// Rows down from that of the numbers. That of the F keys is the one before.
const F_ROW: i8 = -1;
const LAST: i8 = 4;

/// The row where every keyboard has a key. Of the others, only its lights or switches may tell.
fn line(id: u8) -> Option<i8> {
    Some(match id {
        112..=123 => F_ROW,
        2..=13 | 15 => 0,
        16..=28 => 1,
        30..=41 => 2,
        44 | 46..=55 => 3,
        58 | 60 | 61 | 127 => LAST,
        _ => return None,
    })
}

/// Row and column of each key, from the numbers of its lights or switches: they go by rows or by columns, and which it is and
/// how many each one has shows in the keys whose row is known. Empty if they follow no order.
fn grid(slots: &[(u8, usize)]) -> BTreeMap<u8, (i8, usize)> {
    // The widest that fits: with half, what is past the main block would seem to be in rows of its own.
    let by_rows = (12..=WIDEST).rev().flat_map(|n| [(n, 0), (n, 1)]).map(|(n, from)| (true, n, from));
    let ways = by_rows.chain((5..=8).map(|n| (false, n, 0)));
    let mut best = (0, BTreeMap::new());
    for (rows, n, from) in ways {
        let cell = |slot: usize| if rows { ((slot + from) / n, (slot + from) % n) } else { (slot % n, slot / n) };
        let mut votes = BTreeMap::<usize, BTreeMap<i8, usize>>::new();
        for (id, slot) in slots {
            if let Some(l) = line(*id) {
                *votes.entry(cell(*slot).0).or_default().entry(l).or_default() += 1;
            }
        }
        let total: usize = votes.values().flat_map(|v| v.values()).sum();
        let real: BTreeMap<usize, i8> = votes.iter().filter_map(|(r, v)| Some((*r, *v.iter().max_by_key(|v| v.1)?.0))).collect();
        let right: usize = votes.values().filter_map(|v| v.values().max()).sum();
        let lines: BTreeSet<i8> = real.values().copied().collect();
        if lines.len() >= 5 && lines.len() == real.len() && right * 20 >= total * 19 && right > best.0 {
            best = (right, slots.iter().rev().filter_map(|(id, slot)| Some((*id, (*real.get(&cell(*slot).0)?, cell(*slot).1)))).collect());
        }
    }
    best.1
}

/// Puts each key where a keyboard with those keys has it, and the controls in the free place nearest the corner. `slots` are the
/// numbers of their lights or switches, if they are known, and `known` the version, if the keyboard says it.
pub fn arrange(keys: &mut Vec<Key>, slots: impl IntoIterator<Item = (u8, usize)>, known: Option<Plate>) {
    let slots: Vec<(u8, usize)> = slots.into_iter().collect();
    let cells = grid(&slots);
    // The left Shift of a version the keyboard is not.
    keys.retain(|k| k.id != 45 || known.is_none_or(|p| p == Plate::Iso));
    let ids: Vec<u8> = keys.iter().map(|k| k.id).collect();
    let main = known.unwrap_or(if ids.contains(&45) { Plate::Iso } else { Plate::Ansi });
    let place = |plate| spots(keys, &ids, &cells, plate);
    let base = place(main);
    let others: Vec<_> = if known.is_none() && main == Plate::Iso { vec![("ansi", place(Plate::Ansi)), ("jis", place(Plate::Jis))] } else { vec![] };
    for k in keys {
        let Some(at) = base.get(&k.id) else { continue };
        [k.row, k.x, k.w, k.h] = *at;
        k.other = others.iter().map(|(name, all)| (*name, all.get(&k.id).copied())).filter(|(_, o)| o.as_ref() != Some(at)).collect();
    }
}

/// The same for keys that come with the number of their light or switch.
pub fn arranged(all: Vec<(Key, usize)>, known: Option<Plate>) -> Vec<(Key, usize)> {
    let (mut keys, slots): (Vec<Key>, Vec<usize>) = all.into_iter().unzip();
    let numbers: Vec<(u8, usize)> = keys.iter().map(|k| k.id).zip(slots.iter().copied()).collect();
    arrange(&mut keys, numbers, known);
    keys.into_iter().zip(slots).collect()
}

fn spots(keys: &[Key], ids: &[u8], cells: &BTreeMap<u8, (i8, usize)>, plate: Plate) -> BTreeMap<u8, Spot> {
    let has = |id: u8| ids.contains(&id) && (id != 45 || plate == Plate::Iso);
    let those = |l: &[u8]| -> Vec<u8> { l.iter().copied().filter(|id| has(*id)).collect() };
    let at = |id: &u8| cells.get(id).copied();
    let functions = (112..=123).any(has);
    let arrows = !those(&[79, 84, 89]).is_empty();
    let pad = has(91);
    let editing = those(&EDITING);
    let in_row = |r: i8| editing.iter().filter(|id| at(id).is_some_and(|c| c.0 == r)).count();
    // Ins, Home and PgUp in a line are the block of a big keyboard.
    let block: Vec<u8> = editing.iter().copied().chain(NUMPAD.iter().map(|k| k.0)).chain([79, 83, 84, 89]).filter(|id| has(*id)).collect();
    // Numeric keypads with fewer keys, each in its own way.
    let own = functions && pad && !has(90) && block.iter().all(|id| at(id).is_some());
    let wide = own || functions && those(&EDITING[3..]).len() == 6 && (those(&EDITING[..3]).len() > 1 || in_row(0) > 2);
    let mut out = BTreeMap::new();

    // Those that belong to no block, in order. The ones with several actions go once.
    let laid = |id: u8| line(id).is_some() || EDITING.contains(&id) || NUMPAD.iter().any(|k| k.0 == id) || matches!(id, 1 | 42 | 43 | 45 | 57 | 59 | 62 | 64 | 79 | 83 | 84 | 89 | 110 | RIGHT_WIN | 129);
    let mut controls: Vec<(&str, Form, Vec<u8>)> = vec![];
    for k in keys.iter().filter(|k| !laid(k.id)) {
        let name = k.label.split(',').next().unwrap_or(k.label);
        match controls.iter_mut().find(|c| c.0 == name) {
            Some(c) => c.2.push(k.id),
            None => controls.push((name, k.form, vec![k.id])),
        }
    }
    controls.sort_by_key(|c| c.1 == Form::Dial);
    let number = |name: &str| name.strip_prefix(['G', 'M']).and_then(|n| n.parse::<u8>().ok());
    let before = |ids: &[u8]| ids.iter().find_map(at).zip(at(&110)).is_some_and(|(c, esc)| c.0 == F_ROW && c.1 < esc.1);
    let (macros, controls): (Vec<_>, Vec<_>) = controls.into_iter().partition(|c| number(c.0).is_some() || before(&c.2));
    let (left, controls): (Vec<_>, Vec<_>) = controls.into_iter().partition(|c| matches!(c.0, "Logo" | "Brightness"));

    let top = if functions { if wide { 1.25 } else { 1.0 } } else { 0.0 };
    let row = |out: &mut BTreeMap<u8, Spot>, r: i8, mut x: f32, list: &[(u8, f32)]| {
        for (id, w) in list {
            if has(*id) {
                out.insert(*id, [if r == F_ROW { 0.0 } else { top + r as f32 }, x, *w, 1.0]);
            }
            x += w;
        }
    };
    let ones = |l: std::ops::RangeInclusive<u8>| l.map(|id| (id, 1.0)).collect::<Vec<_>>();

    // Beside the main block, if they are not in one of their own: row, column and key.
    let mut side: Vec<(i8, usize, u8)> = vec![];
    let mut first: Vec<(usize, u8)> = vec![];
    let mut loose = vec![];
    // Without a row for the F keys, Esc takes the place of the backtick.
    let backtick = !functions && has(110) && has(1);
    if !wide {
        for id in backtick.then_some(1).into_iter().chain(editing.iter().copied()) {
            match at(&id) {
                Some((F_ROW, c)) => first.push((c, id)),
                Some((r, c)) if r < LAST => side.push((r, c, id)),
                _ if functions && (pad || EDITING[..3].contains(&id)) => first.push((usize::MAX, id)),
                _ => loose.push(id),
            }
        }
        let free: Vec<i8> = (0..LAST).filter(|r| side.iter().all(|s| s.0 != *r)).collect();
        while functions && loose.len() > free.len() {
            first.push((usize::MAX, loose.remove(0)));
        }
        side.extend(free.into_iter().chain((0..LAST).cycle()).zip(loose).map(|(r, id)| (r, usize::MAX, id)));
        side.sort();
        first.sort_by_key(|f| f.0);
    }
    let small = arrows && !wide;
    // Half-height arrows: all in the last row, and the one up before the one down.
    let laptop = small && side.is_empty() && [79, 83, 84, 89].iter().all(|id| at(id).is_some_and(|c| c.0 == LAST)) && at(&83).map(|c| c.1) < at(&84).map(|c| c.1);
    let columns = (0..LAST).map(|r| side.iter().filter(|s| s.0 == r).count()).max().unwrap_or(0).max((small && !laptop) as usize) as f32;
    let edge = 15.0 + columns;
    for r in 0..LAST {
        let list: Vec<(u8, f32)> = side.iter().filter(|s| s.0 == r).map(|s| (s.2, 1.0)).collect();
        row(&mut out, r, edge - list.len() as f32, &list);
    }

    // Main block.
    let jis = plate == Plate::Jis;
    let tall = plate != Plate::Ansi;
    row(&mut out, 0, 0.0, &[(if functions || !has(110) { 1 } else { 110 }, 1.0)]);
    row(&mut out, 0, 1.0, &ones(2..=13));
    row(&mut out, 0, if jis { 14.0 } else { 13.0 }, &[(15, if jis { 1.0 } else { 2.0 })]);
    row(&mut out, 1, 0.0, &[(16, 1.5)]);
    row(&mut out, 1, 1.5, &ones(17..=28));
    row(&mut out, 2, 0.0, &[(30, 1.75)]);
    row(&mut out, 2, 1.75, &ones(31..=41));
    if tall {
        row(&mut out, 2, 12.75, &[(42, 1.0)]);
    } else {
        row(&mut out, 1, 13.5, &[(42, 1.5)]);
        row(&mut out, 2, 12.75, &[(43, 2.25)]);
    }
    row(&mut out, 3, 0.0, &if has(45) { [(44, 1.25), (45, 1.0)] } else { [(44, 2.25), (45, 0.0)] });
    row(&mut out, 3, 2.25, &ones(46..=55));
    let to = if small && !laptop && has(83) { edge - 2.0 } else { 15.0 };
    let from = if jis { 13.25 } else { 12.25 };
    row(&mut out, 3, from, &[(57, to - from)]);

    // Last row: the space bar takes what the others leave.
    let mut mods = those(&[58, 59, 127, 60]);
    let own_fn = at(&59).zip(at(&127)).is_some_and(|(f, w)| f.0 == w.0 && f.1 < w.1);
    mods.retain(|id| *id != 59 || own_fn);
    let w = (3.75 / mods.len().max(1) as f32).clamp(1.0, 1.25);
    row(&mut out, LAST, 0.0, &mods.iter().map(|id| (*id, w)).collect::<Vec<_>>());
    let from = if laptop { 12.0 } else if small { edge - 3.0 } else { 15.0 };
    let mut right = those(&[62, RIGHT_WIN, 59, 129, 64]);
    right.retain(|id| *id != 59 || !own_fn);
    let space = w * mods.len() as f32;
    let w = ((from - space - 6.25) / right.len().max(1) as f32).clamp(1.0, 1.25);
    let end = from - w * right.len() as f32;
    row(&mut out, LAST, end, &right.iter().map(|id| (*id, w)).collect::<Vec<_>>());
    row(&mut out, LAST, space, &[(61, end - space)]);

    let pad_at = if wide { 18.5 } else if laptop || !side.is_empty() || columns == 0.0 { edge + 0.25 } else { 15.0 };
    if own {
        let from = block.iter().filter_map(|id| Some(at(id)?.1)).min().unwrap_or(0);
        for id in &block {
            let (r, c) = at(id).unwrap_or_default();
            row(&mut out, r, 15.25 + (c - from) as f32, &[(*id, 1.0)]);
        }
    } else if wide {
        for (r, l) in [[75, 80, 85], [76, 81, 86]].into_iter().enumerate() {
            row(&mut out, r as i8, 15.25, &l.map(|id| (id, 1.0)));
        }
        row(&mut out, F_ROW, 15.25, &EDITING[..3].iter().map(|id| (*id, 1.0)).collect::<Vec<_>>());
        row(&mut out, 3, 16.25, &[(83, 1.0)]);
        row(&mut out, LAST, 15.25, &[(79, 1.0), (84, 1.0), (89, 1.0)]);
    } else if laptop {
        row(&mut out, LAST, 12.0, &[(79, 1.0), (83, 1.0), (89, 1.0)]);
        row(&mut out, LAST, 13.0, &[(84, 1.0)]);
    } else if arrows {
        row(&mut out, 3, edge - 2.0, &[(83, 1.0)]);
        row(&mut out, LAST, edge - 3.0, &[(79, 1.0), (84, 1.0), (89, 1.0)]);
    }
    if pad && !own {
        for (r, l) in [[90, 95, 100, 105], [91, 96, 101, 106], [92, 97, 102, 0], [93, 98, 103, 108]].into_iter().enumerate() {
            row(&mut out, r as i8, pad_at, &l.map(|id| (id, 1.0)));
        }
        let tight = pad_at < edge;
        row(&mut out, LAST, if tight { edge } else { pad_at }, &[(99, if tight { 1.0 } else { 2.0 }), (104, 1.0)]);
    }
    let end = if own { block.iter().filter_map(|id| Some(out.get(id)?[1] + 1.0)).fold(0.0, f32::max) } else if pad { pad_at + 4.0 } else if wide { 18.25 } else { edge };

    // The row of the F keys shares what is left among its gaps, and the controls go at its end if they fit.
    let n = controls.len();
    let mut places: Vec<[f32; 3]> = vec![];
    if functions && wide {
        row(&mut out, F_ROW, 0.0, &[(110, 1.0)]);
        for (from, x) in [(112, 2.0), (116, 6.5), (120, 11.0)] {
            row(&mut out, F_ROW, x, &ones(from..=from + 3));
        }
        let from = if own { end } else if pad { pad_at } else if those(&EDITING[..3]).is_empty() { 15.25 } else { end };
        if end > from {
            let w = ((end - from) / n.max(1) as f32).min(1.0);
            places = (0..n).map(|i| [0.0, end - w * (n - i) as f32, w]).collect();
        }
    } else if functions {
        let count = (13 + first.len() + n) as f32;
        let w = (end / count).min(1.0);
        let gap = (end - w * count) / 4.0;
        let mut x = 0.0;
        for id in [110].into_iter().chain(112..=123).chain(first.iter().map(|f| f.1)) {
            row(&mut out, F_ROW, x, &[(id, w)]);
            x += w + if matches!(id, 110 | 115 | 119 | 123) { gap } else { 0.0 };
        }
        places = (0..n).map(|i| [0.0, x + i as f32 * w, w]).collect();
    } else if columns == 1.0 {
        places = (0..3).filter(|r| side.iter().all(|s| s.0 != *r)).map(|r| [r as f32, end - 1.0, 1.0]).collect();
    }
    if places.len() < n {
        places = (0..n).map(|i| [-1.25, end - (n - i) as f32, 1.0]).collect();
    }
    let big = wide && !own && places.iter().all(|p| p[0] == 0.0);
    for ((_, form, ids), [r, x, w]) in controls.into_iter().zip(places) {
        let at = match form {
            Form::Button => [r + 0.125, x + 0.125 * w, 0.75 * w, 0.75],
            // On the big ones it stands out of the corner.
            Form::Dial if big => [r - 0.15, x + w - 0.95, 1.3, 1.3],
            _ => [r, x, w, 1.0],
        };
        out.extend(ids.into_iter().map(|id| (id, at)));
    }
    for ((_, _, ids), x) in left.into_iter().zip([0.0f32, 1.0]) {
        out.extend(ids.into_iter().map(|id| (id, [-1.125, x + 0.125, 0.75, 0.75])));
    }
    // Macro keys: a column on the left and, if there are more, over the F keys.
    for (name, _, ids) in macros {
        let row = ids.iter().find_map(at).map(|c| if c.0 == F_ROW { 1.0 - top } else { c.0 as f32 + 1.0 });
        let n = row.or(number(name).map(f32::from)).unwrap_or(0.0);
        out.extend(ids.into_iter().map(|id| (id, if n <= 5.0 { [top + n - 1.0, -1.25, 1.0, 1.0] } else { [-1.25, n - 4.0, 1.0, 1.0] })));
    }

    // Half-height arrows and tall keys.
    if laptop {
        for (id, down) in [(83, 0.0), (84, 0.5)] {
            if let Some(k) = out.get_mut(&id) {
                (k[0], k[3]) = (k[0] + down, 0.5);
            }
        }
    }
    if tall && has(43) {
        out.insert(43, [top + 1.0, 13.75, 1.25, 2.0]);
    }
    for id in if own { [0, 0] } else { [106, 108] } {
        if let Some(k) = out.get_mut(&id) {
            k[3] = 2.0;
        }
    }
    let from = |i: usize| out.values().map(|k| k[i]).fold(0.0, f32::min);
    let (y, x) = (from(0), from(1));
    out.values_mut().for_each(|k| (k[0], k[1]) = (k[0] - y, k[1] - x));
    out
}

pub const FN: u8 = 59;

/// Cells of the 6 x 22 light matrix that light a key. Columns follow EasyRazer (GPL-3.0-or-later),
/// with ISO keys in the gaps the ANSI layout leaves. The backslash is in two places, one per layout.
pub fn cells(id: u8) -> Vec<(usize, usize)> {
    const COLUMNS: [&[u8]; 6] = [
        &[110, 0, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 123, 124, 125, 126],
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 15, 75, 80, 85, 90, 95, 100, 105],
        &[16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 42, 76, 81, 86, 91, 96, 101, 106],
        &[30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 0, 0, 0, 92, 97, 102],
        &[44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 0, 57, 0, 83, 0, 93, 98, 103, 108],
        &[58, 127, 60, 0, 0, 0, 61, 0, 0, 0, 62, 59, 129, 64, 79, 84, 89, 0, 99, 104],
    ];
    COLUMNS.iter().enumerate().flat_map(|(r, row)| row.iter().enumerate().filter(move |(_, k)| **k == id && id != 0).map(move |(c, _)| (r, c + 1))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{keyboards, razer_keyboard, razer_keys, razer_lights};

    /// Nothing over anything else nor out of the board, in none of the versions.
    fn check(name: &str, keys: &[Key]) {
        let mut ids: Vec<u8> = keys.iter().map(|k| k.id).collect();
        ids.sort();
        assert!(ids.windows(2).all(|p| p[0] != p[1]), "{name}: a key twice");
        for version in ["", "ansi", "jis"] {
            let at = |k: &Key| k.other.iter().find(|o| o.0 == version).map_or(Some([k.row, k.x, k.w, k.h]), |o| o.1);
            let placed: Vec<(&Key, Spot)> = keys.iter().filter_map(|k| Some((k, at(k)?))).collect();
            assert!(placed.len() + 1 >= keys.len(), "{name} {version}: missing keys");
            for (i, (a, p)) in placed.iter().enumerate() {
                assert!(p[0] >= 0.0 && p[1] >= 0.0 && p[2] >= 0.5 && p[3] >= 0.5 && p[0] + p[3] <= 7.7 && p[1] + p[2] <= 24.2, "{name} {version}: {} at {p:?}", a.label);
                for (b, q) in &placed[i + 1..] {
                    let same = a.form != Form::Key && a.form == b.form && p == q && a.label.split(',').next() == b.label.split(',').next();
                    let over = (0..2).all(|d| p[d] + 0.01 < q[d] + q[3 - d] && q[d] + 0.01 < p[d] + p[3 - d]);
                    assert!(same || !over, "{name} {version}: {} at {p:?} over {} at {q:?}", a.label, b.label);
                }
            }
        }
    }

    #[test]
    fn every_keyboard_has_its_keys_in_place() {
        let mut all = keyboards::drawn();
        let count = all.len();
        all.extend(razer_keyboard::drawn());
        all.extend(razer_lights::pids().filter_map(|(pid, name)| Some((name.to_string(), razer_keys::keys(razer_keys::matrix(pid)?)))));
        all.extend([Board::ProTkl, Board::Tkl, Board::Full].map(|b| (format!("{b:?}"), board(b))));
        assert!(count > 150 && all.len() > count + 50, "{count} {}", all.len());
        for (name, keys) in &all {
            if std::env::var("DRAW").is_ok() {
                println!("DRAW {name} {}", serde_json::to_string(keys).unwrap());
            }
            check(name, keys);
        }
    }

    #[test]
    fn places() {
        let at = |keys: &[Key], id| keys.iter().find(|k| k.id == id).map(|k| [k.row, k.x, k.w, k.h]);
        let full = board(Board::Full);
        assert_eq!([at(&full, 43), at(&full, 44), at(&full, 45), at(&full, 42)], [Some([2.25, 13.75, 1.25, 2.0]), Some([4.25, 0.0, 1.25, 1.0]), Some([4.25, 1.25, 1.0, 1.0]), Some([3.25, 12.75, 1.0, 1.0])]);
        assert_eq!(full.iter().find(|k| k.id == 43).unwrap().other, [("ansi", Some([3.25, 12.75, 2.25, 1.0]))]);
        assert_eq!((at(&full, 108), at(&full, 99)), (Some([4.25, 21.5, 1.0, 2.0]), Some([5.25, 18.5, 2.0, 1.0])));
        // Without the key next to the left Shift, it is an ANSI keyboard and there is nothing to choose.
        let mut us = full.clone();
        us.retain(|k| k.id != 45);
        arrange(&mut us, [], None);
        assert!(at(&us, 44) == Some([4.25, 0.0, 2.25, 1.0]) && us.iter().all(|k| k.other.is_empty()));
        // The keyboard says which one it is.
        let mut jis = full.clone();
        arrange(&mut jis, [], Some(Plate::Jis));
        assert!(at(&jis, 45).is_none() && at(&jis, 15) == Some([1.25, 14.0, 1.0, 1.0]) && jis.iter().all(|k| k.other.is_empty()));
    }
}
