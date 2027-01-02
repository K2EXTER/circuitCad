//! What the silk prints besides letters and lines: a QR code, a bar code (Code 128) and a picture (a logo). Each is a silk text with an
//! [`Art`]: it is picked, moved, turned and deleted as a text is. Everything is a grid of cells, and the printed cells are merged into
//! rectangles, which the Gerber file has as filled regions.
//!
//! The silk is white on a dark board, and a code is read as dark marks on a light ground: so the ground and the clear ring round a code
//! are printed and its dark cells are left open. `SilkText::invert` turns that round for a black silk on a white board.
//!
//! No cell is printed finer than the fab's thinnest silk line (`Rules::min_silk_width`): a code refuses to be made that small, and a
//! picture is printed on a coarser grid.

use crate::model::*;

/// The most cells along a side of a stored picture.
pub const MAX_CELLS: usize = 400;
/// The biggest code or picture (mm, its height).
pub const MAX_ART_HEIGHT: f64 = 80.0;
/// The clear ring of a QR code (ISO/IEC 18004: 4 cells) and of a bar code (10 cells at each end), printed with it.
const QR_RING: usize = 4;
const BAR_RING: usize = 10;
/// The height of a bar code in widths of its thinnest bar.
const BAR_HEIGHT: f64 = 25.0;

/// A grid of cells, row by row from the top left; true is printed.
pub struct Cells {
    pub cols: usize,
    pub rows: usize,
    pub on: Vec<bool>,
}

// ---- QR code: byte mode, error correction level M, versions 1 to 10 ----

const QR_EC: [usize; 10] = [10, 16, 26, 18, 24, 16, 18, 22, 22, 26];
const QR_BLOCKS: [usize; 10] = [1, 1, 1, 2, 2, 4, 4, 4, 5, 5];
const QR_RAW: [usize; 10] = [26, 44, 70, 100, 134, 172, 196, 242, 292, 346];
const QR_ALIGN: [&[usize]; 10] = [&[], &[6, 18], &[6, 22], &[6, 26], &[6, 30], &[6, 34], &[6, 22, 38], &[6, 24, 42], &[6, 26, 46], &[6, 28, 50]];

fn gf_mul(a: u8, b: u8) -> u8 {
    let mut z = 0u16;
    for i in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x11D);
        z ^= ((b as u16 >> i) & 1) * a as u16;
    }
    z as u8
}

fn rs_remainder(data: &[u8], degree: usize) -> Vec<u8> {
    let mut divisor = vec![0u8; degree];
    divisor[degree - 1] = 1;
    let mut root = 1u8;
    for _ in 0..degree {
        for j in 0..degree {
            divisor[j] = gf_mul(divisor[j], root);
            if j + 1 < degree {
                divisor[j] ^= divisor[j + 1];
            }
        }
        root = gf_mul(root, 2);
    }
    let mut out = vec![0u8; degree];
    for b in data {
        let factor = b ^ out.remove(0);
        out.push(0);
        for (o, d) in out.iter_mut().zip(&divisor) {
            *o ^= gf_mul(*d, factor);
        }
    }
    out
}

