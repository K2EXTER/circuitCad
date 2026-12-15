//! Reading points off a graph drawn on a page (M10, step 2): each axis is set by ticks (a position on the page and
//! the value printed there), and a point's value comes from the two ticks nearest to it, linearly or on a log scale.
//! With more than two ticks the scale is piecewise, so a graph whose grid lines are not an exact log axis (the
//! 2N3906's Figure 15) is read right by giving every labelled tick. GUI-independent; the window is
//! `app/src/part_form/graph_reader.rs`.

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

/// Is the pixel ink of a curve: black or a strong colour. Grey (the usual grid), paper, light fills and pale
/// watermarks ("OBSOLETE" in pink across a page) are not.
fn ink(img: &crate::PageImage, x: i64, y: i64) -> bool {
    if x < 0 || y < 0 || x as usize >= img.width || y as usize >= img.height {
        return false;
    }
    let i = (y as usize * img.width + x as usize) * 4;
    let (r, g, b) = (img.rgba[i] as i32, img.rgba[i + 1] as i32, img.rgba[i + 2] as i32);
    let lum = (299 * r + 587 * g + 114 * b) / 1000;
    let chroma = r.max(g).max(b) - r.min(g).min(b);
    lum < 100 || (chroma > 90 && lum < 160)
}

/// Which pixels count as a curve: any curve's ink, or only ink of one curve's colour (a graph with a red and a blue
/// curve; a black curve among coloured ones).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    Any,
    Like([u8; 3]),
    /// Pixels near this colour even when it is too pale to be [`ink`]: a light grey curve (Lite-On's LTV-817 draws
    /// its curves in grey 126), told from the grid by its colour.
    Near([u8; 3]),
}

pub(crate) fn rgb(img: &crate::PageImage, x: i64, y: i64) -> [i32; 3] {
    let i = (y as usize * img.width + x as usize) * 4;
    [img.rgba[i] as i32, img.rgba[i + 1] as i32, img.rgba[i + 2] as i32]
}

pub(crate) fn chroma(c: [i32; 3]) -> i32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

/// [`ink`] of the colour asked for: a black (grey-ish) curve takes no strongly coloured pixel, a coloured one only
/// pixels near its colour.
fn ink_of(img: &crate::PageImage, x: i64, y: i64, colour: Colour) -> bool {
    if let Colour::Near(t) = colour {
        return near_colour(img, x, y, t);
    }
    if !ink(img, x, y) {
        return false;
    }
    match colour {
        Colour::Any => true,
        Colour::Near(_) => unreachable!(),
        Colour::Like(t) => {
            let (t, p) = ([t[0] as i32, t[1] as i32, t[2] as i32], rgb(img, x, y));
            if chroma(t) < 60 { chroma(p) < 90 } else { chroma(p) > 60 && (0..3).map(|i| (p[i] - t[i]).abs()).sum::<i32>() < 220 }
        }
    }
}

pub(crate) fn lum(c: [i32; 3]) -> i32 {
    (299 * c[0] + 587 * c[1] + 114 * c[2]) / 1000
}

/// Not paper: anything darker than the white (or the faint tint) a page is printed on.
pub(crate) fn not_paper(c: [i32; 3]) -> bool {
    lum(c) < 235 || chroma(c) > 40
}

/// The pixel is of colour `t` ([`Colour::Near`]): not paper, and within 54 of it (the sum over red, green and blue: greys 20 apart are two curves).
fn near_colour(img: &crate::PageImage, x: i64, y: i64, t: [u8; 3]) -> bool {
    if x < 0 || y < 0 || x as usize >= img.width || y as usize >= img.height {
        return false;
    }
    let p = rgb(img, x, y);
    not_paper(p) && (0..3).map(|i| (p[i] - t[i] as i32).abs()).sum::<i32>() < 54
}

/// The colour of the line nearest to page point `seed` in its column (within 6 points above or below), even a pale one:
/// the darkest pixel of the line's core there. None when there is only paper.
pub fn colour_near(img: &crate::PageImage, px_per_pt: f32, seed: (f32, f32)) -> Option<[u8; 3]> {
    let (cx, cy, reach) = ((seed.0 * px_per_pt).round() as i64, (seed.1 * px_per_pt).round() as i64, (6.0 * px_per_pt) as i64);
    let inside = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < img.width && (y as usize) < img.height;
    let y = (0..=reach).flat_map(|d| [cy - d, cy + d]).find(|&y| inside(cx, y) && not_paper(rgb(img, cx, y)))?;
    let core = (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, y + dy))).filter(|&(x, y)| inside(x, y)).map(|(x, y)| rgb(img, x, y)).min_by_key(|c| lum(*c) - chroma(*c))?;
    Some([core[0] as u8, core[1] as u8, core[2] as u8])
}

