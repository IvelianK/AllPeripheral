// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Saved settings, in a JSON file in the user's configuration folder.

use crate::{actions::{Scene, Shortcut}, cameras, controllers, parts, soft::Soft, sound};
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use std::{collections::{BTreeMap, BTreeSet}, env, fs, io, io::Write, path::{Path, PathBuf}};

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Config {
    pub version: u32,
    #[serde(default)]
    pub devices: BTreeMap<String, Saved>,
    #[serde(default)]
    pub soft: Soft,
    #[serde(default)]
    pub ui: Ui,
    #[serde(default, deserialize_with = "known", skip_serializing_if = "Vec::is_empty")]
    pub shortcuts: Vec<Shortcut>,
    #[serde(default, deserialize_with = "known", skip_serializing_if = "Vec::is_empty")]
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

/// Leaves out what this version does not understand: one from a newer version must not make the whole file unreadable.
fn known<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Vec::<Value>::deserialize(d)?.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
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
    /// Whether to show a sign on the screen after a shortcut.
    pub sign: bool,
    /// Whether to turn the lights off while the screen is locked.
    pub dark: bool,
    /// Minutes without using the computer after which the lights go off. Zero, never.
    pub idle: u8,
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
        Ui { lang: None, theme: None, updates: false, battery: 15, sign: true, dark: false, idle: 0, look: Look::default(), looks: BTreeMap::new(), off: BTreeSet::new(), seen: BTreeSet::new() }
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
            && self.lang.as_ref().is_none_or(|l| l.len() == 2 && l.bytes().all(|b| b.is_ascii_lowercase())) && self.theme.as_ref().is_none_or(|t| matches!(t.as_str(), "light" | "dark")) && self.battery <= 50
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Saved {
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
    /// Name given to a file that could not be read, if there was one.
    pub aside: Option<String>,
}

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
    let mut f = o.open(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, path)
}

pub fn parse(data: &[u8]) -> Result<Config, String> {
    let c: Config = serde_json::from_slice(data).map_err(|e| e.to_string())?;
    if c.version == 1 { Ok(c) } else { Err(format!("unsupported version {}", c.version)) }
}

impl Store {
    /// An unreadable file is set aside, not overwritten.
    pub fn open(path: PathBuf) -> io::Result<Self> {
        let mut aside = None;
        let config = match fs::read(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Config { version: 1, ..Default::default() },
            Err(e) => return Err(e),
            Ok(data) => match parse(&data) {
                Ok(c) => c,
                // Starting without it would lose the original values.
                Err(_) if serde_json::from_slice::<Value>(&data).is_ok_and(|v| v["version"].as_u64() > Some(1)) => {
                    return Err(io::Error::other("the settings were saved by a newer version of AllPeripheral: install it again, or move config.json somewhere else"));
                }
                Err(_) => {
                    let secs = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs());
                    let to = path.with_extension(format!("unreadable-{secs}.json"));
                    fs::rename(&path, &to)?;
                    aside = Some(to.display().to_string());
                    Config { version: 1, ..Default::default() }
                }
            },
        };
        Ok(Store { path, config, aside })
    }

    pub fn save(&self) -> io::Result<()> {
        let data = serde_json::to_vec_pretty(&self.config)?;
        // What could not be read back, such as values nested too deep, never replaces a good file.
        parse(&data).map_err(io::Error::other)?;
        write_atomic(&self.path, &data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load() {
        let d = env::temp_dir().join(format!("allperipheral-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let p = d.join("config.json");
        let mut s = Store::open(p.clone()).unwrap();
        s.config.devices.insert("a".into(), Saved { name: "A".into(), settings: Map::from_iter([("x".into(), 5.into())]), ..Default::default() });
        s.save().unwrap();
        s.save().unwrap();
        assert_eq!(Store::open(p.clone()).unwrap().config, s.config);
        fs::write(&p, "{broken").unwrap();
        let s2 = Store::open(p).unwrap();
        assert!(s2.config.devices.is_empty() && s2.aside.is_some_and(|a| a.contains("unreadable-")));
        let kept = fs::read_dir(&d).unwrap().any(|f| fs::read(f.unwrap().path()).unwrap() == b"{broken");
        assert!(kept, "the unreadable file is kept");
        fs::remove_dir_all(d).unwrap();
        assert!(parse(br#"{"version":2}"#).is_err());
        let some = parse(br#"{"version":1,"shortcuts":[{"keys":{"key":104},"action":{"do":"fly"}},{"keys":{"key":104},"action":{"do":"mute"}}],"ui":{"lang":"es"}}"#).unwrap();
        assert!(some.shortcuts.len() == 1 && some.ui.battery == 15 && some.ui.sign && !some.ui.updates);
        let newer = std::env::temp_dir().join(format!("allperipheral-newer-{}.json", std::process::id()));
        fs::write(&newer, r#"{"version":2}"#).unwrap();
        assert!(Store::open(newer.clone()).is_err() && newer.exists());
        fs::remove_file(newer).unwrap();
        let deep = (0..200).fold(serde_json::Value::Null, |v, _| serde_json::json!([v]));
        s.config.devices.insert("b".into(), Saved { settings: Map::from_iter([("x".into(), deep)]), ..Default::default() });
        assert!(s.save().is_err());
    }
}
