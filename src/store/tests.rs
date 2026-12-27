// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use serde_json::json;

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
    assert!(s2.config.devices.is_empty() && s2.aside.is_some_and(|a| a.file.contains("unreadable-") && a.now == "none"));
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

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let d = env::temp_dir().join(format!("allperipheral-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Folder(d)
    }
    fn file(&self) -> PathBuf {
        self.0.join("config.json")
    }
    /// Starts the program with that file.
    fn open(&self, data: &[u8]) -> Store {
        fs::write(self.file(), data).unwrap();
        Store::open(self.file()).unwrap()
    }
    fn now(&self) -> Value {
        serde_json::from_slice(&fs::read(self.file()).unwrap()).unwrap()
    }
    fn count(&self, start: &str) -> usize {
        fs::read_dir(&self.0).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with(start)).count()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What each published version wrote: the same settings, saved by the code of its tag, which kept the ones it knew.
/// With `UPDATE` in the environment, a new version gets its own from the last one: add to it what the version brings.
fn published() -> Vec<(String, Vec<u8>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/store/saved");
    let mut all: Vec<_> = fs::read_dir(&dir).unwrap().map(|f| f.unwrap()).filter_map(|f| Some((f.file_name().to_str()?.strip_suffix(".json")?.to_string(), fs::read(f.path()).unwrap()))).collect();
    // By number, not by letter: alpha.10 goes after alpha.9.
    all.sort_by_key(|(v, _)| v.split(['.', '-']).map(|n| n.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>());
    if all.iter().all(|(v, _)| v != VERSION) && env::var_os("UPDATE").is_some() {
        let f = Folder::new("new-version");
        f.open(&all.last().unwrap().1);
        all.push((VERSION.into(), fs::read(f.file()).unwrap()));
        fs::write(dir.join(format!("{VERSION}.json")), &all.last().unwrap().1).unwrap();
    }
    assert!(all.iter().any(|(v, _)| v == VERSION), "src/store/saved lacks the settings of this version. CONTRIBUTING.md, \"Add a model\", says how to update the files");
    all
}

/// The places where something of `old` is missing in `new`, or is not the same.
fn lost(old: &Value, new: &Value, at: &str) -> Vec<String> {
    match (old, new) {
        (Value::Object(o), Value::Object(n)) => o.iter().flat_map(|(k, v)| n.get(k).map_or_else(|| vec![format!("{at}/{k}")], |n| lost(v, n, &format!("{at}/{k}")))).collect(),
        (Value::Array(o), Value::Array(n)) if o.len() == n.len() => o.iter().zip(n).enumerate().flat_map(|(i, (o, n))| lost(o, n, &format!("{at}/{i}"))).collect(),
        _ if old == new => vec![],
        _ => vec![at.into()],
    }
}

#[test]
fn files_made_from_the_tables_of_every_version_lose_nothing() {
    let known: BTreeMap<String, Vec<String>> = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/store/saved/ids.txt")).unwrap().lines().map(|l| {
        let mut all = l.split(' ').map(String::from);
        (all.next().unwrap(), all.map(|s| s.split(':').next().unwrap().to_string()).collect())
    }).collect();
    let all = published();
    assert!(all.len() >= 6);
    for (version, data) in all {
        let f = Folder::new("published");
        let old: Value = serde_json::from_slice(&data).unwrap();
        let s = f.open(&data);
        assert_eq!((&s.aside, s.rest.is_empty()), (&None, true), "{version}");
        // The first start already writes it, with a copy of how it was.
        let first = f.now();
        let mut expected = old.clone();
        expected["app"] = json!(VERSION);
        assert_eq!(lost(&expected, &first, ""), [""; 0], "{version}");
        assert_eq!(f.count("config.backup-"), (old["app"] != VERSION) as usize, "{version}");
        s.save().unwrap();
        let again = Store::open(f.file()).unwrap();
        assert_eq!((&again.config, f.now()), (&s.config, first), "{version}");
        // It is about devices and settings that exist.
        for (id, d) in &s.config.devices {
            // The name of a Logitech device is part of its id.
            let list = &known[if id.starts_with("046d-") { "046d-0001-01-fake" } else { id }];
            let of_slots = d.others.values().chain(d.onboard.values()).chain(d.memory.values()).chain(d.profiles.values());
            for name in of_slots.chain([&d.settings, &d.original]).flat_map(Map::keys) {
                assert!(list.contains(name), "{version}: {id} has no {name}");
            }
        }
    }
}

