// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! What the shortcuts, the scenes and the icon do, and what the program tells without being asked.

use super::*;
use crate::{buttons::{self, Press}, controllers, decks, launch, sound, actions::{self, Action, Combo, How, Named, Role, Scene, Shortcut, Step, To}, audio, hotkeys, tray, updates::{self, Update}, web::text};

const ADVICE: &str = "Close the program of its maker if it is open, and try again.";

const SCENES_OFF: &str = "Shortcuts and scenes are turned off in Preferences.";

/// Something for the icon to show.
pub enum Note {
    /// A brief sign on the screen, after a shortcut.
    Sign { title: String, text: String, bad: bool },
    /// A notification of the system.
    Notice { title: String, text: String, url: Option<String> },
    /// The microphone or the available version changed.
    State,
}
pub type Listener = Box<dyn Fn(Note) + Send + Sync>;

/// What a click in the menu of the icon does.
#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    Act(Action),
    /// An equalizer, which is a setting like any other.
    Set { device: Named, setting: &'static str, value: Value, label: String },
    Open(String),
    /// Opens again what went wrong.
    Retry,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    /// The same in a few letters. Profiles only have it if none can be taken for another.
    pub short: String,
    /// What is chosen apart from the rest goes under its own heading.
    pub group: String,
    pub on: bool,
    pub click: Click,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub enum Line {
    #[default]
    Notice,
    Device,
    Audio,
    Microphone,
    Scenes,
}

/// A line of the menu of the icon: with items it unfolds, with a click it does it.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Section {
    pub line: Line,
    /// Two devices can have the same name.
    pub id: String,
    pub title: String,
    pub short: String,
    /// What is in use.
    pub now: String,
    /// Battery.
    pub detail: String,
    pub low: bool,
    /// The device does not answer.
    pub away: bool,
    pub items: Vec<Item>,
    pub click: Option<Click>,
}

impl Section {
    /// Marks one as in use, before the device confirms it.
    pub fn choose(&mut self, i: usize) {
        let Some(group) = self.items.get(i).map(|i| i.group.clone()) else { return };
        self.items.iter_mut().enumerate().filter(|(_, o)| o.group == group).for_each(|(n, o)| o.on = n == i);
        self.settle();
    }

    /// What is in use, by the items.
    fn settle(&mut self) {
        if let Some(i) = self.items.iter().find(|i| i.on) {
            self.now = if self.line == Line::Audio { i.short.clone() } else { i.label.clone() };
        }
    }
}

/// Each name without what the rest do not need to tell it apart.
fn shorten<'a>(all: &[&'a str], short: impl Fn(&'a str) -> &'a str) -> Vec<String> {
    all.iter().map(|n| {
        let s = short(n);
        let alone = all.iter().filter(|o| short(o) == s || **o == s).count() == 1;
        if alone { s } else { n }.to_string()
    }).collect()
}

/// `Headphones (2- PRO X)` is known by what is inside, and `MAG271QX (NVIDIA High Definition Audio)` by what is outside.
fn endpoint(name: &str) -> &str {
    // Windows numbers those with the same name.
    let plain = |s: &str| s.split_once("- ").filter(|(n, _)| n.trim().bytes().all(|b| b.is_ascii_digit())).map_or(0, |(n, _)| n.len() + 2);
    let Some((outside, inside)) = name.split_once(" (").and_then(|(o, i)| Some((o.trim(), i.strip_suffix(')')?))) else { return name };
    let (outside, inside) = (outside[plain(outside)..].trim(), inside[plain(inside)..].trim());
    let card = ["High Definition Audio", "HD Audio", "Realtek"].iter().any(|c| inside.contains(c));
    match (outside, inside) {
        ("", _) => name,
        (_, "") => outside,
        _ if card || outside.bytes().any(|b| b.is_ascii_digit()) => outside,
        _ => inside,
    }
}

/// The model, without the brand. Three letters can be the start of a model, such as PRO.
fn model(name: &str) -> &str {
    let Some((brand, rest)) = name.split_once(' ').filter(|(b, _)| b.len() > 3 && b.chars().all(char::is_alphabetic)) else { return name };
    let rest = ["Shark ", "Master ", "Gaming ", "Gear ", "Esports ", "Beach "].iter().find_map(|w| rest.strip_prefix(w)).unwrap_or(rest).trim();
    if rest.is_empty() || brand == "Keyboard" { name } else { rest }
}

/// Why the lights are off for a while.
#[derive(Default)]
struct Shade {
    /// The screen is locked or nobody uses the computer.
    away: bool,
    /// They were told to go off, by a shortcut or by the time, until they are told otherwise.
    asleep: bool,
    /// Whether it is the time for them to be off. Only the change counts, so that they can be turned on meanwhile.
    night: bool,
}

#[derive(Default)]
pub(super) struct Control {
    listener: Mutex<Option<Listener>>,
    keys: Mutex<Option<hotkeys::Runner>>,
    status: Mutex<hotkeys::Shared>,
    heard: Arc<Mutex<hotkeys::Heard>>,
    /// Whether the page is waiting for a key, and which wait it is.
    pause: Mutex<(bool, u32)>,
    /// The last profile asked of each device, since two can be the same, and whether it failed.
    last: Mutex<HashMap<String, (To, bool)>>,
    muted: Mutex<Option<bool>>,
    /// Whether the lights are off for a while.
    pub(super) dark: Mutex<bool>,
    shade: Mutex<Shade>,
    /// The last input before the lights went off for lack of use.
    idle: Mutex<Option<u32>>,
    /// Devices already warned about.
    low: Mutex<BTreeSet<String>>,
    /// The batteries the icon was last told about, and whose it shows.
    told: Mutex<(Vec<Charge>, String)>,
    /// Devices seen charging and not yet full.
    filling: Mutex<BTreeSet<String>>,
    /// Which search for new versions counts: the others are over.
    search: Mutex<u32>,
    update: Mutex<Option<std::result::Result<Option<Update>, String>>>,
    pub(super) queue: Mutex<Option<Sender<Vec<Action>>>>,
}

impl Control {
    /// Where the software macros say that their key was pressed.
    pub(super) fn ear(&self) -> soft::Heard {
        let heard = self.heard.clone();
        Box::new(move |key| lock(&heard).note(Combo { mods: 0, key }))
    }
}

/// The battery of a device that answers.
#[derive(Clone, Debug, PartialEq)]
struct Charge {
    id: String,
    name: String,
    level: u8,
    charging: bool,
}

/// Percentage and whether it is charging, of the part with the least.
pub(super) fn battery(v: &View) -> Option<(u8, bool)> {
    let level = |s: &Setting| {
        let (n, rest) = s.value.as_str()?.split_once(" %")?;
        Some((n.parse().ok()?, rest.contains("charging")))
    };
    v.settings.iter().filter(|s| matches!(s.id, "battery" | "battery_left" | "battery_right")).filter_map(level).min()
}

/// The profiles a device can change to, and which one it has: those saved here, or else those in its memory.
fn profiles(v: &View) -> Vec<(To, String, bool)> {
    if !v.profiles.is_empty() {
        return v.profiles.iter().map(|(n, on)| (To::Saved(n.clone()), n.clone(), *on)).collect();
    }
    onboard(v)
}

fn onboard(v: &View) -> Vec<(To, String, bool)> {
    let Some(Setting { kind: Kind::Choice { options }, value, .. }) = v.settings.iter().find(|s| s.id == "profile") else { return vec![] };
    options.iter().map(|o| (To::Onboard(o.value.clone()), o.label.clone(), o.value == *value)).collect()
}

/// The gains of an equalizer curve.
pub(super) fn check_curve(gains: &[f64]) -> Result<()> {
    if gains.is_empty() || gains.len() > 64 { invalid("the curve does not fit the device") } else { Ok(()) }
}

impl Service {
    pub(super) fn t(&self, key: &str) -> String {
        text(&tray::language(self), key)
    }

    /// Fills in the `{}` of a translated text.
    fn tf(&self, key: &str, arg: impl std::fmt::Display) -> String {
        self.t(key).replacen("{}", &arg.to_string(), 1)
    }

    /// Texts with a name inside are translated by their pattern in the page; here, without it.
    fn explain(&self, e: &Error) -> String {
        match e {
            Error::Offline => self.t(&e.to_string()),
            Error::Invalid(w) | Error::Rejected(w) | Error::Busy(w) | Error::Io(w) => {
                let mut c = self.t(w).chars().collect::<Vec<_>>();
                if let Some(first) = c.first_mut() {
                    *first = first.to_uppercase().next().unwrap_or(*first);
                }
                c.into_iter().collect()
            }
        }
    }

    /// The same for what a device answered: another program may be talking to it.
    fn blame(&self, e: &Error) -> String {
        let text = self.explain(e);
        if matches!(e, Error::Rejected(_) | Error::Io(_)) { format!("{text}\n{}", self.t(ADVICE)) } else { text }
    }

