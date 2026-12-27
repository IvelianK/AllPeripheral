// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use std::sync::mpsc::{Receiver, Sender, channel};

type Reports = Vec<Vec<u8>>;

/// The way in of the keys: what the test says, one report at a time, until it goes away.
struct Keys {
    said: Receiver<Vec<u8>>,
    sent: Arc<Mutex<Reports>>,
}

impl Port for Keys {
    fn write(&self, data: &[u8]) -> Result<()> {
        lock(&self.sent).push(data.to_vec());
        Ok(())
    }
    fn feature(&self, _: &[u8]) -> Result<()> {
        unreachable!()
    }
    fn read(&self, buf: &mut [u8], ms: i32) -> Result<usize> {
        // A real one waits as long as needed: with a limit, the test makes it short.
        let r = if ms < 0 { self.said.recv().map_err(|_| Error::Offline)? } else { match self.said.recv_timeout(Duration::from_millis(1)) {
            Ok(r) => r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return Ok(0),
            Err(_) => return Err(Error::Offline),
        } };
        let n = r.len().min(buf.len());
        buf[..n].copy_from_slice(&r[..n]);
        Ok(n)
    }
    fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
        unreachable!()
    }
}

/// The keys arrive by `said`. Without `to`, which it keeps, its thread ends.
pub fn deck(i: usize, io: Box<dyn Port>, to: Sender<Vec<u8>>, said: Receiver<Vec<u8>>) -> Box<dyn Driver> {
    let (vid, pid, name, proto) = models()[i];
    let said = Mutex::new(Some(said));
    let hear = move || {
        let _alive = &to;
        lock(&said).take().map(|said| Box::new(Keys { said, sent: Arc::default() }) as Box<dyn Port + Send>).ok_or(Error::Offline)
    };
    Box::new(Deck::new(io, Box::new(hear), proto, format!("{vid:04x}-{pid:04x}"), name))
}

/// What a device receives. From report `end` on, it is not there.
#[derive(Clone, Default)]
struct Wire {
    out: Arc<Mutex<Reports>>,
    features: Arc<Mutex<Reports>>,
    end: Arc<Mutex<Option<usize>>>,
}

impl Wire {
    fn take(&self, to: &Mutex<Reports>, data: &[u8]) -> Result<()> {
        if let Some(n) = &mut *lock(&self.end) {
            *n = n.checked_sub(1).ok_or(Error::Io("gone".into()))?;
        }
        lock(to).push(data.to_vec());
        Ok(())
    }
    fn all(&self) -> (Reports, Reports) {
        (std::mem::take(&mut lock(&self.out)), std::mem::take(&mut lock(&self.features)))
    }
}

impl Port for Wire {
    fn write(&self, data: &[u8]) -> Result<()> {
        self.take(&self.out, data)
    }
    fn feature(&self, data: &[u8]) -> Result<()> {
        self.take(&self.features, data)
    }
    fn read(&self, _: &mut [u8], _: i32) -> Result<usize> {
        unreachable!()
    }
    fn get_feature(&self, _: &mut [u8]) -> Result<usize> {
        unreachable!()
    }
}

fn at(name: &str) -> usize {
    models().iter().position(|m| m.2 == name).unwrap()
}

fn plug(name: &str) -> (Box<dyn Driver>, Wire, Sender<Vec<u8>>) {
    let (wire, (to, said)) = (Wire::default(), channel());
    (deck(at(name), Box::new(wire.clone()), to.clone(), said), wire, to)
}

