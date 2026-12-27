// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! What nobody should send, always the same: broken answers to every model of every table, impossible values to every setting,
//! and broken orders, files, definitions and macros.

use crate::{catalog::{Hostile, Say, tables}, device::*, macros, razer_lights, razer_mouse, service, soft, store, via, via_layout, via_macros, web::{self, Web}};
use serde_json::{Value, json};
use std::{alloc::{GlobalAlloc, Layout, System}, cell::Cell, collections::{BTreeMap, BTreeSet}, fs, io::{Read, Write}, net::{Shutdown, TcpStream}, panic::{AssertUnwindSafe, catch_unwind}, time::{Duration, Instant}};

/// Counts what each thread holds, to notice what reserves without a limit.
struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

thread_local! {
    /// Now, and at most.
    static HELD: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

fn hold(n: isize) {
    let _ = HELD.try_with(|h| {
        let (now, most) = h.get();
        h.set((now + n, most.max(now + n)));
    });
}

// SAFETY: everything goes to the allocator of the system as it comes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        hold(l.size() as isize);
        // SAFETY: the caller's promise is the one the system asks for.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        hold(-(l.size() as isize));
        // SAFETY: as above.
        unsafe { System.dealloc(p, l) }
    }
}

/// The most this thread held while doing it.
fn most<T>(f: impl FnOnce() -> T) -> (T, isize) {
    let from = HELD.with(|h| {
        h.set((h.get().0, h.get().0));
        h.get().0
    });
    let out = f();
    (out, HELD.with(|h| h.get().1) - from)
}

/// Values the setting offers: its limits and something in between.
fn good(s: &Setting) -> Vec<Value> {
    match &s.kind {
        Kind::Info => vec![],
        Kind::Toggle => vec![json!(true), json!(false)],
        Kind::Range { min, max, step, .. } => {
            let whole = |n: f64| if n.fract() == 0.0 { json!(n as i64) } else { json!(n) };
            vec![whole(*min), whole(*max), whole(min + ((max - min) / step / 2.0).floor() * step)]
        }
        Kind::Choice { options } => options.iter().map(|o| o.value.clone()).collect(),
        Kind::Bands { labels, min, max } => {
            let n = labels.len();
            vec![json!(vec![min; n]), json!(vec![max; n]), json!((0..n).map(|i| if i % 2 == 0 { min } else { max }).collect::<Vec<_>>()), json!(vec![0.clamp(*min, *max); n])]
        }
        Kind::Effect { options, keys } => options.iter().flat_map(|o| {
            let one = |speed: u8, direction: u8, color: &str, n: usize| {
                let mut v = json!({ "effect": o.value });
                if o.colors > 0 {
                    v["colors"] = json!(vec![color; o.colors as usize]);
                }
                if o.speed {
                    v["speed"] = json!(speed);
                }
                if o.direction {
                    v["direction"] = json!(direction);
                }
                if o.keys {
                    v["keys"] = keys.iter().take(n).map(|k| (k.id.to_string(), json!(color))).collect();
                }
                v
            };
            [one(1, 1, "#102030", 1), one(3, 2, "#fe8001", usize::MAX)]
        }).collect(),
        Kind::KeyPair { keys } => match &keys[..] {
            [a, .., b] => vec![json!({ "on": true, "a": a.id, "b": b.id }), json!({ "on": false, "a": a.id, "b": b.id })],
            _ => vec![],
        },
        Kind::KeyTravel { .. } => vec![json!({}), s.value.clone()],
        Kind::KeyMap { keys, actions, layers, .. } => {
            let mut out = vec![json!({})];
            for (many, k) in [24, 6].into_iter().zip(keys.first().into_iter().chain(keys.last())) {
                // Some keys have a single layer.
                let own = &s.value[k.id.to_string()];
                let layers = ["n", "f"].into_iter().take(layers.len().max(1)).filter(|l| own.is_null() || own.get(l).is_some());
                out.extend(layers.flat_map(|l| actions.iter().step_by(actions.len() / many + 1).chain(actions.last()).map(move |a| json!({ k.id.to_string(): { l: a.value } }))).collect::<Vec<_>>());
            }
            out
        }
        Kind::Macros { keys, taken, .. } => {
            let one = |id: u8, events: Value| json!([{ "id": id, "name": "x", "events": events }]);
            let Some(id) = (1..=255).find(|i| !taken.contains(i)) else { return vec![] };
            let key = keys.first().map_or(4, |k| k.key);
            let tap = json!([{ "t": "down", "key": key }, { "t": "wait", "ms": 20 }, { "t": "up", "key": key }]);
            vec![one(id, tap), json!([])]
        }
        Kind::Deck { keys, screens, lights, .. } => {
            let first = keys[0].id.to_string();
            let mut out = vec![json!({}), json!({ &first: { "do": { "do": "mute" } } }), json!({ &first: { "do": null } })];
            out.extend(screens.first().map(|id| json!({ id.to_string(): { "text": "Hello", "color": "#102030" } })));
            out.extend(lights.first().map(|id| json!({ id.to_string(): { "color": "#ff0000" } })));
            out
        }
    }
}

