// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Saved settings, in a JSON file in the user's configuration folder.

mod rescue;

use crate::{actions::{Scene, Shortcut}, cameras, controllers, parts, soft::Soft, sound};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use rescue::Rest;
use std::{collections::{BTreeMap, BTreeSet}, env, fs, hash::{DefaultHasher, Hash, Hasher}, io, io::Write, path::{Path, PathBuf}};

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Config {
    pub version: u32,
    /// The version of the program that wrote it. The first ones did not say.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub app: String,
    #[serde(default)]
    pub devices: BTreeMap<String, Saved>,
    #[serde(default)]
    pub soft: Soft,
    #[serde(default)]
    pub ui: Ui,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shortcuts: Vec<Shortcut>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<Scene>,
    /// Order and size of the cards of each page that was rearranged.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub layout: BTreeMap<String, Vec<Card>>,
    #[serde(default)]
    pub controllers: controllers::Saved,
    #[serde(default)]
    pub sound: sound::Saved,
    #[serde(default)]
    pub cameras: cameras::Saved,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Card {
    pub id: String,
    /// In columns, from 1 to 4.
    pub width: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Where it was left on a page of that many columns: its first column, and the space above in steps.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub at: BTreeMap<u8, (u8, u8)>,
}

/// Interface preferences. They live here because the port, and with it the browser storage, changes on every start.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Ui {
    /// Two letters. Without it, the browser decides.
    pub lang: Option<String>,
    /// `light` or `dark`. Without it, the system decides.
    pub theme: Option<String>,
    /// Whether to ask GitHub for new versions on startup.
    pub updates: bool,
    /// Percentage of battery to warn at. Zero, never.
    pub battery: u8,
    /// Whether to say when one that was charging is full.
    pub charged: bool,
    /// Whose battery the icon shows: the identifier of a device, or `lowest`. Empty, the logo.
    pub icon: String,
    /// Whether to show a sign on the screen after a shortcut.
    pub sign: bool,
    /// Whether to turn the lights off while the screen is locked.
    pub dark: bool,
    /// Minutes without using the computer after which the lights go off. Zero, never.
    pub idle: u8,
    /// When the lights go off and when they come back, in minutes since midnight. Without it, never.
    pub night: Option<(u16, u16)>,
    pub look: Look,
    /// Looks saved with a name.
    pub looks: BTreeMap<String, Look>,
    /// Sections that are turned off.
    pub off: BTreeSet<String>,
    /// What its owner has already been told: the untested models accepted, for example.
    pub seen: BTreeSet<String>,
}

/// How the page and the panel of the icon look.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Look {
    /// `glass`, `relief` or `plain`.
    pub style: String,
    /// Whether it is always dark or always light. Without it, `Ui::theme` decides.
    pub dark: Option<bool>,
    /// Colors as `#rrggbb`. Without them, those of the program.
    pub accent: Option<String>,
    pub back: Option<String>,
    /// How much shows through the panels, in percent.
    pub clear: u8,
    /// Size of everything, in percent.
    pub size: u8,
    /// Radius of the corners, in pixels.
    pub round: u8,
    pub motion: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look { style: "glass".into(), dark: None, accent: None, back: None, clear: 35, size: 100, round: 14, motion: true }
    }
}

impl Look {
    fn valid(&self) -> bool {
        let color = |c: &Option<String>| c.as_ref().is_none_or(|c| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()));
        matches!(self.style.as_str(), "glass" | "relief" | "plain") && color(&self.accent) && color(&self.back) && self.clear <= 80 && (80..=140).contains(&self.size) && self.round <= 28
    }
}

impl Default for Ui {
    fn default() -> Self {
        Ui { lang: None, theme: None, updates: false, battery: 15, charged: false, icon: String::new(), sign: true, dark: false, idle: 0, night: None, look: Look::default(), looks: BTreeMap::new(), off: BTreeSet::new(), seen: BTreeSet::new() }
    }
}

/// Relative luminance of a `#rrggbb`.
pub fn brightness(color: &str) -> Option<f32> {
    let n = u32::from_str_radix(color.strip_prefix('#')?, 16).ok()?;
    let part = |s: u32| {
        let v = (n >> s & 0xff) as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    Some(0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0))
}

