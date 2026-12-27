// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Pads of keys with a screen in each one. The device only says which key was pressed: what it does is an `Action`, the same as in
//! a shortcut, and what it shows is drawn here. Until a key has something to do or to show, the device is left as it is.

mod elgato;
mod face;
mod jpeg;
mod mirabox;

use crate::{actions::Action, buttons, device::*, keyboards::Port};
use face::{Fonts, Screen};
use hidapi::{DeviceInfo, HidApi};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const CATEGORY: &str = "deck";
const BRIGHTNESS: &str = "brightness";
pub const KEYS: &str = "deck_keys";
const MAX_TEXT: usize = 60;
/// Until another one is chosen, what the programs for these devices use.
const PERCENT: u8 = 50;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

type Namer = Box<dyn Fn(&Action) -> String + Send + Sync>;
static NAMER: Mutex<Option<Namer>> = Mutex::new(None);

/// Who knows how to say in a few words what an action does.
pub fn name_with(f: Namer) {
    *lock(&NAMER) = Some(f);
}

/// What a key can show.
#[derive(Clone, Copy)]
enum Skin {
    None,
    /// One color.
    Light,
    Screen(Screen),
}

struct Part {
    key: Key,
    skin: Skin,
}

/// Numbered from 1, by rows.
fn grid(rows: u8, cols: u8, skin: Skin) -> Vec<Part> {
    (0..rows * cols).map(|i| Part { key: Key::new(i + 1, intern(&(i + 1).to_string()), i / cols, f32::from(i % cols), 1.0), skin }).collect()
}

/// Dial `i`: to the left, pressed and to the right, numbered from `first`. What it shows is that of the second one.
fn dial(i: u8, first: u8, row: f32, x: f32, skin: Skin) -> impl Iterator<Item = Part> {
    ["Knob {}, left", "Knob {}, press", "Knob {}, right"].into_iter().zip(first..).map(move |(label, id)| {
        let label = intern(&label.replace("{}", &(i + 1).to_string()));
        Part { key: Key { form: Form::Dial, ..Key::new(id, label, row, x, 1.0) }, skin: if id == first + 1 { skin } else { Skin::None } }
    })
}

/// How to talk to a family. Keys go by their number in `parts`.
trait Protocol: Sync {
    fn parts(&self) -> Vec<Part>;
    /// How often it has to be told that somebody is there.
    fn beat(&self) -> Option<Duration> {
        None
    }
    fn keep(&self, _: &dyn Port) -> Result<()> {
        Ok(())
    }
    /// Before anything else.
    fn hello(&self, port: &dyn Port) -> Result<()>;
    /// Takes away what it was showing, if what is drawn does not cover it.
    fn clear(&self, _: &dyn Port) -> Result<()> {
        Ok(())
    }
    /// Back to what it shows on its own.
    fn bye(&self, port: &dyn Port) -> Result<()>;
    fn level(&self, port: &dyn Port, percent: u8) -> Result<()>;
    fn image(&self, port: &dyn Port, id: u8, data: &[u8]) -> Result<()>;
    fn light(&self, _: &dyn Port, _id: u8, _: [u8; 3]) -> Result<()> {
        Ok(())
    }
    /// After the images.
    fn done(&self, _: &dyn Port) -> Result<()> {
        Ok(())
    }
    /// The keys that a report says that have just been pressed. `down`: the ones that are held.
    fn heard(&self, report: &[u8], down: &mut BTreeSet<u8>) -> Vec<u8>;
}

/// What the owner chose for a key.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
struct Face {
    #[serde(rename = "do")]
    action: Option<Action>,
    /// Empty: the name of what it does.
    text: String,
    /// Empty: black.
    color: String,
}

/// The keys of a file, with what each one does written as here. Takes out and gives back those that are not understood.
pub fn tidy(settings: &mut Map<String, Value>) -> Vec<(String, Value)> {
    let Some(v) = settings.get_mut(KEYS) else { return vec![] };
    let Some(keys) = v.as_object_mut() else { return settings.remove(KEYS).map(|v| (KEYS.into(), v)).into_iter().collect() };
    let mut bad = vec![];
    keys.retain(|id, v| {
        let mut face = Face::default();
        let good = face.change(v, true, true).is_ok();
        if !good {
            bad.push((format!("{KEYS}/{id}"), v.take()));
        } else if let Some(action) = v.get_mut("do") {
            *action = json!(face.action);
        }
        good
    });
    bad
}