/// The dark cells of the QR code of `text`, without the clear ring: (cells along a side, cells). Refused when the text is too long.
pub fn qr(text: &str) -> Result<(usize, Vec<bool>), String> {
    let bytes = text.as_bytes();
    let room = |v: usize| QR_RAW[v - 1] - QR_EC[v - 1] * QR_BLOCKS[v - 1];
    let count_bits = |v: usize| if v < 10 { 8 } else { 16 };
    let Some(version) = (1..=10).find(|&v| 4 + count_bits(v) + 8 * bytes.len() <= 8 * room(v)) else {
        return Err(format!("QR コードにする文字が長すぎます ({} バイト)。213 バイト (英数字で 213 文字、日本語で約 70 文字) までにしてください", bytes.len()));
    };
    // the data: mode, length, bytes, terminator, padding
    let mut bits: Vec<bool> = vec![];
    let mut put = |v: usize, n: usize| bits.extend((0..n).rev().map(|i| v >> i & 1 == 1));
    put(4, 4);
    put(bytes.len(), count_bits(version));
    bytes.iter().for_each(|b| put(*b as usize, 8));
    let total = 8 * room(version);
    bits.resize((bits.len() + 4).min(total), false);
    bits.resize(bits.len().div_ceil(8) * 8, false);
    let mut data: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0, |a, b| a << 1 | *b as u8)).collect();
    for pad in [0xEC, 0x11].into_iter().cycle().take(room(version) - data.len()) {
        data.push(pad);
    }
    // split in blocks, each with its check bytes, and interleave
    let (blocks, ec) = (QR_BLOCKS[version - 1], QR_EC[version - 1]);
    let (short, longer) = (data.len() / blocks, data.len() % blocks);
    let mut rest = &data[..];
    let parts: Vec<(&[u8], Vec<u8>)> = (0..blocks)
        .map(|b| {
            let (d, r) = rest.split_at(short + usize::from(b >= blocks - longer));
            rest = r;
            (d, rs_remainder(d, ec))
        })
        .collect();
    let mut words: Vec<u8> = (0..=short).flat_map(|i| parts.iter().filter_map(move |(d, _)| d.get(i).copied())).collect();
    words.extend((0..ec).flat_map(|i| parts.iter().map(move |(_, e)| e[i])));

    let n = 17 + 4 * version;
    let (mut dark, mut fixed) = (vec![false; n * n], vec![false; n * n]);
    let mut set = |x: usize, y: usize, v: bool| {
        dark[y * n + x] = v;
        fixed[y * n + x] = true;
    };
    for i in 0..n {
        set(6, i, i % 2 == 0);
        set(i, 6, i % 2 == 0);
    }
    for (cx, cy) in [(3i32, 3i32), (n as i32 - 4, 3), (3, n as i32 - 4)] {
        for (dx, dy) in (-4..=4).flat_map(|y| (-4..=4).map(move |x| (x, y))) {
            let (x, y, r) = (cx + dx, cy + dy, dx.abs().max(dy.abs()));
            if (0..n as i32).contains(&x) && (0..n as i32).contains(&y) {
                set(x as usize, y as usize, r != 2 && r != 4);
            }
        }
    }
    let align = QR_ALIGN[version - 1];
    for (i, &cx) in align.iter().enumerate() {
        for (j, &cy) in align.iter().enumerate() {
            let last = align.len() - 1;
            if (i, j) == (0, 0) || (i, j) == (0, last) || (i, j) == (last, 0) {
                continue;
            }
            for (dx, dy) in (-2i32..=2).flat_map(|y| (-2i32..=2).map(move |x| (x, y))) {
                set((cx as i32 + dx) as usize, (cy as i32 + dy) as usize, dx.abs().max(dy.abs()) != 1);
            }
        }
    }
    if version >= 7 {
        let mut rem = version;
        for _ in 0..12 {
            rem = rem << 1 ^ (rem >> 11) * 0x1F25;
        }
        let v = version << 12 | rem;
        for i in 0..18 {
            let (a, b) = (n - 11 + i % 3, i / 3);
            set(a, b, v >> i & 1 == 1);
            set(b, a, v >> i & 1 == 1);
        }
    }
    // (level M is 00 in the format word)
    let format = |mask: usize| {
        let mut rem = mask;
        for _ in 0..10 {
            rem = rem << 1 ^ (rem >> 9) * 0x537;
        }
        (mask << 10 | rem) ^ 0x5412
    };
    let put_format = |mask: usize, dark: &mut [bool], fixed: &mut [bool]| {
        let f = format(mask);
        let mut set = |x: usize, y: usize, v: bool| {
            dark[y * n + x] = v;
            fixed[y * n + x] = true;
        };
        let bit = |i: usize| f >> i & 1 == 1;
        (0..6).for_each(|i| set(8, i, bit(i)));
        set(8, 7, bit(6));
        set(8, 8, bit(7));
        set(7, 8, bit(8));
        (9..15).for_each(|i| set(14 - i, 8, bit(i)));
        (0..8).for_each(|i| set(n - 1 - i, 8, bit(i)));
        (8..15).for_each(|i| set(8, n - 15 + i, bit(i)));
        set(8, n - 8, true);
    };
    put_format(0, &mut dark, &mut fixed);
    // the words in a zigzag from the bottom right, two columns at a time
    let mut i = 0;
    let mut right = n as i32 - 1;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        for k in 0..n {
            for x in [right as usize, right as usize - 1] {
                let y = if (right + 1) & 2 == 0 { n - 1 - k } else { k };
                if !fixed[y * n + x] && i < words.len() * 8 {
                    dark[y * n + x] = words[i / 8] >> (7 - i % 8) & 1 == 1;
                    i += 1;
                }
            }
        }
        right -= 2;
    }
    // the mask that leaves the fewest patterns a reader could stumble over
    let best = (0..8)
        .map(|mask| {
            let mut m = dark.clone();
            for (y, x) in (0..n).flat_map(|y| (0..n).map(move |x| (y, x))).filter(|(y, x)| !fixed[y * n + x]) {
                m[y * n + x] ^= match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
            }
            put_format(mask, &mut m, &mut fixed.clone());
            (penalty(&m, n), m)
        })
        .min_by_key(|(p, _)| *p)
        .unwrap()
        .1;
    Ok((n, best))
}

