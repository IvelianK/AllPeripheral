// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The small panel over the icon: a line for each device, for the audio and for the scenes, that unfolds with a click.

use super::look::{self, Font, Look};
use crate::{service::{Click, Section, Service}, web::text};
use std::{cell::RefCell, mem, sync::Arc, time::{Duration, Instant}};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

/// windows-sys has it among the controls, which are not used here.
const WM_MOUSELEAVE: u32 = 0x02a3;

const WIDTH: i32 = 330;
const HEAD: i32 = 52;
const ITEM: i32 = 34;
const FOOT: i32 = 44;
const EDGE: i32 = 6;
const TALLEST: i32 = 640;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Head(usize),
    Item(usize, usize),
    /// Opens the page.
    Foot,
}

struct Panel {
    window: HWND,
    look: Look,
    service: Arc<Service>,
    url: String,
    foot: String,
    sections: Vec<Section>,
    /// Title of the unfolded line: its place can change.
    open: Option<String>,
    at: Option<Row>,
    scroll: i32,
    /// Of the icon.
    icon: RECT,
    area: RECT,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static CLOSED: RefCell<Option<Instant>> = const { RefCell::new(None) };
}

fn window() -> Option<HWND> {
    PANEL.with_borrow(|p| p.as_ref().map(|p| p.window))
}

/// Whether it is in view, or was until this very click.
pub fn just_seen() -> bool {
    window().is_some() || CLOSED.with_borrow(|c| c.is_some_and(|c| c.elapsed() < Duration::from_millis(200)))
}

pub fn show(service: &Arc<Service>, lang: &str, url: &str, icon: RECT, keyboard: bool) {
    hide();
    let service = service.clone();
    let sections = service.sections();
    // What it says may be from a while ago.
    service.refresh();
    let theme = service.ui().theme;
    // SAFETY: the window belongs to this thread, and is not in use by `PANEL` yet when it gets its messages.
    unsafe {
        let monitor = MonitorFromRect(&icon, MONITOR_DEFAULTTONEAREST);
        let look = Look::new(theme.as_deref(), monitor);
        let window = look::popup("AllPeripheralPanel", 0, Some(message));
        if window.is_null() {
            return;
        }
        look.dress(window);
        let at = keyboard.then_some(if sections.is_empty() { Row::Foot } else { Row::Head(0) });
        PANEL.set(Some(Panel { window, look, service, url: url.into(), foot: text(lang, "Open AllPeripheral"), sections, open: None, at, scroll: 0, icon, area: look::work_area(monitor) }));
        place();
        ShowWindow(window, SW_SHOW);
        // Without it, a click outside would not close it.
        SetForegroundWindow(window);
        SetTimer(window, 1, 700, None);
    }
}

pub fn hide() {
    // Out of the cell first: destroying the window sends it messages.
    if let Some(p) = PANEL.take() {
        CLOSED.set(Some(Instant::now()));
        // SAFETY: the window belongs to this thread.
        unsafe { DestroyWindow(p.window) };
    }
}