    pub fn listen(&self, f: Listener) {
        *lock(&self.control.listener) = Some(f);
    }

    fn tell(&self, n: Note) {
        if let Some(f) = &*lock(&self.control.listener) {
            f(n);
        }
    }

    /// Starts the shortcuts, the threads that carry them out and the one that watches battery, microphone and versions.
    pub(super) fn begin(self: &Arc<Self>) {
        *lock(&self.control.queue) = Some(self.queue());
        self.rearm();
        let (tx, keys) = channel();
        buttons::listen(tx);
        let me = Arc::downgrade(self);
        decks::name_with(Box::new(move |a| me.upgrade().map_or_else(String::new, |me| me.brief(a))));
        let me = Arc::downgrade(self);
        thread::spawn(move || {
            while let Ok(press) = keys.recv() {
                let Some(me) = me.upgrade() else { return };
                let (all, wanted, deck) = match press {
                    Press::Key(key) => (me.meant(key), lock(&me.control.heard).note(Combo { mods: 0, key }), false),
                    Press::Do(a) => (vec![a], true, true),
                };
                let all = if wanted { me.allowed(all, deck, extras::locked) } else { vec![] };
                if !all.is_empty()
                    && let Some(q) = &*lock(&me.control.queue)
                {
                    let _ = q.send(all);
                }
            }
        });
        let me = self.clone();
        thread::spawn(move || {
            if me.ui().updates {
                me.look_for_updates(0);
            }
        });
        let me = self.clone();
        thread::spawn(move || {
            let mut turn = 0u32;
            loop {
                thread::sleep(Duration::from_secs(2));
                me.watch(turn);
                turn = turn.wrapping_add(1);
            }
        });
    }

    /// Carries out what it is given in order, but the microphone and the macros do not wait for a device that takes long to answer.
    fn queue(self: &Arc<Self>) -> Sender<Vec<Action>> {
        let ((tx, rx), (slow, later)) = (channel::<Vec<Action>>(), channel::<Vec<Action>>());
        let me = self.clone();
        thread::spawn(move || {
            for all in rx {
                if all.iter().all(|a| matches!(a, Action::Mute | Action::Macro { .. })) {
                    let _ = me.carry_out(&all);
                } else {
                    let _ = slow.send(all);
                }
            }
        });
        let me = self.clone();
        thread::spawn(move || later.into_iter().for_each(|all| drop(me.carry_out(&all))));
        tx
    }

    /// Which of those the press of a device can do now. With the computer locked it can be anyone who presses.
    /// If the system does not say, a deck does as if it were; the buttons go on as they always have.
    fn allowed(&self, mut all: Vec<Action>, deck: bool, locked: impl FnOnce() -> Option<bool>) -> Vec<Action> {
        if !self.in_front() || lock(&self.control.pause).0 {
            return vec![];
        }
        if !all.iter().all(|a| self.harmless(a)) && locked().unwrap_or(deck) {
            all.retain(|a| self.harmless(a));
        }
        all
    }

    /// The page of a deck, the brightness, the lights and where the sound comes out.
    fn harmless(&self, a: &Action) -> bool {
        match a {
            Action::Lights | Action::Audio { input: false, .. } => true,
            Action::Set { setting, .. } => setting.id == "brightness" || setting.id.ends_with("_brightness"),
            Action::Profile { device, .. } => lock(&self.views).get(&device.id).is_some_and(|v| v.category == decks::CATEGORY),
            Action::Audio { .. } | Action::Scene { .. } | Action::Mute | Action::Macro { .. } | Action::Open { .. } => false,
        }
    }

    /// What a button handed over by a device does: the shortcuts or the macro of the key it stands for.
    fn meant(&self, key: u8) -> Vec<Action> {
        let store = lock(&self.store);
        let c = &store.config;
        let mut all: Vec<_> = c.shortcuts.iter().filter(|s| c.ui.has("shortcuts") && s.keys == Combo { mods: 0, key }).map(|s| s.action.clone()).collect();
        if c.soft.on && c.ui.has("soft") {
            all.extend(c.soft.macros.iter().filter(|m| soft::trigger(m.id) == key).map(|m| Action::Macro { id: m.id }));
        }
        all
    }

    /// The one asked for from outside, by its name. It is shown as if it came from a shortcut. Fails with the reason, or without one if it does not exist.
    pub fn run_scene(self: &Arc<Self>, name: &str) -> std::result::Result<(), Option<String>> {
        if !self.look(|c| c.scenes.iter().any(|s| s.name == name)) {
            return Err(None);
        }
        if !self.ui().has("shortcuts") {
            return Err(Some(self.t(SCENES_OFF)));
        }
        self.carry_out(&[Action::Scene { name: name.into() }]).map_or(Ok(()), |e| Err(Some(e)))
    }

    /// Returns what went wrong, if anything did.
    fn carry_out(self: &Arc<Self>, all: &[Action]) -> Option<String> {
        let done: Vec<_> = all.iter().map(|a| self.perform(a)).collect();
        let bad = done.iter().any(|d| d.2);
        let (title, text) = match done.as_slice() {
            [(title, text, _)] => (title.clone(), text.clone()),
            _ => ("AllPeripheral".into(), done.iter().map(|(title, text, _)| format!("{title}: {text}")).collect::<Vec<_>>().join("\n")),
        };
        // A macro and what is opened show by themselves.
        let quiet = all.iter().all(|a| matches!(a, Action::Macro { .. } | Action::Open { .. }));
        if self.ui().sign && !quiet || bad {
            self.tell(Note::Sign { title, text: text.clone(), bad });
        }
        self.see_microphone();
        bad.then_some(text)
    }

    /// What it is about, what happened and whether it went wrong.
    pub fn perform(self: &Arc<Self>, a: &Action) -> (String, String, bool) {
        let (title, r) = match a {
            Action::Profile { device, to } => {
                let name = lock(&self.views).get(&device.id).map_or_else(|| device.name.clone(), |v| v.name.clone());
                (name, self.change_profile(&device.id, to))
            }
            Action::Audio { input, role, step, devices } => (self.side(*input, *role), self.change_audio(*input, *role, *step, devices)),
            Action::Scene { name } => (self.t("Scene"), if self.ui().has("shortcuts") { self.change_scene(name).map(|()| name.clone()) } else { Err(Error::Busy(SCENES_OFF.into())) }),
            Action::Macro { id } => (self.t("Macro"), self.launch(*id)),
            Action::Lights => (self.t("Lights"), self.change_lights().map(|off| self.t(if off { "Off" } else { "On" }))),
            Action::Set { device, setting, how } => {
                let name = lock(&self.views).get(&device.id).map_or_else(|| device.name.clone(), |v| v.name.clone());
                (name, self.change_setting(&device.id, &setting.id, how))
            }
            Action::Open { target } => (self.tf("Open {}", launch::name(target)), launch::open(target).map(|()| String::new())),
            Action::Mute => (self.t("Microphone"), self.change_mute().map(|on| self.t(if on { "Muted" } else { "Active" }))),
        };
        match r {
            Ok(text) => (title, text, false),
            // In a scene, the other failures can come from the sound of the system.
            Err(e) if matches!((a, &e), (Action::Profile { .. } | Action::Set { .. }, _) | (Action::Scene { .. }, Error::Rejected(_))) => (title, self.blame(&e), true),
            Err(e) => (title, self.explain(&e), true),
        }
    }

    /// Runs one from the page, which wants to know how it went.
    pub fn try_out(self: &Arc<Self>, v: &Value) -> Result<()> {
        let a: Action = serde_json::from_value(v.clone()).or_else(|e| invalid(&e.to_string()))?;
        match self.perform(&a) {
            (title, text, true) => Err(Error::Busy(format!("{title}: {}", text.trim_end_matches('.')))),
            _ => Ok(()),
        }
    }

    fn side(&self, input: bool, role: Role) -> String {
        self.t(match (input, role) {
            (false, Role::Calls) => "Output for calls",
            (true, Role::Calls) => "Input for calls",
            (false, _) => "Audio output",
            (true, _) => "Audio input",
        })
    }

    fn change_profile(&self, device: &str, to: &To) -> Result<String> {
        let v = self.views().remove(device).ok_or(Error::Offline)?;
        let list = profiles(&v);
        let to = match to {
            To::Step(s) => {
                let (last, failed) = lock(&self.control.last).get(device).map_or((None, false), |(l, failed)| (list.iter().position(|p| p.0 == *l), *failed));
                let next = actions::step(actions::place(last, failed, &list.iter().map(|p| p.2).collect::<Vec<_>>()), list.len(), *s).ok_or_else(|| Error::Invalid("this device has no profiles".into()))?;
                list[next].0.clone()
            }
            to => to.clone(),
        };
        let done = match &to {
            To::Saved(name) => self.request_profile(device, ProfileOp::Load(name.clone())),
            To::Onboard(value) => self.request_set(device, "profile", value.clone()),
            To::Step(_) => Ok(()),
        };
        if !matches!(done, Err(Error::Offline)) {
            lock(&self.control.last).insert(device.into(), (to.clone(), done.is_err()));
        }
        done?;
        Ok(match &to {
            To::Saved(name) => name.clone(),
            _ => onboard(&v).into_iter().find(|p| p.0 == to).map_or_else(String::new, |p| self.option(&p.1)),
        })
    }

