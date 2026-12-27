// SPDX-FileCopyrightText: 2015 Terri Cain and OpenRazer contributors
// SPDX-FileCopyrightText: 2015 Tim Theede
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Razer 90-byte report. Format per OpenRazer (GPL-2.0-or-later).

use crate::device;
use crate::keyboards::Port;

const LEN: usize = 90;
const ARGS: usize = 80;

#[derive(Debug, PartialEq)]
pub enum Error {
    Hid(String),
    TooLong,
    NotSupported,
    Failed(u8),
    /// Still busy, without what was asked for.
    Busy,
    NoReply,
}

impl From<Error> for device::Error {
    fn from(e: Error) -> Self {
        match e {
            Error::Hid(e) => device::Error::Io(e),
            Error::NoReply | Error::Failed(4) => device::Error::Offline,
            Error::Busy => device::Error::Io("the device is still busy".into()),
            e => device::Error::Rejected(format!("{e:?}")),
        }
    }
}

fn crc(r: &[u8]) -> u8 {
    r[2..88].iter().fold(0, |a, b| a ^ b)
}

pub fn encode(tid: u8, class: u8, id: u8, size: u8, args: &[u8]) -> Result<[u8; LEN], Error> {
    if args.len() > ARGS || size as usize > ARGS || args.len() > size as usize {
        return Err(Error::TooLong);
    }
    let mut r = [0; LEN];
    r[1] = tid;
    r[5] = size;
    r[6] = class;
    r[7] = id;
    r[8..8 + args.len()].copy_from_slice(args);
    r[88] = crc(&r);
    Ok(r)
}

/// `None`: not the reply to this request.
fn decode(req: &[u8; LEN], r: &[u8]) -> Option<Result<Vec<u8>, Error>> {
    if r.len() != LEN || r[1] != req[1] || r[6..8] != req[6..8] || r[88] != crc(r) {
        return None;
    }
    match r[0] {
        1 => Some(Err(Error::Busy)),
        2 => Some(Ok(r[8..8 + ARGS].to_vec())),
        5 => Some(Err(Error::NotSupported)),
        s @ (3 | 4) => Some(Err(Error::Failed(s))),
        _ => None,
    }
}

pub fn request(d: &(impl Port + ?Sized), tid: u8, class: u8, id: u8, size: u8, args: &[u8]) -> Result<Vec<u8>, Error> {
    let hid = |e: device::Error| match e {
        device::Error::Io(e) => Error::Hid(e),
        e => Error::Hid(e.to_string()),
    };
    let wait = |b: &mut [u8]| {
        d.pause(1);
        d.get_feature(b).map_err(hid)
    };
    exchange(|b| d.feature(b).map_err(hid), wait, tid, class, id, size, args)
}

/// `get` waits a millisecond before each read.
pub fn exchange(send: impl Fn(&[u8]) -> Result<(), Error>, get: impl Fn(&mut [u8]) -> Result<usize, Error>, tid: u8, class: u8, id: u8, size: u8, args: &[u8]) -> Result<Vec<u8>, Error> {
    let req = encode(tid, class, id, size, args)?;
    let mut out = [0; LEN + 1];
    out[1..].copy_from_slice(&req);
    send(&out)?;
    let mut last = Error::NoReply;
    for _ in 0..100 {
        let mut buf = [0; LEN + 1];
        let n = get(&mut buf)?;
        match decode(&req, &buf[1.min(n)..n]) {
            Some(Err(Error::Busy)) => last = Error::Busy,
            Some(r) => return r,
            None => {}
        }
    }
    match last {
        // Some orders answer busy although they are done.
        Error::Busy if id < 0x80 => Ok(req[8..8 + ARGS].to_vec()),
        e => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply() {
        let req = encode(0x1f, 0x05, 0x84, 1, &[]).unwrap();
        assert_eq!(req[88], 0x05 ^ 0x84 ^ 1);
        let mut r = req;
        assert_eq!(decode(&req, &r), None);
        r[0] = 1;
        assert_eq!(decode(&req, &r), Some(Err(Error::Busy)));
        r[0] = 5;
        assert_eq!(decode(&req, &r), Some(Err(Error::NotSupported)));
        r[0] = 2;
        r[8] = 3;
        assert_eq!(decode(&req, &r), None, "crc");
        r[88] = crc(&r);
        assert_eq!(decode(&req, &r).unwrap().unwrap()[0], 3);
        assert_eq!(decode(&req, &r[..50]), None);
        assert_eq!(encode(0, 0, 0, 81, &[]), Err(Error::TooLong));
    }

    /// As OpenRazer: "Some commands respond with 'busy' but succeed."
    #[test]
    fn busy_to_the_end() {
        let ask = |id| {
            let mut r = encode(0x1f, 0x05, id, 1, &[2]).unwrap();
            r[0] = 1;
            let get = move |b: &mut [u8]| {
                b[1..].copy_from_slice(&r);
                Ok(b.len())
            };
            exchange(|_| Ok(()), get, 0x1f, 0x05, id, 1, &[2])
        };
        assert_eq!(ask(0x02).map(|r| r[0]), Ok(2));
        assert_eq!(ask(0x82), Err(Error::Busy));
    }
}
