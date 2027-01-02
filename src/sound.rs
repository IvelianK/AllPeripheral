// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The sound of the computer: every output and microphone, and the optional equalizer.

#[cfg(any(windows, test))]
mod apo;

use crate::{actions::check_name, audio, device::{self, Error, Result, invalid, number}, service::Service, store::Config};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

/// The points of the graphic equalizer, in Hz.
const OCTAVES: [u16; 10] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

const MAX_TUNES: usize = 200;
const MAX_PROFILES: usize = 50;

/// What is kept between sessions.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Saved {
    /// Whether Equalizer APO is used. Off until it is asked for.
    pub apo: bool,
    /// The equalizer of each device, by its identifier.
    pub tunes: BTreeMap<String, Tune>,
    /// How everything was when it was saved with a name.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub profiles: BTreeMap<String, BTreeMap<String, Kept>>,
}

/// A device in a sound profile. Whether it is muted is not kept: a scene must not open a microphone.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Kept {
    pub input: bool,
    pub name: String,
    pub volume: Option<u8>,
    pub balance: Option<i8>,
    /// Without it, the device had no equalizer.
    pub tune: Option<Tune>,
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
    for (name, p) in new.profiles {
        check_name(&name)?;
        if p.len() > MAX_TUNES || p.values().any(|k| k.volume.is_some_and(|n| n > 100) || k.balance.is_some_and(|n| !(-100..=100).contains(&n))) {
            return invalid("an equalizer value is out of range");
        }
        p.values().filter_map(|k| k.tune.as_ref()).try_for_each(Tune::check)?;
        c.sound.profiles.entry(name).or_insert(p);
    }
    if c.sound.profiles.len() > MAX_PROFILES {
        return invalid("there are already 50 saved profiles");
    }
    if new.tunes.is_empty() {
        return Ok(());
    }
    c.sound.tunes.extend(new.tunes);
    if c.sound.tunes.len() > MAX_TUNES { invalid("there are too many equalizers") } else { Ok(()) }
}

fn keep(s: &Service, name: &str) -> Result<()> {
    check_name(name)?;
    let now = audio::details()?;
    s.alter(|c| {
        let all = [(false, &now.outputs), (true, &now.inputs)].into_iter().flat_map(|(input, side)| side.iter().map(move |d| (input, d)));
        let kept = all.map(|(input, d)| (d.at.id.clone(), Kept { input, name: d.at.name.clone(), volume: d.volume, balance: d.balance, tune: c.sound.tunes.get(&d.at.id).cloned() })).collect();
        c.sound.profiles.insert(name.into(), kept);
        if c.sound.profiles.len() > MAX_PROFILES { invalid("there are already 50 saved profiles") } else { Ok(()) }
    })
}

/// The equalizers as a sound profile wants them. Those of other devices stay as they are.
fn tuned(tunes: &BTreeMap<String, Tune>, p: &BTreeMap<String, Kept>) -> BTreeMap<String, Tune> {
    let mut all = tunes.clone();
    for (id, k) in p {
        match &k.tune {
            Some(t) => drop(all.insert(id.clone(), t.clone())),
            None => drop(all.remove(id)),
        }
    }
    all
}

/// Whether the equalizers are those of the profile. The volume moves all day long and does not count.
pub fn worn(c: &Config, name: &str) -> bool {
    c.sound.profiles.get(name).is_some_and(|p| tuned(&c.sound.tunes, p) == c.sound.tunes)
}

/// The devices of a profile by the identifier they have now. Windows gives them another one when the driver is installed again.
fn found(p: &BTreeMap<String, Kept>, now: &audio::Details) -> BTreeMap<String, Kept> {
    let mut out = p.clone();
    for (id, k) in p {
        let all = if k.input { &now.inputs } else { &now.outputs };
        // Another one with the same name may be here with what is its own.
        if all.iter().all(|d| d.at.id != *id)
            && let Some(d) = all.iter().find(|d| d.at.name == k.name && !out.contains_key(&d.at.id))
            && let Some(k) = out.remove(id)
        {
            out.insert(d.at.id.clone(), k);
        }
    }
    out
}