/// The images there are in the reports of an Elgato one or of a Mirabox: key and data.
fn images(name: &str, out: &Reports) -> Vec<(u8, Vec<u8>)> {
    let mut all: Vec<(u8, Vec<u8>)> = vec![];
    if name.starts_with("Elgato") {
        let (mut data, mut page) = (vec![], None);
        for r in out {
            let (key, last, n, body) = match r[..] {
                [2, 0, ..] => continue,
                [2, 7, key, last, a, b, c, d, ..] => (key, last, u16::from_le_bytes([c, d]), &r[8..8 + u16::from_le_bytes([a, b]) as usize]),
                [2, 0x0c, ..] => (100 + (u16::from_le_bytes([r[2], r[3]]) / 200) as u8, r[10], u16::from_le_bytes([r[11], r[12]]), &r[16..16 + u16::from_le_bytes([r[13], r[14]]) as usize]),
                [2, 1, n, 0, last, key, ..] => (key - 1, last, n.into(), if r.len() == 8191 { &r[16..16 + 7803] } else { &r[16..] }),
                _ => panic!("{:?}", &r[..16]),
            };
            assert_eq!(n, page.map_or((r.len() == 8191).into(), |p| p + 1), "the pieces go in order");
            page = Some(n);
            data.extend(body);
            if last == 1 {
                all.push((key, std::mem::take(&mut data)));
                page = None;
            }
        }
        assert!(data.is_empty());
    } else {
        let mut left = 0;
        for r in out {
            if left > 0 {
                let n = left.min(r.len() - 1);
                all.last_mut().unwrap().1.extend(&r[1..1 + n]);
                left -= n;
            } else if r[1..9] == *b"CRT\0\0BAT" {
                left = u16::from_be_bytes([r[11], r[12]]).into();
                all.push((r[13], vec![]));
            }
        }
        assert_eq!(left, 0);
    }
    all
}

/// Row by row, what a bitmap or a JPEG has.
fn pixels(data: &[u8]) -> (usize, usize, Vec<u8>) {
    if !data.starts_with(b"BM") {
        return jpeg::tests::decode(data);
    }
    let w = u32::from_le_bytes(data[18..22].try_into().unwrap()) as usize;
    let size = u32::from_le_bytes(data[2..6].try_into().unwrap()) as usize;
    (w, w, data[54..size].chunks(3 * w).rev().flat_map(|r| r.chunks(3).flat_map(|p| [p[2], p[1], p[0]])).collect())
}