type Faces = BTreeMap<u8, Face>;
type Look = (String, [u8; 3]);

impl Face {
    /// Only the fields given change.
    fn change(&mut self, v: &Value, screen: bool, colored: bool) -> Result<()> {
        let Some(fields) = v.as_object() else { return invalid("expected an object") };
        for (name, v) in fields {
            match (name.as_str(), v.as_str()) {
                ("do", _) => {
                    self.action = serde_json::from_value(v.clone()).or_else(|e| invalid(&e.to_string()))?;
                    self.action.iter().try_for_each(Action::check)?;
                }
                ("text", Some(s)) if s.chars().count() <= MAX_TEXT && !s.contains(char::is_control) && (s.is_empty() || screen) => self.text = s.trim().into(),
                ("text", _) => return invalid("the text of a key is not valid"),
                ("color", Some("")) => self.color.clear(),
                ("color", _) if colored => self.color = hex(&color(v)?),
                _ => return invalid("a value of a key is not valid"),
            }
        }
        Ok(())
    }

    /// The name of what it does.
    fn name(&self) -> String {
        let name = self.action.as_ref().and_then(|a| lock(&NAMER).as_ref().map(|f| f(a))).unwrap_or_default();
        name.chars().filter(|c| !c.is_control()).take(MAX_TEXT).collect()
    }

    fn look(&self) -> Look {
        (if self.text.is_empty() { self.name() } else { self.text.clone() }, color(&json!(self.color)).unwrap_or_default())
    }
}

/// What the thread that hears the keys needs.
#[derive(Default)]
struct Shared {
    actions: Mutex<BTreeMap<u8, Action>>,
    /// Held while something is sent in parts, so that nothing gets in between.
    talk: Mutex<()>,
}

struct Ear {
    thread: JoinHandle<()>,
    since: Instant,
}

type Hear = Box<dyn Fn() -> Result<Box<dyn Port + Send>>>;

struct Deck {
    io: Box<dyn Port>,
    /// Another way in, for the thread that waits.
    hear: Hear,
    proto: &'static dyn Protocol,
    id: String,
    name: &'static str,
    parts: Vec<Part>,
    faces: Faces,
    /// What each key has now.
    shown: BTreeMap<u8, Look>,
    percent: Option<u8>,
    awake: bool,
    /// It shows something of ours.
    held: bool,
    ear: Option<Ear>,
    shared: Arc<Shared>,
    fonts: Fonts,
}

/// Waits for keys until the device goes away or nobody wants them.
fn listen(port: &dyn Port, proto: &dyn Protocol, shared: &Weak<Shared>) {
    let (mut down, mut b, mut last) = (BTreeSet::new(), [0; 1025], Instant::now());
    let beat = proto.beat();
    while let Ok(n) = port.read(&mut b, beat.map_or(60_000, |t| t.saturating_sub(last.elapsed()).as_millis() as i32)) {
        let Some(shared) = shared.upgrade() else { return };
        let heard = if n == 0 { vec![] } else { proto.heard(&b[..n.min(b.len())], &mut down) };
        for id in heard {
            if let Some(a) = lock(&shared.actions).get(&id) {
                buttons::act(a.clone());
            }
        }
        if beat.is_some_and(|t| last.elapsed() + Duration::from_millis(1) >= t) {
            let _talk = lock(&shared.talk);
            if proto.keep(port).is_err() {
                return;
            }
            last = Instant::now();
        }
    }
}

impl Deck {
    fn new(io: Box<dyn Port>, hear: Hear, proto: &'static dyn Protocol, id: String, name: &'static str) -> Self {
        let parts = proto.parts();
        let faces = parts.iter().map(|p| (p.key.id, Face::default())).collect();
        Deck { io, hear, proto, id, name, parts, faces, shown: BTreeMap::new(), percent: None, awake: false, held: false, ear: None, shared: Arc::default(), fonts: Fonts::default() }
    }

    fn screens(&self) -> bool {
        self.parts.iter().any(|p| matches!(p.skin, Skin::Screen(_)))
    }

    fn deaf(&self) -> bool {
        self.ear.as_ref().is_some_and(|e| e.thread.is_finished())
    }

    /// With all its keys: those not in `v` stay as they are.
    fn parse(&self, v: &Value) -> Result<Faces> {
        let Some(all) = v.as_object() else { return invalid("expected an object") };
        let mut out = self.faces.clone();
        for (id, v) in all {
            let Some(p) = self.parts.iter().find(|p| p.key.id.to_string() == *id) else { return invalid("unknown key") };
            out.entry(p.key.id).or_default().change(v, matches!(p.skin, Skin::Screen(_)), !matches!(p.skin, Skin::None))?;
        }
        Ok(out)
    }

