// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The small panel over the icon: one line for each device with its profiles, the audio, the microphone and the scenes.
//! It draws what is already known; devices and audio are asked in other threads.

use super::look::{self, Font, Look};
use crate::{actions::{Action, Step, step}, audio::{self, Audio}, service::{Click, Line, Section, Service}, web::text};
use std::{cell::RefCell, mem, sync::{Arc, Mutex, mpsc::{Sender, channel}}, thread, time::{Duration, Instant}};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::{Accessibility::NotifyWinEvent, Input::KeyboardAndMouse::*, WindowsAndMessaging::*}};

/// windows-sys has it among the controls, which are not used here.
const WM_MOUSELEAVE: u32 = 0x02a3;
/// Another thread finished: with 1, what a click asked for; with 0, a look at the audio.
const DONE: u32 = WM_APP + 1;

/// The timer that makes it appear little by little.
const FADE: usize = 2;

const WIDTH: i32 = 360;
const PAD: i32 = 14;
const EDGE: i32 = 6;
const ROW: i32 = 36;
const ITEM: i32 = 30;
const HEADING: i32 = 24;
const RULE: i32 = 11;
const FOOT: i32 = 40;
/// Height of what can be clicked in a line.
const BOX: i32 = 26;
const GAP: i32 = 4;
/// Where the battery and the controls of a device start.
const BATTERY: i32 = 118;
const CONTROLS: i32 = 168;
const TALLEST: i32 = 640;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Notice(usize),
    Name(usize),
    Battery(usize),
    /// In place of the controls, when there is nothing to choose.
    State(usize),
    Chip(usize, usize),
    /// Unfolds the list.
    Drop(usize),
    Turn(usize, Step),
    Switch(usize),
    Heading(usize, usize),
    Item(usize, usize),
    Rule,
    Empty,
    Open,
    Settings,
}

impl Part {
    fn clickable(self) -> bool {
        !matches!(self, Part::Name(_) | Part::Battery(_) | Part::State(_) | Part::Heading(..) | Part::Rule | Part::Empty)
    }

    /// Always in view.
    fn foot(self) -> bool {
        matches!(self, Part::Open | Part::Settings)
    }
}

struct Words {
    open: String,
    settings: String,
    empty: String,
    active: String,
    muted: String,
    previous: String,
    next: String,
}

struct Panel {
    window: HWND,
    look: Look,
    service: Arc<Service>,
    url: String,
    words: Words,
    sections: Vec<Section>,
    parts: Vec<(Part, RECT)>,
    /// Height of everything, which may not fit.
    tall: i32,
    /// Which list is unfolded: its place can change.
    open: Option<String>,
    at: Option<Part>,
    /// It was the keyboard that moved.
    keys: bool,
    scroll: i32,
    /// For what a device has to do, and for the rest, which does not wait for it.
    work: [Sender<Option<Click>>; 2],
    /// Clicks not finished yet: until then, what is drawn is what they asked for.
    pending: usize,
    looking: bool,
    /// How opaque it is so far.
    shown: u8,
    /// Of the icon.
    icon: RECT,
    area: RECT,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static CLOSED: RefCell<Option<Instant>> = const { RefCell::new(None) };
}

/// What there was the last time, to draw without waiting.
static AUDIO: Mutex<Option<Audio>> = Mutex::new(None);

fn listen() {
    let now = audio::read().ok();
    *AUDIO.lock().unwrap_or_else(|e| e.into_inner()) = now;
}

fn lines(service: &Service) -> Vec<Section> {
    let audio = AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clone();
    service.lines(audio.as_ref())
}

/// So that the first time also has the audio.
pub fn warm() {
    thread::spawn(listen);
}

/// It ends with the panel, once it has done what was asked.
fn worker(service: Arc<Service>, window: HWND, listens: bool) -> Sender<Option<Click>> {
    let (tx, rx) = channel::<Option<Click>>();
    let window = window as isize;
    thread::spawn(move || {
        for c in rx {
            if let Some(c) = &c {
                service.click(c);
            }
            if listens {
                listen();
            }
            // SAFETY: only a number goes; if the window is gone, it just fails.
            unsafe { PostMessageW(window as HWND, DONE, c.is_some() as WPARAM, 0) };
        }
    });
    tx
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
    let sections = lines(&service);
    // What it says may be from a while ago.
    service.refresh();
    let ui = service.ui();
    let t = |key: &str| text(lang, key);
    let words = Words { open: t("Open AllPeripheral"), settings: t("Settings"), empty: t("No compatible devices"), active: t("Active"), muted: t("Muted"), previous: t("Previous"), next: t("Next") };
    // SAFETY: the window belongs to this thread, and is not in use by `PANEL` yet when it gets its messages.
    unsafe {
        let monitor = MonitorFromRect(&icon, MONITOR_DEFAULTTONEAREST);
        let look = Look::new(&ui, monitor);
        let window = look::popup("AllPeripheralPanel", WS_EX_LAYERED, Some(message));
        if window.is_null() {
            return;
        }
        look.dress(window);
        let shown = if look.motion { 0 } else { look.alpha };
        SetLayeredWindowAttributes(window, 0, shown, LWA_ALPHA);
        let work = [worker(service.clone(), window, false), worker(service.clone(), window, true)];
        let mut p = Panel { window, look, service, url: url.into(), words, sections, parts: vec![], tall: 0, open: None, at: None, keys: keyboard, scroll: 0, work, pending: 0, looking: false, shown, icon, area: look::work_area(monitor) };
        p.arrange();
        if keyboard {
            p.at = p.near(1);
        }
        p.ask();
        PANEL.set(Some(p));
        place();
        ShowWindow(window, SW_SHOW);
        // Without it, a click outside would not close it.
        SetForegroundWindow(window);
        SetTimer(window, 1, 700, None);
        SetTimer(window, FADE, 15, None);
    }
    speak();
}