fn penalty(m: &[bool], n: usize) -> usize {
    let mut p = 0;
    for turned in [false, true] {
        let at = |a: usize, b: usize| if turned { m[b * n + a] } else { m[a * n + b] };
        for a in 0..n {
            let mut run = 1;
            for b in 1..=n {
                if b < n && at(a, b) == at(a, b - 1) {
                    run += 1;
                } else {
                    p += if run >= 5 { run - 2 } else { 0 };
                    run = 1;
                }
            }
            // 1:1:3:1:1, the look of a corner mark, with four light cells on a side
            for b in 0..n.saturating_sub(10) {
                let w: usize = (0..11).fold(0, |v, k| v << 1 | at(a, b + k) as usize);
                p += if w == 0b10111010000 || w == 0b00001011101 { 40 } else { 0 };
            }
        }
    }
    for (y, x) in (0..n - 1).flat_map(|y| (0..n - 1).map(move |x| (y, x))) {
        let c = m[y * n + x];
        p += if c == m[y * n + x + 1] && c == m[(y + 1) * n + x] && c == m[(y + 1) * n + x + 1] { 3 } else { 0 };
    }
    let dark = m.iter().filter(|d| **d).count() * 100 / (n * n);
    p + dark.abs_diff(50) / 5 * 10
}

// ---- Code 128 ----

/// The widths (bar, space, bar, space, bar, space) of the symbols 0 to 105, and the stop with its last bar.
const CODE128: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213", "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221", "223211", "221132",
    "221231", "213212", "223112", "312131", "311222", "321122", "321221", "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321", "112313", "132113", "132311", "211313",
    "231113", "231311", "112133", "112331", "132131", "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131", "311123", "311321", "331121", "312113", "312311", "332111",
    "314111", "221411", "431111", "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114", "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111",
    "111242", "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141", "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311", "113141",
    "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];

/// The dark cells of the bar code of `text` in one row, without the clear ends. Digits alone (an even number of them) take half the room.
pub fn code128(text: &str) -> Result<Vec<bool>, String> {
    if text.is_empty() || !text.bytes().all(|b| (32..127).contains(&b)) {
        return Err("バーコードにできるのは、英数字と記号だけです (日本語は使えません。QR コードなら使えます)".into());
    }
    if text.len() > 40 {
        return Err(format!("バーコードにする文字が長すぎます ({} 文字)。40 文字までにするか、QR コードにしてください", text.len()));
    }
    let pairs = text.len() >= 4 && text.len() % 2 == 0 && text.bytes().all(|b| b.is_ascii_digit());
    let mut words: Vec<usize> = if pairs {
        std::iter::once(105).chain(text.as_bytes().chunks(2).map(|c| ((c[0] - b'0') * 10 + c[1] - b'0') as usize)).collect()
    } else {
        std::iter::once(104).chain(text.bytes().map(|b| b as usize - 32)).collect()
    };
    let check = words.iter().enumerate().map(|(i, w)| i.max(1) * w).sum::<usize>() % 103;
    words.extend([check, 106]);
    Ok(words.iter().flat_map(|&w| CODE128[w].bytes().enumerate().flat_map(|(i, c)| std::iter::repeat_n(i % 2 == 0, (c - b'0') as usize))).collect())
}

