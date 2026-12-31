//! Reading a graph whose numbers are pictures (ADI's graphs: the tick labels and the legend are drawn, not text), for
//! `ds trace` (crates/datasheet/examples/ds.rs):
//! - [`plot_frame`]: the plot's frame inside a figure's area (from `fig=N`, the area the caption names);
//! - [`grid_ticks`]: the axis from the grid's lines and the values printed at them, in order (`xgrid=-40,-5,25,85,125`:
//!   a temperature axis that puts uneven values at even steps), a linear range spread over the lines
//!   (`ygrid=4.95..5.05`), or the decades of a log axis found among its minor lines (`xgrid=10..10M`);
//! - [`legend`]: the legend's entries, each a short line of a curve's colour with its name to its right, to name the
//!   curves read at each value.

use crate::graph::{chroma, grid_lines_filled, lum, not_paper, rgb, tick_value, Tick};
use crate::{PageImage, Rect, Word};

/// A black or grey pixel (a frame or grid line, not a coloured curve).
fn black(img: &PageImage, x: i64, y: i64) -> bool {
    if x < 0 || y < 0 || x as usize >= img.width || y as usize >= img.height {
        return false;
    }
    let c = rgb(img, x, y);
    lum(c) < 170 && chroma(c) < 60
}

/// The longest run of [`black`] pixels along a row (`across`) or a column, allowing gaps of 2 pixels and any length of
/// other ink (a coloured curve crossing the line): (start, end) in pixels.
fn longest_run(img: &PageImage, at: i64, from: i64, to: i64, across: bool) -> (i64, i64) {
    let ink = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < img.width && (y as usize) < img.height && not_paper(rgb(img, x, y));
    let (mut best, mut start, mut last) = ((0, -1), None::<i64>, i64::MIN);
    for a in from..=to {
        let (x, y) = if across { (a, at) } else { (at, a) };
        if black(img, x, y) {
            match start {
                Some(s) if a - last <= 3 => {
                    if a - s > best.1 - best.0 {
                        best = (s, a);
                    }
                }
                _ => start = Some(a),
            }
            last = a;
        } else if start.is_some() && a - last <= 3 && ink(x, y) {
            last = a;
        }
    }
    best
}

/// The frame of the plot inside `area` (page points): straight black lines across 40 % of the area or more, grouped by
/// where they start and end (within 4 points); a group whose top and bottom lines are joined by black lines down both
/// ends (over 80 % of the height) is a frame, and the largest frame is the plot's. A page's rule (no sides) is not one.
/// None without such a frame 30 points high or more. A line of the graph above or below that ends at the same places (the bottom
/// of its frame, inside `area`) is passed over: the frame is the highest between two of the lines that has its sides.
pub fn plot_frame(img: &PageImage, px_per_pt: f32, area: Rect) -> Option<Rect> {
    let size = |r: &Rect| (r.x1 - r.x0) * (r.y1 - r.y0);
    let all = area_frames(img, px_per_pt, area);
    let best = all.iter().max_by(|a, b| size(a).total_cmp(&size(b))).copied()?;
    // of two graphs side by side over one caption (TIP120's NPN and PNP) the left one, as the axes are taken (`axes::read`)
    all.into_iter().filter(|f| (size(f) / size(&best) - 1.0).abs() < 0.03 && (f.y0 - best.y0).abs() < 4.0 && f.x1 < best.x0).min_by(|a, b| a.x0.total_cmp(&b.x0)).or(Some(best))
}

/// `area` made taller where it cuts through the plot in it: the lines down both sides of the frame found go on past the area's top or
/// bottom without a break, to a line across at the same place. (A caption's area reaches 230 points: onsemi's MUR graphs are 370
/// high, and the frame ended at a line of the grid, with the axis's values on the wrong lines.) None when the area holds the plot.
pub fn uncut_area(img: &PageImage, px_per_pt: f32, area: Rect) -> Option<Rect> {
    let k = px_per_pt;
    let f = plot_frame(img, k, area)?;
    let h = img.height as i64 - 1;
    let (top, bottom, mid) = ((f.y0 * k) as i64, (f.y1 * k) as i64, ((f.y0 + f.y1) / 2.0 * k) as i64);
    // the whole line down a side: the run through the frame's middle
    let side = |x: f32| (-2..=2).flat_map(|d| runs(img, (x * k) as i64 + d, 0, h, false)).filter(|r| r.0 <= mid && r.1 >= mid).max_by_key(|r| r.1 - r.0);
    let (l, r) = (side(f.x0)?, side(f.x1)?);
    let (x0, x1) = ((f.x0 * k) as i64, (f.x1 * k) as i64);
    let across = |y: i64| (-3..=3).any(|d| {
        let r = longest_run(img, y + d, x0 - 4, x1 + 4, true);
        (r.1 - r.0) as f32 >= 0.9 * (x1 - x0) as f32
    });
    let level = |a: i64, b: i64| (a - b).abs() as f32 <= 2.0 * k;
    let mut out = area;
    if (l.0 as f32) < area.y0 * k && (r.0 as f32) < area.y0 * k && top - l.0 > (4.0 * k) as i64 && level(l.0, r.0) && across(l.0) {
        out.y0 = l.0 as f32 / k - 12.0;
    }
    if (l.1 as f32) > area.y1 * k && (r.1 as f32) > area.y1 * k && l.1 - bottom > (4.0 * k) as i64 && level(l.1, r.1) && across(l.1) {
        out.y1 = l.1 as f32 / k + 26.0;
    }
    (out != area).then_some(out)
}

/// The ticks of a log axis from `lo` to `hi` (the frame's edges) at the lines a graph draws: 1 to 9 of each decade, with or without
/// 1.5 and 15. When there are as many lines as such values, each is taken where it is drawn, however uneven (MBR20100CT: a decade of 72
/// points and then a fifth of it less than it should be). None when the numbers differ, or a line is more than 0.15 of a decade from
/// where an even axis has it.
pub fn log_lines(lines: &[(f32, f32)], lo: f64, hi: f64, vertical: bool) -> Option<Vec<Tick>> {
    if !(lo > 0.0 && hi > lo) {
        return None;
    }
    let mut at: Vec<f32> = lines.iter().map(|l| l.0).collect();
    at.sort_by(|a, b| a.total_cmp(b));
    if !vertical {
        at.reverse();
    }
    let (d0, d1) = (lo.log10().floor() as i32, hi.log10().ceil() as i32);
    let digits: [&[f64]; 2] = [&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0], &[1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]];
    let (first, last) = (*at.first()?, *at.last()?);
    digits.into_iter().find_map(|ds| {
        let values: Vec<f64> = (d0..=d1).flat_map(|d| ds.iter().map(move |v| v * 10f64.powi(d))).filter(|v| *v >= lo * (1.0 - 1e-6) && *v <= hi * (1.0 + 1e-6)).collect();
        let even = |v: f64| first + (last - first) * ((v / lo).log10() / (hi / lo).log10()) as f32;
        let decade = (last - first).abs() / (hi / lo).log10() as f32;
        (values.len() == at.len() && values.len() > 4 && values.iter().zip(&at).all(|(v, a)| (even(*v) - a).abs() <= 0.15 * decade)).then(|| {
            // two lines closer than 2 points make no two ticks (`graph::Axis::problem`): the decades and the ends stay
            let all: Vec<Tick> = values.iter().zip(&at).map(|(v, a)| Tick { at: *a, value: *v }).collect();
            let first = |i: usize| i == 0 || i + 1 == all.len() || (values[i].log10() - values[i].log10().round()).abs() < 1e-9;
            let mut kept: Vec<usize> = (0..all.len()).filter(|&i| first(i)).collect();
            for i in 0..all.len() {
                if !first(i) && kept.iter().all(|&k| (all[k].at - all[i].at).abs() >= 2.0) {
                    kept.push(i);
                }
            }
            kept.sort();
            kept.into_iter().map(|i| all[i].clone()).collect()
        })
    })
}