/// Every place of a value, with the lists and objects before what they have inside.
fn places(v: &Value, at: String, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => o.iter().for_each(|(k, v)| places(v, format!("{at}/{}", k.replace('~', "~0").replace('/', "~1")), out)),
        Value::Array(a) => a.iter().enumerate().for_each(|(i, v)| places(v, format!("{at}/{i}"), out)),
        _ => {}
    }
    if !at.is_empty() && at != "/version" {
        out.push(at);
    }
}

#[test]
fn one_wrong_value_does_not_take_the_others_with_it() {
    let (_, data) = published().pop().unwrap();
    let whole: Value = serde_json::from_slice(&data).unwrap();
    let mut all = vec![];
    places(&whole, String::new(), &mut all);
    assert!(all.len() > 300);
    let check = |at: &String| {
        for wrong in [json!(null), json!(-1), json!("?"), json!([[]]), json!({"?": 1})] {
            let mut damaged = whole.clone();
            *damaged.pointer_mut(at).unwrap() = wrong.clone();
            let r = rescue::read(&serde_json::to_vec(&damaged).unwrap()).unwrap_or_else(|e| panic!("{at} {wrong}: {e}"));
            let mut now = serde_json::to_value(&r.config).unwrap();
            assert!(r.bad.len() <= 1, "{at} {wrong}: {:?}", r.bad);
            r.rest.put_back(&mut now);
            let gone = lost(&damaged, &now, "");
            // A list like the bands of an equalizer goes whole.
            let part = r.bad.first().map_or(at.clone(), |b| format!("/{}", b.0));
            assert!((at.starts_with(&part) || part.starts_with(at)) && gone.iter().all(|g| at.starts_with(g.as_str()) || g.starts_with(&part)), "{at} {wrong}: {part} {gone:?}");
            let again = rescue::read(&serde_json::to_vec(&now).unwrap()).unwrap();
            assert_eq!(again.config, r.config, "{at} {wrong}");
        }
    };
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    std::thread::scope(|s| all.chunks(all.len().div_ceil(cores)).for_each(|part| drop(s.spawn(|| part.iter().for_each(check)))));
}

