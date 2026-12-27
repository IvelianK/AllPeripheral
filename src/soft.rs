// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Software macros: optional, off by default and Windows only. A key from F13 to F24 triggers them, assigned
//! on the device itself. Uses global hotkeys (`RegisterHotKey`) and `SendInput`: no keyboard hooks, no other processes.

use crate::{device::{Error, Result, invalid}, macros::{self, Event, Macro}};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Macro N is triggered by F(12+N).
pub const MAX: u8 = 12;
/// HID usage of F13.
const F13: u8 = 0x68;

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Soft {
    pub on: bool,
    pub macros: Vec<Macro>,
}

/// The key that launches a macro.
pub fn trigger(id: u8) -> u8 {
    // A file edited by hand can carry any number.
    F13.saturating_add(id.saturating_sub(1))
}

pub fn parse(v: &Value) -> Result<Soft> {
    let Some(on) = v["on"].as_bool() else { return invalid("missing on") };
    let macros = macros::parse(&v["macros"], MAX, false)?;
    let taken = |key: u8| macros.iter().any(|m| trigger(m.id) == key);
    // It would interrupt itself or another one.
    if macros.iter().flat_map(|m| &m.events).any(|e| matches!(e, Event::Down { key } if taken(*key))) {
        return invalid("a macro cannot press the key that triggers another one");
    }
    Ok(Soft { on, macros })
}

/// What the interface sees. Null where there are no software macros.
pub fn view(s: &Soft, error: Option<&Error>) -> Value {
    if !cfg!(windows) {
        return Value::Null;
    }
    json!({ "on": s.on, "macros": s.macros, "max": MAX, "error": error.map(|e| e.to_string()) })
}

/// Told the key pressed, says whether to go on.
pub type Heard = Box<dyn Fn(u8) -> bool + Send>;

#[cfg(not(windows))]
pub struct Runner;

#[cfg(not(windows))]
impl Runner {
    pub fn start(_: &[Macro], _: Heard) -> Result<Self> {
        invalid("software macros only work on Windows")
    }
    pub fn launch(&self, _: u8) {}
}