    fn put(&mut self, faces: Faces) -> Result<()> {
        let ours = faces.values().any(|f| *f != Face::default());
        if (faces.values().any(|f| f.action.is_some()) || ours && self.proto.beat().is_some()) && self.ear.as_ref().is_none_or(|e| e.thread.is_finished()) {
            let (port, proto, shared) = ((self.hear)()?, self.proto, Arc::downgrade(&self.shared));
            self.ear = Some(Ear { thread: thread::spawn(move || listen(&*port, proto, &shared)), since: Instant::now() });
        }
        if ours {
            self.paint(&faces)?;
        } else {
            self.release()?;
            // Without it, the thread ends when it wakes up.
            (self.ear, self.shared) = (None, Arc::default());
        }
        *lock(&self.shared.actions) = faces.iter().filter_map(|(id, f)| Some((*id, f.action.clone()?))).collect();
        self.faces = faces;
        Ok(())
    }

    /// Sends something. If it fails halfway, nothing is known of what the device shows.
    fn send(&mut self, f: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let shared = self.shared.clone();
        let _talk = lock(&shared.talk);
        let r = if self.awake { Ok(()) } else { self.proto.hello(&*self.io) }.and_then(|()| {
            self.awake = true;
            f(self)
        });
        if r.is_err() {
            self.awake = false;
            self.shown.clear();
        }
        r
    }

    /// Draws what has changed.
    fn paint(&mut self, faces: &Faces) -> Result<()> {
        let looks: BTreeMap<u8, Look> = self.parts.iter().filter(|p| !matches!(p.skin, Skin::None)).map(|p| (p.key.id, faces[&p.key.id].look())).collect();
        if self.shown == looks {
            return Ok(());
        }
        self.send(|d| {
            if !d.held {
                d.held = true;
                let percent = d.percent.unwrap_or(PERCENT);
                d.proto.level(&*d.io, percent)?;
                d.percent = Some(percent);
                d.proto.clear(&*d.io)?;
            }
            let (mut made, mut drawn) = (BTreeMap::new(), false);
            for p in &d.parts {
                let id = p.key.id;
                let Some(look) = looks.get(&id).filter(|l| d.shown.get(&id) != Some(l)) else { continue };
                match p.skin {
                    Skin::None => continue,
                    Skin::Light => d.proto.light(&*d.io, id, look.1)?,
                    Skin::Screen(s) => {
                        // Those with nothing are all the same.
                        let data = made.entry((s.w, look)).or_insert_with(|| s.encode(&face::draw(&s, &look.0, look.1, &mut d.fonts)));
                        d.proto.image(&*d.io, id, data)?;
                        drawn = true;
                    }
                }
                d.shown.insert(id, look.clone());
            }
            if drawn { d.proto.done(&*d.io) } else { Ok(()) }
        })
    }

    fn release(&mut self) -> Result<()> {
        if self.held {
            self.send(|d| d.proto.bye(&*d.io))?;
            (self.held, self.awake) = (false, false);
            self.shown.clear();
        }
        Ok(())
    }
}

impl Drop for Deck {
    /// It does not stay with keys that nobody hears.
    fn drop(&mut self) {
        let _ = self.release();
    }
}

impl Driver for Deck {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn name(&self) -> String {
        self.name.into()
    }