#[test]
fn what_is_not_understood_stays_in_the_file() {
    let f = Folder::new("unknown");
    let from_later = json!({
        "version": 1, "app": VERSION, "later": {"a": [1]},
        "devices": {"m": {"name": "M", "settings": {"dpi": 800}, "later": 1, "slot": 5}, "k": {"settings": {"x": 1}, "curves": {"good": [1.0], "bad": "?"}}},
        "shortcuts": [{"keys": {"key": 104}, "action": {"do": "fly"}}, {"keys": {"mods": 0, "key": 105}, "action": {"do": "mute"}, "later": true}],
        "soft": {"on": false, "macros": [{"id": 1, "name": "x", "events": [{"t": "teleport"}]}, {"id": 2, "name": "x", "events": [{"t": "wheel", "up": true}]}]},
        "ui": {"battery": "full", "lang": "es", "off": ["firmware", "smell"], "looks": {"mine": {"size": 90, "later": 1}, "huge": {"size": 200, "round": 3}}},
        "layout": {"home": [{"id": "a", "width": 1}, {"id": "b"}]},
        "controllers": {"named": {"054c-0ce6": {"Race": {"player": 3, "map": {"a": {"t": "dance"}, "b": {"t": "nothing"}}}}}},
        "sound": {"tunes": {"out": {"bands": [{"kind": "peak", "freq": 90.0, "gain": 1.0, "q": 1.0, "later": 1}]}}},
    });
    let mut s = f.open(&serde_json::to_vec(&from_later).unwrap());
    let c = &s.config;
    assert_eq!((&c.devices["m"].settings["dpi"], &c.devices["k"].curves["good"]), (&json!(800), &vec![1.0]));
    assert_eq!((c.shortcuts.len(), c.soft.macros.len(), c.layout["home"].len(), c.ui.off.len()), (1, 1, 1, 1));
    assert_eq!((c.ui.battery, c.ui.lang.as_deref(), c.ui.looks["mine"].size, c.ui.looks["huge"].round), (15, Some("es"), 90, 3));
    assert!(c.ui.valid(), "the preferences can be changed");
    // Told once, with the file as it was.
    assert_eq!((s.aside.as_ref().unwrap().now, fs::read(&s.aside.as_ref().unwrap().file).unwrap()), ("rest", serde_json::to_vec(&from_later).unwrap()));
    assert_eq!(Store::open(f.file()).unwrap().aside, None);
    // Something else changes: only what had to be given another value is different.
    s.config.ui.sign = false;
    s.save().unwrap();
    assert_eq!(lost(&from_later, &f.now(), ""), ["/ui/battery", "/ui/looks/huge/size"]);
    assert_eq!(Store::open(f.file()).unwrap().config, s.config);
    // What is deleted does not come back, and what is new stays.
    s.config.devices.remove("m");
    s.config.ui.looks.clear();
    s.config.controllers = Default::default();
    s.config.layout.clear();
    s.config.shortcuts.clear();
    s.config.soft.macros[0].id = 1;
    s.config.devices.get_mut("k").unwrap().curves.insert("bad".into(), vec![2.0]);
    s.save().unwrap();
    let now = f.now();
    assert!(now["devices"].get("m").is_none() && now.get("layout").is_none(), "{now}");
    assert_eq!((&now["devices"]["k"]["curves"]["bad"], &now["shortcuts"]), (&json!([2.0]), &json!([{"keys": {"key": 104}, "action": {"do": "fly"}}])));
    assert_eq!((now["soft"]["macros"].as_array().unwrap().len(), &now["soft"]["macros"][0]["events"][0]["t"]), (1, &json!("wheel")));
}

