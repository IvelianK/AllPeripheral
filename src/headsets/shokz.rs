// SPDX-FileCopyrightText: 2026 Tanner Harkin
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Shokz OpenMeet, through its Loop120 receiver, which passes on the messages over a Bluetooth channel once it is told to open it.
use super::*;

/// Report and kind of message to read from the receiver, order it, and the same for the headset.
type To = (u8, u32);
const ASK_RECEIVER: To = (0x12, 0x11);
const TELL_RECEIVER: To = (0x12, 0x10);
const ASK: To = (0x14, 2);
const TELL: To = (0x14, 1);

const ADDRESS: u32 = 1;
const CHANNEL: u32 = 7;
const LINKED: u32 = 9;
const MODEL: u32 = 12;
const OPEN: u32 = 5;
/// Bluetooth service of the messages of the headset.
const SERVICE: [u8; 2] = [0xf0, 0xfe];

const EQ: u32 = 8;
const TWO: u32 = 16;
const PROMPTS: u32 = 24;
/// Voice, tones and none.
const KINDS: [[u8; 4]; 3] = [[0; 4], [0, 0, 1, 0], [1, 0, 0, 0]];
/// Setting, message that reads it and message that changes it, all of them with 1 or 0 in the first byte.
const SWITCHES: [(&str, &str, &str, &str, u32, u32); 5] = [
    ("prompts_buttons", SOUND, "Button sounds", "", 18, 22),
    ("mic_reminder", MIC, "Reminder that the microphone is muted", "", 21, 25),
    ("light", LIGHT, "Busy light", "It comes on during calls.", 20, 24),
    ("bt_focus", LINK, "Reject calls from the other device during a call", "", 19, 23),
    ("bt_priority", LINK, "The sound of the computer goes first", "", 22, 26),
];
const VOLUME: (u32, u32) = (17, 21);
const IDLE: (u32, u32) = (23, 27);

pub fn read(io: &Io) -> Result<Vec<Setting>> {
    open(io)?;
    let get = |what| talk(io, ASK, what, &[]);
    let charging = get(25)?;
    let level = match get(3)?[..] {
        [0, n @ 0..=9, ..] => Ok((Some((n as u32 + 1) * 10), charging.len() > 3 && charging[2] != 1 && charging[3] != 1)),
        _ => rejected("battery level out of range"),
    };
    let prompts = get(PROMPTS)?;
    let mut s = vec![
        battery(level)?,
        known(unread("eq_preset", SOUND, "Equalizer", Kind::Choice { options: vec![opt(1, "Standard"), opt(2, "Voice")] }, ""), get(EQ)?.get(1).copied()),
        with(choice("prompts", SOUND, "Prompts", &["Voice", "Tones", "Off"]), KINDS.iter().position(|k| *k == prompts[..])),
        known(unread("prompts_volume", SOUND, "Prompt volume", Kind::Choice { options: vec![opt(2, "Low"), opt(0, "Medium"), opt(1, "High")] }, ""), get(VOLUME.0)?.first().copied()),
    ];
    for (id, group, label, help, reg, _) in SWITCHES {
        s.push(known(Setting { help, ..toggle(id, group, label) }, get(reg)?.first().filter(|v| **v < 2).map(|v| *v == 1)));
    }
    s.push(known(toggle("bt_two", LINK, "Connect to two devices at the same time"), get(TWO)?.get(1).filter(|v| **v < 2).map(|v| *v == 1)));
    s.push(known(idle_choice(&[0, 15, 30, 60, 120, 240, 360, 480]), get(IDLE.0)?.first_chunk().map(|b| u32::from_le_bytes(*b))));
    Ok(s)
}

pub fn write(io: &Io, id: &str, i: &Input) -> Result<()> {
    open(io)?;
    let value = (i.n as u32).to_le_bytes();
    // What it answers when it is read afterwards.
    let (reg, order, data, at) = match id {
        "eq_preset" => (EQ, 14, [value, [0; 4]].concat(), 1),
        "prompts" => (PROMPTS, 28, KINDS[i.n.min(2) as usize].to_vec(), 0),
        "prompts_volume" => (VOLUME.0, VOLUME.1, value.to_vec(), 0),
        "idle" => (IDLE.0, IDLE.1, value.to_vec(), 0),
        "bt_two" if i.n == 1 => (TWO, 17, vec![], 1),
        "bt_two" => {
            // It is told which connection to keep: the one of the receiver.
            let to = talk(io, ASK_RECEIVER, ADDRESS, &[])?;
            match to.get(..6) {
                Some(a) if a.iter().any(|b| *b != 0) => (TWO, 16, a.to_vec(), 1),
                _ => return rejected("unknown response"),
            }
        }
        _ => {
            let Some(s) = SWITCHES.iter().find(|s| s.0 == id) else { return invalid("unknown setting") };
            (s.4, s.5, value.to_vec(), 0)
        }
    };
    talk(io, TELL, order, &data)?;
    let want = match id {
        "prompts" | "idle" => &data[..],
        _ => &value[..1],
    };
    let now = talk(io, ASK, reg, &[])?;
    if now.get(at..at + want.len()) == Some(want) { Ok(()) } else { rejected("the headset does not confirm the change") }
}

