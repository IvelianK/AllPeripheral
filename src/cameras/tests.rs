// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;

const LIGHT: u128 = 0xffe52d21_8030_4e2c_82d9_f587d00540bd;
const ANKER: u128 = 0x41769ea2_04de_e347_8b2b_f4341aff003b;
const OBSBOT: u128 = 0x9a1e7291_6843_4683_6d92_39bc7906ee49;
const RAZER: u128 = 0x23e49ed0_1178_4f31_ae52_d2fb8a8d3b48;

/// A camera that remembers what it is told.
#[derive(Default)]
struct Fake {
    controls: Vec<Control>,
    units: BTreeMap<(u128, u8), Vec<u8>>,
    /// It keeps what it is told and answers with the same: `false` when the order is not the state.
    orders: bool,
    sent: Vec<(String, Vec<u8>)>,
    refuses: &'static str,
}

impl Port for Fake {
    fn standard(&mut self) -> Vec<Control> {
        self.controls.clone()
    }
    fn write(&mut self, id: &str, value: Option<i64>) -> Result<()> {
        if id == self.refuses {
            return Err(Error::Rejected("no".into()));
        }
        self.sent.push((format!("{id}={value:?}"), vec![]));
        let c = self.controls.iter_mut().find(|c| c.id == id).unwrap();
        if c.auto.is_some() {
            c.auto = Some(value.is_none());
        }
        c.value = value.or(c.value);
        Ok(())
    }
    fn len(&mut self, unit: u128, selector: u8) -> Option<usize> {
        self.units.get(&(unit, selector)).map(Vec::len)
    }
    fn get(&mut self, unit: u128, selector: u8, len: usize) -> Result<Vec<u8>> {
        assert!(!self.orders || unit != RAZER, "it cannot be read");
        Ok(self.units[&(unit, selector)][..len].to_vec())
    }
    fn put(&mut self, unit: u128, selector: u8, data: &[u8]) -> Result<()> {
        assert_eq!(data.len(), self.units[&(unit, selector)].len());
        self.sent.push((format!("{selector:#x}"), data.to_vec()));
        if !self.orders {
            self.units.insert((unit, selector), data.to_vec());
        }
        Ok(())
    }
}

fn standard() -> Vec<Control> {
    let mut all: Vec<Control> = [("exposure", (-11, -2, 1), "log2"), ("brightness", (0, 255, 1), ""), ("white", (2000, 7500, 10), "K"), ("flicker", (0, 2, 1), ""), ("backlight", (0, 1, 1), "")].into_iter().map(|(id, r, u)| ranged(id, r, u).unwrap()).collect();
    for (c, (value, default, auto)) in all.iter_mut().zip([(-6, -5, Some(true)), (128, 128, None), (4000, 4000, Some(true)), (1, 2, None), (0, 0, None)]) {
        (c.value, c.default, c.auto) = (Some(value), Some(default), auto);
    }
    all
}

fn find<'a>(all: &'a [Control], id: &str) -> &'a Control {
    all.iter().find(|c| c.id == id).unwrap()
}

#[test]
fn values_are_checked_before_sending() {
    let mut p = Fake { controls: standard(), ..Default::default() };
    let all = read(&mut p, None);
    for (id, want) in [("exposure", Some(-12)), ("exposure", Some(-1)), ("white", Some(2005)), ("brightness", None), ("flicker", Some(3)), ("backlight", Some(2))] {
        assert!(matches!(write(&mut p, None, find(&all, id), want), Err(Error::Invalid(_))), "{id} {want:?}");
    }
    assert!(p.sent.is_empty());
    write(&mut p, None, find(&all, "exposure"), Some(-7)).unwrap();
    let all = read(&mut p, None);
    assert_eq!((find(&all, "exposure").value, find(&all, "exposure").auto), (Some(-7), Some(false)));
    assert!(ranged("zoom", (100, 100, 0), "").is_none(), "without room to move there is no control");
}

