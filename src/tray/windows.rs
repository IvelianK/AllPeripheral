// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows notification area: a click opens the panel, two the page, and the right button the menu.

use super::{badge::badge, open, panel, quit, sign, wide};
use crate::{service::{Note, Service}, web::text};
use std::{cell::{Cell, RefCell}, mem, ptr, sync::{Arc, OnceLock, atomic::{AtomicPtr, Ordering}}, thread, time::Duration};
use windows_sys::Win32::{Foundation::*, Globalization::GetUserDefaultLocaleName, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*}};

const EVENT: u32 = WM_APP + 1;
/// Something to show, from another thread: a boxed `Note`.
const NOTE: u32 = WM_APP + 2;
/// NIN_SELECT with NINF_KEY; windows-sys does not provide it.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const OPEN: usize = 1;
const QUIT: usize = 2;
/// The one from `build.rs`: winresource numbers the icon 1.
const ICON: *const u16 = 1 as _;

struct State {
    url: String,
    service: Arc<Service>,
    /// Message saying Explorer has restarted and lost the icons.
    restarted: u32,
}
static STATE: OnceLock<State> = OnceLock::new();
static WINDOW: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(ptr::null_mut());

thread_local! {
    /// The press under way closes the panel, or is the second of a double click: letting go does nothing.
    static SPENT: Cell<bool> = const { Cell::new(false) };
    /// What the last notification opens. Without an address, the page.
    static NOTICE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The size of the icon in the taskbar, the icon and the same one with the mark of the microphone.
    static ICONS: Cell<(i32, HICON, HICON)> = const { Cell::new((0, ptr::null_mut(), ptr::null_mut())) };
    /// The one with a battery level, if it is in use.
    static LEVEL: Cell<HICON> = const { Cell::new(ptr::null_mut()) };
}

/// Shows the icon and stays here.
pub fn run(url: String, service: Arc<Service>) -> ! {
    // SAFETY: window and class owned by this thread, with strings that live through each call.
    unsafe {
        // Without this the icon and menu are blurry on scaled displays.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let restarted = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        let me = service.clone();
        let _ = STATE.set(State { url, service, restarted });
        let name = wide("AllPeripheral");
        let instance = GetModuleHandleW(ptr::null());
        let class = WNDCLASSW { lpfnWndProc: Some(message), hInstance: instance, lpszClassName: name.as_ptr(), ..mem::zeroed() };
        RegisterClassW(&class);
        // Hidden, but not message-only: those do not get Explorer's message.
        let window = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), instance, ptr::null());
        if !window.is_null() {
            WINDOW.store(window, Ordering::SeqCst);
            add(window);
            panel::warm();
            me.listen(Box::new(|n| {
                let n = Box::into_raw(Box::new(n));
                if PostMessageW(WINDOW.load(Ordering::SeqCst), NOTE, 0, n as LPARAM) == 0 {
                    drop(Box::from_raw(n));
                }
            }));
            let mut m: MSG = mem::zeroed();
            while GetMessageW(&mut m, ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&m);
            }
        }
    }
    // The rest still works without an icon.
    loop {
        thread::sleep(Duration::from_secs(3600));
    }
}

fn data(window: HWND) -> NOTIFYICONDATAW {
    // SAFETY: plain data struct, valid when zeroed.
    NOTIFYICONDATAW { cbSize: mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, ..unsafe { mem::zeroed() } }
}

/// Copies as much as fits, always terminated.
fn copy(to: &mut [u16], s: &str) {
    let last = to.len() - 1;
    to[..last].iter_mut().zip(wide(s)).for_each(|(to, c)| *to = c);
}

/// Picture and text of the icon, which say whether the microphone is muted and how much battery there is.
fn face(d: &mut NOTIFYICONDATAW) {
    d.uFlags |= NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    let muted = STATE.get().is_some_and(|s| s.service.muted());
    let tip = STATE.get().map(|s| s.service.tip()).filter(|t| !t.is_empty());
    copy(&mut d.szTip, tip.as_deref().unwrap_or("AllPeripheral"));
    let (plain, marked) = icons();
    d.hIcon = if muted && !marked.is_null() { marked } else { plain };
    let level = STATE.get().and_then(|s| s.service.on_icon()).map_or(ptr::null_mut(), |(percent, low)| {
        let n = ICONS.get().0;
        let icon = picture(ptr::null_mut(), n, |pixels| pixels.copy_from_slice(&badge(n as usize, percent, low)));
        if !muted || icon.is_null() {
            return icon;
        }
        let marked = mark(icon, n);
        // SAFETY: nobody else has it.
        unsafe { DestroyIcon(icon) };
        marked
    });
    if !level.is_null() {
        d.hIcon = level;
    }
    let old = LEVEL.replace(level);
    if !old.is_null() {
        // SAFETY: the taskbar has a copy of its own.
        unsafe { DestroyIcon(old) };
    }
}