/// Leaves the way to the headset open.
fn open(io: &Io) -> Result<()> {
    if talk(io, ASK_RECEIVER, LINKED, &[])?.first() != Some(&1) {
        return Err(Error::Offline);
    }
    let model = talk(io, ASK_RECEIVER, MODEL, &[])?;
    // It is empty for a moment after connecting.
    if !matches!(model.split(|b| *b == 0).next(), Some(b"C610" | b"")) {
        return rejected("the headset of that receiver is another model");
    }
    let channel = || {
        let r = talk(io, ASK_RECEIVER, CHANNEL, &[SERVICE[0], SERVICE[1], 0, 0])?;
        if r.len() < 9 { rejected("incomplete response") } else { Ok(r) }
    };
    let r = channel()?;
    if r[2] == 1 {
        return Ok(());
    }
    if r[3..9] == [0; 6] {
        return Err(Error::Offline);
    }
    talk(io, TELL_RECEIVER, OPEN, &[&r[3..9], &SERVICE].concat())?;
    for _ in 0..5 {
        io.main.pause(1000);
        if channel()?[2] == 1 {
            return Ok(());
        }
    }
    Err(Error::Offline)
}

fn field(kind: u32, data: &[u8]) -> Vec<u8> {
    [&kind.to_le_bytes(), &(data.len() as u32).to_le_bytes(), data].concat()
}

fn frame(kind: u32, what: u32, data: &[u8]) -> Vec<u8> {
    let body = field(1, &[field(2, &kind.to_le_bytes()), field(3, &what.to_le_bytes()), field(4, data)].concat());
    let size = body.len() as u16;
    [&[0xa5, 0x5a][..], &(size + 4).to_le_bytes(), &[1, 1, 0, 0], &size.to_le_bytes(), &sum(&body), &body].concat()
}

/// CRC-16/MAXIM.
fn sum(data: &[u8]) -> [u8; 2] {
    let [hi, lo] = shure::crc(data);
    [!lo, !hi]
}

/// Value of that message in a report, which may have several.
fn find(mut r: &[u8], kind: u32, what: u32) -> Option<Vec<u8>> {
    while r.len() > 12 && r[..2] == [0xa5, 0x5a] {
        let size = u16::from_le_bytes([r[8], r[9]]) as usize;
        let body = r.get(12..12 + size)?;
        // The outer field, and then the ones inside it.
        let mut left = body.get(8..).filter(|_| sum(body) == r[10..12]).unwrap_or_default();
        let mut fields: [&[u8]; 3] = [&[]; 3];
        while left.len() >= 8 {
            let n = |i: usize| u32::from_le_bytes([left[i], left[i + 1], left[i + 2], left[i + 3]]);
            let Some(data) = left[8..].get(..n(4) as usize) else { break };
            if let Some(f) = (n(0) as usize).checked_sub(2).and_then(|i| fields.get_mut(i)) {
                *f = data;
            }
            left = &left[8 + data.len()..];
        }
        if fields[0] == kind.to_le_bytes() && fields[1] == what.to_le_bytes() {
            return Some(fields[2].to_vec());
        }
        r = &r[12 + size..];
    }
    None
}

