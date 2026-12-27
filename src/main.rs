// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use allperipheral::{controllers, service::Service, sound, store::{self, Store}, tray, web::{self, Applied, Web}};
use std::{error::Error, ffi::OsString, fs, io::{self, Write}, path::{Path, PathBuf}, sync::mpsc::channel, thread::{self, sleep}, time::Duration};

fn main() -> Result<(), Box<dyn Error>> {
    // Before the rest, which could be the name of a scene.
    if let Some(name) = scene_asked(std::env::args_os()) {
        std::process::exit(scene(&name));
    }
    if let Some(asked) = set_asked(std::env::args_os()) {
        std::process::exit(set(&asked));
    }
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    if has("--status") {
        std::process::exit(status());
    }
    // The uninstaller asks for it once the program is closed: what is written outside its folders.
    if has("--uninstall") {
        let hidden = store::dir().and_then(|d| Store::open(d.join("config.json"))).map_err(|e| e.to_string()).and_then(|s| controllers::clean(s).map_err(|e| e.to_string()));
        return sound::clean().map_err(|e| e.to_string()).and(hidden).map_err(Into::into);
    }
    // `--restore` goes back to the last copy of the settings, or to the one that follows it.
    let restore = std::env::args_os().skip_while(|a| a != "--restore").nth(1).filter(|a| !a.to_string_lossy().starts_with("--")).map(PathBuf::from);
    let r = if has("--restore") { quit().and_then(|()| run(has("--background"), Some(restore.as_deref()))) } else if has("--quit") { quit() } else { run(has("--background"), None) };
    if let Err(e) = &r
        && !has("--background")
        && !has("--quit")
    {
        tray::alert("AllPeripheral could not start.", &e.to_string());
    }
    r
}

/// What follows `--scene`, empty if nothing does.
fn scene_asked(mut args: impl Iterator<Item = OsString>) -> Option<String> {
    args.find(|a| a == "--scene").map(|_| args.next().unwrap_or_default().to_string_lossy().trim().into())
}

/// What follows `--set`: the device, the setting and what to change it to.
fn set_asked(args: impl Iterator<Item = OsString>) -> Option<Vec<String>> {
    let mut args = args.skip_while(|a| a != "--set");
    args.next().map(|_| args.map(|a| a.to_string_lossy().trim().into()).collect())
}

/// The address of the running copy, if there is one.
fn running() -> io::Result<Option<String>> {
    let dir = store::dir()?;
    if lock(&dir)?.try_lock().is_ok() {
        return Ok(None);
    }
    address(&dir.join("address")).map(Some)
}

