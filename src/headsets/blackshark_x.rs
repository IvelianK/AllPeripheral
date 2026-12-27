// SPDX-FileCopyrightText: 2026 everyoneexe
// SPDX-FileCopyrightText: 2026 Battery Hub contributors
// SPDX-License-Identifier: MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Razer BlackShark V3 X HyperSpeed.
use super::*;

const POWER_CLASS: u8 = 7;
const SOUND_CLASS: u8 = 0x18;
/// Added to a command to read it.
const GET: u8 = 0x80;

const PRESET: u8 = 0;
const EQ: u8 = 1;
const SIDETONE: u8 = 3;
const NOISE: u8 = 0x0f;
const TIMER: u8 = 3;
const SAVING: u8 = 8;
const LEVEL: u8 = 0;
const CHARGING: u8 = 4;

/// `all` for the Xbox version; only the battery of the other one is known.
pub fn read(io: &Io, all: bool) -> Result<Vec<Setting>> {
    let level = get(io, POWER_CLASS, LEVEL, &[0])?[1];
    // The receiver answers for a headset that is off.
    if level == 0 {
        return Err(Error::Offline);
    }
    let level = if level <= 100 { Ok((Some(level as u32), get(io, POWER_CLASS, CHARGING, &[0])?[1] == 1)) } else { rejected("battery level out of range") };
    let mut s = vec![battery(level)?];
    if all {
        let gains: Vec<i8> = get(io, SOUND_CLASS, EQ, &[0, 1])?[2..12].iter().map(|b| if b & 0x80 != 0 { -((b & 0x7f) as i8) } else { *b as i8 }).collect();
        let t = get(io, POWER_CLASS, TIMER, &[0])?;
        let minutes = if get(io, POWER_CLASS, SAVING, &[0])?[1] == 0 { 0 } else { u16::from_be_bytes([t[0], t[1]]) / 60 };
        let kind = Kind::Bands { labels: octaves(), min: -6, max: 6 };
        s.extend([
            // Before the preset: a profile is applied in this order, and the curve selects the custom one.
            known(unread("eq", SOUND, "Equalizer", kind, "Changing it selects the custom preset."), gains),
            known(choice("eq_preset", SOUND, "Preset", &["Custom", "Game", "Movie", "Music"]), get(io, SOUND_CLASS, PRESET, &[0, 1])?[3]),
            known(sidetone(15), get(io, SOUND_CLASS, SIDETONE, &[0, 3])?[2]),
            with(toggle("mic_noise", MIC, "Microphone noise reduction"), get(io, SOUND_CLASS, NOISE, &[0])?[1] != 0),
            known(idle_choice(&[0, 15, 30, 45, 60]), minutes),
        ]);
    }
    Ok(s)
}

pub fn write(io: &Io, id: &str, i: &Input) -> Result<()> {
    let n = i.n as u8;
    let set = |class, command, args: &[u8]| ask(io, class, command, args.len() as u8, args).map(drop);
    match id {
        "eq" => {
            set(SOUND_CLASS, PRESET, &[0, 1, 0, 0])?;
            let wire = i.bands.iter().map(|g| g.round().abs() as u8 | if *g <= -0.5 { 0x80 } else { 0 });
            set(SOUND_CLASS, EQ, &[0, 1].into_iter().chain(wire).collect::<Vec<_>>())
        }
        "eq_preset" => set(SOUND_CLASS, PRESET, &[0, 1, 0, n]),
        "sidetone" => set(SOUND_CLASS, SIDETONE, &[0, 3, n]),
        "mic_noise" => set(SOUND_CLASS, NOISE, &[0, n]),
        "idle" => {
            set(POWER_CLASS, SAVING, &[0, (n > 0) as u8])?;
            if n > 0 { set(POWER_CLASS, TIMER, &(i.n * 60).to_be_bytes()) } else { Ok(()) }
        }
        _ => invalid("unknown setting"),
    }
}

fn get(io: &Io, class: u8, command: u8, args: &[u8]) -> Result<[u8; 53]> {
    ask(io, class, command | GET, if command == SIDETONE && class == SOUND_CLASS { 3 } else { 2 }, args)
}

/// The data of the answer.
fn ask(io: &Io, class: u8, command: u8, size: u8, args: &[u8]) -> Result<[u8; 53]> {
    let mut f = padded(&[&[7, 0, 0, 0, 0, 0, size, class, command], args].concat(), 64);
    f[62] = sum(&f);
    io.main.feature(&f)?;
    for _ in 0..6 {
        io.main.pause(50);
        let mut b = [0; 64];
        b[0] = 7;
        // 1 while it is busy.
        if io.main.get_feature(&mut b)? > 62 && b[0] == 7 && b[7..9] == [class, command] && b[1] > 1 {
            return if b[1] == 2 && b[62] == sum(&b) { Ok(b[9..62].try_into().unwrap()) } else { rejected("unknown response") };
        }
    }
    Err(Error::Offline)
}

fn sum(f: &[u8]) -> u8 {
    f[3..61].iter().fold(0, |a, b| a ^ b)
}

#[cfg(test)]
mod tests {
    use super::{super::fake::*, *};

    fn reply(status: u8, class: u8, command: u8, data: &[u8]) -> Vec<u8> {
        let mut f = padded(&[&[7, status, 0, 0, 0, 0, data.len() as u8, class, command], data].concat(), 64);
        f[62] = sum(&f);
        f
    }