/// Name, the reports of the third key, down and, if it says it, up, and its number in the device.
type Family = (&'static str, Vec<u8>, Option<Vec<u8>>, u8);

fn families() -> Vec<Family> {
    let states = |head: &[u8], n: usize, at: usize| {
        let mut b = head.to_vec();
        b.resize(n, 0);
        let up = b.clone();
        b[at] = 1;
        (b, Some(up))
    };
    let ack = |code: u8, state: u8| {
        let mut b = b"ACK\0\0OK\0\0".to_vec();
        b.extend([code, state]);
        b.resize(512, 0);
        b
    };
    let mut out = vec![];
    let mut add = |name, (down, up), key| out.push((name, down, up, key));
    add("Elgato Stream Deck", states(&[1], 17, 1 + 2), 2);
    add("Elgato Stream Deck Mini", states(&[1], 17, 1 + 2), 2);
    for name in ["Elgato Stream Deck MK.2", "Elgato Stream Deck XL", "Elgato Stream Deck Neo", "Elgato Stream Deck Pedal", "Elgato Stream Deck +"] {
        add(name, states(&[1, 0, 32, 0], 512, 4 + 2), 2);
    }
    add("Ajazz AKP153", (ack(7, 0), None), 7);
    add("Mirabox HSV293SV3", (ack(7, 1), Some(ack(7, 0))), 7);
    add("Ajazz AKP03", (ack(3, 0), None), 3);
    add("Mirabox N3", (ack(3, 0), None), 3);
    add("Redragon Skyrider SS-551", (ack(3, 1), Some(ack(3, 0))), 3);
    out
}

/// The only one that listens to what is pressed: there is one place for all of them.
static ONE: Mutex<()> = Mutex::new(());

#[test]
fn a_key_does_what_it_was_given() {
    let _one = lock(&ONE);
    let (tx, rx) = channel();
    buttons::listen(tx);
    for (name, down, up, _) in families() {
        let (mut d, wire, keys) = plug(name);
        assert!(wire.all() == Default::default(), "{name}: opening it sends nothing");
        // One that only this test uses: others may press at the same time.
        let mine = Action::Scene { name: name.into() };
        d.write(KEYS, &json!({ "3": { "do": mine } })).unwrap();
        let presses = || {
            let mut n = 0;
            while let Ok(p) = rx.recv_timeout(Duration::from_millis(100)) {
                n += (p == buttons::Press::Do(mine.clone())) as u32;
            }
            n
        };
        let say = |all: &[&[u8]]| all.iter().for_each(|r| keys.send(r.to_vec()).unwrap());
        say(&[&down]);
        assert_eq!(presses(), 1, "{name}");
        if let Some(up) = &up {
            // Held, it is said again with every change of the others.
            say(&[&down, &down]);
            assert_eq!(presses(), 0, "{name}");
            say(&[up, &down, up]);
            assert_eq!(presses(), 1, "{name}");
        }
        // Broken: empty, cut short, of something else, full of ones.
        say(&[&[], &down[..1], &down[..3], &[9; 512], &[0xff; 600]]);
        assert_eq!(presses(), 0, "{name}");
        // The rest of the keys and the ones that lost what they did.
        d.write(KEYS, &json!({ "3": { "do": null }, "1": { "do": Action::Mute } })).unwrap();
        say(&[&down]);
        assert_eq!(presses(), 0, "{name}");
        drop(d);
    }
}

#[test]
fn dials() {
    let mut down = BTreeSet::new();
    let plus = models()[at("Elgato Stream Deck +")].3;
    let turn = |kind, v: [u8; 4]| [&[1, 3, 5, 0, kind][..], &v].concat();
    assert_eq!(plus.heard(&turn(1, [1, 0, 0xff, 0]), &mut down), [11, 15]);
    assert_eq!(plus.heard(&turn(0, [0, 1, 0, 0]), &mut down), [13]);
    assert!(plus.heard(&turn(0, [0, 1, 0, 0]), &mut down).is_empty());
    assert!(plus.heard(&turn(0, [0; 4]), &mut down).is_empty() && down.is_empty());
    // The touch screen, and one cut short.
    assert!(plus.heard(&[1, 2, 14, 0, 1, 0, 9, 0, 9, 0], &mut down).is_empty());
    assert!(plus.heard(&[1, 3, 5, 0, 1, 1], &mut down).is_empty());
    let neo = models()[at("Elgato Stream Deck Neo")].3;
    assert_eq!(neo.heard(&[1, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], &mut down), [10]);
    let n3 = models()[at("Redragon Skyrider SS-551")].3;
    let labels = n3.parts();
    let heard = |code| {
        let id = n3.heard(&[b"ACK\0\0OK\0\0", &[code, 1][..]].concat(), &mut BTreeSet::new())[0];
        labels.iter().find(|p| p.key.id == id).unwrap().key.label
    };
    assert_eq!([0x25, 0x31, 0x90, 0x33, 0x91, 0x50, 0x61].map(heard), ["Button 1", "Button 3", "Knob 1, left", "Knob 1, press", "Knob 1, right", "Knob 2, left", "Knob 3, right"]);
    assert!(n3.heard(&[b"ACK\0\0OK\0\0", &[0, 0][..]].concat(), &mut down).is_empty());
}

#[test]
fn only_what_changes_is_drawn() {
    for (name, _, _, third) in families() {
        let (mut d, wire, _keys) = plug(name);
        let parts = models()[at(name)].3.parts();
        let screens = parts.iter().filter(|p| matches!(p.skin, Skin::Screen(_))).count();
        let set = |d: &mut Box<dyn Driver>, v: Value| {
            d.write(KEYS, &v).unwrap();
            images(name, &wire.all().0)
        };
        if screens == 0 {
            assert!(set(&mut d, json!({ "3": { "do": Action::Mute } })).is_empty());
            continue;
        }
        // The first time all of them, so that nothing is left of what was there.
        let all = set(&mut d, json!({ "3": { "color": "#ff0000" } }));
        assert_eq!(all.len(), screens, "{name}");
        for (key, data) in &all {
            let (_, _, rgb) = pixels(data);
            let want = if *key == third { [255, 0, 0] } else { [0; 3] };
            assert!(rgb.chunks(3).all(|p| p.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 6)), "{name}, key {key}");
        }
        assert_eq!(set(&mut d, json!({ "3": { "color": "#00ff00" } })).iter().map(|i| i.0).collect::<Vec<_>>(), [third], "{name}");
        assert!(set(&mut d, json!({ "3": { "color": "#00FF00" } })).is_empty());
        d.read().unwrap();
        d.write(BRIGHTNESS, &json!(0)).unwrap();
        assert!(images(name, &wire.all().0).is_empty(), "{name}: the brightness does not draw anything");
    }
}

