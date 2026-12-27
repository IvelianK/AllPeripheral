// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Notification when a HID device is connected or disconnected.

use std::sync::mpsc::Sender;

#[cfg(windows)]
pub fn watch(tx: Sender<()>) {
    use std::{ffi::c_void, mem, ptr};
    use windows_sys::{Win32::Devices::DeviceAndDriverInstallation::*, core::GUID};

    unsafe extern "system" fn notify(_: HCMNOTIFICATION, ctx: *const c_void, _: CM_NOTIFY_ACTION, _: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 {
        // SAFETY: `ctx` is the sender kept alive forever below.
        let _ = unsafe { &*(ctx as *const Sender<()>) }.send(());
        0
    }

    let hid = GUID { data1: 0x4d1e55b2, data2: 0xf16f, data3: 0x11cf, data4: [0x88, 0xcb, 0x00, 0x11, 0x11, 0x00, 0x00, 0x30] };
    // SAFETY: plain data struct; size, type and the union member matching that type are filled in.
    unsafe {
        let mut f: CM_NOTIFY_FILTER = mem::zeroed();
        f.cbSize = mem::size_of::<CM_NOTIFY_FILTER>() as u32;
        f.FilterType = CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE;
        f.u.DeviceInterface.ClassGuid = hid;
        let mut h = ptr::null_mut();
        let ctx = Box::into_raw(Box::new(tx));
        if CM_Register_Notification(&f, ctx as *const c_void, Some(notify), &mut h) != CR_SUCCESS {
            poll(*Box::from_raw(ctx));
        }
    }
}

#[cfg(target_os = "linux")]
pub fn watch(tx: Sender<()>) {
    let Ok(mut dev) = follow(c"/dev") else { return poll(tx) };
    std::thread::spawn(move || {
        loop {
            match noticed(&mut dev) {
                Ok(true) if tx.send(()).is_err() => return,
                Ok(_) => {}
                Err(_) => return poll(tx),
            }
        }
    });
}

/// What is created, deleted or given other permissions in a folder.
#[cfg(target_os = "linux")]
fn follow(dir: &std::ffi::CStr) -> std::io::Result<std::fs::File> {
    use std::{io::Error, os::fd::FromRawFd};
    // SAFETY: the text ends in zero, and the descriptor is new and belongs only to the file.
    unsafe {
        let fd = libc::inotify_init1(libc::IN_CLOEXEC);
        if fd < 0 {
            return Err(Error::last_os_error());
        }
        let f = std::fs::File::from_raw_fd(fd);
        if libc::inotify_add_watch(fd, dir.as_ptr(), libc::IN_CREATE | libc::IN_DELETE | libc::IN_ATTRIB) < 0 { Err(Error::last_os_error()) } else { Ok(f) }
    }
}

/// Waits for the next changes, and says whether any is of a HID device.
#[cfg(target_os = "linux")]
fn noticed(from: &mut std::fs::File) -> std::io::Result<bool> {
    let mut b = [0; 4096];
    let n = match std::io::Read::read(from, &mut b) {
        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => 0,
        r => r?,
    };
    let (mut rest, mut found) = (&b[..n], false);
    // Watch, mask, cookie and length of the name, which follows.
    while let Some((head, after)) = rest.split_first_chunk::<16>() {
        let word = |at: usize| u32::from_ne_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let (name, next) = after.split_at(after.len().min(word(12) as usize));
        found |= word(4) & libc::IN_Q_OVERFLOW != 0 || name.starts_with(b"hidraw");
        rest = next;
    }
    Ok(found)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn watch(tx: Sender<()>) {
    poll(tx);
}

#[cfg(target_os = "linux")]
fn changed(path: &std::ffi::CStr) -> Option<(i64, i64)> {
    use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
    std::fs::metadata(std::ffi::OsStr::from_bytes(path.to_bytes())).ok().map(|m| (m.ctime(), m.ctime_nsec()))
}

#[cfg(not(target_os = "linux"))]
fn changed(_: &std::ffi::CStr) {}

// ponytail: enumerate every 3 s where the system did not agree to tell; use IOKit if the cost shows on macOS.
fn poll(tx: Sender<()>) {
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            // Only a change is worth a notification: each one makes every device be read. On Linux a device plugged back in
            // gets the same path, but its file is new; and a change of permissions also counts.
            let now = crate::device::hid().ok().map(|a| a.device_list().map(|d| (d.path().to_owned(), changed(d.path()))).collect::<std::collections::BTreeSet<_>>());
            if now != last && tx.send(()).is_err() {
                return;
            }
            last = now;
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::{fs, os::unix::{ffi::OsStrExt, fs::PermissionsExt}};

    #[test]
    fn only_hid_devices_are_noticed() {
        let dir = std::env::temp_dir().join(format!("allperipheral-hotplug-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut f = follow(&std::ffi::CString::new(dir.as_os_str().as_bytes()).unwrap()).unwrap();
        let mut after = |what: &dyn Fn()| {
            what();
            noticed(&mut f).unwrap()
        };
        let (hid, other) = (dir.join("hidraw3"), dir.join("ttyS0"));
        assert!(after(&|| fs::write(&hid, "").unwrap()));
        assert!(!after(&|| fs::write(&other, "").unwrap()));
        assert!(after(&|| fs::set_permissions(&hid, fs::Permissions::from_mode(0o600)).unwrap()));
        assert!(after(&|| {
            fs::remove_file(&other).unwrap();
            fs::remove_file(&hid).unwrap();
        }));
        fs::remove_dir_all(&dir).unwrap();
        assert!(follow(c"/nowhere").is_err());
    }
}
