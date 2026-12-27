// SPDX-FileCopyrightText: 2012 Jonas Thedering
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Equalizer APO, if the user installed it: one file of ours in its folder and one line in its `config.txt`.
//!
//! The syntax is that of its configuration reference. Only numbers, fixed words and a checked GUID are written: no name ever reaches the file.

use super::{Band, Kind, OCTAVES, Tune, Voice};
use crate::{device::{Error, Result}, store::write_atomic};
use std::{f64::consts::PI, fmt::Write, fs, io::ErrorKind, path::Path, thread::sleep, time::Duration};

pub const FILE: &str = "AllPeripheral.txt";
/// It goes first: after a `Device:` line of the user it would only count for that device. The end of an included file undoes its own.
const LINE: &str = "Include: AllPeripheral.txt";
const RATE: f64 = 48000.0;
/// The mono one first: both work with any number of channels.
const DENOISERS: [&str; 2] = ["rnnoise_mono.dll", "rnnoise_stereo.dll"];

/// The noise suppressor, if the user copied it to the plugin folder.
pub fn denoiser(plugins: &Path) -> Option<&'static str> {
    DENOISERS.into_iter().find(|f| plugins.join(f).is_file())
}

/// The gain in dB of a filter at a frequency, with the formulas of Equalizer APO (BiQuad.cpp).
fn gain_at(b: &Band, f: f64) -> f64 {
    let a = 10f64.powf(b.gain / 40.0);
    let w = 2.0 * PI * b.freq / RATE;
    let (sn, cs) = w.sin_cos();
    let alpha = sn / (2.0 * b.q);
    let beta = 2.0 * a.sqrt() * alpha;
    let (n, d) = match b.kind {
        Kind::Peak => ([1.0 + alpha * a, -2.0 * cs, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cs, 1.0 - alpha / a]),
        Kind::LowShelf => (
            [a * (a + 1.0 - (a - 1.0) * cs + beta), 2.0 * a * (a - 1.0 - (a + 1.0) * cs), a * (a + 1.0 - (a - 1.0) * cs - beta)],
            [a + 1.0 + (a - 1.0) * cs + beta, -2.0 * (a - 1.0 + (a + 1.0) * cs), a + 1.0 + (a - 1.0) * cs - beta],
        ),
        Kind::HighShelf => (
            [a * (a + 1.0 + (a - 1.0) * cs + beta), -2.0 * a * (a - 1.0 + (a + 1.0) * cs), a * (a + 1.0 + (a - 1.0) * cs - beta)],
            [a + 1.0 - (a - 1.0) * cs + beta, 2.0 * (a - 1.0 - (a + 1.0) * cs), a + 1.0 - (a - 1.0) * cs - beta],
        ),
        Kind::LowPass => ([(1.0 - cs) / 2.0, 1.0 - cs, (1.0 - cs) / 2.0], [1.0 + alpha, -2.0 * cs, 1.0 - alpha]),
        Kind::HighPass => ([(1.0 + cs) / 2.0, -1.0 - cs, (1.0 + cs) / 2.0], [1.0 + alpha, -2.0 * cs, 1.0 - alpha]),
        Kind::Notch => ([1.0, -2.0 * cs, 1.0], [1.0 + alpha, -2.0 * cs, 1.0 - alpha]),
    };
    let (s1, c1) = (2.0 * PI * f / RATE).sin_cos();
    let (s2, c2) = (4.0 * PI * f / RATE).sin_cos();
    let size = |k: [f64; 3]| (k[0] + k[1] * c1 + k[2] * c2).powi(2) + (k[1] * s1 + k[2] * s2).powi(2);
    10.0 * (size(n).max(1e-12) / size(d).max(1e-12)).log10()
}

