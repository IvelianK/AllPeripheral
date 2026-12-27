// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Baseline JPEG, as ITU T.81 defines it, with the example tables of its annex K. Colors are not halved: small letters would blur.

/// The order in which the coefficients of a block go.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// Tables K.1 and K.2, for brightness and for color.
const STEPS: [[u16; 64]; 2] = [
    [
        16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112,
        100, 103, 99,
    ],
    [
        17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    ],
];

/// Tables K.3 to K.6: how many codes there are of each length, and what they mean.
struct Codes {
    counts: [u8; 16],
    values: &'static [u8],
}
const DC: [Codes; 2] = [
    Codes { counts: [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0], values: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] },
    Codes { counts: [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0], values: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] },
];
#[rustfmt::skip]
const AC: [Codes; 2] = [
    Codes { counts: [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d], values: &[
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0,
        0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
        0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
        0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5,
        0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
        0xf9, 0xfa,
    ] },
    Codes { counts: [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77], values: &[
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0,
        0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
        0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
        0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3,
        0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
        0xf9, 0xfa,
    ] },
];

impl Codes {
    /// Code and length of each value.
    fn codes(&self) -> [(u16, u8); 256] {
        let mut out = [(0, 0); 256];
        let (mut code, mut values) = (0u16, self.values.iter());
        for (len, n) in (1..).zip(self.counts) {
            for v in values.by_ref().take(n as usize) {
                out[*v as usize] = (code, len);
                code += 1;
            }
            code <<= 1;
        }
        out
    }
}

struct Bits {
    out: Vec<u8>,
    held: u32,
    len: u8,
}

impl Bits {
    fn put(&mut self, code: u16, len: u8) {
        self.held = self.held << len | u32::from(code);
        self.len += len;
        while self.len >= 8 {
            self.len -= 8;
            let byte = (self.held >> self.len) as u8;
            self.out.push(byte);
            // After an 0xff a zero says that it is not a mark.
            if byte == 0xff {
                self.out.push(0);
            }
        }
    }

    /// Its size goes in the code before it; a negative one goes as what is missing to the largest of its size.
    fn number(&mut self, n: i32, size: u8) {
        self.put((if n < 0 { n + (1 << size) - 1 } else { n }) as u16, size);
    }
}

fn size(n: i32) -> u8 {
    (32 - n.unsigned_abs().leading_zeros()) as u8
}