/// The lines of a log axis with its values ([`log_lines`] between the values `ticks`, the labels on the grid, give the outer lines),
/// when they are drawn 2 points or more off their logarithm, or the labels stand at the lines next to theirs (MUR860's 1, 10 and 100
/// at the lines of 0.9, 9 and 90); None for an even axis with its labels in place, or lines that cannot be told.
pub fn uneven_lines(ticks: &[Tick], lines: &[(f32, f32)], vertical: bool) -> Option<Vec<Tick>> {
    let axis = crate::graph::Axis { log: true, ticks: ticks.to_vec() };
    let ends = [lines.iter().map(|l| l.0).fold(f32::MAX, f32::min), lines.iter().map(|l| l.0).fold(f32::MIN, f32::max)];
    // the outer lines' values: the nearest 1, 1.5, 2 … 9 times a power of ten
    let round = |at: f32| {
        let v = axis.value(at)?;
        let d = 10f64.powf(v.log10().floor());
        [1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0].into_iter().map(|m| m * d).min_by(|a, b| (a / v).ln().abs().total_cmp(&(b / v).ln().abs())).filter(|r| (r / v).log10().abs() < 0.1)
    };
    let (a, b) = (round(ends[0])?, round(ends[1])?);
    let t = log_lines(lines, a.min(b), a.max(b), vertical)?;
    let beside = ticks.iter().any(|k| t.iter().any(|d| (d.value / k.value - 1.0).abs() < 1e-6 && (d.at - k.at).abs() >= 1.0));
    (unevenness(&t) >= 2.0 || beside).then_some(t)
}

/// How far (points) the farthest of `ticks` is drawn from where an even axis between the outer two has it.
pub fn unevenness(ticks: &[Tick]) -> f32 {
    let (Some(a), Some(b)) = (ticks.first(), ticks.last()) else { return 0.0 };
    let f = |v: f64| ((v / a.value).log10() / (b.value / a.value).log10()) as f32;
    ticks.iter().map(|t| (a.at + (b.at - a.at) * f(t.value) - t.at).abs()).fold(0.0, f32::max)
}

/// Every frame of a page (page points) as wide as an eighth of it or more, from top to bottom and left to right: plots, tables and
/// boxes, also one inside another. Of graphs one below the other each its own, though their lines end at the same places: a frame
/// goes as far as the lines down its two ends.
pub fn page_frames(img: &PageImage, px_per_pt: f32, page: Rect) -> Vec<Rect> {
    let k = px_per_pt;
    let (w, h) = (((page.x1 * k) as i64).min(img.width as i64 - 1), ((page.y1 * k) as i64).min(img.height as i64 - 1));
    let near = |a: i64, b: i64| (a - b).abs() as f32 <= 4.0 * k;
    // every run of a row, not the longest only: graphs side by side
    let mut lines: Vec<(i64, i64, i64)> = vec![];
    for y in 0..=h {
        for (a, b) in runs(img, y, 0, w, true) {
            if (b - a) as f32 >= 0.125 * w as f32 && !lines.iter().rev().take(40).any(|l| (l.0 - y).abs() <= 1 && near(l.1, a) && near(l.2, b)) {
                lines.push((y, a, b));
            }
        }
    }
    let mut ends: Vec<(i64, i64)> = vec![];
    for l in &lines {
        if !ends.iter().any(|e| near(e.0, l.1) && near(e.1, l.2)) {
            ends.push((l.1, l.2));
        }
    }
    let mut out: Vec<Rect> = vec![];
    for (a, b) in ends {
        let ys: Vec<i64> = lines.iter().filter(|l| near(l.1, a) && near(l.2, b)).map(|l| l.0).collect();
        let down = |x: i64| -> Vec<(i64, i64)> {
            let mut all: Vec<(i64, i64)> = (-2..=2).flat_map(|d| runs(img, x + d, 0, h, false)).filter(|r| (r.1 - r.0) as f32 >= 30.0 * k).collect();
            all.sort();
            all
        };
        let (left, right) = (down(a), down(b));
        for l in &left {
            for r in &right {
                let (t, u) = (l.0.max(r.0), l.1.min(r.1));
                // the lines of the group at the top and at the bottom of the two sides
                let at = |y: i64| ys.iter().copied().filter(|v| (v - y).abs() as f32 <= 2.0 * k).min_by_key(|v| (v - y).abs());
                // one of the two may be broken by labels set over it (WIMA's impedance figures), if both sides end there together
                let together = |p: i64, q: i64| (p - q).abs() <= 3;
                let (t, u) = match (at(t), at(u)) {
                    (Some(t), Some(u)) => (t, u),
                    (Some(t), None) if together(l.1, r.1) => (t, u),
                    (None, Some(u)) if together(l.0, r.0) => (t, u),
                    _ => continue,
                };
                if ((u - t) as f32) < 30.0 * k {
                    continue;
                }
                let f = Rect { x0: a as f32 / k, y0: t as f32 / k, x1: b as f32 / k, y1: u as f32 / k };
                if !out.iter().any(|o| (o.x0 - f.x0).abs() < 4.0 && (o.x1 - f.x1).abs() < 4.0 && (o.y0 - f.y0).abs() < 4.0 && (o.y1 - f.y1).abs() < 4.0) {
                    out.push(f);
                }
            }
        }
    }
    out.sort_by(|a, b| if (a.y0 - b.y0).abs() < 20.0 { a.x0.total_cmp(&b.x0) } else { a.y0.total_cmp(&b.y0) });
    out
}

/// The runs of [`black`] pixels along a row (`across`) or a column, as [`longest_run`] takes them.
fn runs(img: &PageImage, at: i64, from: i64, to: i64, across: bool) -> Vec<(i64, i64)> {
    let mut out = vec![];
    let (mut start, mut last) = (None::<i64>, i64::MIN / 2);
    for a in from..=to {
        let (x, y) = if across { (a, at) } else { (at, a) };
        if black(img, x, y) {
            if a - last > 3 {
                if let Some(s) = start {
                    out.push((s, last));
                }
                start = Some(a);
            }
            last = a;
        }
    }
    if let Some(s) = start {
        out.push((s, last));
    }
    out
}

