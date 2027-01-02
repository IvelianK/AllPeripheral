// SPDX-FileCopyrightText: 2012-2013 Daniel Pavel, 2014-2024 Solaar contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Logitech HID++ 2.0, with long reports (0x11), or very long ones (0x12) when the data does not fit.

use hidapi::HidDevice;
use std::{sync::atomic::{AtomicUsize, Ordering}, time::{Duration, Instant}};

pub const LEN: usize = 20;
const WIDE: usize = 64;
/// Free software ids. Taken: 7 OpenRGB, A LGSTrayEx, B Solaar, D G HUB, F firmware.
const SW_IDS: [u8; 9] = [1, 2, 3, 4, 5, 6, 8, 9, 0x0c];
static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Changes on every request, so a late reply is not mistaken for another request to the same function.
fn sw_id() -> u8 {
    SW_IDS[NEXT.fetch_add(1, Ordering::Relaxed) % SW_IDS.len()]
}

#[derive(Debug, PartialEq)]
pub enum Error {
    Hid(String),
    TooLong,
    /// HID++ 2.0 error code.
    Device(u8),
    /// HID++ 1.0 error code, sent by the receiver (8 or 9: no device powered on).
    Receiver(u8),
    NoReply,
}

fn decode(req: &[u8], r: &[u8]) -> Option<Result<Vec<u8>, Error>> {
    if r.len() < 7 || r[1] != req[1] {
        return None;
    }
    match r[2] {
        0xff if r[3..5] == req[2..4] => Some(Err(Error::Device(r[5]))),
        0x8f if r[3..5] == req[2..4] => Some(Err(Error::Receiver(r[5]))),
        _ if r[2..4] == req[2..4] => Some(Ok(r[4..].to_vec())),
        _ => None,
    }
}

/// `replies` are the collections where the reply may arrive: Windows splits short and long.
/// `idempotent` allows retries: a sleeping mouse loses the first request, but resending a memory block would corrupt it.
pub fn request(out: &HidDevice, replies: &[&HidDevice], dev: u8, index: u8, func: u8, args: &[u8], idempotent: bool) -> Result<Vec<u8>, Error> {
    if args.len() > WIDE - 4 || func > 0x0f {
        return Err(Error::TooLong);
    }
    let (id, len) = if args.len() > LEN - 4 { (0x12, WIDE) } else { (0x11, LEN) };
    let mut req = vec![0; len];
    req[..4].copy_from_slice(&[id, dev, index, func << 4 | sw_id()]);
    req[4..4 + args.len()].copy_from_slice(args);
    exchange(out, replies, &req, if idempotent { 3 } else { 1 })
}

/// What to do with a register of HID++ 1.0. All but the last go in a short report.
pub const SET: u8 = 0x80;
pub const GET: u8 = 0x81;
pub const SET_LONG: u8 = 0x82;
pub const GET_LONG: u8 = 0x83;

/// Values are absolute, so it can be repeated. `out` is the collection of the long reports for `SET_LONG` and that of the short ones otherwise.
pub fn register(out: &HidDevice, replies: &[&HidDevice], dev: u8, sub: u8, register: u8, args: &[u8]) -> Result<Vec<u8>, Error> {
    let (id, len) = if sub == SET_LONG { (0x11, LEN) } else { (0x10, 7) };
    if args.len() > len - 4 {
        return Err(Error::TooLong);
    }
    let mut req = vec![0; len];
    req[..4].copy_from_slice(&[id, dev, sub, register]);
    req[4..4 + args.len()].copy_from_slice(args);
    exchange(out, replies, &req, 3)
}

/// Reads a long register from the receiver (HID++ 1.0), which only accepts short reports.
pub fn receiver_info(short: &HidDevice, replies: &[&HidDevice], sub: u8) -> Result<Vec<u8>, Error> {
    register(short, replies, 0xff, GET_LONG, 0xb5, &[sub])
}

fn exchange(out: &HidDevice, replies: &[&HidDevice], req: &[u8], tries: u8) -> Result<Vec<u8>, Error> {
    let hid = |e: hidapi::HidError| Error::Hid(e.to_string());
    for d in replies {
        // Capped: a moving mouse could fill the queue forever.
        for _ in 0..256 {
            if d.read_timeout(&mut [0; 64], 0).map_err(hid)? == 0 {
                break;
            }
        }
    }
    for _ in 0..tries {
        out.write(req).map_err(hid)?;
        let end = Instant::now() + Duration::from_millis(600);
        while Instant::now() < end {
            for d in replies {
                let mut buf = [0; 64];
                let n = d.read_timeout(&mut buf, 5).map_err(hid)?;
                if let Some(r) = decode(req, &buf[..n]) {
                    return r;
                }
            }
        }
    }
    Err(Error::NoReply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consecutive_requests_use_different_ids() {
        let ids: Vec<u8> = (0..SW_IDS.len()).map(|_| sw_id()).collect();
        assert!(ids.iter().all(|i| (1..16).contains(i)) && ids.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn reply_decoding() {
        let mut req = [0; LEN];
        req[..4].copy_from_slice(&[0x11, 1, 0, 0x0c]);
        assert_eq!(decode(&req, &[]), None);
        assert_eq!(decode(&req, &[0x11, 2, 0, 0x0c, 0, 0, 0]), None);
        assert_eq!(decode(&req, &[0x11, 1, 0, 0x0b, 0, 0, 0]), None);
        assert_eq!(decode(&req, &[0x11, 1, 0, 0x0c, 7, 0, 0]), Some(Ok(vec![7, 0, 0])));
        assert_eq!(decode(&req, &[0x10, 1, 0x8f, 0, 0x0c, 9, 0]), Some(Err(Error::Receiver(9))));
        assert_eq!(decode(&req, &[0x11, 1, 0xff, 0, 0x0c, 2, 0]), Some(Err(Error::Device(2))));
    }
}
