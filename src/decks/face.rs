// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! What is drawn on a key: a color and a short text, with the letters of the system.

use ab_glyph::{Font, FontVec, GlyphId, PxScale, ScaleFont, point};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Bmp,
    Jpeg,
}

/// How the image goes for the person to see it straight.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Turn {
    None,
    Half,
    /// Rows for columns.
    Swapped,
    /// To the right.
    Quarter,
    /// To the left.
    ThreeQuarters,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Screen {
    pub w: usize,
    pub h: usize,
    pub format: Format,
    pub turn: Turn,
}

/// Three bytes for each pixel, by rows.
pub type Pixels = Vec<u8>;

impl Screen {
    pub fn encode(&self, rgb: &Pixels) -> Vec<u8> {
        let turned = self.turned(rgb);
        match self.format {
            Format::Jpeg => super::jpeg::encode(&turned, self.w, self.h, 90),
            Format::Bmp => self.bmp(&turned),
        }
    }

    fn turned(&self, rgb: &Pixels) -> Pixels {
        let (w, h) = (self.w, self.h);
        assert!(w == h || matches!(self.turn, Turn::None | Turn::Half));
        (0..w * h).flat_map(|p| {
            let (x, y) = (p % w, p / w);
            let (x, y) = match self.turn {
                Turn::None => (x, y),
                Turn::Half => (w - 1 - x, h - 1 - y),
                Turn::Swapped => (y, x),
                Turn::Quarter => (y, h - 1 - x),
                Turn::ThreeQuarters => (w - 1 - y, x),
            };
            let at = 3 * (y * w + x);
            [rgb[at], rgb[at + 1], rgb[at + 2]]
        }).collect()
    }

    /// 24 bits for each pixel, from the last row to the first one. No width here needs filling up to four bytes.
    fn bmp(&self, rgb: &Pixels) -> Vec<u8> {
        assert!(self.w.is_multiple_of(4));
        let mut out = b"BM".to_vec();
        for n in [54 + rgb.len(), 0, 54, 40, self.w, self.h, 1 | 24 << 16, 0, rgb.len(), 3780, 3780, 0, 0] {
            out.extend((n as u32).to_le_bytes());
        }
        out.extend(rgb.chunks(3 * self.w).rev().flat_map(|row| row.chunks(3).flat_map(|p| [p[2], p[1], p[0]])));
        out
    }
}

/// The fonts of the system, each one read when a letter needs it.
#[derive(Default)]
pub struct Fonts {
    ready: Vec<FontVec>,
    tried: usize,
}

impl Fonts {
    fn glyph(&mut self, c: char) -> Option<(usize, GlyphId)> {
        loop {
            if let Some(found) = self.ready.iter().enumerate().map(|(i, f)| (i, f.glyph_id(c))).find(|(_, g)| g.0 != 0) {
                return Some(found);
            }
            let (path, index) = candidate(self.tried, c)?;
            self.tried += 1;
            if let Some(f) = std::fs::read(path).ok().and_then(|b| FontVec::try_from_vec_and_index(b, index).ok()) {
                self.ready.push(f);
            }
        }
    }
}

/// The next font to look in. Bold ones, which read better at this size.
#[cfg(windows)]
fn candidate(tried: usize, _: char) -> Option<(PathBuf, u32)> {
    // Latin and Cyrillic, Japanese, Korean, Chinese and signs.
    const FILES: [&str; 7] = ["segoeuib.ttf", "arialbd.ttf", "YuGothB.ttc", "malgunbd.ttf", "msyhbd.ttc", "seguisym.ttf", "seguiemj.ttf"];
    let folder = PathBuf::from(std::env::var_os("SystemRoot")?).join("fonts");
    FILES.get(tried).map(|f| (folder.join(f), 0))
}

#[cfg(target_os = "macos")]
fn candidate(tried: usize, _: char) -> Option<(PathBuf, u32)> {
    const FILES: [&str; 3] = ["/System/Library/Fonts/Supplemental/Arial Bold.ttf", "/System/Library/Fonts/Supplemental/Arial Unicode.ttf", "/System/Library/Fonts/Helvetica.ttc"];
    FILES.get(tried).map(|f| (f.into(), 0))
}

#[cfg(target_os = "linux")]
fn candidate(tried: usize, c: char) -> Option<(PathBuf, u32)> {
    let wanted = match tried {
        0 => "sans-serif:bold".into(),
        1..8 => format!("sans-serif:bold:charset={:x}", c as u32),
        _ => return None,
    };
    let out = std::process::Command::new("fc-match").args(["-f", "%{index} %{file}", &wanted]).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let (index, file) = text.split_once(' ')?;
    // The upper half chooses a variation.
    Some((file.into(), index.parse::<u32>().ok()? & 0xffff))
}

struct Letter {
    glyph: Option<(usize, GlyphId)>,
    space: bool,
    /// Width for each point of height.
    wide: f32,
}

/// Splits it in lines that fit, between words or, with `cut`, anywhere. `None` if a word does not fit.
fn wrap(letters: &[Letter], room: f32, cut: bool) -> Option<Vec<&[Letter]>> {
    let mut lines = vec![];
    let mut from = 0;
    while let Some(start) = (from..letters.len()).find(|i| !letters[*i].space) {
        let (mut used, mut end, mut gap) = (0.0, start, None);
        while end < letters.len() && used + letters[end].wide <= room {
            if letters[end].space {
                gap = Some(end);
            }
            used += letters[end].wide;
            end += 1;
        }
        if end < letters.len() && !letters[end].space {
            match gap {
                Some(g) => end = g,
                None if cut => end = end.max(start + 1),
                None => return None,
            }
        }
        lines.push(&letters[start..end]);
        from = end;
    }
    Some(lines)
}

