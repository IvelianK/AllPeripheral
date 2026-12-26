// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! What the shortcuts, the scenes and the icon do, and what the program tells without being asked.

use super::*;
use crate::{actions::{self, Action, Combo, Named, Role, Scene, Shortcut, Step, To}, audio, hotkeys, tray, updates::{self, Update}, web::text};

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
    Open(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub on: bool,
    pub click: Click,
}

/// A line of the menu of the icon: with items it unfolds, with a click it does it.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Section {
    pub title: String,
    /// What is in use.
    pub now: String,
    /// Battery.
    pub detail: String,
    pub low: bool,
    pub items: Vec<Item>,
    pub click: Option<Click>,
}

#[derive(Default)]
pub(super) struct Control {
    listener: Mutex<Option<Listener>>,
    keys: Mutex<Option<hotkeys::Runner>>,
    status: Mutex<hotkeys::Shared>,
    /// Whether the page is waiting for a key, and which wait it is.
    pause: Mutex<(bool, u32)>,
    /// The last profile asked of each device, since two can be the same, and whether it failed.
    last: Mutex<HashMap<String, (To, bool)>>,
    muted: Mutex<Option<bool>>,
    /// Devices already warned about.
    low: Mutex<BTreeSet<String>>,
    /// Which search for new versions counts: the others are over.
    search: Mutex<u32>,
    update: Mutex<Option<std::result::Result<Option<Update>, String>>>,
    pub(super) queue: Mutex<Option<Sender<Vec<Action>>>>,
}