// ---- pictures ----

/// A picture to print from its brightness (0 black to 255 white, row by row from the top; what is see-through counts as white): cut to what is
/// printed, at most [`MAX_CELLS`] cells a side. The level between ink and ground is found from the picture (Otsu's method).
pub fn picture(width: usize, height: usize, luma: &[u8]) -> Result<Art, String> {
    if width == 0 || height == 0 || luma.len() != width * height {
        return Err("画像の大きさが正しくありません".into());
    }
    let mut count = [0f64; 256];
    luma.iter().for_each(|l| count[*l as usize] += 1.0);
    let (all, sum) = (luma.len() as f64, count.iter().enumerate().map(|(i, c)| i as f64 * c).sum::<f64>());
    let (mut below, mut sum_below, mut best, mut level) = (0.0, 0.0, 0.0, None);
    for (i, c) in count.iter().enumerate() {
        below += c;
        sum_below += i as f64 * c;
        if below > 0.0 && below < all {
            let d = sum_below / below - (sum - sum_below) / (all - below);
            let between = below * (all - below) * d * d;
            if between > best {
                (best, level) = (between, Some(i as u8));
            }
        }
    }
    let Some(level) = level else {
        return Err("画像が 1 色だけなので、印刷する形がありません。白地に黒 (か透明な地) の絵にしてください".into());
    };
    let inked = |x: usize, y: usize| luma[y * width + x] <= level;
    let xs: Vec<usize> = (0..width).filter(|&x| (0..height).any(|y| inked(x, y))).collect();
    let ys: Vec<usize> = (0..height).filter(|&y| (0..width).any(|x| inked(x, y))).collect();
    let (x0, y0, w, h) = (xs[0], ys[0], xs[xs.len() - 1] - xs[0] + 1, ys[ys.len() - 1] - ys[0] + 1);
    let on: Vec<bool> = (y0..y0 + h).flat_map(|y| (x0..x0 + w).map(move |x| (x, y))).map(|(x, y)| inked(x, y)).collect();
    let most = w.max(h);
    let c = Cells { cols: w, rows: h, on };
    let c = if most > MAX_CELLS { coarser(&c, (w * MAX_CELLS / most).max(1), (h * MAX_CELLS / most).max(1)) } else { c };
    let mut runs: Vec<String> = vec![];
    let (mut now, mut n) = (false, 0usize);
    for v in c.on {
        if v != now {
            runs.push(n.to_string());
            (now, n) = (v, 0);
        }
        n += 1;
    }
    runs.push(n.to_string());
    Ok(Art::Picture { cols: c.cols, rows: c.rows, runs: runs.join(" ") })
}

/// The same picture on a grid of `cols` by `rows` cells: a cell is printed when at least half of it was.
fn coarser(c: &Cells, cols: usize, rows: usize) -> Cells {
    // how much of each old cell a new one covers, along one side
    let share = |new: usize, old: usize| -> Vec<Vec<(usize, f64)>> {
        let s = old as f64 / new as f64;
        (0..new)
            .map(|k| {
                let (a, b) = (k as f64 * s, (k + 1) as f64 * s);
                (a as usize..old.min(b.ceil() as usize)).map(|i| (i, (b.min(i as f64 + 1.0) - a.max(i as f64)) / s)).collect()
            })
            .collect()
    };
    let (sx, sy) = (share(cols, c.cols), share(rows, c.rows));
    let on = sy.iter().flat_map(|ys| sx.iter().map(move |xs| ys.iter().map(|(y, a)| xs.iter().filter(|(x, _)| c.on[y * c.cols + x]).map(|(_, b)| a * b).sum::<f64>()).sum::<f64>() >= 0.5)).collect();
    Cells { cols, rows, on }
}