/// Puts a sound profile in place, on the devices that are connected. Equalizer APO stays on or off, as it was.
pub fn wear(s: &Service, name: &str) -> Result<()> {
    let Some(p) = s.look(|c| c.sound.profiles.get(name).cloned()) else { return invalid("that profile does not exist") };
    let now = audio::details()?;
    let p = found(&p, &now);
    let mut failed = None;
    for (id, k) in &p {
        let Some(d) = if k.input { &now.inputs } else { &now.outputs }.iter().find(|d| d.at.id == *id) else { continue };
        if let Some(n) = k.volume.filter(|n| d.volume.is_some_and(|v| v != *n)) {
            failed = failed.or(audio::set_level(k.input, &d.at.id, n).err());
        }
        if let Some(n) = k.balance.filter(|n| d.balance.is_some_and(|v| v != *n)) {
            failed = failed.or(audio::set_balance(k.input, &d.at.id, n).err());
        }
    }
    s.alter(|c| {
        c.sound.tunes = tuned(&c.sound.tunes, &p);
        if let Some(kept) = c.sound.profiles.get_mut(name) {
            *kept = found(kept, &now);
        }
        if c.sound.tunes.len() > MAX_TUNES { invalid("there are too many equalizers") } else { Ok(()) }
    })?;
    sync(s)?;
    failed.map_or(Ok(()), Err)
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
    let mut v = json!({ "system": std::env::consts::OS, "devices": now, "equalizer": equalizer(&saved), "profiles": s.look(|c| c.sound.profiles.keys().map(|n| json!({ "name": n, "on": worn(c, n) })).collect::<Vec<_>>()) });
    for (side, input) in [("outputs", false), ("inputs", true)] {
        for d in v["devices"][side].as_array_mut().into_iter().flatten() {
            let id = d["id"].as_str().unwrap_or_default().to_string();
            let t = saved.tunes.get(&id).cloned().unwrap_or(Tune { input, ..Default::default() });
            add(d, input, &id, &t);
        }
    }
    // The headsets and microphones with settings of their own, and which microphone of the system is each one.
    let memory: BTreeMap<String, Vec<&str>> = s.views().into_iter().filter_map(|(id, d)| Some((id, own(&d.settings)?))).collect();
    for (d, at) in v["devices"]["inputs"].as_array_mut().into_iter().flatten().zip(&now.inputs) {
        d["device"] = json!(part_of(at, &now.inputs, memory.keys()));
    }
    v["memory"] = json!(memory);
    let here = |id: &str| now.outputs.iter().chain(&now.inputs).any(|d| d.at.id == id);
    v["away"] = saved.tunes.iter().filter(|(id, _)| !here(id)).map(|(id, t)| json!({ "id": id, "name": t.name, "input": t.input })).collect();
    Ok(v)
}

/// The settings of a device that are about its microphone, if any can be changed.
fn own(settings: &[device::Setting]) -> Option<Vec<&'static str>> {
    let mic = |s: &&device::Setting| s.group == "Microphone" || ["mic_", "sidetone", "mute_light"].iter().any(|p| s.id.starts_with(p));
    settings.iter().filter(mic).any(|s| !matches!(s.kind, device::Kind::Info)).then(|| settings.iter().filter(mic).map(|s| s.id).collect())
}