#[test]
fn a_profile_brings_back_what_there_was() {
    let mut p = Fake { controls: standard(), ..Default::default() };
    let before = snapshot(&read(&mut p, None), &Values::new());
    assert_eq!(before["exposure"], None);
    assert_eq!(before["flicker"], Some(1));
    for (id, v) in [("exposure", Some(-4)), ("brightness", Some(10)), ("flicker", Some(2))] {
        let c = find(&read(&mut p, None), id).clone();
        write(&mut p, None, &c, v).unwrap();
    }
    p.sent.clear();
    assert!(apply(&mut p, None, &before).is_empty());
    assert_eq!(p.sent.len(), 3, "only what is different");
    assert_eq!(snapshot(&read(&mut p, None), &Values::new()), before);
    // What fails does not stop the rest, and what the camera does not have is left alone.
    let want = Values::from([("exposure".into(), Some(-3)), ("brightness".into(), Some(3)), ("white".into(), Some(1)), ("iris".into(), Some(3))]);
    p.refuses = "exposure";
    assert_eq!(apply(&mut p, None, &want), ["Exposure time", "White balance"]);
    assert_eq!(find(&read(&mut p, None), "brightness").value, Some(3));
}

#[test]
fn factory_is_automatic_where_there_is() {
    let f = factory(&standard());
    assert_eq!(f, Values::from([("exposure".into(), None), ("brightness".into(), Some(128)), ("white".into(), None), ("flicker".into(), Some(2)), ("backlight".into(), Some(0))]));
}

#[test]
fn logitech_light_keeps_the_other_bytes() {
    // What a C922 answers from the factory.
    let mut p = Fake { units: [((LIGHT, 9), vec![1, 3, 1, 0x18, 6])].into(), ..Default::default() };
    let id = Some((0x046d, 0x085c));
    let all = read(&mut p, id);
    assert_eq!((all.len(), find(&all, "x_light").value), (1, Some(3)));
    assert!(write(&mut p, id, find(&all, "x_light"), Some(0)).is_err(), "the light is never turned off");
    write(&mut p, id, find(&all, "x_light"), Some(1)).unwrap();
    assert_eq!(p.sent, [("0x9".to_string(), vec![1, 1, 1, 0x18, 6])]);
}

#[test]
fn a_unit_of_another_length_is_not_touched() {
    let mut p = Fake { units: [((LIGHT, 9), vec![1, 3])].into(), ..Default::default() };
    assert!(read(&mut p, Some((0x046d, 0x085c))).is_empty());
    let mut p = Fake { units: [((LIGHT, 9), vec![1, 3, 1, 0x18, 6])].into(), ..Default::default() };
    assert!(read(&mut p, Some((0x1234, 0x085c))).is_empty(), "nor one of another brand");
}

#[test]
fn anker_field_of_view() {
    let mut p = Fake { units: [((ANKER, 0x10), vec![0, 1, 0x4e, 0, 0, 0, 0]), ((ANKER, 0x0b), vec![1, 35])].into(), ..Default::default() };
    let id = Some((0x291a, 0x3367));
    let all = read(&mut p, id);
    assert_eq!((find(&all, "x_fov").value, find(&all, "x_face_exposure").value, find(&all, "x_face_level").value), (Some(1), Some(1), Some(35)));
    write(&mut p, id, find(&all, "x_fov"), Some(3)).unwrap();
    write(&mut p, id, find(&all, "x_face_exposure"), Some(0)).unwrap();
    assert_eq!(p.sent, [("0x10".to_string(), vec![2, 1, 0x5f, 0, 0, 0, 0]), ("0xb".to_string(), vec![0, 35])]);
    assert_eq!(find(&read(&mut p, id), "x_fov").value, Some(3));
}

#[test]
fn razer_is_only_told() {
    let mut p = Fake { units: [((RAZER, 1), vec![0; 8])].into(), orders: true, ..Default::default() };
    let id = Some((0x1532, 0x0e05));
    let all = read(&mut p, id);
    assert!(all.iter().all(|c| c.value.is_none()));
    assert_eq!(find(&all, "x_hdr").kind, Kind::Toggle);
    write(&mut p, id, find(&all, "x_fov"), Some(1)).unwrap();
    assert_eq!(p.sent, [("0x1".to_string(), vec![0xff, 1, 0, 3, 1, 0, 0, 0]), ("0x1".to_string(), vec![0xff, 1, 1, 3, 1, 0, 0, 0])]);
    // A profile keeps the last thing sent; what was never sent stays out.
    let sent = Values::from([("x_fov".into(), Some(1))]);
    assert_eq!(snapshot(&all, &sent), sent);
}

