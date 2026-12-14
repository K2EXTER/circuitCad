//! Murata's "Electrical Characteristics Data" of a chip multilayer ceramic capacitor (the one-page PDF a product page links
//! to): the header row (part number, size, temperature characteristic, capacitance, tolerance, rated voltage), the
//! dimensions, and two of its charts, which are pictures: the impedance and ESR against frequency (|Z| blue, ESR red, both
//! logarithmic) and the capacitance change against DC bias (red, %). The charts are found by their black frames, their
//! axes from the tick labels the Windows OCR reads off the drawn page (enlarged), the curves by their colours.

use crate::{Datasheet, PageImage};

/// What the sheet says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MlccSheet {
    pub part: String,
    /// "1608M/0603"
    pub size_code: String,
    /// "X5R", "X7R", "C0G", "CH"
    pub temp_char: String,
    /// Farads.
    pub cap: f64,
    /// "±20%"
    pub tol: String,
    pub volts: f64,
    /// L, W, T as printed ("1.6±0.2", "0.2+0.02/-0.04"; the PDF's soft hyphen is a minus).
    pub dims: [String; 3],
    /// (Hz, Ω) of |Z| and of the ESR, low to high frequency.
    pub z: Vec<(f64, f64)>,
    pub esr: Vec<(f64, f64)>,
    /// (V, capacitance change %) from 0 V; empty when the sheet has no DC bias chart (C0G).
    pub dc_bias: Vec<(f64, f64)>,
}

/// Pixels per point the page is drawn at: the charts are 440-pixel pictures 198 points wide, so they come out about as stored.
const SCALE: f32 = 440.0 / 198.0;

/// Reads a sheet. The error says in Japanese what could not be read.
pub fn read(ds: &Datasheet) -> Result<MlccSheet, String> {
    let mut s = header(ds)?;
    let img = ds.render(0, SCALE)?;
    let frames = frames(&img);
    let words = ds.words(0);
    // a chart is the frame nearest below its heading's words
    let below = |key: &str| -> Option<Frame> {
        let h = words.iter().find(|w| w.text.contains(key))?;
        let (hx, hy) = (h.rect.x0 * SCALE, h.rect.y1 * SCALE);
        frames.iter().filter(|f| f.y0 as f32 > hy && (f.y0 as f32) < hy + 80.0 * SCALE && (f.x0 as f32 - hx).abs() < 150.0 * SCALE).min_by_key(|f| f.y0).copied()
    };
    let zf = below("Impedance/ESR").ok_or("インピーダンスと ESR の図の枠が見つかりません")?;
    // the frequency axis is logarithmic in Hz, or for a small capacitance linear in MHz (0 to 10 GHz): its title says
    let (mut xs, ys) = (axis(&img, zf, true, None)?, axis(&img, zf, false, None)?);
    let unit = words.iter().filter(|w| w.text.starts_with("Frequency")).min_by(|a, b| (a.rect.y0 * SCALE - zf.y1 as f32).abs().total_cmp(&(b.rect.y0 * SCALE - zf.y1 as f32).abs()));
    let k = match unit.map(|w| w.text.as_str()) {
        Some(t) if t.contains("[GHz]") => 1e9,
        Some(t) if t.contains("[MHz]") => 1e6,
        Some(t) if t.contains("[kHz]") => 1e3,
        _ => 1.0,
    };
    xs.v0 *= k;
    xs.v1 *= k;
    s.z = curve(&img, zf, BLUE).into_iter().map(|(x, y)| (xs.at(x), ys.at(y))).collect();
    s.esr = curve(&img, zf, RED).into_iter().map(|(x, y)| (xs.at(x), ys.at(y))).collect();
    if s.z.len() < 50 || s.esr.len() < 50 {
        return Err(format!("インピーダンスの図の線が短すぎます (|Z| {} 点・ESR {} 点)", s.z.len(), s.esr.len()));
    }
    // the DC bias chart (a temperature compensating part's is flat at 0 % and may have labels the font table lacks: then none)
    if let Some(df) = words.iter().any(|w| w.text.contains("Bias")).then(|| below("Bias")).flatten() {
        // the voltage runs from 0 to the rated voltage; its labels have digits the table may not have (5, 7, 9)
        let xs = axis(&img, df, true, Some(false)).unwrap_or(Axis { p0: df.x0 as f32, v0: 0.0, p1: df.x1 as f32, v1: s.volts, log: false });
        if let Ok(ys) = axis(&img, df, false, Some(false)) {
            s.dc_bias = curve(&img, df, RED).into_iter().map(|(x, y)| (xs.at(x), ys.at(y))).collect();
        }
    }
    Ok(s)
}