impl SilkText {
    /// What is printed of a code or a picture, as cells; `None` for letters, or for a text that makes no code.
    fn cells(&self) -> Option<Cells> {
        let c = match self.art.as_ref()? {
            Art::Qr => {
                let (n, dark) = qr(&self.text).ok()?;
                let side = n + 2 * QR_RING;
                let inside = |v: usize| (QR_RING..QR_RING + n).contains(&v);
                let on = (0..side * side).map(|i| (i % side, i / side)).map(|(x, y)| !(inside(x) && inside(y) && dark[(y - QR_RING) * n + x - QR_RING])).collect();
                Cells { cols: side, rows: side, on }
            }
            Art::Barcode => {
                let bars = code128(&self.text).ok()?;
                let end = std::iter::repeat_n(true, BAR_RING);
                let on: Vec<bool> = end.clone().chain(bars.iter().map(|b| !b)).chain(end).collect();
                Cells { cols: on.len(), rows: 1, on }
            }
            Art::Picture { cols, rows, runs } => {
                let mut on = Vec::with_capacity(cols * rows);
                for (i, n) in runs.split(' ').filter_map(|n| n.parse::<usize>().ok()).enumerate() {
                    on.extend(std::iter::repeat_n(i % 2 == 1, n.min(cols * rows - on.len())));
                }
                on.resize(cols * rows, false);
                Cells { cols: *cols, rows: *rows, on }
            }
        };
        Some(Cells { on: c.on.iter().map(|v| v ^ self.invert).collect(), ..c })
    }

    /// The width of a cell (mm) of a code: what a phone or a reader has to make out. `None` for letters and pictures.
    pub fn code_cell(&self) -> Option<f64> {
        match self.art.as_ref()? {
            Art::Qr => Some(self.height / (qr(&self.text).ok()?.0 + 2 * QR_RING) as f64),
            Art::Barcode => Some(self.height / BAR_HEIGHT),
            Art::Picture { .. } => None,
        }
    }

    /// Width and height of a code or a picture before it is turned.
    pub(crate) fn art_size(&self) -> Option<(f64, f64)> {
        let h = self.height;
        Some(match self.art.as_ref()? {
            Art::Qr => (h, h),
            Art::Barcode => (h / BAR_HEIGHT * (code128(&self.text).map_or(0, |b| b.len()) + 2 * BAR_RING) as f64, h),
            Art::Picture { cols, rows, .. } => (h * *cols as f64 / (*rows).max(1) as f64, h),
        })
    }

    /// The printed rectangles (low and high corner) of a code or a picture, turned and (on the bottom) mirrored, relative to `pos`; empty for
    /// letters. A picture with cells finer than `min` (the fab's thinnest silk line) is printed on a grid of that size.
    pub fn ink(&self, min: f64) -> Vec<[Point; 2]> {
        let (Some(mut c), Some((w, h))) = (self.cells(), self.art_size()) else { return vec![] };
        if matches!(self.art, Some(Art::Picture { .. })) && min > 0.0 && h / (c.rows as f64) < min {
            c = coarser(&c, ((w / min) as usize).max(1), ((h / min) as usize).max(1));
        }
        let (dx, dy) = (w / c.cols as f64, h / c.rows as f64);
        // runs along the rows; one that stands right under the same run of the row above is the same rectangle
        let mut open: Vec<(usize, usize, usize)> = vec![];
        let mut done: Vec<(usize, usize, usize, usize)> = vec![];
        for y in 0..=c.rows {
            let mut runs: Vec<(usize, usize)> = vec![];
            if y < c.rows {
                let row = &c.on[y * c.cols..(y + 1) * c.cols];
                let mut x = 0;
                while x < c.cols {
                    let len = row[x..].iter().take_while(|v| **v).count();
                    if len > 0 {
                        runs.push((x, x + len));
                    }
                    x += len.max(1);
                }
            }
            open.retain(|&(a, b, from)| {
                let goes_on = runs.contains(&(a, b));
                if !goes_on {
                    done.push((a, b, from, y));
                }
                goes_on
            });
            let new: Vec<_> = runs.into_iter().filter(|r| !open.iter().any(|o| (o.0, o.1) == *r)).map(|(a, b)| (a, b, y)).collect();
            open.extend(new);
        }
        let mirror = if self.side == Side::Bottom { -1.0 } else { 1.0 };
        let at = |x: usize, y: usize| crate::parts::rotate(Point::new(mirror * (x as f64 * dx - w / 2.0), h / 2.0 - y as f64 * dy), self.rot);
        done.into_iter()
            .map(|(x0, x1, y0, y1)| {
                let (a, b) = (at(x0, y0), at(x1, y1));
                [Point::new(a.x.min(b.x), a.y.min(b.y)), Point::new(a.x.max(b.x), a.y.max(b.y))]
            })
            .collect()
    }
}