/// The graphic equalizer goes in a straight line between points, on a logarithmic axis.
fn graphic_at(g: &[f64], f: f64) -> f64 {
    if g.is_empty() {
        return 0.0;
    }
    let i = OCTAVES.partition_point(|o| (*o as f64) < f);
    if i == 0 || i == g.len() {
        return g[i.min(g.len() - 1)];
    }
    let [l, r] = [i - 1, i].map(|i| (OCTAVES[i] as f64).ln());
    g[i - 1] + (f.ln() - l) / (r - l) * (g[i] - g[i - 1])
}

/// The loudest point of the whole curve.
pub fn peak(t: &Tune) -> f64 {
    const STEPS: i32 = 700;
    // Beyond what is heard: a shelf at 20 Hz is louder below, and that clips too.
    let grid = (0..=STEPS).map(|i| (RATE / 2.0).powf(i as f64 / STEPS as f64));
    grid.chain(t.bands.iter().map(|b| b.freq)).chain(OCTAVES.iter().map(|f| *f as f64)).map(|f| graphic_at(&t.graphic, f) + t.bands.iter().map(|b| gain_at(b, f)).sum::<f64>()).fold(f64::MIN, f64::max)
}

/// The preamp that is written: on an output, never one that would clip.
pub fn preamp(t: &Tune) -> f64 {
    let n = if t.input { t.preamp } else { t.preamp.min(-peak(t)) };
    // Down to a tenth; adding zero takes the sign off a zero.
    (n * 10.0 + 1e-6).floor() / 10.0 + 0.0
}

fn filter(out: &mut String, b: &Band) {
    let (kind, gain) = match b.kind {
        Kind::Peak => ("PK", true),
        Kind::LowShelf => ("LSC", true),
        Kind::HighShelf => ("HSC", true),
        Kind::LowPass => ("LPQ", false),
        Kind::HighPass => ("HPQ", false),
        Kind::Notch => ("NO", false),
    };
    let gain = if gain { format!(" Gain {:.1} dB", b.gain) } else { String::new() };
    // With three decimals it would read a thousands separator.
    let _ = write!(out, "Filter: ON {kind} Fc {:.1} Hz{gain} Q {:.2}\r\n", b.freq, b.q);
}

/// Copies of the voice that come back later: milliseconds and how loud.
fn repeat(out: &mut String, channels: u16, taps: &[(u32, f64)]) {
    let rest = 1.0 / (1.0 + taps.iter().map(|t| t.1).sum::<f64>());
    for c in 1..=channels {
        let name = |i: usize| format!("AP{c}X{i}");
        let copies: Vec<String> = (0..taps.len()).map(|i| format!("{}={c}", name(i))).collect();
        let _ = write!(out, "Copy: {}\r\n", copies.join(" "));
        for (i, (ms, _)) in taps.iter().enumerate() {
            let _ = write!(out, "Channel: {}\r\nDelay: {ms} ms\r\n", name(i));
        }
        let sum: String = taps.iter().enumerate().map(|(i, (_, v))| format!("+{:.3}*{}", v * rest, name(i))).collect();
        let _ = write!(out, "Channel: all\r\nCopy: {c}={rest:.3}*{c}{sum}\r\n");
    }
}

fn voice(out: &mut String, v: Voice, channels: u16) {
    let mut f = |kind, freq, gain, q| filter(out, &Band { kind, freq, gain, q });
    match v {
        Voice::None => {}
        Voice::Radio => {
            f(Kind::HighPass, 500.0, 0.0, 0.71);
            f(Kind::HighPass, 500.0, 0.0, 0.71);
            f(Kind::Peak, 1800.0, 6.0, 1.0);
            f(Kind::LowPass, 2800.0, 0.0, 0.71);
            f(Kind::LowPass, 2800.0, 0.0, 0.71);
        }
        Voice::Phone => {
            for _ in 0..2 {
                f(Kind::HighPass, 300.0, 0.0, 0.71);
                f(Kind::LowPass, 3400.0, 0.0, 0.71);
            }
        }
        Voice::Deep => {
            f(Kind::LowShelf, 180.0, 6.0, 0.71);
            f(Kind::HighShelf, 4000.0, -5.0, 0.71);
        }
        Voice::Bright => {
            f(Kind::LowShelf, 220.0, -5.0, 0.71);
            f(Kind::HighShelf, 4000.0, 5.0, 0.71);
        }
        Voice::Echo => repeat(out, channels, &[(220, 0.45), (440, 0.2)]),
        Voice::Room => repeat(out, channels, &[(23, 0.35), (41, 0.28), (67, 0.2), (97, 0.14)]),
    }
}