/// The frames inside `area` whose lines run over 40 % of its width or more.
fn area_frames(img: &PageImage, px_per_pt: f32, area: Rect) -> Vec<Rect> {
    let k = px_per_pt;
    let (x0, x1) = (((area.x0 * k) as i64).max(0), ((area.x1 * k) as i64).min(img.width as i64 - 1));
    let (y0, y1) = (((area.y0 * k) as i64).max(0), ((area.y1 * k) as i64).min(img.height as i64 - 1));
    let rows: Vec<(i64, (i64, i64))> = (y0..=y1).map(|y| (y, longest_run(img, y, x0, x1, true))).filter(|(_, r)| (r.1 - r.0) as f32 >= 0.4 * (x1 - x0) as f32).collect();
    let near = |a: i64, b: i64| (a - b).abs() as f32 <= 4.0 * k;
    // a side: a black run down the column at x (or a pixel either side) from top to bottom, over 80 % of it
    let side = |x: i64, top: i64, bottom: i64| (-2..=2).any(|d| {
        let r = longest_run(img, x + d, top, bottom, false);
        (r.1 - r.0) as f32 >= 0.8 * (bottom - top) as f32
    });
    let mut out: Vec<Rect> = vec![];
    for (_, r) in &rows {
        let ys: Vec<i64> = rows.iter().filter(|(_, s)| near(s.0, r.0) && near(s.1, r.1)).map(|(y, _)| *y).collect();
        // the lines, each once (a line is several rows of the picture thick)
        let tops: Vec<i64> = ys.iter().enumerate().filter(|(i, y)| *i == 0 || *y - ys[i - 1] > 2).map(|(_, y)| *y).collect();
        let bottoms: Vec<i64> = ys.iter().enumerate().filter(|(i, y)| *i + 1 == ys.len() || ys[i + 1] - *y > 2).map(|(_, y)| *y).collect();
        // from the outermost pair inwards, a few lines at each end
        let mut pairs: Vec<(i64, i64)> = tops.iter().take(6).flat_map(|t| bottoms.iter().rev().take(6).map(move |b| (*t, *b))).filter(|(t, b)| (b - t) as f32 >= 30.0 * k).collect();
        pairs.sort_by_key(|(t, b)| t - b);
        if let Some((top, bottom)) = pairs.into_iter().find(|&(t, b)| side(r.0, t, b) && side(r.1, t, b)) {
            out.push(Rect { x0: r.0 as f32 / k, y0: top as f32 / k, x1: r.1 as f32 / k, y1: bottom as f32 / k });
        }
    }
    out
}

/// The figure captioned "Figure N." (or "Fig. N"): `n` as printed ("33", "5a").
pub fn figure<'a>(figures: &'a [crate::figures::Figure], n: &str) -> Option<&'a crate::figures::Figure> {
    figures.iter().find(|f| figure_number(&f.caption).as_deref() == Some(n))
}

/// The number of a caption "Figure N." / "Fig. N:" / "Fig.N" (ROHM writes it without a space) as printed ("33", "5a"); None for
/// another caption.
pub fn figure_number(caption: &str) -> Option<String> {
    if !caption.starts_with("Fig") {
        return None;
    }
    let first = caption.split_whitespace().next()?;
    // "Fig.4": the number joined to the word
    let joined = first.split_once('.').map(|(_, n)| n.trim_end_matches(['.', ':'])).filter(|n| n.starts_with(|c: char| c.is_ascii_digit()));
    match joined {
        Some(n) => Some(n.to_string()),
        None => caption.split_whitespace().nth(1).map(|t| t.trim_end_matches(['.', ':']).to_string()),
    }
}

/// The grid's lines across the plot `frame` (page points): the vertical ones (their x, left to right) or the horizontal
/// ones (their y, top to bottom), with their thickness. Lines a legend hides up to half of are kept.
pub fn frame_lines(img: &PageImage, px_per_pt: f32, frame: Rect, vertical: bool) -> Vec<(f32, f32)> {
    // the frame's own lines are at the box's edges: half a line's width outside is taken in
    let b = if vertical { Rect { x0: frame.x0 - 1.5, x1: frame.x1 + 1.5, ..frame } } else { Rect { y0: frame.y0 - 1.5, y1: frame.y1 + 1.5, ..frame } };
    grid_lines_filled(img, px_per_pt, b, vertical, 0.5)
}

/// `n + 1` lines evenly spaced from line `a` to line `b` (indexes into `at`): each where the even steps put it, within
/// 1.5 points (or 4 % of a step). Lines between that are not on a step (a minor grid, a flat curve) are passed over.
fn even_lines(at: &[(f32, f32)], a: usize, b: usize, n: usize) -> Option<Vec<usize>> {
    if n == 0 || b <= a {
        return None;
    }
    let step = (at[b].0 - at[a].0) / n as f32;
    let tol = (0.04 * step.abs()).max(1.5);
    (0..=n)
        .map(|i| {
            let want = at[a].0 + step * i as f32;
            (a..=b).min_by(|&p, &q| (at[p].0 - want).abs().total_cmp(&(at[q].0 - want).abs())).filter(|&p| (at[p].0 - want).abs() <= tol)
        })
        .collect()
}

/// The lines of a log axis that are its `n` decades (indexes into `at`, the lines in the order the values grow): evenly
/// spaced from the outer lines (the frame's, an axis from decade to decade), or from the lines inside them; else the
/// thick ones; else where the spacing starts again (the gap after a decade, 1 to 2, is the widest; the one before it,
/// 9 to 10, the narrowest).
fn decade_lines(at: &[(f32, f32)], n: usize) -> Vec<usize> {
    let m = at.len();
    let gap = |i: usize| (at[i + 1].0 - at[i].0).abs();
    // a decade inside the axis has the widest gap after it (1 to 2) and a narrow one before (9 to 10)
    let decade = |i: usize| i == 0 || i == m - 1 || gap(i) > 1.2 * gap(i - 1);
    let even = even_lines(at, 0, m - 1, n - 1).or_else(|| (m > 3).then(|| even_lines(at, 1, m - 2, n - 1)).flatten());
    if let Some(d) = even.filter(|d| d.iter().all(|&i| decade(i))) {
        return d;
    }
    let thin = at.iter().map(|l| l.1).fold(f32::MAX, f32::min);
    let thick: Vec<usize> = (0..m).filter(|&i| at[i].1 >= 1.5 * thin && at[i].1 - thin >= 0.2).collect();
    if thick.len() == n {
        return thick;
    }
    let d: Vec<usize> = (0..m).filter(|&i| i == 0 || i == m - 1 || gap(i) > 1.4 * gap(i - 1)).collect();
    // decades are evenly spaced (the outer two may be part of one: an axis from 20 or to 500)
    let steps: Vec<f32> = d.windows(2).map(|w| (at[w[1]].0 - at[w[0]].0).abs()).collect();
    let inner = if steps.len() > 2 { &steps[1..steps.len() - 1] } else { &steps[..] };
    let mean = inner.iter().sum::<f32>() / inner.len().max(1) as f32;
    let even = inner.iter().all(|s| (s - mean).abs() <= 0.1 * mean) && steps.iter().all(|s| *s <= 1.1 * mean);
    if even { d } else { vec![] }
}

