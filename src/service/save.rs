// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The Save button: what was chosen is compared with what the device has, sent again where it differs, and written to disk.
//! What could not be saved stays in view until it is, or until its owner gives it up.

use super::*;

/// What an error says when the device took the order and has another value.
const STAYED: &str = " did not change";
pub(super) const MOVED: &str = "the device changed profile meanwhile";

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Cause {
    /// Off, asleep or out of range.
    Asleep,
    /// Another program has it.
    Busy,
    Permission,
    /// It failed halfway, or was unplugged.
    Cut,
    /// It has another value.
    Other,
    Refused,
    /// Not now: it may need another setting.
    Invalid,
    /// It belongs to another onboard profile.
    Profile,
    /// The device does not offer it at the moment.
    Gone,
    /// No room on the disk.
    Full,
    /// The system does not let the settings file be written.
    Locked,
    /// It could not be written for another reason.
    Disk,
}

impl Cause {
    /// The device cannot be talked to: nothing else will work either.
    fn whole(self) -> bool {
        matches!(self, Cause::Asleep | Cause::Busy | Cause::Permission | Cause::Cut)
    }
}

/// Something chosen that is not saved.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Miss {
    pub id: String,
    label: String,
    pub why: Cause,
    /// The error as it came.
    text: String,
    /// What was asked for, if it is a single value.
    want: Option<Value>,
    /// Which keys, on a setting with several.
    keys: Vec<u8>,
    /// It is in the settings file: only the device lacks it.
    kept: bool,
    #[serde(skip)]
    value: Value,
    /// The onboard profile it was chosen in.
    #[serde(skip)]
    slot: Option<String>,
}

/// How a save ended. What failed is in the view of the device.
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Report {
    device: String,
    /// Settings chosen that the device has, those among them that live in its memory, and those it does not let us check.
    saved: usize,
    memory: usize,
    unseen: Vec<String>,
    /// Saved, but the device only takes them with another setting on: their labels and what it said.
    waiting: Vec<(String, String)>,
}

/// Something that `attempt` could not leave as asked.
pub(super) struct Missed {
    pub id: &'static str,
    pub error: Error,
}

fn same(a: &Missed, id: &str) -> bool {
    a.id == id
}

pub(super) fn stayed(label: &str) -> Error {
    Error::Rejected(format!("{label}{STAYED}"))
}

fn disk(text: &str) -> Cause {
    use std::io::ErrorKind::*;
    match unusable::code(text).map(|n| std::io::Error::from_raw_os_error(n).kind()) {
        Some(StorageFull | QuotaExceeded | FileTooLarge) => Cause::Full,
        Some(PermissionDenied | ReadOnlyFilesystem) => Cause::Locked,
        _ => Cause::Disk,
    }
}

fn cause(e: &Error) -> Cause {
    match e {
        Error::Offline => Cause::Asleep,
        Error::Invalid(_) => Cause::Invalid,
        Error::Rejected(t) if t.ends_with(STAYED) => Cause::Other,
        Error::Rejected(t) if t == MOVED => Cause::Profile,
        Error::Rejected(_) | Error::Busy(_) => Cause::Refused,
        Error::Io(t) => match (t.strip_prefix("could not save: "), unusable::why(e)) {
            (Some(t), _) => disk(t),
            (None, Some(unusable::Why::Busy)) => Cause::Busy,
            (None, Some(unusable::Why::Permission)) => Cause::Permission,
            _ => Cause::Cut,
        },
    }
}

/// `matches`, allowing for a device that rounds: less than a step of its range, or a shade nobody can tell apart.
pub(super) fn near(kind: &Kind, want: &Value, got: &Value) -> bool {
    agree(want, got, if let Kind::Range { step, .. } = kind { step * 0.99 } else { 0.0 }, 8)
}

/// Settings that are written key by key.
fn by_key(kind: &Kind) -> Option<&[Key]> {
    match kind {
        Kind::KeyMap { keys, .. } | Kind::KeyTravel { keys, .. } | Kind::Deck { keys, .. } => Some(keys),
        _ => None,
    }
}

fn find<'a>(now: &'a [Setting], id: &str) -> Option<&'a Setting> {
    now.iter().find(|s| s.id == id && !matches!(s.kind, Kind::Info))
}