/// The header row: the words on the line of the part number, and the dimensions' row under "L W T".
fn header(ds: &Datasheet) -> Result<MlccSheet, String> {
    let words = ds.words(0);
    let pn = words.iter().find(|w| w.text.len() > 10 && w.text.starts_with("GR") || w.text.starts_with("GC")).ok_or("型番 (GR…) が見つかりません。村田の Electrical Characteristics Data ではないようです")?;
    let mut line: Vec<&crate::Word> = words.iter().filter(|w| (w.rect.y0 - pn.rect.y0).abs() < 2.0).collect();
    line.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
    let t: Vec<String> = line.iter().map(|w| w.text.replace(['μ', 'µ'], "u")).collect();
    if t.len() < 6 {
        return Err(format!("型番の行が読めません: {}", t.join(" ")));
    }
    let cap = cap_value(&t[3]).ok_or_else(|| format!("容量が読めません: {}", t[3]))?;
    // "16Vdc", "1kVdc"
    let v = t[5].trim_end_matches("Vdc").trim_end_matches('V');
    let volts = match v.strip_suffix('k') {
        Some(k) => k.parse::<f64>().map(|x| x * 1e3),
        None => v.parse::<f64>(),
    }
    .map_err(|_| format!("定格電圧が読めません: {}", t[5]))?;
    // the dimensions: the row of three "1.6±0.2" under the L W T heading
    let mut dims: Vec<&crate::Word> = words.iter().filter(|w| (w.text.contains('±') || w.text.contains('+')) && w.text.chars().next().is_some_and(|c| c.is_ascii_digit()) && w.rect.y0 > pn.rect.y1 && w.rect.x0 < 250.0).collect();
    dims.sort_by(|a, b| a.rect.y0.total_cmp(&b.rect.y0).then(a.rect.x0.total_cmp(&b.rect.x0)));
    let first_y = dims.first().map_or(0.0, |w| w.rect.y0);
    let dims: Vec<String> = dims.iter().filter(|w| (w.rect.y0 - first_y).abs() < 2.0).map(|w| w.text.replace('\u{AD}', "-")).collect();
    if dims.len() < 3 {
        return Err("寸法 (L・W・T) が読めません".into());
    }
    Ok(MlccSheet { part: t[0].clone(), size_code: t[1].clone(), temp_char: t[2].clone(), cap, tol: t[4].clone(), volts, dims: [dims[0].clone(), dims[1].clone(), dims[2].clone()], ..Default::default() })
}

/// "10uF", "0.1uF", "1000pF", "4.7nF" in farads.
fn cap_value(t: &str) -> Option<f64> {
    let t = t.trim().trim_end_matches('F');
    let (num, k) = match t.chars().last()? {
        'p' => (&t[..t.len() - 1], 1e-12),
        'n' => (&t[..t.len() - 1], 1e-9),
        'u' => (&t[..t.len() - 1], 1e-6),
        _ => return None,
    };
    num.parse::<f64>().ok().map(|v| v * k)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

fn px(img: &PageImage, x: usize, y: usize) -> [u8; 3] {
    let i = (y * img.width + x) * 4;
    [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2]]
}

fn dark(p: [u8; 3]) -> bool {
    p.iter().all(|&c| c < 60)
}

