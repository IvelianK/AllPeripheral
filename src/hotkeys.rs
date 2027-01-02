// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Global shortcuts, asked for by name to the system: no keyboard hooks, so no other key is ever seen.

use crate::actions::Combo;
use std::{collections::{BTreeSet, VecDeque}, sync::{Arc, Mutex}, time::{Duration, Instant}};

/// What became of the shortcuts asked for. On Wayland the answer comes later, once the user accepts them.
#[derive(Default)]
pub struct Status {
    /// Taken by another program, or that the system does not accept.
    pub busy: BTreeSet<Combo>,
    /// Why there are none at all.
    pub error: Option<String>,
}
pub type Shared = Arc<Mutex<Status>>;

/// The last ones pressed, for the page to show: the system gives them to this program and the browser never sees them.
#[derive(Default)]
pub struct Heard {
    count: u64,
    last: VecDeque<Combo>,
    /// Until when the page only wants to see them. It asks again and again, so closing it gives them back.
    hold: Option<Instant>,
}

impl Heard {
    /// Gives back whether to do what it is for.
    pub fn note(&mut self, c: Combo) -> bool {
        self.count += 1;
        self.last.truncate(31);
        self.last.push_front(c);
        self.hold.is_none_or(|until| Instant::now() >= until)
    }

    /// How many there have been and the last ones, the newest first.
    pub fn ask(&mut self, hold: bool) -> (u64, Vec<Combo>) {
        self.hold = hold.then(|| Instant::now() + Duration::from_secs(2));
        (self.count, self.last.iter().copied().collect())
    }
}

/// Called with what was pressed.
pub type Press = Box<dyn Fn(Combo) + Send>;

