// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Opens what a shortcut says: a program, a file, a folder or an address. As a double click would, with nothing else added.

use crate::device::{Error, Result, invalid};
use std::path::Path;

const MAX: usize = 1000;

/// `https:`, `steam:`, `ms-settings:`. A single letter is a drive.
fn address(target: &str) -> Option<String> {
    let (scheme, rest) = target.split_once(':')?;
    let good = scheme.len() > 1 && scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    (good && !rest.is_empty()).then(|| scheme.to_ascii_lowercase())
}

/// Windows copies a path with quotes.
pub fn tidy(target: &str) -> &str {
    let t = target.trim();
    t.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(t).trim()
}

/// Whether it makes sense. That it exists is only known when it is opened: it can be on a disk that comes and goes.
pub fn check(target: &str) -> Result<()> {
    if target.is_empty() || target != tidy(target) || target.chars().count() > MAX || target.chars().any(char::is_control) {
        return invalid("write the whole path of a program, a file or a folder, or an address");
    }
    // A file of another computer could run there and then, whoever made the shortcut. The other schemes lead to it too.
    if target.replace('/', "\\").starts_with("\\\\") || address(target).is_some_and(|s| ["file", "url", "shell", "search", "search-ms", "smb", "cifs", "afp", "nfs"].contains(&s.as_str())) {
        return invalid("it has to be on a disk of this computer: copy it here first");
    }
    if address(target).is_none() && !Path::new(target).is_absolute() {
        return invalid("write the whole path of a program, a file or a folder, or an address");
    }
    Ok(())
}

/// How it is called: its file, or the address.
pub fn name(target: &str) -> &str {
    if address(target).is_some() { target } else { target.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().filter(|n| !n.is_empty()).unwrap_or(target) }
}

pub fn open(target: &str) -> Result<()> {
    check(target)?;
    if address(target).is_none() && !Path::new(target).exists() {
        return Err(Error::Busy("what it opens is not there any more".into()));
    }
    start(target).map_err(|_| Error::Busy("the system could not open it".into()))
}

#[cfg(windows)]
fn start(target: &str) -> std::io::Result<()> {
    use std::ptr::null;
    use windows_sys::Win32::{System::Com::*, UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // Many programs look for their files next to them.
    let folder = Path::new(target).parent().filter(|_| address(target).is_none()).and_then(Path::to_str).map(wide);
    let target = wide(target);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // SAFETY: null-terminated UTF-16 strings that live through the call. Some of what the shell opens needs COM this way.
        let r = unsafe {
            let com = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
            let r = ShellExecuteW(std::ptr::null_mut(), null(), target.as_ptr(), null(), folder.as_ref().map_or(null(), |f| f.as_ptr()), SW_SHOWNORMAL) as usize;
            if com >= 0 {
                CoUninitialize();
            }
            r
        };
        let _ = tx.send(r);
    });
    // While Windows asks for permission it does not come back, and the other shortcuts cannot wait for that.
    if rx.recv_timeout(std::time::Duration::from_secs(3)).is_ok_and(|r| r <= 32) { Err(std::io::Error::other("ShellExecute")) } else { Ok(()) }
}

#[cfg(unix)]
fn start(target: &str) -> std::io::Result<()> {
    use std::{os::unix::{fs::PermissionsExt, process::CommandExt}, process::{Command, Stdio}};
    let path = Path::new(target);
    let run = |program: &str, args: &[&str]| {
        let mut c = Command::new(program);
        // In a group of its own, so that what ends this program does not end it.
        c.args(args).stdin(Stdio::null()).process_group(0);
        if address(target).is_none() && let Some(folder) = path.parent() {
            c.current_dir(folder);
        }
        let mut child = c.spawn()?;
        // Someone has to wait for it, or it stays as a zombie.
        std::thread::spawn(move || child.wait());
        Ok(())
    };
    if cfg!(target_os = "macos") {
        return run("open", &[target]);
    }
    if address(target).is_none() {
        if path.extension().is_some_and(|e| e == "desktop") {
            return run("gio", &["launch", target]);
        }
        // On a disk of Windows every file can be run: one that is not a program fails, and goes on below.
        if path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) && run(target, &[]).is_ok() {
            return Ok(());
        }
    }
    run("xdg-open", &[target])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_paths_and_addresses() {
        let here = if cfg!(windows) { "C:\\Program Files\\A b\\c.exe" } else { "/usr/bin/a b" };
        for good in [here, "https://example.com/?a=b&c", "steam://rungameid/730", "ms-settings:sound", "mailto:a@example.com"] {
            assert_eq!(check(good), Ok(()), "{good}");
        }
        for bad in ["", " ", "calc", "calc.exe", "..\\a.exe", "./a", "C:a.exe", "c:", "https:", "\\\\server\\a.exe", "//server/a.exe", "\\/server/a", "file://server/a.exe", "FILE:///c:/a.exe", "url:file://server/a.exe", "URL:url:https://a.b", "shell:startup", "smb://server/a.app", "search-ms:query=a&crumb=location:\\\\server", "https://a\nb", " https://a.b", "\"https://a.b\"", &format!("https://{}", "a".repeat(MAX))] {
            assert!(check(bad).is_err(), "{bad}");
        }
        assert_eq!([tidy(" \"C:\\a b.exe\" "), tidy("\""), tidy("a\"b")], ["C:\\a b.exe", "\"", "a\"b"]);
        assert_eq!([name("C:\\Games\\a.exe"), name("/home/me/"), name("https://a.b/c"), name("/")], ["a.exe", "me", "https://a.b/c", "/"]);
        assert!(matches!(open(&format!("{here} missing")), Err(Error::Busy(_))));
    }

    /// It really starts it, from its own folder. On macOS a double click on a script only shows it.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_program_starts() {
        let dir = std::env::temp_dir().join(format!("allperipheral launch {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join(if cfg!(windows) { "a b.cmd" } else { "a b.sh" });
        std::fs::write(&program, if cfg!(windows) { "@echo done> here.txt\r\n" } else { "#!/bin/sh\necho done > here.txt\n" }).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        open(program.to_str().unwrap()).unwrap();
        let made = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            std::fs::read_to_string(dir.join("here.txt")).is_ok_and(|t| t.trim() == "done")
        });
        assert!(made);
        let _ = std::fs::remove_dir_all(dir);
    }
}
