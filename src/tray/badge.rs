// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The icon with a battery level in place of the logo.

/// The segments of each digit: top, upper right, lower right, bottom, lower left, upper left and middle, from the lowest bit.
const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

/// `n` rows of `n` pixels, as `0xAARRGGBB`: white numbers over dark, or over red if there is little left. They read on a light bar and on a dark one.
pub fn badge(n: usize, percent: u8, low: bool) -> Vec<u32> {
    let percent = percent.min(100);
    let full = percent == 100;
    let digits: Vec<usize> = percent.to_string().bytes().map(|b| usize::from(b - b'0')).collect();
    // In whole pixels, so that they are sharp in the 16 of a normal screen.
    let stroke = (n / if full { 12 } else { 8 }).max(1);
    let (side, top) = ((n / 12).max(1), n / 7);
    let wide = if full { (n - 2 * side - 3 * stroke) / 2 } else { (n - 2 * side - stroke) / 2 };
    let high = n - 2 * top;
    // A 1 on its own side takes no more room than its line in a 100.
    let width = |d: usize| if full && d == 1 { stroke } else { wide };
    let total = digits.iter().map(|d| width(*d)).sum::<usize>() + stroke * (digits.len() - 1);
    let mut left = (n - total) / 2;
    let mut lit = vec![false; n * n];
    for d in digits {
        let (w, middle) = (width(d), (high - stroke) / 2);
        let bars = [(0, 0, w, stroke), (w - stroke, 0, stroke, middle + stroke), (w - stroke, middle, stroke, high - middle), (0, high - stroke, w, stroke), (0, middle, stroke, high - middle), (0, 0, stroke, middle + stroke), (0, middle, w, stroke)];
        for (_, (x, y, w, h)) in bars.into_iter().enumerate().filter(|(i, _)| DIGITS[d] >> i & 1 != 0) {
            for row in y..y + h {
                lit[(top + row) * n + left + x..][..w].fill(true);
            }
        }
        left += w + stroke;
    }
    let round = n as f32 * 0.2;
    lit.iter().enumerate().map(|(i, lit)| {
        // How far it is from the round of its corner.
        let out = |at: usize| (round - at as f32 - 0.5).max(at as f32 + 0.5 - (n as f32 - round)).max(0.0);
        let cover = (round + 0.5 - out(i % n).hypot(out(i / n))).clamp(0.0, 1.0);
        ((cover * 255.0) as u32) << 24 | if *lit { 0xff_ffff } else if low { 0xc6_2828 } else { 0x1f_2937 }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_fit_at_every_scale() {
        for n in [16, 18, 20, 22, 24, 28, 32, 40, 44, 48, 64] {
            let mut seen = std::collections::BTreeSet::new();
            for p in 0..=100 {
                let all = badge(n, p, false);
                let lit = |x: usize, y: usize| all[y * n + x] & 0xff_ffff == 0xff_ffff;
                assert!((0..n).all(|i| !lit(i, 0) && !lit(i, n - 1) && !lit(0, i) && !lit(n - 1, i)), "{p} touches the edge at {n}");
                assert!(seen.insert(all), "{p} looks like another at {n}");
            }
        }
        assert_eq!(badge(16, 255, true), badge(16, 100, true));
        let all = badge(16, 8, true);
        assert_eq!((all[0] >> 24 < 0x80, all[8 * 16 + 1]), (true, 0xffc6_2828));
        // A 1 is only the line of its right.
        let one = badge(16, 1, false);
        assert_eq!((0..16).filter(|x| one[8 * 16 + x] & 0xff_ffff == 0xff_ffff).count(), 2);
    }
}