/// Brings the device to the given values, in the order it declares them, and gives back what it did not take.
/// What already matches is not written. An error ends it: the device does not answer, or is in another onboard profile.
pub(super) fn attempt(d: &mut dyn Driver, now: &mut Vec<Setting>, want: &Map<String, Value>, missed: &mut Vec<Missed>) -> Result<()> {
    let mut done = vec![];
    // A change can bring in new settings, so what comes next is looked up each time.
    while let Some(id) = now.iter().map(|s| s.id).find(|id| !done.contains(id) && !d.reloads(id)) {
        done.push(id);
        let (Some(v), Some(s)) = (want.get(id), find(now, id)) else { continue };
        let close = &nearest(&s.kind, v);
        if [v, close].into_iter().any(|v| matches(&d.fit(id, v), &s.value)) {
            continue;
        }
        if let Err(error) = change(d, now, id, close).map(|n| *now = n) {
            missed.push(Missed { id, error: error.clone() });
            // A setting the device does not accept right now does not stop the rest from being applied.
            if !matches!(error, Error::Invalid(_)) {
                go_on(d, now, &error)?;
            }
        }
    }
    Ok(())
}

impl Service {
    /// Writes the settings file and remembers whether it could.
    pub(super) fn write_file(&self, store: &Store) -> Result<()> {
        let r = store.save().map_err(|e| Error::Io(format!("could not save: {e}")));
        *lock(&self.disk) = r.as_ref().err().map(cause);
        r
    }

    /// Why the settings file could not be written the last time, if it could not.
    pub fn disk(&self) -> Option<Cause> {
        *lock(&self.disk)
    }

    pub(super) fn missed(&self, device: &str) -> Vec<Miss> {
        lock(&self.misses).get(device).cloned().unwrap_or_default()
    }

    /// `apply`, keeping in view what the device refused. What does not answer is tried again by itself.
    pub(super) fn applied(&self, d: &mut dyn Driver, mut now: Vec<Setting>, want: &Map<String, Value>) -> Result<Vec<Setting>> {
        let mut missed = vec![];
        let r = attempt(d, &mut now, want, &mut missed);
        self.note(d, &now, want, &missed, r.is_ok());
        for m in missed.iter().filter(|m| matches!(m.error, Error::Rejected(_))) {
            self.miss(d, &now, m.id, &want[m.id], &m.error);
        }
        r?;
        outcome(missed, now)
    }

    /// Takes out of view what has been put right. `whole`: the device answered until the end.
    fn note(&self, d: &dyn Driver, now: &[Setting], want: &Map<String, Value>, missed: &[Missed], whole: bool) {
        if let Some(list) = lock(&self.misses).get_mut(&d.id()) {
            list.retain(|m| {
                let there = find(now, &m.id).is_some_and(|s| if s.value.is_null() { whole && !missed.iter().any(|x| same(x, &m.id)) } else { near(&s.kind, &m.value, &s.value) });
                !(whole && m.kept && m.why.whole() || there && want.get(&m.id).is_some_and(|w| matches(&m.value, w)))
            });
        }
    }

    /// Keeps in view something that was not saved.
    pub(super) fn miss(&self, d: &dyn Driver, now: &[Setting], id: &str, v: &Value, e: &Error) {
        let Some(s) = find(now, id) else { return };
        let mut value = v.clone();
        if let (Some(_), Value::Object(all), Value::Object(got)) = (by_key(&s.kind), &mut value, &s.value)
            && all.iter().any(|(k, v)| !got.get(k).is_some_and(|g| matches(v, g)))
        {
            all.retain(|k, v| !got.get(k).is_some_and(|g| matches(v, g)));
        }
        let kept = self.saved(d).settings.get(id).is_some_and(|w| matches(&value, w));
        let own = d.per_profile(id) && !d.reloads(id);
        let slot = slot(d, now).filter(|_| own);
        let mut all = lock(&self.misses);
        let list = all.entry(d.id()).or_default();
        if let Some(at) = list.iter().position(|m| m.id == id && m.slot == slot) {
            // What was chosen later and is not saved anywhere else.
            if kept && !list[at].kept && !matches(&list[at].value, &value) {
                return;
            }
            let old = list.remove(at);
            if by_key(&s.kind).is_some() && !old.kept && !kept {
                let new = std::mem::replace(&mut value, old.value);
                merge(&mut value, &new);
            }
        }
        let keys = match (by_key(&s.kind), &value) {
            (Some(keys), Value::Object(all)) => keys.iter().map(|k| k.id).filter(|id| all.contains_key(&id.to_string())).collect(),
            _ => vec![],
        };
        let want = Some(value.clone()).filter(|v| !v.is_object() && !v.is_array());
        list.push(Miss { id: id.into(), label: s.label.clone(), why: cause(e), text: e.to_string(), want, keys, kept, value, slot });
    }

