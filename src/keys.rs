// SPDX-FileCopyrightText: 2026 Jyn (EasyRazer)
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Razer keys by firmware ID and physical position, in an ISO layout.
//! IDs follow EasyRazer (GPL-3.0-or-later).

use crate::device::Key;

type Row = &'static [(u8, &'static str, f32)];

/// ID 0 is a gap.
const ROWS: [Row; 6] = [
    &[(110, "Esc", 1.0), (0, "", 1.0), (112, "F1", 1.0), (113, "F2", 1.0), (114, "F3", 1.0), (115, "F4", 1.0), (0, "", 0.5), (116, "F5", 1.0), (117, "F6", 1.0), (118, "F7", 1.0), (119, "F8", 1.0), (0, "", 0.5), (120, "F9", 1.0), (121, "F10", 1.0), (122, "F11", 1.0), (123, "F12", 1.0)],
    &[(1, "`", 1.0), (2, "1", 1.0), (3, "2", 1.0), (4, "3", 1.0), (5, "4", 1.0), (6, "5", 1.0), (7, "6", 1.0), (8, "7", 1.0), (9, "8", 1.0), (10, "9", 1.0), (11, "0", 1.0), (12, "-", 1.0), (13, "=", 1.0), (15, "Backspace", 2.0), (0, "", 0.25), (75, "Ins", 1.0), (80, "Home", 1.0), (85, "PgUp", 1.0)],
    &[(16, "Tab", 1.5), (17, "Q", 1.0), (18, "W", 1.0), (19, "E", 1.0), (20, "R", 1.0), (21, "T", 1.0), (22, "Y", 1.0), (23, "U", 1.0), (24, "I", 1.0), (25, "O", 1.0), (26, "P", 1.0), (27, "[", 1.0), (28, "]", 1.0), (0, "", 1.75), (76, "Del", 1.0), (81, "End", 1.0), (86, "PgDn", 1.0)],
    &[(30, "Caps Lock", 1.75), (31, "A", 1.0), (32, "S", 1.0), (33, "D", 1.0), (34, "F", 1.0), (35, "G", 1.0), (36, "H", 1.0), (37, "J", 1.0), (38, "K", 1.0), (39, "L", 1.0), (40, ";", 1.0), (41, "'", 1.0), (42, "\\", 1.0), (43, "Enter", 1.25)],
    &[(44, "Shift", 1.25), (45, "<", 1.0), (46, "Z", 1.0), (47, "X", 1.0), (48, "C", 1.0), (49, "V", 1.0), (50, "B", 1.0), (51, "N", 1.0), (52, "M", 1.0), (53, ",", 1.0), (54, ".", 1.0), (55, "/", 1.0), (57, "Right Shift", 2.75), (0, "", 1.25), (83, "↑", 1.0)],
    &[(58, "Ctrl", 1.25), (127, "Win", 1.25), (60, "Alt", 1.25), (61, "Space", 6.25), (62, "AltGr", 1.25), (59, "Fn", 1.25), (129, "Menu", 1.25), (64, "Right Ctrl", 1.25), (0, "", 0.25), (79, "←", 1.0), (84, "↓", 1.0), (89, "→", 1.0)],
];

/// What each size adds to `ROWS`: row, position and keys.
const SYSTEM: &[(u8, f32, Row)] = &[(0, 15.25, &[(124, "PrtSc", 1.0), (125, "Scroll Lock", 1.0), (126, "Pause", 1.0)])];
const NUMPAD: &[(u8, f32, Row)] = &[
    (1, 18.5, &[(90, "Num Lock", 1.0), (95, "Num /", 1.0), (100, "Num *", 1.0), (105, "Num -", 1.0)]),
    (2, 18.5, &[(91, "Num 7", 1.0), (96, "Num 8", 1.0), (101, "Num 9", 1.0), (106, "Num +", 1.0)]),
    (3, 18.5, &[(92, "Num 4", 1.0), (97, "Num 5", 1.0), (102, "Num 6", 1.0)]),
    (4, 18.5, &[(93, "Num 1", 1.0), (98, "Num 2", 1.0), (103, "Num 3", 1.0), (108, "Num Enter", 1.0)]),
    (5, 18.5, &[(99, "Num 0", 2.0), (104, "Num .", 1.0)]),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Board {
    /// No numeric keypad, PrtSc, Scroll Lock or Pause.
    ProTkl,
    Tkl,
    Full,
}

pub fn board(b: Board) -> Vec<Key> {
    let mut out = tkl();
    let extra = [if b == Board::ProTkl { &[][..] } else { SYSTEM }, if b == Board::Full { NUMPAD } else { &[] }];
    for &(row, x, keys) in extra.into_iter().flatten() {
        out.extend(keys.iter().scan(x, |x, &(id, label, w)| {
            *x += w;
            Some(Key { id, label, row, x: *x - w, w })
        }));
    }
    out
}

fn tkl() -> Vec<Key> {
    let mut out = Vec::new();
    for (row, keys) in (0..).zip(ROWS) {
        let mut x = 0.0;
        for &(id, label, w) in keys {
            if id != 0 {
                out.push(Key { id, label, row, x, w });
            }
            x += w;
        }
    }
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
