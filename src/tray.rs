// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The icon next to the clock, with its panel or menu, and what the program shows without being asked.

use crate::service::Service;
#[cfg(target_os = "macos")]
pub use macos::on_main;
#[cfg(target_os = "linux")]
pub use linux::{language, next, run};
#[cfg(target_os = "macos")]
pub use macos::{language, run};
#[cfg(windows)]
pub use windows::{language, run};

#[cfg(not(target_os = "macos"))]
mod badge;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod look;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod sign;
#[cfg(windows)]
mod windows;

/// How the desktops of Linux know the program: the name of its desktop file.
#[cfg(target_os = "linux")]
pub const APP: &str = "io.github.IvelianK.AllPeripheral";

/// Opens the interface in the user's browser.
#[cfg(windows)]
pub fn open(url: &str) -> std::io::Result<()> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let (verb, url) = (wide("open"), wide(url));
    // SAFETY: null-terminated UTF-16 strings that live through the call.
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    if r as usize > 32 { Ok(()) } else { Err(std::io::Error::other("could not open the browser")) }
}

/// Not with `open`: every user of the computer can read the arguments of a program, and the address carries the key of the page.
#[cfg(target_os = "macos")]
pub fn open(url: &str) -> std::io::Result<()> {
    use objc2_foundation::{NSString, NSURL};
    let url = NSURL::URLWithString(&NSString::from_str(url));
    if url.is_some_and(|u| objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&u)) { Ok(()) } else { Err(std::io::Error::other("could not open the browser")) }
}

#[cfg(target_os = "linux")]
pub fn open(url: &str) -> std::io::Result<()> {
    std::process::Command::new("xdg-open").arg(url).spawn().map(|mut p| {
        let url = url.to_string();
        std::thread::spawn(move || {
            if !p.wait().is_ok_and(|s| s.success()) {
                eprintln!("no browser could be opened. The page is {url}");
            }
        });
    })
}

/// Says what could not be done and why: with an icon there is no console to read it in.
pub fn alert(what: &str, error: &str) {
    #[cfg(windows)]
    windows::alert(what, error);
    // `main` prints it.
    #[cfg(not(windows))]
    let _ = (what, error);
}

/// Closes the connections, removes the icon and exits.
pub fn quit(service: &Service) -> ! {
    service.stop();
    #[cfg(windows)]
    windows::remove();
    std::process::exit(0)
}

#[cfg(unix)]
fn ending() -> libc::sigset_t {
    // SAFETY: plain data struct that `sigemptyset` initializes.
    unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        [libc::SIGTERM, libc::SIGINT, libc::SIGHUP].iter().for_each(|s| {
            libc::sigaddset(&mut set, *s);
        });
        set
    }
}

/// Signing out or Ctrl+C also has to finish what is being written to a device.
#[cfg(unix)]
fn wait_for_the_end(service: &Service) {
    let (set, mut signal) = (ending(), 0);
    // SAFETY: both live through the call.
    if unsafe { libc::sigwait(&set, &mut signal) } == 0 {
        quit(service);
    }
}

/// Leaves those signals to `wait_for_the_end`. It has to run before there are others, which inherit it.
pub fn hold() {
    #[cfg(unix)]
    // SAFETY: the set lives through the call.
    unsafe {
        libc::pthread_sigmask(libc::SIG_BLOCK, &ending(), std::ptr::null_mut());
    }
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