impl Ui {
    /// `light`, `dark` or whatever the system has. A chosen background decides.
    pub fn scheme(&self) -> Option<&str> {
        self.look.back.as_deref().and_then(brightness).map(|l| l < 0.18).or(self.look.dark).map(|d| if d { "dark" } else { "light" }).or(self.theme.as_deref())
    }

    pub fn has(&self, section: &str) -> bool {
        !self.off.contains(section)
    }

    pub fn valid(&self) -> bool {
        let name = |n: &String| !n.trim().is_empty() && n.chars().count() <= 60 && !n.chars().any(char::is_control);
        self.look.valid() && self.looks.len() <= 50 && self.looks.iter().all(|(n, l)| name(n) && l.valid()) && self.off.iter().all(|o| parts::ALL.contains(&o.as_str()))
            && self.seen.len() <= 1000 && self.seen.iter().all(|s| !s.is_empty() && s.chars().count() <= 200 && !s.chars().any(char::is_control))
            && self.icon.chars().count() <= 200 && !self.icon.chars().any(char::is_control)
            && self.lang.as_ref().is_none_or(|l| l.len() == 2 && l.bytes().all(|b| b.is_ascii_lowercase())) && self.theme.as_ref().is_none_or(|t| matches!(t.as_str(), "light" | "dark")) && self.battery <= 50
            && self.night.is_none_or(|(from, to)| from != to && from.max(to) < 24 * 60)
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Saved {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub settings: Map<String, Value>,
    /// What the device had before it was first touched.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub original: Map<String, Value>,
    /// The same for each onboard profile, by its value in JSON, on devices that keep several.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub onboard: BTreeMap<String, Map<String, Value>>,
    /// What each onboard profile had before the application saved to it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub memory: BTreeMap<u8, Map<String, Value>>,
    /// `settings` come from a file and have not reached the device yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub imported: bool,
    /// What the user chose in the onboard profiles that are not in use.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub others: BTreeMap<String, Map<String, Value>>,
    /// The onboard profile `settings` belong to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// Named sets of settings.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub profiles: BTreeMap<String, Map<String, Value>>,
    /// Named equalizer curves.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub curves: BTreeMap<String, Vec<f64>>,
}

pub struct Store {
    path: PathBuf,
    pub config: Config,
    rest: Rest,
    /// The file that could not be read whole, if there was one.
    pub aside: Option<Aside>,
}

/// A copy of a file that could not be read whole.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Aside {
    pub file: String,
    /// What is in use: the `rest` of it, the last `copy`, or `none`.
    pub now: &'static str,
}

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How many copies from before an update are kept.
const COPIES: usize = 5;

/// Where the programs of this user keep their settings.
pub fn base() -> io::Result<PathBuf> {
    let var = |k| env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    base.ok_or_else(|| io::Error::other("the configuration folder was not found"))
}

pub fn dir() -> io::Result<PathBuf> {
    let d = base()?.join("AllPeripheral");
    fs::create_dir_all(&d)?;
    // Otherwise another user can hold the lock file and keep the program from starting.
    #[cfg(unix)]
    fs::set_permissions(&d, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(d)
}

/// Writes to a separate file and swaps it in atomically: an interruption leaves the old one intact.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut o = fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let done = (|| {
        let mut f = o.open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if done.is_err() {
        // Half of it would take up the space that is missing.
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// A file to import: whoever chose it has to know if something in it is wrong. The preferences do not come in.
pub fn parse(data: &[u8]) -> Result<Config, String> {
    look(data).map(|r| r.0)
}

/// The same, and whether keys of a deck are left out.
pub fn look(data: &[u8]) -> Result<(Config, bool), String> {
    let r = rescue::read(data)?;
    match r.bad[..r.bad.len() - r.keys].iter().find(|(at, _)| !["shortcuts", "scenes", "ui"].contains(&at.split('/').next().unwrap_or_default())) {
        Some((at, _)) => Err(format!("{at} is not valid")),
        None => Ok((r.config, r.keys > 0)),
    }
}

/// The copies next to the settings, by the moment they were made.
fn copies(path: &Path) -> Vec<(u64, PathBuf)> {
    let all = path.parent().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten();
    let mut all: Vec<_> = all.filter_map(|f| Some((f.file_name().to_str()?.strip_prefix("config.backup-")?.strip_suffix(".json")?.parse().ok()?, f.path()))).collect();
    all.sort();
    all
}

/// Keeps a copy of the settings, unless there is one already.
fn back_up(path: &Path, data: &[u8]) -> io::Result<()> {
    let all = copies(path);
    if all.iter().any(|(_, p)| fs::read(p).is_ok_and(|d| d == data)) {
        return Ok(());
    }
    let now = all.last().map_or(0, |l| l.0.saturating_add(1)).max(seconds());
    write_atomic(&path.with_extension(format!("backup-{now}.json")), data)?;
    for (_, old) in all.iter().rev().skip(COPIES - 1) {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

fn seconds() -> u64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs())
}

/// Puts back a copy, or the last one that is not what there is now, which is kept as another copy. The program has to be closed.
pub fn restore(path: &Path, from: Option<&Path>) -> io::Result<()> {
    let now = match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        r => Some(r?),
    };
    let data = match from {
        Some(p) => fs::read(p)?,
        None => copies(path).iter().rev().filter_map(|(_, p)| fs::read(p).ok()).find(|d| Some(d) != now.as_ref() && rescue::read(d).is_ok()).ok_or_else(|| io::Error::other("there is no other copy of the settings"))?,
    };
    rescue::read(&data).map_err(io::Error::other)?;
    if let Some(now) = now {
        back_up(path, &now)?;
    }
    write_atomic(path, &data)
}

impl Store {
    /// What cannot be read is set aside, not overwritten.
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let data = match fs::read(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Store { path, config: Config { version: 1, app: VERSION.into(), ..Default::default() }, rest: Rest::default(), aside: None }),
            r => r?,
        };
        let read = match rescue::read(&data) {
            Ok(r) => r,
            // Starting without it would lose the original values.
            Err(_) if rescue::value(&data).is_ok_and(|v| v["version"].as_u64() > Some(1)) => {
                return Err(io::Error::other("the settings were saved by a newer version of AllPeripheral: install it again, or move config.json somewhere else"));
            }
            Err(_) => return Self::start_over(path),
        };
        let mut aside = None;
        if !read.bad.is_empty() {
            // What is not understood stays in the file while nothing takes its place: once is enough to tell.
            let mut h = DefaultHasher::new();
            serde_json::to_string(&read.bad)?.hash(&mut h);
            let to = path.with_extension(format!("unreadable-{:016x}.json", h.finish()));
            if !to.exists() {
                match write_atomic(&to, &data) {
                    Ok(()) => aside = Some(Aside { file: to.display().to_string(), now: "rest" }),
                    // Without room for it the program still works.
                    Err(e) => eprintln!("could not keep a copy of the settings: {e}"),
                }
            }
        }
        let mut s = Store { path, config: read.config, rest: read.rest, aside };
        if s.config.app != VERSION {
            let from = std::mem::replace(&mut s.config.app, VERSION.into());
            // Without room for the copy the program still works, and it is tried again next time.
            if let Err(e) = back_up(&s.path, &data).and_then(|()| s.save()) {
                eprintln!("could not keep a copy of the settings: {e}");
                s.config.app = from;
            }
        }
        Ok(s)
    }

