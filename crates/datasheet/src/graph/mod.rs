//! Reading points off a graph drawn on a page (M10, step 2): each axis is set by ticks (a position on the page and
//! the value printed there), and a point's value comes from the two ticks nearest to it, linearly or on a log scale.
//! With more than two ticks the scale is piecewise, so a graph whose grid lines are not an exact log axis (the
//! 2N3906's Figure 15) is read right by giving every labelled tick. GUI-independent; the window is
//! `app/src/part_form/graph_reader.rs`.
//!
//! The files: the axes and ticks here, `ink` (which pixels are a curve's, stroke widths), `crossings` (curves across a
//! column), `trace` (one click), `between` (both ends given), `fit` (smooth curves on the ink), `vector` (the PDF's own
//! lines).

mod between;
mod crossings;
mod fit;
mod ink;
mod trace;
mod vector;
#[cfg(test)]
mod real_pdf;
#[cfg(test)]
mod tests;

pub use between::*;
pub use crossings::*;
pub use fit::*;
pub use ink::*;
pub use trace::*;
pub use vector::*;

/// A position along an axis (page points: x for the horizontal axis, y for the vertical) and the value there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    pub at: f32,
    pub value: f64,
}

/// One axis of a graph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Axis {
    pub log: bool,
    pub ticks: Vec<Tick>,
}

impl Axis {
    /// Why the axis cannot be used yet, in words for the person setting it (None: ready).
    pub fn problem(&self) -> Option<String> {
        let t = self.sorted();
        if t.len() < 2 {
            return Some("目盛りを 2 つ以上入れてください (離れた 2 つの数字。対数の軸は 10 倍ずつ離れたもの)".into());
        }
        if t.windows(2).any(|w| (w[1].at - w[0].at).abs() < 2.0) {
            return Some("同じ位置に目盛りが 2 つあります。どちらかを消してください".into());
        }
        if self.log && t.iter().any(|k| k.value <= 0.0) {
            return Some("対数の軸に 0 以下の値があります。対数の軸か、目盛りの値を確かめてください".into());
        }
        let up = t[1].value > t[0].value;
        if t.windows(2).any(|w| (w[1].value > w[0].value) != up || w[1].value == w[0].value) {
            return Some("目盛りの値が、位置の順に増えて (または減って) いません。値の入れ違いを確かめてください".into());
        }
        None
    }

    fn sorted(&self) -> Vec<Tick> {
        let mut t = self.ticks.clone();
        t.sort_by(|a, b| a.at.total_cmp(&b.at));
        t
    }

    /// The value at position `at`: between the two nearest ticks (outside them, the end pair is extended).
    pub fn value(&self, at: f32) -> Option<f64> {
        if self.problem().is_some() {
            return None;
        }
        let t = self.sorted();
        let i = t.windows(2).position(|w| at <= w[1].at).unwrap_or(t.len() - 2).min(t.len() - 2);
        let (a, b) = (t[i], t[i + 1]);
        let f = (at - a.at) as f64 / (b.at - a.at) as f64;
        Some(if self.log { 10f64.powf(a.value.log10() + f * (b.value.log10() - a.value.log10())) } else { a.value + f * (b.value - a.value) })
    }

    /// The position of `value` (the inverse of [`Axis::value`]), to draw the grid the ticks make.
    pub fn position(&self, value: f64) -> Option<f32> {
        if self.problem().is_some() || (self.log && value <= 0.0) {
            return None;
        }
        let t = self.sorted();
        let m = |v: f64| if self.log { v.log10() } else { v };
        let up = t[1].value > t[0].value;
        let i = t.windows(2).position(|w| if up { value <= w[1].value } else { value >= w[1].value }).unwrap_or(t.len() - 2);
        let (a, b) = (t[i], t[i + 1]);
        let f = (m(value) - m(a.value)) / (m(b.value) - m(a.value));
        Some(a.at + (f as f32) * (b.at - a.at))
    }
}