    /// Labels of the options, such as `Profile 2`.
    pub(super) fn option(&self, label: &str) -> String {
        match label.rsplit_once(' ') {
            Some((what, n)) if n.bytes().all(|b| b.is_ascii_digit()) => self.tf(&format!("{what} {{}}"), n),
            _ => self.t(label),
        }
    }

    fn change_audio(&self, input: bool, role: Role, step: Step, devices: &[Named]) -> Result<String> {
        let now = audio::read()?;
        // Without a device of its own for calls, there is only one to look at.
        let role = if now.calls { role } else { Role::Both };
        let mut here: Vec<&audio::Endpoint> = vec![];
        for e in devices.iter().filter_map(|d| now.find(input, d)) {
            if here.iter().all(|h| h.id != e.id) {
                here.push(e);
            }
        }
        // If sound and calls are apart, the one for sound tells where it is.
        let now = here.iter().position(|e| e.has(role)).or_else(|| here.iter().position(|e| role.sound() && e.sound));
        let next = actions::step(now, here.len(), step).ok_or_else(|| Error::Busy("none of those audio devices is connected".into()))?;
        audio::choose(input, &here[next].id, role)?;
        Ok(here[next].name.clone())
    }

    /// Everything at once. What is not connected is left out; what fails does not stop the rest.
    fn change_scene(self: &Arc<Self>, name: &str) -> Result<()> {
        let scene = lock(&self.store).config.scenes.iter().find(|s| s.name == name).cloned();
        let Some(scene) = scene else { return invalid("that scene does not exist") };
        let here: BTreeSet<String> = lock(&self.views).keys().cloned().collect();
        let mut failed = None;
        thread::scope(|s| {
            let all: Vec<_> = scene.profiles.iter().filter(|(id, _)| here.contains(*id)).map(|(id, to)| s.spawn(move || self.change_profile(id, to))).collect();
            for t in all {
                failed = failed.take().or(t.join().unwrap_or(Err(Error::Offline)).err());
            }
        });
        if !scene.audio.is_empty() {
            match audio::read() {
                Ok(now) => {
                    for s in &scene.audio {
                        if let Some(e) = now.find(s.input, &s.device) {
                            failed = failed.or(audio::choose(s.input, &e.id, s.role).err());
                        }
                    }
                }
                Err(e) => failed = failed.or(Some(e)),
            }
        }
        // After the profiles, which bring lights of their own.
        if let Some(l) = &scene.lights {
            failed = failed.or(self.paint(l).err());
        }
        let ui = self.ui();
        if ui.has("controllers") {
            for (key, name) in &scene.controllers {
                failed = failed.or(controllers::wear(self, key, name).err());
            }
        }
        if let Some(name) = scene.sound.as_ref().filter(|_| ui.has("sound")) {
            failed = failed.or(sound::wear(self, name).err());
        }
        failed.map_or(Ok(()), Err)
    }

    /// Returns whether it ends up muted.
    fn change_mute(&self) -> Result<bool> {
        let on = !audio::muted()?.ok_or_else(|| Error::Busy("there is no microphone that can be muted".into()))?;
        audio::mute(on)?;
        Ok(on)
    }

    /// Returns whether they end up off.
    fn change_lights(&self) -> Result<bool> {
        if !self.asleep() && !lock(&self.views).values().any(|v| extras::dims(&v.settings)) {
            return Err(Error::Busy("no connected device has lights that can be changed".into()));
        }
        Ok(self.shade(|s| {
            s.asleep = !s.asleep;
            s.asleep
        }))
    }

    /// Whether the lights were told to go off for a while.
    fn asleep(&self) -> bool {
        lock(&self.control.shade).asleep
    }

    /// Changes why the lights are off, and tells the devices if they have to go off or come back.
    fn shade<T>(&self, f: impl FnOnce(&mut Shade) -> T) -> T {
        // Held until the devices are told, so that of two changes at once the last one counts.
        let mut shade = lock(&self.control.shade);
        let out = f(&mut shade);
        let dark = shade.away || shade.asleep;
        if std::mem::replace(&mut *lock(&self.control.dark), dark) != dark {
            self.dim(dark);
        }
        out
    }

    /// Whoever chooses a light wants to see it.
    pub(super) fn light_chosen(&self, device: &str, id: &str, value: &Value) {
        if self.asleep() && lock(&self.views).get(device).is_some_and(|v| extras::shines(&v.settings, id, value)) {
            self.shade(|s| s.asleep = false);
        }
    }

    fn see_microphone(&self) {
        let now = audio::muted().unwrap_or(None);
        let before = std::mem::replace(&mut *lock(&self.control.muted), now);
        if now != before {
            self.tell(Note::State);
        }
    }

    fn charges(&self) -> Vec<Charge> {
        lock(&self.views).iter().filter(|(_, v)| v.error.is_none()).filter_map(|(id, v)| battery(v).map(|(level, charging)| Charge { id: id.clone(), name: v.name.clone(), level, charging })).collect()
    }

    /// The battery to show in the icon, and whether there is little left. Without one to show, the logo.
    pub fn on_icon(&self) -> Option<(u8, bool)> {
        let ui = self.ui();
        let shown = |c: &Charge| ui.icon == "lowest" || ui.icon == c.id;
        self.charges().into_iter().filter(shown).min_by_key(|c| c.level).map(|c| (c.level, !c.charging && c.level <= ui.battery.max(15)))
    }

    /// What the icon says when pointed at: whether the microphone is muted, and the batteries.
    pub fn tip(&self) -> String {
        let muted = self.muted().then(|| self.t("Microphone muted"));
        let charges = self.charges().into_iter().map(|c| format!("{}: {}", c.name, if c.charging { self.tf("{} %, charging", c.level) } else { format!("{} %", c.level) }));
        muted.into_iter().chain(charges).collect::<Vec<_>>().join("\n")
    }

    /// Tells the icon if the batteries, or whose it has to show, have changed.
    pub(super) fn see_batteries(&self) {
        let now = (self.charges(), self.ui().icon);
        if std::mem::replace(&mut *lock(&self.control.told), now.clone()) != now {
            self.tell(Note::State);
        }
    }

    pub fn muted(&self) -> bool {
        *lock(&self.control.muted) == Some(true)
    }

    fn watch(&self, i: u32) {
        let ui = self.ui();
        let idle = {
            let mut since = lock(&self.control.idle);
            *since = (ui.idle > 0).then(extras::input).flatten().and_then(|(last, now)| extras::unused(last, now, ui.idle, *since));
            since.is_some()
        };
        let away = idle || ui.dark && extras::locked() == Some(true);
        let night = ui.night.is_some_and(|n| ui.has("lights") && extras::within(n, extras::clock()));
        self.shade(|s| {
            s.away = away;
            if std::mem::replace(&mut s.night, night) != night {
                s.asleep = night;
            }
        });
        // Only for whoever uses it. On Linux each look starts a program.
        let used = self.muted() || lock(&self.store).config.shortcuts.iter().any(|s| s.action == Action::Mute);
        if used && (!cfg!(target_os = "linux") || i.is_multiple_of(5)) {
            self.see_microphone();
        }
        // Every ten minutes, and only what has a battery.
        if i % 300 == 299 {
            let links: BTreeSet<String> = lock(&self.views).values().filter(|v| v.settings.iter().any(|s| s.id.starts_with("battery"))).map(|v| v.link.clone()).collect();
            lock(&self.links).iter().filter(|(l, _)| links.contains(*l)).for_each(|(_, t)| drop(t.send(Job::Battery)));
        }
        self.see_batteries();
        for name in self.newly_full() {
            if ui.charged {
                self.tell(Note::Notice { title: name, text: self.t("Fully charged"), url: None });
            }
        }
        let limit = ui.battery;
        if limit == 0 {
            return;
        }
        for (name, level) in self.newly_low(limit) {
            self.tell(Note::Notice { title: name, text: self.tf("Battery at {} %", level), url: None });
        }
    }

    /// Those that have just gone down to the limit. They count again once charged a little above it.
    pub(super) fn newly_low(&self, limit: u8) -> Vec<(String, u8)> {
        let views = lock(&self.views);
        let mut low = lock(&self.control.low);
        views.iter().filter(|(_, v)| v.error.is_none()).filter_map(|(id, v)| {
            let (level, charging) = battery(v)?;
            if charging || level > limit.saturating_add(5) {
                low.remove(id);
            }
            (!charging && level <= limit && low.insert(id.clone())).then(|| (v.name.clone(), level))
        }).collect()
    }