/// The charts' frames: the dark lines at least 300 pixels long across (the grid is grey, so in a chart only its top and
/// bottom edges are dark), paired top and bottom among the lines of the same span. The sides are not followed: a curve
/// that starts on the left edge covers it.
fn frames(img: &PageImage) -> Vec<Frame> {
    let mut runs: Vec<(usize, usize, usize)> = vec![];
    for y in 0..img.height {
        let mut x = 0;
        while x < img.width {
            if !dark(px(img, x, y)) {
                x += 1;
                continue;
            }
            let start = x;
            // along the line, over a curve that crosses or runs on it for up to 40 pixels (ESR along the bottom)
            let mut end = x;
            while x < img.width {
                if dark(px(img, x, y)) {
                    x += 1;
                    end = x;
                } else if x - end < 40 && px(img, x, y) != [255, 255, 255] && (x..(x + 40).min(img.width)).any(|xx| dark(px(img, xx, y))) {
                    x += 1;
                } else {
                    break;
                }
            }
            x = end;
            // a line two pixels thick is one line
            if x - start >= 300 && !runs.iter().any(|r| r.0.abs_diff(start) < 4 && r.1.abs_diff(x - 1) < 4 && y - r.2 < 3) {
                runs.push((start, x - 1, y));
            }
        }
    }
    let mut out = vec![];
    let mut used = vec![false; runs.len()];
    for i in 0..runs.len() {
        if used[i] {
            continue;
        }
        let (a, b, top) = runs[i];
        // the next line down with the same span, far enough to be a chart's bottom; a curve starting on the frame covers
        // one end of it, so one end is enough (and the frame is as wide as the longer of the two)
        if let Some(k) = (i + 1..runs.len()).find(|&k| !used[k] && (runs[k].0.abs_diff(a) < 4 || runs[k].1.abs_diff(b) < 4) && runs[k].2 - top > 150 && runs[k].2 - top < 400) {
            used[i] = true;
            used[k] = true;
            out.push(Frame { x0: a.min(runs[k].0), y0: top, x1: b.max(runs[k].1), y1: runs[k].2 });
        }
    }
    out
}

/// An axis: the pixel and value of its two ends, linear or logarithmic.
#[derive(Clone, Copy, Debug)]
struct Axis {
    p0: f32,
    v0: f64,
    p1: f32,
    v1: f64,
    log: bool,
}

impl Axis {
    fn at(&self, p: f32) -> f64 {
        let t = ((p - self.p0) / (self.p1 - self.p0)) as f64;
        if self.log { 10f64.powf(self.v0.log10() + t * (self.v1.log10() - self.v0.log10())) } else { self.v0 + t * (self.v1 - self.v0) }
    }
}