impl Axis {
    /// The ticks off the line the others make (their values): with three ticks or more on an axis that is evenly linear or
    /// logarithmic, one whose position is 3 points (and 3 % of the axis) or more from where the others put its value. A
    /// label taken for the wrong tick (a number of the graph beside it, a "0" of the other axis) shows here. Empty when
    /// the ticks are not even among themselves either (1, 2, 5, 10 placed evenly: nothing to judge by).
    pub fn misplaced(&self) -> Vec<f64> {
        let t = self.sorted();
        if t.len() < 3 || self.problem().is_some() {
            return vec![];
        }
        let m = |v: f64| if self.log { v.log10() } else { v };
        let span = (t[t.len() - 1].at - t[0].at).abs() as f64;
        // the line at = a + b·m(value) through the ticks but `skip`, and how far its own ticks are from it
        let fit = |skip: usize| {
            let pts: Vec<(f64, f64)> = t.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, k)| (m(k.value), k.at as f64)).collect();
            let n = pts.len() as f64;
            let (sx, sy) = pts.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
            let (mx, my) = (sx / n, sy / n);
            let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
            let b = if sxx > 0.0 { pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / sxx } else { 0.0 };
            let a = my - b * mx;
            let worst = pts.iter().map(|p| (a + b * p.0 - p.1).abs()).fold(0.0, f64::max);
            (a, b, worst)
        };
        let mut out = vec![];
        for (i, k) in t.iter().enumerate() {
            // (with three ticks, the other two always make a line: the third is judged only against the spacing of more)
            if t.len() < 4 && i != 0 && i != t.len() - 1 {
                continue;
            }
            let (a, b, worst) = fit(i);
            let off = (a + b * m(k.value) - k.at as f64).abs();
            if worst <= 1.0 + 0.01 * span && off >= 3.0f64.max(0.03 * span) {
                out.push(k.value);
            }
        }
        out
    }

    /// The ticks that sit on none of the grid's lines (`lines`, from [`grid_lines`]: centres in page points), with how far
    /// the nearest line is: more than 2 points. A graph's labels are printed on its grid lines, so a label off them is
    /// another number, or the tick was clicked beside it. Empty without a grid (fewer than three lines); a tick outside
    /// the lines found (the frame's edge, when the frame was not found as a line) is not judged.
    pub fn off_grid(&self, lines: &[(f32, f32)]) -> Vec<(f64, f32)> {
        if lines.len() < 3 {
            return vec![];
        }
        let (lo, hi) = lines.iter().fold((f32::MAX, f32::MIN), |m, l| (m.0.min(l.0), m.1.max(l.0)));
        self.ticks.iter().filter(|k| k.at >= lo - 2.0 && k.at <= hi + 2.0).filter_map(|k| {
            let d = lines.iter().map(|l| (l.0 - k.at).abs()).fold(f32::MAX, f32::min);
            (d > 2.0).then_some((k.value, d))
        }).collect()
    }
}

/// Moving a read curve onto a value of the table: a figure that draws only the max curve (BT136's on-state voltage) set
/// to the table's typ. `across`: move it sideways so that at the vertical value `at` it is at the horizontal value `to`
/// (VT typ at IT); else up or down, so that at the horizontal value `at` it is at the vertical value `to`. `times`:
/// multiply instead of adding the difference (a gain, a capacitance).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shift {
    pub across: bool,
    pub at: f64,
    pub to: f64,
    pub times: bool,
}

/// The curve's value at `at` along one coordinate (`by` 0: the horizontal, 1: the vertical) read off the other, between
/// its two nearest points; on a log scale when all the points of `by` are positive and span more than a decade.
fn value_on(points: &[(f64, f64)], by: usize, at: f64) -> Result<f64, String> {
    let get = |p: &(f64, f64), i: usize| if i == 0 { p.0 } else { p.1 };
    let mut p: Vec<(f64, f64)> = points.to_vec();
    p.sort_by(|a, b| get(a, by).total_cmp(&get(b, by)));
    let (lo, hi) = (p.first().map(|q| get(q, by)), p.last().map(|q| get(q, by)));
    let (Some(lo), Some(hi)) = (lo, hi) else { return Err("曲線の点がありません".into()) };
    if p.len() < 2 || at < lo || at > hi {
        return Err(format!("{} が曲線の範囲 ({}〜{}) の外です。曲線のある所の値を入れてください", short(at), short(lo), short(hi)));
    }
    let log = lo > 0.0 && hi / lo > 10.0;
    let m = |v: f64| if log { v.ln() } else { v };
    let w = p.windows(2).find(|w| get(&w[1], by) >= at).unwrap_or(&p[p.len() - 2..]);
    let (a, b) = (m(get(&w[0], by)), m(get(&w[1], by)));
    let f = if b > a { (m(at) - a) / (b - a) } else { 0.0 };
    let o = 1 - by;
    Ok(get(&w[0], o) + f * (get(&w[1], o) - get(&w[0], o)))
}

/// A number for a message: 4 significant digits, no trailing zeros.
fn short(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let digits = (3 - v.abs().log10().floor() as i32).clamp(0, 12) as usize;
    let t = format!("{v:.digits$}");
    if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t }
}

/// The points moved by `s` ([`Shift`]), or why they cannot be.
pub fn shifted(points: &[(f64, f64)], s: Shift) -> Result<Vec<(f64, f64)>, String> {
    let (by, moved) = if s.across { (1, 0) } else { (0, 1) };
    let now = value_on(points, by, s.at)?;
    if s.times && now == 0.0 {
        return Err("曲線の値が 0 の所では掛け算で寄せられません".into());
    }
    let f = |v: f64| if s.times { v * s.to / now } else { v + s.to - now };
    Ok(points.iter().map(|&(x, y)| if moved == 0 { (f(x), y) } else { (x, f(y)) }).collect())
}