#[cfg(target_os = "linux")]
pub use linux::Runner;
#[cfg(target_os = "macos")]
pub use macos::Runner;
#[cfg(windows)]
pub use windows::Runner;

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::{actions::*, usages};
    use std::{mem, ptr, sync::mpsc::channel, thread::{self, JoinHandle}};
    use windows_sys::Win32::{Foundation::{HWND, LPARAM}, System::Threading::GetCurrentThreadId, UI::{Input::{*, KeyboardAndMouse::*}, WindowsAndMessaging::*}};

    /// While it lives, the shortcuts stay registered.
    pub struct Runner {
        thread: u32,
        join: Option<JoinHandle<()>>,
    }

    /// The key in that place of the keyboard, with the layout in use.
    // ponytail: a change of layout is only seen the next time the shortcuts are registered.
    fn vk(c: Combo) -> u32 {
        let usage = c.key;
        match usage {
            // With Shift, Windows turns them into the arrows: they would never arrive.
            0x59..=0x63 if c.mods & SHIFT != 0 => 0,
            // With Ctrl, both are Break.
            0x47 | 0x48 if c.mods & CTRL != 0 => VK_CANCEL as u32,
            0x3a..=0x45 => VK_F1 as u32 + usage as u32 - 0x3a,
            0x68..=0x73 => VK_F13 as u32 + usage as u32 - 0x68,
            // By scan code these are the arrows, not the numbers.
            0x59..=0x61 => VK_NUMPAD1 as u32 + usage as u32 - 0x59,
            0x62 => VK_NUMPAD0 as u32,
            0x63 => VK_DECIMAL as u32,
            0x48 => VK_PAUSE as u32,
            usages::PLAY => VK_MEDIA_PLAY_PAUSE as u32,
            usages::PREVIOUS => VK_MEDIA_PREV_TRACK as u32,
            usages::NEXT => VK_MEDIA_NEXT_TRACK as u32,
            usages::LOUDER => VK_VOLUME_UP as u32,
            usages::QUIETER => VK_VOLUME_DOWN as u32,
            usages::MUTE => VK_VOLUME_MUTE as u32,
            // SAFETY: no pointers.
            _ => unsafe { MapVirtualKeyW(usages::scancode(usage) as u32, MAPVK_VSC_TO_VK_EX) },
        }
    }

    impl Runner {
        pub fn start(keys: Vec<(Combo, String)>, press: Press, status: Shared) -> Self {
            let (tx, rx) = channel();
            let join = thread::spawn(move || {
                let mut busy = BTreeSet::new();
                let buttons = keys.iter().any(|(c, _)| usages::MOUSE.contains(&c.key)).then(Buttons::new);
                for (i, (c, _)) in keys.iter().enumerate() {
                    if usages::MOUSE.contains(&c.key) {
                        if let Some(None) = buttons {
                            busy.insert(*c);
                        }
                        continue;
                    }
                    let mods = [(CTRL, MOD_CONTROL), (SHIFT, MOD_SHIFT), (ALT, MOD_ALT), (META, MOD_WIN)].iter().filter(|(m, _)| c.mods & m != 0).fold(MOD_NOREPEAT, |a, (_, m)| a | m);
                    let key = vk(*c);
                    // SAFETY: no pointers; the hotkeys are bound to this thread and go away with it.
                    if key == 0 || unsafe { RegisterHotKey(ptr::null_mut(), i as i32, mods, key) } == 0 {
                        busy.insert(*c);
                    }
                }
                status.lock().unwrap_or_else(|e| e.into_inner()).busy = busy;
                // SAFETY: `m` is a plain data struct and lives through each call.
                unsafe {
                    let mut m: MSG = mem::zeroed();
                    // The queue has to exist before anyone can post to it.
                    PeekMessageW(&mut m, ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    let _ = tx.send(GetCurrentThreadId());
                    while GetMessageW(&mut m, ptr::null_mut(), 0, 0) > 0 {
                        if m.message == WM_HOTKEY
                            && let Some((c, _)) = keys.get(m.wParam)
                        {
                            press(*c);
                        }
                        if m.message == WM_INPUT {
                            for c in pressed(m.lParam) {
                                // With Shift held to run, its button goes on working.
                                let asked = |c: Combo| keys.iter().find(|(k, _)| *k == c);
                                if let Some((c, _)) = asked(c).or_else(|| asked(Combo { mods: 0, ..c })) {
                                    press(*c);
                                }
                            }
                            DefWindowProcW(m.hwnd, m.message, m.wParam, m.lParam);
                            // A fast mouse would wake it thousands of times a second.
                            if PeekMessageW(&mut m, ptr::null_mut(), 0, 0, PM_NOREMOVE) == 0 {
                                thread::sleep(Duration::from_millis(4));
                            }
                        }
                    }
                    for i in 0..keys.len() {
                        UnregisterHotKey(ptr::null_mut(), i as i32);
                    }
                }
            });
            Runner { thread: rx.recv().unwrap_or(0), join: Some(join) }
        }
    }

    /// While it lives, this thread is told what the mice do, as any game is, and nothing of the keyboards. What is in front gets it too.
    struct Buttons(HWND);

    impl Buttons {
        fn new() -> Option<Self> {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: the name ends in zero; a window that nobody sees, only to receive messages.
            let window = unsafe { CreateWindowExW(0, class.as_ptr(), ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, ptr::null_mut(), ptr::null_mut(), ptr::null()) };
            if window.is_null() {
                return None;
            }
            let it = Buttons(window);
            it.ask(RIDEV_INPUTSINK, window).then_some(it)
        }

        fn ask(&self, flags: u32, window: HWND) -> bool {
            let mice = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: flags, hwndTarget: window };
            // SAFETY: a single element with its real size.
            unsafe { RegisterRawInputDevices(&mice, 1, mem::size_of::<RAWINPUTDEVICE>() as u32) != 0 }
        }
    }

    impl Drop for Buttons {
        fn drop(&mut self) {
            self.ask(RIDEV_REMOVE, ptr::null_mut());
            // SAFETY: it is of this thread and nobody else uses it.
            unsafe { DestroyWindow(self.0) };
        }
    }

    /// The buttons that have just gone down, with the modifiers held. Not those pressed by a program, like a macro.
    fn pressed(input: LPARAM) -> Vec<Combo> {
        // SAFETY: plain data, filled by Windows up to the size given; the part of the mouse is only read if it is one.
        let flags = unsafe {
            let mut r: RAWINPUT = mem::zeroed();
            let mut size = mem::size_of::<RAWINPUT>() as u32;
            let got = GetRawInputData(input as HRAWINPUT, RID_INPUT, (&raw mut r).cast(), &mut size, mem::size_of::<RAWINPUTHEADER>() as u32);
            if got == 0 || got == u32::MAX || r.header.dwType != RIM_TYPEMOUSE || r.header.hDevice.is_null() {
                return vec![];
            }
            r.data.mouse.Anonymous.Anonymous.usButtonFlags as u32
        };
        // SAFETY: no pointers.
        let held = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) < 0 };
        let down = [RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_5_DOWN];
        let keys: Vec<u8> = usages::MOUSE.zip(down).filter(|(_, f)| flags & f != 0).map(|(k, _)| k).collect();
        if keys.is_empty() {
            return vec![];
        }
        let mods = [(VK_CONTROL, CTRL), (VK_SHIFT, SHIFT), (VK_MENU, ALT), (VK_LWIN, META), (VK_RWIN, META)].into_iter().filter(|(vk, _)| held(*vk)).fold(0, |a, (_, m)| a | m);
        keys.into_iter().map(|key| Combo { mods, key }).collect()
    }

    impl Drop for Runner {
        fn drop(&mut self) {
            // SAFETY: no pointers; the thread has a queue since before it gave its number.
            unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_taken_shortcut_is_reported() {
            let c = Combo { mods: CTRL | SHIFT | ALT | META, key: 0x72 };
            let start = || {
                let s = Shared::default();
                (Runner::start(vec![(c, String::new())], Box::new(|_| ()), s.clone()), s)
            };
            let busy = |s: &Shared| s.lock().unwrap().busy.contains(&c);
            let (first, a) = start();
            let (second, b) = start();
            assert!(!busy(&a) && busy(&b));
            drop((first, second));
            assert!(!busy(&start().1), "it stays taken after closing");
        }

        #[test]
        fn every_key_has_a_code() {
            let vk = |key| super::vk(Combo { mods: 0, key });
            for u in usages::all().iter().chain(&usages::media()).filter(|u| !matches!(u.group, "Modifiers" | "Mouse")) {
                assert_ne!(vk(u.key), 0, "{u:?}");
            }
            assert_eq!([vk(0x5f), vk(0x4a), vk(0x58)], [VK_NUMPAD7 as u32, VK_HOME as u32, VK_RETURN as u32]);
            assert_eq!([super::vk(Combo { mods: CTRL | SHIFT, key: 0x59 }), super::vk(Combo { mods: CTRL, key: 0x48 })], [0, VK_CANCEL as u32]);
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::{actions::*, tray::next, usages};
    use std::{collections::HashMap, env, error::Error, future::poll_fn, pin::Pin, sync::Arc, task::Poll, thread};
    use x11rb::{connection::Connection as _, protocol::{Event, xproto::{ConnectionExt as _, CreateWindowAux, EventMask, GrabMode, ModMask, Window, WindowClass}}, rust_connection::RustConnection};
    use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, Variant, block_on, export::futures_core::Stream};

    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const INTERFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
    type Any<T> = Result<T, Box<dyn Error>>;

    /// While it lives, the shortcuts stay registered.
    pub enum Runner {
        X11(Arc<RustConnection>, Window, Window),
        /// Closing the connection also closes its session in the portal.
        Portal(Connection),
        None,
    }

    fn put(status: &Shared, f: impl FnOnce(&mut Status)) {
        f(&mut status.lock().unwrap_or_else(|e| e.into_inner()))
    }

    impl Runner {
        /// Wayland only accepts them through its portal; there X11 would only see the windows of old programs.
        pub fn start(keys: Vec<(Combo, String)>, press: Press, status: Shared) -> Self {
            let r = if env::var_os("WAYLAND_DISPLAY").is_some() { portal(keys, press, status.clone()) } else { x11(keys, press, &status) };
            r.unwrap_or_else(|e| {
                eprintln!("global shortcuts: {e}");
                put(&status, |s| s.error = Some("this desktop does not offer global shortcuts to programs".into()));
                Runner::None
            })
        }
    }

    impl Drop for Runner {
        fn drop(&mut self) {
            match self {
                Runner::X11(c, window, root) => {
                    // Waits for it: the next ones may be the same keys. Zero is any key.
                    let _ = c.ungrab_key(0u8, *root, ModMask::ANY).map(|r| r.check());
                    let _ = c.destroy_window(*window);
                    let _ = c.flush();
                }
                Runner::Portal(c) => drop(block_on(c.clone().close())),
                Runner::None => {}
            }
        }
    }

    /// Key code of the kernel. The first ones are the scan codes; the extended ones have their own.
    fn evdev(usage: u8) -> Option<u8> {
        Some(match usage {
            0x48 => 119,
            0x68..=0x73 => usage - 0x68 + 183,
            usages::PLAY => 164,
            usages::PREVIOUS => 165,
            usages::NEXT => 163,
            usages::LOUDER => 115,
            usages::QUIETER => 114,
            usages::MUTE => 113,
            _ => match usages::scancode(usage) {
                0 => return None,
                c @ 1..=0x58 => c as u8,
                0xe01c => 96,
                0xe035 => 98,
                0xe037 => 99,
                0xe047 => 102,
                0xe048 => 103,
                0xe049 => 104,
                0xe04b => 105,
                0xe04d => 106,
                0xe04f => 107,
                0xe050 => 108,
                0xe051 => 109,
                0xe052 => 110,
                0xe053 => 111,
                0xe05d => 127,
                _ => return None,
            },
        })
    }

    fn x11(keys: Vec<(Combo, String)>, press: Press, status: &Shared) -> Any<Runner> {
        let (c, screen) = x11rb::connect(None)?;
        let root = c.setup().roots[screen].root;
        // Destroying it wakes up the thread, which ends.
        let window = c.generate_id()?;
        c.create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new().event_mask(EventMask::STRUCTURE_NOTIFY))?.check()?;
        let mut codes = HashMap::new();
        for (combo, _) in &keys {
            let mods = [(CTRL, ModMask::CONTROL), (SHIFT, ModMask::SHIFT), (ALT, ModMask::M1), (META, ModMask::M4)].iter().filter(|(m, _)| combo.mods & m != 0).fold(ModMask::default(), |a, (_, m)| a | *m);
            let grab = |code: u8| -> Any<()> {
                // Caps Lock and Num Lock count as modifiers.
                let all = [ModMask::default(), ModMask::LOCK, ModMask::M2, ModMask::LOCK | ModMask::M2].map(|locks| mods | locks);
                for m in all {
                    if let Err(e) = c.grab_key(false, root, m, code, GrabMode::ASYNC, GrabMode::ASYNC)?.check() {
                        // Half taken, it would do nothing in any program.
                        for m in all {
                            c.ungrab_key(code, root, m)?.check()?;
                        }
                        return Err(e.into());
                    }
                }
                Ok(())
            };
            match evdev(combo.key).map(|k| k + 8) {
                Some(code) if grab(code).is_ok() => drop(codes.insert((u16::from(mods), code), *combo)),
                _ => put(status, |s| {
                    s.busy.insert(*combo);
                }),
            }
        }
        let c = Arc::new(c);
        let me = c.clone();
        thread::spawn(move || {
            let used = u16::from(ModMask::CONTROL | ModMask::SHIFT | ModMask::M1 | ModMask::M4);
            let mut released = (0, 0);
            while let Ok(e) = me.wait_for_event() {
                match e {
                    Event::DestroyNotify(e) if e.window == window => return,
                    Event::KeyRelease(e) => released = (e.detail, e.time),
                    // Holding it repeats a release and a press at the same instant.
                    Event::KeyPress(e) if released != (e.detail, e.time) => {
                        if let Some(c) = codes.get(&(u16::from(e.state) & used, e.detail)) {
                            press(*c);
                        }
                    }
                    _ => {}
                }
            }
        });
        Ok(Runner::X11(c, window, root))
    }

    /// As the shortcuts specification of freedesktop writes them, with the names of xkbcommon.
    fn trigger(c: Combo) -> Option<String> {
        let u = usages::all().into_iter().chain(usages::media()).find(|u| u.key == c.key)?;
        let name = match u.code.as_str() {
            s if s.starts_with("Key") => s[3..].to_lowercase(),
            s if s.starts_with("Digit") => s[5..].into(),
            s => match s {
                "NumLock" => "Num_Lock".into(),
                "NumpadDivide" => "KP_Divide".into(),
                "NumpadMultiply" => "KP_Multiply".into(),
                "NumpadSubtract" => "KP_Subtract".into(),
                "NumpadAdd" => "KP_Add".into(),
                "NumpadEnter" => "KP_Enter".into(),
                "NumpadDecimal" => "KP_Decimal".into(),
                s if s.starts_with("Numpad") => format!("KP_{}", &s[6..]),
                "Semicolon" | "Backslash" | "Minus" | "Equal" | "BracketLeft" | "BracketRight" | "Comma" | "Period" | "Slash" | "Tab" | "Home" | "End" | "Delete" | "Insert" | "Pause" | "Escape" | "Space" => match s {
                    "BracketLeft" => "bracketleft".into(),
                    "BracketRight" => "bracketright".into(),
                    "Tab" | "Home" | "End" | "Delete" | "Insert" | "Pause" | "Escape" => s.into(),
                    s => s.to_lowercase(),
                },
                "Quote" => "apostrophe".into(),
                "Backquote" => "grave".into(),
                "IntlBackslash" => "less".into(),
                "Enter" => "Return".into(),
                "Backspace" => "BackSpace".into(),
                "CapsLock" => "Caps_Lock".into(),
                "PrintScreen" => "Print".into(),
                "ScrollLock" => "Scroll_Lock".into(),
                "PageUp" => "Page_Up".into(),
                "PageDown" => "Page_Down".into(),
                "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" => s[5..].into(),
                "ContextMenu" => "Menu".into(),
                "MediaPlayPause" => "XF86AudioPlay".into(),
                "MediaTrackPrevious" => "XF86AudioPrev".into(),
                "MediaTrackNext" => "XF86AudioNext".into(),
                "AudioVolumeUp" => "XF86AudioRaiseVolume".into(),
                "AudioVolumeDown" => "XF86AudioLowerVolume".into(),
                "AudioVolumeMute" => "XF86AudioMute".into(),
                // F1 to F24.
                s => s.into(),
            },
        };
        let mods = [(CTRL, "CTRL+"), (SHIFT, "SHIFT+"), (ALT, "ALT+"), (META, "LOGO+")];
        Some(mods.iter().filter(|(m, _)| c.mods & m != 0).map(|(_, n)| *n).chain([&*name]).collect())
    }

    type Dict = HashMap<String, OwnedVariant>;

    /// The answer of the portal to a request arrives as a signal of an object whose path is known beforehand.
    async fn ask<B: serde::Serialize + zbus::DynamicType>(c: &Connection, shortcuts: &Proxy<'_>, method: &str, token: &str, body: &B) -> Any<Dict> {
        let me = c.unique_name().ok_or("no bus name")?.trim_start_matches(':').replace('.', "_");
        let request = Proxy::new(c, PORTAL, format!("{PATH}/request/{me}/{token}"), "org.freedesktop.portal.Request").await?;
        let mut answers = request.receive_signal("Response").await?;
        shortcuts.call_method(method, body).await?;
        let (code, results): (u32, Dict) = next(&mut answers).await.ok_or("the portal is gone")?.body().deserialize()?;
        if code == 0 { Ok(results) } else { Err("not accepted".into()) }
    }

    async fn connect() -> Any<Connection> {
        let c = Connection::session().await?;
        // Recent portals want to know who asks. It has to be the first call, and needs the installed desktop file.
        let _ = c.call_method(Some(PORTAL), PATH, Some("org.freedesktop.host.portal.Registry"), "Register", &(crate::tray::APP, HashMap::<&str, Variant>::new())).await;
        // Without the interface this fails right here.
        Proxy::new(&c, PORTAL, PATH, INTERFACE).await?.get_property::<u32>("version").await?;
        Ok(c)
    }

    async fn serve(c: Connection, keys: &[(Combo, String)], press: Press, status: &Shared) -> Any<()> {
        let shortcuts = Proxy::new(&c, PORTAL, PATH, INTERFACE).await?;
        let mut pressed = shortcuts.receive_signal("Activated").await?;
        let options = HashMap::from([("handle_token", Variant::from("allperipheral1")), ("session_handle_token", Variant::from("allperipheral"))]);
        let session = ask(&c, &shortcuts, "CreateSession", "allperipheral1", &(options,)).await?.remove("session_handle").ok_or("no session")?;
        let session = OwnedObjectPath::try_from(String::try_from(session)?)?;
        let id = |c: &Combo| format!("{}-{}", c.mods, c.key);
        let list: Vec<(String, HashMap<&str, Variant>)> = keys.iter().map(|(c, what)| {
            let trigger = trigger(*c).map(|t| ("preferred_trigger", Variant::from(t)));
            (id(c), trigger.into_iter().chain([("description", Variant::from(what.clone()))]).collect())
        }).collect();
        let options = HashMap::from([("handle_token", Variant::from("allperipheral2"))]);
        let bound = ask(&c, &shortcuts, "BindShortcuts", "allperipheral2", &(&session, list, "", options)).await?.remove("shortcuts").ok_or("no shortcuts")?;
        let bound: Vec<(String, Dict)> = bound.try_into()?;
        put(status, |s| s.busy = keys.iter().map(|k| k.0).filter(|c| !bound.iter().any(|(b, _)| *b == id(c))).collect());
        let mut closed = Proxy::new(&c, PORTAL, session.to_string(), "org.freedesktop.portal.Session").await?.receive_signal("Closed").await?;
        let mut owners = Proxy::new(&c, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus").await?.receive_signal("NameOwnerChanged").await?;
        loop {
            let m = poll_fn(|cx| {
                if let Poll::Ready(m) = Pin::new(&mut pressed).poll_next(cx) {
                    return Poll::Ready(m);
                }
                // Without its portal nothing else would arrive.
                while let Poll::Ready(m) = Pin::new(&mut owners).poll_next(cx) {
                    if m.is_none_or(|m| m.body().deserialize::<(String, String, String)>().is_ok_and(|(name, ..)| name == PORTAL)) {
                        return Poll::Ready(None);
                    }
                }
                Pin::new(&mut closed).poll_next(cx).map(|_| None)
            }).await;
            let Some(m) = m else { return Ok(()) };
            let (from, which, _, _): (OwnedObjectPath, String, u64, Dict) = m.body().deserialize()?;
            if from == session
                && let Some((c, _)) = keys.iter().find(|(c, _)| id(c) == which)
            {
                press(*c);
            }
        }
    }

    fn portal(keys: Vec<(Combo, String)>, press: Press, status: Shared) -> Any<Runner> {
        let c = block_on(connect())?;
        let me = c.clone();
        thread::spawn(move || {
            if let Err(e) = block_on(serve(me, &keys, press, &status)) {
                eprintln!("global shortcuts: {e}");
            }
            // Nobody reads this status any more if it was us who closed it.
            put(&status, |s| s.error = Some("the desktop did not accept the shortcuts".into()));
        });
        Ok(Runner::Portal(c))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn key_names() {
            let t = |mods, key| trigger(Combo { mods, key }).unwrap();
            assert_eq!([t(5, 0x42), t(8, 4), t(0, 0x68), t(1, 0x59), t(1, 0x52), t(1, 0x2f)], ["CTRL+ALT+F9", "LOGO+a", "F13", "CTRL+KP_1", "CTRL+Up", "CTRL+bracketleft"]);
            assert_eq!([evdev(4), evdev(0x68), evdev(0x73), evdev(0x52), evdev(0x48)], [Some(30), Some(183), Some(194), Some(103), Some(119)]);
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use crate::{actions::*, tray::on_main};
    use std::{ffi::c_void, ptr, sync::OnceLock};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Id {
        signature: u32,
        id: u32,
    }
    #[repr(C)]
    struct Kind {
        class: u32,
        kind: u32,
    }
    type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn GetEventDispatcherTarget() -> *mut c_void;
        fn InstallEventHandler(target: *mut c_void, handler: Handler, count: usize, kinds: *const Kind, data: *mut c_void, out: *mut *mut c_void) -> i32;
        fn GetEventParameter(event: *mut c_void, name: u32, kind: u32, actual: *mut u32, size: usize, read: *mut usize, data: *mut c_void) -> i32;
        fn RegisterEventHotKey(code: u32, mods: u32, id: Id, target: *mut c_void, options: u32, out: *mut *mut c_void) -> i32;
        fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    }

    const fn four(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }

    /// The handler stays installed; what it calls changes with each runner.
    static CURRENT: Mutex<Option<(Vec<Combo>, Press)>> = Mutex::new(None);
    static INSTALLED: OnceLock<()> = OnceLock::new();

    extern "C" fn pressed(_: *mut c_void, event: *mut c_void, _: *mut c_void) -> i32 {
        let mut id = Id { signature: 0, id: 0 };
        // SAFETY: the event is alive during the handler and the buffer has the size it is given.
        let r = unsafe { GetEventParameter(event, four(b"----"), four(b"hkid"), ptr::null_mut(), size_of::<Id>(), ptr::null_mut(), &mut id as *mut Id as _) };
        if r == 0
            && let Some((keys, press)) = &*CURRENT.lock().unwrap_or_else(|e| e.into_inner())
            && let Some(c) = keys.get(id.id as usize)
        {
            press(*c);
        }
        0
    }

    /// Virtual key code of Carbon, by place in the keyboard.
    fn code(usage: u8) -> Option<u32> {
        const FROM_A: [u8; 100] = [
            0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6, 18, 19, 20, 21, 23, 22, 26, 28, 25, 29, 36, 53, 51, 48, 49, 27, 24, 33, 30, 42, 42, 41, 39, 50, 43, 47, 44, 57,
            122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 114, 115, 116, 117, 119, 121, 124, 123, 125, 126, 71, 75, 67, 78, 69, 76, 83, 84, 85, 86, 87, 88, 89, 91, 92, 82, 65, 10, 110, 255, 255,
        ];
        const FROM_F13: [u8; 8] = [105, 107, 113, 106, 64, 79, 80, 90];
        match usage {
            4..=0x67 => Some(FROM_A[usage as usize - 4]).filter(|c| *c != 255),
            0x68..=0x6f => Some(FROM_F13[usage as usize - 0x68]),
            _ => None,
        }.map(u32::from)
    }

    /// While it lives, the shortcuts stay registered.
    pub struct Runner(Vec<usize>);

    impl Runner {
        pub fn start(keys: Vec<(Combo, String)>, press: Press, status: Shared) -> Self {
            let combos: Vec<Combo> = keys.into_iter().map(|k| k.0).collect();
            *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = Some((combos.clone(), press));
            Runner(on_main(move || {
                // SAFETY: on the main thread, with structs that live through each call.
                unsafe {
                    let target = GetEventDispatcherTarget();
                    INSTALLED.get_or_init(|| {
                        InstallEventHandler(target, pressed, 1, &Kind { class: four(b"keyb"), kind: 5 }, ptr::null_mut(), ptr::null_mut());
                    });
                    let mut out = vec![];
                    for (i, c) in combos.iter().enumerate() {
                        let mods = [(META, 0x100), (SHIFT, 0x200), (ALT, 0x800), (CTRL, 0x1000)].iter().filter(|(m, _)| c.mods & m != 0).fold(0, |a, (_, m)| a | m);
                        let mut key = ptr::null_mut();
                        // Exclusive: if someone else has it, it fails instead of answering both.
                        let ok = code(c.key).is_some_and(|k| RegisterEventHotKey(k, mods, Id { signature: four(b"AllP"), id: i as u32 }, target, 1, &mut key) == 0);
                        if ok {
                            out.push(key as usize);
                        } else {
                            status.lock().unwrap_or_else(|e| e.into_inner()).busy.insert(*c);
                        }
                    }
                    out
                }
            }))
        }
    }

    impl Drop for Runner {
        fn drop(&mut self) {
            let keys = std::mem::take(&mut self.0);
            // SAFETY: on the main thread, with what the registration gave.
            on_main(move || {
                for k in keys {
                    unsafe { UnregisterEventHotKey(k as *mut c_void) };
                }
            });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn key_codes() {
            assert_eq!([code(4), code(0x1d), code(0x27), code(0x3a), code(0x45), code(0x52), code(0x59), code(0x63), code(0x64), code(0x68), code(0x6f), code(0x70)], [Some(0), Some(6), Some(29), Some(122), Some(111), Some(126), Some(83), Some(65), Some(10), Some(105), Some(90), None]);
        }
    }
}