    fn category(&self) -> &'static str {
        CATEGORY
    }

    fn read(&mut self) -> Result<Vec<Setting>> {
        if self.deaf() {
            return Err(Error::Io("the device stopped sending its keys".into()));
        }
        // A name may have changed, such as that of a macro or the language.
        if self.held {
            let faces = self.faces.clone();
            self.paint(&faces)?;
        }
        let of = |f: fn(&Skin) -> bool| self.parts.iter().filter(|p| f(&p.skin)).map(|p| p.key.id).collect::<Vec<_>>();
        let names = self.faces.iter().filter(|(_, f)| f.action.is_some()).map(|(id, f)| (id.to_string(), f.name())).collect();
        let kind = Kind::Deck { keys: self.parts.iter().map(|p| p.key.clone()).collect(), screens: of(|s| matches!(s, Skin::Screen(_))), lights: of(|s| matches!(s, Skin::Light)), names };
        let mut out = vec![];
        if self.screens() {
            out.push(Setting { id: BRIGHTNESS, group: "Keys", label: "Brightness".into(), kind: Kind::Range { min: 0.0, max: 100.0, step: 1.0, unit: "%" }, value: json!(self.percent), help: "" });
        }
        out.push(Setting { id: KEYS, group: "Keys", label: "What each key does".into(), kind, value: json!(self.faces), help: "" });
        Ok(out)
    }

    /// The thread that hears has ended with the device still here. One that ends at once would do it again.
    fn reconnected(&mut self) -> bool {
        self.deaf() && self.ear.take_if(|e| e.since.elapsed() > Duration::from_secs(10)).is_some()
    }

    fn write(&mut self, id: &str, value: &Value) -> Result<()> {
        match id {
            BRIGHTNESS if self.screens() => {
                let n = number(value, 0.0, 100.0)?;
                if n.fract() != 0.0 {
                    return invalid("must be a whole number");
                }
                self.send(|d| d.proto.level(&*d.io, n as u8))?;
                self.percent = Some(n as u8);
                Ok(())
            }
            KEYS => {
                let faces = self.parse(value)?;
                self.put(faces)
            }
            _ => invalid("unknown setting"),
        }
    }

    fn fit(&self, id: &str, value: &Value) -> Value {
        if id == KEYS { self.parse(value).map_or_else(|_| value.clone(), |f| json!(f)) } else { value.clone() }
    }
}

/// Model of a device, if it is one of these.
fn known(d: &DeviceInfo) -> Option<(&'static str, &'static dyn Protocol)> {
    if d.vendor_id() == elgato::VID {
        return elgato::MODELS.iter().find(|m| m.0 == d.product_id()).map(|m| (m.1, m.2 as _));
    }
    mirabox::MODELS.iter().find(|m| (m.0, m.1) == (d.vendor_id(), d.product_id()) && (d.usage_page(), d.usage()) == (mirabox::PAGE, 1)).map(|m| (m.2, m.3 as _))
}

/// Two equal ones are told apart by their serial number, which is not kept as it is. Only Elgato gives each one its own.
fn name_of(d: &DeviceInfo) -> String {
    let model = format!("{:04x}-{:04x}", d.vendor_id(), d.product_id());
    match d.serial_number() {
        Some(s) if d.vendor_id() == elgato::VID && !s.is_empty() => format!("{model}-{:08x}", s.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))),
        _ => model,
    }
}

pub fn links(all: &[DeviceInfo]) -> impl Iterator<Item = Link> {
    let mut seen = BTreeSet::new();
    all.iter().filter(move |d| known(d).is_some() && seen.insert(name_of(d))).map(|d| Link { key: d.path().to_string_lossy().into_owned(), open })
}

fn open(api: &HidApi, all: &[DeviceInfo], key: &str) -> Result<Devices> {
    let d = all.iter().find(|d| d.path().to_string_lossy() == key).ok_or(Error::Offline)?;
    let (name, proto) = known(d).ok_or(Error::Offline)?;
    let path = d.path().to_owned();
    let io = crate::device::open(api, d).map_err(|e| Error::Io(e.to_string()))?;
    let hear = move || Ok(Box::new(reopen(&path)?) as Box<dyn Port + Send>);
    Ok(vec![Box::new(Deck::new(Box::new(io), Box::new(hear), proto, name_of(d), name))])
}

#[cfg(test)]
pub fn count() -> usize {
    elgato::MODELS.len() + mirabox::MODELS.len()
}

/// Ids, name and what can be changed, in the order of `fake`.
#[cfg(test)]
pub fn listed() -> Vec<(u16, u16, &'static str, Vec<&'static str>)> {
    models().into_iter().map(|(vid, pid, name, proto)| (vid, pid, name, if proto.parts().iter().any(|p| matches!(p.skin, Skin::Screen(_))) { vec!["deck_keys brightness"] } else { vec!["deck_keys"] })).collect()
}

#[cfg(test)]
fn models() -> Vec<(u16, u16, &'static str, &'static dyn Protocol)> {
    elgato::MODELS.iter().map(|m| (elgato::VID, m.0, m.1, m.2 as _)).chain(mirabox::MODELS.iter().map(|m| (m.0, m.1, m.2, m.3 as _))).collect()
}

#[cfg(test)]
pub fn fake(i: usize, port: impl Port + 'static) -> Box<dyn Driver> {
    let (to, keys) = std::sync::mpsc::channel();
    tests::deck(i, Box::new(port), to, keys)
}

#[cfg(test)]
mod tests;