/// The ticks an axis gets from its grid `lines` (centre, thickness; left to right, or top to bottom when not
/// `vertical`) and `spec`, the values printed at them:
/// - a list (`-40,-5,25,85,125`): the smallest at the left (the bottom), one a line; with more lines (a minor grid, a
///   flat curve taken for a line) the values go on evenly spaced lines from the outer lines or the lines inside them
///   (the frame's lines are not ticks), and on a log axis on its decades;
/// - a range `LO..HI`: LO and HI at the outer lines (the frame); on a log axis the decades from LO to HI.
pub fn grid_ticks(lines: &[(f32, f32)], spec: &str, log: bool, vertical: bool) -> Result<Vec<Tick>, String> {
    let mut at: Vec<(f32, f32)> = lines.to_vec();
    at.sort_by(|a, b| a.0.total_cmp(&b.0));
    if !vertical {
        // the values grow upwards
        at.reverse();
    }
    let found = || at.iter().map(|l| format!("{:.1}{}", l.0, if l.1 > 0.9 { "*" } else { "" })).collect::<Vec<_>>().join(" ");
    let m = at.len();
    if m < 2 {
        return Err(format!("格子の線が {m} 本しか見つかりません ({})。枠の中の縦・横の線に値を置くので、格子の無い図には使えません", found()));
    }
    let values: Vec<f64> = match spec.split_once("..") {
        Some((lo, hi)) => {
            let (lo, hi) = (tick_value(lo).ok_or_else(|| format!("「{lo}」が数字として読めません"))?, tick_value(hi).ok_or_else(|| format!("「{hi}」が数字として読めません"))?);
            if !log {
                return Ok(vec![Tick { at: at[0].0, value: lo }, Tick { at: at[m - 1].0, value: hi }]);
            }
            let k = (hi / lo).log10();
            if let Some(t) = log_lines(&at, lo, hi, vertical).filter(|t| unevenness(t) >= 2.0 || (k - k.round()).abs() > 1e-6) {
                return Ok(t);
            }
            if lo <= 0.0 || k < 1.0 - 1e-9 || (k - k.round()).abs() > 1e-6 {
                return Err(format!("{spec}: 対数の範囲は桁から桁へ (10..1M のように 10 倍の何乗か離れた 2 つ) で書きます"));
            }
            (0..=k.round() as i32).map(|i| lo * 10f64.powi(i)).collect()
        }
        None => {
            let mut v = spec.split(',').filter(|s| !s.is_empty()).map(|s| tick_value(s.trim()).ok_or_else(|| format!("「{s}」が数字として読めません"))).collect::<Result<Vec<f64>, String>>()?;
            v.sort_by(|a, b| a.total_cmp(b));
            v
        }
    };
    let n = values.len();
    if n < 2 {
        return Err("値を 2 つ以上書いてください (-40,25,125 や 0..50)".into());
    }
    let picked: Vec<usize> = if m == n {
        (0..m).collect()
    } else if m == n + 2 {
        (1..m - 1).collect()
    } else if m < n {
        return Err(format!("値が {n} 個、格子の線が {m} 本です ({})。線より値が多いので、線 1 本に値 1 つ (端の枠の線を除く) で書いてください", found()));
    } else if log {
        let d = decade_lines(&at, n);
        if d.len() != n {
            return Err(format!("値 (桁) が {n} 個ですが、{m} 本の格子の線から桁の線が {} 本見つかりました ({})。両端の値 (枠の左右・上下の数字) を確かめてください", d.len(), found()));
        }
        d
    } else {
        even_lines(&at, 0, m - 1, n - 1)
            .or_else(|| (m > 3).then(|| even_lines(&at, 1, m - 2, n - 1)).flatten())
            .ok_or_else(|| format!("値が {n} 個ですが、{m} 本の格子の線に等間隔に並ぶ {n} 本が見つかりません ({})。数字の付いた線の値を全部、左 (下) から書いてください", found()))?
    };
    Ok(picked.into_iter().zip(values).map(|(i, value)| Tick { at: at[i].0, value }).collect())
}

/// The printed tick labels (value, position) moved onto the grid's `lines` (centre, thickness): a redrawn graph prints them up to
/// 0.13 of a decade beside their lines (onsemi), and an axis may end inside a decade (Fairchild's SS9018: 0.4 to 40 mA), where the
/// frame is no tick. Labels that all sit on a line (within a point) are taken as they are: a redrawn grid need not be exactly
/// logarithmic (S1MFL's capacitance: read by its decades, 4 pF at 4 V came out as 3.4). Otherwise, of the axes that put two of the labels on lines near them, the one with the most labels on lines and, on a log
/// axis, the most lines at 1 to 9 times a power of ten; of equals the one nearest the labels.
pub fn snap_ticks(labels: &[(f64, f32)], lines: &[(f32, f32)], log: bool) -> Result<Vec<Tick>, String> {
    let m = |v: f64| if log { v.log10() } else { v };
    let mut l: Vec<(f64, f64, f32)> = labels.iter().filter(|t| !log || t.0 > 0.0).map(|&(v, at)| (v, m(v), at)).collect();
    l.sort_by(|a, b| a.1.total_cmp(&b.1));
    l.dedup_by(|a, b| a.1 == b.1);
    let shown = || format!("数字 {} / 格子の線 {}", labels.iter().map(|t| format!("{}@{:.1}", t.0, t.1)).collect::<Vec<_>>().join(" "), lines.iter().map(|t| format!("{:.1}", t.0)).collect::<Vec<_>>().join(" "));
    if l.len() < 2 || lines.len() < 2 {
        return Err(format!("軸の数字か格子の線が足りません ({})", shown()));
    }
    let nearest = |at: f32| lines.iter().map(|q| q.0).min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())).unwrap_or(f32::MAX);
    let straight: Vec<Tick> = l.iter().map(|t| Tick { at: nearest(t.2), value: t.0 }).collect();
    if straight.iter().zip(&l).all(|(k, t)| (k.at - t.2).abs() <= 1.0) && straight.windows(2).all(|w| w[0].at != w[1].at) {
        return Ok(straight);
    }
    // a label's line is within a fifth of the way to the next label
    let step = l.windows(2).map(|w| (w[1].2 - w[0].2).abs()).fold(f32::MAX, f32::min);
    let near = |at: f32| lines.iter().map(|q| q.0).filter(move |q| (q - at).abs() <= 0.2 * step);
    const ON: f64 = 1.0;
    let mut best: Option<(i64, f64, f64, f64)> = None;
    for i in 0..l.len() {
        for j in i + 1..l.len() {
            for a in near(l[i].2) {
                for b in near(l[j].2) {
                    // points of the page for one unit of m(value)
                    let k = f64::from(b - a) / (l[j].1 - l[i].1);
                    if k == 0.0 || !k.is_finite() || (k > 0.0) != (l[j].2 > l[i].2) {
                        continue;
                    }
                    let at = |mv: f64| f64::from(a) + k * (mv - l[i].1);
                    let on = |p: f64| lines.iter().any(|q| (f64::from(q.0) - p).abs() <= ON);
                    if l.iter().any(|t| (at(t.1) - f64::from(t.2)).abs() > 0.2 * f64::from(step) + ON) {
                        continue;
                    }
                    let mut score = 3 * l.iter().filter(|t| on(at(t.1))).count() as i64;
                    if log {
                        score += lines
                            .iter()
                            .map(|q| {
                                let mv = l[i].1 + (f64::from(q.0) - f64::from(a)) / k;
                                let digit = 10f64.powf(mv - mv.floor()).round();
                                i64::from(((mv.floor() + digit.log10() - mv) * k).abs() <= ON)
                            })
                            .sum::<i64>();
                    }
                    let away: f64 = l.iter().map(|t| (at(t.1) - f64::from(t.2)).abs()).sum();
                    if best.is_none_or(|b| score > b.0 || score == b.0 && away < b.1) {
                        best = Some((score, away, k, f64::from(a) - k * l[i].1));
                    }
                }
            }
        }
    }
    let (_, _, k, c) = best.ok_or_else(|| format!("数字のそばに格子の線がありません ({})", shown()))?;
    let ticks: Vec<Tick> = l
        .iter()
        .filter_map(|t| {
            let p = c + k * t.1;
            lines.iter().map(|q| q.0).min_by(|a, b| (f64::from(*a) - p).abs().total_cmp(&(f64::from(*b) - p).abs())).filter(|q| (f64::from(*q) - p).abs() <= ON).map(|at| Tick { at, value: t.0 })
        })
        .collect();
    // two labels make a line of any two grid lines: most of the labels have to agree
    if ticks.len() * 2 < l.len() + 1 {
        return Err(format!("数字と格子の線が合いません。xgrid= / ygrid= に値を書くか、xt= / yt= で位置を指定してください ({})", shown()));
    }
    Ok(ticks)
}

