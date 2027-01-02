// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! What the page offers across settings: undoing changes, the order of its cards, and all the lights at once.

use super::*;
use crate::{actions::{EFFECTS, Light}, audio, store::Card};

const STEPS: usize = 30;
pub(super) const MAX_CARDS: usize = 200;
/// Changes to the same setting closer than this count as one: a slider moved with the keyboard makes many.
const TOGETHER: Duration = Duration::from_secs(3);

/// What a change replaced.
pub(super) struct Past {
    what: String,
    id: String,
    before: Map<String, Value>,
    /// The onboard profile it was made in.
    slot: Option<String>,
    when: Instant,
    at: u64,
}

/// A change that can be undone, for the page.
#[derive(Serialize, Clone)]
pub struct Step {
    /// Label of the setting, or the name of a profile.
    what: String,
    /// Seconds since 1970.
    at: u64,
}

/// A light that was turned off, what it had and what was saved for it.
pub(super) struct Off {
    pub id: &'static str,
    pub was: Value,
    pub saved: Value,
}

pub(super) type Dark = BTreeMap<String, Vec<Off>>;

/// An effect in one color, at medium speed.
pub(super) fn plain(o: &EffectOpt, color: &str) -> Value {
    let mut v = json!({ "effect": o.value });
    if o.colors > 0 {
        v["colors"] = json!(vec![color; if o.exact { o.colors.into() } else { 1 }]);
    }
    if o.speed {
        v["speed"] = json!(2);
    }
    if o.direction {
        v["direction"] = json!(1);
    }
    v
}

/// Names other brands give to the same light.
fn same_light(value: &str, wanted: &str) -> bool {
    value == wanted
        || match wanted {
            "static" => matches!(value, "solid" | "fixed" | "steady" | "on"),
            "breathing" => matches!(value, "breath" | "breathe" | "pulse"),
            "spectrum" => matches!(value, "cycle" | "color_cycle" | "neon" | "rainbow"),
            "wave" => matches!(value, "rainbow_wave" | "color_wave" | "rainbow_horizontal"),
            _ => false,
        }
}

fn is_level(id: &str) -> bool {
    id == "brightness" || id.ends_with("_brightness") || matches!(id, "light_level" | "backlight_level") || id.strip_prefix("bright_").is_some_and(|r| !r.starts_with("screen") && !r.starts_with("battery"))
}

/// What a look asks of each device that has lights. Each light takes the next one of the colors. The same as `shine` in the page.
pub(super) fn painted(views: &BTreeMap<String, View>, look: &Light) -> BTreeMap<String, Vec<(&'static str, Value)>> {
    let mut colors = look.colors.iter().cycle();
    let mut all = BTreeMap::new();
    // The brightness of a deck is that of its screens, and the program of its maker may be using them.
    for (id, v) in views.iter().filter(|(_, v)| v.category != crate::decks::CATEGORY) {
        let mut orders = vec![];
        for s in &v.settings {
            let Kind::Effect { options, .. } = &s.kind else { continue };
            let find = |f: &dyn Fn(&&EffectOpt) -> bool| options.iter().find(f);
            let Some(o) = find(&|o| o.value == look.effect).or_else(|| find(&|o| same_light(o.value, &look.effect))) else { continue };
            let mut want = plain(o, "#ffffff");
            for c in want["colors"].as_array_mut().into_iter().flatten() {
                if let Some(next) = colors.next() {
                    *c = json!(next);
                }
            }
            for k in ["speed", "direction"] {
                if !want[k].is_null() && !s.value[k].is_null() {
                    want[k] = s.value[k].clone();
                }
            }
            orders.push((s.id, want));
        }
        // What has no way to turn off goes dark, and what does not have the effect stays as it is.
        let level = match look.effect.as_str() {
            "off" if orders.is_empty() => Some(0),
            _ if orders.is_empty() => None,
            _ => look.level,
        };
        if let Some(n) = level {
            orders.extend(v.settings.iter().filter(|s| is_level(s.id)).filter_map(|s| {
                let Kind::Range { min, max, step, .. } = s.kind else { return None };
                let n = min + ((max - min) * f64::from(n) / 100.0 / step).round() * step;
                Some((s.id, if n.fract() == 0.0 { json!(n as i64) } else { json!(n) }))
            }));
        }
        if !orders.is_empty() {
            all.insert(id.clone(), orders);
        }
    }
    all
}

/// The value that leaves a light setting off, if it can be told.
fn off(s: &Setting) -> Option<Value> {
    match &s.kind {
        Kind::Effect { options, .. } => options.iter().any(|o| o.value == "off").then(|| json!({ "effect": "off" })),
        _ => None,
    }
}