/// Drawn again when the scale of the taskbar changes: what `GetSystemMetrics` says stays as it was on startup.
fn icons() -> (HICON, HICON) {
    // SAFETY: a null-terminated name; the old icons are only here, and the taskbar has copies of its own.
    unsafe {
        let bar = GetDpiForWindow(FindWindowW(wide("Shell_TrayWnd").as_ptr(), ptr::null()));
        let n = GetSystemMetricsForDpi(SM_CXSMICON, if bar == 0 { GetDpiForSystem() } else { bar });
        let (size, plain, marked) = ICONS.get();
        if size == n && !plain.is_null() {
            return (plain, marked);
        }
        let new = LoadImageW(GetModuleHandleW(ptr::null()), ICON, IMAGE_ICON, n, n, 0);
        if new.is_null() {
            return (plain, marked);
        }
        for old in [plain, marked].into_iter().filter(|i| !i.is_null()) {
            DestroyIcon(old);
        }
        let marked = mark(new, n);
        ICONS.set((n, new, marked));
        (new, marked)
    }
}

/// The same icon with a red dot in the corner.
fn mark(icon: HICON, n: i32) -> HICON {
    picture(icon, n, |pixels| {
        let (r, c) = (n as f32 * 0.3, n as f32 * 0.7);
        for (i, p) in pixels.iter_mut().enumerate() {
            let (x, y) = ((i as i32 % n) as f32 + 0.5, (i as i32 / n) as f32 + 0.5);
            // How much of the pixel the dot covers.
            let k = (r + 0.5 - ((x - c).powi(2) + (y - c).powi(2)).sqrt()).clamp(0.0, 1.0);
            let mix = |shift: u32, to: f32| (((*p >> shift & 0xff) as f32 * (1.0 - k) + to * k) as u32) << shift;
            *p = mix(24, 255.0) | mix(16, 229.0) | mix(8, 57.0) | mix(0, 70.0);
        }
    })
}

/// An icon of `n` by `n` pixels painted over another, if there is one. Null if Windows does not make it.
fn picture(under: HICON, n: i32, paint: impl FnOnce(&mut [u32])) -> HICON {
    if n <= 0 {
        return ptr::null_mut();
    }
    // SAFETY: what is created is freed here, except the icon, and only the pixels of the bitmap are touched.
    unsafe {
        let mut info: BITMAPINFO = mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: n, biHeight: -n, biPlanes: 1, biBitCount: 32, ..mem::zeroed() };
        let mut bits = ptr::null_mut();
        let dc = CreateCompatibleDC(ptr::null_mut());
        let color = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if color.is_null() {
            DeleteDC(dc);
            return ptr::null_mut();
        }
        let old = SelectObject(dc, color as _);
        if !under.is_null() {
            DrawIconEx(dc, 0, 0, under, n, n, 0, ptr::null_mut(), DI_NORMAL);
        }
        GdiFlush();
        paint(std::slice::from_raw_parts_mut(bits as *mut u32, (n * n) as usize));
        SelectObject(dc, old);
        DeleteDC(dc);
        let mask = CreateBitmap(n, n, 1, 1, ptr::null());
        let made = CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color });
        DeleteObject(mask as _);
        DeleteObject(color as _);
        made
    }
}

fn add(window: HWND) {
    let mut d = data(window);
    d.uFlags = NIF_MESSAGE;
    d.uCallbackMessage = EVENT;
    face(&mut d);
    // SAFETY: `d` lives through the calls.
    unsafe {
        // Windows also says it has restarted when the scale changes, with the icon still there: adding it again would fail forever.
        Shell_NotifyIconW(NIM_DELETE, &d);
        // If Explorer is not ready yet, it will send its message on startup and this runs again.
        // If it is busy, it does not: a timer tries again.
        if Shell_NotifyIconW(NIM_ADD, &d) == 0 {
            SetTimer(window, 1, 3000, None);
            return;
        }
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &d);
    }
}

pub fn remove() {
    let window = WINDOW.load(Ordering::SeqCst);
    if !window.is_null() {
        // SAFETY: the struct lives through the call; if the icon is not there, it just fails.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data(window)) };
    }
}

/// Where the icon is or, if Windows does not say, where the mouse is.
fn place(window: HWND) -> RECT {
    // SAFETY: plain data structs that live through the calls.
    unsafe {
        let who = NOTIFYICONIDENTIFIER { cbSize: mem::size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: window, uID: 1, guidItem: mem::zeroed() };
        let mut r: RECT = mem::zeroed();
        if Shell_NotifyIconGetRect(&who, &mut r) < 0 {
            let mut p: POINT = mem::zeroed();
            GetCursorPos(&mut p);
            r = RECT { left: p.x, right: p.x + 1, top: p.y, bottom: p.y + 1 };
        }
        r
    }
}