    /// Those that were charging and have just reached the end. Once full, some no longer say that they are charging.
    pub(super) fn newly_full(&self) -> Vec<String> {
        let views = lock(&self.views);
        let mut filling = lock(&self.control.filling);
        views.iter().filter(|(_, v)| v.error.is_none()).filter_map(|(id, v)| match battery(v)? {
            (100, _) => filling.remove(id).then(|| v.name.clone()),
            (_, true) => {
                filling.insert(id.clone());
                None
            }
            _ => {
                filling.remove(id);
                None
            }
        }).collect()
    }

    /// The network may take a while after signing in.
    fn look_for_updates(&self, turn: u32) {
        for wait in [0, 30, 120, 600] {
            thread::sleep(Duration::from_secs(wait));
            if !self.ui().updates || *lock(&self.control.search) != turn {
                return;
            }
            let r = updates::check();
            let found = r.as_ref().ok().cloned().flatten();
            let done = r.is_ok();
            {
                let search = lock(&self.control.search);
                if *search != turn {
                    return;
                }
                *lock(&self.control.update) = Some(r);
            }
            if let Some(u) = found {
                self.tell(Note::State);
                self.tell(Note::Notice { title: self.tf("AllPeripheral {} is available", &u.version), text: self.t("Click to see what is new and download it."), url: Some(u.url) });
            }
            if done {
                return;
            }
        }
    }

    pub(super) fn updates_changed(self: &Arc<Self>, on: bool) {
        let turn = {
            let mut search = lock(&self.control.search);
            *search = search.wrapping_add(1);
            *lock(&self.control.update) = None;
            *search
        };
        self.tell(Note::State);
        if on {
            let me = self.clone();
            thread::spawn(move || me.look_for_updates(turn));
        }
    }

    pub fn update(&self) -> Option<Update> {
        lock(&self.control.update).as_ref().and_then(|r| r.as_ref().ok().cloned().flatten())
    }

    /// Registers again the shortcuts, unless the page is waiting for one.
    pub(super) fn rearm(&self) {
        // Before reading the list, so that of two at once the last one has the newest.
        let mut keys = lock(&self.control.keys);
        let list = lock(&self.store).config.shortcuts.clone();
        // The previous ones first: they would be the same.
        *keys = None;
        let status = hotkeys::Shared::default();
        *lock(&self.control.status) = status.clone();
        if list.is_empty() || !self.ui().has("shortcuts") || lock(&self.control.pause).0 {
            return;
        }
        let mut all: BTreeMap<Combo, Vec<String>> = BTreeMap::new();
        for s in &list {
            all.entry(s.keys).or_default().push(self.describe(&s.action));
        }
        *keys = Some(hotkeys::Runner::start(all.into_iter().map(|(c, what)| (c, what.join(", "))).collect(), self.presser(list), status));
    }

    /// What follows when one of those is pressed.
    fn presser(&self, list: Vec<Shortcut>) -> hotkeys::Press {
        let (queue, heard) = (lock(&self.control.queue).clone(), self.control.heard.clone());
        Box::new(move |c| {
            if lock(&heard).note(c)
                && let Some(q) = &queue
            {
                let _ = q.send(list.iter().filter(|s| s.keys == c).map(|s| s.action.clone()).collect());
            }
        })
    }

    /// The shortcuts that have arrived. With `hold`, they do nothing for a moment: the page is testing keys.
    pub fn heard(&self, hold: bool) -> Value {
        let (count, last) = lock(&self.control.heard).ask(hold);
        json!({ "count": count, "last": last })
    }

    /// On the way out. If they are being registered it does not wait: that may need this same thread, and the system frees them anyway.
    pub(super) fn disarm(&self) {
        if let Ok(mut keys) = self.control.keys.try_lock() {
            *keys = None;
        }
    }

