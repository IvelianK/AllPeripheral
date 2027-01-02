// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The definitions published in the-via/keyboards (GPL-3.0), as packed by `tools/via_definitions.py`, which describes the file.
//! Only the block with the one that is wanted is expanded.

use crate::via_layout::{self, Layout};
use serde_json::Value;

const PACK: &[u8] = include_bytes!("via_known.bin");
const PER_BLOCK: usize = 32;
/// The VIA program uses other definitions since this protocol.
const NEW: u16 = 11;

/// The ids, in order, and what follows them.
fn index() -> Option<(&'static [[u8; 4]], &'static [u8])> {
    let (count, rest) = PACK.split_first_chunk()?;
    let (ids, rest) = rest.split_at_checked(u16::from_le_bytes(*count) as usize * 4)?;
    Some((ids.as_chunks().0, rest))
}

fn id([a, b, c, d]: [u8; 4]) -> (u16, u16) {
    (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]))
}

/// The definitions of some ids in a row, one line of JSON for each id.
fn block(n: usize) -> Option<String> {
    let (ids, rest) = index()?;
    let (ends, data) = rest.split_at_checked(ids.len().div_ceil(PER_BLOCK) * 4)?;
    let ends = ends.as_chunks().0;
    let end = |n: usize| ends.get(n).map(|e| u32::from_le_bytes(*e) as usize);
    let start = if n == 0 { 0 } else { end(n - 1)? };
    let mut lines = vec![];
    lzma_rs::lzma_decompress(&mut data.get(start..end(n)?)?, &mut lines).ok()?;
    String::from_utf8(lines).ok()
}

fn definitions(vid: u16, pid: u16) -> Vec<Value> {
    let at = index().and_then(|(ids, _)| ids.binary_search_by_key(&(vid, pid), |b| id(*b)).ok());
    at.and_then(|i| serde_json::from_str(block(i / PER_BLOCK)?.lines().nth(i % PER_BLOCK)?).ok()).unwrap_or_default()
}

/// Name and layout of a keyboard whose firmware speaks that protocol.
pub fn find(vid: u16, pid: u16, protocol: u16) -> Option<(String, Layout)> {
    choose(&definitions(vid, pid), protocol)
}

pub fn choose(definitions: &[Value], protocol: u16) -> Option<(String, Layout)> {
    let other = if protocol >= NEW { "old" } else { "new" };
    let d = definitions.iter().find(|d| d["firmware"] != other)?;
    Some((d["name"].as_str()?.into(), via_layout::parse(d).ok()?))
}

/// Columns of its matrix, which the numbers of the keys come from. More than one if it depends on the firmware.
pub fn columns(vid: u16, pid: u16) -> Vec<u8> {
    definitions(vid, pid).iter().filter_map(|d| via_layout::parse(d).ok()).map(|l| l.cols).collect()
}

#[cfg(test)]
type Published = ((u16, u16), Vec<Value>);

/// Read once for all the tests.
#[cfg(test)]
pub fn all() -> &'static [Published] {
    static ALL: std::sync::LazyLock<Vec<Published>> = std::sync::LazyLock::new(|| {
        let ids = index().unwrap().0;
        let blocks = (0..ids.len().div_ceil(PER_BLOCK)).map(|n| block(n).unwrap());
        let all: Vec<_> = blocks.flat_map(|b| b.lines().map(|l| serde_json::from_str(l).unwrap()).collect::<Vec<_>>()).collect();
        assert_eq!(all.len(), ids.len());
        ids.iter().map(|b| id(*b)).zip(all).collect()
    });
    &ALL
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_definition_can_be_drawn() {
        let all = all();
        assert!(all.len() > 2000 && all.is_sorted_by(|a, b| a.0 < b.0));
        for ((vid, pid), definitions) in all {
            let firmware: Vec<_> = definitions.iter().map(|d| d["firmware"].as_str()).collect();
            assert!([&[None][..], &[Some("old")], &[Some("new")], &[Some("old"), Some("new")]].contains(&&firmware[..]), "{vid:04x}:{pid:04x}");
            for d in definitions {
                let name = d["name"].as_str().unwrap();
                let l = via_layout::parse(d).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert!(!name.trim().is_empty() && !name.contains(['|', '\n']), "{vid:04x}:{pid:04x}");
                let ids: BTreeSet<u8> = l.keys.iter().map(|k| l.id(k)).collect();
                assert!(!ids.is_empty() && !ids.contains(&0) && ids.len() == l.keys.len(), "{name}");
                assert!(l.keys.iter().all(|k| k.x >= 0.0 && k.y >= 0.0 && k.w > 0.0 && k.h > 0.0), "{name}");
            }
        }
    }

    #[test]
    fn found_by_id_and_by_firmware() {
        let (name, l) = find(0xcb00, 0x1337, 12).unwrap();
        assert_eq!((&name[..], l.rows, l.cols, l.keys.len()), ("0xCB 1337", 3, 3, 9));
        assert_eq!(find(0xcb00, 0x1337, 9).map(|f| f.1.keys), Some(l.keys));
        assert!(find(0, 0, 12).is_none() && find(0xffff, 0xffff, 12).is_none() && find(0xcb00, 0x1338, 12).is_none());
        // Its first firmware had the same keys wired in another way.
        assert_eq!([9, 10, 11, 12].map(|v| find(0xcb10, 0x145f, v).unwrap().1.cols), [18, 18, 9, 9]);
        assert_eq!((columns(0xcb10, 0x145f), columns(0xcb00, 0x1337), columns(0, 0)), (vec![18, 9], vec![3], vec![]));
        // The first and the last of their blocks.
        let (ids, _) = index().unwrap();
        for i in [0, PER_BLOCK - 1, PER_BLOCK, ids.len() - 1] {
            let (vid, pid) = id(ids[i]);
            assert!([9, 12].iter().any(|v| find(vid, pid, *v).is_some()), "{i}");
        }
    }
}