/// Black or white, whichever reads better on it. The same as in the page.
fn ink(color: [u8; 3]) -> u8 {
    let line = |c: u8| { let c = f32::from(c) / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } };
    if 0.2126 * line(color[0]) + 0.7152 * line(color[1]) + 0.0722 * line(color[2]) > 0.179 { 0 } else { 255 }
}

/// The text goes in the middle, as big as it fits. What does not fit in the smallest size is left out.
pub fn draw(s: &Screen, text: &str, color: [u8; 3], fonts: &mut Fonts) -> Pixels {
    let mut out: Pixels = color.repeat(s.w * s.h);
    let letters: Vec<Letter> = text.chars().filter_map(|c| {
        let glyph = fonts.glyph(c);
        let wide = glyph.map_or(0.3, |(f, g)| fonts.ready[f].as_scaled(1.0).h_advance(g));
        (glyph.is_some() || c.is_whitespace()).then_some(Letter { glyph, space: c.is_whitespace(), wide })
    }).collect();
    let (w, h) = (s.w as f32 * 0.92, s.h as f32 * 0.92);
    let (big, small) = (s.h as f32 * 0.34, s.h as f32 * 0.19);
    let mut size = big;
    let mut lines = loop {
        let last = size <= small;
        match wrap(&letters, w / size, last) {
            Some(lines) if last || lines.len() as f32 * size <= h => break lines,
            _ => size = (size - 1.0).max(small),
        }
    };
    lines.truncate((h / size) as usize);
    let ink = f32::from(ink(color));
    let mut y = (s.h as f32 - lines.len() as f32 * size) / 2.0;
    for line in lines {
        let mut x = (s.w as f32 - line.iter().map(|l| l.wide).sum::<f32>() * size) / 2.0;
        for l in line {
            if let Some((f, glyph)) = l.glyph {
                let font = fonts.ready[f].as_scaled(size);
                let placed = glyph.with_scale_and_position(PxScale::from(size), point(x, y + font.ascent()));
                if let Some(o) = font.outline_glyph(placed) {
                    let from = o.px_bounds().min;
                    o.draw(|dx, dy, much| {
                        let (px, py) = (from.x as i32 + dx as i32, from.y as i32 + dy as i32);
                        if (0..s.w as i32).contains(&px) && (0..s.h as i32).contains(&py) {
                            let at = 3 * (py as usize * s.w + px as usize);
                            for c in &mut out[at..at + 3] {
                                *c = (f32::from(*c) + (ink - f32::from(*c)) * much.clamp(0.0, 1.0)).round() as u8;
                            }
                        }
                    });
                }
            }
            x += l.wide * size;
        }
        y += size;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Screen = Screen { w: 72, h: 72, format: Format::Bmp, turn: Turn::None };

    #[test]
    fn each_turn_puts_the_corner_in_its_place() {
        // A red point near the top left corner, one to the right.
        let mut rgb = vec![0; 3 * 4 * 4];
        rgb[3] = 255;
        for (turn, at) in [(Turn::None, 1), (Turn::Half, 14), (Turn::Swapped, 4), (Turn::Quarter, 7), (Turn::ThreeQuarters, 8)] {
            let got = Screen { w: 4, h: 4, format: Format::Bmp, turn }.turned(&rgb);
            assert_eq!(got.iter().position(|v| *v == 255), Some(3 * at), "{turn:?}");
        }
    }

    #[test]
    fn a_bitmap_starts_with_the_last_row() {
        let mut rgb = vec![0; 3 * 72 * 72];
        rgb[0] = 0x12;
        let b = KEY.encode(&rgb);
        // The header of `BLANK_KEY_IMAGE` in python-elgato-streamdeck.
        let head = [0x42, 0x4d, 0xf6, 0x3c, 0, 0, 0, 0, 0, 0, 0x36, 0, 0, 0, 0x28, 0, 0, 0, 0x48, 0, 0, 0, 0x48, 0, 0, 0, 1, 0, 0x18, 0, 0, 0, 0, 0, 0xc0, 0x3c, 0, 0, 0xc4, 0x0e, 0, 0, 0xc4, 0x0e, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(b[..54], head);
        assert_eq!((b.len(), b[54 + 71 * 216 + 2]), (54 + 15552, 0x12));
    }

    #[test]
    fn any_text_fits() {
        let mut fonts = Fonts::default();
        // Without fonts, as in a bare system, only the color is left.
        let some = fonts.glyph('A').is_some();
        for text in ["", " ", "A", "DPI +100", "Razer Huntsman V3 Pro TKL", "Donaudampfschifffahrtsgesellschaft", "配置文件 プロファイル 프로필", "\u{10ffff}", "a\u{301}\u{200d}", &"W ".repeat(20), &"W".repeat(400)] {
            for s in [KEY, Screen { w: 200, h: 100, ..KEY }, Screen { w: 60, h: 60, ..KEY }] {
                let rgb = draw(&s, text, [0, 0, 80], &mut fonts);
                assert_eq!(rgb.len(), 3 * s.w * s.h);
                let marked = rgb.chunks(3).any(|p| p != [0, 0, 80]);
                assert!(!marked || some && !text.trim().is_empty(), "{text}");
                assert!(marked || !some || !text.contains(['A', 'W']), "{text}");
            }
        }
        assert_eq!((ink([255; 3]), ink([0; 3]), ink([255, 220, 0]), ink([0, 0, 255])), (0, 255, 0, 255));
    }
}