/// Values that no setting of its kind can take.
fn bad(s: &Setting) -> Vec<Value> {
    // NaN and the infinities do not exist in JSON: they turn into null.
    let mut out = vec![json!(null), json!("x"), json!(f64::NAN), json!([[]])];
    let huge = || json!((0..1_000).collect::<Vec<_>>());
    match &s.kind {
        Kind::Info => out.push(s.value.clone()),
        Kind::Toggle => out.extend([json!(0), json!(1), json!("true"), json!([true]), json!({}), huge()]),
        Kind::Range { min, max, .. } => {
            out.extend([json!(min - 1.0), json!(max + 1.0), json!(max.to_string()), json!([max]), json!(true), json!({}), huge()]);
            // One turn away: a cast to 8, 16 or 32 bits would make them right.
            out.extend([8, 16, 32].map(|bits| json!(max + (1u64 << bits) as f64)).into_iter().filter(|v| v.as_f64() > Some(*max)));
            out.extend([json!(1e300), json!(-1e300), json!(u64::MAX), json!(i64::MIN)]);
        }
        Kind::Choice { options } => {
            out.extend([json!(1e300), json!(-1), json!(0.5), json!(u64::MAX), json!({}), huge(), json!("y".repeat(5_000))]);
            out.extend(options.iter().filter_map(|o| Some(json!(o.value.as_u64()? + 0x1_0000))));
            out.retain(|v| options.iter().all(|o| o.value != *v));
        }
        Kind::Bands { labels, min, max } => {
            let with = |v: Value| {
                let mut all = vec![json!(0); labels.len()];
                *all.last_mut().unwrap() = v;
                json!(all)
            };
            out.extend([json!([]), json!(vec![0; labels.len() + 1]), json!(vec![0; labels.len() - 1]), huge(), json!({}), json!(0)]);
            out.extend([json!(null), json!("0"), json!(*max as i32 + 1), json!(*min as i32 - 1), json!(1e300), json!(*max as i32 + 256)].map(with));
        }
        Kind::Effect { options, keys } => {
            out.extend([json!([]), json!({}), json!(5), huge(), json!({ "effect": null }), json!({ "effect": "nothing", "colors": [] }), json!({ "effect": 0 })]);
            for o in options {
                let v = json!({ "effect": o.value, "colors": vec!["#010203"; o.colors as usize] });
                let mut but = |k: &str, bad: Value| {
                    let mut v = v.clone();
                    v[k] = bad;
                    out.push(v);
                };
                if o.colors > 0 {
                    ["red", "#12345", "#1234567", "#ñññ"].iter().for_each(|c| but("colors", json!(vec![c; o.colors as usize])));
                    but("colors", json!("#010203"));
                }
                if o.speed {
                    // Some take a fourth one that only their own program shows.
                    [json!(0), json!(5), json!("1"), json!(1e300), json!(257)].into_iter().for_each(|n| but("speed", n));
                }
                if o.direction {
                    [json!(0), json!(3), json!("1"), json!(1e300), json!(257)].into_iter().for_each(|n| but("direction", n));
                }
                if o.keys && !keys.is_empty() {
                    let none = (0..=255).find(|i| keys.iter().all(|k| k.id != *i)).unwrap_or(0);
                    [json!(5), json!({ none.to_string(): "#010203" }), json!({ "300": "#010203" }), json!({ keys[0].id.to_string(): "x" }), json!({ "": "#010203" })].into_iter().for_each(|n| but("keys", n));
                }
            }
        }
        Kind::KeyPair { keys } => {
            let none = (0..=255).find(|i| keys.iter().all(|k| k.id != *i)).unwrap_or(0);
            let a = keys.first().map_or(0, |k| k.id);
            out.extend([json!({ "on": true, "a": a, "b": none }), json!({ "on": true, "a": none, "b": a }), json!({ "on": true, "a": a, "b": a }), json!({ "on": true, "a": a as u16 + 256, "b": a }), json!({ "on": 1 }), json!({ "on": true }), json!({}), huge()]);
        }
        Kind::KeyTravel { keys, max } => {
            let none = (0..=255).find(|i| keys.iter().all(|k| k.id != *i)).unwrap_or(0);
            out.extend([json!([]), json!(5), json!({ none.to_string(): {} }), json!({ "300": {} }), json!({ "": {} })]);
            if let Some(k) = keys.first() {
                out.extend(["act", "rt", "rel", "down", "up"].into_iter().flat_map(|f| [json!(max + 1.0), json!(-1), json!("1"), json!(1e300), json!([])].map(|n| json!({ k.id.to_string(): { f: n } }))));
                out.push(json!({ k.id.to_string(): 5 }));
            }
        }
        Kind::KeyMap { keys, combo, .. } => {
            let none = (0..=255).find(|i| keys.iter().all(|k| k.id != *i)).unwrap_or(0);
            out.extend([json!([]), json!(5), json!({ none.to_string(): { "n": "x" } }), json!({ "300": {} }), json!({ "": {} })]);
            if let Some(k) = keys.first() {
                let id = k.id.to_string();
                out.extend([json!("nothing"), json!(""), json!(5), json!(null), json!("ñ"), json!(format!("{combo}zzzz")), json!(format!("{combo}ñé")), json!("0".repeat(5_000))].map(|f| json!({ &id: { "n": f } })));
                out.push(json!({ id: 5 }));
            }
        }
        Kind::Macros { max, .. } => {
            let one = |id: u32, name: &str, events: Value| json!({ "id": id, "name": name, "events": events });
            let tap = || json!([{ "t": "down", "key": 4 }, { "t": "up", "key": 4 }]);
            out.extend([json!({}), json!([one(0, "x", tap())]), json!([one(*max as u32 + 1, "x", tap())]), json!([one(257, "x", tap())]), json!([one(1, "x", tap()), one(1, "x", tap())])]);
            out.extend([json!([]), json!([{ "t": "down", "key": 4 }]), json!([{ "t": "wait", "ms": 0 }]), json!([{ "t": "wait", "ms": u32::MAX }]), json!([{ "t": "wait", "ms": 1u64 << 32 }]), json!(vec![json!({ "t": "wheel", "up": true }); 20_000])].map(|e| json!([one(1, "x", e)])));
            out.push(json!([one(1, &"x".repeat(5_000), tap())]));
        }
        Kind::Deck { keys, screens, .. } => {
            let none = (0..=255).find(|i| keys.iter().all(|k| k.id != *i)).unwrap_or(0);
            let id = keys[0].id.to_string();
            out.extend([json!([]), json!(5), json!({ none.to_string(): {} }), json!({ "300": {} }), json!({ "": {} }), json!({ format!("0{id}"): {} })]);
            out.extend([json!(5), json!(null), json!({ "do": 5 }), json!({ "do": { "do": "nothing" } }), json!({ "do": { "do": "macro", "id": 0 } }), json!({ "do": { "do": "open", "target": "" } }), json!({ "more": 1 }), json!({ "text": 5 }), json!({ "text": "x".repeat(5_000) }), json!({ "text": "a\u{7}" }), json!({ "color": "red" }), json!({ "color": 5 })].map(|v| json!({ &id: v })));
            out.extend(keys.iter().find(|k| !screens.contains(&k.id)).map(|k| json!({ k.id.to_string(): { "text": "x" } })));
        }
    }
    out
}