pub fn hide() {
    // Out of the cell first: destroying the window sends it messages.
    if let Some(p) = PANEL.take() {
        CLOSED.set(Some(Instant::now()));
        // SAFETY: the window belongs to this thread.
        unsafe { DestroyWindow(p.window) };
    }
}

/// Puts the window over the icon, with the height of its content, and draws it.
fn place() {
    let Some((window, [x, y, w, h])) = PANEL.with_borrow_mut(|p| p.as_mut().map(|p| (p.window, p.bounds()))) else { return };
    // SAFETY: the window belongs to this thread.
    unsafe {
        SetWindowPos(window, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_NOCOPYBITS);
        RedrawWindow(window, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
    }
}

/// The window is one piece for a screen reader: its name is what the keyboard is on.
fn speak() {
    let Some((window, name)) = PANEL.with_borrow(|p| p.as_ref().filter(|p| p.keys).map(|p| (p.window, p.at.map_or_else(|| "AllPeripheral".into(), |at| p.describe(at))))) else { return };
    // SAFETY: a terminated string that lives through the call; the window belongs to this thread.
    unsafe {
        SetWindowTextW(window, super::wide(&name).as_ptr());
        NotifyWinEvent(EVENT_OBJECT_FOCUS, window, OBJID_CLIENT, CHILDID_SELF as i32);
    }
}

/// Does what is under the mouse or the keyboard.
fn choose() {
    let url = PANEL.with_borrow_mut(|p| p.as_mut().and_then(Panel::choose));
    if let Some(url) = url {
        hide();
        drop(super::open(&url));
    }
    place();
    speak();
}

/// Draws again what changed since the last time, unless a click is still under way.
fn renew() {
    let Some(service) = PANEL.with_borrow(|p| p.as_ref().filter(|p| p.pending == 0).map(|p| p.service.clone())) else { return };
    let now = lines(&service);
    let new = PANEL.with_borrow_mut(|p| p.as_mut().is_some_and(|p| p.sections != now && {
        p.sections = now;
        p.arrange();
        true
    }));
    if new {
        place();
        speak();
    }
}

unsafe extern "system" fn message(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Signed: a second monitor can be on the left.
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    match msg {
        WM_PAINT if PANEL.with_borrow(|p| p.as_ref().map(Panel::paint)).is_some() => {}
        WM_ERASEBKGND => return 1,
        WM_ACTIVATE if w as u32 & 0xffff == WA_INACTIVE => hide(),
        WM_TIMER if w == FADE => PANEL.with_borrow_mut(|p| p.as_mut().map(Panel::fade)).unwrap_or(()),
        WM_TIMER => {
            PANEL.with_borrow_mut(|p| p.as_mut().map(Panel::ask));
        }
        DONE => {
            PANEL.with_borrow_mut(|p| p.as_mut().map(|p| if w == 1 { p.pending = p.pending.saturating_sub(1) } else { p.looking = false }));
            renew();
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
            // SAFETY: the struct lives through the call.
            unsafe { TrackMouseEvent(&mut t) };
            aim(false, |p| p.under(x, y));
        }
        // What the keyboard is on stays.
        WM_MOUSELEAVE => aim(false, |p| p.at.filter(|_| p.keys)),
        WM_LBUTTONUP => {
            aim(false, |p| p.under(x, y));
            choose();
        }
        WM_MOUSEWHEEL => {
            PANEL.with_borrow_mut(|p| p.as_mut().map(|p| p.scroll -= (w >> 16) as i16 as i32 * p.look.px(ITEM * 2) / WHEEL_DELTA as i32));
            place();
        }
        WM_KEYDOWN => match w as u16 {
            VK_ESCAPE => {
                if PANEL.with_borrow_mut(|p| p.as_mut().is_some_and(Panel::fold)) {
                    place();
                    speak();
                } else {
                    hide();
                }
            }
            VK_RETURN | VK_SPACE => {
                PANEL.with_borrow_mut(|p| p.as_mut().map(|p| p.keys = true));
                choose();
            }
            // SAFETY: no pointers.
            VK_TAB => aim(true, |p| p.near(if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 { -1 } else { 1 })),
            VK_RIGHT => aim(true, |p| p.near(1)),
            VK_LEFT => aim(true, |p| p.near(-1)),
            VK_DOWN => aim(true, |p| p.beyond(true)),
            VK_UP => aim(true, |p| p.beyond(false)),
            VK_HOME => aim(true, |p| p.stops().next().map(|(s, _)| s)),
            VK_END => aim(true, |p| p.stops().last().map(|(s, _)| s)),
            _ => {}
        },
        // SAFETY: hands back to the system what it gave.
        _ => return unsafe { DefWindowProcW(window, msg, w, l) },
    }
    0
}

fn aim(keys: bool, to: impl FnOnce(&mut Panel) -> Option<Part>) {
    let moved = PANEL.with_borrow_mut(|p| p.as_mut().is_some_and(|p| {
        let at = to(p);
        // A mouse that rests on nothing does not take the place of the keyboard.
        if !keys && at.is_none() && p.keys {
            return false;
        }
        let before = (p.at, p.keys);
        (p.at, p.keys) = (at, keys);
        if keys {
            p.reveal();
        }
        before != (at, keys)
    }));
    if moved {
        place();
        speak();
    }
}

/// Measures of the screen, apart so that they can be tested.
struct Ruler<'a> {
    px: &'a dyn Fn(i32) -> i32,
    width: &'a dyn Fn(&str, Font) -> i32,
    /// Of the window.
    wide: i32,
}