/// Whether its lights can be turned off for a while.
pub(super) fn dims(settings: &[Setting]) -> bool {
    settings.iter().any(|s| off(s).is_some() || (s.id == "brightness" && matches!(s.kind, Kind::Range { min: 0.0, .. })))
}

/// Whether that change is to a light, and does not turn it off.
pub(super) fn shines(settings: &[Setting], id: &str, value: &Value) -> bool {
    let effect = settings.iter().any(|s| s.id == id && matches!(s.kind, Kind::Effect { .. }));
    if effect { value["effect"] != "off" } else { is_level(id) && value.as_f64() != Some(0.0) }
}

impl Service {
    /// Keeps what a change replaced. What was never known cannot be brought back.
    pub(super) fn remember(&self, d: &dyn Driver, what: &str, id: &str, before: Map<String, Value>, now: &[Setting]) {
        let before: Map<_, _> = before.into_iter().filter(|(id, v)| !v.is_null() && value(now, id).is_none_or(|got| got.is_null() || got != *v)).collect();
        if before.is_empty() {
            return;
        }
        let at = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |t| t.as_secs());
        let past = Past { what: what.into(), id: id.into(), before, slot: slot(d, now), when: Instant::now(), at };
        let mut all = lock(&self.past);
        let list = all.entry(d.id()).or_default();
        match list.last_mut().filter(|p| !id.is_empty() && p.id == id && p.slot == past.slot && p.when.elapsed() < TOGETHER) {
            // The value before the first of them is the one that counts.
            Some(p) => (p.when, p.at) = (past.when, past.at),
            None => list.push(past),
        }
        if list.len() > STEPS {
            list.remove(0);
        }
    }

    pub(super) fn forget(&self, device: &str) {
        lock(&self.past).remove(device);
        lock(&self.misses).remove(device);
    }

    /// The last one first.
    pub(super) fn steps(&self, device: &str) -> Vec<Step> {
        lock(&self.past).get(device).into_iter().flatten().rev().map(|p| Step { what: p.what.clone(), at: p.at }).collect()
    }

    pub fn request_undo(&self, device: &str) -> Result<()> {
        self.send(device, |reply| Job::Undo { device: device.into(), reply })
    }

    pub(super) fn step_back(&self, d: &mut dyn Driver, l: &Link) -> Result<()> {
        let Some(past) = lock(&self.past).get_mut(&d.id()).and_then(Vec::pop) else { return invalid("there is nothing to undo") };
        let r = self.bring_back(d, l, &past);
        if r.is_err() {
            lock(&self.past).entry(d.id()).or_default().push(past);
        }
        r
    }

    fn bring_back(&self, d: &mut dyn Driver, l: &Link, past: &Past) -> Result<()> {
        let now = d.read()?;
        if slot(d, &now) != past.slot {
            return invalid("the device is now in another onboard profile");
        }
        // As the device declares them: what enables others goes first.
        let ids: Vec<&'static str> = now.iter().map(|s| s.id).collect();
        let hidden = past.before.keys().filter(|id| !ids.contains(&id.as_str()));
        for id in ids.iter().copied().filter(|id| past.before.contains_key(*id)).chain(hidden.map(String::as_str)) {
            let v = &past.before[id];
            self.put(d, l, id, &now.iter().find(|s| s.id == id).map_or_else(|| v.clone(), |s| nearest(&s.kind, v)))?;
        }
        Ok(())
    }

    /// Saves the order and size of the cards of a page or, without them, goes back to the usual one.
    pub fn set_layout(&self, page: &str, cards: Option<Vec<Card>>) -> Result<()> {
        check_layout(page, cards.as_deref().unwrap_or_default())?;
        self.alter(|c| {
            match cards {
                None => drop(c.layout.remove(page)),
                Some(_) if c.layout.len() >= MAX_CARDS && !c.layout.contains_key(page) => return invalid("unknown layout"),
                Some(cards) => drop(c.layout.insert(page.into(), cards)),
            }
            Ok(())
        })
    }

    pub fn layout(&self) -> BTreeMap<String, Vec<Card>> {
        lock(&self.store).config.layout.clone()
    }

    /// The same light on every device that has it. Returns the names of those that did not take it.
    pub fn set_lights(&self, effect: &str, color: &str, devices: &[String]) -> Result<Vec<String>> {
        if !EFFECTS.contains(&effect) {
            return invalid("unknown effect");
        }
        crate::device::color(&json!(color))?;
        let views = self.views();
        let lit: Vec<_> = views.iter().filter(|(id, v)| devices.contains(id) && v.settings.iter().any(|s| matches!(s.kind, Kind::Effect { .. }))).collect();
        if lit.is_empty() {
            return Err(Error::Busy("no connected device has lights that can be changed".into()));
        }
        Ok(thread::scope(|s| {
            let all: Vec<_> = lit.into_iter().map(|(id, v)| (v.name.clone(), s.spawn(move || self.light(id, v, effect, color)))).collect();
            all.into_iter().filter_map(|(name, t)| (!t.join().unwrap_or(false)).then_some(name)).collect()
        }))
    }

    /// The lights of a scene.
    pub(super) fn paint(&self, look: &Light) -> Result<()> {
        let views = self.views();
        let mut failed = None;
        thread::scope(|s| {
            let all: Vec<_> = painted(&views, look).into_iter().map(|(id, mut orders)| {
                if views[&id].settings.iter().any(|s| s.id == "light_control" && s.value == false) {
                    orders.insert(0, ("light_control", json!(true)));
                }
                s.spawn(move || orders.into_iter().try_for_each(|(what, v)| self.request_set(&id, what, v)))
            }).collect();
            for t in all {
                failed = failed.take().or(t.join().unwrap_or(Err(Error::Offline)).err());
            }
        });
        failed.map_or(Ok(()), Err)
    }

    fn light(&self, id: &str, v: &View, effect: &str, color: &str) -> bool {
        // The lights that obey the program only when told so.
        if v.settings.iter().any(|s| s.id == "light_control" && s.value == false) && self.request_set(id, "light_control", json!(true)).is_err() {
            return false;
        }
        let mut done = false;
        for s in &v.settings {
            let Kind::Effect { options, .. } = &s.kind else { continue };
            let Some(o) = options.iter().find(|o| same_light(o.value, effect)) else { continue };
            if self.request_set(id, s.id, plain(o, color)).is_err() {
                return false;
            }
            done = true;
        }
        done
    }

    /// Turns the lights off for a while. If the program ends meanwhile, what they had comes back when it starts again.
    pub(super) fn darken(&self, d: &mut dyn Driver) -> Result<Vec<Off>> {
        let now = d.read()?;
        let saved = self.saved(d).settings;
        let known = |s: &Setting| Some(s.value.clone()).filter(|v| !v.is_null()).or_else(|| saved.get(s.id).cloned());
        let mut lit: Vec<(&'static str, Value, Value)> = now.iter().filter(|s| !d.stored(s.id)).filter_map(|s| Some((s.id, known(s)?, off(s)?))).filter(|(_, was, off)| was["effect"] != off["effect"]).collect();
        if lit.is_empty() {
            lit = now.iter().filter(|s| s.id == "brightness" && !d.stored(s.id) && matches!(s.kind, Kind::Range { min: 0.0, .. })).filter_map(|s| Some((s.id, known(s)?, json!(0)))).filter(|(_, was, _)| was.as_f64() != Some(0.0)).collect();
        }
        if lit.is_empty() {
            return Ok(vec![]);
        }
        self.save(d, |s| {
            enter(s, d, &now);
            originals(s, d, &now);
            for (id, was, _) in &lit {
                // Another program may have put it there: it does not take the place of what was chosen.
                s.settings.entry(*id).or_insert_with(|| was.clone());
            }
        })?;
        let saved = self.saved(d).settings;
        Ok(lit.into_iter().filter(|(id, _, off)| d.write(id, off).is_ok()).map(|(id, was, _)| Off { id, was, saved: saved.get(id).cloned().unwrap_or_default() }).collect())
    }

    pub(super) fn dim(&self, on: bool) {
        lock(&self.links).values().for_each(|t| drop(t.send(Job::Dark(on))));
    }

    /// The default output or the microphone.
    pub fn set_audio(&self, v: &Value) -> Result<()> {
        let Some(input) = v["input"].as_bool() else { return invalid("expected true or false") };
        if let Some(id) = v["id"].as_str() {
            let role = serde_json::from_value(v["role"].clone()).or_else(|_| invalid("unknown audio device"))?;
            audio::choose(input, id, role)?;
        }
        if !v["volume"].is_null() {
            audio::set_volume(input, number(&v["volume"], 0.0, 100.0)?.round() as u8)?;
        }
        if let Some(on) = v["muted"].as_bool() {
            if input { audio::mute(on)? } else { audio::silence(on)? }
        }
        Ok(())
    }
}