/// The colours drawn inside `area` (page points) and how many pixels of each, the most first: a graph's curves, grid and
/// labels, to choose a curve's colour for [`trace_curve_of`] ("808080": a pale grey curve). Colours within 48 of each other
/// (in each of red, green and blue) count as one; paper is left out, and so are colours with fewer than 0.2 % of the
/// pixels drawn.
pub fn curve_colours(img: &crate::PageImage, px_per_pt: f32, area: crate::Rect) -> Vec<([u8; 3], usize)> {
    let (x0, y0) = ((area.x0 * px_per_pt).max(0.0) as usize, (area.y0 * px_per_pt).max(0.0) as usize);
    let (x1, y1) = (((area.x1 * px_per_pt) as usize).min(img.width), ((area.y1 * px_per_pt) as usize).min(img.height));
    // (sum of the colours, count) of each group, by its first colour
    let mut groups: Vec<([i32; 3], [i64; 3], usize)> = vec![];
    for y in y0..y1 {
        for x in x0..x1 {
            let c = rgb(img, x as i64, y as i64);
            if !not_paper(c) {
                continue;
            }
            match groups.iter_mut().find(|g| (0..3).all(|i| (g.0[i] - c[i]).abs() < 48)) {
                Some(g) => {
                    (0..3).for_each(|i| g.1[i] += c[i] as i64);
                    g.2 += 1;
                }
                None => groups.push((c, [c[0] as i64, c[1] as i64, c[2] as i64], 1)),
            }
        }
    }
    let total: usize = groups.iter().map(|g| g.2).sum();
    let mut out: Vec<([u8; 3], usize)> = groups.into_iter().filter(|g| g.2 * 500 >= total).map(|g| (g.1.map(|s| (s / g.2 as i64) as u8), g.2)).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

/// Where curves cross the vertical line at page x (points), between page y0 and y1: the centre (page points) of
/// each run of ink in that pixel column. `px_per_pt` is the picture's scale. Straight horizontal lines (the grid,
/// an axis) are left out: their pixels go on at the same height well to both sides. A curve that crosses a grid
/// line keeps the grid's pixels. When the column runs along a black vertical grid line, the column 2 pixels over
/// is used. Crossings inside `skip` (the boxes of the words printed in the plot: "25°C") are left out.
pub fn curve_crossings(img: &crate::PageImage, px_per_pt: f32, x: f32, y0: f32, y1: f32, skip: &[crate::Rect]) -> Vec<f32> {
    crossings(img, px_per_pt, x, y0, y1, skip, false, false, Colour::Any, true).1.iter().map(|r| (r.0 + r.1) / 2.0).collect()
}

/// [`curve_crossings`] that keeps the thin straight lines: for graphs whose curves are thin and flat for long stretches
/// (JCET's hFE curves) and whose minor grid is dotted. The solid grid lines then come back too, at their ticks' values.
pub fn curve_crossings_keep_thin(img: &crate::PageImage, px_per_pt: f32, x: f32, y0: f32, y1: f32, skip: &[crate::Rect]) -> Vec<f32> {
    crossings(img, px_per_pt, x, y0, y1, skip, false, true, Colour::Any, true).1.iter().map(|r| (r.0 + r.1) / 2.0).collect()
}

/// [`curve_crossings`] of one colour only ([`Colour::Near`] for a pale curve).
pub fn curve_crossings_of(img: &crate::PageImage, px_per_pt: f32, x: f32, y0: f32, y1: f32, skip: &[crate::Rect], colour: Colour) -> Vec<f32> {
    crossings(img, px_per_pt, x, y0, y1, skip, false, false, colour, true).1.iter().map(|r| (r.0 + r.1) / 2.0).collect()
}

/// [`curve_crossings`] along the horizontal line at page y, between page x0 and x1: where the curves are at that
/// height (a diode's forward voltage at a current). Straight vertical lines (the grid) are left out the same way.
pub fn curve_crossings_row(img: &crate::PageImage, px_per_pt: f32, y: f32, x0: f32, x1: f32, skip: &[crate::Rect]) -> Vec<f32> {
    crossings(img, px_per_pt, y, x0, x1, skip, true, false, Colour::Any, true).1.iter().map(|r| (r.0 + r.1) / 2.0).collect()
}

/// The scan for all: along a pixel line at `at` (a column, or a row when `row`) from `from` to `to` (page points), of
/// ink of `colour`. With `shift`, the line with the least ink within 1 point is scanned instead (off a black grid line
/// along it). Returns the line scanned and the runs of ink (start and end along the scan), in page points.
#[allow(clippy::too_many_arguments)]
fn crossings(img: &crate::PageImage, px_per_pt: f32, at: f32, from: f32, to: f32, skip: &[crate::Rect], row: bool, keep_thin: bool, colour: Colour, shift: bool) -> (f32, Vec<(f32, f32)>) {
    // ink at (position along the scan, position of the scan line)
    let px = |along: i64, line: i64| if row { ink_of(img, along, line, colour) } else { ink_of(img, line, along, colour) };
    let (top, bottom) = ((from.min(to) * px_per_pt).round() as i64, (from.max(to) * px_per_pt).round() as i64);
    // the line with the least ink within 1 point of `at` (off a black grid line running along it), the nearest of equals
    let l0 = (at * px_per_pt).round() as i64;
    let reach = if shift { px_per_pt.round().max(1.0) as i64 } else { 0 };
    let col = (-reach..=reach)
        .map(|d| (d, (top..=bottom).filter(|&a| px(a, l0 + d)).count()))
        .min_by(|a, b| a.1.cmp(&b.1).then(a.0.abs().cmp(&b.0.abs())))
        .map_or(l0, |(d, _)| l0 + d);
    // how far ink goes across the scan from it, both ways (gaps of 2 pixels allowed, where a curve crosses a grey grid
    // line), up to `cap` pixels
    let extent = |a: i64, cap: i64| {
        let reach = |dir: i64| {
            let (mut l, mut gap) = (col, 0);
            while gap <= 2 && (l - col).abs() <= cap {
                l += dir;
                gap = if px(a, l) { 0 } else { gap + 1 };
            }
            (l - col).abs() - gap as i64
        };
        reach(-1) + reach(1)
    };
    // a run of a straight line across the scan (the grid, the frame): thin (0.8 point at most) and going on 15 points
    // or more (also a grid line cut short by the white box behind a label). A curve's flat stretch (the top of an hFE
    // curve) is thicker.
    let (long, short, thin) = ((50.0 * px_per_pt) as i64, (15.0 * px_per_pt) as i64, (0.8 * px_per_pt).ceil() as i64);
    // a black grid line up to 2 points thick (International Rectifier's graphs) goes on 120 points or more, much longer than a
    // curve's flat stretch
    let very_long = (120.0 * px_per_pt) as i64;
    let mut runs: Vec<(i64, i64)> = vec![];
    for a in top..=bottom {
        if !px(a, col) {
            continue;
        }
        match runs.last_mut() {
            Some(r) if r.1 + 1 >= a => r.1 = a,
            _ => runs.push((a, a)),
        }
    }
    let straight = |r: &(i64, i64)| {
        let min_extent = (r.0..=r.1).map(|a| extent(a, long)).min().unwrap_or(0);
        (!keep_thin && r.1 - r.0 < thin && min_extent >= short) || (r.1 - r.0 < (2.0 * px_per_pt) as i64 && extent(r.0 + (r.1 - r.0) / 2, very_long) >= very_long)
    };
    let c = col as f32 / px_per_pt;
    let found = runs
        .iter()
        .filter(|r| !straight(r))
        .map(|r| (r.0 as f32 / px_per_pt, r.1 as f32 / px_per_pt))
        .filter(|&(lo, hi)| {
            let a = (lo + hi) / 2.0;
            let (x, y) = if row { (a, c) } else { (c, a) };
            !skip.iter().any(|w| w.x0 - 1.0 <= x && x <= w.x1 + 1.0 && w.y0 - 1.0 <= y && y <= w.y1 + 1.0)
        })
        .collect();
    (c, found)
}

/// Follows the curve under page point `seed` (within 6 points above or below it) to both sides, keeping to its colour,
/// and returns its centre line left to right (page points, every half point). Where curves cross, the one going on
/// the way this one was going is kept (the slope so far predicts the next height). The trace ends where the curve
/// does (no ink of its colour for 6 points), at the page's edge, or where it runs into a long straight line of its
/// colour (the graph's frame). Empty when there is no curve near the seed. A curve that turns back (two heights at one
/// x on the same curve) is followed only up to the turn.
pub fn trace_curve(img: &crate::PageImage, px_per_pt: f32, seed: (f32, f32), skip: &[crate::Rect]) -> Vec<(f32, f32)> {
    trace_with(img, px_per_pt, seed, skip, Colour::Any)
}

/// [`trace_curve`] keeping to `colour` from the start: [`Colour::Near`] follows a pale curve that [`trace_curve`] does not
/// see (light grey, or a light colour), the grid told apart by its colour.
pub fn trace_curve_of(img: &crate::PageImage, px_per_pt: f32, seed: (f32, f32), skip: &[crate::Rect], colour: Colour) -> Vec<(f32, f32)> {
    trace_with(img, px_per_pt, seed, skip, colour)
}

/// [`trace_curve_of`] in the colour of the line nearest to the seed ([`colour_near`]), however pale: one click on a light
/// grey curve.
pub fn trace_pale(img: &crate::PageImage, px_per_pt: f32, seed: (f32, f32), skip: &[crate::Rect]) -> Vec<(f32, f32)> {
    match colour_near(img, px_per_pt, seed) {
        Some(c) => trace_with(img, px_per_pt, seed, skip, Colour::Near(c)),
        None => vec![],
    }
}

fn trace_with(img: &crate::PageImage, px_per_pt: f32, seed: (f32, f32), skip: &[crate::Rect], given: Colour) -> Vec<(f32, f32)> {
    let (sx, found) = crossings(img, px_per_pt, seed.0, seed.1 - 6.0, seed.1 + 6.0, skip, false, false, given, true);
    let Some(sy) = found.into_iter().map(|r| (r.0 + r.1) / 2.0).min_by(|a, b| (a - seed.1).abs().total_cmp(&(b - seed.1).abs())) else { return vec![] };
    let colour = if given == Colour::Any { colour_at(img, px_per_pt, sx, sy) } else { given };
    let mut left = follow(img, px_per_pt, (sx, sy), -1.0, skip, colour);
    left.reverse();
    left.push((sx, sy));
    left.extend(follow(img, px_per_pt, (sx, sy), 1.0, skip, colour));
    left
}

/// The colour of the curve at page point (x, y): its darkest or most coloured pixel within a pixel around.
fn colour_at(img: &crate::PageImage, px_per_pt: f32, x: f32, y: f32) -> Colour {
    let (cx, cy) = ((x * px_per_pt).round() as i64, (y * px_per_pt).round() as i64);
    let best = (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy)))
        .filter(|&(x, y)| ink(img, x, y))
        .map(|(x, y)| rgb(img, x, y))
        .min_by_key(|c| (299 * c[0] + 587 * c[1] + 114 * c[2]) / 1000 - chroma(*c));
    best.map_or(Colour::Any, |c| Colour::Like([c[0] as u8, c[1] as u8, c[2] as u8]))
}

