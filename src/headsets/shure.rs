// SPDX-FileCopyrightText: 2026 MV7+ Control contributors
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Shure MV7+ microphone.
use super::*;

/// Command class, page and number of each setting. The class is 2 for sound and 1 for the panel.
type At = [u8; 4];

const MUTE: At = [2, 0, 1, 4];
const GAIN: At = [2, 0, 1, 2];
const TONE: At = [2, 0, 2, 4];
const BEHAVIOR: At = [1, 0x0c, 0, 0xa4];
const BRIGHTNESS: At = [1, 0x0c, 0, 0x42];

/// Those kept in one byte.
fn plain() -> Vec<(At, Setting)> {
    let bright = Kind::Choice { options: vec![opt(3, "Low"), opt(4, "Medium"), opt(5, "High"), opt(6, "Maximum")] };
    vec![
        ([2, 0, 1, 0x85], toggle("mic_auto", MIC, "Automatic gain")),
        ([2, 0, 1, 0xf3], toggle("mic_gain_lock", MIC, "Lock the gain")),
        ([2, 0, 1, 6], choice("mic_low_cut", MIC, "Low-cut filter", &["Off", "75 Hz", "150 Hz"])),
        ([2, 0, 1, 0x5c], choice("mic_compressor", MIC, "Compressor", &["Off", "Low", "Medium", "High"])),
        ([2, 0, 1, 0x51], toggle("mic_limiter", MIC, "Limiter")),
        ([2, 0, 1, 0x58], toggle("mic_noise", MIC, "Microphone noise reduction")),
        ([2, 0, 3, 0x81], toggle("mic_pop", MIC, "Pop filter")),
        ([1, 0x0c, 0, 0x60], toggle("mic_mute_button", MIC, "Mute button")),
        ([2, 0, 3, 0x82], toggle("mic_reverb", MIC, "Reverb")),
        ([2, 0, 3, 0x85], toggle("mic_reverb_monitor", MIC, "Reverb in the headphones")),
        ([2, 0, 3, 0x83], choice("mic_reverb_type", MIC, "Reverb type", &["Plate", "Hall", "Studio"])),
        ([2, 0, 3, 0x84], range("mic_reverb_level", MIC, "Reverb level", 100)),
        ([2, 0, 1, 0x86], sidetone(100)),
        ([2, 3, 1, 0x86], range("volume", SOUND, "Volume", 100)),
        (BRIGHTNESS, unread("light_level", LIGHT, "Brightness", bright, "")),
    ]
}

const LIVE: EffectOpt = EffectOpt { value: "live", label: "Microphone level", colors: 0, speed: false, direction: false, keys: false, exact: false };
/// Color and theme of the effects that have one; theme 1 is the color of one's own.
const EFFECTS: [(&str, u8, u8, u8); 2] = [("breathing", 1, 0xa3, 0xa6), ("static", 2, 0xa2, 0xa5)];

pub fn read(io: &Io) -> Result<Vec<Setting>> {
    let mut s = vec![with(toggle("mic_mute", MIC, "Microphone muted"), get(io, MUTE, 1)?[0] != 0)];
    let ask = |at, len| get(io, at, len).ok();
    let word = |at| ask(at, 2).map(|v| i16::from_be_bytes([v[0], v[1]]));
    let gain = Kind::Range { min: 0.0, max: 36.0, step: 1.0, unit: "dB" };
    // It has halves too, shown rounded.
    s.push(known(unread("mic_gain", MIC, "Microphone gain", gain, ""), word(GAIN).map(|g| (g as f64 / 100.0).round())));
    let tone = Kind::Range { min: -100.0, max: 100.0, step: 10.0, unit: "%" };
    s.push(known(unread("mic_tone", MIC, "Tone, from dark to bright", tone, ""), word(TONE)));
    for (at, a) in plain() {
        let now = ask(at, 1).map(|v| v[0]);
        // Each one takes only its own kind of value.
        s.push(known(known(a, now.map(|v| v != 0)), now));
    }
    let now = match ask(BEHAVIOR, 1).map(|v| v[0]) {
        Some(0) => json!({"effect": "live"}),
        Some(b) => EFFECTS.iter().find(|e| e.1 == b).and_then(|(id, _, color, theme)| {
            ask([1, 0x0c, 0, *theme], 1).filter(|t| t[0] == 1)?;
            let c = ask([1, 0x0c, 0, *color], 4)?;
            Some(json!({"effect": id, "colors": [format!("#{:02x}{:02x}{:02x}", c[1], c[2], c[3])]}))
        }).into(),
        None => Value::Null,
    };
    s.push(with(razer::effect(&[LIVE, razer::STATIC, razer::BREATHING]), now));
    Ok(s)
}

pub fn write(io: &Io, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    match id {
        "mic_mute" => set(io, MUTE, &[n]),
        "mic_gain" => set(io, GAIN, &(i.n * 100).to_be_bytes()),
        "mic_tone" => set(io, TONE, &i.n.to_be_bytes()),
        "effect" => {
            let Some((_, behavior, color, theme)) = EFFECTS.iter().find(|e| e.0 == i.effect) else { return set(io, BEHAVIOR, &[0]) };
            let [r, g, b] = i.color;
            set(io, [1, 0x0c, 0, *color], &[0, r, g, b])?;
            set(io, [1, 0x0c, 0, *theme], &[1])?;
            set(io, BEHAVIOR, &[*behavior])
        }
        _ => match plain().into_iter().find(|(_, s)| s.id == id) {
            Some((at, _)) => set(io, at, &[n]),
            None => invalid("unknown setting"),
        },
    }
}

