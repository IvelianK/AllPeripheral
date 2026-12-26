// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Start with the user's session, without administrator rights.

use std::io;

#[cfg(windows)]
mod os {
    use super::*;
    use windows_registry::CURRENT_USER;
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where Task Manager keeps what has been turned off there: an odd first byte.
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = "AllPeripheral";

    fn command() -> io::Result<String> {
        Ok(format!("\"{}\" --background", path()?))
    }
    pub fn path() -> io::Result<String> {
        Ok(std::env::current_exe()?.display().to_string())
    }
    pub fn enabled() -> bool {
        let now = CURRENT_USER.open(RUN).and_then(|k| k.get_string(NAME));
        let off = CURRENT_USER.open(APPROVED).and_then(|k| k.get_value(NAME)).is_ok_and(|v| v.first().is_some_and(|b| b % 2 == 1));
        !off && matches!((now, command()), (Ok(a), Ok(b)) if a == b)
    }
    pub fn set(on: bool) -> io::Result<()> {
        let k = CURRENT_USER.create(RUN).map_err(io::Error::other)?;
        if on {
            if let Ok(k) = CURRENT_USER.create(APPROVED) {
                let _ = k.remove_value(NAME);
            }
            k.set_string(NAME, command()?).map_err(io::Error::other)
        } else if k.get_string(NAME).is_ok() {
            k.remove_value(NAME).map_err(io::Error::other)
        } else {
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod os {
    use super::*;
    use std::{env, fs, path::PathBuf};

    fn program() -> io::Result<PathBuf> {
        let exe = env::current_exe()?;
        // Linux adds this mark when an update has replaced the running program.
        let exe = exe.to_str().and_then(|e| e.strip_suffix(" (deleted)")).map(PathBuf::from).unwrap_or(exe);
        // macOS gives the path it was started with, which can be a link.
        Ok(fs::canonicalize(&exe).unwrap_or(exe))
    }
    pub fn path() -> io::Result<String> {
        let exe = program()?;
        // Homebrew installs each version in its own folder and links it from a fixed one.
        let link = env::split_paths(&env::var_os("PATH").unwrap_or_default()).map(|d| d.join("allperipheral")).find(|p| p.is_absolute() && fs::canonicalize(p).is_ok_and(|p| p == exe));
        let exe = link.unwrap_or(exe);
        let exe = exe.to_str().filter(|e| !e.contains(['"', '\\', '`', '$', '%', '<', '&', '\n'])).ok_or_else(|| io::Error::other("the program path has unsupported characters"))?;
        Ok(exe.into())
    }
    fn file() -> io::Result<(PathBuf, String)> {
        let base = crate::store::base()?;
        let exe = path()?;
        Ok(if cfg!(target_os = "macos") {
            (base.with_file_name("LaunchAgents").join("io.github.allperipheral.plist"), format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>Label</key><string>io.github.allperipheral</string><key>ProgramArguments</key><array><string>{exe}</string><string>--background</string></array><key>RunAtLoad</key><true/></dict></plist>\n"))
        } else {
            (base.join("autostart/allperipheral.desktop"), format!("[Desktop Entry]\nType=Application\nName=AllPeripheral\nTryExec={exe}\nExec=\"{exe}\" --background\n"))
        })
    }
    pub fn enabled() -> bool {
        // Whether the path written there, whichever it was, leads to this program.
        let text = file().and_then(|(p, _)| fs::read_to_string(p)).unwrap_or_default();
        program().is_ok_and(|exe| text.split(['"', '<', '>']).any(|p| p.starts_with('/') && fs::canonicalize(p).is_ok_and(|p| p == exe)))
    }
    pub fn set(on: bool) -> io::Result<()> {
        let (p, text) = file()?;
        if on {
            fs::create_dir_all(p.parent().unwrap())?;
            return fs::write(p, text);
        }
        match fs::remove_file(p) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Where the program is, for whoever wants to start it from somewhere else.
pub fn path() -> Option<String> {
    os::path().ok()
}

pub use os::{enabled, set};