/// How far ink of `colour` runs along the pixel row at page point (x, y), both ways together (page points; gaps of 2
/// pixels allowed), up to `cap` points each way.
fn row_extent(img: &crate::PageImage, px_per_pt: f32, x: f32, y: f32, colour: Colour, cap: f32) -> f32 {
    let (cx, cy, cap) = ((x * px_per_pt).round() as i64, (y * px_per_pt).round() as i64, (cap * px_per_pt) as i64);
    let reach = |dir: i64| {
        let (mut l, mut gap) = (cx, 0);
        while gap <= 2 && (l - cx).abs() <= cap {
            l += dir;
            gap = if ink_of(img, l, cy, colour) { 0 } else { gap + 1 };
        }
        (l - cx).abs() - gap as i64
    };
    (reach(-1) + reach(1)) as f32 / px_per_pt
}

/// One side of [`trace_curve`]: from `start` towards `dir` (+1 right, -1 left), not including `start`.
fn follow(img: &crate::PageImage, px_per_pt: f32, start: (f32, f32), dir: f32, skip: &[crate::Rect], colour: Colour) -> Vec<(f32, f32)> {
    const STEP: f32 = 0.5;
    const MAX_GAP: f32 = 6.0;
    // a row of the curve's colour this long is a frame or grid line, not the curve
    const FRAME: f32 = 100.0;
    let page_w = img.width as f32 / px_per_pt;
    let (mut x, mut y, mut slope) = (start.0, start.1, None::<f32>);
    let mut probe = x;
    let mut out: Vec<(f32, f32)> = vec![];
    let mut on_line = 0;
    // the curve's own stroke across it (page points), from the runs taken so far: a run much thicker than the stroke
    // at the slope is where another curve runs into this one
    let mut strokes: Vec<f32> = vec![];
    loop {
        probe += dir * STEP;
        if probe < 0.0 || probe > page_w {
            break;
        }
        let s = slope.unwrap_or(0.0);
        let pred = y + s * (probe - x);
        // wide enough for the step's rise on a steep stretch, and for the first step (no slope known yet)
        let w = (3.0 + s.abs() * (probe - x).abs() * 2.0).min(40.0) + if slope.is_none() { 3.0 } else { 0.0 };
        let (_, found) = crossings(img, px_per_pt, probe, pred - w, pred + w, skip, false, false, colour, false);
        let dist = |r: &(f32, f32)| if r.0 <= pred && pred <= r.1 { 0.0 } else { (r.0 - pred).abs().min((r.1 - pred).abs()) };
        let near = found.into_iter().min_by(|a, b| dist(a).total_cmp(&dist(b)));
        let px = 1.0 / px_per_pt;
        // a run filling the whole window says nothing about where the curve is (a steep stretch, a vertical grid line)
        let fills = |r: &(f32, f32)| r.0 <= pred - w + px && r.1 >= pred + w - px;
        // nor does a run of this curve merged with another one crossing it: go on as predicted through it
        let stroke = {
            let mut t = strokes.clone();
            t.sort_by(f32::total_cmp);
            t.get(t.len() / 2).copied()
        };
        let merged = |r: &(f32, f32)| slope.is_some() && stroke.is_some_and(|t| r.1 - r.0 > 2.0 * t * (1.0 + s * s).sqrt() + 2.0 * px);
        let Some(run) = near.filter(|r| !fills(r) && !merged(r)) else {
            if (probe - x).abs() > MAX_GAP {
                break;
            }
            continue;
        };
        let ny = (run.0 + run.1) / 2.0;
        // the rows within a point of the centre: a curve merged into the frame has its centre beside the frame's row
        let along_line = (-2..=2).any(|d| row_extent(img, px_per_pt, probe, ny + d as f32 * 0.5, colour, FRAME) >= FRAME);
        if along_line {
            on_line += 1;
            // ran into the frame (4 points along it; a curve crossing a black grid line leaves it sooner): drop the
            // points already taken on it
            if on_line as f32 * STEP >= 4.0 {
                out.truncate(out.len().saturating_sub(on_line - 1));
                break;
            }
        } else {
            on_line = 0;
        }
        (x, y) = (probe, ny);
        out.push((x, y));
        strokes.push((run.1 - run.0 + px) / (1.0 + s * s).sqrt());
        if strokes.len() > 40 {
            strokes.remove(0);
        }
        // the slope over the last 4 points of the path: where two curves run together for a moment (their runs merge
        // into one), the centre wanders, and a slope from the last step alone would take the other curve's way
        let back = out.iter().rev().find(|p| (p.0 - x).abs() >= 4.0).copied().unwrap_or(start);
        if (back.0 - x).abs() > 0.1 {
            slope = Some(((y - back.1) / (x - back.0)).clamp(-20.0, 20.0));
        }
    }
    out
}