/// Percentage and whether it is charging, of the part with the least.
fn battery(v: &View) -> Option<(u8, bool)> {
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

impl Service {
    fn t(&self, key: &str) -> String {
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

    pub fn listen(&self, f: Listener) {
        *lock(&self.control.listener) = Some(f);
    }

    fn tell(&self, n: Note) {
        if let Some(f) = &*lock(&self.control.listener) {
            f(n);
        }
    }

    /// Starts the shortcuts, the thread that carries them out and the one that watches battery, microphone and versions.
    pub(super) fn begin(self: &Arc<Self>) {
        let (tx, rx) = channel::<Vec<Action>>();
        *lock(&self.control.queue) = Some(tx);
        self.rearm();
        let me = self.clone();
        thread::spawn(move || {
            while let Ok(all) = rx.recv() {
                me.carry_out(&all);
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

    /// Does what was asked in another thread, in order.
    pub fn act(&self, all: Vec<Action>) {
        if let Some(q) = &*lock(&self.control.queue) {
            let _ = q.send(all);
        }
    }

    fn carry_out(&self, all: &[Action]) {
        let done: Vec<_> = all.iter().map(|a| self.perform(a)).collect();
        let bad = done.iter().any(|d| d.2);
        let (title, text) = match done.as_slice() {
            [(title, text, _)] => (title.clone(), text.clone()),
            _ => ("AllPeripheral".into(), done.iter().map(|(title, text, _)| format!("{title}: {text}")).collect::<Vec<_>>().join("\n")),
        };
        if self.ui().sign || bad {
            self.tell(Note::Sign { title, text, bad });
        }
        self.see_microphone();
    }

    /// What it is about, what happened and whether it went wrong.
    pub fn perform(&self, a: &Action) -> (String, String, bool) {
        let (title, r) = match a {
            Action::Profile { device, to } => {
                let name = lock(&self.views).get(&device.id).map_or_else(|| device.name.clone(), |v| v.name.clone());
                (name, self.change_profile(&device.id, to))
            }
            Action::Audio { input, role, step, devices } => (self.side(*input, *role), self.change_audio(*input, *role, *step, devices)),
            Action::Scene { name } => (self.t("Scene"), self.change_scene(name).map(|()| name.clone())),
            Action::Mute => (self.t("Microphone"), self.change_mute().map(|on| self.t(if on { "Muted" } else { "Active" }))),
        };
        match r {
            Ok(text) => (title, text, false),
            Err(e) => (title, self.explain(&e), true),
        }
    }

    /// Runs one from the page, which wants to know how it went.
    pub fn try_out(&self, v: &Value) -> Result<()> {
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
    fn option(&self, label: &str) -> String {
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
    fn change_scene(&self, name: &str) -> Result<()> {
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
            let now = audio::read()?;
            for s in &scene.audio {
                if let Some(e) = now.find(s.input, &s.device) {
                    failed = failed.or(audio::choose(s.input, &e.id, s.role).err());
                }
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// Returns whether it ends up muted.
    fn change_mute(&self) -> Result<bool> {
        let on = !audio::muted()?.ok_or_else(|| Error::Busy("there is no microphone that can be muted".into()))?;
        audio::mute(on)?;
        Ok(on)
    }

    fn see_microphone(&self) {
        let now = audio::muted().unwrap_or(None);
        let before = std::mem::replace(&mut *lock(&self.control.muted), now);
        if now != before {
            self.tell(Note::State);
        }
    }

    pub fn muted(&self) -> bool {
        *lock(&self.control.muted) == Some(true)
    }

    fn watch(&self, i: u32) {
        // Only for whoever uses it. On Linux each look starts a program.
        let used = self.muted() || lock(&self.store).config.shortcuts.iter().any(|s| s.action == Action::Mute);
        if used && (!cfg!(target_os = "linux") || i.is_multiple_of(5)) {
            self.see_microphone();
        }
        let limit = self.ui().battery;
        if limit == 0 {
            return;
        }
        // Every ten minutes, and only what has a battery.
        if i % 300 == 299 {
            let links: BTreeSet<String> = lock(&self.views).values().filter(|v| battery(v).is_some()).map(|v| v.link.clone()).collect();
            lock(&self.links).iter().filter(|(l, _)| links.contains(*l)).for_each(|(_, t)| drop(t.send(Job::Refresh)));
        }
        for (name, level) in self.newly_low(limit) {
            self.tell(Note::Notice { title: name, text: self.tf("Battery at {} %", level), url: None });
        }
    }

    /// Those that have just gone down to the limit. They count again once charged a little above it.
    fn newly_low(&self, limit: u8) -> Vec<(String, u8)> {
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
        if list.is_empty() || lock(&self.control.pause).0 {
            return;
        }
        let mut all: BTreeMap<Combo, Vec<String>> = BTreeMap::new();
        for s in &list {
            all.entry(s.keys).or_default().push(self.describe(&s.action));
        }
        let queue = lock(&self.control.queue).clone();
        let press = Box::new(move |c: Combo| {
            if let Some(q) = &queue {
                let _ = q.send(list.iter().filter(|s| s.keys == c).map(|s| s.action.clone()).collect());
            }
        });
        *keys = Some(hotkeys::Runner::start(all.into_iter().map(|(c, what)| (c, what.join(", "))).collect(), press, status));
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

    /// A shortcut to a scene follows its new name if only that changed.
    pub fn set_scenes(&self, v: &Value) -> Result<()> {
        let new: Vec<Scene> = actions::scenes(v)?;
        self.alter(|c| {
            if new.len() == c.scenes.len() {
                for (old, new) in c.scenes.iter().zip(&new).filter(|(o, n)| o.name != n.name && o.profiles == n.profiles && o.audio == n.audio) {
                    for s in &mut c.shortcuts {
                        if let Action::Scene { name } = &mut s.action
                            && *name == old.name
                        {
                            *name = new.name.clone();
                        }
                    }
                }
            }
            c.scenes = new;
            Ok(())
        })?;
        self.rearm();
        Ok(())
    }

    /// Saves or, without gains, deletes an equalizer curve of a device.
    pub fn set_curve(&self, device: &str, name: &str, gains: Option<Vec<f64>>) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return invalid("the name must have between 1 and 60 characters");
        }
        if gains.as_ref().is_some_and(|g| g.is_empty() || g.len() > 64) {
            return invalid("the curve does not fit the device");
        }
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
        })
    }

    /// The lines of the panel or menu of the icon.
    pub fn sections(&self) -> Vec<Section> {
        let mut out = vec![];
        if let Some(u) = self.update() {
            out.push(Section { title: self.tf("AllPeripheral {} is available", &u.version), click: Some(Click::Open(u.url)), ..Default::default() });
        }
        let scenes = lock(&self.store).config.scenes.clone();
        if !scenes.is_empty() {
            let items = scenes.into_iter().map(|s| Item { label: s.name.clone(), on: false, click: Click::Act(Action::Scene { name: s.name }) }).collect();
            out.push(Section { title: self.t("Scenes"), items, ..Default::default() });
        }
        let limit = self.ui().battery.max(15);
        for (id, v) in self.views() {
            let mut list = profiles(&v);
            if !v.profiles.is_empty() {
                list.extend(onboard(&v));
            }
            let device = Named { id, name: v.name.clone() };
            let items: Vec<Item> = list.into_iter().map(|(to, label, on)| {
                let label = if matches!(to, To::Saved(_)) { label } else { self.option(&label) };
                Item { label, on, click: Click::Act(Action::Profile { device: device.clone(), to }) }
            }).collect();
            let level = battery(&v);
            let now = if v.offline { self.t("Not responding") } else { items.iter().find(|i| i.on).map_or_else(|| if items.is_empty() { self.t("No profiles") } else { String::new() }, |i| i.label.clone()) };
            out.push(Section { now, detail: level.map_or_else(String::new, |(n, _)| format!("{n} %")), low: level.is_some_and(|(n, charging)| n <= limit && !charging), title: v.name, items, click: None });
        }
        if let Ok(a) = audio::read() {
            for input in [false, true] {
                for role in if a.calls { &[Role::Sound, Role::Calls][..] } else { &[Role::Both] } {
                    let items: Vec<Item> = a.side(input).iter().map(|e| {
                        let device = Named { id: e.id.clone(), name: e.name.clone() };
                        Item { label: e.name.clone(), on: e.has(*role), click: Click::Act(Action::Audio { input, role: *role, step: Step::Next, devices: vec![device] }) }
                    }).collect();
                    if !items.is_empty() {
                        out.push(Section { title: self.side(input, *role), now: items.iter().find(|i| i.on).map_or_else(String::new, |i| i.label.clone()), items, ..Default::default() });
                    }
                }
            }
            if let Some(m) = a.muted {
                out.push(Section { title: self.t("Microphone"), now: self.t(if m { "Muted" } else { "Active" }), low: m, click: Some(Click::Act(Action::Mute)), ..Default::default() });
            }
        }
        out
    }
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