/// The letters `text` may have as `art`, or why not.
pub fn check_art(text: &str, art: &Art) -> Result<(), String> {
    match art {
        _ if text.trim().is_empty() => Err("文字が空です。QR コードやバーコードにする文字 (URL や版の番号) を入れてください".into()),
        Art::Qr => qr(text).map(drop),
        Art::Barcode => code128(text).map(drop),
        Art::Picture { .. } => Ok(()),
    }
}

/// The smallest height (mm) of a code the fab can print; 0.5 mm for a picture (it only gets coarser).
pub fn min_height(text: &str, art: &Art, min_width: f64) -> f64 {
    match art {
        Art::Qr => (qr(text).map_or(21, |q| q.0) + 2 * QR_RING) as f64 * min_width,
        Art::Barcode => BAR_HEIGHT * min_width,
        Art::Picture { .. } => 0.5,
    }
}

// ---- letters in copper ----

/// The pin name of the pads that draw the letters in copper (they have no part and no net).
pub const COPPER_PIN: &str = "COPPER TEXT";

pub fn is_copper_text(p: &Pad) -> bool {
    p.refdes.is_empty() && p.pin == COPPER_PIN
}

/// The letters in copper (`SilkText::copper`) are bare pads of no net, one a stroke: pours keep off them, the router goes round them, the DRC
/// checks their distance and the solder mask is open over them. This makes those pads follow the texts; true when something changed.
pub fn sync_copper_texts(board: &mut Board) -> bool {
    let min = board.rules.min_track_width;
    let want: Vec<Pad> = board.texts.iter().filter(|t| t.copper && t.art.is_none()).flat_map(|t| {
        let r = t.stroke_width(min) / 2.0;
        t.strokes().into_iter().filter_map(move |[a, b]| {
            let mid = Point::new(t.pos.x + (a.x + b.x) / 2.0, t.pos.y + (a.y + b.y) / 2.0);
            let mut p = Pad::new(mid, stroke(b.x - a.x, b.y - a.y, r)?, None, t.side);
            p.pin = COPPER_PIN.into();
            Some(p)
        })
    }).collect();
    let same = |p: &Pad, q: &Pad| p.pos == q.pos && p.shape == q.shape && p.side == q.side;
    let have = board.pads.iter().filter(|p| is_copper_text(p));
    if have.clone().count() == want.len() && have.zip(&want).all(|(p, q)| same(p, q)) {
        return false;
    }
    if board.pads.iter().filter(|p| is_copper_text(p)).count() == want.len() {
        // in place: the other pads keep their numbers (a drag goes by them)
        board.pads.iter_mut().filter(|p| is_copper_text(p)).zip(want).for_each(|(p, q)| *p = q);
    } else {
        board.pads.retain(|p| !is_copper_text(p));
        board.pads.extend(want);
    }
    true
}