/// `n` points spread evenly along a path (by its length on the page, so a steep stretch gets its share), the ends
/// included. The path as it is when it has no more points than that.
pub fn spread_along(path: &[(f32, f32)], n: usize) -> Vec<(f32, f32)> {
    if path.len() <= n.max(2) || n < 2 {
        return path.to_vec();
    }
    let mut acc = vec![0.0f32];
    for w in path.windows(2) {
        acc.push(acc[acc.len() - 1] + ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt());
    }
    let total = acc[acc.len() - 1];
    let mut out = vec![];
    let mut j = 0;
    for i in 0..n {
        let d = total * i as f32 / (n - 1) as f32;
        while j + 2 < acc.len() && acc[j + 1] < d {
            j += 1;
        }
        let f = if acc[j + 1] > acc[j] { ((d - acc[j]) / (acc[j + 1] - acc[j])).clamp(0.0, 1.0) } else { 0.0 };
        out.push((path[j].0 + f * (path[j + 1].0 - path[j].0), path[j].1 + f * (path[j + 1].1 - path[j].1)));
    }
    out
}

impl Graph {
    /// The value of the curves on this graph's vertical axis at `xv` (a value of the horizontal axis), from the
    /// page's picture: one value per curve crossing between page y `y0` and `y1` (the plot's top and bottom).
    pub fn curve_values(&self, img: &crate::PageImage, px_per_pt: f32, xv: f64, y0: f32, y1: f32, skip: &[crate::Rect]) -> Vec<f64> {
        let Some(x) = self.x.position(xv) else { return vec![] };
        curve_crossings(img, px_per_pt, x, y0, y1, skip).into_iter().filter_map(|y| self.y.value(y)).collect()
    }

    /// [`Graph::curve_values`] keeping thin straight lines ([`curve_crossings_keep_thin`]).
    pub fn curve_values_keep_thin(&self, img: &crate::PageImage, px_per_pt: f32, xv: f64, y0: f32, y1: f32, skip: &[crate::Rect]) -> Vec<f64> {
        let Some(x) = self.x.position(xv) else { return vec![] };
        curve_crossings_keep_thin(img, px_per_pt, x, y0, y1, skip).into_iter().filter_map(|y| self.y.value(y)).collect()
    }

