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

#[cfg(not(windows))]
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

// ponytail: enumerate every 3 s; use udev and IOKit if the cost shows on Linux or macOS.
fn poll(tx: Sender<()>) {
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            // Only a change is worth a notification: each one makes every device be read. On Linux a device plugged back in
            // gets the same path, but its file is new; and a change of permissions also counts.
            let now = hidapi::HidApi::new().ok().map(|a| a.device_list().map(|d| (d.path().to_owned(), changed(d.path()))).collect::<std::collections::BTreeSet<_>>());
            if now != last && tx.send(()).is_err() {
                return;
            }
            last = now;
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}