/// Puts the window over the icon, with the height of its content.
fn place() {
    let Some((window, [x, y, w, h])) = PANEL.with_borrow_mut(|p| p.as_mut().map(|p| (p.window, p.bounds()))) else { return };
    // SAFETY: the window belongs to this thread.
    unsafe {
        SetWindowPos(window, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
        InvalidateRect(window, std::ptr::null(), 0);
    }
}

fn act(click: Click) {
    match click {
        Click::Act(a) => {
            if let Some(service) = PANEL.with_borrow(|p| p.as_ref().map(|p| p.service.clone())) {
                service.act(vec![a]);
            }
        }
        Click::Open(url) => {
            hide();
            drop(super::open(&url));
        }
    }
}

/// Does what the line under the mouse or the keyboard says.
fn choose() {
    let click = PANEL.with_borrow_mut(|p| {
        let p = p.as_mut()?;
        match p.at? {
            Row::Foot => Some(Click::Open(p.url.clone())),
            Row::Item(s, i) => Some(p.sections.get(s)?.items.get(i)?.click.clone()),
            Row::Head(s) => {
                let s = p.sections.get(s)?;
                if !s.items.is_empty() {
                    p.open = if p.open.as_ref() == Some(&s.title) { None } else { Some(s.title.clone()) };
                }
                s.click.clone()
            }
        }
    });
    if let Some(c) = click {
        act(c);
    }
    place();
}

unsafe extern "system" fn message(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Signed: a second monitor can be on the left.
    let y = (l >> 16) as i16 as i32;
    match msg {
        WM_PAINT if PANEL.with_borrow(|p| p.as_ref().map(Panel::paint)).is_some() => {}
        WM_ERASEBKGND => return 1,
        WM_ACTIVATE if w as u32 & 0xffff == WA_INACTIVE => hide(),
        WM_TIMER => {
            let service = PANEL.with_borrow(|p| p.as_ref().map(|p| p.service.clone()));
            if let Some(now) = service.map(|s| s.sections()) {
                let new = PANEL.with_borrow_mut(|p| p.as_mut().is_some_and(|p| p.sections != now && { p.sections = now; true }));
                if new {
                    place();
                }
            }
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
            // SAFETY: the struct lives through the call.
            unsafe { TrackMouseEvent(&mut t) };
            aim(|p| p.under(y));
        }
        WM_MOUSELEAVE => aim(|_| None),
        WM_LBUTTONUP => {
            aim(|p| p.under(y));
            choose();
        }
        WM_MOUSEWHEEL => {
            PANEL.with_borrow_mut(|p| p.as_mut().map(|p| p.scroll -= (w >> 16) as i16 as i32 * p.look.px(ITEM * 2) / WHEEL_DELTA as i32));
            place();
        }
        WM_KEYDOWN => match w as u16 {
            VK_ESCAPE => hide(),
            VK_RETURN | VK_SPACE => choose(),
            VK_DOWN | VK_TAB => aim(|p| p.near(1)),
            VK_UP => aim(|p| p.near(-1)),
            _ => {}
        },
        // SAFETY: hands back to the system what it gave.
        _ => return unsafe { DefWindowProcW(window, msg, w, l) },
    }
    0
}

fn aim(to: impl FnOnce(&mut Panel) -> Option<Row>) {
    let moved = PANEL.with_borrow_mut(|p| p.as_mut().is_some_and(|p| {
        let at = to(p);
        std::mem::replace(&mut p.at, at) != at
    }));
    if moved {
        place();
    }
}

/// Every line with its height, from top to bottom.
fn rows(sections: &[Section], open: Option<&str>) -> Vec<(Row, i32)> {
    let unfolded = |i: usize, s: &Section| if open == Some(&s.title) { (0..s.items.len()).map(|n| (Row::Item(i, n), ITEM)).collect() } else { vec![] };
    let all = sections.iter().enumerate().flat_map(|(i, s)| [(Row::Head(i), HEAD)].into_iter().chain(unfolded(i, s)));
    all.chain([(Row::Foot, FOOT)]).collect()
}

impl Panel {
    /// Each line with its place in the window.
    fn lines(&self) -> Vec<(Row, i32, i32)> {
        let mut y = self.look.px(EDGE) - self.scroll;
        rows(&self.sections, self.open.as_deref()).into_iter().map(|(r, h)| {
            let h = self.look.px(h);
            y += h;
            (r, y - h, h)
        }).collect()
    }

    fn under(&self, y: i32) -> Option<Row> {
        self.lines().into_iter().find(|(_, top, h)| (*top..top + h).contains(&y)).map(|(r, ..)| r)
    }

    /// The next line for the keyboard, brought into view.
    fn near(&mut self, by: isize) -> Option<Row> {
        let all = self.lines();
        let now = all.iter().position(|(r, ..)| Some(*r) == self.at);
        let next = now.map_or(if by > 0 { 0 } else { all.len() - 1 }, |i| (i as isize + by).rem_euclid(all.len() as isize) as usize);
        let (row, top, h) = all[next];
        let tall = self.bounds()[3];
        self.scroll += (top + h - tall).max(0) + top.min(0);
        Some(row)
    }

    /// Above the icon or, with the taskbar on top, below it; always inside the screen.
    fn bounds(&mut self) -> [i32; 4] {
        let k = &self.look;
        let gap = k.px(8);
        let all: i32 = rows(&self.sections, self.open.as_deref()).iter().map(|(_, h)| k.px(*h)).sum::<i32>() + 2 * k.px(EDGE);
        let (area, icon) = (self.area, self.icon);
        let h = all.min(k.px(TALLEST)).min(area.bottom - area.top - 2 * gap).max(1);
        self.scroll = self.scroll.clamp(0, all - h);
        let w = k.px(WIDTH);
        let inside = |v: i32, low: i32, high: i32| v.min(high).max(low);
        let x = inside((icon.left + icon.right - w) / 2, area.left + gap, area.right - w - gap);
        let above = icon.top + icon.bottom > area.top + area.bottom;
        let y = inside(if above { icon.top - gap - h } else { icon.bottom + gap }, area.top + gap, area.bottom - h - gap);
        [x, y, w, h]
    }

    fn paint(&self) {
        let k = &self.look;
        k.paint(self.window, |dc, all| {
            for (row, top, h) in self.lines() {
                let r = RECT { left: 0, right: all.right, top, bottom: top + h };
                if self.at == Some(row) {
                    k.fill(dc, r, k.raised);
                }
                let line = |left: i32, right: i32| RECT { left: k.px(left), right: all.right - k.px(right), ..r };
                match row {
                    Row::Foot => {
                        k.fill(dc, RECT { bottom: top + k.px(1).max(1), ..r }, k.line);
                        k.write(dc, &self.foot, line(18, 18), Font::Normal, k.accent, DT_LEFT);
                    }
                    Row::Item(s, i) => {
                        let item = &self.sections[s].items[i];
                        if item.on {
                            k.fill(dc, r, k.tint);
                            k.fill(dc, RECT { right: k.px(3), ..r }, k.accent);
                        }
                        k.write(dc, &item.label, line(34, 18), Font::Normal, if item.on { k.accent } else { k.text }, DT_LEFT);
                    }
                    Row::Head(s) => {
                        let s = &self.sections[s];
                        let side = if s.items.is_empty() { 18 } else { 38 };
                        if !s.items.is_empty() {
                            let sign = if self.open.as_ref() == Some(&s.title) { "−" } else { "+" };
                            k.write(dc, sign, line(0, 18), Font::Normal, k.soft, DT_RIGHT);
                        }
                        k.write(dc, &s.detail, line(0, side), Font::Small, if s.low { k.bad } else { k.soft }, DT_RIGHT);
                        let used = if s.detail.is_empty() { side } else { side + 52 };
                        if s.now.is_empty() {
                            k.write(dc, &s.title, line(18, used), Font::Normal, k.text, DT_LEFT);
                        } else {
                            let half = |from: i32, to: i32| RECT { top: top + k.px(from), bottom: top + k.px(to), ..line(18, used) };
                            k.write(dc, &s.title, half(7, 27), Font::Normal, k.text, DT_LEFT);
                            k.write(dc, &s.now, half(27, 45), Font::Small, if s.low && s.detail.is_empty() { k.bad } else { k.soft }, DT_LEFT);
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{actions::Action, service::Item};

    #[test]
    fn only_one_line_unfolds() {
        let item = |l: &str| Item { label: l.into(), on: false, click: Click::Act(Action::Mute) };
        let s = |t: &str| Section { title: t.into(), items: vec![item("a"), item("b")], ..Default::default() };
        let all = [s("Mouse"), s("Headset")];
        assert_eq!(rows(&all, None).iter().map(|r| r.0).collect::<Vec<_>>(), [Row::Head(0), Row::Head(1), Row::Foot]);
        assert_eq!(rows(&all, Some("Headset")).iter().map(|r| r.0).collect::<Vec<_>>(), [Row::Head(0), Row::Head(1), Row::Item(1, 0), Row::Item(1, 1), Row::Foot]);
        assert_eq!(rows(&[], Some("x")), [(Row::Foot, FOOT)]);
    }
}