/// The order and size of the cards of a page.
pub(super) fn check_layout(page: &str, cards: &[Card]) -> Result<()> {
    let ok = |s: &str| !s.is_empty() && s.len() <= 200 && !s.chars().any(char::is_control);
    if !ok(page) || cards.len() > MAX_CARDS || cards.iter().any(|c| !ok(&c.id) || !(1..=4).contains(&c.width) || c.at.iter().any(|(columns, (first, _))| !(1..=4).contains(columns) || first >= columns)) {
        return invalid("unknown layout");
    }
    Ok(())
}

/// When the keyboard or the mouse was last used and what time it is, in milliseconds that start over every 49 days.
#[cfg(windows)]
pub(super) fn input() -> Option<(u32, u32)> {
    use windows_sys::Win32::{System::SystemInformation::GetTickCount, UI::Input::KeyboardAndMouse::*};
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: it only fills the structure, which carries its size.
    unsafe { (GetLastInputInfo(&mut last) != 0).then(|| (last.dwTime, GetTickCount())) }
}

#[cfg(not(windows))]
pub(super) fn input() -> Option<(u32, u32)> {
    None
}

/// The last input if the computer has gone unused for that long since. `before` is what it gave the last time: without anything new, it stays however long it takes.
pub(super) fn unused(last: u32, now: u32, minutes: u8, before: Option<u32>) -> Option<u32> {
    let gone = now.wrapping_sub(last);
    // More than half a turn is an input that says it is after now.
    (before == Some(last) || (u32::from(minutes) * 60_000..=u32::MAX / 2).contains(&gone)).then_some(last)
}

