// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use allperipheral::{controllers, service::Service, sound, store::{self, Store}, tray, web::{self, Applied, Web}};
use std::{error::Error, ffi::OsString, fs, io, path::Path, sync::mpsc::channel, thread::{self, sleep}, time::Duration};

fn main() -> Result<(), Box<dyn Error>> {
    // Before the rest, which could be the name of a scene.
    if let Some(name) = scene_asked(std::env::args_os()) {
        std::process::exit(scene(&name));
    }
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    // The uninstaller asks for it once the program is closed: what is written outside its folders.
    if has("--uninstall") {
        let hidden = store::dir().and_then(|d| Store::open(d.join("config.json"))).map_err(|e| e.to_string()).and_then(|s| controllers::clean(s).map_err(|e| e.to_string()));
        return sound::clean().map_err(|e| e.to_string()).and(hidden).map_err(Into::into);
    }
    let r = run(has("--background"), has("--quit"));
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

/// Applies a scene in the running copy. The README says what each number means.
fn scene(name: &str) -> i32 {
    let ask = || -> Result<Option<Applied>, Box<dyn Error>> {
        let dir = store::dir()?;
        let lock = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lock"))?;
        if lock.try_lock().is_ok() {
            return Ok(None);
        }
        Ok(Some(web::scene(&address(&dir.join("address"))?, name)?))
    };
    let (code, why, shown) = match ask() {
        Ok(Some(Applied::Done)) => return 0,
        // The running copy has already shown it.
        Ok(Some(Applied::Failed(e))) => (1, e, true),
        Ok(Some(Applied::Slow)) => (4, "It is taking long. AllPeripheral goes on with it.".into(), true),
        Ok(Some(Applied::Unknown)) => (3, "There is no scene with that name.".into(), false),
        Ok(None) => (2, "AllPeripheral is not running. Open it again.".into(), false),
        Err(e) => (1, e.to_string(), false),
    };
    eprintln!("{name}: {why}");
    if !shown && unheard() {
        // A scheduled task can run where nobody sees it to close it.
        let (tx, rx) = channel();
        thread::spawn(move || {
            tray::alert("The scene could not be applied.", &why);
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

fn run(background: bool, quit: bool) -> Result<(), Box<dyn Error>> {
    let dir = store::dir()?;
    // The system releases the lock when the process ends, even if it crashes.
    let lock = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lock"))?;
    let file = dir.join("address");
    if quit {
        if lock.try_lock().is_ok() {
            return Ok(());
        }
        web::quit(&address(&file)?)?;
        // The system releases the lock once the other process is gone.
        for _ in 0..300 {
            if lock.try_lock().is_ok() {
                return Ok(());
            }
            sleep(Duration::from_millis(100));
        }
        return Err("the running copy does not close".into());
    }
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            if !background {
                web::open(&address(&file)?)?;
            }
            return Ok(());
        }
        Err(fs::TryLockError::Error(e)) => return Err(e.into()),
    }
    // The one from last time leads nowhere.
    let _ = fs::remove_file(&file);
    let web = Web::bind()?;
    store::write_atomic(&file, web.url().as_bytes())?;
    tray::hold();
    let service = Service::start(Store::open(dir.join("config.json"))?);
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
    }
}
