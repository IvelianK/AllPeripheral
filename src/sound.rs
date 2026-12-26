// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The sound of the computer: every output and microphone, and the optional equalizer.

#[cfg(any(windows, test))]
mod apo;

use crate::{audio, device::{Error, Result, invalid, number}, service::Service, store::Config};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

/// The points of the graphic equalizer, in Hz.
const OCTAVES: [u16; 10] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

const MAX_TUNES: usize = 200;

/// What is kept between sessions.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Saved {
    /// Whether Equalizer APO is used. Off until it is asked for.
    pub apo: bool,
    /// The equalizer of each device, by its identifier.
    pub tunes: BTreeMap<String, Tune>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Peak,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
    Notch,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Band {
    pub kind: Kind,
    pub freq: f64,
    pub gain: f64,
    pub q: f64,
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Voice {
    #[default]
    None,
    Radio,
    Phone,
    Deep,
    Bright,
    Echo,
    Room,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Tune {
    pub on: bool,
    pub input: bool,
    /// Of the device, to show it when it is not connected.
    pub name: String,
    pub preamp: f64,
    /// Empty, or one gain for each octave.
    pub graphic: Vec<f64>,
    pub bands: Vec<Band>,
    /// Of the device, for the repeats of the voice.
    pub channels: u16,
    /// Only for microphones, like the rest. In Hz; 0 is off.
    pub low_cut: u16,
    pub denoise: bool,
    pub voice: Voice,
}

impl Tune {
    fn check(&self) -> Result<()> {
        let ok = (-30.0..=30.0).contains(&self.preamp)
            && (self.graphic.is_empty() || self.graphic.len() == OCTAVES.len())
            && self.graphic.iter().all(|g| (-20.0..=20.0).contains(g))
            && self.bands.len() <= 32
            && self.bands.iter().all(|b| (10.0..=22000.0).contains(&b.freq) && (-30.0..=30.0).contains(&b.gain) && (0.1..=50.0).contains(&b.q))
            && self.low_cut <= 400;
        if ok { Ok(()) } else { invalid("an equalizer value is out of range") }
    }
}

/// Adds the equalizers of a file. It does not turn Equalizer APO on: that is asked for here.
pub fn merge(c: &mut Config, new: Saved) -> Result<()> {
    new.tunes.values().try_for_each(Tune::check)?;
    if new.tunes.is_empty() {
        return Ok(());
    }
    c.sound.tunes.extend(new.tunes);
    if c.sound.tunes.len() > MAX_TUNES { invalid("there are too many equalizers") } else { Ok(()) }
}

/// Leaves the files of Equalizer APO as the settings say. Without it installed there is nothing to do: the page says so.
pub fn sync(s: &Service) -> Result<()> {
    s.alter(|c| match c.sound.apo {
        false => Ok(()),
        true if !c.ui.has("sound") => clean(),
        true if !installed() => Ok(()),
        true => write(c),
    })
}

/// What only lives while the program runs.
#[derive(Default)]
pub struct State;

/// On startup and when the section is turned on. It must return at once.
pub fn begin(s: &Arc<Service>) {
    let s = s.clone();
    std::thread::spawn(move || sync(&s).map_err(|e| eprintln!("{e}")));
}

/// When the section is turned off and on the way out. It releases everything it holds.
/// The equalizer stays on when closing the program, and goes away with the section.
pub fn end(s: &Service) {
    if !s.ui().has("sound") {
        let _ = sync(s).map_err(|e| eprintln!("{e}"));
    }
}

/// What the page shows. Only asked for while the page is open.
pub fn view(s: &Arc<Service>) -> Result<Value> {
    let saved = s.look(|c| c.sound.clone());
    let now = audio::details()?;
    let mut v = json!({ "system": std::env::consts::OS, "devices": now, "equalizer": equalizer(&saved) });
    for (side, input) in [("outputs", false), ("inputs", true)] {
        for d in v["devices"][side].as_array_mut().into_iter().flatten() {
            let id = d["id"].as_str().unwrap_or_default().to_string();
            let t = saved.tunes.get(&id).cloned().unwrap_or(Tune { input, ..Default::default() });
            add(d, input, &id, &t);
        }
    }
    let here = |id: &str| now.outputs.iter().chain(&now.inputs).any(|d| d.at.id == id);
    v["away"] = saved.tunes.iter().filter(|(id, _)| !here(id)).map(|(id, t)| json!({ "id": id, "name": t.name, "input": t.input })).collect();
    Ok(v)
}

#[cfg(windows)]
fn add(d: &mut Value, input: bool, id: &str, t: &Tune) {
    d["apo"] = json!(audio::guid(id).is_some_and(|g| apo::on(input, g)));
    d["preamp"] = json!(apo::preamp(t));
    d["tune"] = json!(t);
}

#[cfg(not(windows))]
fn add(_: &mut Value, _: bool, _: &str, _: &Tune) {}

/// How Equalizer APO is. Nothing where it does not exist.
#[cfg(windows)]
fn equalizer(saved: &Saved) -> Value {
    let Some((folder, plugins)) = apo::find() else { return json!({ "found": false, "on": saved.apo }) };
    let denoiser = apo::denoiser(&plugins);
    json!({
        "found": true,
        "on": saved.apo,
        "folder": folder,
        "plugins": plugins,
        "writable": apo::writable(&folder),
        "applied": saved.apo && apo::applied(&folder, &text(saved, denoiser)),
        "denoiser": denoiser.is_some(),
    })
}

#[cfg(not(windows))]
fn equalizer(_: &Saved) -> Value {
    Value::Null
}

/// The whole file of ours: a block for each device that has its equalizer on.
#[cfg(any(windows, test))]
fn text(saved: &Saved, denoiser: Option<&str>) -> String {
    let mut out = String::from("# Written by AllPeripheral, which replaces it on every change.\r\n");
    for (id, t) in saved.tunes.iter().filter(|(_, t)| t.on) {
        let Some(guid) = audio::guid(id) else { continue };
        out += &apo::device(guid, t, denoiser);
    }
    out
}

#[cfg(windows)]
fn backup() -> Result<std::path::PathBuf> {
    Ok(crate::store::dir().map_err(|e| Error::Io(e.to_string()))?.join("equalizer-apo-config.txt"))
}

#[cfg(windows)]
fn write(c: &Config) -> Result<()> {
    let Some((folder, plugins)) = apo::find() else { return Err(Error::Busy("Equalizer APO is not installed".into())) };
    apo::apply(&folder, &backup()?, Some(&text(&c.sound, apo::denoiser(&plugins))))
}

#[cfg(windows)]
fn installed() -> bool {
    apo::find().is_some()
}

/// Takes everything of ours out of Equalizer APO.
#[cfg(windows)]
pub fn clean() -> Result<()> {
    match apo::find() {
        Some((folder, _)) => apo::apply(&folder, &backup()?, None),
        None => Ok(()),
    }
}

#[cfg(windows)]
use apo::parse;

#[cfg(not(windows))]
fn write(_: &Config) -> Result<()> {
    Err(Error::Busy("Equalizer APO only exists for Windows".into()))
}

#[cfg(not(windows))]
fn installed() -> bool {
    false
}

#[cfg(not(windows))]
pub fn clean() -> Result<()> {
    Ok(())
}

#[cfg(not(windows))]
fn parse(_: &str) -> Result<(f64, Vec<Band>)> {
    Err(Error::Busy("Equalizer APO only exists for Windows".into()))
}

/// An order of the page. `do` says which.
pub fn act(s: &Arc<Service>, v: &Value) -> Result<()> {
    let order = v["do"].as_str().unwrap_or_default();
    if order == "equalizer" {
        let Some(on) = v["on"].as_bool() else { return invalid("expected true or false") };
        let done = s.alter(|c| {
            c.sound.apo = on;
            if on { write(c) } else { clean() }
        });
        // If it could not be saved, the files go back to what the settings still say.
        if done.is_err() {
            let _ = if s.look(|c| c.sound.apo) { sync(s) } else { clean() };
        }
        return done;
    }
    let (Some(id), Some(input)) = (v["id"].as_str(), v["input"].as_bool()) else { return invalid("unknown audio device") };
    // Changes the equalizer of the device, and the file if it is in use.
    let change = |f: &dyn Fn(&mut BTreeMap<String, Tune>)| {
        s.alter(|c| {
            f(&mut c.sound.tunes);
            Ok(())
        })?;
        sync(s)
    };
    if order == "forget" {
        return change(&|all| drop(all.remove(id)));
    }
    let now = audio::details()?;
    let Some(d) = (if input { &now.inputs } else { &now.outputs }).iter().find(|d| d.at.id == id) else { return Err(Error::Busy("that audio device is not connected".into())) };
    let on = || v["on"].as_bool().ok_or_else(|| Error::Invalid("expected true or false".into()));
    let channels = d.format.and_then(|f| f.channels).unwrap_or(1);
    match order {
        "volume" => audio::set_level(input, id, number(&v["value"], 0.0, 100.0)?.round() as u8),
        "balance" => audio::set_balance(input, id, number(&v["value"], -100.0, 100.0)?.round() as i8),
        "mute" => audio::turn_off(input, id, on()?),
        "choose" => audio::choose(input, id, serde_json::from_value(v["role"].clone()).or_else(|_| invalid("unknown audio device"))?),
        "tune" => {
            let mut t: Tune = serde_json::from_value(v["tune"].clone()).or_else(|_| invalid("an equalizer value is out of range"))?;
            (t.input, t.name, t.channels) = (input, d.at.name.clone(), channels);
            t.check()?;
            change(&|all| drop(all.insert(id.into(), t.clone())))
        }
        "import" => {
            let (preamp, bands) = parse(v["text"].as_str().unwrap_or_default())?;
            let was = Tune { input, name: d.at.name.clone(), channels, ..s.look(|c| c.sound.tunes.get(id).cloned()).unwrap_or_default() };
            let t = Tune { on: true, preamp, bands, graphic: vec![], ..was };
            t.check()?;
            change(&|all| drop(all.insert(id.into(), t.clone())))
        }
        _ => invalid("unknown order"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "{0.0.0.00000000}.{15da89ff-beec-429d-bdd1-5480b0a2c70e}";

    #[test]
    fn only_checked_values_reach_the_file() {
        let good = json!({ "on": true, "preamp": -3, "graphic": [0, 0, 0, 0, 0, 0, 0, 0, 0, 1.5], "bands": [{ "kind": "peak", "freq": 1000, "gain": 3, "q": 1 }] });
        let read = |v: Value| serde_json::from_value::<Tune>(v).map_err(|e| Error::Invalid(e.to_string())).and_then(|t| t.check().map(|_| t));
        let t = read(good.clone()).unwrap();
        for (k, bad) in [("preamp", json!("0\nInclude: x")), ("preamp", json!(31)), ("graphic", json!([1])), ("graphic", json!([99, 0, 0, 0, 0, 0, 0, 0, 0, 0])), ("voice", json!("x")), ("low_cut", json!(401)), ("bands", json!([{ "kind": "peak", "freq": 1000, "gain": 3, "q": 0 }])), ("bands", json!([{ "kind": "all\r\nCopy:", "freq": 1000, "gain": 3, "q": 1 }])), ("bands", json!(vec![json!({ "kind": "peak", "freq": 1000, "gain": 3, "q": 1 }); 33]))] {
            let mut v = good.clone();
            v[k] = bad;
            assert!(read(v).is_err(), "{k}");
        }
        // Neither the name nor an identifier that is not one gets there.
        let evil = "x\r\nInclude: C:\\evil.txt";
        let saved = Saved { apo: true, tunes: [(ID.to_string(), Tune { name: evil.into(), ..t.clone() }), (evil.into(), t.clone()), (format!("{ID}\r\nPreamp: 20 dB"), t.clone()), ("off".into(), Tune::default())].into() };
        let out = text(&saved, None);
        assert_eq!((out.matches("Device: ").count(), out.contains("evil"), out.contains("20 dB")), (1, false, false));
        assert!(out.contains("Device: {15da89ff-beec-429d-bdd1-5480b0a2c70e}\r\n"));
    }

    #[test]
    fn from_a_file() {
        let tune = Tune { on: true, preamp: -3.0, ..Default::default() };
        let mut c = Config::default();
        merge(&mut c, Saved { apo: true, tunes: [(ID.into(), tune.clone())].into() }).unwrap();
        assert_eq!(c.sound, Saved { apo: false, tunes: [(ID.into(), tune.clone())].into() });
        let was = c.sound.clone();
        assert!(merge(&mut c, Saved { apo: false, tunes: [("x".into(), Tune { preamp: 99.0, ..tune.clone() })].into() }).is_err());
        assert_eq!(c.sound, was);
        assert!(merge(&mut c, Saved { apo: false, tunes: (0..=MAX_TUNES).map(|i| (i.to_string(), tune.clone())).collect() }).is_err());
    }

    #[test]
    fn saved_from_an_older_file() {
        assert_eq!(serde_json::from_value::<Saved>(json!({})).unwrap(), Saved::default());
        let s = Saved { apo: true, tunes: [(ID.into(), Tune { voice: Voice::Room, bands: vec![Band { kind: Kind::HighShelf, freq: 1.0, gain: 2.0, q: 3.0 }], ..Default::default() })].into() };
        assert_eq!(serde_json::from_value::<Saved>(json!(s)).unwrap(), s);
    }
}