/// Everything with its place, from top to bottom, and how tall it is.
fn layout(sections: &[Section], open: Option<&str>, words: &Words, m: &Ruler) -> (Vec<(Part, RECT)>, i32) {
    let px = m.px;
    let (left, right) = (px(PAD), m.wide - px(PAD));
    let mut out = vec![];
    let mut y = px(EDGE);
    let label = sections.iter().filter(|s| s.line == Line::Audio).map(|s| (m.width)(&s.short, Font::Normal)).max().unwrap_or(0).min(px(130));
    let mut last = Line::Notice;
    if sections.iter().all(|s| s.line != Line::Device) {
        let first = sections.iter().take_while(|s| s.line == Line::Notice).count();
        let top = y + first as i32 * px(ROW);
        out.push((Part::Empty, RECT { left, right, top, bottom: top + px(ROW) }));
    }
    for (i, s) in sections.iter().enumerate() {
        // The microphone and the scenes share a line.
        let shared = s.line == Line::Scenes && last == Line::Microphone;
        if s.line != Line::Notice && s.line != Line::Device && matches!(last, Line::Notice | Line::Device) {
            if last == Line::Notice {
                y += px(ROW);
            }
            out.push((Part::Rule, RECT { left: 0, right: m.wide, top: y + px(RULE) / 2, bottom: y + px(RULE) / 2 + px(1).max(1) }));
            y += px(RULE);
        }
        if shared {
            y -= px(ROW);
        }
        let line = RECT { left, right, top: y, bottom: y + px(ROW) };
        let inner = y + (px(ROW) - px(BOX)) / 2;
        let piece = |left: i32, right: i32| RECT { left, right, top: inner, bottom: inner + px(BOX) };
        let from = px(CONTROLS);
        match s.line {
            Line::Notice => out.push((Part::Notice(i), RECT { left: px(EDGE), right: m.wide - px(EDGE), ..line })),
            Line::Device => {
                let battery = !s.detail.is_empty();
                out.push((Part::Name(i), RECT { right: px(if battery { BATTERY } else { CONTROLS } - GAP), ..line }));
                if battery {
                    out.push((Part::Battery(i), RECT { left: px(BATTERY), right: from - px(10), ..line }));
                }
                let chips: Vec<i32> = s.items.iter().filter(|i| !i.short.is_empty()).map(|i| ((m.width)(&i.short, Font::Small) + px(16)).max(px(BOX))).collect();
                let all = chips.iter().sum::<i32>() + px(GAP) * (chips.len() as i32 - 1);
                if s.items.is_empty() {
                    out.push((Part::State(i), RECT { left: from, ..line }));
                } else if s.away || chips.len() < s.items.len() || all > right - from {
                    out.push((Part::Drop(i), piece(from, right)));
                } else {
                    let mut x = from;
                    for (n, w) in chips.into_iter().enumerate() {
                        out.push((Part::Chip(i, n), piece(x, x + w)));
                        x += w + px(GAP);
                    }
                }
            }
            Line::Audio => {
                let from = left + label + px(12);
                out.push((Part::Name(i), RECT { right: from - px(GAP), ..line }));
                if s.items.len() > 1 {
                    let side = px(BOX + GAP);
                    out.push((Part::Turn(i, Step::Previous), piece(from, from + px(BOX))));
                    out.push((Part::Drop(i), piece(from + side, right - side)));
                    out.push((Part::Turn(i, Step::Next), piece(right - px(BOX), right)));
                } else {
                    out.push((Part::Drop(i), piece(from, right)));
                }
            }
            Line::Microphone => out.push((Part::Switch(i), RECT { left: px(EDGE), right: from - px(GAP), top: inner - px(2), bottom: inner + px(BOX + 2) })),
            Line::Scenes => {
                if !shared {
                    out.push((Part::Name(i), RECT { right: from - px(GAP), ..line }));
                }
                out.push((Part::Drop(i), piece(from, right)));
            }
        }
        y += px(ROW);
        if open == Some(&s.id) {
            for (n, item) in s.items.iter().enumerate() {
                if !item.group.is_empty() && (n == 0 || s.items[n - 1].group != item.group) {
                    out.push((Part::Heading(i, n), RECT { left: left + px(10), right, top: y, bottom: y + px(HEADING) }));
                    y += px(HEADING);
                }
                out.push((Part::Item(i, n), RECT { left, right, top: y, bottom: y + px(ITEM) }));
                y += px(ITEM);
            }
            y += px(GAP);
        }
        last = s.line;
    }
    if last == Line::Notice {
        y += px(ROW);
    }
    y += px(EDGE);
    // The line above them is of the foot.
    let foot = |left: i32, right: i32| RECT { left, right, top: y + px(GAP), bottom: y + px(FOOT) - px(GAP) };
    let half = m.wide - px(EDGE) - ((m.width)(&words.settings, Font::Normal) + 2 * px(PAD - EDGE)).min(m.wide / 2 - px(EDGE));
    out.push((Part::Open, foot(px(EDGE), half - px(GAP))));
    out.push((Part::Settings, foot(half, m.wide - px(EDGE))));
    (out, y + px(FOOT))
}