/// The axis under a frame (`row`) or left of it from its tick labels: each label is centred on its grid line, so the first
/// and the last read give the scale. They must be at least half the frame apart (a label next to the corner may run into
/// the other axis's and not be read).
fn axis(img: &PageImage, f: Frame, row: bool, log: Option<bool>) -> Result<Axis, String> {
    let v = if row {
        labels(img, f.x0.saturating_sub(20), f.y1 + 1, (f.x1 + 20).min(img.width), (f.y1 + 22).min(img.height))
    } else {
        labels(img, f.x0.saturating_sub(40), f.y0.saturating_sub(8), f.x0, (f.y1 + 8).min(img.height))
    };
    let what = if row { "横の軸" } else { "縦の軸" };
    // logarithmic when the labels go up by the same factor (1k, 10k, 100k …), else linear (0, 2000, 4000 …)
    let log = log.unwrap_or_else(|| v.len() >= 3 && v.iter().all(|l| l.1 > 0.0) && v.windows(3).all(|w| ((w[2].1 / w[1].1) / (w[1].1 / w[0].1) - 1.0).abs() < 0.01));
    let (p0, p1) = if row { (f.x0 as f32, f.x1 as f32) } else { (f.y0 as f32, f.y1 as f32) };
    // a label is centred on its grid line only to a few pixels: the line itself is taken (grey across the frame). On a log
    // chart the minor lines crowd towards the decade's line from below its value (9, 8, 7 … times the decade below it),
    // so the decade's is the one with the widest gap on the side of the higher values.
    let is_line = |p: i64| {
        if p < 0 {
            return false;
        }
        let p = p as usize;
        let px_of = |i: usize| if row { px(img, p, i) } else { px(img, i, p) };
        let span = if row { f.y0..=f.y1 } else { f.x0..=f.x1 };
        let n = span.clone().count();
        span.map(px_of).filter(|c| *c != [255, 255, 255]).count() * 10 >= n * 9
    };
    // the higher values are to the right of a row, up a column
    let up: i64 = if row { 1 } else { -1 };
    let snap = |c: f32| -> f32 {
        let c0 = c.round() as i64;
        let near = (0..=6i64).flat_map(|d| [c0 - d, c0 + d]).filter(|&p| is_line(p));
        let best = if log { near.max_by_key(|&p| (1..=20i64).find(|&k| is_line(p + k * up)).unwrap_or(21)) } else { near.into_iter().next() };
        best.map_or(c, |p| p as f32)
    };
    let v: Vec<(f32, f64)> = v.into_iter().map(|(c, x)| (snap(c), x)).collect();
    match (v.first(), v.last()) {
        (Some(a), Some(b)) if a.1 != b.1 && (b.0 - a.0) * 2.0 > p1 - p0 && (!log || a.1 > 0.0 && b.1 > 0.0) => {
            let ax = Axis { p0: a.0, v0: a.1, p1: b.0, v1: b.1, log };
            // every label between sits where the two ends put its value (a misread digit does not)
            let pos = |x: f64| if log { a.0 + (b.0 - a.0) * ((x.log10() - a.1.log10()) / (b.1.log10() - a.1.log10())) as f32 } else { a.0 + (b.0 - a.0) * ((x - a.1) / (b.1 - a.1)) as f32 };
            match v.iter().find(|l| (log && l.1 <= 0.0) || (pos(l.1) - l.0).abs() > 3.0) {
                Some(l) => Err(format!("{what}の目盛り {} が、両端 ({} と {}) の間の位置にありません (読み違い)", l.1, a.1, b.1)),
                None => Ok(ax),
            }
        }
        _ => Err(format!("{what}の両端の目盛りが読めません (読めた目盛り {v:?})")),
    }
}

/// Is the pixel a label's (near black; the grid is grey)?
fn ink(img: &PageImage, x: usize, y: usize) -> bool {
    px(img, x, y).iter().all(|&c| c < 110)
}

/// The labels in an area: boxes of the near black pixels that hang together (a gap of 5 pixels between two labels), less
/// a line through most of the area (a frame's side going on below it, broken where a curve starts on it).
fn boxes(img: &PageImage, x0: usize, y0: usize, x1: usize, y1: usize) -> Vec<(usize, usize, usize, usize)> {
    let cols: Vec<bool> = (x0..x1).map(|x| (y0..y1).filter(|&y| ink(img, x, y)).count() * 5 >= (y1 - y0) * 3).collect();
    let rows: Vec<bool> = (y0..y1).map(|y| (x0..x1).filter(|&x| ink(img, x, y)).count() * 5 >= (x1 - x0) * 3).collect();
    let full_col = |x: usize| cols[x - x0];
    let full_row = |y: usize| rows[y - y0];
    let mut boxes: Vec<(usize, usize, usize, usize)> = vec![];
    for y in y0..y1 {
        for x in x0..x1 {
            if !ink(img, x, y) || full_col(x) || full_row(y) {
                continue;
            }
            match boxes.iter_mut().find(|b| x + 5 >= b.0 && x <= b.2 + 5 && y + 3 >= b.1 && y <= b.3 + 3) {
                Some(b) => {
                    b.0 = b.0.min(x);
                    b.1 = b.1.min(y);
                    b.2 = b.2.max(x);
                    b.3 = b.3.max(y);
                }
                None => boxes.push((x, y, x, y)),
            }
        }
    }
    boxes.retain(|b| b.3 - b.1 >= 4);
    boxes
}