    /// Nothing can be read: the last copy, or else empty settings.
    fn start_over(path: PathBuf) -> io::Result<Self> {
        let to = path.with_extension(format!("unreadable-{}.json", seconds()));
        let copy = copies(&path).iter().rev().find_map(|(_, p)| rescue::read(&fs::read(p).ok()?).ok());
        fs::rename(&path, &to)?;
        let aside = Some(Aside { file: to.display().to_string(), now: if copy.is_some() { "copy" } else { "none" } });
        let Some(r) = copy else { return Ok(Store { path, config: Config { version: 1, app: VERSION.into(), ..Default::default() }, rest: Rest::default(), aside }) };
        let s = Store { path, config: Config { app: VERSION.into(), ..r.config }, rest: r.rest, aside };
        // Otherwise the next start would find nothing.
        s.save().inspect_err(|_| drop(fs::rename(&to, &s.path)))?;
        Ok(s)
    }

    pub fn save(&self) -> io::Result<()> {
        let mut data = serde_json::to_vec_pretty(&self.config)?;
        // What could not be read back, such as values nested too deep, never replaces a good file.
        serde_json::from_slice::<Config>(&data)?;
        if !self.rest.is_empty() {
            let mut all = serde_json::to_value(&self.config)?;
            self.rest.put_back(&mut all);
            data = serde_json::to_vec_pretty(&all)?;
        }
        write_atomic(&self.path, &data)
    }
}

#[cfg(test)]
mod tests;
