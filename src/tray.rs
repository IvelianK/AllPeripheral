// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows notification area icon: a click opens the interface and the menu closes the program.

use std::sync::Arc;

use crate::service::Service;

/// Opens the interface in the user's browser.
#[cfg(windows)]
pub fn open(url: &str) -> std::io::Result<()> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let (verb, url) = (wide("open"), wide(url));
    // SAFETY: null-terminated UTF-16 strings that live through the call.
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    if r as usize > 32 { Ok(()) } else { Err(std::io::Error::other("could not open the browser")) }
}

#[cfg(not(windows))]
pub fn open(url: &str) -> std::io::Result<()> {
    std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }).arg(url).spawn().map(|mut p| {
        let url = url.to_string();
        std::thread::spawn(move || {
            if !p.wait().is_ok_and(|s| s.success()) {
                eprintln!("no browser could be opened. The page is {url}");
            }
        });
    })
}

/// Says why it could not start: with an icon there is no console to read it in.
pub fn alert(error: &str) {
    #[cfg(windows)]
    windows::alert(error);
    // `main` prints it.
    #[cfg(not(windows))]
    let _ = error;
}

/// Closes the connections, removes the icon and exits.
pub fn quit(service: &Service) -> ! {
    service.stop();
    #[cfg(windows)]
    windows::remove();
    std::process::exit(0)
}

/// There is no icon, but signing out or Ctrl+C also has to finish what is being written to a device.
#[cfg(unix)]
pub fn start(_: String, service: Arc<Service>) {
    std::thread::spawn(move || {
        let (set, mut signal) = (ending(), 0);
        // SAFETY: both live through the call.
        if unsafe { libc::sigwait(&set, &mut signal) } == 0 {
            quit(&service);
        }
    });
}

#[cfg(unix)]
fn ending() -> libc::sigset_t {
    // SAFETY: plain data struct that `sigemptyset` initializes.
    unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        [libc::SIGTERM, libc::SIGINT, libc::SIGHUP].iter().for_each(|s| {
            libc::sigaddset(&mut set, *s);
        });
        set
    }
}

/// Leaves those signals to the thread of `start`. It has to run before there are others, which inherit it.
pub fn hold() {
    #[cfg(unix)]
    // SAFETY: the set lives through the call.
    unsafe {
        libc::pthread_sigmask(libc::SIG_BLOCK, &ending(), std::ptr::null_mut());
    }
}

#[cfg(windows)]
pub use windows::start;

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::web::text;
    use std::{mem, ptr, sync::{OnceLock, atomic::{AtomicPtr, Ordering}}, thread};
    use windows_sys::Win32::{Foundation::*, Globalization::GetUserDefaultLocaleName, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*}};

    const EVENT: u32 = WM_APP + 1;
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

    pub fn start(url: String, service: Arc<Service>) {
        thread::spawn(move || {
            // SAFETY: window and class owned by this thread, with strings that live through each call.
            unsafe {
                // Without this the icon and menu are blurry on scaled displays.
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let restarted = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
                if STATE.set(State { url, service, restarted }).is_err() {
                    return;
                }
                let name = wide("AllPeripheral");
                let instance = GetModuleHandleW(ptr::null());
                let class = WNDCLASSW { lpfnWndProc: Some(message), hInstance: instance, lpszClassName: name.as_ptr(), ..mem::zeroed() };
                RegisterClassW(&class);
                // Hidden, but not message-only: those do not get Explorer's message.
                let window = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), instance, ptr::null());
                if window.is_null() {
                    return;
                }
                WINDOW.store(window, Ordering::SeqCst);
                add(window);
                let mut m: MSG = mem::zeroed();
                while GetMessageW(&mut m, ptr::null_mut(), 0, 0) > 0 {
                    DispatchMessageW(&m);
                }
            }
        });
    }

    fn data(window: HWND) -> NOTIFYICONDATAW {
        // SAFETY: plain data struct, valid when zeroed.
        NOTIFYICONDATAW { cbSize: mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, ..unsafe { mem::zeroed() } }
    }

    fn add(window: HWND) {
        let mut d = data(window);
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = EVENT;
        for (to, c) in d.szTip.iter_mut().zip(wide("AllPeripheral")) {
            *to = c;
        }
        // SAFETY: `d` lives through the calls; the shared icon must not be freed.
        unsafe {
            d.hIcon = LoadImageW(GetModuleHandleW(ptr::null()), ICON, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_SHARED);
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

    unsafe extern "system" fn message(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let Some(s) = STATE.get() else {
            // SAFETY: hands back to the system what it gave.
            return unsafe { DefWindowProcW(window, msg, w, l) };
        };
        match msg {
            EVENT => match l as u32 & 0xffff {
                // Keyboard and mouse notify separately.
                NIN_SELECT | NIN_KEYSELECT => drop(open(&s.url)),
                WM_CONTEXTMENU => match menu(&language(&s.service), window, w as i16 as i32, (w >> 16) as i16 as i32) {
                    OPEN => drop(open(&s.url)),
                    QUIT => quit(&s.service),
                    _ => {}
                },
                _ => {}
            },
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
    fn language(s: &Service) -> String {
        s.ui().lang.unwrap_or_else(system_language)
    }

    fn system_language() -> String {
        let mut b = [0; 85];
        // SAFETY: the buffer has the maximum size of a locale name, which the call is given.
        unsafe { GetUserDefaultLocaleName(b.as_mut_ptr(), b.len() as i32) };
        String::from_utf16_lossy(&b[..2])
    }

    pub fn alert(error: &str) {
        let (what, name) = (wide(&format!("{}\n\n{error}", text(&system_language(), "AllPeripheral could not start."))), wide("AllPeripheral"));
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
}
