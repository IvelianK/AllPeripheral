// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Colors, letters and sizes of the page, for the two small windows of Windows.

use super::wide;
use crate::store::{Ui, brightness};
use std::{mem, ptr};
use windows_sys::Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, UI::{Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW}, HiDpi::*, WindowsAndMessaging::*}};

pub struct Look {
    pub panel: COLORREF,
    pub raised: COLORREF,
    pub line: COLORREF,
    pub text: COLORREF,
    pub soft: COLORREF,
    pub accent: COLORREF,
    pub tint: COLORREF,
    pub bad: COLORREF,
    /// Colors chosen in Windows, where a fill does not stand out by itself.
    pub contrast: bool,
    /// Of the whole window, from 0 to 255.
    pub alpha: u8,
    pub motion: bool,
    corners: u8,
    dpi: u32,
    fonts: [HFONT; 4],
}

#[derive(Clone, Copy)]
pub enum Font {
    Small,
    Normal,
    Big,
    /// The signs of Windows.
    Icon,
}

impl Font {
    pub const LEFT: &str = "\u{e76b}";
    pub const RIGHT: &str = "\u{e76c}";
    pub const DOWN: &str = "\u{e70d}";
    pub const UP: &str = "\u{e70e}";
}

/// Windows writes them as blue, green, red.
const fn rgb(c: u32) -> COLORREF {
    (c & 0xff) << 16 | c & 0xff00 | c >> 16
}

fn mix(below: COLORREF, above: COLORREF, much: f32) -> COLORREF {
    [0, 8, 16].iter().map(|s| (((below >> s & 0xff) as f32 * (1.0 - much) + (above >> s & 0xff) as f32 * much).round() as u32) << s).sum()
}

fn light(c: COLORREF) -> f32 {
    brightness(&format!("#{:06x}", rgb(c))).unwrap_or(0.0)
}

/// The color, as close as it can be while it can be read on that one.
fn legible(color: COLORREF, on: COLORREF) -> COLORREF {
    let ratio = |c| {
        let (a, b) = (light(c), light(on));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    let end = if light(on) < 0.18 { 0xffffff } else { 0 };
    (0..=20).map(|i| mix(color, end, i as f32 / 20.0)).find(|c| ratio(*c) >= 4.5).unwrap_or(end)
}

fn chosen(c: &Option<String>) -> Option<COLORREF> {
    u32::from_str_radix(c.as_ref()?.strip_prefix('#')?, 16).ok().map(rgb)
}

/// The theme of the page or, if automatic, that of Windows.
fn dark(theme: Option<&str>) -> bool {
    match theme {
        Some(t) => t == "dark",
        None => windows_registry::CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").and_then(|k| k.get_u32("AppsUseLightTheme")).is_ok_and(|light| light == 0),
    }
}

/// Whether Windows is asked to animate.
fn moves() -> bool {
    let mut on = 1i32;
    // SAFETY: the number lives through the call.
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut _ as _, 0) == 0 || on != 0 }
}

fn high_contrast() -> bool {
    // SAFETY: plain data struct with its size, which lives through the call.
    unsafe {
        let mut h: HIGHCONTRASTW = mem::zeroed();
        h.cbSize = mem::size_of::<HIGHCONTRASTW>() as u32;
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, &mut h as *mut _ as _, 0) != 0 && h.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}