/// Prints the devices of the running copy. The numbers are those of `scene`.
fn status() -> i32 {
    let all = match running().and_then(|url| url.map(|u| web::status(&u)).transpose()) {
        Ok(Some(all)) => all,
        Ok(None) => {
            eprintln!("AllPeripheral is not running. Open it again.");
            return 2;
        }
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    // Whoever reads it can have closed the pipe.
    if writeln!(io::stdout(), "{all}").is_ok() { 0 } else { 1 }
}

/// Applies a scene in the running copy. The README says what each number means.
fn scene(name: &str) -> i32 {
    let r = running().and_then(|url| url.map(|url| web::scene(&url, name)).transpose());
    // The running copy has already shown a failure.
    ended(name, r, "There is no scene with that name.", "The scene could not be applied.", true)
}

/// Changes a setting in the running copy, and prints the value it has now. The numbers are those of `scene`.
fn set(asked: &[String]) -> i32 {
    let [device, setting, to @ ..] = asked else { return ended("--set", Ok(Some(Applied::Unknown)), "It needs a device, a setting and a value.", NOT_SET, false) };
    let r = running().and_then(|url| url.map(|url| web::set(&url, device, setting, to)).transpose());
    let (r, why) = match r {
        Ok(Some(Err(why))) => (Ok(Some(Applied::Unknown)), why),
        Ok(Some(Ok((how, now)))) => {
            if how == Applied::Done {
                let _ = writeln!(io::stdout(), "{now}");
            }
            (Ok(Some(how)), String::new())
        }
        Ok(None) => (Ok(None), String::new()),
        Err(e) => (Err(e), String::new()),
    };
    ended(device, r, &why, NOT_SET, false)
}

const NOT_SET: &str = "The setting could not be changed.";

/// Says how an order ended and gives its number. `seen`: whether the running copy shows its failures.
fn ended(name: &str, r: io::Result<Option<Applied>>, unknown: &str, heading: &'static str, seen: bool) -> i32 {
    let (code, why, shown) = match r {
        Ok(Some(Applied::Done)) => return 0,
        Ok(Some(Applied::Failed(e))) => (1, e, seen),
        Ok(Some(Applied::Slow)) => (4, "It is taking long. AllPeripheral goes on with it.".into(), true),
        Ok(Some(Applied::Unknown)) => (3, unknown.into(), false),
        Ok(None) => (2, "AllPeripheral is not running. Open it again.".into(), false),
        Err(e) => (1, e.to_string(), false),
    };
    eprintln!("{name}: {why}");
    if !shown && unheard() {
        // A scheduled task can run where nobody sees it to close it.
        let (tx, rx) = channel();
        thread::spawn(move || {
            tray::alert(heading, &why);
            let _ = tx.send(());
        });
        let _ = rx.recv_timeout(Duration::from_secs(60));
    }
    code
}

/// Whether what is printed goes nowhere, as when it is started from a shortcut.
#[cfg(windows)]
fn unheard() -> bool {
    use std::os::windows::io::AsRawHandle;
    matches!(io::stderr().as_raw_handle() as isize, 0 | -1)
}

#[cfg(not(windows))]
fn unheard() -> bool {
    false
}

/// A copy that has just started takes a moment to write it.
fn address(path: &Path) -> io::Result<String> {
    for _ in 0..30 {
        if let Ok(a) = fs::read_to_string(path) {
            return Ok(a);
        }
        sleep(Duration::from_millis(100));
    }
    fs::read_to_string(path)
}

/// The system releases the lock when the process ends, even if it crashes.
fn lock(dir: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lock"))
}

fn quit() -> Result<(), Box<dyn Error>> {
    let dir = store::dir()?;
    let lock = lock(&dir)?;
    if lock.try_lock().is_ok() {
        return Ok(());
    }
    web::quit(&address(&dir.join("address"))?)?;
    // The system releases the lock once the other process is gone.
    for _ in 0..300 {
        if lock.try_lock().is_ok() {
            return Ok(());
        }
        sleep(Duration::from_millis(100));
    }
    Err("the running copy does not close".into())
}

/// `restore`, to put back a copy of the settings first.
fn run(background: bool, restore: Option<Option<&Path>>) -> Result<(), Box<dyn Error>> {
    let dir = store::dir()?;
    let lock = lock(&dir)?;
    let file = dir.join("address");
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) if restore.is_none() => {
            if !background {
                web::open(&address(&file)?)?;
            }
            return Ok(());
        }
        Err(fs::TryLockError::WouldBlock) => return Err("the running copy does not close".into()),
        Err(fs::TryLockError::Error(e)) => return Err(e.into()),
    }
    // The one from last time leads nowhere.
    let _ = fs::remove_file(&file);
    let web = Web::bind()?;
    store::write_atomic(&file, web.url().as_bytes())?;
    tray::hold();
    let settings = dir.join("config.json");
    if let Some(from) = restore {
        store::restore(&settings, from)?;
    }
    let service = Service::start(Store::open(settings)?);
    // Without a browser the service is still useful.
    if !background && let Err(e) = tray::open(&web.url()) {
        eprintln!("could not open the browser: {e}");
    }
    let (url, me) = (web.url(), service.clone());
    thread::spawn(move || web.run(me));
    // macOS only allows an icon in the main thread.
    tray::run(url, service)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_the_scene_is_whatever_follows() {
        let asked = |args: &[&str]| scene_asked(args.iter().map(OsString::from));
        assert_eq!(asked(&["allperipheral", "--quit"]), None);
        assert_eq!(asked(&["x", "--scene", "Película \"1\" "]).as_deref(), Some("Película \"1\""));
        assert_eq!(asked(&["x", "--scene", "--quit"]).as_deref(), Some("--quit"));
        assert_eq!(asked(&["x", "--scene"]).as_deref(), Some(""));
        let asked = |args: &[&str]| set_asked(args.iter().map(OsString::from));
        assert_eq!(asked(&["x", "--status"]), None);
        assert_eq!(asked(&["x", "--set"]), Some(vec![]));
        assert_eq!(asked(&["x", "--set", "Mouse ñ", "dpi", "-100"]).unwrap(), ["Mouse ñ", "dpi", "-100"]);
    }
}
