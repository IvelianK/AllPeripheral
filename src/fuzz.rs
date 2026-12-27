// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! What nobody should send, always the same: broken answers to every model of every table, impossible values to every setting,
//! and broken orders, files, definitions and macros.

use crate::{catalog::{Hostile, Say, tables}, device::*, service};
use serde_json::{Value, json};
use std::{alloc::{GlobalAlloc, Layout, System}, cell::Cell, collections::{BTreeMap, BTreeSet}, panic::{AssertUnwindSafe, catch_unwind}};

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
    }
}

/// Values that no setting of its kind can take.
fn bad(s: &Setting) -> Vec<Value> {
    // NaN and the infinities do not exist in JSON: they turn into null.
    let mut out = vec![json!(null), json!("x"), json!(f64::NAN), json!([[]])];
    let huge = || json!((0..10_000).collect::<Vec<_>>());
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
            out.extend([json!(1e300), json!(-1), json!(0.5), json!(u64::MAX), json!({}), huge(), json!("y".repeat(70_000))]);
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
                out.extend([json!("nothing"), json!(""), json!(5), json!(null), json!("ñ"), json!(format!("{combo}zzzz")), json!(format!("{combo}ñé")), json!("0".repeat(70_000))].map(|f| json!({ &id: { "n": f } })));
                out.push(json!({ id: 5 }));
            }
        }
        Kind::Macros { max, .. } => {
            let one = |id: u32, name: &str, events: Value| json!({ "id": id, "name": name, "events": events });
            let tap = || json!([{ "t": "down", "key": 4 }, { "t": "up", "key": 4 }]);
            out.extend([json!({}), json!([one(0, "x", tap())]), json!([one(*max as u32 + 1, "x", tap())]), json!([one(257, "x", tap())]), json!([one(1, "x", tap()), one(1, "x", tap())])]);
            out.extend([json!([]), json!([{ "t": "down", "key": 4 }]), json!([{ "t": "wait", "ms": 0 }]), json!([{ "t": "wait", "ms": u32::MAX }]), json!([{ "t": "wait", "ms": 1u64 << 32 }]), json!(vec![json!({ "t": "wheel", "up": true }); 20_000])].map(|e| json!([one(1, "x", e)])));
            out.push(json!([one(1, &"x".repeat(70_000), tap())]));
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
                    let asks = table == 5 || s.id.starts_with("aula_");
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