impl Look {
    pub fn new(ui: &Ui, monitor: HMONITOR) -> Self {
        let (mut dpi, mut same) = (96, 96);
        // SAFETY: both numbers live through the call; on failure they keep theirs.
        unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same) };
        Self::sized(ui, dpi)
    }

    pub(super) fn sized(ui: &Ui, dpi: u32) -> Self {
        let dpi = dpi * ui.look.size as u32 / 100;
        let font = |px: i32, name: &str, quality: u8| {
            // SAFETY: plain data struct; the name fits and stays terminated.
            unsafe {
                let mut f: LOGFONTW = mem::zeroed();
                (f.lfHeight, f.lfWeight, f.lfQuality) = (-(px * dpi as i32 / 96), FW_NORMAL as i32, quality);
                f.lfFaceName.iter_mut().zip(wide(name)).for_each(|(to, c)| *to = c);
                CreateFontIndirectW(&f)
            }
        };
        let fonts = [font(13, "Bahnschrift", CLEARTYPE_QUALITY), font(15, "Bahnschrift", CLEARTYPE_QUALITY), font(18, "Bahnschrift", CLEARTYPE_QUALITY), font(10, "Segoe MDL2 Assets", ANTIALIASED_QUALITY)];
        let contrast = high_contrast();
        let night = dark(ui.scheme());
        let [mut panel, mut raised, mut line, text, mut soft, mut accent, mut tint, mut bad] = if contrast {
            // SAFETY: no pointers.
            [COLOR_WINDOW, COLOR_WINDOW, COLOR_WINDOWTEXT, COLOR_WINDOWTEXT, COLOR_WINDOWTEXT, COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT].map(|c| unsafe { GetSysColor(c) })
        } else if night {
            [0x1f2124, 0x2a2c30, 0x34373c, 0xedebe5, 0xa5a49d, 0xff7a33, 0x38261d, 0xff8fa6].map(rgb)
        } else {
            [0xf8f7f3, 0xeceae4, 0xd3cfc4, 0x1b1c1e, 0x5c5a53, 0xb83c00, 0xf3ddd1, 0xa3123a].map(rgb)
        };
        if !contrast {
            if let Some(back) = chosen(&ui.look.back) {
                // One in the middle would leave no text that can be read on it.
                let end = if night { 0 } else { 0xffffff };
                let back = (0..=40).map(|i| mix(back, end, i as f32 / 40.0)).find(|c| if night { light(*c) <= 0.05 } else { light(*c) >= 0.5 }).unwrap_or(end);
                [panel, raised, line] = if night { [0.05, 0.1, 0.16].map(|n| mix(back, 0xffffff, n)) } else { [mix(back, 0xffffff, 0.6), back, mix(back, 0, 0.12)] };
            }
            if let Some(c) = chosen(&ui.look.accent) {
                accent = legible(c, raised);
                tint = mix(panel, accent, 0.16);
            }
            [soft, bad] = [soft, bad].map(|c| legible(c, raised));
        }
        let alpha = if contrast { 255 } else { 255 - (ui.look.clear as u16 * 7 / 10) as u8 };
        Look { panel, raised, line, text, soft, accent, tint, bad, contrast, alpha, motion: ui.look.motion && moves(), corners: ui.look.round, dpi, fonts }
    }

    /// From the pixels of the design to those of the screen.
    pub fn px(&self, n: i32) -> i32 {
        n * self.dpi as i32 / 96
    }

    pub fn fill(&self, dc: HDC, r: RECT, color: COLORREF) {
        // SAFETY: the brush of the context is a stock one, and `r` lives through the call.
        unsafe {
            SetDCBrushColor(dc, color);
            FillRect(dc, &r, GetStockObject(DC_BRUSH) as HBRUSH);
        }
    }

    /// With round corners, which are smoothed against what is below.
    pub fn round(&self, dc: HDC, r: RECT, radius: i32, color: COLORREF) {
        let n = radius.min((r.bottom - r.top) / 2).min((r.right - r.left) / 2).max(0);
        self.fill(dc, RECT { top: r.top + n, bottom: r.bottom - n, ..r }, color);
        for row in 0..n {
            let mut from = n;
            for x in 0..n {
                let far = |i: i32| (n - i) as f32 - 0.5;
                let cover = (n as f32 + 0.5 - far(x).hypot(far(row))).clamp(0.0, 1.0);
                if cover >= 1.0 {
                    from = x;
                    break;
                }
                if cover > 0.0 {
                    for (x, y) in [(r.left + x, r.top + row), (r.right - 1 - x, r.top + row), (r.left + x, r.bottom - 1 - row), (r.right - 1 - x, r.bottom - 1 - row)] {
                        // SAFETY: no pointers; outside the bitmap it does nothing.
                        unsafe { SetPixelV(dc, x, y, mix(GetPixel(dc, x, y), color, cover)) };
                    }
                }
            }
            for top in [r.top + row, r.bottom - 1 - row] {
                self.fill(dc, RECT { left: r.left + from, right: r.right - from, top, bottom: top + 1 }, color);
            }
        }
    }

    /// The same with an edge.
    pub fn frame(&self, dc: HDC, r: RECT, radius: i32, edge: (i32, COLORREF), color: COLORREF) {
        let e = edge.0;
        self.round(dc, r, radius, edge.1);
        self.round(dc, RECT { left: r.left + e, top: r.top + e, right: r.right - e, bottom: r.bottom - e }, radius - e, color);
    }

    /// One line, cut with an ellipsis if it does not fit.
    pub fn write(&self, dc: HDC, text: &str, mut r: RECT, font: Font, color: COLORREF, align: DRAW_TEXT_FORMAT) {
        let text = wide(text);
        // SAFETY: a terminated string and a rectangle that live through the call; the previous font goes back.
        unsafe {
            let old = SelectObject(dc, self.fonts[font as usize] as _);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, color);
            DrawTextW(dc, text.as_ptr(), -1, &mut r, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align);
            SelectObject(dc, old);
        }
    }

    pub fn width(&self, dc: HDC, text: &str, font: Font) -> i32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut s = SIZE { cx: 0, cy: 0 };
        // SAFETY: the length is that of the string; the previous font goes back.
        unsafe {
            let old = SelectObject(dc, self.fonts[font as usize] as _);
            GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut s);
            SelectObject(dc, old);
        }
        s.cx
    }

    /// Paints the whole window at once, without flicker.
    pub fn paint(&self, window: HWND, draw: impl FnOnce(HDC, RECT)) {
        // SAFETY: what is created is freed here, and the structs live through each call.
        unsafe {
            let mut p: PAINTSTRUCT = mem::zeroed();
            let mut r: RECT = mem::zeroed();
            let screen = BeginPaint(window, &mut p);
            GetClientRect(window, &mut r);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, r.right, r.bottom);
            let old = SelectObject(dc, bitmap as _);
            self.fill(dc, r, self.panel);
            draw(dc, r);
            BitBlt(screen, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(bitmap as _);
            DeleteDC(dc);
            EndPaint(window, &p);
        }
    }

    /// Radius of what is inside the window.
    pub fn corner(&self) -> i32 {
        self.px((self.corners as i32 * 3 / 7).min(12))
    }

    /// Rounded corners and the color of the edge, where Windows has them.
    pub fn dress(&self, window: HWND) {
        let corners = if self.corners == 0 { DWMWCP_DONOTROUND } else if self.corners < 8 { DWMWCP_ROUNDSMALL } else { DWMWCP_ROUND };
        // SAFETY: numbers of 32 bits, with their size.
        unsafe {
            DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &corners as *const _ as _, 4);
            DwmSetWindowAttribute(window, DWMWA_BORDER_COLOR as u32, &self.line as *const _ as _, 4);
        }
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        for f in self.fonts {
            // SAFETY: created in `new` and not selected anywhere.
            unsafe { DeleteObject(f as _) };
        }
    }
}