/// The characters of a label box, each as its rows ('#' ink, '.' paper) over the box's height, split at the empty columns.
fn glyphs(img: &PageImage, b: (usize, usize, usize, usize)) -> Vec<Vec<String>> {
    let mut out = vec![];
    let mut x = b.0;
    while x <= b.2 {
        if !(b.1..=b.3).any(|y| ink(img, x, y)) {
            x += 1;
            continue;
        }
        let start = x;
        while x <= b.2 && (b.1..=b.3).any(|y| ink(img, x, y)) {
            x += 1;
        }
        out.push((b.1..=b.3).map(|y| (start..x).map(|xx| if ink(img, xx, y) { '#' } else { '.' }).collect()).collect());
    }
    out
}

/// The charts' pixel font (each character's rows, '#' ink), from labels whose text is known (`probe::print_glyphs`).
const FONT: &[(char, &str)] = &[
    ('0', ".###./#...#/#...#/#...#/#...#/#...#/#...#/.###."),
    ('1', ".##../..#../..#../..#../..#../..#../..#../#####"),
    ('1', "..#../..#../..#../..#../..#../..#../..#../#####"),
    ('2', ".###./#...#/....#/...../...../...../....#/#####"),
    ('3', ".###./#...#/....#/..##./...../....#/#...#/.###."),
    ('4', "...##./..#.#./..#.#./.#..#./....#./######/....#./...###"),
    ('6', "..###/.#.../#..../.###./#..../#..../#..../.###."),
    ('6', "..##/.#../#.../.###/#.../#.../#.../.###"),
    ('8', ".###./#...#/#...#/.###./...../#...#/#...#/.###."),
    ('-', ".../.../.../.../###/.../.../..."),
    ('-', "../../../../##/../../.."),
    ('k', "##..../.#..../.#.###/.#.##./.###../.###../.#..#./##.##."),
    ('k', "##..../.#..../.#.###/.#..#./.###../.###../.#..#./##.##."),
    ('M', "###.###/.##.##./.#####./.#####./.#.#.#./.#...#./.#...#./###.###"),
    ('G', ".####./##..#./#...../#...../#..###/#...#./##..#./.###.."),
    ('m', "......./......./###.#../.#.###./.#.#.#./.#.#.#./.#.#.#./#######"),
];

/// A character by its nearest glyph in the font: the fewest pixels different, at most a sixth of them.
fn char_of(g: &[String]) -> Option<char> {
    let cells: String = g.join("/");
    FONT.iter()
        .filter(|(_, f)| f.len() == cells.len())
        .map(|(c, f)| (c, f.chars().zip(cells.chars()).filter(|(a, b)| a != b).count()))
        .min_by_key(|x| x.1)
        .filter(|x| x.1 * 6 <= cells.len())
        .map(|x| *x.0)
}