/// With the letters straight for the person, each one has them turned in its own way.
#[test]
fn turned_as_each_model_wants() {
    for (name, corner) in [
        // Where the top left corner of what the person sees ends up in the image that is sent.
        ("Elgato Stream Deck", (1, 1)), ("Elgato Stream Deck MK.2", (1, 1)), ("Elgato Stream Deck XL", (1, 1)), ("Elgato Stream Deck +", (0, 0)), ("Ajazz AKP153", (0, 1)), ("Mirabox HSV293SV3", (0, 1)), ("Ajazz AKP03", (0, 0)), ("Redragon Skyrider SS-551", (1, 0)),
    ] {
        let Skin::Screen(s) = models()[at(name)].3.parts()[0].skin else { panic!() };
        let mut rgb = vec![0; 3 * s.w * s.h];
        for (y, x) in (0..s.h / 3).flat_map(|y| (0..s.w / 3).map(move |x| (y, x))) {
            rgb[3 * (y * s.w + x)..][..3].fill(255);
        }
        let (w, h, got) = pixels(&s.encode(&rgb));
        let lit = |x: usize, y: usize| got[3 * (y * (h - 1) * w + x * (w - 1))] > 128;
        for (x, y) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            assert_eq!(lit(x, y), (x, y) == corner, "{name}: {x}, {y}");
        }
    }
}

#[test]
fn the_reports_of_each_family() {
    let start = |r: &[u8], n: usize| (r.len(), r[..n].to_vec());
    // The V2: what was left halfway, brightness, drawing and logo.
    let (mut d, wire, _keys) = plug("Elgato Stream Deck V2");
    d.write(KEYS, &json!({ "1": { "color": "#0000ff" } })).unwrap();
    let (out, features) = wire.all();
    assert_eq!(start(&out[0], 4), (1024, vec![2, 0, 0, 0]));
    assert_eq!(out[1][..3], [2, 7, 0]);
    assert_eq!(features.iter().map(|f| start(f, 4)).collect::<Vec<_>>(), [(32, vec![3, 8, 50, 0])]);
    d.write(BRIGHTNESS, &json!(80)).unwrap();
    drop(d);
    assert_eq!(wire.all().1.iter().map(|f| start(f, 3)).collect::<Vec<_>>(), [(32, vec![3, 8, 80]), (32, vec![3, 2, 0])]);

    // The first one counts from the right, and both use the old orders.
    let (mut d, wire, _keys) = plug("Elgato Stream Deck");
    d.write(KEYS, &json!({ "1": { "color": "#0000ff" } })).unwrap();
    let (out, features) = wire.all();
    assert_eq!(out[1..3].iter().map(|r| start(r, 6)).collect::<Vec<_>>(), [(8191, vec![2, 1, 1, 0, 0, 5]), (8191, vec![2, 1, 2, 0, 1, 5])]);
    assert_eq!(start(&features[0], 6), (17, vec![5, 0x55, 0xaa, 0xd1, 1, 50]));
    drop(d);
    assert_eq!(start(&wire.all().1[0], 3), (17, vec![0x0b, 0x63, 0]));

    // The touch keys of the Neo are a color, and the dials of the + have their part of the screen.
    let (mut d, wire, _keys) = plug("Elgato Stream Deck Neo");
    d.write(KEYS, &json!({ "10": { "color": "#010203" } })).unwrap();
    assert_eq!(wire.all().1[2][..6], [3, 6, 9, 1, 2, 3]);
    let (mut d, wire, _keys) = plug("Elgato Stream Deck +");
    d.write(KEYS, &json!({ "16": { "color": "#010203" } })).unwrap();
    wire.all();
    d.write(KEYS, &json!({ "16": { "color": "#ff0000" } })).unwrap();
    assert_eq!(wire.all().0[0][..10], [2, 0x0c, 0x90, 1, 0, 0, 200, 0, 100, 0]);

    // Mirabox: everything goes in the reports.
    for (name, size) in [("Ajazz AKP153", 513), ("Mirabox HSV293SV3", 1025)] {
        let (mut d, wire, _keys) = plug(name);
        d.write(KEYS, &json!({ "1": { "color": "#0000ff" } })).unwrap();
        let orders = |out: &Reports| out.iter().filter(|r| r.starts_with(b"\0CRT\0\0")).map(|r| r[6..14].to_vec()).collect::<Vec<_>>();
        let (out, features) = wire.all();
        assert!(features.is_empty() && out.iter().all(|r| r.len() == size && r[0] == 0));
        let mut all = orders(&out);
        assert_eq!(all[..4], [*b"DIS\0\0\0\0\0", *b"LIG\0\0\0\0\0", *b"LIG\0\0\x32\0\0", *b"CLE\0\0\0\xff\0"]);
        assert_eq!(all.pop().unwrap(), *b"STP\0\0\0\0\0");
        drop(d);
        assert_eq!(orders(&wire.all().0), [*b"CLE\0\0DC\0", *b"HAN\0\0\0\0\0"]);
    }
}