fn talk(io: &Io, (report, kind): To, what: u32, data: &[u8]) -> Result<Vec<u8>> {
    // The maker never sends them closer together.
    io.main.pause(30);
    io.drain(0)?;
    io.send(&[&[report], &frame(kind, what, data)[..]].concat(), 512)?;
    let ours = |r: &[u8]| (r[0] == report + 1).then(|| find(&r[1..], kind, what | 0x8000)).flatten();
    let r = io.receive(3000, |r| ours(r).is_some())?;
    ours(&r).ok_or(Error::Offline)
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};
    use std::rc::Rc;

    /// Answers of each message, and what it was sent.
    type State = (Vec<((u32, u32), Vec<u8>)>, Vec<u8>, Vec<(u32, u32, Vec<u8>)>);

    #[derive(Clone)]
    struct Receiver(Rc<RefCell<State>>);

    impl Port for Receiver {
        fn write(&self, f: &[u8]) -> Result<()> {
            assert_eq!((f.len(), &f[1..3]), (512, &[0xa5, 0x5a][..]));
            let n = |i: usize| u32::from_le_bytes([f[i], f[i + 1], f[i + 2], f[i + 3]]);
            let (kind, what) = (n(29), n(41));
            let data = find(&f[1..], kind, what).unwrap();
            let mut s = self.0.borrow_mut();
            let known = |k| s.0.iter().find(|r| r.0 == (k, what)).map(|r| r.1.clone());
            let reply = known(kind).unwrap_or_default();
            // With something else before it.
            s.1 = padded(&[&[f[0] + 1], &frame(3, 3, &[5])[..], &frame(kind, what | 0x8000, &reply)].concat(), 256);
            if kind == ASK.1 {
                return Ok(());
            }
            let set = |s: &mut State, k: (u32, u32), v: Vec<u8>| s.0.iter_mut().find(|r| r.0 == k).unwrap().1 = v;
            match (kind, what) {
                (0x10, OPEN) => set(&mut s, (0x11, CHANNEL), vec![0, 0, 1, 1, 2, 3, 4, 5, 6]),
                (1, 14) => set(&mut s, (2, EQ), vec![0, data[0]]),
                (1, 16 | 17) => set(&mut s, (2, TWO), vec![0, (what == 17) as u8]),
                (1, _) => set(&mut s, (2, what - 4), data.clone()),
                _ => {}
            }
            if kind != 0x11 {
                s.2.push((kind, what, data));
            }
            Ok(())
        }
        fn read(&self, b: &mut [u8], ms: i32) -> Result<usize> {
            let r = if ms > 5 { std::mem::take(&mut self.0.borrow_mut().1) } else { vec![] };
            b[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
        fn feature(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn input(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    fn receiver(model: &[u8]) -> (Receiver, Io) {
        let own = [(ADDRESS, vec![9, 8, 7, 6, 5, 4, 0, 0]), (LINKED, vec![1, 0, 0, 0]), (MODEL, model.to_vec()), (CHANNEL, vec![0, 0, 0, 1, 2, 3, 4, 5, 6])];
        let headset = [(3, vec![0, 8]), (25, vec![0, 0, 1, 0]), (EQ, vec![0, 2]), (PROMPTS, vec![0, 0, 1, 0]), (17, vec![2]), (18, vec![1, 0, 0, 0]), (19, vec![0; 4]), (20, vec![1, 0, 0, 0]), (21, vec![0; 4]), (22, vec![0; 4]), (23, vec![30, 0, 0, 0]), (TWO, vec![0, 1])];
        let all = own.into_iter().map(|(k, v)| ((0x11, k), v)).chain(headset.into_iter().map(|(k, v)| ((2, k), v))).collect();
        let r = Receiver(Rc::new(RefCell::new((all, vec![], vec![]))));
        (r.clone(), Io::new(Box::new(r), None))
    }

    #[test]
    fn everything_comes_back() {
        let model = models::MODELS.iter().find(|m| matches!(m.proto, Proto::Shokz)).unwrap();
        crate::fuzz::contract(&mut Headset::new(model, receiver(b"C610").1), &[]);
    }

    #[test]
    fn settings() {
        let (r, io) = receiver(b"C610");
        let s = read(&io).unwrap();
        assert_eq!(r.0.borrow().2, [(0x10, OPEN, vec![1, 2, 3, 4, 5, 6, 0xf0, 0xfe])]);
        assert_eq!((text(&s, "battery"), text(&s, "eq_preset"), text(&s, "prompts"), text(&s, "prompts_volume")), (json!("90 %"), json!(2), json!(1), json!(2)));
        assert_eq!((text(&s, "light"), text(&s, "bt_focus"), text(&s, "bt_two"), text(&s, "idle")), (json!(true), json!(false), json!(true), json!(30)));
        writable(&s, |id, i| write(&io, id, i));
        r.0.borrow_mut().2.clear();
        write(&io, "bt_two", &n(0)).unwrap();
        write(&io, "prompts", &n(2)).unwrap();
        write(&io, "idle", &n(480)).unwrap();
        assert_eq!(r.0.borrow().2, [(1, 16, vec![9, 8, 7, 6, 5, 4]), (1, 28, vec![1, 0, 0, 0]), (1, 27, vec![0xe0, 1, 0, 0])]);
        // The OpenMeet 2, which its source did not try, and one that is off.
        assert!(matches!(read(&receiver(b"C620").1), Err(Error::Rejected(_))));
        let (r, io) = receiver(b"C610");
        r.0.borrow_mut().0[1].1 = vec![0; 4];
        assert_eq!(read(&io).err(), Some(Error::Offline));
    }

    #[test]
    fn messages() {
        // Check value of the algorithm.
        assert_eq!(sum(b"123456789"), 0x44c2u16.to_le_bytes());
        let mut f = frame(0x11, 1, &[9]);
        assert_eq!((f.len(), &f[..12]), (53, &[&[0xa5, 0x5a, 45, 0, 1, 1, 0, 0, 41, 0][..], &sum(&f[12..])].concat()[..]));
        assert_eq!(find(&f, 0x11, 1), Some(vec![9]));
        assert_eq!(find(&f[..50], 0x11, 1), None);
        // The next one is read even if the first is damaged.
        f[10] ^= 0xff;
        assert_eq!(find(&f, 0x11, 1), None);
        f.extend(frame(0x11, 1, &[]));
        assert_eq!(find(&f, 0x11, 1), Some(vec![]));
    }
}