fn note(window: HWND, s: &State, n: Note) {
    let mut d = data(window);
    match n {
        // The panel already shows it.
        Note::Sign { bad: false, .. } if panel::just_seen() => return,
        Note::Sign { title, text, bad } => return sign::show(&s.service.ui(), title, &text, bad),
        Note::State => face(&mut d),
        Note::Notice { title, text, url } => {
            NOTICE.set(url);
            d.uFlags = NIF_INFO;
            copy(&mut d.szInfoTitle, &title);
            copy(&mut d.szInfo, &text);
        }
    }
    // SAFETY: `d` lives through the call.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}

unsafe extern "system" fn message(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(s) = STATE.get() else {
        // SAFETY: hands back to the system what it gave.
        return unsafe { DefWindowProcW(window, msg, w, l) };
    };
    match msg {
        EVENT => match l as u32 & 0xffff {
            WM_LBUTTONDOWN => SPENT.set(panel::just_seen()),
            WM_LBUTTONDBLCLK => {
                SPENT.set(true);
                panel::hide();
                drop(open(&s.url));
            }
            // Keyboard and mouse notify separately.
            NIN_SELECT if SPENT.take() => panel::hide(),
            which @ (NIN_SELECT | NIN_KEYSELECT) => panel::show(&s.service, &language(&s.service), &s.url, place(window), which == NIN_KEYSELECT),
            NIN_BALLOONUSERCLICK => drop(open(NOTICE.take().as_deref().unwrap_or(&s.url))),
            WM_CONTEXTMENU => {
                panel::hide();
                match menu(&language(&s.service), window, w as i16 as i32, (w >> 16) as i16 as i32) {
                    OPEN => drop(open(&s.url)),
                    QUIT => quit(&s.service),
                    _ => {}
                }
            }
            _ => {}
        },
        // SAFETY: only the listener sends it, with a box nobody else has.
        NOTE => note(window, s, *unsafe { Box::from_raw(l as *mut Note) }),
        m if m == s.restarted => add(window),
        WM_TIMER => {
            // SAFETY: the timer of this window.
            unsafe { KillTimer(window, 1) };
            add(window);
        }
        // Signing out or shutting down: whatever is being written to a device gets finished.
        WM_ENDSESSION if w != 0 => quit(&s.service),
        // SAFETY: hands back to the system what it gave.
        _ => return unsafe { DefWindowProcW(window, msg, w, l) },
    }
    0
}

/// That of the interface or, if automatic, that of Windows.
pub fn language(s: &Service) -> String {
    s.ui().lang.unwrap_or_else(system_language)
}

fn system_language() -> String {
    let mut b = [0; 85];
    // SAFETY: the buffer has the maximum size of a locale name, which the call is given.
    unsafe { GetUserDefaultLocaleName(b.as_mut_ptr(), b.len() as i32) };
    String::from_utf16_lossy(&b[..2])
}

pub fn alert(what: &str, error: &str) {
    let lang = system_language();
    let (what, name) = (wide(&format!("{}\n\n{}", text(&lang, what), text(&lang, error))), wide("AllPeripheral"));
    // SAFETY: null-terminated UTF-16 strings that live through the call.
    unsafe { MessageBoxW(ptr::null_mut(), what.as_ptr(), name.as_ptr(), MB_OK | MB_ICONERROR) };
}

/// The chosen item, or 0 if closed without choosing.
fn menu(lang: &str, window: HWND, x: i32, y: i32) -> usize {
    // SAFETY: the menu is destroyed right here and the strings live through each call.
    unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING, OPEN, wide(&text(lang, "Open AllPeripheral")).as_ptr());
        AppendMenuW(menu, MF_STRING, QUIT, wide(&text(lang, "Quit AllPeripheral")).as_ptr());
        SetMenuDefaultItem(menu, OPEN as u32, 0);
        // Unless in the foreground, the menu does not close on an outside click.
        SetForegroundWindow(window);
        let r = TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, x, y, window, ptr::null());
        DestroyMenu(menu);
        r as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_is_drawn_as_it_is() {
        for n in [16, 20, 24, 32] {
            let level = badge(n as usize, 47, false);
            let icon = picture(ptr::null_mut(), n, |p| p.copy_from_slice(&level));
            let marked = mark(icon, n);
            assert!(!icon.is_null() && !marked.is_null());
            let mut back = vec![];
            let copy = picture(icon, n, |p| back = p.to_vec());
            // The corners are see-through, and Windows rounds them its own way.
            let solid = |all: &[u32]| all.iter().zip(&level).filter(|(_, p)| **p >> 24 == 255).map(|(c, _)| c & 0xff_ffff).collect::<Vec<_>>();
            assert_eq!(solid(&back), solid(&level));
            for icon in [icon, marked, copy] {
                // SAFETY: they are its own.
                unsafe { DestroyIcon(icon) };
            }
        }
        assert!(picture(ptr::null_mut(), 0, |_| ()).is_null());
    }
}