/// Above the icon or, if it is in the upper half, below it; always inside what the taskbar leaves free.
fn corner(area: &RECT, icon: &RECT, gap: i32, w: i32, h: i32) -> (i32, i32) {
    let inside = |v: i32, low: i32, high: i32| v.min(high).max(low);
    let above = icon.top + icon.bottom > area.top + area.bottom;
    let y = if above { icon.top - gap - h } else { icon.bottom + gap };
    (inside((icon.left + icon.right - w) / 2, area.left + gap, area.right - w - gap), inside(y, area.top + gap, area.bottom - h - gap))
}

/// The one in the next line in that direction that is closest to `from`; past the end, it goes on at the other one.
fn vertical(all: &[(Part, RECT)], from: &RECT, down: bool) -> Option<Part> {
    let past = |r: &RECT| if down { r.top >= from.bottom } else { r.bottom <= from.top };
    let near = |r: &RECT| if down { r.top } else { -r.bottom };
    let pool: Vec<_> = if all.iter().any(|(_, r)| past(r)) { all.iter().filter(|(_, r)| past(r)).collect() } else { all.iter().collect() };
    let line = pool.iter().min_by_key(|(_, r)| near(r))?.1;
    let middle = (from.left + from.right) / 2;
    let far = |r: &RECT| (r.left - middle).max(middle - r.right).max(0);
    pool.into_iter().filter(|(_, r)| r.top < line.bottom && r.bottom > line.top).min_by_key(|(_, r)| far(r)).map(|(p, _)| *p)
}

impl Panel {
    fn fade(&mut self) {
        self.shown = self.shown.saturating_add(self.look.alpha / 7 + 1).min(self.look.alpha);
        // SAFETY: the window and its timer belong to this thread.
        unsafe {
            SetLayeredWindowAttributes(self.window, 0, self.shown, LWA_ALPHA);
            if self.shown == self.look.alpha {
                KillTimer(self.window, FADE);
            }
        }
    }

    fn width(&self) -> i32 {
        self.look.px(WIDTH).min(self.area.right - self.area.left - 2 * self.look.px(8))
    }

    /// Measures everything again.
    fn arrange(&mut self) {
        let k = &self.look;
        // SAFETY: the context is given back.
        let dc = unsafe { GetDC(self.window) };
        let ruler = Ruler { px: &|n| k.px(n), width: &|t, f| k.width(dc, t, f), wide: self.width() };
        let (parts, tall) = layout(&self.sections, self.open.as_deref(), &self.words, &ruler);
        // SAFETY: the one from above.
        unsafe { ReleaseDC(self.window, dc) };
        (self.parts, self.tall) = (parts, tall);
        if self.at.is_some_and(|at| self.parts.iter().all(|(p, _)| *p != at)) {
            self.at = None;
        }
    }