/// Wherever it is unplugged, it says so, does not break and, once back, everything is drawn.
#[test]
fn unplugged_halfway() {
    for (name, ..) in families() {
        let v = json!({ "1": { "do": Action::Mute, "color": if name.contains("Pedal") { "" } else { "#ffffff" } } });
        let (mut d, wire, _keys) = plug(name);
        d.write(KEYS, &v).unwrap();
        let (out, features) = wire.all();
        let total = out.len() + features.len();
        for end in (0..total).step_by(total / 7 + 1) {
            let (mut d, wire, _keys) = plug(name);
            *lock(&wire.end) = Some(end);
            assert!(matches!(d.write(KEYS, &v), Err(Error::Io(_))), "{name}, {end}");
            *lock(&wire.end) = None;
            wire.all();
            d.write(KEYS, &v).unwrap();
            assert_eq!(images(name, &wire.all().0).len(), images(name, &out).len(), "{name}, {end}");
        }
        // While it waits.
        let (mut d, _, keys) = plug(name);
        d.write(KEYS, &v).unwrap();
        drop((keys, d));
    }
}

#[test]
fn nobody_left_listening() {
    let (tx, said) = channel();
    let shared = Arc::new(Shared::default());
    let weak = Arc::downgrade(&shared);
    // The N3 is told now and then that somebody is there.
    let n3 = models()[at("Mirabox N3")].3;
    assert_eq!(n3.beat(), Some(Duration::from_secs(8)));
    let sent = Arc::new(Mutex::new(vec![]));
    let port = Keys { said, sent: sent.clone() };
    n3.keep(&port).unwrap();
    assert_eq!(lock(&sent)[0][..13], *b"\0CRT\0\0CONNECT");
    let ear = thread::spawn(move || listen(&port, n3, &weak));
    tx.send(vec![0; 3]).unwrap();
    drop(shared);
    // It ends by itself, without a key.
    ear.join().unwrap();

    // The thread ends with the device still here: it is said, and after a while it is opened again.
    let mut d = Deck::new(Box::new(Wire::default()), Box::new(move || Ok(Box::new(Keys { said: channel().1, sent: Arc::default() }))), n3, String::new(), "");
    d.write(KEYS, &json!({ "1": { "do": Action::Mute } })).unwrap();
    while !d.deaf() {
        thread::yield_now();
    }
    assert!(matches!(d.read(), Err(Error::Io(_))) && !d.reconnected());
    d.ear.as_mut().unwrap().since -= Duration::from_secs(11);
    assert!(d.reconnected() && !d.reconnected());
}