    /// The values on the horizontal axis where the curves are at `yv` (a value of the vertical axis), between page x
    /// `x0` and `x1`, left to right: a diode's forward voltage at a current.
    pub fn curve_values_at(&self, img: &crate::PageImage, px_per_pt: f32, yv: f64, x0: f32, x1: f32, skip: &[crate::Rect]) -> Vec<f64> {
        let Some(y) = self.y.position(yv) else { return vec![] };
        curve_crossings_row(img, px_per_pt, y, x0, x1, skip).into_iter().filter_map(|x| self.x.value(x)).collect()
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(log: bool, ticks: &[(f32, f64)]) -> Axis {
        Axis { log, ticks: ticks.iter().map(|&(at, value)| Tick { at, value }).collect() }
    }

    #[test]
    fn a_log_axis_from_two_decades_reads_in_between_and_beyond() {
        // 1 mA at 100 pt, 100 mA at 300 pt (one decade per 100 pt)
        let a = axis(true, &[(300.0, 0.1), (100.0, 0.001)]);
        assert!((a.value(200.0).unwrap() - 0.01).abs() < 1e-12);
        assert!((a.value(150.0).unwrap() / 10f64.powf(-2.5) - 1.0).abs() < 1e-9);
        assert!((a.value(400.0).unwrap() - 1.0).abs() < 1e-9, "beyond the last tick the end pair goes on");
        assert!((a.position(0.01).unwrap() - 200.0).abs() < 1e-4);
    }

    #[test]
    fn a_linear_axis_that_grows_downwards_on_the_page() {
        // a vertical axis: 0 V at the bottom (y = 500), 1 V at the top (y = 100)
        let a = axis(false, &[(500.0, 0.0), (100.0, 1.0)]);
        assert!((a.value(300.0).unwrap() - 0.5).abs() < 1e-12);
        assert!((a.position(0.25).unwrap() - 400.0).abs() < 1e-4);
    }

    #[test]
    fn more_ticks_follow_a_grid_that_is_not_exactly_logarithmic() {
        // labels at 1, 2, 5, 10 placed evenly (as on the 2N3906's Figure 15): with all four, 3 is read between 2 and 5
        let a = axis(true, &[(0.0, 1.0), (100.0, 2.0), (200.0, 5.0), (300.0, 10.0)]);
        let v = a.value(150.0).unwrap();
        assert!((v - (2.0f64 * 5.0).sqrt()).abs() < 1e-9, "{v}");
        // with only the ends, the same place would read 4.6 (a plain log axis)
        assert!((axis(true, &[(0.0, 1.0), (300.0, 10.0)]).value(200.0).unwrap() - 4.6416).abs() < 1e-3);
    }

    #[test]
    fn axes_that_cannot_be_used_say_why() {
        assert!(axis(false, &[(0.0, 1.0)]).problem().unwrap().contains("2 つ以上"));
        assert!(axis(true, &[(0.0, 0.0), (100.0, 10.0)]).problem().unwrap().contains("0 以下"));
        assert!(axis(false, &[(0.0, 1.0), (100.0, 3.0), (200.0, 2.0)]).problem().unwrap().contains("入れ違い"));
        assert!(axis(false, &[(0.0, 1.0), (0.5, 3.0)]).problem().unwrap().contains("同じ位置"));
        assert_eq!(axis(false, &[(0.0, 1.0)]).value(3.0), None);
    }

    #[test]
    fn points_come_out_as_values_in_the_order_of_x() {
        let g = Graph { page: 0, x: axis(false, &[(100.0, 0.0), (500.0, 1.0)]), y: axis(true, &[(400.0, 0.001), (100.0, 1.0)]), points: vec![(400.0, 100.0), (200.0, 300.0)] };
        let v = g.values().unwrap();
        assert!((v[0].0 - 0.25).abs() < 1e-9 && (v[0].1 - 0.01).abs() < 1e-9, "{v:?}");
        assert!((v[1].0 - 0.75).abs() < 1e-9 && (v[1].1 - 1.0).abs() < 1e-9, "{v:?}");
    }

    #[test]
    fn curves_are_found_and_grid_frame_and_labels_are_not() {
        // 100 x 100 points at 1 pixel per point: a grey grid line at y = 30, a black frame line at y = 90, a black
        // curve y = x / 2 + 20 (2 px thick), and a black blob (a label "25°C") at y = 60 inside a word box
        let (w, h) = (100usize, 100usize);
        let mut rgba = vec![255u8; w * h * 4];
        let mut put = |x: usize, y: usize, v: u8| {
            let i = (y * w + x) * 4;
            rgba[i..i + 3].copy_from_slice(&[v, v, v]);
        };
        for x in 0..w {
            put(x, 30, 150);
            put(x, 90, 0);
            let y = x / 2 + 20;
            put(x, y, 0);
            put(x, y + 1, 0);
        }
        for x in 40..50 {
            for y in 58..63 {
                put(x, y, 0);
            }
        }
        let img = crate::PageImage { width: w, height: h, rgba };
        let label = crate::Rect { x0: 40.0, y0: 58.0, x1: 50.0, y1: 63.0 };
        let c = curve_crossings(&img, 1.0, 44.0, 0.0, 99.0, &[label]);
        assert_eq!(c, vec![42.5], "the curve at x = 44 (rows 42 and 43); not the grid, the frame or the label");
        // where the curve runs over the grey grid line, it is still found
        assert_eq!(curve_crossings(&img, 1.0, 20.0, 0.0, 99.0, &[]), vec![30.5]);
    }

    type Curves = Vec<(&'static str, fn(f32) -> f32)>;

    /// A 200 x 120 point graph at 2 pixels per point: grey grid, black frame (10..190, 10..110), two black lines
    /// crossing in an X at x = 110, a red wave across both, and a steep exponential (crossing all three) that lies on
    /// the bottom frame at first. Each curve is 1.5 points thick.
    fn crossing_curves() -> (crate::PageImage, Curves) {
        let k = 2.0f32;
        let (w, h) = (400usize, 240usize);
        let mut rgba = vec![255u8; w * h * 4];
        let mut put = |x: i64, y: i64, c: [u8; 3]| {
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                let i = (y as usize * w + x as usize) * 4;
                rgba[i..i + 3].copy_from_slice(&c);
            }
        };
        for g in (20..190).step_by(20) {
            for t in 0..h as i64 {
                put((g as f32 * k) as i64, t, [170, 170, 170]);
            }
            for t in 0..w as i64 {
                put(t, (g as f32 * k * 0.6) as i64, [170, 170, 170]);
            }
        }
        let curves: Curves = vec![
            ("up", |x| 100.0 - 0.4 * (x - 10.0)),
            ("down", |x| 20.0 + 0.4 * (x - 10.0)),
            ("red", |x| 60.0 + 20.0 * (x / 20.0).sin()),
            ("exp", |x| 110.0 - ((x - 120.0) / 10.0).exp()),
        ];
        for (name, f) in &curves {
            let c = if *name == "red" { [220, 30, 30] } else { [0, 0, 0] };
            let mut x = 10.0f32;
            while x <= 190.0 {
                let y = f(x);
                if (10.0..=110.0).contains(&y) {
                    for dx in -2..=2 {
                        for dy in -2..=2 {
                            if dx * dx + dy * dy <= 2 {
                                put((x * k) as i64 + dx, (y * k) as i64 + dy, c);
                            }
                        }
                    }
                }
                x += 0.02;
            }
        }
        for t in (10.0 * k) as i64..=(190.0 * k) as i64 {
            put(t, (10.0 * k) as i64, [0, 0, 0]);
            put(t, (110.0 * k) as i64, [0, 0, 0]);
        }
        for t in (10.0 * k) as i64..=(110.0 * k) as i64 {
            put((10.0 * k) as i64, t, [0, 0, 0]);
            put((190.0 * k) as i64, t, [0, 0, 0]);
        }
        (crate::PageImage { width: w, height: h, rgba }, curves)
    }

    #[test]
    fn a_curve_is_followed_through_crossings_to_the_frame() {
        let (img, curves) = crossing_curves();
        let f = |name: &str| curves.iter().find(|c| c.0 == name).unwrap().1;
        for (name, seed_x) in [("up", 30.0), ("down", 130.0), ("red", 30.0)] {
            let c = f(name);
            let path = trace_curve(&img, 2.0, (seed_x, c(seed_x) + 2.0), &[]);
            let (x0, x1) = (path[0].0, path[path.len() - 1].0);
            assert!(x0 < 14.0 && x1 > 186.0, "{name}: from {x0} to {x1}: {:?}", &path[path.len().saturating_sub(12)..]);
            // on its own curve all the way: the X at 110 and the curves crossing it do not make it change lines. Where
            // two lines overlap (or the red one is painted over part of the black stroke), the centre lies off by up to 1.5
            // points for a moment.
            let off: Vec<_> = path.iter().filter(|p| (p.1 - c(p.0)).abs() >= 0.75).map(|p| (p.0, p.1, c(p.0))).collect();
            assert!(off.iter().all(|p| (p.1 - p.2).abs() < 2.0) && off.len() * 15 < path.len(), "{name}: {off:?}");
        }
    }

    #[test]
    fn a_steep_curve_leaves_the_frame_and_climbs_to_the_top() {
        let (img, curves) = crossing_curves();
        let c = curves.iter().find(|c| c.0 == "exp").unwrap().1;
        let path = trace_curve(&img, 2.0, (150.0, c(150.0)), &[]);
        let (first, last) = (path[0], path[path.len() - 1]);
        // where it lies on the bottom frame, the frame is not taken for the curve (it leaves the frame near x = 124)
        assert!(first.0 > 105.0, "started at {first:?}");
        assert!(last.1 < 16.0, "ended at {last:?}");
        // near the curve (by distance: on the steep part a column's run is long)
        for &(x, y) in &path {
            let d = (0..=2000).map(|i| 10.0 + i as f32 * 0.09).map(|t| ((t - x).powi(2) + (c(t) - y).powi(2)).sqrt()).fold(f32::MAX, f32::min);
            assert!(d < 1.5, "({x}, {y}) is {d} from the curve");
        }
        // points spread along it by length: the steep end gets as many as the flat start
        let pts = spread_along(&path, 10);
        assert_eq!(pts.len(), 10);
        assert_eq!(pts[0], first);
        assert!((pts[9].0 - last.0).abs() < 1e-3 && (pts[9].1 - last.1).abs() < 1e-3);
        assert!(pts.iter().filter(|p| p.1 < 60.0).count() >= 4, "{pts:?}");
    }

    #[test]
    fn no_curve_near_the_seed_traces_nothing() {
        let (img, _) = crossing_curves();
        assert!(trace_curve(&img, 2.0, (150.0, 230.0 / 2.0 + 5.0), &[]).is_empty());
    }

    #[test]
    fn tick_labels_are_read_as_printed() {
        for (t, v) in [("10", 10.0), ("0.1", 0.1), ("1.0E-3", 1e-3), ("10m", 0.01), ("1µ", 1e-6), ("100k", 1e5), ("\u{2212}5", -5.0), ("1,000", 1000.0)] {
            assert_eq!(tick_value(t), Some(v), "{t}");
        }
        for t in ["mA", "VF", "", "Fig."] {
            assert_eq!(tick_value(t), None, "{t}");
        }
    }
}

/// The IRLML6344's Fig 3 (`microohm-meter/irlml6344.pdf`, on the author's PC; skipped elsewhere): the two transfer
/// curves are a few Béziers each that run past the frame's bottom. Both come back, flattened into many points.
#[cfg(test)]
mod real_pdf_beziers {
    #[test]
    fn bezier_curves_clipped_by_the_frame_are_read() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/irlml6344.pdf");
        let Ok(ds) = crate::Datasheet::open_file(&path) else { return };
        let c = ds.vector_curves(2, crate::Rect { x0: 95.0, y0: 435.0, x1: 305.0, y1: 628.0 });
        // the frame (7 points) and the two curves
        let curves: Vec<_> = c.iter().filter(|c| c.points.len() >= 15).collect();
        assert_eq!(curves.len(), 2, "{:?}", c.iter().map(|c| c.points.len()).collect::<Vec<_>>());
        for k in curves {
            // from the bottom edge (y near 609, ID = 0.1 A) up and to the right
            let (a, b) = (k.points.first().unwrap(), k.points.last().unwrap());
            assert!(a.1 > b.1 + 100.0 && b.0 > a.0 + 80.0, "{a:?} {b:?}");
        }
    }
}