    /// That was saved, whatever had been asked for before.
    pub(super) fn put_right(&self, d: &dyn Driver, now: &[Setting], id: &str, v: &Value) {
        let slot = slot(d, now);
        let keyed = find(now, id).is_some_and(|s| by_key(&s.kind).is_some());
        if let Some(list) = lock(&self.misses).get_mut(&d.id()) {
            list.retain_mut(|m| {
                if m.id != id || (m.slot.is_some() && m.slot != slot) {
                    return true;
                }
                if let (true, Value::Object(left), Value::Object(done)) = (keyed, &mut m.value, v) {
                    left.retain(|k, _| !done.contains_key(k));
                    m.keys.retain(|k| left.contains_key(&k.to_string()));
                    return !left.is_empty();
                }
                false
            });
        }
    }

    pub fn request_save(&self, device: &str) -> Result<Report> {
        self.send(device, |reply| Job::Save { device: device.into(), reply })
    }

    /// What failed is given up: the device stays as it is, and that is what will be applied from now on.
    pub fn give_up(&self, device: &str) -> Result<()> {
        let now = lock(&self.views).get(device).map(|v| v.settings.clone()).unwrap_or_default();
        let list = self.missed(device);
        self.alter(|c| {
            let Some(saved) = c.devices.get_mut(device) else { return Ok(()) };
            for m in list.iter().filter(|m| m.kept && matches!(m.why, Cause::Other | Cause::Refused)) {
                let got = find(&now, &m.id).map(|s| &s.value).filter(|v| !v.is_null());
                match (saved.settings.get_mut(&m.id), &m.value, got) {
                    (Some(Value::Object(all)), Value::Object(bad), Some(Value::Object(got))) if !m.keys.is_empty() => {
                        for k in bad.keys() {
                            match got.get(k) {
                                Some(v) => drop(all.insert(k.clone(), v.clone())),
                                None => drop(all.remove(k)),
                            }
                        }
                    }
                    (Some(v), _, Some(got)) => *v = got.clone(),
                    _ => drop(saved.settings.remove(&m.id)),
                }
            }
            Ok(())
        })?;
        lock(&self.misses).remove(device);
        // The device answers: its error was only that refusal.
        if let Some(v) = lock(&self.views).get_mut(device).filter(|v| !v.offline && !v.broken) {
            v.error.take_if(|e| list.iter().any(|m| m.text == *e));
        }
        Ok(())
    }

    /// Everything chosen that the device does not have yet, when it stops answering.
    fn unreachable(&self, d: &dyn Driver, l: &Link, now: &[Setting], all: bool, e: Error) {
        for (id, v) in self.saved(d).settings {
            let behind = |s: &Setting| all || s.value.is_null() || !near(&s.kind, &v, &s.value);
            if !d.reloads(&id) && find(now, &id).is_some_and(behind) {
                self.miss(d, now, &id, &v, &e);
            }
        }
        if let Some(list) = lock(&self.misses).get_mut(&d.id()) {
            list.iter_mut().filter(|m| !m.kept).for_each(|m| (m.why, m.text) = (cause(&e), e.to_string()));
        }
        self.publish(d, l, Err(e));
    }

    pub(super) fn save_all(&self, d: &mut dyn Driver, l: &Link) -> Report {
        let report = Report { device: d.id(), ..Default::default() };
        let last = lock(&self.views).get(&d.id()).map(|v| v.settings.clone()).unwrap_or_default();
        let mut now = match d.read() {
            Ok(now) => now,
            Err(e) => {
                self.unreachable(d, l, &last, true, e);
                self.rewrite();
                return report;
            }
        };
        if let Err(e) = self.choose_again(d, l, &mut now) {
            self.unreachable(d, l, &now, false, e);
            self.rewrite();
            return report;
        }
        let report = self.verify(d, l, now, report);
        self.rewrite();
        report
    }