/// What our file says for one device. `guid` comes from `audio::guid`, which lets nothing else through.
pub fn device(guid: &str, t: &Tune, denoiser: Option<&str>) -> String {
    let mut out = format!("Device: {guid}\r\n");
    if t.denoise && let Some(f) = denoiser {
        let _ = write!(out, "VSTPlugin: Library {f}\r\n");
    }
    let _ = write!(out, "Preamp: {:.1} dB\r\n", preamp(t));
    if t.input && t.low_cut > 0 {
        filter(&mut out, &Band { kind: Kind::HighPass, freq: t.low_cut as f64, gain: 0.0, q: 0.71 });
    }
    if t.graphic.iter().any(|g| *g != 0.0) {
        let points: Vec<String> = OCTAVES.iter().zip(&t.graphic).map(|(f, g)| format!("{f} {g:.1}")).collect();
        let _ = write!(out, "GraphicEQ: {}\r\n", points.join("; "));
    }
    t.bands.iter().for_each(|b| filter(&mut out, b));
    if t.input {
        voice(&mut out, t.voice, t.channels.clamp(1, 8));
    }
    out
}

fn failed(e: std::io::Error) -> Error {
    match e.kind() {
        ErrorKind::PermissionDenied => Error::Busy("Equalizer APO does not let this user write in its configuration folder".into()),
        ErrorKind::NotFound => Error::Busy("the configuration of Equalizer APO is missing".into()),
        _ => Error::Io(e.to_string()),
    }
}

/// Equalizer APO reads its files again on every change, and meanwhile Windows lets nobody replace them.
fn insist<T>(f: impl Fn() -> std::io::Result<T>) -> Result<T> {
    for _ in 0..20 {
        match f() {
            Err(e) if e.kind() != ErrorKind::NotFound => sleep(Duration::from_millis(10)),
            r => return r.map_err(failed),
        }
    }
    f().map_err(failed)
}

fn put(path: &Path, data: &[u8]) -> Result<()> {
    insist(|| write_atomic(path, data)).inspect_err(|_| drop(fs::remove_file(path.with_extension("tmp"))))
}

fn ours(line: &[u8]) -> bool {
    line.trim_ascii() == LINE.as_bytes()
}

/// `config.txt` without our line, wherever it ended up. The rest, byte by byte.
fn without(config: &[u8]) -> Vec<u8> {
    let (mark, rest) = config.split_at(if config.starts_with(b"\xEF\xBB\xBF") { 3 } else { 0 });
    mark.iter().copied().chain(rest.split_inclusive(|b| *b == b'\n').filter(|l| !ours(l)).flatten().copied()).collect()
}

/// Whether Equalizer APO reads our file, and it says this.
pub fn applied(folder: &Path, text: &str) -> bool {
    fs::read(folder.join("config.txt")).is_ok_and(|c| c.split(|b| *b == b'\n').any(ours)) && fs::read(folder.join(FILE)).is_ok_and(|t| t == text.as_bytes())
}

/// Whether its configuration can be written without being an administrator. It changes nothing.
pub fn writable(folder: &Path) -> bool {
    fs::OpenOptions::new().write(true).open(folder.join("config.txt")).is_ok()
}

