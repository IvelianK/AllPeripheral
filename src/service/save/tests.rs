// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::service::tests::{served, service};
use Cause::*;

/// A mouse whose every failure can be chosen.
#[derive(Default)]
struct Shaky {
    have: BTreeMap<&'static str, Value>,
    writes: Vec<&'static str>,
    /// Refused, and taken without doing anything.
    refused: Vec<&'static str>,
    stuck: Vec<&'static str>,
    off: bool,
    /// It goes to sleep after this one.
    sleeps: Option<&'static str>,
}

fn shaky() -> Shaky {
    Shaky { have: [("dpi", json!(800)), ("rate", json!(1)), ("light", json!({"effect": "static", "colors": ["#ffffff"]})), ("tone", Value::Null), ("keys", json!({"1": {"n": "a"}, "2": {"n": "b"}, "3": {"n": "c"}})), ("extra", json!(false)), ("needs", json!(1))].into(), ..Default::default() }
}

impl Driver for Shaky {
    fn id(&self) -> String {
        "shaky".into()
    }
    fn name(&self) -> String {
        "Shaky".into()
    }
    fn category(&self) -> &'static str {
        "mouse"
    }
    fn read(&mut self) -> Result<Vec<Setting>> {
        if self.off {
            return Err(Error::Offline);
        }
        let range = |step| Kind::Range { min: 0.0, max: 9000.0, step, unit: "" };
        let s = |id, label: &str, kind| Setting { id, group: "", label: label.into(), kind, value: self.have[id].clone(), help: "" };
        let keys = [(1, "A"), (2, "B"), (3, "C")].map(|(id, l)| Key::new(id, l, 0u8, 0.0, 1.0)).to_vec();
        Ok(vec![s("extra", "Extra", Kind::Toggle), s("dpi", "DPI", range(50.0)), s("rate", "Rate", range(1.0)), s("light", "Light", Kind::Effect { options: vec![], keys: vec![] }), s("tone", "Tone", range(1.0)), s("keys", "Keys", Kind::KeyMap { keys, actions: vec![], layers: vec![], combo: "" }), s("needs", "Needs", range(1.0))])
    }
    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        let (&id, had) = self.have.get_key_value(id).unwrap();
        if self.off {
            return Err(Error::Offline);
        }
        if self.refused.contains(&id) {
            return Err(Error::Rejected("code 3".into()));
        }
        if id == "needs" && self.have["extra"] == false {
            return invalid("turn on Extra first");
        }
        self.writes.push(id);
        let new = match id {
            // Its sensor goes in steps of 40, and its colors have five bits.
            "dpi" => json!(v.as_u64().unwrap() / 40 * 40),
            "light" => json!({"effect": "static", "colors": [hex(&color(&v["colors"][0]).unwrap().map(|c| c & 0xf8))]}),
            "keys" => { let mut all = had.clone(); merge(&mut all, v); all }
            "tone" => Value::Null,
            _ => v.clone(),
        };
        if !self.stuck.contains(&id) {
            self.have.insert(id, new);
        }
        self.off = self.sleeps == Some(id);
        Ok(())
    }
    fn stored(&self, id: &str) -> bool {
        id == "keys"
    }
}

fn l() -> Link {
    Link { key: "k".into(), open: |_, _, _| Err(Error::Offline) }
}

fn missed(s: &Service) -> Vec<(String, Cause)> {
    s.missed("shaky").into_iter().map(|m| (m.id, m.why)).collect()
}

fn of(all: &[(&str, Cause)]) -> Vec<(String, Cause)> {
    all.iter().map(|(id, why)| (id.to_string(), *why)).collect()
}

fn on_disk(dir: &std::path::Path) -> Map<String, Value> {
    Store::open(dir.join("config.json")).unwrap().config.devices.remove("shaky").unwrap_or_default().settings
}

