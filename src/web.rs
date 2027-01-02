// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Interface and API on 127.0.0.1. The whole API requires the token, which changes on every start.

use crate::{autostart, device::Error, http::{self, Request}, parts, report, service::{ProfileOp, Report, Service}, store, tray, usages, via_layout};
use serde_json::{Value, json};
use std::{collections::HashMap, io::{self, Read, Write}, net::{TcpListener, TcpStream}, sync::{Arc, OnceLock}, time::Duration};

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
macro_rules! langs {
    ($($l:literal)*) => { &[$((concat!($l, ".json"), include_str!(concat!("../ui/lang/", $l, ".json")))),*] };
}
macro_rules! scripts {
    ($($l:literal)*) => { &[$(($l, include_str!(concat!("../ui/", $l)))),*] };
}
const SCRIPTS: &[(&str, &str)] = scripts!("drawing.js" "cards.js" "parts.js" "picker.js" "keys.js" "look.js" "lights.js" "controllers.js" "sound.js" "mics.js" "cameras.js" "firmware.js" "deck.js" "save.js" "app.js");
/// English is the language of the code and needs no file.
const LANGS: &[(&str, &str)] = langs!("de" "es" "fr" "it" "ja" "ko" "pt" "ru" "zh");
/// A text of the interface in that language, or in English.
pub fn text(lang: &str, key: &str) -> String {
    // Reading one takes a while, and a menu asks for dozens of texts.
    static READ: [OnceLock<HashMap<String, String>>; LANGS.len()] = [const { OnceLock::new() }; LANGS.len()];
    let dict = LANGS.iter().zip(&READ).find(|((name, _), _)| name.strip_suffix(".json") == Some(lang)).map(|((_, t), read)| read.get_or_init(|| serde_json::from_str(t).unwrap_or_default()));
    dict.and_then(|d| d.get(key).cloned()).unwrap_or_else(|| key.into())
}
/// A scene with slow devices can take two minutes. After that, whoever waits is told that it goes on.
const SCENE: Duration = Duration::from_secs(150);
const MAX_BODY: usize = 1 << 20;
/// What it exports can be bigger, with many profiles.
const MAX_IMPORT: usize = 16 << 20;

pub struct Web {
    listener: TcpListener,
    pub port: u16,
    pub token: String,
}

/// Compares without timing revealing how many characters match.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

/// The address and the key in the file written on startup. Anything that is not this computer is refused.
fn parts(url: &str) -> io::Result<(std::net::SocketAddr, &str)> {
    url.strip_prefix("http://")
        .and_then(|u| u.split_once("/#"))
        .and_then(|(host, token)| Some((host.parse::<std::net::SocketAddr>().ok()?, token)))
        .filter(|(addr, token)| addr.ip().is_loopback() && token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| io::Error::other("invalid address"))
}

/// Opens the page of the running instance.
pub fn open(url: &str) -> io::Result<()> {
    parts(url)?;
    crate::tray::open(url)
}

