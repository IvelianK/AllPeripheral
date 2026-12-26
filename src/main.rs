// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use allperipheral::{service::Service, sound, store::{self, Store}, tray, web::{self, Web}};
use std::{error::Error, fs, io, path::Path, thread::{self, sleep}, time::Duration};

fn main() -> Result<(), Box<dyn Error>> {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    // The uninstaller asks for it once the program is closed: what is written outside its folders.
    if has("--uninstall") {
        return sound::clean().map_err(|e| e.to_string().into());
    }
    let r = run(has("--background"), has("--quit"));
    if let Err(e) = &r
        && !has("--background")
        && !has("--quit")
    {
        tray::alert(&e.to_string());
    }
    r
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