/// A graph on one page: its two axes and the points picked on it (page points).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    pub page: usize,
    pub x: Axis,
    pub y: Axis,
    pub points: Vec<(f32, f32)>,
}

impl Graph {
    /// The value of a page position, when both axes are set.
    pub fn value_at(&self, x: f32, y: f32) -> Option<(f64, f64)> {
        Some((self.x.value(x)?, self.y.value(y)?))
    }

    /// The picked points as values, in the order of the horizontal axis's value.
    pub fn values(&self) -> Option<Vec<(f64, f64)>> {
        let mut v: Vec<(f64, f64)> = self.points.iter().map(|&(x, y)| self.value_at(x, y)).collect::<Option<_>>()?;
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(v)
    }
}

/// The value of a tick label as printed ("10", "0.1", "1.0E-3", "10m", "1µ", "100k"): a number with an optional
/// SI prefix. None for anything else (a unit, a word).
pub fn tick_value(text: &str) -> Option<f64> {
    let t = text.trim().replace('\u{2212}', "-").replace(',', "");
    if t.is_empty() {
        return None;
    }
    if let Ok(v) = t.parse::<f64>() {
        return Some(v);
    }
    let (num, last) = t.split_at(t.len() - t.chars().last()?.len_utf8());
    let k = match last {
        "p" => 1e-12,
        "n" => 1e-9,
        "u" | "µ" | "μ" => 1e-6,
        "m" => 1e-3,
        "k" | "K" => 1e3,
        "M" => 1e6,
        "G" => 1e9,
        _ => return None,
    };
    num.parse::<f64>().ok().map(|v| v * k)
}

/// The straight lines that run across a box (page points x0, y0, x1, y1) on the page's picture: the grid and the frame
/// of a graph, for placing its axes when the tick labels are not text (pictures of numbers). `vertical` picks the
/// lines running up and down (their x) or across (their y). Each is (centre, thickness) in points; a line is a run of
/// pixel columns (rows) that are dark (black or grey) over 70 % of the box. The thick ones are usually the decades.
pub fn grid_lines(img: &crate::PageImage, px_per_pt: f32, b: crate::Rect, vertical: bool) -> Vec<(f32, f32)> {
    grid_lines_filled(img, px_per_pt, b, vertical, 0.7)
}

/// [`grid_lines`] with the share of the box a line must be dark over (`fill`, 0.7 there): 0.5 keeps the lines a legend
/// box hides part of.
pub fn grid_lines_filled(img: &crate::PageImage, px_per_pt: f32, b: crate::Rect, vertical: bool, fill: f32) -> Vec<(f32, f32)> {
    let dark = |x: i64, y: i64| {
        if x < 0 || y < 0 || x as usize >= img.width || y as usize >= img.height {
            return false;
        }
        let i = (y as usize * img.width + x as usize) * 4;
        (299 * img.rgba[i] as i32 + 587 * img.rgba[i + 1] as i32 + 114 * img.rgba[i + 2] as i32) / 1000 < 180
    };
    let k = px_per_pt;
    let (a0, a1, c0, c1) = if vertical { (b.x0, b.x1, b.y0, b.y1) } else { (b.y0, b.y1, b.x0, b.x1) };
    let (a0, a1, c0, c1) = ((a0 * k) as i64, (a1 * k) as i64, (c0 * k) as i64, (c1 * k) as i64);
    let full = |a: i64| {
        let n = (c0..=c1).filter(|&c| if vertical { dark(a, c) } else { dark(c, a) }).count() as i64;
        n as f32 >= (c1 - c0 + 1) as f32 * fill
    };
    let mut out = vec![];
    let mut run: Option<i64> = None;
    for a in a0..=a1 + 1 {
        match (full(a) && a <= a1, run) {
            (true, None) => run = Some(a),
            (false, Some(s)) => {
                out.push(((s + a - 1) as f32 / 2.0 / k, (a - s) as f32 / k));
                run = None;
            }
            _ => {}
        }
    }
    out
}

/// Every number printed on a page as (text, centre x, centre y), one per label (several labels read as one word are
/// split): the candidates for a graph's tick labels.
pub fn number_labels(words: &[crate::Word]) -> Vec<(String, f32, f32)> {
    let mut out: Vec<(String, f32, f32)> = vec![];
    for w in words {
        let y = (w.rect.y0 + w.rect.y1) / 2.0;
        let mut x = w.rect.x0;
        while x <= w.rect.x1 {
            if let Some((t, x0, x1)) = w.token_span_at(x)
                && tick_value(t).is_some()
                && !out.iter().any(|(s, a, b)| s == t && (*a - (x0 + x1) / 2.0).abs() < 0.1 && (*b - y).abs() < 0.1)
            {
                out.push((t.to_string(), (x0 + x1) / 2.0, y));
            }
            x += 0.5;
        }
    }
    out
}