#[test]
fn a_key_keeps_what_is_not_changed() {
    let (mut d, wire, _keys) = plug("Elgato Stream Deck MK.2");
    let of = |d: &mut Box<dyn Driver>| d.read().unwrap()[1].value.clone();
    assert_eq!(d.read().unwrap()[0].value, Value::Null);
    d.write(KEYS, &json!({ "2": { "do": Action::Mute, "text": " Mute ", "color": "#ABCDEF" } })).unwrap();
    d.write(KEYS, &json!({ "2": { "color": "" } })).unwrap();
    assert_eq!(of(&mut d)["2"], json!({ "do": { "do": "mute" }, "text": "Mute", "color": "" }));
    assert_eq!(of(&mut d)["1"], json!({ "do": null, "text": "", "color": "" }));
    // With nothing in any key, the device is its own again.
    wire.all();
    d.write(KEYS, &json!({ "2": { "do": null, "text": "" } })).unwrap();
    assert_eq!(wire.all().1[0][..2], [3, 2]);
    drop(d);
    assert!(wire.all().1.is_empty());
}

#[test]
fn models_once() {
    let all = models();
    assert_eq!(all.iter().map(|m| (m.0, m.1)).collect::<BTreeSet<_>>().len(), all.len());
    for (.., name, proto) in all {
        let parts = proto.parts();
        assert_eq!(parts.iter().map(|p| p.key.id).collect::<Vec<_>>(), (1..=parts.len() as u8).collect::<Vec<_>>(), "{name}");
    }
}

/// `cargo test --lib samples_of_keys -- --ignored`: leaves in `allperipheral-keys`, in the temporary folder, what each family would receive and what the page would.
#[test]
#[ignore = "it writes files"]
fn samples_of_keys() {
    let dir = std::env::temp_dir().join("allperipheral-keys");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, ..) in families() {
        let mut d = plug(name).0;
        let what = json!({ "1": { "do": Action::Mute }, "2": { "do": Action::Lights }, "3": { "do": Action::Open { target: "https://example.com".into() } } });
        d.write(KEYS, &what).unwrap();
        std::fs::write(dir.join(format!("{name}.json")), json!(d.read().unwrap()).to_string()).unwrap();
        if name.contains("Pedal") {
            continue;
        }
        let Skin::Screen(s) = models()[at(name)].3.parts()[0].skin else { panic!() };
        for (i, (text, color)) in [("Mute", [0; 3]), ("DPI +100", [255, 220, 0]), ("Razer Huntsman V3 Pro", [0, 80, 200]), ("Next profile", [120, 0, 0]), ("プロファイル 1", [0, 90, 40])].into_iter().enumerate() {
            let data = s.encode(&face::draw(&s, text, color, &mut Fonts::default()));
            std::fs::write(dir.join(format!("{name} {i}.{}", if data[0] == b'B' { "bmp" } else { "jpg" })), data).unwrap();
        }
    }
}

#[test]
fn dark_with_the_other_lights() {
    let s = crate::service::tests::Bench::new("deck-dark");
    let (mut d, wire, _to) = plug("Elgato Stream Deck MK.2");
    s.set(d.as_mut(), "brightness", json!(70)).unwrap();
    s.set(d.as_mut(), KEYS, json!({"2": {"text": "Mute"}})).unwrap();
    wire.all();
    assert_eq!(s.darken(d.as_mut()), 1);
    let (images, orders) = wire.all();
    assert_eq!((images.len(), orders.len(), &orders[0][..3]), (0, 1, &[3, 8, 0][..]));
    s.reconnect(d.as_mut());
    assert!(wire.all().1.iter().any(|o| o[..3] == [3, 8, 70]));
}