#[test]
fn obsbot_says_its_mode_in_the_status() {
    let mut status = vec![0; 60];
    (status[0x18], status[0x1c], status[6]) = (2, 1, 1);
    let mut p = Fake { units: [((OBSBOT, 6), status)].into(), orders: true, ..Default::default() };
    let id = Some((0x3564, 0xfef8));
    let all = read(&mut p, id);
    assert_eq!((find(&all, "x_mode").value, find(&all, "x_hdr").value, find(&all, "x_fov").value), (Some(2), Some(1), None));
    write(&mut p, id, find(&all, "x_mode"), Some(0)).unwrap();
    assert_eq!(p.sent[0].1[..5], [0x16, 2, 0, 0, 0]);
    // A mode nobody knows.
    p.units.get_mut(&(OBSBOT, 6)).unwrap()[0x18] = 9;
    assert_eq!(find(&read(&mut p, id), "x_mode").value, None);
}

#[test]
fn twins_are_told_apart() {
    let f = |name: &str, path: &str, id| Found { name: name.into(), path: path.into(), id };
    let all = keys(vec![f("BRIO", "b", Some((0x046d, 0x085e))), f("OBS Virtual Camera", "", None), f("BRIO", "a", Some((0x046d, 0x085e)))]);
    let named: Vec<_> = all.iter().map(|(k, f)| (k.as_str(), f.path.as_str())).collect();
    assert_eq!(named, [("obs-virtual-camera", ""), ("046d:085e", "a"), ("046d:085e/2", "b")]);
    assert_eq!(usb_id(r"\\?\usb#vid_046d&pid_085E&mi_00#6&2f#{65e8773d}\global"), Some((0x046d, 0x085e)));
    assert_eq!((usb_id("@device:sw"), usb_id("vid_04"), usb_id("vid_zzzz&pid_0000")), (None, None, None));
}

#[test]
fn from_a_file() {
    let k = |now: i64| Kept { name: "BRIO".into(), apply: true, now: [("zoom".into(), Some(now))].into(), profiles: [(format!("P{now}"), Values::new())].into() };
    let mut c = Config::default();
    for n in [1, 2] {
        merge(&mut c, Saved { cameras: [("046d:085e".into(), k(n))].into() }).unwrap();
    }
    let got = &c.cameras.cameras["046d:085e"];
    assert_eq!((got.now["zoom"], got.profiles.len()), (Some(2), 2));
    let many = Kept { profiles: (0..=MAX_PROFILES).map(|i| (i.to_string(), Values::new())).collect(), ..Default::default() };
    assert!(merge(&mut c, Saved { cameras: [("a".into(), many)].into() }).is_err());
    assert!(merge(&mut c, Saved { cameras: (0..=MAX_CAMERAS).map(|i| (i.to_string(), k(1))).collect() }).is_err());
}

#[test]
fn what_is_saved_survives_the_disk() {
    let k = Kept { name: "BRIO".into(), apply: true, now: [("exposure".into(), None), ("zoom".into(), Some(100))].into(), profiles: [("Night".into(), Values::new())].into() };
    let s = Saved { cameras: [("046d:085e".into(), k)].into() };
    assert_eq!(serde_json::from_str::<Saved>(&serde_json::to_string(&s).unwrap()).unwrap(), s);
    assert_eq!(serde_json::from_str::<Saved>("{}").unwrap(), Saved::default());
}

#[test]
fn an_import_starts_over() {
    let (tx, rx) = channel();
    let mut done = BTreeMap::from([("046d:085e".to_string(), TRIES)]);
    let short = Duration::from_millis(1);
    assert!(wait(&rx, short, &mut done) && done.len() == 1, "nothing new");
    tx.send(()).unwrap();
    assert!(wait(&rx, short, &mut done) && done.is_empty());
    drop(tx);
    assert!(!wait(&rx, short, &mut done));
}