/// The numbers in an area of the page with their centres along it (x for a row, y for a column), in order. The labels are
/// a pixel font 8 pixels high that the OCR does not read: each character is matched with the font's table.
fn labels(img: &PageImage, x0: usize, y0: usize, x1: usize, y1: usize) -> Vec<(f32, f64)> {
    let row = x1 - x0 > y1 - y0;
    let mut out = vec![];
    for b in boxes(img, x0, y0, x1, y1) {
        let gs = glyphs(img, b);
        let text: Option<String> = gs.iter().map(|g| char_of(g)).collect();
        // a label of a glyph the table does not have (a digit no chart of the sheets read so far printed) is left out
        let Some(v) = text.as_deref().and_then(crate::graph::tick_value) else { continue };
        let c = if row { (b.0 + b.2) as f32 / 2.0 } else { (b.1 + b.3) as f32 / 2.0 };
        out.push((c, v));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

const RED: [u8; 3] = [234, 0, 42];
const BLUE: [u8; 3] = [0, 120, 192];

fn near(p: [u8; 3], c: [u8; 3]) -> bool {
    p.iter().zip(c).all(|(&a, b)| (a as i32 - b as i32).abs() < 60)
}

/// A curve of one colour inside a frame: the middle of its pixels in each column (pixel x, pixel y).
fn curve(img: &PageImage, f: Frame, colour: [u8; 3]) -> Vec<(f32, f32)> {
    (f.x0 + 1..f.x1)
        .filter_map(|x| {
            let ys: Vec<usize> = (f.y0 + 1..f.y1).filter(|&y| near(px(img, x, y), colour)).collect();
            if ys.is_empty() {
                return None;
            }
            // one run of the colour: where the two curves cross the other's colour cuts it, the longest run is this one
            let mut best = (ys[0], ys[0]);
            let mut run = (ys[0], ys[0]);
            for &y in &ys[1..] {
                if y == run.1 + 1 {
                    run.1 = y;
                } else {
                    run = (y, y);
                }
                if run.1 - run.0 > best.1 - best.0 {
                    best = run;
                }
            }
            Some((x as f32, (best.0 + best.1) as f32 / 2.0))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacitance_words() {
        assert_eq!(cap_value("10uF").map(|c| (c * 1e12).round()), Some(10e6));
        assert_eq!(cap_value("1000pF").map(|c| (c * 1e12).round()), Some(1000.0));
        assert_eq!(cap_value("4.7nF").map(|c| (c * 1e12).round()), Some(4700.0));
        assert_eq!(cap_value("10"), None);
    }

    /// GRM188R61C106MA73 (microohm-meter/murata/, not in git; skipped without it or without the OCR): the header, the
    /// self-resonance of the |Z| curve near 2 MHz at about 5 mΩ, and the DC bias as the earlier reading of the same sheet
    /// (−49 % at 4 V, −76 % at 8 V, −89 % at 16 V, read by hand in 2026-11 for the bundled part).
    #[test]
    fn grm188r61c106ma73() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/murata/GRM188R61C106MA73.pdf");
        let Ok(ds) = Datasheet::open_file(&path) else { return };
        if crate::ocr::max_side().is_none() {
            return;
        }
        let s = read(&ds).unwrap();
        assert_eq!((s.part.as_str(), s.size_code.as_str(), s.temp_char.as_str(), s.tol.as_str(), s.volts), ("GRM188R61C106MA73", "1608M/0603", "X5R", "±20%", 16.0));
        assert!((s.cap / 10e-6 - 1.0).abs() < 1e-9);
        assert_eq!(s.dims, ["1.6±0.2".to_string(), "0.8±0.2".into(), "0.8±0.2".into()]);
        let min = s.z.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        assert!(min.0 > 1.5e6 && min.0 < 3e6 && min.1 > 3e-3 && min.1 < 7e-3, "{min:?}");
        let at = |v: f64| s.dc_bias.iter().min_by(|a, b| (a.0 - v).abs().total_cmp(&(b.0 - v).abs())).unwrap().1;
        for (v, pct) in [(4.0, -49.0), (8.0, -76.0), (16.0, -89.0)] {
            assert!((at(v) - pct).abs() < 3.0, "{v} V: {} %", at(v));
        }
    }
}

#[cfg(test)]
mod probe {
    /// Prints the glyphs of the label boxes of a sheet's charts, to make the font's table from labels whose text is known.
    #[test]
    #[ignore]
    fn print_glyphs() {
        // the sheet in CCAD_SHEET, else the one the tests use
        let path = std::env::var("CCAD_SHEET").map(std::path::PathBuf::from).unwrap_or_else(|_| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/murata/GRM188R61C106MA73.pdf"));
        let ds = crate::Datasheet::open_file(&path).unwrap();
        let img = ds.render(0, super::SCALE).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for f in super::frames(&img).into_iter().filter(|f| f.x1 - f.x0 < 420) {
            println!("FRAME {f:?}");
            for (x0, y0, x1, y1) in [(f.x0.saturating_sub(20), f.y1 + 1, (f.x1 + 20).min(img.width), (f.y1 + 22).min(img.height)), (f.x0.saturating_sub(40), f.y0.saturating_sub(8), f.x0, (f.y1 + 8).min(img.height))] {
                for b in super::boxes(&img, x0, y0, x1, y1) {
                    let gs: Vec<String> = super::glyphs(&img, b).iter().map(|g| g.join("/")).collect();
                    let ids: Vec<usize> = gs.iter().map(|g| { seen.insert(g.clone()); seen.iter().position(|x| x == g).unwrap() }).collect();
                    println!("BOX {b:?} {}", gs.len());
                    let _ = ids;
                }
            }
        }
        for g in &seen {
            println!("G {g}");
        }
    }
}