    /// While the page waits for a key, the shortcuts let go of theirs. In case it never says it is done, they come back alone.
    pub fn pause(self: &Arc<Self>, on: bool) {
        let turn = {
            let mut p = lock(&self.control.pause);
            *p = (on, p.1.wrapping_add(1));
            p.1
        };
        self.rearm();
        if on {
            let me = self.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(20));
                if *lock(&me.control.pause) == (true, turn) {
                    me.pause(false);
                }
            });
        }
    }

    /// What it does, for the list of shortcuts of the system.
    fn describe(&self, a: &Action) -> String {
        match a {
            Action::Profile { device, to } => {
                let to = match to {
                    To::Step(Step::Next) => self.t("Next profile"),
                    To::Step(Step::Previous) => self.t("Previous profile"),
                    To::Saved(name) => name.clone(),
                    To::Onboard(v) => self.tf("Onboard profile {}", v),
                };
                format!("{}: {to}", device.name)
            }
            Action::Audio { input, role, .. } => self.side(*input, *role),
            Action::Scene { name } => format!("{}: {name}", self.t("Scene")),
            Action::Mute => self.t("Mute or unmute the microphone"),
            Action::Set { device, setting, .. } => format!("{}: {}", device.name, self.option(&setting.name)),
            Action::Open { target } => self.tf("Open {}", launch::name(target)),
            Action::Lights => self.t("Turn the lights off or on"),
            Action::Macro { id } => format!("{}: {}", self.t("Macro"), lock(&self.store).config.soft.macros.iter().find(|m| m.id == *id).map_or("?", |m| m.name.as_str())),
        }
    }

    /// The same in the few words that fit in a key.
    fn brief(&self, a: &Action) -> String {
        match a {
            Action::Profile { to: To::Saved(name), .. } | Action::Scene { name } => name.clone(),
            Action::Profile { to: To::Step(Step::Next), .. } => self.t("Next profile"),
            Action::Profile { to: To::Step(Step::Previous), .. } => self.t("Previous profile"),
            Action::Profile { to: To::Onboard(v), .. } => self.tf("Onboard profile {}", v.as_str().map_or_else(|| v.to_string(), String::from)),
            Action::Audio { devices, .. } if devices.len() == 1 => endpoint(&devices[0].name).into(),
            Action::Audio { input, role, .. } => self.side(*input, *role),
            Action::Mute => self.t("Microphone"),
            Action::Lights => self.t("Lights"),
            Action::Macro { id } => self.look(|c| c.soft.macros.iter().find(|m| m.id == *id).map(|m| m.name.clone())).unwrap_or_else(|| self.t("Macro")),
            Action::Set { setting, how, .. } => {
                let name = self.option(&setting.name);
                match how {
                    How::Add(n) => format!("{name} {n:+}"),
                    How::Next(all) => match &all[..] {
                        [v] if v.is_number() => format!("{name} {v}"),
                        _ => name,
                    },
                }
            }
            Action::Open { target } => launch::name(target).into(),
        }
    }

    pub fn set_shortcuts(&self, v: &Value) -> Result<()> {
        let new: Vec<Shortcut> = actions::shortcuts(v)?;
        {
            let store = lock(&self.store);
            let soft = &store.config.soft;
            // A macro takes its key with any modifier.
            if soft.on && new.iter().any(|s| soft.macros.iter().any(|m| soft::trigger(m.id) == s.keys.key)) {
                return invalid("a software macro already uses that key");
            }
        }
        self.alter(|c| {
            c.shortcuts = new;
            Ok(())
        })?;
        lock(&self.control.pause).0 = false;
        self.rearm();
        Ok(())
    }

    /// A shortcut or a key of a deck with a scene follows its new name if only that changed.
    pub fn set_scenes(&self, v: &Value) -> Result<()> {
        let new: Vec<Scene> = actions::scenes(v)?;
        let mut moved = BTreeSet::new();
        self.alter(|c| {
            if new.len() == c.scenes.len() {
                for (old, new) in c.scenes.iter().zip(&new).filter(|(o, n)| o.name != n.name && o.alike(n)) {
                    for s in &mut c.shortcuts {
                        if let Action::Scene { name } = &mut s.action
                            && *name == old.name
                        {
                            *name = new.name.clone();
                        }
                    }
                    for (id, d) in &mut c.devices {
                        for key in d.profiles.values_mut().chain([&mut d.settings]).filter_map(|s| s.get_mut(decks::KEYS)?.as_object_mut()).flat_map(|keys| keys.values_mut()) {
                            if key["do"]["do"] == "scene" && key["do"]["name"] == *old.name {
                                key["do"]["name"] = json!(new.name);
                                moved.insert(id.clone());
                            }
                        }
                    }
                }
            }
            c.scenes = new;
            Ok(())
        })?;
        let links: Vec<String> = lock(&self.views).iter().filter(|(id, _)| moved.contains(*id)).map(|(_, v)| v.link.clone()).collect();
        lock(&self.links).iter().filter(|(l, _)| links.contains(l)).for_each(|(_, t)| drop(t.send(Job::Apply)));
        self.rearm();
        Ok(())
    }

    /// Saves or, without gains, deletes an equalizer curve of a device.
    pub fn set_curve(&self, device: &str, name: &str, gains: Option<Vec<f64>>) -> Result<()> {
        let name = name.trim();
        actions::check_name(name)?;
        gains.as_deref().map_or(Ok(()), check_curve)?;
        let label = lock(&self.views).get(device).map(|v| v.name.clone()).ok_or(Error::Offline)?;
        self.alter(|c| {
            let s = c.devices.entry(device.into()).or_default();
            s.name = label;
            match gains {
                None => drop(s.curves.remove(name)),
                Some(_) if s.curves.len() >= MAX_PROFILES && !s.curves.contains_key(name) => return invalid("there are already 50 saved curves"),
                Some(g) => drop(s.curves.insert(name.into(), g)),
            }
            Ok(())
        })
    }

    /// Everything about this for the page.
    pub fn control(&self) -> Value {
        let status = lock(&self.control.status).clone();
        let status = lock(&status);
        let (shortcuts, scenes, mut names) = {
            let store = lock(&self.store);
            let names: BTreeMap<String, String> = store.config.devices.iter().map(|(id, d)| (id.clone(), d.name.clone())).collect();
            (store.config.shortcuts.clone(), store.config.scenes.clone(), names)
        };
        names.retain(|id, _| scenes.iter().any(|s| s.profiles.contains_key(id)));
        let update = match &*lock(&self.control.update) {
            None => Value::Null,
            Some(Ok(u)) => json!({ "version": u.as_ref().map(|u| &u.version), "url": u.as_ref().map(|u| &u.url) }),
            Some(Err(e)) => json!({ "error": e }),
        };
        json!({
            "shortcuts": shortcuts.iter().map(|s| json!({ "keys": s.keys, "action": s.action, "busy": status.busy.contains(&s.keys) })).collect::<Vec<_>>(),
            "shortcut_error": status.error,
            "scenes": scenes,
            // Of the devices in a scene, which may not be connected.
            "names": names,
            "audio": audio::read().ok(),
            "update": update,
            "asleep": self.asleep(),
        })
    }

    /// The devices, their battery and their profile, for `--status`.
    pub fn status(&self) -> Value {
        json!({ "devices": self.views().iter().map(|(id, v)| {
            let here = v.error.is_none();
            let charge = battery(v).filter(|_| here);
            json!({
                "id": id,
                "name": v.name,
                "kind": v.category,
                "answers": here,
                "battery": charge.map(|c| c.0),
                "charging": charge.map(|c| c.1),
                "profile": profiles(v).into_iter().find(|p| here && p.2).map(|p| p.1),
            })
        }).collect::<Vec<_>>() })
    }

    /// Does what a click says and waits for the result, which it tells.
    pub fn click(self: &Arc<Self>, c: &Click) {
        match c {
            Click::Act(a) => drop(self.carry_out(std::slice::from_ref(a))),
            Click::Set { device, setting, value, label } => {
                let r = self.request_set(&device.id, setting, value.clone());
                let (text, bad) = r.map_or_else(|e| (self.blame(&e), true), |()| (label.clone(), false));
                if self.ui().sign || bad {
                    self.tell(Note::Sign { title: device.name.clone(), text, bad });
                }
            }
            Click::Retry => self.retry(None),
            Click::Open(_) => {}
        }
    }

    /// The lines of the menu of the icon. It asks the system for the audio.
    pub fn sections(&self) -> Vec<Section> {
        self.catch_up();
        self.lines(audio::read().ok().as_ref())
    }

    /// The same with the audio as it was, without waiting for anything.
    pub fn lines(&self, audio: Option<&audio::Audio>) -> Vec<Section> {
        let mut out = vec![];
        if let Some(u) = self.update() {
            out.push(Section { title: self.tf("AllPeripheral {} is available", &u.version), click: Some(Click::Open(u.url)), ..Default::default() });
        }
        let views = self.views();
        // One that is off or asleep says so in its own line.
        if views.values().any(|v| v.error.is_some() && !v.offline) {
            out.push(Section { title: self.t("Close the maker's program and try again"), click: Some(Click::Retry), ..Default::default() });
        }
        let mut all: Vec<_> = views.iter().map(|(id, v)| (["mouse", "keyboard", "headset", "controller", "deck", "accessory"].iter().position(|c| *c == v.category), id, v)).collect();
        all.sort_by_key(|(place, ..)| *place);
        let names = shorten(&all.iter().map(|(.., v)| &*v.name).collect::<Vec<_>>(), model);
        for ((place, id, v), name) in all.iter().zip(names) {
            // With only one mouse, "Mouse" is enough.
            let kind = ["Mouse", "Keyboard", "Headset", "Controller", "Stream controller", "Accessory"].get(place.unwrap_or(9)).filter(|_| all.iter().filter(|o| o.0 == *place).count() == 1);
            out.push(Section { short: kind.map_or(name, |k| self.t(k)), ..self.device(id, v) });
        }
        let ui = self.ui();
        if let Some(a) = audio.filter(|_| ui.has("sound")) {
            out.extend(self.sound(a));
        }
        let (scenes, worn) = self.look(|c| (c.scenes.clone(), c.scenes.iter().map(|s| (s.controllers.iter().map(|(key, name)| controllers::worn(c, key, name)).chain(s.sound.iter().map(|name| sound::worn(c, name)))).all(|on| on)).collect::<Vec<_>>()));
        if ui.has("shortcuts") && !scenes.is_empty() {
            let items = scenes.into_iter().zip(worn).map(|(s, worn)| Item { label: s.name.clone(), short: String::new(), group: String::new(), on: worn && in_place(&s, &views, audio), click: Click::Act(Action::Scene { name: s.name }) }).collect();
            let mut s = Section { line: Line::Scenes, id: "scenes".into(), title: self.t("Scenes"), short: self.t("Scene"), items, ..Default::default() };
            s.settle();
            out.push(s);
        }
        out
    }

    fn device(&self, id: &str, v: &View) -> Section {
        let device = Named { id: id.into(), name: v.name.clone() };
        let mut items = if v.category == "headset" { self.equalizers(&device, v) } else { vec![] };
        let list = if v.profiles.is_empty() { vec![] } else { profiles(v) }.into_iter().chain(onboard(v));
        items.extend(list.map(|(to, label, on)| {
            let saved = matches!(to, To::Saved(_));
            let label = if saved { label } else { self.option(&label) };
            let number = label.rsplit(' ').next().filter(|n| !saved && n.bytes().all(|b| b.is_ascii_digit()));
            let group = self.t(if saved { "Profiles on this computer" } else { "Onboard profiles" });
            Item { short: number.unwrap_or(&label).into(), label, group, on, click: Click::Act(Action::Profile { device: device.clone(), to }) }
        }));
        if items.iter().enumerate().any(|(n, i)| i.short.is_empty() || items[..n].iter().any(|o| o.short == i.short)) {
            items.iter_mut().for_each(|i| i.short.clear());
        }
        if items.windows(2).all(|w| w[0].group == w[1].group) {
            items.iter_mut().for_each(|i| i.group.clear());
        }
        let level = battery(v);
        let limit = self.ui().battery.max(15);
        let eq = v.settings.iter().find(|s| s.id == "eq" && v.category == "headset");
        let now = self.t(match eq {
            _ if items.is_empty() => "No profiles",
            Some(s) if s.value.is_array() => "Custom",
            Some(_) => "Equalizer",
            None => "Profiles",
        });
        let mut s = Section { line: Line::Device, id: id.into(), title: v.name.clone(), now, detail: level.map_or_else(String::new, |(n, _)| format!("{n} %")), low: level.is_some_and(|(n, charging)| n <= limit && !charging), away: v.offline, items, ..Default::default() };
        s.settle();
        if v.offline {
            s.now = self.t("Not responding");
        }
        s
    }

    /// The equalizers of a headset: the ones it brings, flat and those saved here. They have no short name, so they always unfold.
    /// ponytail: the other ready-made curves are fitted to each device by the page; they fit here once that lives in the service.
    fn equalizers(&self, device: &Named, v: &View) -> Vec<Item> {
        let mut out = vec![];
        for s in &v.settings {
            let mut add = |label: String, group: &str, on, value| out.push(Item { short: String::new(), group: self.t(group), on, click: Click::Set { device: device.clone(), setting: s.id, value, label: label.clone() }, label });
            match &s.kind {
                Kind::Choice { options } if matches!(s.id, "eq_preset" | "preset") => for o in options {
                    let number = !o.label.is_empty() && o.label.bytes().all(|b| b.is_ascii_digit());
                    add(if number { self.tf("Preset {}", &o.label) } else { self.option(&o.label) }, "Equalizer", o.value == s.value, o.value.clone());
                },
                Kind::Bands { labels, .. } if s.id == "eq" => {
                    // The page also writes them as whole numbers.
                    let whole = |g: &f64| if g.fract() == 0.0 { json!(*g as i64) } else { json!(g) };
                    let flat = (self.t("Flat"), vec![0.0; labels.len()]);
                    let mut found = false;
                    let mut all: Vec<_> = v.curves.iter().map(|(n, g)| (n.clone(), g.clone())).chain([flat]).filter(|(_, g)| g.len() == labels.len()).map(|(label, g)| {
                        let value: Value = g.iter().map(whole).collect();
                        // Of two equal ones, the saved one.
                        let on = !found && s.value.is_array() && matches(&value, &s.value);
                        found |= on;
                        (label, on, value)
                    }).collect();
                    all.rotate_right(1);
                    all.into_iter().for_each(|(label, on, value)| add(label, "Curves", on, value));
                }
                _ => {}
            }
        }
        out.sort_by_key(|i| matches!(&i.click, Click::Set { setting: "eq", .. }));
        out
    }

    /// A line for each side, or two while calls have a device of their own.
    fn sound(&self, a: &audio::Audio) -> Vec<Section> {
        let mut out = vec![];
        for input in [false, true] {
            let all = a.side(input);
            let apart = a.calls && all.iter().any(|e| e.sound != e.calls);
            let names = shorten(&all.iter().map(|e| &*e.name).collect::<Vec<_>>(), endpoint);
            for role in if apart { &[Role::Sound, Role::Calls][..] } else { &[Role::Both] } {
                let items: Vec<Item> = all.iter().zip(&names).map(|(e, short)| {
                    let device = Named { id: e.id.clone(), name: e.name.clone() };
                    Item { label: e.name.clone(), short: short.clone(), group: String::new(), on: e.has(*role), click: Click::Act(Action::Audio { input, role: *role, step: Step::Next, devices: vec![device] }) }
                }).collect();
                if !items.is_empty() {
                    let title = self.side(input, *role);
                    let short = if *role == Role::Calls { title.clone() } else { self.t(if input { "Input" } else { "Output" }) };
                    let mut s = Section { line: Line::Audio, id: format!("{input} {role:?}"), title, short, items, ..Default::default() };
                    s.settle();
                    out.push(s);
                }
            }
        }
        if let Some(m) = a.muted {
            out.push(Section { line: Line::Microphone, title: self.t("Microphone"), now: self.t(if m { "Muted" } else { "Active" }), low: m, click: Some(Click::Act(Action::Mute)), ..Default::default() });
        }
        out
    }
}