/// On a real data sheet (the AO3400A's in `microohm-meter/`, on the author's PC; skipped elsewhere): the axes of
/// Figure 6 (body diode, log current) set from two labels each put the other labels where they are printed.
#[cfg(test)]
mod real_pdf {
    use super::*;

    #[test]
    fn labels_of_a_log_graph_line_up_with_its_axis() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/AO3400A_ds.pdf");
        let Ok(ds) = crate::Datasheet::open_file(&path) else { return };
        let all = number_labels(ds.words(2));
        // Figure 6 is the lower right graph: its x labels are 0.0 .. 1.0 under it, its y labels 1.0E-05 .. 1.0E+01
        let find = |t: &str, right: bool| all.iter().filter(|l| l.0 == t && (l.1 > 300.0) == right).max_by(|a, b| a.2.total_cmp(&b.2)).cloned().unwrap_or_else(|| panic!("{t}: {all:?}"));
        let (x02, x08) = (find("0.2", true), find("0.8", true));
        let x = Axis { log: false, ticks: vec![Tick { at: x02.1, value: 0.2 }, Tick { at: x08.1, value: 0.8 }] };
        let (y4, y0) = (find("1.0E-04", true), find("1.0E+00", true));
        let y = Axis { log: true, ticks: vec![Tick { at: y4.2, value: 1e-4 }, Tick { at: y0.2, value: 1.0 }] };
        for (t, v) in [("0.4", 0.4), ("0.6", 0.6), ("1.0", 1.0)] {
            let l = find(t, true);
            let got = x.value(l.1).unwrap();
            assert!((got - v).abs() < 0.005, "{t}: read {got}");
        }
        for (t, v) in [("1.0E-05", 1e-5), ("1.0E-02", 1e-2), ("1.0E+01", 10.0)] {
            let l = find(t, true);
            let got = y.value(l.2).unwrap();
            assert!((got / v).log10().abs() < 0.02, "{t}: read {got}");
        }
        // the two curves (125 °C on the left, 25 °C) read off the picture, the labels inside the plot left out;
        // the values were checked on the rendered figure (125 °C: 0.33 A at 0.5 V, 25 °C: 1.3 mA)
        let img = ds.render(2, 4.0).unwrap();
        let k = img.width as f32 / ds.page_size(2).unwrap().0;
        let skip: Vec<crate::Rect> = ds.words(2).iter().map(|w| w.rect).collect();
        let g = Graph { page: 2, x, y, points: vec![] };
        let at = |v: f64| g.curve_values(&img, k, v, 470.0, 620.0, &skip);
        for (v, want) in [(0.5, vec![0.33, 0.00126]), (0.6, vec![2.1, 0.056]), (0.2, vec![8e-5])] {
            let got = at(v);
            assert_eq!(got.len(), want.len(), "{v}: {got:?}");
            for (a, b) in got.iter().zip(&want) {
                assert!((a / b).log10().abs() < 0.05, "{v}: {got:?}");
            }
        }
        // one click on the 25 °C curve follows it: the same readings come off the traced line, and it does not go over
        // to the 125 °C curve
        let seed = (g.x.position(0.5).unwrap(), g.y.position(0.00126).unwrap());
        let path = trace_curve(&img, k, seed, &skip);
        let read = |v: f64| {
            let px = g.x.position(v).unwrap();
            let p = path.iter().min_by(|a, b| (a.0 - px).abs().total_cmp(&(b.0 - px).abs())).unwrap();
            assert!((p.0 - px).abs() < 1.0, "{v}: the trace does not reach it ({:?} .. {:?})", path[0], path[path.len() - 1]);
            g.y.value(p.1).unwrap()
        };
        for (v, want) in [(0.5, 0.00126), (0.6, 0.056)] {
            let got = read(v);
            assert!((got / want).log10().abs() < 0.05, "{v}: {got}");
        }
        let pts = spread_along(&path, 12);
        assert_eq!(pts.len(), 12);
    }
}