fn short(v: &Value) -> String {
    let t = v.to_string();
    t.chars().take(160).collect()
}

/// Only the keys given change: the others keep theirs.
fn keys_kept(v: &Value, got: &Value) -> bool {
    let (Some(want), Some(now)) = (v["keys"].as_object(), got["keys"].as_object()) else { return false };
    want.iter().all(|(k, c)| now.get(k) == Some(c)) && v["effect"] == got["effect"]
}

/// With a device that keeps what it is told: what is offered is accepted and reads back the same, and what is not changes nothing.
/// `skip`: settings that cannot be told to read back the same, and why is said where it is called.
#[track_caller]
pub(crate) fn contract(d: &mut dyn Driver, skip: &[&str]) {
    let seen = |d: &mut dyn Driver| d.read().unwrap_or_else(|e| panic!("{}: {e:?}", d.name())).into_iter().map(|s| (s.id, s)).collect::<BTreeMap<_, _>>();
    let ids: Vec<&'static str> = d.read().unwrap().iter().map(|s| s.id).collect();
    let mut wrong = vec![];
    for id in ids {
        // Another one may have taken it away.
        let Some(s) = seen(d).remove(id) else { continue };
        let first = s.value.clone();
        for v in good(&s) {
            let v = d.fit(id, &v);
            match d.write(id, &v) {
                Ok(()) => {
                    let got = seen(d).remove(id).map(|s| s.value);
                    if !skip.contains(&id) && got.as_ref().is_some_and(|g| !g.is_null() && !service::matches(&v, g) && !keys_kept(&v, g)) {
                        wrong.push(format!("{id}: {} reads back as {}", short(&v), short(&got.unwrap())));
                    }
                }
                // Refused on purpose: a mouse without a left click, a function that nobody could put back or one that needs a place.
                Err(Error::Invalid(why)) if why.contains("left click") || ["from another program", "Easy-Shift", "only for the layers"].iter().any(|w| why.contains(w)) => {}
                Err(e) if !skip.contains(&id) => wrong.push(format!("{id}: {} is offered, but {e}", short(&v))),
                Err(_) => {}
            }
        }
        let Some(s) = seen(d).remove(id) else { continue };
        let values = |d: &mut dyn Driver| seen(d).into_values().map(|s| (s.id, s.value)).collect::<Vec<_>>();
        let before = values(d);
        for v in bad(&s) {
            match d.write(id, &v) {
                Err(Error::Invalid(_)) => {}
                r => wrong.push(format!("{id}: {} gives {r:?}", short(&v))),
            }
        }
        if values(d) != before {
            wrong.push(format!("{id}: something refused changed the device"));
        }
        if !first.is_null() {
            let _ = d.write(id, &first);
        }
    }
    assert!(matches!(d.write("made_up", &json!(1)), Err(Error::Invalid(_))));
    assert!(wrong.is_empty(), "{}:\n{}", d.name(), wrong.join("\n"));
}

/// Mute, cut short, of a single byte or without an end: a driver gives up, soon and with little memory.
#[test]
fn broken_answers() {
    let says = [Say::Fill(0, 0), Say::Fill(0, 1), Say::Fill(0, usize::MAX), Say::Fill(0xff, usize::MAX), Say::Fill(0xff, 7), Say::Echo(1), Say::Echo(5), Say::Echo(usize::MAX), Say::Endless];
    let mut wrong = BTreeSet::new();
    let (mut slowest, mut largest) = (0, 0);
    for (table, (count, open)) in tables().into_iter().enumerate() {
        for i in 0..count {
            for (n, say) in says.into_iter().enumerate() {
                let run = || {
                    let port = Hostile::saying(say, (table << 24 | i << 4 | n) as u64 + 1);
                    let wire = port.wire.clone();
                    let mut d = open(i, port);
                    let start = wire.time.get();
                    let settings = d.read().unwrap_or_default();
                    let took = wire.time.get() - start;
                    // The values matter once, and the answers always.
                    let enough = if n == 0 { usize::MAX } else { 2 };
                    for s in &settings {
                        for v in good(s).into_iter().take(enough) {
                            let _ = d.write(s.id, &v);
                        }
                    }
                    took
                };
                let (r, held) = most(|| catch_unwind(AssertUnwindSafe(run)));
                match r {
                    Err(_) => drop(wrong.insert(format!("table {table}, model {i}, {say:?}: it panics"))),
                    Ok(took) => (slowest, largest) = (slowest.max(took), largest.max(held)),
                }
            }
        }
    }
    println!("slowest {slowest} ms, largest {largest}");
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Whoever waits gives up at two minutes.
    assert!(slowest < 120_000 && largest < 32 << 20, "{slowest} ms, {largest} bytes");
}