/// An entry of a graph's legend: a short line of a curve's colour, and the name to its right.
#[derive(Clone, Debug, PartialEq)]
pub struct LegendEntry {
    pub name: String,
    pub colour: [u8; 3],
    /// The line and the name (page points), to leave out of the curves' crossings.
    pub rect: Rect,
    /// The line's length (points).
    pub line: f32,
}

/// A name as the OCR reads small digits, mended: "3.ov" and "I.0V" are "3.0V" and "1.0V" (o, O for 0 and I, l for 1 in a
/// word that is a number with them so).
fn ocr_digits(name: &str) -> String {
    name.split(' ')
        .map(|w| {
            let m: String = w.chars().map(|c| match c {
                'o' | 'O' => '0',
                'I' | 'l' | '|' => '1',
                c => c,
            }).collect();
            // the unit after the number stays as printed ("0V" from "ov": V)
            let digits = m.trim_end_matches(|c: char| c.is_alphabetic() || c == 'µ');
            let unit: String = w.chars().skip(digits.chars().count()).collect();
            let unit = if unit == "v" { "V".to_string() } else { unit };
            if !digits.is_empty() && digits != w && digits.chars().any(|c| c.is_ascii_digit()) && tick_value(digits).is_some() { format!("{digits}{unit}") } else { w.to_string() }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The words inside `frame` joined into phrases, one a line of text ("LOAD = 100µA").
fn phrases(words: &[Word], frame: Rect) -> Vec<(String, Rect)> {
    let mut w: Vec<&Word> = words
        .iter()
        .filter(|w| {
            let (cx, cy) = ((w.rect.x0 + w.rect.x1) / 2.0, (w.rect.y0 + w.rect.y1) / 2.0);
            cx > frame.x0 + 1.0 && cx < frame.x1 - 1.0 && cy > frame.y0 + 1.0 && cy < frame.y1 - 1.0
        })
        .collect();
    w.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
    let mut out: Vec<(String, Rect)> = vec![];
    for x in w {
        let (cy, h) = ((x.rect.y0 + x.rect.y1) / 2.0, x.rect.y1 - x.rect.y0);
        let next = out.iter_mut().find(|(_, r)| ((r.y0 + r.y1) / 2.0 - cy).abs() < 0.4 * h.max(2.0) && x.rect.x0 >= r.x1 - 1.0 && x.rect.x0 - r.x1 < 1.5 * h.max(2.0));
        match next {
            Some((t, r)) => {
                t.push(' ');
                t.push_str(&x.text);
                *r = Rect { x0: r.x0, y0: r.y0.min(x.rect.y0), x1: x.rect.x1, y1: r.y1.max(x.rect.y1) };
            }
            None => out.push((x.text.clone(), x.rect)),
        }
    }
    out
}

/// The legend inside the plot `frame`: each phrase of `words` (the text, and the words the OCR reads off the figure)
/// with a short line just to its left (6 to 40 points long, ending within 6 points of the text, paper at both of its
/// ends) gives an entry of that line's colour.
pub fn legend(img: &PageImage, px_per_pt: f32, words: &[Word], frame: Rect) -> Vec<LegendEntry> {
    let k = px_per_pt;
    let paper = |x: i64, y: i64| x < 0 || y < 0 || x as usize >= img.width || y as usize >= img.height || !not_paper(rgb(img, x, y));
    let mut out = vec![];
    for (name, r) in phrases(words, frame) {
        // the OCR reads the line into the name ("—1.6V"): the line then ends inside the word
        let lead = name.chars().take_while(|c| matches!(c, '-' | '—' | '–' | '_' | '.' | '…')).count();
        let name = ocr_digits(name.chars().skip(lead).collect::<String>().trim());
        if name.is_empty() {
            continue;
        }
        let (cy, h) = (((r.y0 + r.y1) / 2.0 * k) as i64, ((r.y1 - r.y0) * k * 0.35) as i64);
        // each row through the middle of the text: the first ink to the left, and the run of ink it starts
        let mut best: Option<(i64, i64, i64)> = None;
        for y in cy - h..=cy + h {
            let mut start = (r.x0 * k) as i64 - 1;
            if lead > 0 {
                // from inside the word: on along the line to its right end
                start += 1;
                while !paper(start + 1, y) && start - ((r.x0 * k) as i64) < (41.0 * k) as i64 {
                    start += 1;
                }
            }
            let Some(end) = (0..(6.0 * k) as i64).map(|d| start - d).find(|&x| !paper(x, y)) else { continue };
            let mut x = end;
            while x > 0 && !paper(x - 1, y) && end - x < (41.0 * k) as i64 {
                x -= 1;
            }
            let len = end - x;
            if (len as f32) < 6.0 * k || (len as f32) > 40.0 * k {
                continue;
            }
            if best.is_none_or(|b| len > b.2 - b.1) {
                best = Some((y, x, end));
            }
        }
        let Some((y, x0, x1)) = best else { continue };
        // the colour of the line's core: the middle half of the run, on the row and the rows next to it, the darkest
        let mid: Vec<[i32; 3]> = (x0 + (x1 - x0) / 4..x1 - (x1 - x0) / 4).flat_map(|x| (-1..=1).map(move |d| (x, y + d))).filter(|&(x, y)| !paper(x, y)).map(|(x, y)| rgb(img, x, y)).collect();
        let Some(&c) = mid.iter().min_by_key(|c| lum(**c) - chroma(**c)) else { continue };
        // the core's colour taken over the pixels near it (anti-aliased edges left out)
        let near: Vec<&[i32; 3]> = mid.iter().filter(|p| (0..3).map(|i| (p[i] - c[i]).abs()).sum::<i32>() < 60).collect();
        let avg = |i: usize| (near.iter().map(|p| p[i]).sum::<i32>() / near.len() as i32) as u8;
        out.push(LegendEntry { name, colour: [avg(0), avg(1), avg(2)], rect: Rect { x0: x0 as f32 / k, y0: r.y0, x1: r.x1, y1: r.y1 }, line: (x1 - x0) as f32 / k });
    }
    // a legend's lines start at one x and are one length: an entry alone in that (a curve passing left of a word, or
    // grid lines the OCR read as "111") is left out, when there are others
    let line = |e: &LegendEntry| (e.rect.x0, e.line);
    let kept: Vec<LegendEntry> = out
        .iter()
        .filter(|e| out.len() < 2 || out.iter().any(|o| !std::ptr::eq(*e, o) && (line(o).0 - line(e).0).abs() <= 3.0 && (line(o).1 - line(e).1).abs() <= 3.0))
        .cloned()
        .collect();
    let mut out = kept;
    out.sort_by(|a, b| a.rect.y0.total_cmp(&b.rect.y0));
    out
}

/// Where each legend entry's curve crosses the vertical line at page x, between y0 and y1 (page y, top first): the
/// crossings of its colour ([`crate::graph::Colour::Near`]) whose colour is nearer to it than to any other entry's (two
/// pale curves 50 apart each keep their own; entries of one colour share their crossings). `skip` as for
/// [`crate::graph::curve_crossings`].
pub fn legend_crossings(img: &PageImage, px_per_pt: f32, x: f32, y0: f32, y1: f32, skip: &[Rect], entries: &[LegendEntry]) -> Vec<Vec<f32>> {
    // the pixel at the crossing's centre (the curve's core; a darker curve beside it is not looked at)
    (0..entries.len())
        .map(|i| {
            crate::graph::curve_crossings_of(img, px_per_pt, x, y0, y1, skip, crate::graph::Colour::Near(entries[i].colour))
                .into_iter()
                .filter(|&y| legend_crossings_keep(img, px_per_pt, x, y, entries, i))
                .collect()
        })
        .collect()
}

/// The curve of legend entry `i` across the plot `frame`: its crossing ([`legend_crossings`]) every half point from left
/// to right, the one nearest to the last taken where there are several (page points). Empty when it is nowhere.
pub fn legend_curve(img: &PageImage, px_per_pt: f32, frame: Rect, skip: &[Rect], entries: &[LegendEntry], i: usize) -> Vec<(f32, f32)> {
    let mut path: Vec<(f32, f32)> = vec![];
    let one = std::slice::from_ref(&entries[i]);
    let mut x = frame.x0 + 1.0;
    while x < frame.x1 - 1.0 {
        // the crossings of this colour, kept where no other entry's colour is nearer
        let ys = legend_crossings(img, px_per_pt, x, frame.y0 + 0.5, frame.y1 - 0.5, skip, one).remove(0);
        let ys: Vec<f32> = ys.into_iter().filter(|&y| legend_crossings_keep(img, px_per_pt, x, y, entries, i)).collect();
        let pick = match path.last() {
            Some(&(_, last)) => ys.into_iter().min_by(|a, b| (a - last).abs().total_cmp(&(b - last).abs())),
            None => ys.into_iter().next(),
        };
        if let Some(y) = pick {
            path.push((x, y));
        }
        x += 0.5;
    }
    path
}

/// The crossing at (x, y) belongs to entry `i`: its centre pixel's colour is no farther from it than from any other entry.
fn legend_crossings_keep(img: &PageImage, px_per_pt: f32, x: f32, y: f32, entries: &[LegendEntry], i: usize) -> bool {
    let dist = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).sum::<i32>();
    let c = rgb(img, (x * px_per_pt).round() as i64, (y * px_per_pt).round() as i64).map(|v| v as u8);
    let mine = dist(c, entries[i].colour);
    entries.iter().all(|o| dist(c, o.colour) + 15 >= mine)
}

#[cfg(test)]
mod tests {

    /// MBR20100CT's forward graph: 0.4 to 50 A, its top part shorter than a logarithm has it.
    #[test]
    fn an_unevenly_drawn_log_axis_takes_each_value_at_its_line() {
        let ys = [60.0, 66.0, 73.0, 82.1, 91.6, 103.4, 106.1, 109.8, 114.1, 119.4, 124.9, 132.5, 141.2, 154.0, 163.4, 175.5, 178.4, 182.1, 186.8, 192.2, 197.8, 204.1];
        let lines: Vec<(f32, f32)> = ys.iter().map(|y| (*y, 0.5)).collect();
        let t = grid_ticks(&lines, "0.4..50", true, false).unwrap();
        assert!(unevenness(&t) > 4.0);
        let axis = crate::graph::Axis { log: true, ticks: t };
        assert!((axis.value(103.4).unwrap() / 10.0 - 1.0).abs() < 1e-3 && (axis.value(175.5).unwrap() - 1.0).abs() < 1e-3);
        // a line missing: no guess
        assert!(log_lines(&lines[1..], 0.4, 50.0, false).is_none());
    }

    /// A plot 370 points high in an area that reaches 230 above its caption: the area grows to the whole frame.
    #[test]
    fn an_area_that_cuts_a_tall_plot_grows_to_it() {
        let (w, h) = (300usize, 520usize);
        let mut img = PageImage { width: w, height: h, rgba: vec![255; w * h * 4] };
        let mut dot = |x: usize, y: usize| img.rgba[(y * w + x) * 4..(y * w + x) * 4 + 3].fill(0);
        for i in 0..=10 {
            (60..=260).for_each(|x| dot(x, 80 + 37 * i));
        }
        for x in [60, 110, 160, 210, 260] {
            (80..=450).for_each(|y| dot(x, y));
        }
        let area = Rect { x0: 20.0, y0: 235.0, x1: 290.0, y1: 470.0 };
        assert!(plot_frame(&img, 1.0, area).unwrap().y0 > 235.0, "cut at a line of the grid");
        let whole = uncut_area(&img, 1.0, area).unwrap();
        let f = plot_frame(&img, 1.0, whole).unwrap();
        assert!((f.y0 - 80.0).abs() < 2.0 && (f.y1 - 450.0).abs() < 2.0, "{f:?}");
        assert!(uncut_area(&img, 1.0, whole).is_none());
    }

    #[test]
    fn a_figure_number_is_read_with_or_without_a_space() {
        assert_eq!(figure_number("Figure 33. Gain").as_deref(), Some("33"));
        assert_eq!(figure_number("Fig. 5a: Gain").as_deref(), Some("5a"));
        assert_eq!(figure_number("Fig.4 DC current gain vs. output current").as_deref(), Some("4"));
        assert_eq!(figure_number("Features"), None);
    }

    use super::*;

    fn paper(w: usize, h: usize) -> PageImage {
        PageImage { width: w, height: h, rgba: vec![255; w * h * 4] }
    }

    fn paint(img: &mut PageImage, x0: usize, y0: usize, x1: usize, y1: usize, c: [u8; 3]) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                let i = (y * img.width + x) * 4;
                img.rgba[i..i + 3].copy_from_slice(&c);
            }
        }
    }

    /// Two graphs one below the other whose lines end at the same places: the area of the lower one takes in the bottom line of the
    /// upper one, and the frame is still the lower one's; the page has both, though labels break the lower one's bottom line.
    #[test]
    fn a_graph_under_another_of_the_same_width_has_its_own_frame() {
        let mut img = paper(400, 260);
        for (top, bottom) in [(20, 100), (140, 220)] {
            for x in (100..=250).step_by(30) {
                paint(&mut img, x, top, x, bottom, [0, 0, 0]);
            }
            for y in (top..=bottom).step_by(20) {
                paint(&mut img, 100, y, 250, y, [0, 0, 0]);
            }
        }
        let f = plot_frame(&img, 1.0, Rect { x0: 60.0, y0: 95.0, x1: 300.0, y1: 240.0 }).unwrap();
        assert!((f.y0 - 140.0).abs() < 1.0 && (f.y1 - 220.0).abs() < 1.0, "{f:?}");
        paint(&mut img, 130, 220, 200, 220, [255, 255, 255]);
        let all = page_frames(&img, 1.0, Rect { x0: 0.0, y0: 0.0, x1: 400.0, y1: 260.0 });
        assert_eq!(all.len(), 2, "{all:?}");
        assert!((all[1].y1 - 220.0).abs() < 1.0 && (all[0].y1 - 100.0).abs() < 1.0, "{all:?}");
    }

    #[test]
    fn the_frame_and_its_grid_are_found_and_given_the_values_in_order() {
        // 1 pixel a point: a frame 20..220 x 10..110, vertical grid lines every 40, horizontal every 20
        let mut img = paper(260, 140);
        for x in (20..=220).step_by(40) {
            paint(&mut img, x, 10, x, 110, [0, 0, 0]);
        }
        for y in (10..=110).step_by(20) {
            paint(&mut img, 20, y, 220, y, [0, 0, 0]);
        }
        // a heading's rule above, shorter
        paint(&mut img, 0, 2, 120, 2, [0, 0, 0]);
        let f = plot_frame(&img, 1.0, Rect { x0: 0.0, y0: 0.0, x1: 260.0, y1: 140.0 }).unwrap();
        assert!((f.x0 - 20.0).abs() < 1.0 && (f.x1 - 220.0).abs() < 1.0 && (f.y0 - 10.0).abs() < 1.0 && (f.y1 - 110.0).abs() < 1.0, "{f:?}");
        let v = frame_lines(&img, 1.0, f, true);
        assert_eq!(v.len(), 6, "{v:?}");
        // uneven values at even steps (a temperature axis), and two more lines than values: the frame's
        let t = grid_ticks(&v, "-40,-5,25,85", false, true).unwrap();
        assert_eq!(t.iter().map(|t| (t.at.round(), t.value)).collect::<Vec<_>>(), vec![(60.0, -40.0), (100.0, -5.0), (140.0, 25.0), (180.0, 85.0)]);
        // a range over the horizontal lines: the smallest at the bottom
        let h = frame_lines(&img, 1.0, f, false);
        let t = grid_ticks(&h, "0..50", false, false).unwrap();
        assert_eq!(t.iter().map(|t| (t.at.round(), t.value)).collect::<Vec<_>>(), vec![(110.0, 0.0), (10.0, 50.0)]);
        // every other line (fewer values than lines), and a flat curve taken for a line passed over
        let mut h2 = h.clone();
        h2.push((73.0, 1.0));
        let t = grid_ticks(&h2, "0,10,20,30,40,50", false, false).unwrap();
        assert_eq!(t.iter().map(|t| t.at.round()).collect::<Vec<_>>(), vec![110.0, 90.0, 70.0, 50.0, 30.0, 10.0]);
        assert!(grid_ticks(&h, "1,2,3,4,5,6,7", false, false).unwrap_err().contains("6 本"));
    }

    #[test]
    fn a_log_axis_takes_its_decades_from_the_spacing_of_its_minor_lines() {
        // three decades, 100 points each, with the lines at 2 .. 9 between
        let mut lines = vec![];
        for d in 0..3 {
            for m in 1..10 {
                lines.push((10.0 + 100.0 * (d as f32 + (m as f32).log10()), 0.3));
            }
        }
        lines.push((310.0, 0.3));
        // a flat curve taken for a line
        lines.push((175.0, 1.0));
        let t = grid_ticks(&lines, "10..10k", true, true).unwrap();
        assert_eq!(t.iter().map(|t| (t.at.round(), t.value)).collect::<Vec<_>>(), vec![(10.0, 10.0), (110.0, 100.0), (210.0, 1000.0), (310.0, 10000.0)]);
        let wrong = grid_ticks(&lines, "10..100k", true, true);
        assert!(wrong.is_err(), "{wrong:?}");
    }

    #[test]
    fn a_legend_line_names_the_text_to_its_right() {
        let mut img = paper(200, 100);
        paint(&mut img, 10, 10, 190, 10, [0, 0, 0]);
        paint(&mut img, 10, 90, 190, 90, [0, 0, 0]);
        // two entries: a blue line and a red one, 20 points long, 3 points left of their names
        paint(&mut img, 30, 29, 50, 30, [20, 20, 200]);
        paint(&mut img, 30, 49, 50, 50, [200, 20, 20]);
        let words: Vec<Word> = [("3.3V", 30.0), ("5V", 50.0)].iter().map(|&(t, y)| Word::plain(t, Rect { x0: 53.0, y0: y - 3.0, x1: 70.0, y1: y + 3.0 })).collect();
        let l = legend(&img, 1.0, &words, Rect { x0: 10.0, y0: 10.0, x1: 190.0, y1: 90.0 });
        assert_eq!(l.iter().map(|e| (e.name.as_str(), e.colour)).collect::<Vec<_>>(), vec![("3.3V", [20, 20, 200]), ("5V", [200, 20, 20])]);
        // the OCR's reading of small digits, and a name with the line read into it
        assert_eq!(ocr_digits("3.ov"), "3.0V");
        assert_eq!(ocr_digits("I.0V"), "1.0V");
        assert_eq!(ocr_digits("LOAD = IOOmA"), "LOAD = 100mA");
        let w = vec![Word::plain("—1.6V", Rect { x0: 40.0, y0: 27.0, x1: 70.0, y1: 33.0 })];
        let l = legend(&img, 1.0, &w, Rect { x0: 10.0, y0: 10.0, x1: 190.0, y1: 90.0 });
        assert_eq!(l.iter().map(|e| (e.name.as_str(), e.colour)).collect::<Vec<_>>(), vec![("1.6V", [20, 20, 200])]);
    }
}