    /// What was chosen and did not get into the settings file, as if it was chosen now. An error: the device stopped answering.
    fn choose_again(&self, d: &mut dyn Driver, l: &Link, now: &mut Vec<Setting>) -> Result<()> {
        let mut list = self.missed(&d.id());
        let place = |m: &Miss| now.iter().position(|s| s.id == m.id);
        // As the device declares them: what enables others goes first.
        list.sort_by_key(place);
        for m in list {
            let why = if m.slot.is_some() && m.slot != slot(d, now) {
                Cause::Profile
            } else if find(now, &m.id).is_none() {
                Cause::Gone
            } else if m.kept {
                continue;
            } else {
                match self.set(d, l, &m.id, &m.value) {
                    Err(e) if cause(&e).whole() => return Err(e),
                    _ => *now = d.read()?,
                }
                continue;
            };
            if let Some(list) = lock(&self.misses).get_mut(&d.id()) {
                list.iter_mut().filter(|x| x.id == m.id && x.slot == m.slot).for_each(|x| x.why = why);
            }
        }
        Ok(())
    }

    fn verify(&self, d: &mut dyn Driver, l: &Link, mut now: Vec<Setting>, mut report: Report) -> Report {
        // The original state is saved to disk before touching anything: without room for it, nothing is sent.
        let ready = self.save(d, |s| {
            enter(s, d, &now);
            originals(s, d, &now);
        });
        if ready.is_err() {
            self.publish(d, l, Ok(now));
            return report;
        }
        let mut want = self.saved(d).settings;
        // What the device took and the disk did not: the older value of the file must not replace it.
        for m in self.missed(&d.id()).iter().filter(|m| !m.kept) {
            if find(&now, &m.id).is_some_and(|s| !s.value.is_null() && near(&s.kind, &m.value, &s.value)) {
                want.remove(&m.id);
            }
        }
        let mut missed = vec![];
        let mut r = attempt(d, &mut now, &want, &mut missed);
        let moved = |d: &dyn Driver, now: &[Setting], missed: &[Missed]| -> Map<String, Value> {
            let off = |id: &str, v: &Value| !d.reloads(id) && !missed.iter().any(|m| same(m, id)) && find(now, id).is_some_and(|s| !s.value.is_null() && !near(&s.kind, &nearest(&s.kind, v), &s.value));
            want.iter().filter(|(id, v)| off(id, v)).map(|(id, v)| (id.clone(), v.clone())).collect()
        };
        // One that goes later can move one that was right.
        let again = moved(d, &now, &missed);
        if r.is_ok() && !again.is_empty() {
            r = attempt(d, &mut now, &again, &mut missed);
        }
        if r.is_ok() {
            let left = moved(d, &now, &missed);
            missed.extend(now.iter().filter(|s| left.contains_key(s.id)).map(|s| Missed { id: s.id, error: stayed(&s.label) }));
        }
        self.note(d, &now, &want, &missed, r.is_ok());
        for m in &missed {
            let label = || find(&now, m.id).map_or_else(|| m.id.into(), |s| s.label.clone());
            match &m.error {
                Error::Invalid(_) => report.waiting.push((label(), m.error.to_string())),
                e => self.miss(d, &now, m.id, &want[m.id], e),
            }
        }
        if let Err(e) = r {
            if cause(&e).whole() {
                self.unreachable(d, l, &now, false, e);
                return report;
            }
            // Its own button put another onboard profile in use.
            let meant = Error::Rejected(MOVED.into());
            now.iter().filter(|s| want.get(s.id).is_some_and(|v| !near(&s.kind, v, &s.value))).for_each(|s| self.miss(d, &now, s.id, &want[s.id], &meant));
        }
        let good: Vec<&Setting> = now.iter().filter(|s| want.contains_key(s.id) && find(&now, s.id).is_some() && !d.reloads(s.id) && !missed.iter().any(|m| same(m, s.id))).collect();
        report.saved = good.len();
        report.memory = good.iter().filter(|s| d.stored(s.id)).count();
        report.unseen = good.iter().filter(|s| s.value.is_null()).map(|s| s.label.clone()).collect();
        self.publish(d, l, Ok(now));
        report
    }

    /// Writes the settings file even if nothing changed: it may be missing, or have failed before.
    fn rewrite(&self) {
        let _ = self.write_file(&lock(&self.store));
    }
}

/// The last thing a device refused, or how it ends up. What it does not accept right now is not a refusal.
pub(super) fn outcome(missed: Vec<Missed>, now: Vec<Setting>) -> Result<Vec<Setting>> {
    missed.into_iter().rev().map(|m| m.error).find(|e| !matches!(e, Error::Invalid(_))).map_or(Ok(now), Err)
}

#[cfg(test)]
mod tests;