    fn stops(&self) -> impl Iterator<Item = (Part, RECT)> {
        self.parts.iter().copied().filter(|(p, _)| p.clickable())
    }

    /// Asks for the audio, if it has not been asked yet.
    fn ask(&mut self) {
        if !mem::replace(&mut self.looking, true) {
            let _ = self.work[1].send(None);
        }
    }

    fn height(&self) -> i32 {
        let k = &self.look;
        self.tall.min(k.px(TALLEST)).min(self.area.bottom - self.area.top - 2 * k.px(8)).max(1)
    }

    /// From the place of the design to that of the window.
    fn shown(&self, part: Part, r: RECT) -> RECT {
        let by = if part.foot() { self.height() - self.tall } else { -self.scroll };
        RECT { top: r.top + by, bottom: r.bottom + by, ..r }
    }

    fn under(&self, x: i32, y: i32) -> Option<Part> {
        let foot = y >= self.height() - self.look.px(FOOT);
        self.stops().filter(|(p, _)| p.foot() == foot).find(|(p, r)| {
            let r = self.shown(*p, *r);
            (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
        }).map(|(p, _)| p)
    }

    fn near(&self, by: isize) -> Option<Part> {
        let all: Vec<_> = self.stops().map(|(p, _)| p).collect();
        let now = all.iter().position(|p| Some(*p) == self.at);
        let next = now.map_or(if by > 0 { 0 } else { all.len() - 1 }, |i| (i as isize + by).rem_euclid(all.len() as isize) as usize);
        all.get(next).copied()
    }

    fn beyond(&self, down: bool) -> Option<Part> {
        let all: Vec<_> = self.stops().collect();
        match all.iter().find(|(p, _)| Some(*p) == self.at) {
            Some((_, from)) => vertical(&all, from, down),
            None => self.near(if down { 1 } else { -1 }),
        }
    }

    /// Scrolls as little as possible so that it can be seen.
    fn reveal(&mut self) {
        let Some((part, r)) = self.parts.iter().copied().find(|(p, _)| Some(*p) == self.at) else { return };
        if !part.foot() {
            let (edge, free) = (self.look.px(EDGE), self.height() - self.look.px(FOOT));
            self.scroll = self.scroll.max(r.bottom + edge - free).min(r.top - edge);
        }
    }

    /// Closes the list. Says whether there was one.
    fn fold(&mut self) -> bool {
        let Some(id) = self.open.take() else { return false };
        self.arrange();
        self.at = self.sections.iter().position(|s| s.id == id).map(Part::Drop).filter(|_| self.keys);
        self.reveal();
        true
    }

    fn send(&mut self, c: Click, device: bool) {
        self.pending += self.work[usize::from(!device)].send(Some(c)).is_ok() as usize;
    }

    /// Marks an item as chosen and asks for it.
    fn pick(&mut self, s: usize, i: usize) -> Option<()> {
        let section = self.sections.get_mut(s)?;
        let click = section.items.get(i)?.click.clone();
        section.choose(i);
        let device = section.line == Line::Device;
        self.send(click, device);
        Some(())
    }

    /// Returns the address to open, if that is what it does.
    fn choose(&mut self) -> Option<String> {
        match self.at? {
            Part::Open => return Some(self.url.clone()),
            Part::Settings => return Some(format!("{}/preferences", self.url)),
            Part::Notice(s) => match self.sections.get(s)?.click.clone()? {
                Click::Open(url) => return Some(url),
                c => self.send(c, false),
            },
            Part::Chip(s, i) => self.pick(s, i)?,
            Part::Item(s, i) => {
                self.pick(s, i)?;
                self.fold();
            }
            Part::Turn(s, way) => {
                let items = &self.sections.get(s)?.items;
                let next = step(items.iter().position(|i| i.on), items.len(), way)?;
                self.pick(s, next)?;
            }
            Part::Switch(s) => {
                let s = self.sections.get_mut(s)?;
                s.low = !s.low;
                s.now = if s.low { &self.words.muted } else { &self.words.active }.clone();
                self.send(Click::Act(Action::Mute), false);
            }
            Part::Drop(s) => {
                let section = self.sections.get(s)?;
                if self.open.as_ref() == Some(&section.id) {
                    self.fold();
                } else {
                    let (end, on) = (section.items.len().checked_sub(1)?, section.items.iter().position(|i| i.on).unwrap_or(0));
                    self.open = Some(section.id.clone());
                    self.arrange();
                    // The whole list in view, or else its beginning; with the keyboard, where it is.
                    for part in [Part::Item(s, end), Part::Drop(s)] {
                        self.at = Some(part);
                        self.reveal();
                    }
                    if self.keys {
                        self.at = Some(Part::Item(s, on));
                        self.reveal();
                    }
                    return None;
                }
            }
            _ => return None,
        }
        self.arrange();
        None
    }

    /// Everything about it, for whoever does not see the panel.
    fn describe(&self, part: Part) -> String {
        let title = |s: &Section| if s.detail.is_empty() { s.title.clone() } else { format!("{}, {}", s.title, s.detail) };
        let now = |s: &Section| s.items.iter().find(|i| i.on && !s.away).map_or_else(|| s.now.clone(), |i| i.label.clone());
        let line = |s: &Section| format!("{}: {}", title(s), now(s));
        let Some(s) = (match part {
            Part::Open => return self.words.open.clone(),
            Part::Settings => return self.words.settings.clone(),
            Part::Notice(s) | Part::Name(s) | Part::Battery(s) | Part::State(s) | Part::Chip(s, _) | Part::Drop(s) | Part::Turn(s, _) | Part::Switch(s) | Part::Heading(s, _) | Part::Item(s, _) => self.sections.get(s),
            Part::Rule | Part::Empty => None,
        }) else { return String::new() };
        match part {
            Part::Notice(_) => s.title.clone(),
            Part::Chip(_, i) | Part::Item(_, i) => s.items.get(i).map_or_else(String::new, |i| {
                let group = if i.group.is_empty() { String::new() } else { format!("{}, ", i.group) };
                let on = if i.on { format!(", {}", self.words.active) } else { String::new() };
                format!("{}: {group}{}{on}", title(s), i.label)
            }),
            Part::Turn(_, way) => format!("{}. {}", if way == Step::Next { &self.words.next } else { &self.words.previous }, line(s)),
            _ => line(s),
        }
    }

    fn bounds(&mut self) -> [i32; 4] {
        let (w, h) = (self.width(), self.height());
        self.scroll = self.scroll.clamp(0, self.tall - h);
        let (x, y) = corner(&self.area, &self.icon, self.look.px(8), w, h);
        [x, y, w, h]
    }

    fn paint(&self) {
        self.look.paint(self.window, |dc, all| self.picture(dc, all));
    }

    fn picture(&self, dc: HDC, all: RECT) {
        let k = &self.look;
        for (part, r) in self.parts.iter().filter(|(p, _)| !p.foot()) {
            self.draw(dc, *part, self.shown(*part, *r));
        }
        let top = all.bottom - k.px(FOOT);
        if self.tall > all.bottom {
            // How far it goes and where it is.
            let free = top - 2 * k.px(EDGE);
            let long = self.tall - k.px(FOOT);
            let (from, tall) = (free * self.scroll / long, free * top / long);
            let y = k.px(EDGE) + from;
            k.round(dc, RECT { left: all.right - k.px(7), right: all.right - k.px(3), top: y, bottom: y + tall }, k.px(2), k.soft);
        }
        k.fill(dc, RECT { top, ..all }, k.panel);
        k.fill(dc, RECT { top, bottom: top + k.px(1).max(1), ..all }, k.line);
        for (part, r) in self.parts.iter().filter(|(p, _)| p.foot()) {
            self.draw(dc, *part, self.shown(*part, *r));
        }
    }

    fn draw(&self, dc: HDC, part: Part, r: RECT) {
        let k = &self.look;
        let hot = self.at == Some(part);
        let focus = hot && self.keys;
        let thin = k.px(1).max(1);
        let inset = |r: RECT, by: i32| RECT { left: r.left + k.px(by), right: r.right - k.px(by), ..r };
        // What only shows its shape when pointed at.
        let bare = || {
            if hot {
                k.frame(dc, r, k.corner(), if focus || k.contrast { (2 * thin, k.accent) } else { (0, k.raised) }, k.raised);
            }
        };
        let boxed = |on: bool| {
            let edge = if focus { (2 * thin, k.accent) } else { (thin, if on { k.accent } else if hot { k.soft } else { k.line }) };
            k.frame(dc, r, k.corner(), edge, if on { k.tint } else if hot { k.raised } else { k.panel });
        };
        match part {
            Part::Rule => k.fill(dc, r, k.line),
            Part::Empty => k.write(dc, &self.words.empty, r, Font::Normal, k.soft, DT_LEFT),
            Part::Open | Part::Settings => {
                bare();
                let (label, color) = if part == Part::Open { (&self.words.open, k.accent) } else { (&self.words.settings, k.text) };
                k.write(dc, label, inset(r, PAD - EDGE), Font::Normal, color, DT_LEFT);
            }
            Part::Notice(s) => {
                bare();
                k.write(dc, &self.sections[s].title, inset(r, PAD - EDGE), Font::Normal, k.accent, DT_LEFT);
            }
            Part::Name(s) => {
                let name = &self.sections[s].short;
                let font = if k.width(dc, name, Font::Normal) > r.right - r.left { Font::Small } else { Font::Normal };
                k.write(dc, name, r, font, k.text, DT_LEFT);
            }
            Part::Battery(s) => {
                let s = &self.sections[s];
                k.write(dc, &s.detail, r, Font::Small, if s.low { k.bad } else { k.soft }, DT_RIGHT);
            }
            Part::State(s) => k.write(dc, &self.sections[s].now, r, Font::Small, k.soft, DT_LEFT),
            Part::Heading(s, i) => k.write(dc, &self.sections[s].items[i].group, r, Font::Small, k.soft, DT_LEFT),
            Part::Chip(s, i) => {
                let i = &self.sections[s].items[i];
                boxed(i.on);
                k.write(dc, &i.short, r, Font::Small, if i.on { k.accent } else { k.text }, DT_CENTER);
            }
            Part::Item(s, i) => {
                let i = &self.sections[s].items[i];
                if i.on {
                    k.round(dc, r, k.corner(), k.tint);
                }
                bare();
                if i.on {
                    k.fill(dc, RECT { left: r.left + k.px(3), right: r.left + k.px(6), top: r.top + k.px(8), bottom: r.bottom - k.px(8) }, k.accent);
                }
                k.write(dc, &i.label, inset(r, 14), Font::Small, if i.on { k.accent } else { k.text }, DT_LEFT);
            }
            Part::Turn(_, way) => {
                boxed(false);
                k.write(dc, if way == Step::Next { Font::RIGHT } else { Font::LEFT }, r, Font::Icon, k.text, DT_CENTER);
            }
            Part::Drop(s) => {
                let s = &self.sections[s];
                boxed(false);
                let r = inset(r, 9);
                let sign = if self.open.as_ref() == Some(&s.id) { Font::UP } else { Font::DOWN };
                k.write(dc, sign, r, Font::Icon, k.soft, DT_RIGHT);
                let now = match s.line {
                    Line::Scenes if s.now.is_empty() => s.short.clone(),
                    Line::Scenes => format!("{}: {}", s.short, s.now),
                    _ => s.now.clone(),
                };
                k.write(dc, &now, RECT { right: r.right - k.px(16), ..r }, Font::Small, if s.away { k.soft } else { k.text }, DT_LEFT);
            }
            Part::Switch(s) => {
                bare();
                let s = &self.sections[s];
                let (w, h) = (k.px(32), k.px(18));
                let right = r.right - k.px(6);
                let top = (r.top + r.bottom - h) / 2;
                let pill = RECT { left: right - w, right, top, bottom: top + h };
                let on = !s.low;
                k.frame(dc, pill, h / 2, (thin, if on { k.accent } else { k.soft }), if on { k.accent } else { k.panel });
                let (gap, d) = (k.px(3), h - 2 * k.px(3));
                let x = if on { pill.right - gap - d } else { pill.left + gap };
                k.round(dc, RECT { left: x, right: x + d, top: top + gap, bottom: top + gap + d }, d / 2, if on { k.panel } else { k.bad });
                k.write(dc, &s.title, RECT { left: r.left + k.px(PAD - EDGE), right: pill.left - k.px(6), ..r }, Font::Normal, if on { k.text } else { k.bad }, DT_LEFT);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::Item;

    fn section(line: Line, id: &str, items: &[&str]) -> Section {
        let items = items.iter().map(|l| Item { label: l.to_string(), short: l.to_string(), group: String::new(), on: false, click: Click::Act(Action::Mute) }).collect();
        Section { line, id: id.into(), title: id.into(), short: id.into(), items, ..Default::default() }
    }

    /// Seven pixels for each letter, at any scale.
    fn see(all: &[Section], open: Option<&str>, scale: i32) -> (Vec<(Part, RECT)>, i32) {
        let words = Words { open: "Open AllPeripheral".into(), settings: "Settings".into(), empty: String::new(), active: String::new(), muted: String::new(), previous: String::new(), next: String::new() };
        let ruler = Ruler { px: &|n| n * scale / 100, width: &|t, _| t.chars().count() as i32 * 7 * scale / 100, wide: WIDTH * scale / 100 };
        layout(all, open, &words, &ruler)
    }

    fn parts(all: &[Section], open: Option<&str>) -> Vec<Part> {
        see(all, open, 100).0.into_iter().map(|p| p.0).collect()
    }

    #[test]
    fn profiles_are_chips_while_they_fit() {
        use Part::*;
        let all = [section(Line::Device, "Mouse", &["1", "2"]), section(Line::Device, "Keyboard", &["A long name", "Another long name"]), section(Line::Device, "Headset", &[])];
        assert_eq!(parts(&all, None), [Name(0), Chip(0, 0), Chip(0, 1), Name(1), Drop(1), Name(2), State(2), Open, Settings]);
        assert_eq!(parts(&all, Some("Keyboard")), [Name(0), Chip(0, 0), Chip(0, 1), Name(1), Drop(1), Item(1, 0), Item(1, 1), Name(2), State(2), Open, Settings]);
        let fifty: Vec<String> = (0..50).map(|n| n.to_string()).collect();
        assert_eq!(parts(&[section(Line::Device, "Mouse", &fifty.iter().map(|s| &**s).collect::<Vec<_>>())], None), [Name(0), Drop(0), Open, Settings]);
        let mut one = section(Line::Device, "Mouse", &["1", "2"]);
        one.items[0].short.clear();
        assert_eq!(parts(&[one.clone()], None)[1], Drop(0));
        one = section(Line::Device, "Mouse", &["1"]);
        (one.away, one.detail) = (true, "9 %".into());
        assert_eq!(parts(&[one], None), [Name(0), Battery(0), Drop(0), Open, Settings]);
    }

    #[test]
    fn audio_microphone_and_scenes() {
        use Part::*;
        let (mic, scenes) = (section(Line::Microphone, "Microphone", &[]), section(Line::Scenes, "scenes", &["Night"]));
        let all = [section(Line::Audio, "Output", &["a", "b"]), section(Line::Audio, "Input", &["a"]), mic, scenes.clone()];
        assert_eq!(parts(&all, None), [Empty, Rule, Name(0), Turn(0, Step::Previous), Drop(0), Turn(0, Step::Next), Name(1), Drop(1), Switch(2), Drop(3), Open, Settings]);
        assert_eq!(parts(&[section(Line::Notice, "New", &[]), section(Line::Device, "Mouse", &[]), scenes], None), [Notice(0), Name(1), State(1), Rule, Name(2), Drop(2), Open, Settings]);
        assert_eq!(parts(&[], None), [Empty, Open, Settings]);
    }

    #[test]
    fn nothing_overlaps_nor_leaves_the_window() {
        let long = "A name that does not fit anywhere at all, by far";
        let mut mouse = section(Line::Device, long, &["1", "2", "3", "4", "5"]);
        mouse.detail = "100 %".into();
        let all = [section(Line::Notice, long, &[]), mouse, section(Line::Device, "Headset", &[long, "Flat"]), section(Line::Audio, long, &[long, "b"]), section(Line::Microphone, long, &[]), section(Line::Scenes, "scenes", &[long, "b"])];
        for scale in [100, 125, 150, 175, 200, 225, 300] {
            for open in [None, Some("Headset"), Some(long), Some("scenes")] {
                for all in [&all[..], &all[2..], &all[3..], &all[..1], &[]] {
                    let (parts, tall) = see(all, open, scale);
                    for (i, (p, r)) in parts.iter().enumerate() {
                        assert!(r.left >= 0 && r.right <= WIDTH * scale / 100 && r.left < r.right && r.top >= 0 && r.top < r.bottom && r.bottom <= tall, "{p:?} at {scale}");
                        for (q, o) in &parts[..i] {
                            assert!(o.right <= r.left || r.right <= o.left || o.bottom <= r.top || r.bottom <= o.top, "{p:?} over {q:?} at {scale}, {open:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn up_and_down_go_to_the_closest() {
        use Part::*;
        let all = [section(Line::Device, "Mouse", &["1", "2", "3"]), section(Line::Device, "Keyboard", &["1", "2", "3", "4"])];
        let stops: Vec<_> = see(&all, None, 100).0.into_iter().filter(|(p, _)| p.clickable()).collect();
        let go = |from: Part, down| vertical(&stops, &stops.iter().find(|(p, _)| *p == from).unwrap().1, down).unwrap();
        assert_eq!([go(Chip(0, 2), true), go(Chip(1, 3), true), go(Settings, true), go(Open, false), go(Chip(0, 0), false)], [Chip(1, 2), Open, Chip(0, 2), Chip(1, 0), Open]);
    }

    #[test]
    fn next_to_the_icon_wherever_the_taskbar_is() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        // Below, above, on the left and on the right of a screen of 1920 by 1080, and below on another one at its left.
        assert_eq!(corner(&r(0, 0, 1920, 1032), &r(1700, 1040, 1724, 1064), 8, 360, 300), (1532, 724));
        assert_eq!(corner(&r(0, 48, 1920, 1080), &r(1700, 12, 1724, 36), 8, 360, 300), (1532, 56));
        assert_eq!(corner(&r(62, 0, 1920, 1080), &r(20, 1000, 44, 1024), 8, 360, 300), (70, 692));
        assert_eq!(corner(&r(0, 0, 1858, 1080), &r(1880, 1000, 1904, 1024), 8, 360, 300), (1490, 692));
        assert_eq!(corner(&r(-1920, 0, 0, 1032), &r(-100, 1040, -76, 1064), 8, 360, 300), (-368, 724));
    }
}