/// Whatever state a device is in, what it does not offer is refused, and before sending anything that is not a question.
#[test]
fn impossible_values() {
    let (mut wrong, mut tried) = (BTreeMap::<String, String>::new(), 0);
    for (table, (count, open)) in tables().into_iter().enumerate() {
        for i in 0..count {
            for round in 0..3u64 {
                let port = Hostile::new((table as u64) << 40 | (i as u64) << 20 | round | 1 << 60);
                let wire = port.wire.clone();
                let mut d = open(i, port);
                for s in d.read().unwrap_or_default() {
                    // These ask what is there before looking at the value: `contract` sees that nothing changes.
                    let asks = matches!(table, 3 | 5) || table == 7 && s.id == "buttons" || s.id.starts_with("aula_") || s.id == "evision_keymap";
                    let all = bad(&s);
                    // They are many: each round takes a part.
                    for v in all.iter().skip(round as usize).step_by(3) {
                        tried += 1;
                        let before = wire.sent.get();
                        let r = d.write(s.id, v);
                        let sent = wire.sent.get() - before;
                        match r {
                            Ok(()) => drop(wrong.entry(format!("table {table}, {}: {} is accepted", s.id, short(v))).or_insert_with(|| d.name())),
                            Err(Error::Invalid(_)) if sent > 0 && !asks => drop(wrong.entry(format!("table {table}, {}: {} is refused after {sent} reports", s.id, short(v))).or_insert_with(|| d.name())),
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    println!("tried {tried}");
    assert!(wrong.is_empty(), "{} {:#?}", wrong.len(), wrong);
    assert!(tried > 10_000);
}

/// Ways of spoiling an answer that was right until then.
const CUTS: [usize; 12] = [0, 1, 2, 3, 4, 6, 8, 9, 10, 12, 16, 24];
pub(crate) const SPOILS: usize = CUTS.len() + 6 + 24;
pub(crate) fn spoil(b: &mut Vec<u8>, how: usize) {
    let n = b.len();
    if let Some(cut) = CUTS.get(how) {
        return b.truncate(*cut);
    }
    match how - CUTS.len() {
        0 => b.truncate(n / 2),
        1 => b.truncate(n.saturating_sub(1)),
        // The start is what the drivers check.
        2 => b[n.min(8)..].fill(0),
        3 => b[n.min(8)..].fill(0xff),
        4 => b[n.min(4)..].fill(0xff),
        5 => {
            let mut dice = Dice(n as u64 + 1);
            b[n.min(6)..].fill_with(|| dice.next(256) as u8);
        }
        // Among the first ones there is usually a length.
        at => {
            if let Some(b) = b.get_mut((at - 6) / 2) {
                *b = if at % 2 == 0 { b.wrapping_sub(1) } else { 0xff };
            }
        }
    }
}

/// What should never be where something else is expected. The last ones are for the names.
fn junk() -> Vec<Value> {
    let deep = |n| (0..n).fold(json!(1), |v, _| json!([v]));
    vec![
        json!(null), json!(true), json!(-1), json!(0), json!(0.5), json!(300), json!(1e300), json!(u64::MAX), json!([]), json!({}), json!([null]), json!({ "a": 1 }), json!([[1], {}]), deep(100), json!(vec![1; 1_000]),
        json!(""), json!("x"), json!(" "), json!("a\u{0}\u{7f}"), json!("\u{202e}ñ\u{1f600}"), json!("../../x"), json!("x".repeat(1_000)),
    ]
}

/// The same value with each of its parts, one by one, changed for the wrong ones: for all of them, or the deep ones taking turns.
fn broken(v: &Value) -> Vec<Value> {
    fn turn(v: &Value, depth: usize, n: &mut usize) -> Vec<Value> {
        let parts: Vec<(String, &Value)> = match v {
            Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), v)).collect(),
            Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
            _ => vec![],
        };
        let with = |k: &str, new: Value| {
            let mut all = v.clone();
            match &mut all {
                Value::Array(a) => a[k.parse::<usize>().unwrap()] = new,
                _ => all[k] = new,
            }
            all
        };
        *n += 1;
        let mut out: Vec<_> = if depth < 2 { junk() } else { junk().into_iter().skip(*n % 5).step_by(5).collect() };
        for (k, part) in parts {
            out.extend(turn(part, depth + 1, n).into_iter().map(|b| with(&k, b)));
            if let Value::Object(o) = v {
                let mut o = o.clone();
                o.remove(&k);
                out.push(o.into());
            }
        }
        out
    }
    turn(v, 0, &mut 0)
}

/// What is not JSON, or only looks like it.
fn garbage() -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = ["", " ", "{", "nul", "{\"a\":", "NaN", "[1e999]", "{} {}", "{\"on\": 01}", "\"\\ud800\"", "\u{feff}{}", "{'a': 1}", "\0"].map(|s| s.into()).into();
    out.extend([b"\xff\xfe{\0}\0".to_vec(), b"{\"a\": \"\xc3\"}".to_vec(), "[".repeat(200_000).into(), "{\"a\":".repeat(100_000).into(), [vec![b'['; 500], vec![b']'; 500]].concat()]);
    out
}

/// Whatever arrives at any address, there is an answer, soon; what is refused changes nothing, and the rest goes on.
#[test]
fn requests() {
    let (s, dir) = service::tests::served("requests", || razer_lights::fake(0, razer_mouse::tests::keeper()));
    let device = s.views().into_keys().next().unwrap();
    // Nothing of what this accepts may touch this computer.
    let calm: Vec<_> = crate::parts::ALL.iter().filter(|p| !matches!(**p, "sound" | "controllers" | "cameras" | "firmware")).collect();
    s.set_ui(serde_json::from_value(json!({ "off": calm })).unwrap()).unwrap();
    let web = Web::bind().unwrap();
    let url = web.url();
    let (addr, token) = url.strip_prefix("http://").unwrap().split_once("/#").unwrap();
    let (addr, token) = (addr.to_string(), token.to_string());
    let served = s.clone();
    std::thread::spawn(move || web.run(served));
    let raw = |head: String, body: &[u8]| {
        let from = Instant::now();
        #[expect(clippy::disallowed_methods, reason = "it is this same program")]
        let mut c = TcpStream::connect(&addr).unwrap();
        // It can close before reading everything.
        let _ = c.write_all(&[head.as_bytes(), body].concat());
        if head.ends_with("Content-Length: 50\r\n\r\n") {
            // Once it is being attended: on Linux a closed connection is nobody's.
            std::thread::sleep(Duration::from_millis(100));
            let _ = c.shutdown(Shutdown::Write);
        }
        let mut out = vec![];
        let _ = c.read_to_end(&mut out);
        assert!(from.elapsed() < Duration::from_secs(5), "{head}");
        let code: u16 = str::from_utf8(out.get(9..12).unwrap_or_default()).unwrap().parse().unwrap_or(0);
        (code, out)
    };
    let post = |path: &str, size: usize, body: &[u8]| raw(format!("POST {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {size}\r\n\r\n"), body);

    let paths = ["set", "profile", "soft", "shortcuts", "scenes", "scene", "act", "pause", "curve", "definition", "undo", "layout", "lights", "audio", "reset", "ui", "refresh", "retry", "quit", "import", "autostart", "part/sound", "part/controllers", "part/cameras", "part/firmware", "part/none", "nothing"].map(|p| format!("/api/{p}"));
    let before = serde_json::to_value(s.export()).unwrap();
    for path in &paths {
        // All go through the same place: once each, and all of it once.
        for body in garbage().into_iter().skip(if path == "/api/set" { 0 } else { 2 }).take(if path == "/api/set" { 100 } else { 1 }) {
            assert_eq!(post(path, body.len(), &body).0, 400, "{path} {:?}", String::from_utf8_lossy(&body[..body.len().min(20)]));
        }
        if !path.ends_with("t") {
            continue;
        }
        assert_eq!(post(path, (16 << 20) + 1, b"{}").0, 413, "{path}");
        assert_eq!(post(path, usize::MAX, b"{}").0, 413, "{path}");
        assert_eq!(raw(format!("POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Length: 2\r\n\r\n"), b"{}").0, 401, "{path}");
        assert_eq!(raw(format!("POST {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nOrigin: http://example.com\r\nContent-Length: 2\r\n\r\n"), b"{}").0, 403, "{path}");
    }
    assert_eq!(post("/api/set", 50, b"{}").0, 400, "shorter than it says");
    assert_eq!(serde_json::to_value(s.export()).unwrap(), before);

    // What was understood goes straight to who obeys, without the trip.
    let ask = |path: &str, body: &Value| web::obey("POST", path, body.clone(), &s).map_or_else(|e| e.0, |_| 200);
    let tune = json!({ "input": false, "name": "x", "on": false, "preamp": -3.0, "bands": [{ "kind": "peak", "freq": 1000, "gain": 3, "q": 1 }] });
    let bodies = [
        ("set", json!({ "device": device, "setting": "brightness", "value": 40 })),
        ("set", json!({ "device": device, "setting": "effect", "value": { "effect": "static", "colors": ["#010203"] } })),
        ("profile", json!({ "device": device, "action": "save", "name": "One" })),
        ("profile", json!({ "device": device, "action": "store", "slot": 1 })),
        ("profile", json!({ "device": device, "action": "load", "name": "One" })),
        ("soft", json!({ "on": false, "macros": [{ "id": 1, "name": "x", "events": [{ "t": "down", "key": 4 }, { "t": "wait", "ms": 5 }, { "t": "up", "key": 4 }] }] })),
        ("shortcuts", json!({ "list": [{ "keys": { "mods": 1, "key": 104 }, "action": { "do": "profile", "device": { "id": device, "name": "x" }, "to": { "saved": "One" } } }] })),
        ("scenes", json!({ "list": [{ "name": "x", "lights": { "name": "x", "effect": "static", "colors": ["#010203"], "level": 50 } }] })),
        ("curve", json!({ "device": device, "name": "x", "gains": [1.0, 2.0] })),
        ("layout", json!({ "page": "home", "cards": [{ "id": "x", "width": 2, "hidden": true, "at": { "2": [1, 3] } }] })),
        ("lights", json!({ "effect": "static", "color": "#010203", "devices": [device] })),
        ("undo", json!({ "device": device })),
        ("reset", json!({ "device": device })),
        ("import", json!({ "version": 1, "devices": { &device: { "name": "x", "settings": { "brightness": 30 }, "profiles": { "x": { "brightness": 10 } }, "curves": { "x": [1.0] } } }, "soft": { "on": false, "macros": [] },
            "scenes": [{ "name": "y", "sound": "x" }], "layout": { "home": [{ "id": "x", "width": 1 }] }, "sound": { "tunes": { "x": tune } }, "controllers": { "profiles": {} }, "cameras": { "cameras": { "x": { "name": "x", "apply": false, "now": { "a": 1 }, "profiles": { "x": {} } } } } })),
        ("part/controllers", json!({ "id": "1234-0001", "do": "save", "profile": { "left": { "inner": 5, "outer": 95, "curve": 10 }, "map": { "a": { "key": 4 } }, "rumble": 50, "target": "keys", "hide": false } })),
        ("part/sound", json!({ "do": "drop", "name": "x" })),
        ("part/sound", json!({ "id": "x", "input": false, "do": "forget", "tune": tune })),
        ("part/cameras", json!({ "do": "forget", "camera": "none", "id": "x", "value": 1 })),
        ("part/firmware", json!({ "do": "none", "id": "x", "name": "x", "from": "1", "version": "2" })),
        // Just what is wrong: the rest would act on this computer.
        ("act", json!({ "do": "scene", "name": "none" })),
        ("act", json!({ "do": "macro", "id": 1 })),
        ("scene", json!({ "name": "none" })),
        ("retry", json!({ "device": device })),
    ];
    let (mut tried, mut fine, mut wrong) = (0, 0, vec![]);
    let mut now = before;
    for (path, good) in &bodies {
        // Each of these asks the system for its audio, which is slow.
        let enough = if *path == "part/sound" { 15 } else { usize::MAX };
        for body in std::iter::once(good.clone()).chain(broken(good)).take(enough) {
            let code = ask(&format!("/api/{path}"), &body);
            tried += 1;
            fine += (code == 200) as u32;
            if *path == "import" && code == 200 {
                // The device takes it afterwards: whoever asks now waits for it.
                let _ = s.request_profile(&device, service::ProfileOp::Load("none".into()));
            }
            if !matches!(code, 200 | 400 | 422 | 502) {
                wrong.push(format!("{path} {}: {code}", short(&body)));
            }
            let then = serde_json::to_value(s.export()).unwrap();
            if then == now {
                continue;
            }
            now = then;
            if matches!(code, 400 | 422) {
                wrong.push(format!("{path} {}: refused, but it is saved", short(&body)));
            }
            // What is saved can always be read.
            if let Err(e) = store::parse(&fs::read(dir.join("config.json")).unwrap()) {
                wrong.push(format!("{path} {}: {e}", short(&body)));
            }
        }
    }
    for (path, field) in [("pause", "on"), ("autostart", "on"), ("audio", "input")] {
        for v in junk().into_iter().filter(|v| !v.is_boolean()) {
            assert!(matches!(ask(&format!("/api/{path}"), &json!({ field: v })), 400 | 422), "{path} {v}");
        }
    }
    // The same is asked of a file as of the page.
    for (path, new) in [("/layout/home/0/width", json!(9)), ("/layout/home/0/id", json!("")), ("/layout", json!({ "": [] })), ("/devices/x/profiles", json!({ "": {} })), ("/devices/x/curves", json!({ "x\n": [1] })), ("/devices/x/curves/x", json!([])), ("/cameras/cameras/x/profiles", json!({ " ": {} }))] {
        let mut file = json!({ "version": 1, "devices": { "x": { "name": "x", "profiles": {}, "curves": { "x": [1] } } }, "layout": { "home": [{ "id": "x", "width": 1 }] }, "cameras": { "cameras": { "x": { "profiles": {} } } } });
        assert_eq!(ask("/api/import", &file), 200);
        let before = json!(s.export());
        // What comes before the wrong part is not left in.
        file["scenes"] = json!([{ "name": path, "sound": "x" }]);
        *file.pointer_mut(path).unwrap() = new;
        assert_eq!(ask("/api/import", &file), 422, "{path}");
        assert_eq!(json!(s.export()), before, "{path}");
    }
    let ui = serde_json::to_value(s.ui()).unwrap();
    for bad in broken(&ui) {
        // Neither turning on what was off, nor asking for new versions.
        if bad["off"] != ui["off"] && bad["off"].as_array().is_none_or(|o| o.len() < 2) || bad["updates"] == true {
            continue;
        }
        assert!(matches!(ask("/api/ui", &bad), 200 | 400 | 422), "{}", short(&bad));
    }
    println!("tried {tried}, {fine} accepted");
    assert!(wrong.is_empty(), "{} {wrong:#?}", wrong.len());
    assert!(fine > 20 && tried > 1000);
    // And after all that, it goes on as if nothing.
    let last = json!({ "device": device, "setting": "brightness", "value": 77 }).to_string();
    assert_eq!(post("/api/set", last.len(), last.as_bytes()).0, 200);
    let (code, state) = raw(format!("GET /api/state HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\n\r\n"), b"");
    let body = state.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let state: Value = serde_json::from_slice(&state[body..]).unwrap();
    let list = state["devices"][&device]["settings"].as_array().unwrap();
    assert_eq!((code, &list.iter().find(|s| s["id"] == "brightness").unwrap()["value"]), (200, &json!(77.0)));
    fs::remove_dir_all(dir).unwrap();
}

/// A generator of its own, always the same.
pub(crate) struct Dice(pub u64);

impl Dice {
    pub fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// The bytes of a macro, whatever they are, are read as something that is written the same, or as nothing.
#[test]
fn macro_bytes() {
    use macros::Event;
    use via_macros::Format;
    let mut dice = Dice(7);
    // Mostly what means something, so that some are whole.
    let likely = [1, 1, 2, 3, 4, 4, 5, 8, 0x0a, 0x11, 0x12, 0x14, 0xd1, 0xd5, 0xd9, 0xe1, b'a', b'Z', b'?', b'1', b'|', 0, 0xff];
    let (mut old, mut new) = ([0; 3], 0);
    for _ in 0..60_000 {
        let n = dice.next(9);
        let raw: Vec<u8> = (0..n).map(|_| if dice.next(8) == 0 { dice.next(256) as u8 } else { likely[dice.next(likely.len())] }).collect();
        for (i, f) in [Format::Old, Format::Digits, Format::Base255].into_iter().enumerate() {
            let Some(e) = via_macros::decode(&raw, f) else { continue };
            assert!(macros::check(&e).is_ok(), "{raw:?}");
            if e.iter().any(|e| matches!(e, Event::Wait { ms: 32_001.. })) {
                continue;
            }
            let b = via_macros::encode(&e, f, true).unwrap();
            // The zero is the end.
            assert!(!b.contains(&0), "{raw:?}");
            assert_eq!(via_macros::decode(&b, f).as_ref(), Some(&e), "{raw:?}");
            old[i] += 1;
        }
        if let Some(e) = macros::decode(&[&raw[..], &macros::PAD].concat()) {
            assert_eq!(macros::decode(&macros::encode(&e)), Some(e), "{raw:?}");
            new += 1;
        }
    }
    assert!(old.iter().all(|n| *n > 100) && new > 100, "{old:?} {new}");

    // The longest ones, made of anything that is valid.
    for round in 0..50 {
        let mut e = vec![];
        while e.len() < 1_990 {
            let (key, button) = (4 + dice.next(60) as u8, 1 + dice.next(5) as u8);
            match dice.next(4) {
                0 => e.extend([Event::Down { key }, Event::Up { key }]),
                1 => e.extend([Event::Press { button }, Event::Down { key }, Event::Release { button }, Event::Up { key }]),
                2 => e.push(Event::Wheel { up: round % 2 == 0 }),
                _ => e.push(Event::Wait { ms: 1 + dice.next(600) as u32 }),
            }
        }
        macros::check(&e).unwrap();
        assert_eq!(macros::decode(&macros::encode(&e)).as_ref(), Some(&e));
        for f in [Format::Digits, Format::Base255] {
            assert_eq!(via_macros::decode(&via_macros::encode(&e, f, true).unwrap(), f).as_ref(), Some(&e));
        }
    }
}

/// A list of macros is refused, or can be saved, read again and written to any device.
#[test]
fn macro_lists() {
    let good = json!([{ "id": 1, "name": "x", "events": [{ "t": "down", "key": 4 }, { "t": "wait", "ms": 5 }, { "t": "up", "key": 4 }] }, { "id": 2, "name": "y", "repeat": "held", "events": [{ "t": "press", "button": 1 }, { "t": "release", "button": 1 }, { "t": "wheel", "up": true }] }]);
    let mut all = broken(&good);
    for (i, field, values) in [(0, "/0/events/1/ms", vec![0, 1, 600_000, 600_001, u32::MAX as u64, u32::MAX as u64 + 1]), (0, "/0/id", vec![0, 1, 2, 12, 13, 255, 256]), (1, "/1/events/0/button", vec![0, 1, 2, 5, 6, 255]), (0, "/0/events/0/key", vec![0, 3, 4, 5, 0xe7, 0xe8, 255])] {
        for n in values {
            let mut v = good.clone();
            *v.pointer_mut(field).unwrap() = json!(n);
            // Together with whoever releases it.
            for (from, to) in [("/0/events/0/key", "/0/events/2/key"), ("/1/events/0/button", "/1/events/1/button")] {
                *v.pointer_mut(to).unwrap() = v.pointer(from).unwrap().clone();
            }
            all.extend([v.clone(), json!([v[i]])]);
        }
    }
    all.push(json!([{ "id": 1, "name": "x", "events": vec![json!({ "t": "wheel", "up": true }); 2_001] }]));
    let mut fine = 0;
    for v in &all {
        let _ = macros::join_waits(v);
        let _ = soft::parse(&json!({ "on": true, "macros": v }));
        match macros::parse(v, 12, true) {
            Err(e) => assert!(matches!(e, Error::Invalid(_))),
            Ok(list) => {
                fine += 1;
                assert_eq!(macros::parse(&json!(list), 12, true).unwrap(), list);
                for m in &list {
                    assert!((1..=12).contains(&m.id) && (1..=2_000).contains(&m.events.len()), "{}", short(v));
                    assert_eq!(macros::decode(&macros::encode(&m.events)).as_ref(), Some(&m.events), "{}", short(v));
                }
            }
        }
    }
    assert!(fine > 10 && fine < all.len() / 2, "{fine} of {}", all.len());
}

/// A saved file is read, or said to be wrong, and one edited by hand cannot stop the program.
#[test]
fn files() {
    let good = json!({ "version": 1, "devices": { "a": { "name": "x", "settings": { "brightness": 30 }, "profiles": { "x": { "brightness": 10 } }, "curves": { "x": [1.0] }, "original": { "brightness": 3 } } },
        "soft": { "on": true, "macros": [{ "id": 1, "name": "x", "events": [{ "t": "down", "key": 4 }, { "t": "up", "key": 4 }] }] }, "layout": { "home": [{ "id": "x", "width": 1 }] }, "ui": { "off": ["x"] } });
    let whole = good.to_string().into_bytes();
    let mut all: Vec<Vec<u8>> = broken(&good).iter().map(|v| v.to_string().into_bytes()).collect();
    all.extend(garbage());
    all.extend((0..whole.len()).map(|n| whole[..n].to_vec()));
    let mut dice = Dice(3);
    for _ in 0..3_000 {
        let mut b = whole.clone();
        for _ in 0..1 + dice.next(3) {
            let at = dice.next(b.len());
            b[at] = dice.next(256) as u8;
        }
        all.push(b);
    }
    let mut fine = 0;
    for b in all.iter().chain([&whole]) {
        let (r, held) = most(|| store::parse(b));
        assert!(held < 32 << 20, "{held}");
        let Ok(c) = r else { continue };
        fine += 1;
        let again = store::parse(&serde_json::to_vec(&c).unwrap()).unwrap();
        assert_eq!(json!(again), json!(c));
    }
    assert!(fine > 100 && fine < all.len(), "{fine} of {}", all.len());
    assert!((0..=255).all(|id| soft::trigger(id) >= soft::trigger(1)));
}

/// A keyboard that has two of whatever it is asked for, and repeats the rest.
#[derive(Default)]
struct Parrot(Cell<[u8; via::LEN]>);

impl via::Io for Parrot {
    fn write(&self, data: &[u8]) -> Result<()> {
        let mut b = [0; via::LEN];
        b[..data.len() - 1].copy_from_slice(&data[1..]);
        if matches!(b[0], 0x0c | 0x0d | 0x11) {
            b[1] = 2;
        }
        self.0.set(b);
        Ok(())
    }
    fn read(&self, ms: i32) -> Result<Option<[u8; via::LEN]>> {
        Ok((ms != 0).then_some(self.0.get()))
    }
}

/// The files that come from outside: a definition of a keyboard is either refused or gives keys with a place and a number, with little memory.
#[test]
fn definitions() {
    let good = json!({ "name": "x", "vendorId": "0x3434", "productId": "0x0a1b", "matrix": { "rows": 2, "cols": 4 },
        "layouts": { "labels": ["ISO"], "keymap": [["0,0", { "w": 2, "h": 1, "x": 0.5, "y": 0.25, "r": 15, "rx": 1, "ry": 1 }, "0,1\n\n\n0,1", { "d": true }, "0,2"], ["1,0\n\n\n\n\n\n\n\n\ne0", "0,1\n\n\n\n\n\n\n\n\ne"]] },
        "menus": ["qmk_rgblight", { "label": "Extras", "content": [{ "label": "Knob", "content": [{ "label": "Speed", "type": "range", "options": [0, 1000], "content": ["a", 0, 1] }, { "label": "Mode", "type": "dropdown", "options": ["One", ["Two", 5]], "content": ["b", 0, 3] }, { "label": "Wake", "type": "toggle", "options": [0, 1], "content": ["c", 0, 4] }] }] }] });
    let many = |n: usize, one: Value| Value::from(vec![one; n]);
    let mut all = broken(&good);
    let but = |path: &str, new: Value| {
        let mut v = good.clone();
        *v.pointer_mut(path).unwrap() = new;
        v
    };
    all.extend([
        but("/layouts/keymap", many(500, many(100, json!("1,1")))),
        but("/layouts/keymap", many(1, json!([{ "x": 360 }, { "x": 360 }, "0,0", "0,1"]))),
        but("/layouts/keymap/0/0", json!("1,1".repeat(20_000))),
        json!({ "name": "x", "vendorId": "0x3434", "productId": "0x0a1b", "matrix": { "rows": 16, "cols": 17 }, "layouts": { "keymap": [["0,0", "15,16"]] } }),
        but("/matrix", json!({ "rows": 255, "cols": 1 })),
        but("/menus/1/content/0/content", (0..15_000).map(|i| json!({ "label": format!("Row {i}"), "type": "toggle", "content": ["a", i / 250, i % 250, 7] })).collect()),
        but("/menus/1/content/0/content/1/options", (0..70_000).map(|i| json!(i.to_string())).collect()),
        but("/menus/1/content/0/content/1/options", json!([["Far", 256], ["Near", 255]])),
    ]);
    let folder = std::env::temp_dir().join(format!("allperipheral-definitions-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let mut fine = 0;
    for v in &all {
        let (r, held) = most(|| via_layout::import(&folder, "3434-0a1b", v, false));
        assert!(held < 32 << 20, "{held} bytes for {}", short(v));
        let kept = via_layout::load(&folder, 0x3434, 0x0a1b);
        if r.is_err() {
            assert!(matches!(r, Err(Error::Invalid(_))) && kept.is_none(), "{r:?} {}", short(v));
            continue;
        }
        fine += 1;
        let l = kept.unwrap().unwrap();
        fs::remove_dir_all(&folder).unwrap();
        let ids: BTreeSet<u8> = l.keys.iter().map(|k| l.id(k)).collect();
        assert!(!ids.contains(&0) && l.keys.iter().all(|k| [k.x, k.y, k.w, k.h].iter().all(|n| (0.0..=100.0).contains(n))), "{}", short(v));
        assert_eq!(ids.len(), l.keys.len());
        assert!(l.menus.len() <= 300, "{}", l.menus.len());
        // It can be used.
        let count = ids.len();
        let settings = via::fake_with(Parrot::default(), l).read().unwrap();
        assert!(settings.iter().any(|s| matches!(&s.kind, Kind::KeyMap { keys, .. } if keys.len() >= count)), "{}", short(v));
        // The value takes one byte.
        assert!(settings.iter().all(|s| !matches!(&s.kind, Kind::Choice { options: o } if s.id.starts_with("menu") && o.iter().any(|o| o.value.as_u64().is_none_or(|v| v > 255)))));
    }
    assert!(fine > 50 && fine < all.len(), "{fine} of {}", all.len());
}