/// Leaves our file with this text, or takes everything of ours away. `backup` keeps the `config.txt` there was before.
pub fn apply(folder: &Path, backup: &Path, text: Option<&str>) -> Result<()> {
    let (config, own) = (folder.join("config.txt"), folder.join(FILE));
    // If it is a link, the file it leads to is the one that changes.
    let config = fs::canonicalize(&config).unwrap_or(config);
    let Some(text) = text else {
        match fs::read(&config) {
            Ok(now) => {
                let clean = without(&now);
                if clean != now {
                    put(&config, &clean)?;
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(failed(e)),
        }
        return insist(|| match fs::remove_file(&own) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            r => r,
        });
    };
    let now = fs::read(&config).map_err(failed)?;
    if now.starts_with(b"\xFF\xFE") || now.starts_with(b"\xFE\xFF") {
        return Err(Error::Busy("the configuration of Equalizer APO is not a text file in UTF-8".into()));
    }
    if fs::read(&own).map_or(true, |t| t != text.as_bytes()) {
        put(&own, text.as_bytes())?;
    }
    if !now.split(|b| *b == b'\n').any(ours) {
        write_atomic(backup, &now).map_err(failed)?;
        put(&config, &[LINE.as_bytes(), b"\r\n", &now].concat())?;
    }
    Ok(())
}

#[cfg(windows)]
pub use system::{find, on};

#[cfg(windows)]
mod system {
    use std::path::PathBuf;
    use windows_registry::LOCAL_MACHINE;

    /// Its configuration and plugin folders, if it is installed.
    pub fn find() -> Option<(PathBuf, PathBuf)> {
        let k = LOCAL_MACHINE.open(r"SOFTWARE\EqualizerAPO").ok()?;
        let config = PathBuf::from(k.get_string("ConfigPath").ok()?);
        (config.is_absolute() && config.is_dir()).then_some((config, PathBuf::from(k.get_string("InstallPath").ok()?).join("VSTPlugins")))
    }

    /// Whether it is installed on that device. Names and identifiers from its DeviceAPOInfo.cpp and RegistryHelper.h.
    pub fn on(input: bool, guid: &str) -> bool {
        const OWN: [&str; 2] = ["{EACD2258-FCAC-4FF4-B36D-419E924A6D79}", "{EC1CC9CE-FAED-4822-828A-82A81A6F018F}"];
        let Ok(k) = LOCAL_MACHINE.open(format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\{}\{guid}\FxProperties", if input { "Capture" } else { "Render" })) else { return false };
        [1, 2, 5, 6, 7].iter().any(|n| k.get_string(format!("{{d04e05a6-594b-4fb6-a80d-01af5eed7d1d}},{n}")).is_ok_and(|v| OWN.iter().any(|o| v.eq_ignore_ascii_case(o))))
    }
}

/// Reads a `ParametricEQ.txt` of AutoEq, which is also how Equalizer APO writes its filters.
pub fn parse(text: &str) -> Result<(f64, Vec<Band>)> {
    let (mut preamp, mut bands) = (0.0, vec![]);
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let bad = || Error::Invalid(format!("line {} is not a filter of a ParametricEQ.txt", i + 1));
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, rest) = line.split_once(':').ok_or_else(bad)?;
        let words: Vec<&str> = rest.split_whitespace().collect();
        let after = |k: &str| words.iter().position(|w| *w == k).map(|p| words.get(p + 1).and_then(|n| n.parse::<f64>().ok()).filter(|n| n.is_finite()).ok_or_else(bad)).transpose();
        if key == "Preamp" {
            preamp = words.first().and_then(|n| n.parse().ok()).filter(|n: &f64| n.is_finite()).ok_or_else(bad)?;
            continue;
        }
        if !key.starts_with("Filter") {
            return Err(bad());
        }
        let kind = match words[..] {
            ["OFF", ..] | ["ON", "None", ..] => continue,
            ["ON", "PK" | "PEQ", ..] => Kind::Peak,
            ["ON", "LS" | "LSC" | "LSQ", ..] => Kind::LowShelf,
            ["ON", "HS" | "HSC" | "HSQ", ..] => Kind::HighShelf,
            ["ON", "LP" | "LPQ", ..] => Kind::LowPass,
            ["ON", "HP" | "HPQ", ..] => Kind::HighPass,
            ["ON", "NO", ..] => Kind::Notch,
            _ => return Err(bad()),
        };
        let shaped = matches!(kind, Kind::Peak | Kind::LowShelf | Kind::HighShelf);
        let gain = if shaped { after("Gain")?.ok_or_else(bad)? } else { 0.0 };
        let q = match after("Q")? {
            None if kind == Kind::Peak => return Err(bad()),
            q => q.unwrap_or(0.71),
        };
        bands.push(Band { kind, freq: after("Fc")?.ok_or_else(bad)?, gain, q });
    }
    if bands.is_empty() { Err(Error::Invalid("there is no filter in that text".into())) } else { Ok((preamp, bands)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::Dice;
    use std::path::PathBuf;

    const GUID: &str = "{15da89ff-beec-429d-bdd1-5480b0a2c70e}";
    /// The `config.txt` its installer leaves, Setup/config/config.txt.
    const CONFIG: &str = "Preamp: -6 dB\r\nInclude: example.txt\r\nGraphicEQ: 25 0; 40 0; 63 0";

    fn folder(name: &str, config: &[u8]) -> (PathBuf, PathBuf) {
        let d = std::env::temp_dir().join(format!("allperipheral-apo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("config")).unwrap();
        fs::write(d.join("config/config.txt"), config).unwrap();
        (d.join("config"), d.join("backup.txt"))
    }

    fn band(kind: Kind, freq: f64, gain: f64, q: f64) -> Band {
        Band { kind, freq, gain, q }
    }

    /// Its loudest point is below what is heard, or above.
    #[test]
    fn shelves_at_the_ends_do_not_clip() {
        for b in [band(Kind::LowShelf, 20.0, 12.0, 0.71), band(Kind::HighShelf, 20000.0, 12.0, 0.71)] {
            assert!(preamp(&Tune { bands: vec![b.clone()], ..Default::default() }) < -11.5, "{b:?}");
        }
    }

    #[test]
    fn one_line_in_and_out() {
        for (i, config) in [CONFIG.as_bytes(), b"", b"\xEF\xBB\xBFDevice: Speakers\n\nPreamp: 1 dB\n", b"\xE9 not utf-8\r\nInclude: AllPeripheral.txt.bak\r\n"].into_iter().enumerate() {
            let (dir, backup) = folder(&format!("line{i}"), config);
            assert!(!applied(&dir, "a") && writable(&dir));
            apply(&dir, &backup, Some("a")).unwrap();
            assert_eq!(fs::read(dir.join("config.txt")).unwrap(), [b"Include: AllPeripheral.txt\r\n", config].concat());
            assert_eq!(fs::read(&backup).unwrap(), config);
            assert!(applied(&dir, "a") && !applied(&dir, "b"));
            apply(&dir, &backup, Some("b")).unwrap();
            assert!(applied(&dir, "b"));
            assert_eq!(fs::read(&backup).unwrap(), config, "a second time does not touch the backup");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "nothing else is left there");
            for _ in 0..2 {
                apply(&dir, &backup, None).unwrap();
                assert_eq!(fs::read(dir.join("config.txt")).unwrap(), config);
                assert!(!dir.join(FILE).exists());
            }
        }
    }

    /// Its editor writes the file again: our line may move, and lose it.
    #[test]
    fn moved_by_its_editor() {
        let (dir, backup) = folder("moved", b"\xEF\xBB\xBFInclude: AllPeripheral.txt\nPreamp: -1 dB\n  Include: AllPeripheral.txt \n");
        apply(&dir, &backup, Some("a")).unwrap();
        assert!(!backup.exists(), "the line was already there");
        apply(&dir, &backup, None).unwrap();
        assert_eq!(fs::read(dir.join("config.txt")).unwrap(), b"\xEF\xBB\xBFPreamp: -1 dB\n");
    }

    #[test]
    fn it_waits_while_it_is_being_read() {
        let left = std::cell::Cell::new(3);
        let busy = || if left.replace(left.get() - 1) > 0 { Err(ErrorKind::PermissionDenied.into()) } else { Ok(7) };
        assert_eq!(insist(busy).unwrap(), 7);
        assert!(matches!(insist(|| std::io::Result::<()>::Err(ErrorKind::PermissionDenied.into())), Err(Error::Busy(_))));
        // What cannot be replaced leaves nothing of ours behind.
        let (dir, _) = folder("stuck", b"");
        fs::create_dir_all(dir.join("full.txt/x")).unwrap();
        assert!(put(&dir.join("full.txt"), b"a").is_err() && !dir.join("full.tmp").exists());
    }

    #[test]
    fn what_cannot_be_written() {
        let (dir, backup) = folder("utf16", b"\xFF\xFEP\0");
        assert_eq!(denoiser(&dir), None);
        fs::write(dir.join("rnnoise_stereo.dll"), "").unwrap();
        assert_eq!(denoiser(&dir), Some("rnnoise_stereo.dll"));
        assert!(matches!(apply(&dir, &backup, Some("a")), Err(Error::Busy(_))));
        assert!(!dir.join(FILE).exists());
        fs::remove_file(dir.join("config.txt")).unwrap();
        assert!(matches!(apply(&dir, &backup, Some("a")), Err(Error::Busy(_))) && !writable(&dir));
        apply(&dir, &backup, None).unwrap();
    }

    #[test]
    fn text_of_a_device() {
        let mut t = Tune { on: true, graphic: vec![0.0; 10], bands: vec![band(Kind::LowShelf, 105.0, 5.5, 0.7), band(Kind::Peak, 1234.56, -3.0, 1.41), band(Kind::Notch, 50.0, 0.0, 30.0)], ..Default::default() };
        t.graphic[0] = 2.0;
        let got = device(GUID, &t, None);
        assert_eq!(got, format!("Device: {GUID}\r\nPreamp: {:.1} dB\r\nGraphicEQ: 31 2.0; 63 0.0; 125 0.0; 250 0.0; 500 0.0; 1000 0.0; 2000 0.0; 4000 0.0; 8000 0.0; 16000 0.0\r\nFilter: ON LSC Fc 105.0 Hz Gain 5.5 dB Q 0.70\r\nFilter: ON PK Fc 1234.6 Hz Gain -3.0 dB Q 1.41\r\nFilter: ON NO Fc 50.0 Hz Q 30.00\r\n", preamp(&t)));
        let mic = Tune { on: true, input: true, preamp: 6.0, low_cut: 80, denoise: true, voice: Voice::Echo, ..Default::default() };
        assert_eq!(device(GUID, &mic, Some("rnnoise_mono.dll")), format!("Device: {GUID}\r\nVSTPlugin: Library rnnoise_mono.dll\r\nPreamp: 6.0 dB\r\nFilter: ON HPQ Fc 80.0 Hz Q 0.71\r\nCopy: AP1X0=1 AP1X1=1\r\nChannel: AP1X0\r\nDelay: 220 ms\r\nChannel: AP1X1\r\nDelay: 440 ms\r\nChannel: all\r\nCopy: 1=0.606*1+0.273*AP1X0+0.121*AP1X1\r\n"));
        assert!(!device(GUID, &mic, None).contains("VST"));
        assert_eq!(device(GUID, &Tune { channels: 2, ..mic.clone() }, None).matches("Copy: 2=").count(), 1);
        // Every line is a known order.
        for v in [Voice::Radio, Voice::Phone, Voice::Deep, Voice::Bright, Voice::Echo, Voice::Room] {
            let text = device(GUID, &Tune { voice: v, ..mic.clone() }, None);
            assert!(text.lines().all(|l| ["Device: ", "Preamp: ", "Filter: ON ", "Copy: ", "Channel: ", "Delay: "].iter().any(|k| l.starts_with(k))), "{text}");
        }
    }

    #[test]
    fn it_never_clips() {
        // Against the closed values: the top of a peak and the flat part of a shelf.
        assert!((gain_at(&band(Kind::Peak, 1000.0, 6.0, 1.0), 1000.0) - 6.0).abs() < 1e-9);
        assert!((gain_at(&band(Kind::LowShelf, 200.0, 6.0, 0.7), 1.0) - 6.0).abs() < 0.01);
        assert!((gain_at(&band(Kind::HighShelf, 2000.0, -4.0, 0.7), 23000.0) + 4.0).abs() < 0.05);
        assert!((gain_at(&band(Kind::HighPass, 1000.0, 0.0, 0.5), 1000.0) + 6.02).abs() < 0.01);
        let of = |bands: Vec<Band>, graphic: Vec<f64>, preamp: f64| super::preamp(&Tune { bands, graphic, preamp, ..Default::default() });
        assert_eq!(of(vec![], vec![], 0.0), 0.0);
        assert_eq!(of(vec![band(Kind::Peak, 1003.0, 6.0, 30.0)], vec![], 0.0), -6.0);
        assert_eq!(of(vec![band(Kind::Peak, 1000.0, 6.0, 1.0); 2], vec![3.0; 10], 5.0), -15.0);
        assert_eq!(of(vec![], vec![-2.0; 10], -20.0), -20.0, "a lower one of the user is kept");
    }

    /// The first lines of results/crinacle/711 in-ear of AutoEq, in its format.
    #[test]
    fn file_of_autoeq() {
        let (p, b) = parse("\u{feff}Preamp: -6.2 dB\r\nFilter 1: ON LSC Fc 105 Hz Gain -0.5 dB Q 0.70\r\nFilter 2: ON PK Fc 2150 Hz Gain 3.4 dB Q 1.18\r\nFilter 3: OFF PK Fc 1 Hz Gain 0 dB Q 1\r\n\r\nFilter 4: ON HPQ Fc 20 Hz\r\n").unwrap();
        assert_eq!((p, b), (-6.2, vec![band(Kind::LowShelf, 105.0, -0.5, 0.7), band(Kind::Peak, 2150.0, 3.4, 1.18), band(Kind::HighPass, 20.0, 0.0, 0.71)]));
        for bad in ["", "Preamp: -6 dB", "GraphicEQ: 20 -7", "hello", "Filter 1: ON PK Fc x Hz Gain 1 dB Q 1", "Filter 1: ON PK Fc 100 Hz Q 1", "Filter 1: ON PK Fc 100 Hz Gain 1 dB", "Filter 1: ON PK Fc NaN Hz Gain 1 dB Q 1", "Filter 1: ON", "Preamp: inf dB", "Include: x.txt"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    /// A line said to be wrong, or numbers that are numbers.
    #[test]
    fn any_text() {
        const WORDS: [&str; 24] = ["Preamp:", "Filter 1:", "Filter:", "ON", "ON", "OFF", "PK", "LSC", "HP", "None", "Fc", "Fc", "Gain", "Gain", "Q", "Q", "Hz", "dB", "NaN", "inf", "1e999", "-3.5", "1000", "\n"];
        let (mut dice, mut fine) = (Dice(5), 0);
        for i in 0..20_000 {
            let mut words = vec!["Filter 1:", "ON", "PK", "Fc", "1000", "Hz", "Gain", "-3", "dB", "Q", "1", "\n"];
            for _ in 0..i % 4 {
                let (at, new) = (dice.next(words.len()), WORDS[dice.next(WORDS.len())]);
                words[at] = new;
            }
            words.truncate(1 + dice.next(24));
            if let Ok((preamp, bands)) = parse(&words.join(" ")) {
                fine += 1;
                assert!(preamp.is_finite() && !bands.is_empty() && bands.iter().all(|b| b.freq.is_finite() && b.gain.is_finite() && b.q.is_finite()), "{words:?}");
            }
        }
        assert!(fine > 1_000, "{fine}");
        assert!(parse(&"Filter 1: ON PK Fc 1000 Hz Gain 1 dB Q 1 ".repeat(50_000)).is_ok());
    }
}