/// `rgb`: three bytes for each pixel, by rows. `quality`: from 50 to 100.
pub fn encode(rgb: &[u8], w: usize, h: usize, quality: u16) -> Vec<u8> {
    assert!(rgb.len() == 3 * w * h && w > 0 && h > 0 && w.max(h) < 1 << 16);
    let steps = STEPS.map(|t| t.map(|s| ((s * (200 - 2 * quality) + 50) / 100).clamp(1, 255)));
    let mut out = vec![0xff, 0xd8, 0xff, 0xe0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0];
    for (i, t) in (0..).zip(&steps) {
        out.extend([0xff, 0xdb, 0, 67, i]);
        out.extend(ZIGZAG.map(|z| t[z] as u8));
    }
    let ([wh, wl], [hh, hl]) = ((w as u16).to_be_bytes(), (h as u16).to_be_bytes());
    out.extend([0xff, 0xc0, 0, 17, 8, hh, hl, wh, wl, 3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);
    for (class, all) in [(0, &DC), (0x10, &AC)] {
        for (i, c) in (0..).zip(all) {
            out.extend([0xff, 0xc4, 0, 19 + c.values.len() as u8, class | i]);
            out.extend(c.counts);
            out.extend(c.values);
        }
    }
    out.extend([0xff, 0xda, 0, 12, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0]);

    let wave: [[f32; 8]; 8] = std::array::from_fn(|u| std::array::from_fn(|x| if u == 0 { 0.125f32.sqrt() } else { 0.5 * ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos() }));
    let (dc, ac) = (DC.map(|c| c.codes()), AC.map(|c| c.codes()));
    let mut bits = Bits { out, held: 0, len: 0 };
    let mut last = [0; 3];
    for (by, bx) in (0..h).step_by(8).flat_map(|y| (0..w).step_by(8).map(move |x| (y, x))) {
        for (part, last) in last.iter_mut().enumerate() {
            // The edge repeats what is missing of the last blocks.
            let at = |x: usize, y: usize| {
                let p = 3 * ((by + y).min(h - 1) * w + (bx + x).min(w - 1));
                let [r, g, b] = [rgb[p], rgb[p + 1], rgb[p + 2]].map(f32::from);
                match part {
                    0 => 0.299 * r + 0.587 * g + 0.114 * b - 128.0,
                    1 => -0.168736 * r - 0.331264 * g + 0.5 * b,
                    _ => 0.5 * r - 0.418688 * g - 0.081312 * b,
                }
            };
            let rows: [[f32; 8]; 8] = std::array::from_fn(|y| {
                let line: [f32; 8] = std::array::from_fn(|x| at(x, y));
                std::array::from_fn(|u| (0..8).map(|x| line[x] * wave[u][x]).sum())
            });
            let table = part.min(1);
            let block = ZIGZAG.map(|z| {
                let n: f32 = (0..8).map(|y| rows[y][z % 8] * wave[z / 8][y]).sum();
                (n / f32::from(steps[table][z])).round() as i32
            });
            let diff = block[0] - std::mem::replace(last, block[0]);
            let (code, len) = dc[table][size(diff) as usize];
            bits.put(code, len);
            bits.number(diff, size(diff));
            let mut zeros = 0;
            for n in &block[1..] {
                if *n == 0 {
                    zeros += 1;
                    continue;
                }
                while zeros > 15 {
                    let (code, len) = ac[table][0xf0];
                    bits.put(code, len);
                    zeros -= 16;
                }
                let (code, len) = ac[table][zeros << 4 | size(*n) as usize];
                bits.put(code, len);
                bits.number(*n, size(*n));
                zeros = 0;
            }
            if zeros > 0 {
                let (code, len) = ac[table][0];
                bits.put(code, len);
            }
        }
    }
    bits.put(0x7f, 7);
    let mut out = bits.out;
    out.extend([0xff, 0xd9]);
    out
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Reads back what `encode` writes: size and pixels.
    pub fn decode(b: &[u8]) -> (usize, usize, Vec<u8>) {
        assert!(b.starts_with(&[0xff, 0xd8]) && b.ends_with(&[0xff, 0xd9]));
        let (mut at, mut steps, mut size) = (2, vec![], (0, 0));
        let mut codes: [Vec<(u16, u8, u8)>; 4] = Default::default();
        while b[at + 1] != 0xda {
            let len = u16::from_be_bytes([b[at + 2], b[at + 3]]) as usize;
            let data = &b[at + 4..at + 2 + len];
            match b[at + 1] {
                0xdb => steps.push(data[1..].to_vec()),
                0xc0 => size = (u16::from_be_bytes([data[3], data[4]]) as usize, u16::from_be_bytes([data[1], data[2]]) as usize),
                0xc4 => {
                    let (mut code, mut values) = (0, data[17..].iter());
                    for (len, n) in (1..).zip(&data[1..17]) {
                        for v in values.by_ref().take(*n as usize) {
                            codes[(data[0] >> 4 << 1 | data[0] & 1) as usize].push((code, len, *v));
                            code += 1;
                        }
                        code <<= 1;
                    }
                }
                _ => {}
            }
            at += 2 + len;
        }
        let data = &b[at + 14..b.len() - 2];
        let bits: Vec<i32> = data.iter().enumerate().filter(|(i, v)| **v != 0 || *i == 0 || data[i - 1] != 0xff).flat_map(|(_, v)| (0..8).rev().map(move |i| (v >> i & 1).into())).collect();
        let mut at = 0;
        let mut take = |n: u8| {
            at += n as usize;
            bits[at - n as usize..at].iter().fold(0, |v, b| v << 1 | b)
        };
        let signed = |v: i32, n: u8| if n > 0 && v < 1 << (n - 1) { v - (1 << n) + 1 } else { v };
        let (w, h) = size;
        let mut out = vec![0; 3 * w * h];
        let mut last = [0; 3];
        for (by, bx) in (0..h).step_by(8).flat_map(|y| (0..w).step_by(8).map(move |x| (y, x))) {
            let parts: [[f32; 64]; 3] = std::array::from_fn(|part| {
                let mut next = |table: usize| {
                    let (mut code, mut len) = (0, 0);
                    loop {
                        (code, len) = (code << 1 | take(1) as u16, len + 1);
                        if let Some(c) = codes[table].iter().find(|c| (c.0, c.1) == (code, len)) {
                            let n = c.2 & 15;
                            return (c.2 >> 4, n, signed(take(n), n));
                        }
                        assert!(len < 16, "no such code");
                    }
                };
                let (table, mut block, mut i) = (part.min(1), [0.0; 64], 1);
                last[part] += next(table).2;
                block[0] = (last[part] * steps[table][0] as i32) as f32;
                while i < 64 {
                    match next(2 + table) {
                        (0, 0, _) => break,
                        (run, _, n) => {
                            i += run as usize;
                            block[ZIGZAG[i]] = (n * steps[table][i] as i32) as f32;
                            i += 1;
                        }
                    }
                }
                let wave = |u: usize, x: usize| if u == 0 { 0.125f32.sqrt() } else { 0.5 * ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos() };
                std::array::from_fn(|p| (0..64).map(|c| block[c] * wave(c % 8, p % 8) * wave(c / 8, p / 8)).sum())
            });
            for (y, x) in (0..8).flat_map(|y| (0..8).map(move |x| (y, x))).filter(|(y, x)| by + y < h && bx + x < w) {
                let [l, b, r] = parts.map(|p| p[8 * y + x]);
                let rgb = [l + 1.402 * r, l - 0.344136 * b - 0.714136 * r, l + 1.772 * b].map(|v| (v + 128.0).round() as u8);
                out[3 * ((by + y) * w + bx + x)..][..3].copy_from_slice(&rgb);
            }
        }
        (w, h, out)
    }

    #[test]
    fn what_goes_in_comes_out() {
        // Slopes of the three colors with a black square, in sizes that fill the last block and that do not.
        for (w, h) in [(72, 72), (95, 95), (200, 100), (1, 1), (9, 8)] {
            let rgb: Vec<u8> = (0..w * h).flat_map(|p| { let (x, y) = (p % w, p / w); if x > w / 2 && y > h / 2 { [0; 3] } else { [(x * 255 / w) as u8, (y * 255 / h) as u8, 200] } }).collect();
            let (gw, gh, got) = decode(&encode(&rgb, w, h, 90));
            assert_eq!((gw, gh), (w, h));
            let far = rgb.iter().zip(&got).map(|(a, b)| a.abs_diff(*b) as usize).sum::<usize>() / rgb.len();
            assert!(far <= 3, "{w} x {h}: {far}");
        }
        // The largest differences there are, which need the longest codes.
        let noise: Vec<u8> = (0..3 * 64 * 64u32).map(|i| if i.wrapping_mul(2_654_435_761) >> 28 & 1 == 0 { 0 } else { 255 }).collect();
        let far = noise.iter().zip(&decode(&encode(&noise, 64, 64, 100)).2).map(|(a, b)| a.abs_diff(*b) as usize).sum::<usize>() / noise.len();
        assert!(far <= 3, "{far}");
    }
}