/// Minutes since midnight, by the clock of the computer.
#[cfg(windows)]
pub(super) fn clock() -> u16 {
    let mut now = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    // SAFETY: it only fills the structure.
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut now) };
    now.wHour * 60 + now.wMinute
}

#[cfg(unix)]
pub(super) fn clock() -> u16 {
    // SAFETY: both only read and fill what they are given. A `tm` of zeros is midnight.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        (tm.tm_hour * 60 + tm.tm_min) as u16
    }
}

/// Whether it is between those two times, which can have midnight in between.
pub(super) fn within((from, to): (u16, u16), now: u16) -> bool {
    if from < to { (from..to).contains(&now) } else { now >= from || now < to }
}

/// Whether the screen is locked. `None` if the system does not say.
#[cfg(windows)]
pub(super) fn locked() -> Option<bool> {
    use windows_sys::Win32::System::RemoteDesktop::*;
    let (mut info, mut size) = (std::ptr::null_mut(), 0);
    // SAFETY: on success it gives a buffer with the structure asked for, freed right here.
    unsafe {
        if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut info, &mut size) == 0 {
            return None;
        }
        let all = &*(info as *const WTSINFOEXW);
        let flags = if all.Level == 1 { all.Data.WTSInfoExLevel1.SessionFlags } else { -1 };
        WTSFreeMemory(info as _);
        match flags as u32 {
            WTS_SESSIONSTATE_LOCK => Some(true),
            WTS_SESSIONSTATE_UNLOCK => Some(false),
            _ => None,
        }
    }
}

#[cfg(target_os = "linux")]
pub(super) fn locked() -> Option<bool> {
    use zbus::{Connection, Proxy, proxy::{Builder, CacheProperties}};
    // Asked every two seconds: the connection is kept while it lasts.
    static BUS: Mutex<Option<Connection>> = Mutex::new(None);
    let mut bus = lock(&BUS);
    zbus::block_on(async {
        let c = match bus.take().filter(|c| !c.is_closed()) {
            Some(c) => c,
            None => Connection::system().await.ok()?,
        };
        let c = bus.insert(c);
        // Changes are announced under the real path of the session, so nothing can be remembered under this one.
        let p: Proxy = Builder::new(c).destination("org.freedesktop.login1").path("/org/freedesktop/login1/session/auto").interface("org.freedesktop.login1.Session").cache_properties(CacheProperties::No).build().await.ok()?;
        p.get_property("LockedHint").await.ok()
    })
}

#[cfg(target_os = "macos")]
pub(super) fn locked() -> Option<bool> {
    use std::ffi::c_void;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGSessionCopyCurrentDictionary() -> *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDictionaryGetValue(dictionary: *const c_void, key: *const c_void) -> *const c_void;
        fn CFBooleanGetValue(value: *const c_void) -> u8;
        fn CFRelease(object: *const c_void);
    }
    let key = objc2_foundation::NSString::from_str("CGSSessionScreenIsLocked");
    // SAFETY: the dictionary is ours to release; an `NSString` is also a `CFString`; the value, when there is one, is a boolean.
    unsafe {
        let all = CGSessionCopyCurrentDictionary();
        if all.is_null() {
            return None;
        }
        let v = CFDictionaryGetValue(all, &*key as *const _ as *const c_void);
        let on = !v.is_null() && CFBooleanGetValue(v) != 0;
        CFRelease(all);
        Some(on)
    }
}