/// Whether everything a scene asks for, of what is connected, is already so.
fn in_place(s: &Scene, views: &BTreeMap<String, View>, audio: Option<&audio::Audio>) -> bool {
    let profiles = s.profiles.iter().filter_map(|(id, to)| views.get(id).map(|v| profiles(v).into_iter().chain(onboard(v)).any(|p| p.2 && p.0 == *to)));
    let sound = s.audio.iter().filter_map(|s| audio?.find(s.input, &s.device).map(|e| e.has(s.role)));
    let lit = s.lights.iter().flat_map(|l| extras::painted(views, l)).flat_map(|(id, orders)| orders.into_iter().map(move |(what, want)| value(&views[&id].settings, what).is_some_and(|got| matches(&want, &got))));
    let all: Vec<bool> = profiles.chain(sound).chain(lit).collect();
    (!all.is_empty() || !s.controllers.is_empty() || s.sound.is_some()) && all.into_iter().all(|on| on)
}

/// From a file: only what makes sense, and nothing that replaces what is here.
pub(super) fn merge(config: &mut Config, shortcuts: Vec<Shortcut>, scenes: Vec<Scene>) -> Result<()> {
    let scenes = actions::scenes(&json!(scenes))?;
    let shortcuts = actions::shortcuts(&json!(shortcuts))?;
    for s in scenes {
        if config.scenes.iter().all(|o| o.name != s.name) {
            config.scenes.push(s);
        }
    }
    actions::scenes(&json!(config.scenes))?;
    if config.shortcuts.is_empty() {
        config.shortcuts = shortcuts;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{device::Opt, store::Store};

    fn setting(id: &'static str, kind: Kind, value: Value) -> Setting {
        Setting { id, group: "", label: String::new(), kind, value, help: "" }
    }

    fn options(names: &[&str]) -> Kind {
        Kind::Choice { options: names.iter().enumerate().map(|(i, n)| Opt { value: json!(i), label: n.to_string() }).collect() }
    }

    fn view(name: &str, category: &'static str, settings: Vec<Setting>) -> View {
        View { name: name.into(), category, verified: false, settings, slots: Default::default(), profiles: Default::default(), curves: Default::default(), steps: vec![], unread: vec![], error: None, launch: None, missed: vec![], link: String::new(), offline: false, broken: false, partial: false }
    }

    /// A service with those devices, in English.
    fn with(name: &str, views: &[View], change: impl FnOnce(&mut Config)) -> Service {
        let dir = std::env::temp_dir().join(format!("allperipheral-menu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = Service::new(Store::open(dir.join("config.json")).unwrap());
        lock(&s.store).config.ui.lang = Some("en".into());
        change(&mut lock(&s.store).config);
        *lock(&s.views) = views.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        s
    }

    fn labels(s: &Section) -> Vec<(&str, &str, bool)> {
        s.items.iter().map(|i| (&*i.label, &*i.short, i.on)).collect()
    }

    #[test]
    fn a_macro_does_not_wait_for_a_device_that_does_not_answer() {
        let s = Arc::new(with("stuck", &[view("Mouse", "mouse", vec![])], |_| {}));
        let (tx, jobs) = channel();
        lock(&s.links).insert(String::new(), tx);
        let (tell, told) = channel();
        s.listen(Box::new(move |n| if let Note::Sign { title, .. } = n { drop(tell.send(title)) }));
        let q = s.queue();
        q.send(vec![Action::Profile { device: Named { id: "0".into(), name: "Mouse".into() }, to: To::Saved("x".into()) }]).unwrap();
        let job = jobs.recv_timeout(Duration::from_secs(5)).unwrap();
        // It does not exist, and says so.
        q.send(vec![Action::Macro { id: 9 }]).unwrap();
        assert_eq!(told.recv_timeout(Duration::from_secs(5)).unwrap(), "Macro");
        drop(job);
        assert_eq!(told.recv_timeout(Duration::from_secs(5)).unwrap(), "Mouse");
    }

    #[test]
    fn what_a_press_can_do_with_the_computer_locked() {
        let mut s = with("locked", &[view("Deck", "deck", vec![]), view("Mouse", "mouse", vec![])], |_| {});
        s.here = || true;
        let named = |id: &str| Named { id: id.into(), name: id.into() };
        let page = |id: &str| Action::Profile { device: named(id), to: To::Step(Step::Next) };
        let set = |id: &str| Action::Set { device: named("1"), setting: named(id), how: How::Add(10.0) };
        let sound = |input| Action::Audio { input, role: Role::Both, step: Step::Next, devices: vec![named("a")] };
        let safe = [page("0"), set("brightness"), set("logo_brightness"), Action::Lights, sound(false)];
        let risky = [Action::Open { target: "https://example.com/".into() }, Action::Macro { id: 1 }, Action::Scene { name: "x".into() }, Action::Mute, sound(true), page("1"), page("gone"), set("dpi")];
        let all: Vec<Action> = risky.iter().zip(safe.iter().cycle()).flat_map(|(r, s)| [r.clone(), s.clone()]).collect();
        let kept: Vec<Action> = all.iter().filter(|a| safe.contains(a)).cloned().collect();
        for (deck, state, whole) in [(true, Some(false), true), (true, None, false), (true, Some(true), false), (false, Some(false), true), (false, None, true), (false, Some(true), false)] {
            assert_eq!(s.allowed(all.clone(), deck, || state), if whole { all.clone() } else { kept.clone() }, "{deck} {state:?}");
            for a in &risky {
                assert_eq!(s.allowed(vec![a.clone()], deck, || state).is_empty(), !whole, "{deck} {state:?} {a:?}");
            }
        }
        for deck in [true, false] {
            lock(&s.control.pause).0 = true;
            assert!(s.allowed(all.clone(), deck, || Some(false)).is_empty());
            lock(&s.control.pause).0 = false;
            s.here = || false;
            assert!(s.allowed(all.clone(), deck, || Some(false)).is_empty());
            s.here = || true;
        }
    }

    #[test]
    fn a_test_sees_the_shortcuts_without_carrying_them_out() {
        let s = with("heard", &[], |_| {});
        let (tx, rx) = channel();
        *lock(&s.control.queue) = Some(tx);
        let c = |key| Combo { mods: 0, key };
        let press = s.presser(vec![Shortcut { keys: c(0x73), action: Action::Mute }]);
        assert_eq!(s.heard(false), json!({ "count": 0, "last": [] }));
        press(c(0x73));
        assert_eq!(rx.try_recv().unwrap(), [Action::Mute]);
        assert_eq!(s.heard(true), json!({ "count": 1, "last": [{ "mods": 0, "key": 0x73 }] }));
        press(c(0x73));
        // The key of a software macro too.
        assert!(!s.control.ear()(0x68) && rx.try_recv().is_err());
        assert_eq!(s.heard(false), json!({ "count": 3, "last": [{ "mods": 0, "key": 0x68 }, { "mods": 0, "key": 0x73 }, { "mods": 0, "key": 0x73 }] }));
        press(c(0x73));
        assert!(rx.try_recv().is_ok());
        // A page that closes in the middle of a test does not leave them dead.
        s.heard(true);
        thread::sleep(Duration::from_millis(2100));
        press(c(0x73));
        assert!(rx.try_recv().is_ok());
        for _ in 0..99 {
            press(c(1));
        }
        let all = s.heard(false);
        assert_eq!((&all["count"], all["last"].as_array().unwrap().len()), (&json!(104), 32));
    }

    #[test]
    fn names_are_cut_only_if_they_stay_apart() {
        let cut = |all: &[&str]| shorten(all, endpoint);
        assert_eq!(
            cut(&["1 - MAG271QX OLED (NVIDIA High Definition Audio)", "Speakers (Realtek(R) Audio)", "Headphones (2- PRO X)", "Line", "Odd (", "(x)"]),
            ["MAG271QX OLED", "Speakers", "PRO X", "Line", "Odd (", "(x)"]
        );
        assert_eq!(cut(&["Headphones (PRO X)", "Headset (PRO X)", "PRO X"]), ["Headphones (PRO X)", "Headset (PRO X)", "PRO X"]);
        assert_eq!(shorten(&["Razer Viper V3 Pro", "PRO X 2", "Attack Shark X3", "Razer", "ASUS M", "Razer M"], model), ["Viper V3 Pro", "PRO X 2", "X3", "Razer", "ASUS M", "Razer M"]);
    }

    #[test]
    fn a_scene_from_outside() {
        use crate::web::{self, Applied};
        let scene = |name: &str, device: &str| serde_json::from_value::<Scene>(json!({ "name": name, "profiles": { device: { "saved": "Work" } } })).unwrap();
        let s = with("outside", &[view("Razer Viper", "mouse", vec![])], |c| c.scenes = vec![scene("Película \"1\" \\", "away"), scene("Bad", "0")]);
        let page = web::Web::bind().unwrap();
        let (url, s) = (page.url(), Arc::new(s));
        let me = s.clone();
        thread::spawn(move || page.run(me));
        assert_eq!(web::scene(&url, "Película \"1\" \\").unwrap(), Applied::Done);
        assert_eq!(web::scene(&url, "Pelicula").unwrap(), Applied::Unknown);
        assert_eq!(web::scene(&url, "").unwrap(), Applied::Unknown);
        // Its device is on view, but nobody attends to it.
        assert_eq!(web::scene(&url, "Bad").unwrap(), Applied::Failed(Error::Offline.to_string()));
        lock(&s.store).config.ui.off.insert("shortcuts".into());
        assert!(matches!(web::scene(&url, "Bad").unwrap(), Applied::Failed(e) if e.contains("turned off")));
        let wrong = format!("{}{}", url.split('#').next().unwrap(), "#") + &"0".repeat(64);
        assert!(web::scene(&wrong, "Bad").is_err());
    }

    #[test]
    fn full_only_after_charging() {
        let s = with("full", &[], |_| {});
        let told = |level: &str| {
            lock(&s.views).insert("0".into(), view("Mouse", "mouse", vec![setting("battery", Kind::Info, json!(level))]));
            s.newly_full().len()
        };
        assert_eq!(["100 %", "100 %, charging", "98 %, charging", "100 %, charging", "100 %", "99 %, charging", "99 %", "100 %", "50 %, charging", "100 %"].map(told), [0, 0, 0, 1, 0, 0, 0, 0, 0, 1]);
    }

    #[test]
    fn the_icon_knows_the_batteries() {
        let has = |name: &str, level: &str| view(name, "mouse", vec![setting("battery", Kind::Info, json!(level))]);
        let away = View { error: Some(Error::Offline.to_string()), ..has("Away", "1 %") };
        let s = with("icon", &[has("Mouse", "80 %"), has("Headset", "9 %, charging"), away, view("Lamp", "keyboard", vec![])], |_| {});
        let states = Arc::new(Mutex::new(0));
        let count = states.clone();
        s.listen(Box::new(move |n| *lock(&count) += matches!(n, Note::State) as u32));
        assert_eq!((s.on_icon(), &*s.tip()), (None, "Mouse: 80 %\nHeadset: 9 %, charging"));
        let show = |id: &str| {
            lock(&s.store).config.ui.icon = id.into();
            s.on_icon()
        };
        // Charging, there is no need to warn.
        assert_eq!([show("lowest"), show("0"), show("2"), show("3"), show("gone")], [Some((9, false)), Some((80, false)), None, None, None]);
        s.see_batteries();
        s.see_batteries();
        assert_eq!(*lock(&states), 1);
        lock(&s.views).insert("0".into(), has("Mouse", "15 %"));
        s.see_batteries();
        assert_eq!((*lock(&states), show("0")), (2, Some((15, true))));
        s.see_batteries();
        assert_eq!(*lock(&states), 3);
    }

    #[test]
    fn the_status_is_what_the_devices_say() {
        use crate::web;
        let v = view("Razer Viper", "mouse", vec![setting("battery", Kind::Info, json!("9 %, charging")), setting("profile", options(&["Profile 1", "Profile 2"]), json!(1))]);
        let lost = View { error: Some(Error::Offline.to_string()), ..v.clone() };
        let page = web::Web::bind().unwrap();
        let url = page.url();
        let s = Arc::new(with("status", &[v, lost, view("Lamp \"ñ\"", "keyboard", vec![])], |_| {}));
        thread::spawn(move || page.run(s));
        let got: Value = serde_json::from_str(&web::status(&url).unwrap()).unwrap();
        assert_eq!(got, json!({ "devices": [
            { "id": "0", "name": "Razer Viper", "kind": "mouse", "answers": true, "battery": 9, "charging": true, "profile": "Profile 2" },
            { "id": "1", "name": "Razer Viper", "kind": "mouse", "answers": false, "battery": null, "charging": null, "profile": null },
            { "id": "2", "name": "Lamp \"ñ\"", "kind": "keyboard", "answers": true, "battery": null, "charging": null, "profile": null },
        ] }));
    }

    #[test]
    fn lights_go_off_until_told_otherwise() {
        let lamp = || setting("effect", Kind::Effect { options: ["off", "static"].map(|value| EffectOpt { value, ..Default::default() }).to_vec(), keys: vec![] }, json!({ "effect": "static" }));
        let s = with("asleep", &[view("Lamp", "keyboard", vec![lamp(), setting("rate", options(&["1000"]), json!(0))])], |_| {});
        let (tx, rx) = channel();
        lock(&s.links).insert("k".into(), tx);
        let told = || rx.try_iter().map(|j| matches!(j, Job::Dark(true))).collect::<Vec<_>>();
        let s = Arc::new(s);
        assert_eq!(s.perform(&Action::Lights), ("Lights".into(), "Off".into(), false));
        assert_eq!((told(), &s.control()["asleep"]), (vec![true], &json!(true)));
        // The screen is locked and unlocked meanwhile.
        s.shade(|s| s.away = true);
        s.shade(|s| s.away = false);
        assert!(told().is_empty());
        // Neither another setting nor turning one off brings them back; choosing a light does.
        s.light_chosen("0", "rate", &json!(0));
        s.light_chosen("0", "effect", &json!({ "effect": "off" }));
        assert!(told().is_empty() && s.asleep());
        s.light_chosen("0", "effect", &json!({ "effect": "static" }));
        assert_eq!((told(), s.asleep()), (vec![false], false));
        let inside = |n| [0, 419, 420, 1379, 1380, 1439].map(|now| extras::within(n, now));
        assert_eq!((inside((1380, 420)), inside((420, 1380))), ([true, true, false, false, true, true], [false, false, true, true, false, false]));
        // At their time they go off once, and can be turned on.
        let night = |on: bool| {
            let now = extras::clock();
            let from = if on { now } else { now + 720 };
            lock(&s.store).config.ui.night = Some((from % 1440, (from + 600) % 1440));
            s.watch(0);
        };
        night(true);
        assert_eq!((told(), s.asleep()), (vec![true], true));
        assert_eq!(s.perform(&Action::Lights).1, "On");
        night(true);
        assert_eq!((told(), s.asleep()), (vec![false], false));
        s.perform(&Action::Lights);
        night(false);
        assert_eq!((told(), s.asleep()), (vec![true, false], false));
        // Without lights there is nothing to turn off.
        lock(&s.views).clear();
        assert!(s.perform(&Action::Lights).2 && !s.asleep());
    }

    #[test]
    fn a_line_for_each_device() {
        let profile = || setting("profile", options(&["Profile 1", "Profile 2"]), json!(1));
        let s = with("devices", &[view("Razer Huntsman", "keyboard", vec![]), view("Razer Viper", "mouse", vec![setting("battery", Kind::Info, json!("9 %")), profile()]), View { offline: true, ..view("Logitech G502", "mouse", vec![profile()]) }], |_| {});
        let all = s.lines(None);
        assert_eq!(all.iter().map(|s| (&*s.title, &*s.short, &*s.now, &*s.detail, s.low, s.away)).collect::<Vec<_>>(), [
            ("Razer Viper", "Viper", "Profile 2", "9 %", true, false),
            ("Logitech G502", "G502", "Not responding", "", false, true),
            ("Razer Huntsman", "Keyboard", "No profiles", "", false, false),
        ]);
        assert_eq!(labels(&all[0]), [("Profile 1", "1", false), ("Profile 2", "2", true)]);
        let mut one = all[0].clone();
        one.choose(0);
        assert_eq!((labels(&one), &*one.now), (vec![("Profile 1", "1", true), ("Profile 2", "2", false)], "Profile 1"));
        one.choose(9);
        assert_eq!(one.now, "Profile 1");
        assert!(with("none", &[], |_| {}).lines(None).is_empty());
        let failed = with("failed", &[View { error: Some("Communication error: x.".into()), ..view("Razer Viper", "mouse", vec![]) }], |_| {}).lines(None);
        assert_eq!(failed.iter().map(|s| (s.line, s.click.clone())).collect::<Vec<_>>(), [(Line::Notice, Some(Click::Retry)), (Line::Device, None)]);
    }

    #[test]
    fn a_saved_profile_called_as_a_number_is_not_taken_for_another() {
        let v = view("Mouse", "mouse", vec![setting("profile", options(&["Profile 1"]), json!(0))]);
        let saved = |name: &str| {
            let name = name.to_string();
            with(&format!("saved-{name}"), std::slice::from_ref(&v), |c| drop(c.devices.entry("0".into()).or_default().profiles.insert(name, Default::default()))).lines(None).remove(0)
        };
        assert_eq!(labels(&saved("Work")).iter().map(|l| l.1).collect::<Vec<_>>(), ["Work", "1"]);
        let same = saved("1");
        assert!(same.items.iter().all(|i| i.short.is_empty() && !i.group.is_empty()));
    }

    #[test]
    fn a_headset_chooses_its_equalizer() {
        let bands = |v| setting("eq", Kind::Bands { labels: vec!["1".into(), "2".into()], min: -6, max: 6 }, v);
        let s = |value| with("curves", &[view("PRO X", "headset", vec![bands(value), setting("preset", options(&["1", "Game"]), json!(null))])], |c| {
            let d = c.devices.entry("0".into()).or_default();
            d.curves.insert("Mine".into(), vec![3.0, -1.5]);
            d.curves.insert("Other device".into(), vec![1.0]);
        }).lines(None).remove(0);
        let mine = s(json!([3, -1.5]));
        assert_eq!((labels(&mine), &*mine.now), (vec![("Preset 1", "", false), ("Game", "", false), ("Flat", "", false), ("Mine", "", true)], "Mine"));
        let Click::Set { setting: "eq", value, .. } = &mine.items[3].click else { panic!() };
        assert_eq!(*value, json!([3, -1.5]));
        assert_eq!([&*s(json!([0, 0])).now, &*s(json!([1, 0])).now, &*s(json!(null)).now], ["Flat", "Custom", "Equalizer"]);
        // What is chosen in one list does not touch the other.
        let mut both = mine.clone();
        both.choose(1);
        assert_eq!((both.items[1].on, both.items[3].on, &*both.now), (true, true, "Game"));
    }

    #[test]
    fn the_lights_of_a_scene() {
        use crate::{actions::Light, device::EffectOpt};
        let o = |value, colors, exact| EffectOpt { value, colors, exact, speed: value != "solid", ..Default::default() };
        let effect = |options: &[EffectOpt], v| setting("effect", Kind::Effect { options: options.to_vec(), keys: vec![] }, v);
        let level = |id, max, step| setting(id, Kind::Range { min: 0.0, max, step, unit: "" }, json!(1));
        let look = |effect: &str, level| Light { name: "x".into(), effect: effect.into(), colors: vec!["#ff0000".into(), "#00ff00".into()], level };
        let all = [
            view("One", "mouse", vec![effect(&[o("static", 2, true), o("off", 0, false)], json!({"effect": "static", "speed": 3})), level("brightness", 255.0, 1.0)]),
            view("Two", "keyboard", vec![effect(&[o("solid", 1, false)], json!(null)), level("bright_screen", 9.0, 1.0)]),
            view("Dim", "headset", vec![level("light_level", 10.0, 5.0)]),
            view("Deck", "deck", vec![level("brightness", 100.0, 1.0)]),
        ];
        let views: BTreeMap<String, View> = all.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect();
        let on = extras::painted(&views, &look("static", Some(50)));
        assert_eq!(on["0"], [("effect", json!({"effect": "static", "colors": ["#ff0000", "#00ff00"], "speed": 3})), ("brightness", json!(128))]);
        assert_eq!(on["1"], [("effect", json!({"effect": "solid", "colors": ["#ff0000"]}))]);
        assert!(!on.contains_key("2"));
        let off = extras::painted(&views, &look("off", None));
        assert_eq!((off["0"].len(), &*off["2"]), (1, &[("light_level", json!(0))][..]));
        assert!(!off.contains_key("1") && !off.contains_key("3"));
        // It is in place once they all have it.
        let scene = Scene { lights: Some(look("static", Some(50))), ..Default::default() };
        let mut done = views.clone();
        assert!(!in_place(&scene, &done, None));
        for (id, orders) in &on {
            for (what, v) in orders {
                done.get_mut(id).unwrap().settings.iter_mut().find(|s| s.id == *what).unwrap().value = v.clone();
            }
        }
        assert!(in_place(&scene, &done, None));
    }

    #[test]
    fn audio_and_scenes() {
        let e = |id: &str, sound, calls| audio::Endpoint { id: id.into(), name: id.into(), sound, calls };
        let mut a = audio::Audio { outputs: vec![e("a", true, true), e("b", false, false)], inputs: vec![], calls: true, muted: Some(true), ..Default::default() };
        let named = |id: &str| Named { id: id.into(), name: id.into() };
        let scene = |name: &str, device: &str| Scene { name: name.into(), audio: vec![actions::Sound { input: false, role: Role::Both, device: named(device) }], ..Default::default() };
        let s = with("audio", &[], |c| c.scenes = vec![scene("Gone", "z"), scene("Night", "b"), scene("Day", "a")]);
        let look = |a: &audio::Audio| s.lines(Some(a)).iter().map(|s| (s.title.clone(), s.now.clone())).collect::<Vec<_>>();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(look(&a), [pair("Audio output", "a"), pair("Microphone", "Muted"), pair("Scenes", "Day")]);
        (a.outputs[0].calls, a.outputs[1].calls, a.muted) = (false, true, None);
        assert_eq!(look(&a), [pair("Audio output", "a"), pair("Output for calls", "b"), pair("Scenes", "")]);
        // Where the system does not tell them apart there is one line.
        a.calls = false;
        assert_eq!(look(&a).len(), 2);
    }

    #[test]
    fn a_scene_with_another_name_stays_in_its_key() {
        let keys = |name: &str| json!({"1": {"do": {"do": "scene", "name": name}, "text": "Dusk"}, "2": {"do": {"do": "scene", "name": "Day"}}, "3": {"color": "#ff0000"}});
        let dir = std::env::temp_dir().join(format!("allperipheral-scene-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = Service::new(Store::open(dir.join("config.json")).unwrap());
        {
            let c = &mut lock(&s.store).config;
            c.scenes = vec![Scene { name: "Night".into(), audio: vec![actions::Sound { input: false, role: Role::Both, device: Named { id: "a".into(), name: "a".into() } }], ..Default::default() }, Scene { name: "Day".into(), audio: vec![actions::Sound { input: true, role: Role::Both, device: Named { id: "b".into(), name: "b".into() } }], ..Default::default() }];
            let d = c.devices.entry("deck".into()).or_default();
            d.settings.insert(decks::KEYS.into(), keys("Night"));
            d.profiles.insert("Work".into(), std::iter::once((decks::KEYS.to_string(), keys("Night"))).collect());
        }
        let mut scenes = json!(lock(&s.store).config.scenes);
        scenes[0]["name"] = json!("Late");
        s.set_scenes(&scenes).unwrap();
        {
            let d = &lock(&s.store).config.devices["deck"];
            assert_eq!((&d.settings[decks::KEYS], &d.profiles["Work"][decks::KEYS]), (&keys("Late"), &keys("Late")));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