#[test]
fn hours_that_make_no_sense_do_not_take_the_rest_with_them() {
    let night = |n: &str| rescue::read(format!(r#"{{"version":1,"ui":{{"sign":false,"night":{n}}}}}"#).as_bytes()).map(|r| (r.config.ui.sign, r.config.ui.night)).unwrap();
    assert_eq!((night("[1380,420]"), night("null")), ((false, Some((1380, 420))), (false, None)));
    for bad in ["[60,60]", "[0,1440]", "[-1,5]", "[5]", "\"23:00\""] {
        assert_eq!(night(bad), (false, None), "{bad}");
    }
    // As an earlier version leaves it.
    assert_eq!(rescue::read(br#"{"version":1,"ui":{"idle":5}}"#).unwrap().config.ui.night, None);
}

#[test]
fn a_file_to_import_is_whole_or_says_what_is_wrong() {
    assert!(parse(br#"{"version":1,"devices":{"a":{"name":"A","profiles":{"p":7}}}}"#).is_err_and(|e| e.contains("devices/a/profiles/p")));
    assert!(parse(b"\xef\xbb\xbf{\"version\":1}").is_ok());
    for bad in ["", "[]", "{}", r#"{"version":"1"}"#, r#"{"version":0}"#] {
        assert!(parse(bad.as_bytes()).is_err(), "{bad}");
    }
}

#[test]
fn a_file_cut_short_brings_back_the_last_copy() {
    let (_, data) = published().pop().unwrap();
    for (i, bad) in [&data[..0], &data[..1], &data[..data.len() / 2], &data[..data.len() - 2], &vec![0; data.len()]].into_iter().enumerate() {
        let f = Folder::new("cut");
        // Without a copy, it starts empty.
        let s = f.open(bad);
        assert_eq!((s.config.devices.len(), s.aside.unwrap().now), (0, "none"), "{i}");
        assert!(!f.file().exists());
        let was = f.open(&data).config;
        assert!(f.count("config.backup-") <= 1);
        if f.count("config.backup-") == 0 {
            back_up(&f.file(), &data).unwrap();
        }
        let s = f.open(bad);
        let aside = s.aside.unwrap();
        assert_eq!((&s.config, aside.now, fs::read(aside.file).unwrap()), (&was, "copy", bad.to_vec()), "{i}");
        // And it is there the next time.
        let next = Store::open(f.file()).unwrap();
        assert_eq!((next.config, next.aside), (was, None), "{i}");
    }
    let f = Folder::new("mark");
    let s = f.open(&[b"\xef\xbb\xbf", &data[..]].concat());
    assert_eq!((s.config.devices.len(), s.aside), (4, None));
}

#[test]
fn a_copy_from_before_each_update() {
    let (_, data) = published().swap_remove(0);
    let f = Folder::new("copies");
    f.open(&data);
    let copy = copies(&f.file()).pop().unwrap().1;
    assert_eq!(fs::read(&copy).unwrap(), data);
    // The same version, twice: the file does not change and there are no more copies.
    let now = fs::read(f.file()).unwrap();
    for _ in 0..2 {
        Store::open(f.file()).unwrap();
    }
    assert_eq!((fs::read(f.file()).unwrap(), f.count("config.backup-")), (now.clone(), 1));
    // Back to the copy, and back again.
    restore(&f.file(), None).unwrap();
    assert_eq!((fs::read(f.file()).unwrap(), f.count("config.backup-")), (data.clone(), 2));
    restore(&f.file(), None).unwrap();
    assert_eq!(fs::read(f.file()).unwrap(), now);
    // Also when the program starts in between, which updates the one from the earlier version.
    let mut s = Store::open(f.file()).unwrap();
    s.config.ui.battery = 7;
    s.save().unwrap();
    for battery in [15, 7, 15, 7] {
        restore(&f.file(), None).unwrap();
        assert_eq!(Store::open(f.file()).unwrap().config.ui.battery, battery);
    }
    f.open(&now);
    // One that cannot be read is not put in place of a good one.
    fs::write(f.0.join("other.json"), "{").unwrap();
    assert!(restore(&f.file(), Some(&f.0.join("other.json"))).is_err() && restore(&f.file(), Some(&f.0.join("none.json"))).is_err());
    assert_eq!(fs::read(f.file()).unwrap(), now);
    restore(&f.file(), Some(&copy)).unwrap();
    assert_eq!(fs::read(f.file()).unwrap(), data);
    for i in 0..9 {
        f.open(format!(r#"{{"version":1,"app":"0.0.{i}"}}"#).as_bytes());
    }
    let left = copies(&f.file());
    assert_eq!(left.len(), COPIES);
    assert!(fs::read_to_string(&left[COPIES - 1].1).unwrap().contains("0.0.8"), "the last ones are kept");
    let empty = Folder::new("no-copies");
    assert!(restore(&empty.file(), None).is_err());
}

#[test]
fn a_failure_to_save_leaves_the_old_file() {
    let (_, data) = published().swap_remove(0);
    let f = Folder::new("full");
    // A cut between writing and changing the name leaves this behind.
    fs::write(f.file().with_extension("tmp"), &data[..99]).unwrap();
    let mut s = f.open(&data);
    assert!(s.aside.is_none() && s.config.app == VERSION && !f.file().with_extension("tmp").exists());
    let good = fs::read(f.file()).unwrap();
    // Nothing can be written there.
    fs::create_dir(f.file().with_extension("tmp")).unwrap();
    s.config.ui.battery = 1;
    assert!(s.save().is_err());
    assert_eq!(fs::read(f.file()).unwrap(), good);
    // An update starts all the same, and marks nothing it has not saved.
    fs::write(f.file(), &data).unwrap();
    let s = Store::open(f.file()).unwrap();
    assert_eq!((s.config.devices.len(), s.config.app.as_str(), fs::read(f.file()).unwrap()), (4, "", data.clone()));
    // The only one there is, unreadable, is not lost for lack of a place for the copy.
    fs::write(f.file(), "{").unwrap();
    assert!(Store::open(f.file()).is_err());
    assert_eq!(fs::read(f.file()).unwrap(), b"{");
}

/// Every write to that file finds the disk full.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_leaves_the_old_file() {
    let (_, data) = published().pop().unwrap();
    let f = Folder::new("full-disk");
    let mut s = f.open(&data);
    let good = fs::read(f.file()).unwrap();
    let tmp = f.file().with_extension("tmp");
    std::os::unix::fs::symlink("/dev/full", &tmp).unwrap();
    s.config.ui.battery = 1;
    assert_eq!(s.save().unwrap_err().kind(), io::ErrorKind::StorageFull);
    assert_eq!(fs::read(f.file()).unwrap(), good);
    assert!(fs::symlink_metadata(&tmp).is_err(), "half a file takes up no space");
    s.save().unwrap();
    assert_eq!(Store::open(f.file()).unwrap().config.ui.battery, 1);
}

#[test]
fn what_is_new_after_alpha_7_starts_off_and_stays() {
    let data = include_bytes!("saved/0.1.0-alpha.7.json");
    let old: Value = serde_json::from_slice(data).unwrap();
    assert!(old["ui"].get("icon").is_none());
    let f = Folder::new("after-alpha-7");
    let mut s = f.open(data);
    assert!(s.config.ui.icon.is_empty() && s.config.ui.valid());
    let new = json!([
        { "keys": { "mods": 5, "key": 82 }, "action": { "do": "set", "device": { "id": "046d-c54d-01-x", "name": "Mouse" }, "setting": { "id": "dpi", "name": "DPI" }, "how": { "add": 100.0 } } },
        { "keys": { "mods": 5, "key": 81 }, "action": { "do": "set", "device": { "id": "k", "name": "K" }, "setting": { "id": "rate", "name": "Polling rate" }, "how": { "next": [3, "auto", false] } } },
        { "keys": { "mods": 0, "key": 104 }, "action": { "do": "open", "target": "https://example.com/" } },
    ]);
    let before = s.config.shortcuts.clone();
    s.config.shortcuts.extend(crate::actions::shortcuts(&new).unwrap());
    s.config.ui.icon = "lowest".into();
    s.save().unwrap();
    let again = Store::open(f.file()).unwrap();
    assert_eq!((&again.config, &again.aside, again.config.shortcuts.len()), (&s.config, &None, before.len() + 3));
    assert_eq!(&f.now()["shortcuts"].as_array().unwrap()[before.len()..], new.as_array().unwrap());
    // One that makes no sense does not take the rest with it.
    let mut wrong = f.now();
    wrong["shortcuts"][before.len()]["action"]["how"] = json!({ "add": "x" });
    let s = f.open(&serde_json::to_vec(&wrong).unwrap());
    assert_eq!((s.config.shortcuts.len(), s.config.ui.icon.as_str()), (before.len() + 2, "lowest"));
}

#[test]
fn a_key_that_is_not_understood_does_nothing_and_stays_in_the_file() {
    let t = Folder::new("deck-keys");
    let good = json!({ "1": { "do": { "do": "mute" } } });
    let keys = json!({ "1": { "do": ["mute", {}] }, "2": { "do": { "do": "fly" }, "text": "Up" } });
    let data = json!({ "version": 1, "app": VERSION, "devices": { "deck": { "name": "Deck", "settings": { "deck_keys": keys }, "original": { "deck_keys": keys }, "profiles": { "Work": { "deck_keys": keys } } } } });
    // The one that comes back with `--restore` is read the same.
    let from = t.file().with_extension("other");
    fs::write(&from, data.to_string()).unwrap();
    restore(&t.file(), Some(&from)).unwrap();
    let s = Store::open(t.file()).unwrap();
    let d = &s.config.devices["deck"];
    for set in [&d.settings, &d.original, &d.profiles["Work"]] {
        let known = set["deck_keys"].as_object().unwrap();
        assert!(!known.contains_key("2") && known.get("1").is_none_or(|k| *k == good["1"]), "{known:?}");
    }
    s.save().unwrap();
    assert_eq!(t.now()["devices"]["deck"]["settings"]["deck_keys"]["2"], keys["2"]);
}