    /// Keeps what it is told, starting with what the captures of the source show.
    struct Memory(RefCell<(Commands, Vec<u8>)>);
    /// Class, command and data.
    type Commands = Vec<(u8, u8, Vec<u8>)>;

    impl Port for Memory {
        fn feature(&self, f: &[u8]) -> Result<()> {
            let s = &mut *self.0.borrow_mut();
            assert_eq!((f.len(), f[0], f[62]), (64, 7, sum(f)));
            let now = &mut s.0.iter_mut().find(|r| (r.0, r.1) == (f[7], f[8] & 0x7f)).unwrap().2;
            if f[8] & GET == 0 {
                now[..f[6] as usize].copy_from_slice(&f[9..9 + f[6] as usize]);
            }
            s.1 = reply(2, f[7], f[8], now);
            Ok(())
        }
        fn get_feature(&self, b: &mut [u8]) -> Result<usize> {
            b.copy_from_slice(&self.0.borrow().1);
            Ok(b.len())
        }
        fn write(&self, _: &[u8]) -> Result<()> {
            unreachable!()
        }
        fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
            Ok(0)
        }
        fn input(&self, _: &mut [u8]) -> Result<usize> {
            unreachable!()
        }
        fn pause(&self, _: u64) {}
    }

    #[test]
    fn everything_comes_back() {
        let all = [(7, 0, vec![0, 92]), (7, 4, vec![0, 0]), (0x18, 1, vec![0, 1, 1, 2, 3, 4, 5, 6, 0x81, 0x82, 0x83, 0x84]), (7, 3, vec![0x0e, 0x10]), (7, 8, vec![0, 1]), (0x18, 0, vec![0, 1, 0, 2]), (0x18, 3, vec![0, 3, 0]), (0x18, 0x0f, vec![0, 1])];
        let memory = Memory(RefCell::new((all.into(), vec![])));
        let model = models::MODELS.iter().find(|m| matches!(m.proto, Proto::BlackSharkX { all: true })).unwrap();
        crate::fuzz::contract(&mut Headset::new(model, Io::new(Box::new(memory), None)), &[]);
    }

    /// What the captures of the source show.
    fn headset(level: u8) -> Fake {
        let f = Fake::default();
        f.0.borrow_mut().replies = [
            (7, 0x80, vec![0, level]), (7, 0x84, vec![0, 0]),
            (0x18, 0x81, vec![0, 1, 1, 2, 3, 4, 5, 6, 0x81, 0x82, 0x83, 0x84]), (7, 0x83, vec![0x0e, 0x10]), (7, 0x88, vec![0, 1]),
            (0x18, 0x80, vec![0, 1, 0, 2]), (0x18, 0x83, vec![0, 3, 0]), (0x18, 0x8f, vec![0, 1]),
        ].map(|(class, command, data)| reply(2, class, command, &data)).into();
        f
    }

    #[test]
    fn settings() {
        let f = headset(92);
        let s = read(&f.io(), true).unwrap();
        assert_eq!((text(&s, "battery"), text(&s, "eq"), text(&s, "eq_preset")), (json!("92 %"), json!([1, 2, 3, 4, 5, 6, -1, -2, -3, -4]), json!(2)));
        assert_eq!((text(&s, "sidetone"), text(&s, "mic_noise"), text(&s, "idle")), (json!(0), json!(true), json!(60)));
        let sent = f.sent();
        assert_eq!(sent[0], ([&[7, 0, 0, 0, 0, 0, 2, 7, 0x80][..], &[0; 53], &[0x85]].concat(), 64));
        assert_eq!(sent[6].0[..11], [7, 0, 0, 0, 0, 0, 3, 0x18, 0x83, 0, 3]);
        writable(&s, |id, i| write(&Fake::default().io(), id, i));
        assert_eq!(read(&headset(92).io(), false).unwrap().len(), 1);
        assert_eq!(read(&headset(0).io(), false).err(), Some(Error::Offline));
    }

    #[test]
    fn changes() {
        let f = Fake::default();
        // Busy at first.
        f.0.borrow_mut().replies = vec![reply(1, 0x18, 0, &[0; 4]), reply(2, 0x18, 0, &[]), reply(2, 0x18, 1, &[0; 12])].into();
        write(&f.io(), "eq", &gains(vec![1., 2., 3., 4., 5., 6., -1., 0., 0., -6.])).unwrap();
        let sent = f.sent();
        assert_eq!(sent[0].0[6..12], [4, 0x18, 0, 0, 1, 0]);
        assert_eq!((&sent[1].0[6..21], sent[1].0[62]), (&[0x0c, 0x18, 1, 0, 1, 1, 2, 3, 4, 5, 6, 0x81, 0, 0, 0x86][..], 0x14));
        f.0.borrow_mut().replies = vec![reply(2, 7, 8, &[0; 2]), reply(2, 7, 3, &[0; 2])].into();
        write(&f.io(), "idle", &n(60)).unwrap();
        let sent = f.sent();
        assert_eq!((&sent[0].0[6..11], &sent[1].0[6..11]), (&[2, 7, 8, 0, 1][..], &[2, 7, 3, 0x0e, 0x10][..]));
        f.0.borrow_mut().replies = vec![reply(3, 0x18, 3, &[0; 3])].into();
        assert!(matches!(write(&f.io(), "sidetone", &n(15)), Err(Error::Rejected(_))));
        assert_eq!(write(&f.io(), "sidetone", &n(15)), Err(Error::Offline));
    }
}
