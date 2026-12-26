// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! A brief sign near the bottom of the screen that says what a shortcut did. It never takes the focus nor the clicks.

use super::look::{self, Font, Look};
use crate::store::Ui;
use std::cell::RefCell;
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

struct Sign {
    window: HWND,
    look: Look,
    title: String,
    lines: Vec<String>,
    bad: bool,
}

thread_local! {
    static SIGN: RefCell<Option<Sign>> = const { RefCell::new(None) };
}

pub fn show(ui: &Ui, title: String, text: &str, bad: bool) {
    // SAFETY: no pointers beyond what each call uses; the windows belong to this thread.
    unsafe {
        let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
        let look = Look::new(ui, monitor);
        let window = SIGN.with_borrow(|s| s.as_ref().map(|s| s.window)).unwrap_or_else(|| {
            look::popup("AllPeripheralSign", WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED, Some(message))
        });
        if window.is_null() {
            return;
        }
        let lines: Vec<String> = text.lines().map(String::from).collect();
        let dc = GetDC(window);
        let wide = lines.iter().map(|l| look.width(dc, l, Font::Big)).chain([look.width(dc, &title, Font::Small)]).max().unwrap_or(0);
        ReleaseDC(window, dc);
        let area = look::work_area(monitor);
        let w = (wide + look.px(48)).clamp(look.px(200), (area.right - area.left - look.px(32)).max(look.px(200)));
        let h = look.px(42 + 26 * lines.len() as i32);
        let at = ((area.left + area.right - w) / 2, area.bottom - h - look.px(72));
        look.dress(window);
        // Alone over anything, it needs a bit more body than the panel.
        SetLayeredWindowAttributes(window, 0, look.alpha.max(225), LWA_ALPHA);
        SIGN.set(Some(Sign { window, look, title, lines, bad }));
        SetWindowPos(window, HWND_TOPMOST, at.0, at.1, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(window, std::ptr::null(), 0);
        SetTimer(window, 1, if bad { 5000 } else { 1800 }, None);
    }
}

unsafe extern "system" fn message(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let done = SIGN.with_borrow(|s| s.as_ref().map(|s| s.paint()).is_some());
            if done {
                return 0;
            }
        }
        WM_ERASEBKGND => return 1,
        WM_TIMER => {
            // SAFETY: the timer and the window are of this thread.
            unsafe {
                KillTimer(window, 1);
                ShowWindow(window, SW_HIDE);
            }
            return 0;
        }
        _ => {}
    }
    // SAFETY: hands back to the system what it gave.
    unsafe { DefWindowProcW(window, msg, w, l) }
}

impl Sign {
    fn paint(&self) {
        let k = &self.look;
        k.paint(self.window, |dc, r| {
            let color = if self.bad { k.bad } else { k.accent };
            k.fill(dc, RECT { right: k.px(4), ..r }, color);
            let row = |top: i32, h: i32| RECT { left: k.px(24), right: r.right - k.px(20), top: k.px(top), bottom: k.px(top + h) };
            k.write(dc, &self.title, row(12, 18), Font::Small, k.soft, DT_LEFT);
            for (i, l) in self.lines.iter().enumerate() {
                k.write(dc, l, row(31 + 26 * i as i32, 26), Font::Big, k.text, DT_LEFT);
            }
        });
    }
}