/// A curve a page draws as vectors: its centre line in page points, top to bottom of the page or left to right as it was
/// drawn, and how it was drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct VectorCurve {
    pub points: Vec<(f32, f32)>,
    pub dashed: bool,
    /// From a filled outline (else a stroked line).
    pub filled: bool,
}

impl VectorCurve {
    /// Where the curve is across at the page height `y` (between its points), None off its ends.
    pub fn x_at(&self, y: f32) -> Option<f32> {
        self.points.windows(2).find_map(|w| {
            let ((xa, ya), (xb, yb)) = (w[0], w[1]);
            ((ya - y) * (yb - y) <= 0.0 && ya != yb).then(|| xa + (y - ya) / (yb - ya) * (xb - xa))
        })
    }

    /// Where the curve is up and down at the page position `x`.
    pub fn y_at(&self, x: f32) -> Option<f32> {
        self.points.windows(2).find_map(|w| {
            let ((xa, ya), (xb, yb)) = (w[0], w[1]);
            ((xa - x) * (xb - x) <= 0.0 && xa != xb).then(|| ya + (x - xa) / (xb - xa) * (yb - ya))
        })
    }
}

/// The x positions where the edges of the outlines cross the page height `y`, sorted.
fn outline_crossings(outlines: &[Vec<(f32, f32)>], y: f32) -> Vec<f32> {
    let mut xs = vec![];
    for o in outlines {
        for i in 0..o.len() {
            let (a, b) = (o[i], o[(i + 1) % o.len()]);
            if (a.1 <= y && b.1 > y) || (b.1 <= y && a.1 > y) {
                xs.push(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0));
            }
        }
    }
    xs.sort_by(|a, b| a.total_cmp(b));
    xs
}

/// The curves drawn inside `area`: stroked lines with three points or more, and filled shapes with many points (a curve
/// drawn as its outline, or the dashes of a dashed curve), whose centre line is found row by row as the middle of the
/// outline's two edges, where the row meets the shape once. Rows in a dash's gap are left out; the line between the
/// rows around it bridges the gap.
pub fn vector_curves(strokes: &[crate::Stroke], fills: &[crate::Fill], area: crate::Rect) -> Vec<VectorCurve> {
    let inside = |p: &(f32, f32)| p.0 >= area.x0 && p.0 <= area.x1 && p.1 >= area.y0 && p.1 <= area.y1;
    // strokes that continue one another (Kingbright draws a curve as a chain of short pieces) joined into one line
    let mut chains: Vec<(Vec<(f32, f32)>, bool)> = vec![];
    // a curve drawn past the frame and clipped by it (Infineon's transfer curves start below the bottom edge) keeps
    // its runs of points inside the area
    let pieces = strokes.iter().filter(|s| s.points.len() >= 2).flat_map(|s| {
        s.points.split(|p| !inside(p)).filter(|run| run.len() >= 2).map(move |run| (run, s.dashed))
    });
    for (run, dashed) in pieces {
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.3 && (a.1 - b.1).abs() < 0.3;
        match chains.last_mut() {
            Some((pts, d)) if *d == dashed && near(*pts.last().unwrap(), run[0]) => pts.extend_from_slice(&run[1..]),
            _ => chains.push((run.to_vec(), dashed)),
        }
    }
    let mut out: Vec<VectorCurve> = chains.into_iter().filter(|(p, _)| p.len() >= 3).map(|(points, dashed)| VectorCurve { points, dashed, filled: false }).collect();
    for f in fills.iter().filter(|f| f.outlines.iter().flatten().all(inside)) {
        let (y0, y1) = f.outlines.iter().flatten().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        let (x0, x1) = f.outlines.iter().flatten().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
        // a curve is long in one way at least: a letter, a box or an arrow head is not
        if (y1 - y0).max(x1 - x0) < 15.0 {
            continue;
        }
        let steps = ((y1 - y0) * 4.0).ceil().max(2.0) as usize;
        let mut points = vec![];
        for k in 0..=steps {
            let y = y0 + (y1 - y0) * k as f32 / steps as f32;
            let xs = outline_crossings(&f.outlines, y);
            if xs.len() == 2 && xs[1] - xs[0] < 4.0 {
                points.push(((xs[0] + xs[1]) / 2.0, y));
            }
        }
        if points.len() >= 3 {
            out.push(VectorCurve { points, dashed: f.outlines.len() > 3, filled: true });
        }
    }
    out
}

#[cfg(test)]
mod vector_tests {
    use super::*;

    /// A thick line from (10, 100) to (60, 10) drawn as its outline, and a dashed one as five dashes: both come back as
    /// their centre lines.
    #[test]
    fn curves_drawn_as_outlines_come_back_as_centre_lines() {
        let solid = crate::Fill { outlines: vec![vec![(9.0, 100.0), (59.0, 10.0), (61.0, 10.0), (11.0, 100.0)]] };
        let dashes = (0..5)
            .map(|k| {
                let (ya, yb) = (100.0 - 18.0 * k as f32, 100.0 - 18.0 * k as f32 - 10.0);
                let x = |y: f32| 30.0 + (100.0 - y) * 0.5;
                vec![(x(ya) - 1.0, ya), (x(yb) - 1.0, yb), (x(yb) + 1.0, yb), (x(ya) + 1.0, ya)]
            })
            .collect();
        let dashed = crate::Fill { outlines: dashes };
        let area = crate::Rect { x0: 0.0, y0: 0.0, x1: 200.0, y1: 200.0 };
        let c = vector_curves(&[], &[solid, dashed], area);
        assert_eq!(c.len(), 2);
        assert!(!c[0].dashed && c[1].dashed);
        // the solid line at y = 55: x = 10 + 45 / 90 * 50 = 35
        assert!((c[0].x_at(55.0).unwrap() - 35.0).abs() < 0.2, "{:?}", c[0].x_at(55.0));
        // the dashed line in a gap (y = 85 is between the first two dashes): 30 + 15 * 0.5 = 37.5
        assert!((c[1].x_at(85.0).unwrap() - 37.5).abs() < 0.3, "{:?}", c[1].x_at(85.0));
    }