#[cfg(windows)]
pub use windows::{Runner, send};

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::usages;
    use std::{mem, ptr, sync::mpsc::{Receiver, RecvTimeoutError, channel}, thread::{self, JoinHandle}, time::Duration};
    use windows_sys::Win32::{System::{StationsAndDesktops::{CloseDesktop, DESKTOP_READOBJECTS, OpenInputDesktop}, Threading::GetCurrentThreadId}, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

    /// While it lives, the hotkeys stay registered. Dropping it stops whatever is running.
    pub struct Runner {
        thread: u32,
        join: Option<JoinHandle<()>>,
    }

    impl Runner {
        pub fn start(macros: &[Macro], heard: Heard) -> Result<Self> {
            let list = macros.to_vec();
            let (tx, rx) = channel();
            let join = thread::spawn(move || {
                // SAFETY: no pointers; the hotkeys are bound to this thread.
                let register = |m: &Macro, mods: u32| unsafe { RegisterHotKey(ptr::null_mut(), hotkey(m.id, mods), MOD_NOREPEAT | mods, (VK_F13 + m.id as u16 - 1) as u32) } != 0;
                let failed = list.iter().find(|m| !register(m, 0)).map(|m| m.id);
                // With Shift held, by the user or by the macro itself, F13 is another hotkey. Those may belong to others.
                for (m, mods) in list.iter().flat_map(|m| (1..16).map(move |mods| (m, mods))) {
                    let _ = register(m, mods);
                }
                // SAFETY: no arguments.
                let _ = tx.send(failed.map_or(Ok(unsafe { GetCurrentThreadId() }), Err));
                if failed.is_none() {
                    listen(&list, &heard);
                }
                for (m, mods) in list.iter().flat_map(|m| (0..16).map(move |mods| (m, mods))) {
                    // SAFETY: same as when registering; if it was not registered, it just fails.
                    unsafe { UnregisterHotKey(ptr::null_mut(), hotkey(m.id, mods)) };
                }
            });
            match rx.recv() {
                Ok(Ok(thread)) => Ok(Runner { thread, join: Some(join) }),
                Ok(Err(id)) => Err(Error::Busy(format!("another program already uses the F{} key", id + 12))),
                Err(_) => Err(Error::Busy("system failure".into())),
            }
        }
    }

    impl Runner {
        /// As if its key had been pressed: again, it stops.
        pub fn launch(&self, id: u8) {
            // SAFETY: only numbers go; the thread has a message queue.
            unsafe { PostThreadMessageW(self.thread, WM_HOTKEY, hotkey(id, 0) as usize, 0) };
        }
    }

    /// Alt, Ctrl, Shift and Win are the low four bits of `mods`.
    fn hotkey(id: u8, mods: u32) -> i32 {
        id as i32 + 16 * mods as i32
    }

    impl Drop for Runner {
        fn drop(&mut self) {
            // SAFETY: the thread has a message queue since it registered the hotkeys and stays alive until it gets this one.
            unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    fn listen(list: &[Macro], heard: &Heard) {
        thread::scope(|s| {
            let (tx, rx) = channel::<i32>();
            s.spawn(move || {
                while let Ok(id) = rx.recv() {
                    if let Some(m) = list.iter().find(|m| m.id as i32 == id) {
                        play(&m.events, &rx);
                    }
                }
            });
            // SAFETY: `m` is a plain data struct and lives through the call.
            unsafe {
                let mut m: MSG = mem::zeroed();
                while GetMessageW(&mut m, ptr::null_mut(), 0, 0) > 0 {
                    let id = m.wParam as i32 % 16;
                    // The ones from `launch` come without a key.
                    if m.message == WM_HOTKEY && (m.lParam == 0 || heard(trigger(id as u8))) {
                        let _ = tx.send(id);
                    }
                }
            }
        });
    }

    /// Pressing any of the keys again stops the macro. Whatever is still held is always released.
    fn play(events: &[Event], stop: &Receiver<i32>) {
        let mut held: Vec<Event> = vec![];
        for e in events {
            let ms = if let Event::Wait { ms } = e { *ms } else { 0 };
            if !matches!(stop.recv_timeout(Duration::from_millis(ms as u64)), Err(RecvTimeoutError::Timeout)) {
                break;
            }
            if !send(e) {
                break;
            }
            match *e {
                Event::Down { key } => held.push(Event::Up { key }),
                Event::Press { button } => held.push(Event::Release { button }),
                Event::Up { .. } | Event::Release { .. } => held.retain(|h| h != e),
                _ => {}
            }
        }
        held.reverse();
        // Behind the lock screen nothing gets released: it goes on until it does, or for a second after closing.
        for _ in 0..4 {
            loop {
                held.retain(|e| !send(e) || down(e));
                if held.is_empty() {
                    return;
                }
                if let Err(RecvTimeoutError::Disconnected) = stop.recv_timeout(Duration::from_millis(250)) {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(250));
        }
    }

    /// Whether input goes to the desktop of the user, and not to the lock screen or to a request for permission.
    fn reachable() -> bool {
        // SAFETY: no pointers; what it opens is closed.
        unsafe {
            let desktop = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
            !desktop.is_null() && CloseDesktop(desktop) != 0
        }
    }

    /// Whether Windows still sees as held what a release was sent for.
    fn down(e: &Event) -> bool {
        let vk = match *e {
            Event::Up { key } => match usages::scancode(key) {
                0 => VK_PAUSE as u32,
                // SAFETY: no pointers.
                code => unsafe { MapVirtualKeyW(code as u32, MAPVK_VSC_TO_VK_EX) },
            },
            Event::Release { button } => [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2][physical(button) as usize - 1] as u32,
            _ => return false,
        };
        // SAFETY: no pointers.
        unsafe { GetAsyncKeyState(vk as i32) < 0 }
    }

    /// Windows swaps the buttons again for left-handed users, and the macro has them already swapped.
    fn physical(button: u8) -> u8 {
        // SAFETY: no pointers.
        if button < 3 && unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { 3 - button } else { button }
    }

    /// Presses real keys, so the session cannot be locked: `cargo test -- --ignored held_shift`.
    #[test]
    #[ignore]
    fn held_shift() {
        let (f24, shift) = (0x73, usages::MODIFIERS + 1);
        let list = [Macro { id: 12, name: "x".into(), repeat: Default::default(), events: vec![Event::Down { key: shift }, Event::Wait { ms: 5000 }, Event::Up { key: shift }] }];
        let tap = || {
            assert!(send(&Event::Down { key: f24 }) && send(&Event::Up { key: f24 }));
            thread::sleep(Duration::from_millis(400));
            down(&Event::Up { key: shift })
        };
        let runner = Runner::start(&list, Box::new(|_| true)).unwrap();
        assert!(tap(), "it does not start");
        assert!(!tap(), "it does not stop");
        assert!(tap(), "it does not start again");
        drop(runner);
        assert!(!down(&Event::Up { key: shift }), "closing leaves it held");
    }

    pub fn send(e: &Event) -> bool {
        let key = |usage: u8, up: u32| {
            let code = usages::scancode(usage);
            // Pause has no single-press scan code: it goes through its virtual key.
            let (vk, flags) = if code == 0 { (VK_PAUSE, 0) } else { (0, KEYEVENTF_SCANCODE | if code & 0xe000 != 0 { KEYEVENTF_EXTENDEDKEY } else { 0 }) };
            INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: code & 0xff, dwFlags: flags | up, time: 0, dwExtraInfo: 0 } } }
        };
        let mouse = |flags: u32, data: i32| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
        let button = |b: u8, up: bool| {
            let (down, released, data) = match physical(b) {
                1 => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
                2 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
                3 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                b => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, b as i32 - 3),
            };
            mouse(if up { released } else { down }, data)
        };
        let input = match *e {
            Event::Down { key: k } => key(k, 0),
            Event::Up { key: k } => key(k, KEYEVENTF_KEYUP),
            Event::Press { button: b } => button(b, false),
            Event::Release { button: b } => button(b, true),
            Event::Wheel { up } => mouse(MOUSEEVENTF_WHEEL, if up { 120 } else { -120 }),
            Event::Wait { .. } => return true,
        };
        // Behind the lock screen nothing gets through, but `SendInput` says it does.
        // ponytail: nor does it get through to administrator windows, and that cannot be told without looking at other processes.
        if !reachable() {
            return false;
        }
        // SAFETY: a single element with its real size.
        unsafe { SendInput(1, &input, mem::size_of::<INPUT>() as i32) == 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate() {
        let m = |id: u8, key: u8| json!({"id": id, "name": "x", "events": [{"t": "down", "key": key}, {"t": "up", "key": key}]});
        assert!(parse(&json!({"on": true, "macros": [m(1, 4), m(12, 5)]})).is_ok());
        assert!(parse(&json!({"on": true, "macros": [m(1, F13 + 1)]})).is_ok());
        for bad in [json!({"on": true, "macros": [m(13, 4)]}), json!({"on": true, "macros": [m(1, F13)]}), json!({"on": true, "macros": [m(1, F13 + 1), m(2, 4)]}), json!({"macros": []}), json!({"on": true})] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }
}