#[test]
fn all_saved_is_said_without_writing_again_what_is_there() {
    let (s, dir) = service("save-all");
    let mut d = shaky();
    assert_eq!(s.save_all(&mut d, &l()), Report { device: "shaky".into(), ..Default::default() });
    // Rounded by the device: it is not a failure.
    for (id, v) in [("dpi", json!(1650)), ("light", json!({"effect": "static", "colors": ["#ff8203"]})), ("tone", json!(3)), ("keys", json!({"1": {"n": "x"}}))] {
        s.set(&mut d, &l(), id, &v).unwrap();
    }
    assert_eq!(d.have["light"]["colors"][0], "#f88000");
    d.writes.clear();
    std::fs::remove_file(dir.join("config.json")).unwrap();
    let r = s.save_all(&mut d, &l());
    assert_eq!((r.saved, r.memory, r.unseen, r.waiting), (4, 1, vec!["Tone".to_string()], vec![]));
    // What cannot be read goes again; the rest is right.
    assert_eq!((d.writes.as_slice(), missed(&s)), (&["tone"][..], vec![]));
    assert_eq!(on_disk(&dir)["dpi"], 1640);
    // It lost everything without saying so.
    d.have = shaky().have;
    s.save_all(&mut d, &l());
    assert_eq!((&d.have["dpi"], &d.have["keys"]["1"]["n"], missed(&s)), (&json!(1640), &json!("x"), vec![]));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_the_device_does_not_take_stays_in_view_until_it_does() {
    let (s, dir) = service("save-refused");
    let mut d = shaky();
    (d.refused, d.stuck) = (vec!["dpi"], vec!["rate"]);
    s.set(&mut d, &l(), "extra", &json!(true)).unwrap();
    assert!(s.set(&mut d, &l(), "dpi", &json!(1600)).is_err() && s.set(&mut d, &l(), "rate", &json!(4)).is_err());
    assert_eq!(missed(&s), of(&[("dpi", Refused), ("rate", Other)]));
    // Reading or reconnecting does not hide it.
    let now = d.read();
    s.publish(&d, &l(), now);
    s.restore(&mut d, &l());
    let v = &s.views()["shaky"];
    assert_eq!((v.error.as_ref(), v.missed.len(), &v.missed[0].want, v.missed[0].kept), (None, 2, &Some(json!(1600)), false));
    let r = s.save_all(&mut d, &l());
    assert_eq!((r.saved, missed(&s)), (1, of(&[("dpi", Refused), ("rate", Other)])));
    d.refused.clear();
    s.save_all(&mut d, &l());
    assert_eq!((&d.have["dpi"], missed(&s), &on_disk(&dir)["dpi"]), (&json!(1600), of(&[("rate", Other)]), &json!(1600)));
    // Another value that it does take.
    d.stuck.clear();
    s.set(&mut d, &l(), "rate", &json!(2)).unwrap();
    assert_eq!(missed(&s), vec![]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_saved_value_refused_later_is_told_and_can_be_given_up() {
    let (s, dir) = service("save-give-up");
    let mut d = shaky();
    s.set(&mut d, &l(), "rate", &json!(5)).unwrap();
    s.set(&mut d, &l(), "keys", &json!({"1": {"n": "x"}, "2": {"n": "y"}})).unwrap();
    d.have = shaky().have;
    d.stuck = vec!["rate", "keys"];
    // On connecting, without anyone looking.
    s.restore(&mut d, &l());
    assert_eq!(missed(&s), of(&[("rate", Other), ("keys", Other)]));
    assert!(s.missed("shaky").iter().all(|m| m.kept));
    assert_eq!(s.missed("shaky")[1].keys, [1, 2]);
    s.give_up("shaky").unwrap();
    assert_eq!((missed(&s), &on_disk(&dir)["rate"], &on_disk(&dir)["keys"]["1"]["n"]), (vec![], &json!(1), &json!("a")));
    s.save_all(&mut d, &l());
    assert_eq!(missed(&s), vec![]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn it_falls_asleep_halfway() {
    let (s, dir) = service("save-asleep");
    let mut d = shaky();
    for (id, v) in [("dpi", json!(1600)), ("rate", json!(4)), ("keys", json!({"1": {"n": "x"}}))] {
        s.set(&mut d, &l(), id, &v).unwrap();
    }
    (d.have, d.sleeps) = (shaky().have, Some("rate"));
    d.writes.clear();
    s.save_all(&mut d, &l());
    // The first one was read back.
    assert_eq!((d.writes.as_slice(), missed(&s)), (&["dpi", "rate"][..], of(&[("keys", Asleep), ("rate", Asleep)])));
    assert!(s.missed("shaky").iter().all(|m| m.kept));
    // Pressed again, asleep: nothing can be checked. A change made meanwhile is not saved anywhere.
    s.save_all(&mut d, &l());
    assert_eq!(missed(&s).len(), 3);
    assert!(s.set(&mut d, &l(), "extra", &json!(true)).is_err());
    assert_eq!(s.missed("shaky").iter().filter(|m| !m.kept).map(|m| m.id.as_str()).collect::<Vec<_>>(), ["extra"]);
    // It wakes up and gets what was saved by itself. The rest waits for its owner.
    (d.off, d.sleeps) = (false, None);
    s.restore(&mut d, &l());
    assert_eq!((&d.have["keys"]["1"]["n"], missed(&s)), (&json!("x"), of(&[("extra", Asleep)])));
    s.save_all(&mut d, &l());
    assert_eq!((&d.have["extra"], missed(&s)), (&json!(true), vec![]));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_disk_fails() {
    let (s, dir) = service("save-disk");
    let mut d = shaky();
    s.set(&mut d, &l(), "rate", &json!(4)).unwrap();
    s.set(&mut d, &l(), "dpi", &json!(1200)).unwrap();
    // The file is written apart first, and something takes its place.
    let tmp = dir.join("config.tmp");
    std::fs::create_dir(&tmp).unwrap();
    assert!(s.set(&mut d, &l(), "dpi", &json!(1600)).is_err());
    let why = s.disk().unwrap();
    assert!(matches!(why, Disk | Locked), "{why:?}");
    assert_eq!((&d.have["dpi"], missed(&s), &on_disk(&dir)["dpi"]), (&json!(1600), of(&[("dpi", why)]), &json!(1200)));
    s.save_all(&mut d, &l());
    assert_eq!((&d.have["dpi"], missed(&s), s.disk()), (&json!(1600), of(&[("dpi", why)]), Some(why)));
    // A new device is not touched if what it has cannot be kept.
    let (fresh, other) = service("save-disk-new");
    std::fs::create_dir(other.join("config.tmp")).unwrap();
    let mut e = shaky();
    assert!(fresh.set(&mut e, &l(), "dpi", &json!(1600)).is_err() && e.writes.is_empty());
    std::fs::remove_dir_all(other).unwrap();
    std::fs::remove_dir(&tmp).unwrap();
    s.save_all(&mut d, &l());
    assert_eq!((missed(&s), s.disk(), &on_disk(&dir)["dpi"]), (vec![], None, &json!(1600)));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_needs_another_setting_waits_without_alarm() {
    let (s, dir) = service("save-waiting");
    let mut d = shaky();
    s.set(&mut d, &l(), "extra", &json!(true)).unwrap();
    s.set(&mut d, &l(), "needs", &json!(7)).unwrap();
    s.set(&mut d, &l(), "extra", &json!(false)).unwrap();
    d.have.insert("needs", json!(1));
    let r = s.save_all(&mut d, &l());
    assert_eq!((missed(&s), r.saved, r.waiting), (vec![], 1, vec![("Needs".to_string(), "Invalid value: turn on Extra first.".to_string())]));
    // Asked for now, it is a failure.
    assert!(s.set(&mut d, &l(), "needs", &json!(8)).is_err());
    assert_eq!(missed(&s), of(&[("needs", Invalid)]));
    s.set(&mut d, &l(), "extra", &json!(true)).unwrap();
    s.save_all(&mut d, &l());
    assert_eq!((&d.have["needs"], missed(&s)), (&json!(8), vec![]));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn keys_that_failed_add_up_and_leave_one_by_one() {
    let (s, dir) = service("save-keys");
    let mut d = shaky();
    s.restore(&mut d, &l());
    d.refused = vec!["keys"];
    for k in ["1", "2"] {
        assert!(s.set(&mut d, &l(), "keys", &json!({ k: {"n": "x"} })).is_err());
    }
    assert_eq!(s.missed("shaky")[0].keys, [1, 2]);
    d.refused.clear();
    s.set(&mut d, &l(), "keys", &json!({"1": {"n": "z"}})).unwrap();
    assert_eq!(s.missed("shaky")[0].keys, [2]);
    s.save_all(&mut d, &l());
    assert_eq!((&d.have["keys"], missed(&s)), (&json!({"1": {"n": "z"}, "2": {"n": "x"}, "3": {"n": "c"}}), vec![]));
    // Restoring the original leaves nothing to save.
    d.refused = vec!["dpi"];
    assert!(s.set(&mut d, &l(), "dpi", &json!(1600)).is_err());
    s.reset(&mut d, &l()).unwrap();
    assert_eq!(missed(&s), vec![]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn causes() {
    let io = |t: &str| cause(&Error::Io(t.into()));
    // The same numbers mean other things in each system.
    let (full, locked) = if cfg!(windows) { (112, 5) } else { (28, 13) };
    assert_eq!(io(&format!("could not save: no room (os error {full})")), Full);
    assert_eq!(io(&format!("could not save: no (os error {locked})")), Locked);
    assert_eq!(io("could not save: recursion limit exceeded at line 1"), Disk);
    assert_eq!(io(if cfg!(windows) { "in use (os error 32)" } else { "busy (os error 16)" }), Busy);
    assert_eq!(io("device disconnected"), Cut);
    assert_eq!([Error::Rejected(MOVED.into()), stayed("DPI"), Error::Rejected("code 3".into())].each_ref().map(cause), [Profile, Other, Refused]);
}

#[test]
fn near_is_not_any_value() {
    let range = |step| Kind::Range { min: 0.0, max: 9000.0, step, unit: "" };
    assert!(near(&range(50.0), &json!(1650), &json!(1640)) && !near(&range(50.0), &json!(1650), &json!(1600)));
    assert!(!near(&range(1.0), &json!(5), &json!(4)) && !near(&range(0.1), &json!(0.5), &json!(0.4)));
    let c = |c: &str| json!({ "effect": "static", "colors": [c] });
    assert!(near(&Kind::Toggle, &c("#FF8203"), &c("#f88000")) && !near(&Kind::Toggle, &c("#ff8203"), &c("#ef8000")));
    assert!(!near(&Kind::Toggle, &json!("off"), &json!("on")));
}

/// A mouse with two onboard profiles.
struct Two(usize, [u64; 2]);
impl Driver for Two {
    fn id(&self) -> String {
        "shaky".into()
    }
    fn name(&self) -> String {
        "Two".into()
    }
    fn category(&self) -> &'static str {
        "mouse"
    }
    fn read(&mut self) -> Result<Vec<Setting>> {
        let s = |id, value: usize| Setting { id, group: "", label: id.into(), kind: Kind::Range { min: 0.0, max: 9.0, step: 1.0, unit: "" }, value: json!(value), help: "" };
        Ok(vec![s("profile", self.0), s("x", self.1[self.0] as usize)])
    }
    fn write(&mut self, id: &str, v: &Value) -> Result<()> {
        match (id, v.as_u64().unwrap()) {
            ("profile", n) => self.0 = n as usize,
            (_, 7) => return Err(Error::Rejected("7".into())),
            (_, n) => self.1[self.0] = n,
        }
        Ok(())
    }
    fn reloads(&self, id: &str) -> bool {
        id == "profile"
    }
}

#[test]
fn a_failure_in_one_onboard_profile_is_not_written_to_another() {
    let (s, dir) = service("save-slots");
    let mut d = Two(0, [1, 2]);
    s.restore(&mut d, &l());
    assert!(s.set(&mut d, &l(), "x", &json!(7)).is_err());
    s.set(&mut d, &l(), "profile", &json!(1)).unwrap();
    s.set(&mut d, &l(), "x", &json!(5)).unwrap();
    let r = s.save_all(&mut d, &l());
    assert_eq!((d.1, r.saved, missed(&s)), ([1, 5], 1, of(&[("x", Profile)])));
    s.set(&mut d, &l(), "profile", &json!(0)).unwrap();
    s.set(&mut d, &l(), "x", &json!(6)).unwrap();
    assert_eq!((d.1, missed(&s)), ([6, 5], vec![]));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_page_gets_it_from_the_thread_of_the_device() {
    let (s, dir) = served("save-page", || Box::new(Shaky { refused: vec!["dpi"], ..shaky() }));
    s.request_set("shaky", "rate", json!(3)).unwrap();
    assert!(s.request_set("shaky", "dpi", json!(1600)).is_err());
    let ask = |body: Value| match crate::web::obey("POST", "/api/save", body, &s) {
        Ok(crate::web::Done::State { saved, .. }) => saved,
        _ => panic!(),
    };
    let r = serde_json::to_value(ask(json!({"device": "shaky"}))).unwrap();
    assert_eq!(r, json!({"device": "shaky", "saved": 1, "memory": 0, "unseen": [], "waiting": []}));
    let m = json!(s.views()["shaky"].missed);
    assert_eq!(m, json!([{"id": "dpi", "label": "DPI", "why": "refused", "text": "The device rejected the command (code 3).", "want": 1600, "keys": [], "kept": false}]));
    assert!(ask(json!({"device": "shaky", "give_up": true})).is_none());
    assert!(s.views()["shaky"].missed.is_empty() && s.views()["shaky"].error.is_none() && s.request_save("none").is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