/// Tracks, vias and pads laid over letters in copper: one finding each.
pub fn copper_text_checks(board: &Board) -> Vec<crate::drc::Violation> {
    if !board.pads.iter().any(is_copper_text) {
        return vec![];
    }
    let conn = crate::drc::connectivity(board);
    let letters: std::collections::HashSet<usize> = board.pads.iter().enumerate().filter(|(_, p)| is_copper_text(p)).map(|(i, _)| conn.pad_group(i)).collect();
    let on = |i: usize| letters.contains(&conn.items[i]);
    let (t, p) = (board.tracks.len(), board.pads.len());
    let tracks = board.tracks.iter().enumerate().filter(|(i, _)| on(*i)).map(|(_, t)| Point::new((t.a.x + t.b.x) / 2.0, (t.a.y + t.b.y) / 2.0));
    let pads = board.pads.iter().enumerate().filter(|(i, p)| !is_copper_text(p) && on(t + i)).map(|(_, p)| p.pos);
    let vias = board.vias.iter().enumerate().filter(|(i, _)| on(t + p + i)).map(|(_, v)| v.pos);
    tracks.chain(pads).chain(vias).map(|at| crate::drc::Violation { message: "銅箔の文字に、配線・ビア・パッドがつながっています。文字はむき出しの銅なので、ショートのもとになります。文字か配線を動かしましょう".into(), at }).collect()
}