/// The device a microphone of the system belongs to, by its USB numbers. With two alike there is no way to tell which is which.
fn part_of<'a>(mic: &audio::Detail, all: &[audio::Detail], devices: impl Iterator<Item = &'a String>) -> Option<&'a str> {
    let usb = mic.more.usb.as_deref()?;
    if all.iter().any(|o| o.at.id != mic.at.id && o.more.usb.as_deref() == Some(usb) && (o.more.body.is_none() || o.more.body != mic.more.body)) {
        return None;
    }
    let mut same = devices.filter(|d| d.strip_prefix(usb).is_some_and(|rest| rest.is_empty() || rest.starts_with('-')));
    same.next().filter(|_| same.next().is_none()).map(String::as_str)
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
        // The page of the microphones also gets here.
        if on && !s.ui().has("sound") {
            return invalid("that section is turned off");
        }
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
    let name = v["name"].as_str().unwrap_or_default().trim();
    match order {
        "keep" => return keep(s, name),
        "use" => return wear(s, name),
        "drop" => return s.alter(|c| {
            c.sound.profiles.remove(name);
            Ok(())
        }),
        _ => {}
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
        "gain" | "boost" | "agc" if !input => invalid("unknown order"),
        "gain" => audio::set_gain(id, number(&v["value"], -200.0, 200.0)? as f32),
        "boost" => audio::set_boost(id, number(&v["value"], -200.0, 200.0)? as f32),
        "agc" => audio::set_agc(id, on()?),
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
        let saved = Saved { apo: true, tunes: [(ID.to_string(), Tune { name: evil.into(), ..t.clone() }), (evil.into(), t.clone()), (format!("{ID}\r\nPreamp: 20 dB"), t.clone()), ("off".into(), Tune::default())].into(), ..Default::default() };
        let out = text(&saved, None);
        assert_eq!((out.matches("Device: ").count(), out.contains("evil"), out.contains("20 dB")), (1, false, false));
        assert!(out.contains("Device: {15da89ff-beec-429d-bdd1-5480b0a2c70e}\r\n"));
    }

    #[test]
    fn from_a_file() {
        let tune = Tune { on: true, preamp: -3.0, ..Default::default() };
        let mut c = Config::default();
        merge(&mut c, Saved { apo: true, tunes: [(ID.into(), tune.clone())].into(), ..Default::default() }).unwrap();
        assert_eq!(c.sound, Saved { apo: false, tunes: [(ID.into(), tune.clone())].into(), ..Default::default() });
        let was = c.sound.clone();
        assert!(merge(&mut c, Saved { apo: false, tunes: [("x".into(), Tune { preamp: 99.0, ..tune.clone() })].into(), ..Default::default() }).is_err());
        assert_eq!(c.sound, was);
        assert!(merge(&mut c, Saved { apo: false, tunes: (0..=MAX_TUNES).map(|i| (i.to_string(), tune.clone())).collect(), ..Default::default() }).is_err());
    }

    #[test]
    fn a_profile_only_touches_its_devices() {
        let t = |preamp| Tune { preamp, ..Default::default() };
        let kept = |tune| Kept { tune, volume: Some(40), ..Default::default() };
        let tunes: BTreeMap<_, _> = [("a".to_string(), t(-1.0)), ("b".into(), t(-2.0)), ("c".into(), t(-3.0))].into();
        let p: BTreeMap<_, _> = [("a".to_string(), kept(Some(t(-9.0)))), ("b".into(), kept(None)), ("d".into(), kept(None))].into();
        let want: BTreeMap<_, _> = [("a".to_string(), t(-9.0)), ("c".into(), t(-3.0))].into();
        assert_eq!(tuned(&tunes, &p), want);
        let mut c = Config::default();
        merge(&mut c, Saved { profiles: [("Films".into(), p.clone())].into(), ..Default::default() }).unwrap();
        assert!(worn(&c, "None") as u8 + worn(&c, "Films") as u8 == 0);
        c.sound.tunes = want;
        assert!(worn(&c, "Films"));
        assert!(merge(&mut c, Saved { profiles: [("x".into(), [("a".into(), kept(Some(t(99.0))))].into())].into(), ..Default::default() }).is_err());
    }

    #[test]
    fn a_device_with_a_new_identifier() {
        let kept = |name: &str, volume| Kept { name: name.into(), volume: Some(volume), tune: Some(Tune::default()), ..Default::default() };
        let at = |id: &str, name: &str| audio::Detail { at: audio::Endpoint { id: id.into(), name: name.into(), sound: false, calls: false }, volume: None, muted: None, balance: None, format: None, enhanced: None, more: Default::default() };
        let p: BTreeMap<_, _> = [("old".to_string(), kept("Headset", 1)), ("a".into(), kept("Twin", 2)), ("b".into(), kept("Twin", 3)), ("tv".into(), kept("TV", 4))].into();
        let now = audio::Details { outputs: vec![at("new", "Headset"), at("a", "Twin")], inputs: vec![at("mic", "TV")], calls: true };
        // The equalizer goes with it. The twin that is away does not give its own to the other.
        let want: BTreeMap<_, _> = [("new".to_string(), kept("Headset", 1)), ("a".into(), kept("Twin", 2)), ("b".into(), kept("Twin", 3)), ("tv".into(), kept("TV", 4))].into();
        assert_eq!(found(&p, &now), want);
    }

    #[test]
    fn the_device_of_a_microphone() {
        let mic = |id: &str, usb: Option<&str>, body: Option<&str>| audio::Detail { at: audio::Endpoint { id: id.into(), name: "Microphone".into(), sound: false, calls: false }, volume: None, muted: None, balance: None, format: None, enhanced: None, more: audio::More { usb: usb.map(Into::into), body: body.map(Into::into), ..Default::default() } };
        let devices = ["046d-0aba", "1038-2202-x", "1038-2202-y", "14ed-1019-a"].map(String::from);
        let of = |all: &[audio::Detail]| all.iter().map(|m| part_of(m, all, devices.iter()).unwrap_or("-")).collect::<Vec<_>>();
        assert_eq!(of(&[mic("1", Some("046d-0aba"), Some("a")), mic("2", Some("14ed-1019"), None), mic("3", None, None), mic("4", Some("046d-0ab"), None)]), ["046d-0aba", "14ed-1019-a", "-", "-"]);
        // Two inputs of one headset; two headsets alike; two that may be; and two devices for one microphone.
        assert_eq!(of(&[mic("1", Some("046d-0aba"), Some("a")), mic("2", Some("046d-0aba"), Some("a"))]), ["046d-0aba"; 2]);
        assert_eq!(of(&[mic("1", Some("046d-0aba"), Some("a")), mic("2", Some("046d-0aba"), Some("b"))]), ["-"; 2]);
        assert_eq!(of(&[mic("1", Some("046d-0aba"), None), mic("2", Some("046d-0aba"), None)]), ["-"; 2]);
        assert_eq!(of(&[mic("1", Some("1038-2202"), Some("a"))]), ["-"]);
    }

    #[test]
    fn settings_about_the_microphone() {
        let s = |id, group, kind| device::Setting { id, group, label: String::new(), kind, value: Value::Null, help: "" };
        use device::Kind::{Info, Toggle};
        assert_eq!(own(&[s("eq", "Sound", Toggle), s("sidetone", "Sound", Toggle), s("mic_state", "Information", Info), s("noise", "Microphone", Toggle)]), Some(vec!["sidetone", "mic_state", "noise"]));
        assert_eq!(own(&[s("mic_state", "Information", Info), s("eq", "Sound", Toggle)]), None);
    }

    /// What the page writes with one click is what Equalizer APO gets.
    #[test]
    fn voices_of_the_page() {
        let js = include_str!("../ui/mics.js");
        let tones = js.split_once("const TONES = ").unwrap().1.split_once(";").unwrap().0;
        let tones: BTreeMap<String, Value> = serde_json::from_str(tones).unwrap();
        assert_eq!(tones.len(), 5);
        for (name, mut t) in tones {
            (t["on"], t["input"]) = (json!(true), json!(true));
            let bands = t["bands"].as_array_mut().unwrap();
            bands.extend([50, 100, 150, 200, 250].map(|f| json!({ "kind": "notch", "freq": f, "gain": 0, "q": 30 })));
            let t: Tune = serde_json::from_value(t).unwrap();
            t.check().unwrap();
            let out = text(&Saved { apo: true, tunes: [(ID.into(), t.clone())].into(), ..Default::default() }, None);
            assert!(out.contains("Filter: ON NO Fc 50.0 Hz Q 30.00\r\n"), "{out}");
            assert_eq!(out.contains("Filter: ON HPQ"), t.low_cut > 0 || t.voice == Voice::Radio, "{name}: {out}");
            // None may raise the voice so much that it clips.
            assert!(apo::peak(&Tune { bands: t.bands.iter().filter(|b| b.kind != Kind::Notch).cloned().collect(), ..t }) <= 3.5, "{name}");
        }
    }

    #[test]
    fn saved_from_an_older_file() {
        assert_eq!(serde_json::from_value::<Saved>(json!({})).unwrap(), Saved::default());
        let s = Saved { apo: true, tunes: [(ID.into(), Tune { voice: Voice::Room, bands: vec![Band { kind: Kind::HighShelf, freq: 1.0, gain: 2.0, q: 3.0 }], ..Default::default() })].into(), ..Default::default() };
        assert_eq!(serde_json::from_value::<Saved>(json!(s)).unwrap(), s);
    }
}