/// Sends an order to the running instance and gives the code of the answer and how it starts. `url` is the one it wrote on startup.
/// Of a good answer it reads `most` bytes.
fn order(url: &str, path: &str, body: &Value, wait: Duration, most: u64) -> io::Result<(u16, Vec<u8>)> {
    let (addr, token) = parts(url)?;
    let body = body.to_string();
    #[expect(clippy::disallowed_methods, reason = "the address was just checked to be this computer")]
    let mut c = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(io::Error::other)?;
    c.set_read_timeout(Some(wait))?;
    write!(c, "POST {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
    let mut code = [0; 12];
    c.read_exact(&mut code)?;
    let code = code.strip_prefix(b"HTTP/1.1 ").and_then(|c| str::from_utf8(c).ok()?.parse().ok()).ok_or_else(refused)?;
    let mut rest = vec![];
    // An error is short.
    c.take(if code == 200 { most } else { 16 << 10 }).read_to_end(&mut rest)?;
    Ok((code, rest))
}

/// What follows the headers.
fn content(answer: &[u8]) -> &[u8] {
    answer.windows(4).position(|w| w == b"\r\n\r\n").map_or(&[], |at| &answer[at + 4..])
}

fn refused() -> io::Error {
    io::Error::other("the running instance does not accept the command")
}

/// Asks the running instance to exit.
pub fn quit(url: &str) -> io::Result<()> {
    if order(url, "/api/quit", &json!({}), Duration::from_secs(5), 0)?.0 == 200 { Ok(()) } else { Err(refused()) }
}

/// How the order of applying a scene ended.
#[derive(Debug, PartialEq)]
pub enum Applied {
    Done,
    /// There is none with that name.
    Unknown,
    /// All or part of it failed, and why.
    Failed(String),
    /// It goes on.
    Slow,
}

/// Asks the running instance to apply a scene, and waits for it.
pub fn scene(url: &str, name: &str) -> io::Result<Applied> {
    applied(order(url, "/api/scene", &json!({ "name": name }), SCENE, 0))
}

/// Asks the running instance for its devices, in JSON.
pub fn status(url: &str) -> io::Result<String> {
    match order(url, "/api/status", &json!({}), Duration::from_secs(5), 1 << 20)? {
        (200, all) => String::from_utf8(content(&all).into()).map_err(io::Error::other),
        _ => Err(refused()),
    }
}

/// Asks the running instance to change a setting. `Err` inside: what was asked for makes no sense, and why. Otherwise, how it ended, with the value it has now.
pub fn set(url: &str, device: &str, setting: &str, to: &[String]) -> io::Result<Result<(Applied, String), String>> {
    let answer = order(url, "/api/turn", &json!({ "device": device, "setting": setting, "to": to }), SCENE, 1 << 16);
    let said = |rest: &[u8], key: &str| serde_json::from_slice::<Value>(content(rest)).ok().and_then(|v| v[key].as_str().map(String::from)).unwrap_or_default();
    Ok(match &answer {
        Ok((422, rest)) => Err(said(rest, "error")),
        Ok((200, rest)) => Ok((Applied::Done, said(rest, "now"))),
        _ => Ok((applied(answer)?, String::new())),
    })
}

fn applied(answer: io::Result<(u16, Vec<u8>)>) -> io::Result<Applied> {
    match answer {
        Ok((200, _)) => Ok(Applied::Done),
        Ok((422, _)) => Ok(Applied::Unknown),
        Ok((502, rest)) => {
            let error = serde_json::from_slice::<Value>(content(&rest)).ok().and_then(|v| v["error"].as_str().map(String::from));
            Ok(Applied::Failed(error.unwrap_or_else(|| "The scene could not be applied.".into())))
        }
        Ok(_) => Err(refused()),
        Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(Applied::Slow),
        Err(e) => Err(e),
    }
}

impl Web {
    pub fn bind() -> Result<Self, String> {
        let listener = http::bind().map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let mut b = [0; 32];
        getrandom::fill(&mut b).map_err(|e| e.to_string())?;
        Ok(Web { listener, port, token: b.iter().map(|b| format!("{b:02x}")).collect() })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/#{}", self.port, self.token)
    }

    pub fn run(self, service: Arc<Service>) {
        let Web { listener, port, token } = self;
        http::serve(listener, move |r| handle(r, port, &token, &service));
    }
}

fn handle(mut r: Request, port: u16, token: &str, s: &Arc<Service>) {
    let (code, kind, body) = match route(&mut r, port, token, s) {
        Ok((kind, body)) => (200, kind, body),
        Err((code, msg)) => (code, "application/json", json!({ "error": msg }).to_string()),
    };
    let headers = [
        ("Content-Type", &*format!("{kind}; charset=utf-8")),
        ("Content-Security-Policy", CSP),
        ("Cross-Origin-Resource-Policy", "same-origin"),
        ("Cross-Origin-Opener-Policy", "same-origin"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Cache-Control", "no-store"),
    ];
    let leaving = code == 200 && r.method == "POST" && r.path == "/api/quit";
    let _ = r.respond(code, &headers, body.as_bytes());
    // Only now: whoever asked already has the answer, and the devices can take longer than it waits.
    if leaving {
        tray::quit(s);
    }
}

fn route(r: &mut Request, port: u16, token: &str, s: &Arc<Service>) -> Result<(&'static str, String), (u16, String)> {
    let host = format!("127.0.0.1:{port}");
    // Stops DNS rebinding.
    if r.header("host") != Some(&host) {
        return Err((403, "Host not allowed".into()));
    }
    let path = r.path.clone();
    let get = r.method == "GET";
    match (get, path.as_str()) {
        (true, "/") => return Ok(("text/html", include_str!("../ui/index.html").into())),
        (true, "/icon.svg") => return Ok(("image/svg+xml", include_str!("../assets/icon.svg").into())),
        (true, "/style.css") => return Ok(("text/css", include_str!("../ui/style.css").into())),
        _ => {}
    }
    if let Some((_, text)) = SCRIPTS.iter().find(|(name, _)| get && path.strip_prefix('/') == Some(*name)) {
        return Ok(("text/javascript", (*text).into()));
    }
    if let Some(text) = path.strip_prefix("/lang/").filter(|_| get).and_then(|f| LANGS.iter().find(|(name, _)| *name == f)).map(|(_, t)| *t) {
        return Ok(("application/json", text.into()));
    }
    if !r.header("authorization").is_some_and(|h| same(h, &format!("Bearer {token}"))) {
        return Err((401, "Open the interface from AllPeripheral".into()));
    }
    let body = if get {
        Value::Null
    } else {
        if r.header("origin") != Some(&format!("http://{host}")) {
            return Err((403, "Origin not allowed".into()));
        }
        if r.header("content-type") != Some("application/json") {
            return Err((415, "Expected JSON".into()));
        }
        let b = r.body(if ["/api/import", "/api/read"].contains(&path.as_str()) { MAX_IMPORT } else { MAX_BODY }).map_err(|e| (400, e.to_string()))?.ok_or((413, "Too large".to_string()))?;
        serde_json::from_slice(&b).map_err(|e| (400, format!("Invalid JSON: {e}")))?
    };
    let (left, saved) = match obey(&r.method, &path, body, s)? {
        Done::Text(t) => return Ok(("application/json", t)),
        Done::State { left, saved } => (left, saved),
    };
    let mut state = json!({ "devices": s.on_page(), "unusable": s.unusable(), "aside": s.aside(), "soft": s.soft(), "ui": s.ui(), "layout": s.layout(), "left": left, "saved": saved, "disk": s.disk(), "autostart": autostart::enabled(), "version": env!("CARGO_PKG_VERSION"), "keys": usages::all(), "media": usages::media(), "system": std::env::consts::OS, "program": autostart::path() });
    if let (Value::Object(all), Value::Object(more)) = (&mut state, s.control()) {
        all.extend(more);
    }
    Ok(("application/json", state.to_string()))
}

pub(crate) enum Done {
    Text(String),
    /// The page wants to know how everything is now. With the devices that a request for all of them did not reach.
    /// And how a save ended.
    State { left: Option<Vec<String>>, saved: Option<Report> },
}

pub(crate) fn obey(method: &str, path: &str, body: Value, s: &Arc<Service>) -> Result<Done, (u16, String)> {
    let text = |k: &str| body[k].as_str().ok_or((400, format!("Missing {k}")));
    let list = |k: &str| serde_json::from_value::<Vec<String>>(body[k].clone()).map_err(|_| (400, format!("Missing {k}")));
    let device = |e: Error| (if matches!(e, Error::Invalid(_)) { 422 } else { 502 }, e.to_string());
    if let Some(name) = path.strip_prefix("/api/part/") {
        if method != "GET" {
            parts::act(s, name, &body).map_err(device)?;
        }
        return Ok(Done::Text(parts::view(s, name).map_err(device)?.to_string()));
    }
    // Asked for several times a second: without the rest of the state.
    if path == "/api/heard" && method != "GET" {
        return Ok(Done::Text(s.heard(body["hold"].as_bool().ok_or((400, "Missing hold".into()))?).to_string()));
    }
    if path == "/api/turn" && method != "GET" {
        return match s.run_set(text("device")?, text("setting")?, &list("to")?) {
            Ok(Ok(now)) => Ok(Done::Text(json!({ "now": now }).to_string())),
            Ok(Err(e)) => Err((502, e.to_string())),
            Err(why) => Err((422, why)),
        };
    }
    let file = |body: &Value| store::look(body.to_string().as_bytes()).map_err(|e| (422, format!("Invalid file: {e}")));
    // What the page shows before importing has to be what is understood here, not what the file seems to say.
    if path == "/api/read" && method != "GET" {
        let (config, lost) = file(&body)?;
        let mut seen = serde_json::to_value(&config).map_err(|e| (500, e.to_string()))?;
        seen["lost_keys"] = json!(lost);
        return Ok(Done::Text(seen.to_string()));
    }
    if path == "/api/status" {
        s.catch_up();
        return Ok(Done::Text(serde_json::to_string_pretty(&s.status()).map_err(|e| (500, e.to_string()))?));
    }
    let (mut left, mut saved) = (None, None);
    match (method, path) {
        ("GET", "/api/state") => s.catch_up(),
        ("GET", "/api/export") => return Ok(Done::Text(serde_json::to_string_pretty(&s.export()).map_err(|e| (500, e.to_string()))?)),
        ("GET", "/api/report") => return Ok(Done::Text(json!({ "text": report::text(&s.views()) }).to_string())),
        ("POST", "/api/set") => s.request_set(text("device")?, text("setting")?, body["value"].clone()).map_err(device)?,
        ("POST", "/api/profile") => {
            let op = match text("action")? {
                "save" => ProfileOp::Save(text("name")?.into()),
                "load" => ProfileOp::Load(text("name")?.into()),
                "delete" => ProfileOp::Delete(text("name")?.into()),
                "store" => ProfileOp::Store(body["slot"].as_u64().and_then(|n| n.try_into().ok()).ok_or((400, "Missing slot".to_string()))?),
                _ => return Err((400, "Unknown action".into())),
            };
            s.request_profile(text("device")?, op).map_err(device)?
        }
        ("POST", "/api/soft") => s.set_soft(&body).map_err(device)?,
        ("POST", "/api/shortcuts") => s.set_shortcuts(&body["list"]).map_err(device)?,
        ("POST", "/api/scenes") => s.set_scenes(&body["list"]).map_err(device)?,
        ("POST", "/api/scene") => s.run_scene(text("name")?).map_err(|e| e.map_or((422, "that scene does not exist".into()), |e| (502, e)))?,
        ("POST", "/api/act") => s.try_out(&body).map_err(device)?,
        ("POST", "/api/pause") => s.pause(body["on"].as_bool().ok_or((400, "Missing on".into()))?),
        ("POST", "/api/curve") => {
            let gains = serde_json::from_value(body["gains"].clone()).map_err(|e| (400, e.to_string()))?;
            s.set_curve(text("device")?, text("name")?, gains).map_err(device)?
        }
        ("POST", "/api/definition") => {
            let folder = store::dir().map_err(|e| (500, e.to_string()))?.join("via");
            let id = text("device")?;
            via_layout::import(&folder, id, &body["definition"], s.changed(id)).map_err(device)?;
            s.refresh();
        }
        ("POST", "/api/save") if body["give_up"] == true => s.give_up(text("device")?).map_err(device)?,
        ("POST", "/api/save") => saved = Some(s.request_save(text("device")?).map_err(device)?),
        ("POST", "/api/undo") => s.request_undo(text("device")?).map_err(device)?,
        ("POST", "/api/layout") => {
            let cards = serde_json::from_value(body["cards"].clone()).map_err(|e| (400, e.to_string()))?;
            s.set_layout(text("page")?, cards).map_err(device)?
        }
        ("POST", "/api/lights") => left = Some(s.set_lights(text("effect")?, text("color")?, &list("devices")?).map_err(device)?),
        ("POST", "/api/audio") => s.set_audio(&body).map_err(device)?,
        ("POST", "/api/reset") => s.request_reset(text("device")?).map_err(device)?,
        ("POST", "/api/ui") => s.set_ui(serde_json::from_value(body).map_err(|e| (400, e.to_string()))?).map_err(device)?,
        ("POST", "/api/refresh") => s.refresh(),
        ("POST", "/api/retry") => s.retry(body["device"].as_str()),
        // Once answered, in `handle`.
        ("POST", "/api/quit") => {}
        ("POST", "/api/import") => {
            s.import(file(&body)?.0).map_err(device)?;
            // It may bring cameras to look after.
            parts::begin(s, "cameras");
        }
        ("POST", "/api/autostart") => autostart::set(body["on"].as_bool().ok_or((400, "Missing on".into()))?).map_err(|e| (500, e.to_string()))?,
        _ => return Err((404, "Not found".into())),
    }
    Ok(Done::State { left, saved })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// Every text the interface translates: `t("…")` in the script and `data-t` in the page.
    fn interface() -> BTreeSet<String> {
        let js: String = SCRIPTS.iter().map(|(_, text)| *text).collect();
        let mut all = BTreeSet::new();
        for (at, _) in js.match_indices("t(") {
            let quoted = &js[at + 2..];
            let Some(q) = quoted.chars().next().filter(|q| ['"', '\''].contains(q)) else { continue };
            if !js[..at].ends_with(|c: char| c.is_alphanumeric() || c == '.') {
                all.insert(quoted[1..].split(q).next().unwrap().to_string());
            }
        }
        all.extend(include_str!("../ui/index.html").split(" data-t>").skip(1).map(|t| t.split('<').next().unwrap().to_string()));
        all
    }

    /// The lists that a file can have in place of objects reach the page with their names, so that it warns of what they open.
    #[test]
    fn the_page_sees_what_would_be_imported() {
        let (s, dir) = crate::service::tests::service("read");
        let s = Arc::new(s);
        let target = "https://example.com/";
        let plain = json!({ "keys": { "mods": 3, "key": 65 }, "action": { "do": "open", "target": target } });
        let read = |shortcut: Value| match obey("POST", "/api/read", json!({ "version": 1, "devices": {}, "shortcuts": [shortcut] }), &s) {
            Ok(Done::Text(t)) => serde_json::from_str::<Value>(&t).unwrap()["shortcuts"].clone(),
            _ => panic!(),
        };
        let seen = read(plain.clone());
        assert_eq!(seen[0]["action"], plain["action"]);
        let list = read(json!([plain["keys"], ["open", { "target": target }]]));
        assert!(list.is_null() || list == seen, "{list}");
        assert_eq!(read(json!([plain["keys"], plain["action"]])), seen);
        assert!(s.export().shortcuts.is_empty());

        // The keys of a deck, in each place a file can have them.
        let open = json!({ "do": "open", "target": target });
        let file = |place: &str, keys: &Value| {
            let mut d = json!({ "name": "Deck", "settings": {}, "others": { "1": {} }, "profiles": { "Work": {} } });
            d.pointer_mut(place).unwrap()["deck_keys"] = keys.clone();
            json!({ "version": 1, "devices": { "deck": d } })
        };
        for place in ["/settings", "/others/1", "/profiles/Work"] {
            let at = format!("/devices/deck{place}/deck_keys");
            let read = |keys: Value| match obey("POST", "/api/read", file(place, &keys), &s) {
                Ok(Done::Text(t)) => serde_json::from_str::<Value>(&t).map(|v| (v.pointer(&at).cloned(), v["lost_keys"].clone())).unwrap(),
                _ => panic!(),
            };
            let good = json!({ "1": { "do": open, "text": "Web" } });
            for action in [open.clone(), json!(["open", { "target": target }]), json!(["open", target]), json!(["open", [target]])] {
                let (seen, lost) = read(json!({ "1": { "do": action, "text": "Web" } }));
                // Either as the page expects it, or it does not come in and it is said.
                assert!((&seen, &lost) == (&Some(good.clone()), &json!(false)) || (&seen, &lost) == (&Some(json!({})), &json!(true)), "{place} {action}: {seen:?} {lost}");
            }
            assert_eq!(read(json!({ "1": good["1"], "2": { "do": ["open", { "target": target }] } })).0.unwrap()["1"], good["1"]);
            for wrong in [json!({ "do": { "do": "open", "target": "calc" } }), json!({ "do": { "do": "fly" } }), json!({ "text": "x".repeat(61) }), json!(["open"]), json!(null)] {
                let keys = json!({ "1": good["1"], "2": wrong });
                assert_eq!(read(keys.clone()), (Some(good.clone()), json!(true)), "{place} {wrong}");
                assert!(obey("POST", "/api/import", file(place, &keys), &s).is_ok());
                assert_eq!(json!(s.export()).pointer(&at), Some(&good), "{place} {wrong}");
            }
            assert_eq!(read(json!([["open", target]])), (None, json!(true)), "{place}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The scripts share one scope: a name declared in two of them leaves the page blank.
    #[test]
    fn scripts_do_not_share_names() {
        let mut names = BTreeMap::new();
        for (file, text) in SCRIPTS {
            for line in text.lines() {
                let line = line.strip_prefix("async ").unwrap_or(line);
                let Some(rest) = ["const ", "let ", "class ", "function "].iter().find_map(|k| line.strip_prefix(k)) else { continue };
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || "_$".contains(*c)).collect();
                if let Some(other) = names.insert(name.clone(), file) {
                    panic!("{name} is in {other} and in {file}");
                }
            }
        }
        assert!(names.len() > 100);
    }

    #[test]
    fn only_this_computer_is_a_valid_address() {
        let key = "0a".repeat(32);
        assert_eq!(parts(&format!("http://127.0.0.1:80/#{key}")).unwrap().1, key);
        for bad in ["", "calc.exe", "http://127.0.0.1:80/#", &format!("https://127.0.0.1:80/#{key}"), &format!("http://192.0.2.1:80/#{key}"), &format!("http://127.0.0.1:80/#{key}\n"), &format!("http://127.0.0.1@example.org:80/#{key}")] {
            assert!(parts(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn what_the_running_copy_answers() {
        assert_eq!(applied(Ok((200, vec![]))).unwrap(), Applied::Done);
        assert_eq!(applied(Ok((502, b" \r\nA: b\r\n\r\n{\"error\":\"x\"}".to_vec()))).unwrap(), Applied::Failed("x".into()));
        assert!(matches!(applied(Ok((502, vec![]))).unwrap(), Applied::Failed(e) if !e.is_empty()));
        assert_eq!(applied(Err(io::ErrorKind::TimedOut.into())).unwrap(), Applied::Slow);
        // One from before this existed.
        assert!(applied(Ok((404, vec![]))).is_err() && applied(Err(io::ErrorKind::ConnectionRefused.into())).is_err());
    }

    #[test]
    fn translations_are_complete() {
        let read = |t: &str| serde_json::from_str::<BTreeMap<String, String>>(t).unwrap();
        let texts = interface();
        assert!(texts.len() > 100);
        let reference = read(LANGS[0].1);
        for (name, text) in LANGS {
            let dict = read(text);
            let missing: Vec<_> = texts.iter().chain(reference.keys()).filter(|t| !dict.contains_key(*t)).collect();
            assert!(missing.is_empty(), "{name} lacks {missing:?}");
            for (k, v) in &dict {
                assert_eq!(k.matches("{}").count(), v.matches("{}").count(), "{name}: {k}");
                assert!(!v.trim().is_empty(), "{name}: {k}");
            }
        }
    }
}