/// A line of half width `r` with round ends, from -d/2 to d/2.
fn stroke(dx: f64, dy: f64, r: f64) -> Option<PadShape> {
    if dy.abs() < 1e-9 {
        return Some(PadShape::Oval { w: dx.abs() + 2.0 * r, h: 2.0 * r });
    }
    if dx.abs() < 1e-9 {
        return Some(PadShape::Oval { w: 2.0 * r, h: dy.abs() + 2.0 * r });
    }
    let a = dy.atan2(dx);
    let cap = |sign: f64| (0..=6).map(move |k| {
        let t = a + if sign > 0.0 { 0.0 } else { std::f64::consts::PI } - std::f64::consts::FRAC_PI_2 + k as f64 * std::f64::consts::PI / 6.0;
        Point::new(sign * dx / 2.0 + r * t.cos(), sign * dy / 2.0 + r * t.sin())
    });
    let pts: Vec<Point> = cap(1.0).chain(cap(-1.0)).collect();
    crate::polypad::PolyPad::new(&crate::shape::Shape::from_points(&pts)).ok().map(PadShape::Poly)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art(text: &str, art: Art, height: f64) -> SilkText {
        SilkText { side: Side::Top, pos: Point::new(20.0, 20.0), height, text: text.into(), refdes: String::new(), rot: 0, art: Some(art), invert: false, copper: false }
    }

    fn area(r: &[[Point; 2]]) -> f64 {
        r.iter().map(|[a, b]| (b.x - a.x) * (b.y - a.y)).sum()
    }

    /// The table of the bar code: every symbol is 11 cells of three bars and three spaces with an even number of dark cells, and no two are alike.
    #[test]
    fn the_bar_code_table_is_sound() {
        let mut seen = std::collections::HashSet::new();
        for s in &CODE128[..106] {
            let w: Vec<u32> = s.bytes().map(|b| (b - b'0') as u32).collect();
            assert_eq!((w.len(), w.iter().sum::<u32>(), (w[0] + w[2] + w[4]) % 2), (6, 11, 0), "{s}");
            assert!(seen.insert(*s), "{s} twice");
        }
        // start B, 'A' (33), check (104 + 33) % 103 = 34, stop
        assert_eq!(code128("A").unwrap().len(), 11 * 3 + 13);
        assert_eq!(code128("123456").unwrap().len(), 11 * 5 + 13, "two digits to a symbol");
        assert!(code128("基板").is_err());
    }

    /// The printed cells are the light ones and the ring: what is left open is as many cells as the code has dark. (That a phone reads it was
    /// checked once with OpenCV's reader, twelve texts for each of the ten sizes, 2027-01-02: 119 of 120 were read.)
    #[test]
    fn a_qr_code_prints_its_ground() {
        for len in [1, 14, 15, 62, 100, 122, 123, 213] {
            let text = "a".repeat(len);
            let (n, dark) = qr(&text).unwrap();
            let t = art(&text, Art::Qr, (n + 8) as f64);
            let open = ((n + 8) * (n + 8)) as f64 - area(&t.ink(0.15));
            assert!((open - dark.iter().filter(|d| **d).count() as f64).abs() < 1e-6, "{len}");
            assert_eq!(t.code_cell(), Some(1.0));
        }
        assert!(qr(&"a".repeat(214)).is_err());
    }

    /// A picture keeps its shape: cut to what is printed, the ink inside it where it was, mirrored on the bottom, and no cell finer than the fab prints.
    #[test]
    fn a_picture_is_printed_where_it_is_dark() {
        // an L of 30 x 20 px in a white sheet: the stem 10 px wide on the left, the foot 5 px high
        let luma: Vec<u8> = (0..60 * 40).map(|i| (i % 60, i / 60)).map(|(x, y)| if (10..40).contains(&x) && (10..30).contains(&y) && (x < 20 || y >= 25) { 20 } else { 250 }).collect();
        let a = picture(60, 40, &luma).unwrap();
        assert!(matches!(&a, Art::Picture { cols: 30, rows: 20, .. }));
        let mut t = art("logo.png", a, 10.0);
        assert_eq!(t.size(), (15.0, 10.0));
        let ink = t.ink(0.15);
        assert_eq!(ink.len(), 2);
        assert!((area(&ink) - (5.0 * 7.5 + 15.0 * 2.5)).abs() < 1e-9);
        assert!(ink.iter().any(|[a, b]| a.x == -7.5 && b.x == -2.5 && b.y == 5.0), "{ink:?}");
        t.side = Side::Bottom;
        assert!(t.ink(0.15).iter().any(|[a, b]| b.x == 7.5 && a.x == 2.5));
        // 2 mm high: its cells would be 0.1 mm
        t.height = 2.0;
        assert!(t.ink(0.15).iter().all(|[a, b]| b.x - a.x > 0.15 - 1e-9 && b.y - a.y > 0.15 - 1e-9));
        assert!(picture(4, 1, &[9; 4]).is_err(), "one colour");
    }

    /// Letters in copper: a pour of another net keeps off them, the mask is open over them, the DRC is content with the letters among
    /// themselves and finds a track laid over them; taken off the copper, they leave no pad.
    #[test]
    fn letters_in_copper_are_bare_pads_the_pour_keeps_off() {
        let mut b = Board::new("t", 30.0, 20.0);
        b.texts.push(SilkText { art: None, copper: true, height: 1.5, pos: Point::new(15.0, 10.0), ..art("V1.0 AK", Art::Qr, 1.0) });
        assert!(sync_copper_texts(&mut b) && !sync_copper_texts(&mut b));
        let n = b.pads.len();
        assert!(n > 10 && b.pads.iter().all(is_copper_text));
        b.pads.push(Pad { net: "GND".into(), refdes: "J1".into(), pin: "1".into(), ..Pad::new(Point::new(3.0, 5.0), PadShape::Circle { d: 1.6 }, Some(0.8), Side::Top) });
        b.zones.push(serde_json::from_value(serde_json::json!({"net": "GND", "side": "Top", "polygon": [{"x": 0.0, "y": 0.0}, {"x": 30.0, "y": 0.0}, {"x": 30.0, "y": 20.0}, {"x": 0.0, "y": 20.0}], "clearance": 0.3})).unwrap());
        let found = crate::drc::check(&b).into_iter().chain(crate::drc::mask_dam_checks(&b)).map(|v| v.message).collect::<Vec<_>>();
        assert!(found.is_empty(), "{found:?}");
        let conn = crate::drc::connectivity(&b);
        let filled = |p: Point| crate::zonefill::zone_fill(&b, &b.zones[0], &conn).iter().any(|f| crate::geom::inside_polygon(&f.outer, p) && !f.holes.iter().any(|h| crate::geom::inside_polygon(h, p)));
        assert!(filled(Point::new(3.0, 3.0)) && !filled(b.pads[0].pos));
        assert!(crate::gerber::mask(&b, Side::Top).matches("D03*").count() == n + 1 && !crate::gerber::silk(&b, Side::Top).contains("D01*"));
        b.zones.clear();
        b.tracks.push(Track { side: Side::Top, a: Point::new(5.0, 10.0), b: Point::new(25.0, 10.0), width: 0.3 });
        assert!(crate::drc::check(&b).iter().any(|v| v.message.contains("銅箔の文字")), "a track over the letters");
        b.texts[0].copper = false;
        sync_copper_texts(&mut b);
        assert_eq!(b.pads.len(), 1);
    }
}