/// The monitor and the part of it that the taskbar leaves free.
pub fn work_area(monitor: HMONITOR) -> RECT {
    // SAFETY: plain data struct with its size, which lives through the call.
    unsafe {
        let mut m: MONITORINFO = mem::zeroed();
        m.cbSize = mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut m);
        m.rcWork
    }
}

/// A window without a frame that does not show up in the taskbar. It starts hidden.
pub fn popup(class: &str, style: WINDOW_EX_STYLE, message: WNDPROC) -> HWND {
    let class = wide(class);
    // SAFETY: the strings live through each call and the class stays registered.
    unsafe {
        let instance = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(ptr::null());
        let c = WNDCLASSW { lpfnWndProc: message, hInstance: instance, lpszClassName: class.as_ptr(), hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW), ..mem::zeroed() };
        RegisterClassW(&c);
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | style, class.as_ptr(), wide("AllPeripheral").as_ptr(), WS_POPUP, 0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), instance, ptr::null())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_color_can_be_read() {
        let ratio = |a, b| (light(a) + 0.05) / (light(b) + 0.05);
        for (color, on) in [(0x000000, 0x242120), (0x7a7a7a, 0x242120)] {
            assert!(ratio(legible(color, on), on) >= 4.5);
        }
        assert!(ratio(0xf3f7f8, legible(0xffffff, 0xf3f7f8)) >= 4.5);
        assert_eq!(legible(rgb(0xff7a33), rgb(0x1f2124)), rgb(0xff7a33));
    }

    #[test]
    fn mix_of_two_colors() {
        assert_eq!([mix(0x102030, 0xffffff, 0.0), mix(0x102030, 0xa0b0c0, 1.0), mix(0, 0xfe8040, 0.5)], [0x102030, 0xa0b0c0, 0x7f4020]);
    }
}