    /// A curve drawn past the frame (clipped by it on the page) keeps its points inside the area; the frame's own
    /// stroke, all inside, is kept whole.
    #[test]
    fn a_curve_running_past_the_frame_keeps_its_part_inside() {
        let s = |points: Vec<(f32, f32)>| crate::Stroke { points, width: 1.0, dashed: false };
        let curve = s(vec![(10.0, 130.0), (20.0, 110.0), (30.0, 90.0), (40.0, 70.0), (50.0, 50.0)]);
        let area = crate::Rect { x0: 0.0, y0: 0.0, x1: 100.0, y1: 100.0 };
        let c = vector_curves(&[curve], &[], area);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].points, vec![(30.0, 90.0), (40.0, 70.0), (50.0, 50.0)]);
    }
}

#[cfg(test)]
mod reading_tests {
    use super::*;

    /// A white picture of `w` × `h` points at 1 pixel per point, with `draw` putting grey levels or colours.
    fn picture(w: usize, h: usize, draw: impl Fn(&mut dyn FnMut(usize, usize, [u8; 3]))) -> crate::PageImage {
        let mut rgba = vec![255u8; w * h * 4];
        draw(&mut |x, y, c| {
            let i = (y * w + x) * 4;
            rgba[i..i + 3].copy_from_slice(&c);
        });
        crate::PageImage { width: w, height: h, rgba }
    }

    /// A pale grey curve (grey 126, as Lite-On draws them) beside a lighter grid line and a black curve: the plain trace
    /// does not see it, the pale one follows it end to end and keeps off the grid and the black curve.
    #[test]
    fn a_pale_curve_is_followed_in_its_own_grey() {
        let img = picture(200, 120, |put| {
            for x in 10..190 {
                put(x, 60, [200, 200, 200]);
                // the pale curve y = 100 - x / 3 (2 px thick), and a black one 20 below it
                let y = 100 - x / 3;
                for d in 0..2 {
                    put(x, y + d, [126, 126, 126]);
                    if y + 20 + d < 120 {
                        put(x, y + 20 + d, [0, 0, 0]);
                    }
                }
            }
        });
        let seed = (100.0, 67.0);
        assert!(trace_curve(&img, 1.0, seed, &[]).iter().all(|p| (p.1 - (100.0 - p.0 / 3.0 + 20.5)).abs() < 2.0), "the plain trace takes the black curve or nothing");
        let c = colour_near(&img, 1.0, seed).unwrap();
        assert_eq!(c, [126, 126, 126]);
        let path = trace_pale(&img, 1.0, seed, &[]);
        assert!(path.first().unwrap().0 < 15.0 && path.last().unwrap().0 > 185.0, "{:?} .. {:?}", path.first(), path.last());
        assert!(path.iter().all(|p| (p.1 - (100.0 - (p.0 as i32 / 3) as f32 + 0.5)).abs() < 1.5), "off the pale curve");
        // the colours drawn: the grey of the grid, the pale curve and the black one are told apart
        let colours = curve_colours(&img, 1.0, crate::Rect { x0: 0.0, y0: 0.0, x1: 200.0, y1: 120.0 });
        assert_eq!(colours.len(), 3, "{colours:?}");
        assert!(colours.iter().any(|c| c.0 == [126, 126, 126]));
    }

    #[test]
    fn a_tick_off_the_others_line_and_off_the_grid_is_told() {
        let axis = |ticks: &[(f32, f64)], log| Axis { log, ticks: ticks.iter().map(|&(at, value)| Tick { at, value }).collect() };
        // 0 .. 10 every 40 points, but the "6" taken from the graph beside (at 300 instead of 340)
        let a = axis(&[(100.0, 0.0), (180.0, 2.0), (260.0, 4.0), (300.0, 6.0), (420.0, 8.0)], false);
        // (the 8 is no help either: with the 6 wrong, only the 6 is off the line the others make)
        assert_eq!(a.misplaced(), vec![6.0]);
        assert!(axis(&[(100.0, 0.0), (180.0, 2.0), (260.0, 4.0), (340.0, 6.0)], false).misplaced().is_empty());
        // a log axis: 1, 10, 100, 1000 every 50 points, all in place; and 1, 2, 5, 10 placed evenly is not judged
        assert!(axis(&[(0.0, 1.0), (50.0, 10.0), (100.0, 100.0), (150.0, 1000.0)], true).misplaced().is_empty());
        assert!(axis(&[(0.0, 1.0), (100.0, 2.0), (200.0, 5.0), (300.0, 10.0)], true).misplaced().is_empty());
        // the grid lines every 80 points: the 6 at 300 sits on none
        let lines: Vec<(f32, f32)> = (0..5).map(|k| (100.0 + 80.0 * k as f32, 0.5)).collect();
        assert_eq!(a.off_grid(&lines), vec![(6.0, 40.0)]);
        assert!(a.off_grid(&[]).is_empty());
    }

    #[test]
    fn a_max_curve_is_moved_onto_the_tables_typ() {
        // VT max against IT: 1.3 V at 1 A, 1.65 V at 5 A, 2.2 V at 20 A (x volts, y amps); the table's typ is 1.4 V at 5 A
        let max = [(1.3, 1.0), (1.65, 5.0), (2.2, 20.0)];
        let typ = shifted(&max, Shift { across: true, at: 5.0, to: 1.4, times: false }).unwrap();
        assert!(typ.iter().zip(&max).all(|(t, m)| (t.0 - (m.0 - 0.25)).abs() < 1e-12 && t.1 == m.1), "{typ:?}");
        // at 10 A, between the points on the log of the current: a third of the way from 5 A to 20 A is not halfway
        let mid = shifted(&max, Shift { across: true, at: 10.0, to: 2.0, times: false }).unwrap();
        assert!((mid[1].0 - (1.65 + 2.0 - (1.65 + 0.5 * 0.55))).abs() < 1e-9, "{mid:?}");
        // a capacitance scaled to the table's value at 10 V
        let c = shifted(&[(1.0, 100.0), (10.0, 40.0)], Shift { across: false, at: 10.0, to: 30.0, times: true }).unwrap();
        assert!((c[0].1 - 75.0).abs() < 1e-9 && (c[1].1 - 30.0).abs() < 1e-9, "{c:?}");
        assert_eq!(shifted(&max, Shift { across: true, at: 50.0, to: 1.0, times: false }).unwrap_err(), "50 が曲線の範囲 (1〜20) の外です。曲線のある所の値を入れてください");
        assert_eq!(short(0.774323199), "0.7743");
        assert_eq!(short(1234.6), "1235");
    }
}