/// CRC-16/ANSI.
pub(super) fn crc(data: &[u8]) -> [u8; 2] {
    let step = |c: u16, _| if c & 1 != 0 { c >> 1 ^ 0xa001 } else { c >> 1 };
    data.iter().fold(0u16, |c, b| (0..8).fold(c ^ *b as u16, step)).to_be_bytes()
}

fn frame(seq: u8, kind: u8, command: &[u8]) -> Vec<u8> {
    let len = command.len() as u8 + 2;
    let body = [&[0x11, 0x22, seq, kind, 8, len, 0x70, len], command].concat();
    [&[1, body.len() as u8 + 2], &body[..], &crc(&body)].concat()
}

fn send(io: &Io, kind: u8, command: &[u8]) -> Result<()> {
    let seq = io.seq.get();
    io.seq.set(seq.wrapping_add(1));
    io.send(&frame(seq as u8, kind, command), 64)
}

fn get(io: &Io, at: At, len: usize) -> Result<Vec<u8>> {
    let [class, rest @ ..] = at;
    io.drain(0)?;
    send(io, 3, &[&[1, 2, class], &rest[..]].concat())?;
    let end = |r: &[u8]| r.get(1).map_or(0, |n| *n as usize);
    let r = io.receive(500, |r| {
        let end = end(r);
        end >= 16 && r.len() >= end + 2 && r[2..4] == [0x11, 0x22] && r[10..13] == [3, 2, class] && r[13..16] == rest && r[end..end + 2] == crc(&r[2..end])
    })?;
    let v = r[16..end(&r)].to_vec();
    if v.len() < len { rejected("incomplete response") } else { Ok(v) }
}

fn set(io: &Io, at: At, value: &[u8]) -> Result<()> {
    let [class, rest @ ..] = at;
    send(io, 0, &[&[2, 2, class], &rest[..], value].concat())?;
    // Without this one it does nothing.
    send(io, 3, &[1, 0, 0])?;
    io.main.pause(30);
    if get(io, at, value.len())? == value { Ok(()) } else { rejected("it answered with a different value") }
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    #[test]
    fn frames() {
        let hex = |b: Vec<u8>| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
        // The test vectors of the source.
        assert_eq!(crc(b"123456789"), [0xbb, 0x3d]);
        assert_eq!(hex(frame(0x18, 3, &[1, 0, 0])), "010d1122180308057005010000db83");
        assert_eq!(hex(frame(0x11, 3, &[1, 2, 2, 0, 1, 2])), "011011221103080870080102020001027dcb");
        assert_eq!(hex(frame(0x13, 0, &[2, 2, 2, 0, 1, 2, 9, 0x92])), "011211221300080a700a02020200010209922044");
        assert_eq!(hex(frame(0x1b, 0, &[2, 2, 1, 0x0c, 0, 0x42, 5])), "011111221b00080970090202010c004205c364");
        assert_eq!(hex(frame(0x15, 0, &[2, 2, 2, 0, 2, 4, 0xff, 0xd8])), "011211221500080a700a020202000204ffd83464");
    }

    fn reply(at: At, value: &[u8]) -> Vec<u8> {
        padded(&frame(0, 3, &[&[3, 2, at[0]], &at[1..], value].concat()), 64)
    }

    #[test]
    fn mv7_plus() {
        let f = Fake::default();
        let load = |all: Vec<Vec<u8>>| f.0.borrow_mut().replies = all.into();
        let mut all = vec![reply(MUTE, &[1]), reply(GAIN, &[9, 0x60]), reply(TONE, &[0xff, 0xd8])];
        all.extend(plain().iter().map(|(at, _)| reply(*at, &[if *at == BRIGHTNESS { 5 } else { 1 }])));
        all.extend([reply(BEHAVIOR, &[2]), reply([1, 0x0c, 0, 0xa5], &[1]), reply([1, 0x0c, 0, 0xa2], &[0, 0x12, 0x34, 0x56])]);
        load(all);
        let s = read(&f.io()).unwrap();
        writable(&s, |id, i| write(&Fake::default().io(), id, i));
        assert_eq!(["mic_mute", "mic_gain", "mic_tone", "mic_low_cut", "light_level", "effect"].map(|id| text(&s, id)), [json!(true), json!(24.0), json!(-40), json!(1), json!(5), json!({"effect": "static", "colors": ["#123456"]})]);
        assert_eq!(s.iter().filter(|s| s.value.is_null()).map(|s| s.id).collect::<Vec<_>>(), [""; 0]);
        f.sent();
        load(vec![reply(GAIN, &[9, 0x60])]);
        write(&f.io(), "mic_gain", &n(24)).unwrap();
        let sent = f.sent();
        assert_eq!(sent.iter().map(|s| s.0[..13][10..].to_vec()).collect::<Vec<_>>(), [vec![2, 2, 2], vec![1, 0, 0], vec![1, 2, 2]]);
        assert_eq!(sent[0].0[13..18], [0, 1, 2, 9, 0x60]);
        load(vec![reply(MUTE, &[0])]);
        assert!(matches!(write(&f.io(), "mic_mute", &n(1)), Err(Error::Rejected(_))));
        // A damaged answer is not used.
        let mut bad = reply(MUTE, &[1]);
        bad[16] = 0;
        load(vec![bad]);
        assert_eq!(read(&f.io()).err(), Some(Error::Offline));
    }
}