/// On real data sheets (the ADP7142's in `microohm-meter/`, on the author's PC; skipped elsewhere): graphs whose numbers
/// are all pictures read from the figure's number and the values printed at the grid.
#[cfg(test)]
mod real_pdf {
    use super::*;
    use crate::graph::{Axis, Graph};

    fn adp7142() -> Option<crate::Datasheet> {
        crate::Datasheet::open_file(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/adp7142.pdf")).ok()
    }

    #[test]
    fn a_log_log_noise_graph_reads_from_its_figure_number_and_its_decades() {
        let Some(ds) = adp7142() else { return };
        let figs = ds.figures();
        let f = figure(&figs, "33").expect("Figure 33");
        let img = ds.render(f.page, 4.0).unwrap();
        let k = img.width as f32 / ds.page_size(f.page).unwrap().0;
        let frame = plot_frame(&img, k, f.area).expect("the frame");
        let x = Axis { log: true, ticks: grid_ticks(&frame_lines(&img, k, frame, true), "1..10M", true, true).unwrap() };
        let y = Axis { log: true, ticks: grid_ticks(&frame_lines(&img, k, frame, false), "1..10k", true, false).unwrap() };
        let g = Graph { page: f.page, x, y, points: vec![] };
        // the readings by hand in ADP7142.family.fit.json (nV/√Hz)
        for (hz, want) in [(100.0, 232.0), (10e3, 36.0), (1e6, 5.2)] {
            let got = g.curve_values(&img, k, hz, frame.y0, frame.y1, &[]);
            assert!(got.len() == 1 && (got[0] / want - 1.0).abs() < 0.05, "{hz} Hz: {got:?}");
        }
    }

    #[test]
    fn a_temperature_axis_with_uneven_values_and_a_legend_names_each_curve() {
        let Some(ds) = adp7142() else { return };
        let figs = ds.figures();
        let f = figure(&figs, "6").expect("Figure 6");
        let img = ds.render(f.page, 4.0).unwrap();
        let k = img.width as f32 / ds.page_size(f.page).unwrap().0;
        let frame = plot_frame(&img, k, f.area).expect("the frame");
        // -40, -5, 25, 85, 125 at even steps, the frame's lines outside them
        let t = grid_ticks(&frame_lines(&img, k, frame, true), "-40,-5,25,85,125", false, true).unwrap();
        let steps: Vec<f32> = t.windows(2).map(|w| w[1].at - w[0].at).collect();
        assert!(t[0].at > frame.x0 + 5.0 && steps.iter().all(|s| (s - steps[0]).abs() < 1.0), "{t:?}");
        if crate::ocr::max_side().is_none() {
            return;
        }
        let words = ds.drawn_words_at(f.page, frame, 4.0);
        let l = legend(&img, k, &words, frame);
        assert_eq!(l.len(), 6, "{l:?}");
        let i = l.iter().position(|e| e.name.ends_with("200mA") && e.colour[0] > 100 && e.colour[2] < 40).unwrap_or_else(|| panic!("{l:?}"));
        // that curve followed across: from −40 to 125 °C, 5.005 V at 25 °C (the figure: its top, near 5.0055)
        let skip: Vec<Rect> = words.iter().map(|w| w.rect).chain(l.iter().map(|e| e.rect)).collect();
        let path = legend_curve(&img, k, frame, &skip, &l, i);
        let x = Axis { log: false, ticks: t };
        let y = Axis { log: false, ticks: grid_ticks(&frame_lines(&img, k, frame, false), "4.95..5.05", false, false).unwrap() };
        let (first, last) = (x.value(path[0].0).unwrap(), x.value(path[path.len() - 1].0).unwrap());
        assert!(first < -35.0 && last > 120.0, "{first} .. {last}");
        let at25 = path.iter().min_by(|a, b| (x.value(a.0).unwrap() - 25.0).abs().total_cmp(&(x.value(b.0).unwrap() - 25.0).abs())).unwrap();
        let v = y.value(at25.1).unwrap();
        assert!((v - 5.005).abs() < 0.0015, "{v}");
    }

    /// Labels beside their lines, an axis that ends inside a decade, and a redrawn grid that is not exactly logarithmic.
    #[test]
    fn printed_labels_are_moved_onto_the_grid() {
        let at = |t: &[Tick]| t.iter().map(|k| (k.value, k.at)).collect::<Vec<_>>();
        // SS9018's hFE: 0.4 to 40 mA, only the decades drawn; the frame is no tick
        let t = snap_ticks(&[(1.0, 374.0), (10.0, 447.5)], &[(346.2, 0.5), (375.5, 0.5), (449.1, 0.5), (493.5, 0.5)], true).unwrap();
        assert_eq!(at(&t), [(1.0, 375.5), (10.0, 449.1)]);
        // a full log grid whose labels are printed a tenth of a decade off: the line of 1 is the one its minor lines start from
        let line = |v: f64| (100.0 + 60.0 * v.log10()) as f32;
        let grid: Vec<(f32, f32)> = (0..3).flat_map(|d| (1..10).map(move |m| m as f64 * 10f64.powi(d))).chain([1000.0]).map(|v| (line(v), 0.5)).collect();
        let t = snap_ticks(&[(1.0, line(1.0) + 5.0), (10.0, line(10.0) + 6.0), (100.0, line(100.0) + 6.0), (1000.0, line(1000.0) + 5.0)], &grid, true).unwrap();
        assert_eq!(at(&t), [(1.0, line(1.0)), (10.0, line(10.0)), (100.0, line(100.0)), (1000.0, line(1000.0))]);
        // S1MFL's capacitance: every label on a line, the decades of different widths
        let t = snap_ticks(&[(1.0, 431.4), (2.0, 418.7), (5.0, 388.9), (10.0, 366.7)], &[(366.8, 0.5), (370.1, 0.5), (388.9, 0.5), (396.1, 0.5), (405.2, 0.5), (418.1, 0.5), (431.0, 1.2)], true).unwrap();
        assert_eq!(at(&t), [(1.0, 431.0), (2.0, 418.1), (5.0, 388.9), (10.0, 366.8)]);
        // numbers of another graph
        assert!(snap_ticks(&[(1.0, 10.0), (10.0, 20.0)], &grid, true).is_err());
    }
}
