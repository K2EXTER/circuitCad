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
pub(crate) fn ink_of(img: &crate::PageImage, x: i64, y: i64, colour: Colour) -> bool {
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

/// A followed curve and the stretches where it could not be told apart from another line: there its line ran into
/// another one (two curves drawn over each other, a curve through a label's arrowhead), the run of ink was wider than
/// the curve's own stroke, and the trace went on along its slope so far. The path has no points inside such a
/// stretch; each is given by the last point before it and the first after it (page points).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trace {
    pub path: Vec<(f32, f32)>,
    pub merged: Vec<((f32, f32), (f32, f32))>,
    /// Where the line changes between dashed and solid (page points): a dashed curve that ran into a solid one (or the
    /// other way round) and went on along it, which a trace cannot tell from the curve itself bending. The path stops
    /// at the first of them on each side of the seed: past there it would be on another curve.
    pub style_changes: Vec<(f32, f32)>,
    /// Where another way along the ink, nearly as cheap, leaves this one (page points, the other way's stretch): which
    /// curve the ends are on is in doubt there ([`trace_between`]).
    pub doubtful: Vec<Vec<(f32, f32)>>,
}

/// [`trace_curve_of`] with the stretches where the curve ran together with another line ([`Trace::merged`]): where its
/// reading is a guess along the slope, to look at on the page.
pub fn trace_curve_report(img: &crate::PageImage, px_per_pt: f32, seed: (f32, f32), skip: &[crate::Rect], colour: Colour) -> Trace {
    trace_full(img, px_per_pt, seed, skip, colour, true)
}

fn trace_with(img: &crate::PageImage, px_per_pt: f32, seed: (f32, f32), skip: &[crate::Rect], given: Colour) -> Vec<(f32, f32)> {
    trace_full(img, px_per_pt, seed, skip, given, true).path
}

/// The curve between two points on it, both given (page points; each is taken to the nearest stroke as wide as a
/// curve within 6 points, [`snap_to_stroke`]): the path of least cost between them over the picture (live-wire,
/// Mortensen & Barrett), on a grid of half points, the best of all paths between the ends where a trace from one end
/// decides at each step. A step costs its length times the cost of its cells along its way (16 ways: across, up, the
/// diagonals and the knight's moves between):
/// - on ink 1, more on a line thinner than the curve at its ends (an arrow's, a grid's: its run of ink square to the
///   way; half as wide costs 5) and a little more off the middle of the stroke;
/// - in a gap of a dashed curve (within half a point of a gap of a row of dashes, [`crate::dashes::dash_rows`], going
///   its way within 25 degrees) 1, as on ink, so a dashed curve costs no more than a solid one beside it;
/// - on paper 20 (the words of the page are paper), so the path does not cut across from one curve to another.
///
/// And it costs to bend: the path carries its heading in 32 steps of 11.25 degrees (an odd one goes the two ways
/// beside it by turns, at no cost, so a line between two ways is not dear), a change of one step costs 1.5, of two 6;
/// a curve bends slowly, going over to another line at a crossing or a corner costs much. Empty when either end has
/// no ink near, or the path lies on paper for more than 6 tenths of its length or for 8 points at a stretch, or bends
/// sharply (more than 40 degrees between the chords 4 points either side, away from its ends) where ink goes on
/// straight the way it came (it went over to another line; with paper ahead it is a peak or a knee): the ends are on
/// curves apart. Searched over the box of the ends and 25 points round, then 60 and 120 when the path runs along the
/// edge or is not found (a curve bulging out past its ends, as a peak between them).
///
/// Then the second best (k shortest paths): searched again with cells within 2 of the path dearer by 6, a stretch of
/// it 5 points or more off the path (not leaving or rejoining within 4 points of the ends) costing at most 1.3 times
/// the path's own stretch and 2 is in doubt (`Trace::doubtful`): two curves crossing twice at a slant, either way
/// between.
pub fn trace_between(img: &crate::PageImage, px_per_pt: f32, from: (f32, f32), to: (f32, f32), skip: &[crate::Rect], colour: Colour) -> Trace {
    let k = px_per_pt;
    let (Some(a), Some(b)) = (snap_to_stroke(img, k, from, 6.0, colour), snap_to_stroke(img, k, to, 6.0, colour)) else {
        return Trace::default();
    };
    // over the box of the ends and 25 points around; again over a wider one when the path found runs along the
    // grid's edge or none is found (a curve that bulges out past its ends: a peak between them)
    let mut found = Trace::default();
    for margin in [25.0, 60.0, 120.0] {
        let (t, at_edge) = between_within(img, k, a, b, skip, colour, margin);
        if !t.path.is_empty() {
            found = t;
            if !at_edge {
                break;
            }
        }
    }
    found
}

/// [`trace_between`] over the box of the ends `a`, `b` (on ink already) and `margin` points around: the path (empty
/// when there is none), and whether it runs along the grid's edge (it may have been kept in by it).
fn between_within(img: &crate::PageImage, k: f32, a: (f32, f32), b: (f32, f32), skip: &[crate::Rect], colour: Colour, margin: f32) -> (Trace, bool) {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    // the grid: half a point a cell
    const CELL: f32 = 0.5;
    let (x0, y0) = (a.0.min(b.0) - margin, a.1.min(b.1) - margin);
    let (w, h) = ((((a.0 - b.0).abs() + 2.0 * margin) / CELL) as usize + 1, (((a.1 - b.1).abs() + 2.0 * margin) / CELL) as usize + 1);
    let at = |i: usize, j: usize| (x0 + i as f32 * CELL, y0 + j as f32 * CELL);
    // the words of the page count as paper
    let sum = InkSum::without(img, ((x0 * k) as i64 - 4, (y0 * k) as i64 - 4, ((x0 + w as f32 * CELL) * k) as i64 + 4, ((y0 + h as f32 * CELL) * k) as i64 + 4), colour, skip, k);
    // the square each spot of ink is read in: as wide as the curve at its ends, so a thin line (an arrow's, a grid's)
    // has little ink in it and costs more than the curve
    // (the narrower end: where curves run together an end's stroke is theirs together)
    let stroke = stroke_at(img, k, (a.0 * k, a.1 * k), colour).min(stroke_at(img, k, (b.0 * k, b.1 * k), colour));
    let r = (((stroke.clamp(0.5, 2.5) * k - 1.0) / 2.0).round() as i64).max(1);
    let stroke_px = stroke.clamp(0.5, 2.5) * k;
    // the 16 ways, in order round the circle; a way and its opposite lie along one of 8 orientations
    const WAYS: [(i32, i32); 16] = [(1, 0), (2, 1), (1, 1), (1, 2), (0, 1), (-1, 2), (-1, 1), (-2, 1), (-1, 0), (-2, -1), (-1, -1), (-1, -2), (0, -1), (1, -2), (1, -1), (2, -1)];
    // the gaps of the dashed and dotted curves in the grid (`dashes::dash_rows`: rows of short strokes alike, and a
    // row's free end on to other ink): a cell within half a point of a gap, for a step along an orientation within 25
    // degrees of the gap's
    let mut on_gap = vec![false; w * h * 8];
    let area = crate::Rect { x0, y0, x1: x0 + w as f32 * CELL, y1: y0 + h as f32 * CELL };
    for (p, q) in crate::dashes::bridges(&crate::dashes::dash_rows(img, k, area, colour, skip, stroke)) {
        let l = (q.0 - p.0).hypot(q.1 - p.1);
        if l < 1e-3 {
            continue;
        }
        let (ux, uy) = ((q.0 - p.0) / l, (q.1 - p.1) / l);
        let along: Vec<usize> = (0..8)
            .filter(|&o| {
                let d = ((WAYS[o].1 as f32).atan2(WAYS[o].0 as f32) - uy.atan2(ux)).rem_euclid(std::f32::consts::PI);
                d.min(std::f32::consts::PI - d) <= 25f32.to_radians()
            })
            .collect();
        for s in 0..=((l + 1.0) / 0.25).ceil() as i32 {
            let t = -0.5 + s as f32 * 0.25;
            let (x, y) = (p.0 + ux * t, p.1 + uy * t);
            let (ci, cj) = (((x - x0) / CELL).round() as i64, ((y - y0) / CELL).round() as i64);
            for (i, j) in (ci - 1..=ci + 1).flat_map(|i| (cj - 1..=cj + 1).map(move |j| (i, j))) {
                if i >= 0 && j >= 0 && (i as usize) < w && (j as usize) < h && (x0 + i as f32 * CELL - x).hypot(y0 + j as f32 * CELL - y) <= 0.5 {
                    for &o in &along {
                        on_gap[(j as usize * w + i as usize) * 8 + o] = true;
                    }
                }
            }
        }
    }
    // the cost of a cell for a step along an orientation, by the ink in a square as wide as the curve there and
    // along the way
    let cost: Vec<f32> = (0..w * h * 8)
        .map(|c| {
            let (cell, o) = (c / 8, c % 8);
            let (x, y) = at(cell % w, cell / w);
            let (dx, dy) = WAYS[o];
            let n = ((dx * dx + dy * dy) as f32).sqrt();
            let (ux, uy) = (dx as f32 / n * 0.5, dy as f32 / n * 0.5);
            let ink = |s: i32| sum.share((x + ux * s as f32) * k, (y + uy * s as f32) * k, r);
            // on paper or at the end of a dash: a gap of a dashed curve, along it, is as cheap as ink, so a dashed curve
            // costs no more than a solid one (which of them the path takes is for the bends to tell); other paper
            // dearer than any ink, so the path does not cut across from one curve to another
            let gap: f32 = if on_gap[c] { 1.0 } else { 20.0 };
            if ink(0) > 0.15 {
                // on ink: a line thinner than the curve (an arrow's, a grid's) costs more by how much thinner it is
                // across the way (its run of ink through the cell, square to the way: a grid line half as wide as
                // the curve costs 5 times as much, so the path does not cut under a peak along it); and a little more
                // off the middle of the stroke (a narrow square)
                let (cx, cy) = (x * k, y * k);
                let (px, py) = (-uy * 2.0, ux * 2.0);
                let on = |t: f32| sum.share(cx + px * t, cy + py * t, 0) > 0.0;
                let width = (-3..=3).map(|t| t as f32 * 0.5).filter(|&t| on(t)).min_by(|a, b| a.abs().total_cmp(&b.abs())).map_or(0.0, |t0| {
                    let limit = 2.0 * stroke_px;
                    let run = |dir: f32| (1..).map(|n| t0 + dir * n as f32 * 0.5).take_while(|&t| (t - t0).abs() <= limit && on(t)).count();
                    (1 + run(1.0) + run(-1.0)) as f32 * 0.5
                });
                let thin = 1.0 - (width / (0.7 * stroke_px)).min(1.0);
                let middle = sum.share(cx, cy, (r / 3).max(1));
                gap.min(1.0 + 8.0 * thin + (1.0 - (middle / 0.5).min(1.0)))
            } else {
                gap
            }
        })
        .collect();
    // the path's heading in 32 steps of 11.25 degrees: an even one goes the way half of it, an odd one either way
    // beside it (a line between two ways is drawn by going them by turns, at no cost); a change of heading costs
    // 1.5 a step, two steps at once 6: a curve bending slowly costs little, going over to another line at a corner
    // or a crossing much
    const HEADS: usize = 32;
    let turn = [0.0f32, 1.5, 6.0];
    let cell_of = |p: (f32, f32)| ((((p.0 - x0) / CELL).round() as usize).min(w - 1), (((p.1 - y0) / CELL).round() as usize).min(h - 1));
    let (sa, sb) = (cell_of(a), cell_of(b));
    let idx = |i: usize, j: usize, d: usize| (j * w + i) * HEADS + d;
    let step_cost = |s: usize, n: usize, e: usize, extra: &[f32]| {
        let (c0, c1) = (s / HEADS, n / HEADS);
        let (dx, dy) = WAYS[e];
        let dh = ((n % HEADS) as i32 - (s % HEADS) as i32 + HEADS as i32 / 2).rem_euclid(HEADS as i32) - HEADS as i32 / 2;
        let more = |c: usize| extra.get(c).copied().unwrap_or(0.0);
        ((dx * dx + dy * dy) as f32).sqrt() * (cost[c0 * 8 + e % 8] + more(c0) + cost[c1 * 8 + e % 8] + more(c1)) / 2.0 + turn[dh.unsigned_abs().min(2) as usize]
    };
    // the cheapest way from a to b (costs `extra` more a cell): its states (cell and heading) in order, and the way
    // each was come by
    let search = |extra: &[f32]| -> Option<(Vec<usize>, Vec<u8>)> {
        let mut best = vec![f32::INFINITY; w * h * HEADS];
        let mut back = vec![u32::MAX; w * h * HEADS];
        let mut came = vec![0u8; w * h * HEADS];
        let mut heap = BinaryHeap::new();
        // costs as integers for the heap (thousandths)
        let key = |c: f32| (c * 1000.0) as u64;
        for d in 0..HEADS {
            best[idx(sa.0, sa.1, d)] = 0.0;
            heap.push(Reverse((0u64, idx(sa.0, sa.1, d) as u32)));
        }
        let mut end = None;
        while let Some(Reverse((c, s))) = heap.pop() {
            let s = s as usize;
            let here = best[s];
            if key(here) < c {
                continue;
            }
            let (cell, d) = (s / HEADS, s % HEADS);
            let (i, j) = (cell % w, cell / w);
            if (i, j) == sb {
                end = Some(s);
                break;
            }
            for dh in -2i32..=2 {
                let nh = (d as i32 + dh).rem_euclid(HEADS as i32) as usize;
                let ways = if nh.is_multiple_of(2) { [nh / 2, nh / 2] } else { [nh / 2, (nh / 2 + 1) % 16] };
                for e in ways {
                    let (dx, dy) = WAYS[e];
                    let (ni, nj) = (i as i32 + dx, j as i32 + dy);
                    if ni < 0 || nj < 0 || ni >= w as i32 || nj >= h as i32 {
                        continue;
                    }
                    // the step costs its length by the cost along its way at both its ends
                    let n = idx(ni as usize, nj as usize, nh);
                    let c2 = here + step_cost(s, n, e, extra);
                    if c2 < best[n] {
                        best[n] = c2;
                        back[n] = s as u32;
                        came[n] = e as u8;
                        heap.push(Reverse((key(c2), n as u32)));
                    }
                }
            }
        }
        let mut s = end?;
        let (mut states, mut ways) = (vec![], vec![]);
        loop {
            states.push(s);
            ways.push(came[s]);
            if back[s] == u32::MAX {
                break;
            }
            s = back[s] as usize;
        }
        states.reverse();
        ways.reverse();
        Some((states, ways))
    };
    // the cost so far at each state of a way, at the costs without `extra`
    let costs_along = |states: &[usize], ways: &[u8]| -> Vec<f32> {
        let mut sum = vec![0.0f32];
        for n in 1..states.len() {
            sum.push(sum[n - 1] + step_cost(states[n - 1], states[n], ways[n] as usize, &[]));
        }
        sum
    };
    // ink 2 to 5 points on from `q` along `d`, within half a point and 0.15 of the way on across it (the way is
    // measured over a short stretch, a little off)
    let goes_on = |q: (f32, f32), d: (f32, f32)| {
        let l = d.0.hypot(d.1).max(1e-6);
        let (ux, uy) = (d.0 / l, d.1 / l);
        let inked = (0..=12).filter(|&s| {
            let t = 2.0 + s as f32 * 0.25;
            let n = ((0.5 + 0.15 * t) / 0.25) as i32;
            (-n..=n).any(|j| sum.share((q.0 + ux * t - uy * j as f32 * 0.25) * k, (q.1 + uy * t + ux * j as f32 * 0.25) * k, 0) > 0.0)
        });
        inked.count() * 100 >= 13 * 85
    };
    // whether a way is a curve: not on paper (but a gap of a dashed curve) for more than 6 tenths of its length or for
    // more than 8 points at a stretch (a gap of a dashed curve is shorter); and no sharp bend (more than 40 degrees
    // between the chords 4 points before and after) where the line it came along goes on straight, or the line it
    // leaves along came in straight (ink on 85 in 100 of the way 2 to 5 points on): there it went over from one line
    // to another at a crossing, the ends are on curves apart. A bend with paper ahead is the curve's own (a peak, a
    // knee). (not within 4 points of an end: no chord to measure)
    let chord = 8;
    let is_curve = |states: &[usize], ways: &[u8]| {
        let on_paper: Vec<bool> = states.iter().zip(ways).map(|(&s, &e)| cost[(s / HEADS) * 8 + e as usize % 8] > 6.0).collect();
        let longest = on_paper.split(|&p| !p).map(<[bool]>::len).max().unwrap_or(0);
        if on_paper.iter().filter(|&&p| p).count() * 10 > states.len() * 6 || longest as f32 * CELL > 8.0 {
            return false;
        }
        let pts: Vec<(f32, f32)> = states.iter().map(|&s| at((s / HEADS) % w, (s / HEADS) / w)).collect();
        (chord..pts.len().saturating_sub(chord)).all(|i| {
            let (p, q, r) = (pts[i - chord], pts[i], pts[i + chord]);
            let (u, v) = ((q.0 - p.0, q.1 - p.1), (r.0 - q.0, r.1 - q.1));
            let cos = (u.0 * v.0 + u.1 * v.1) / (u.0.hypot(u.1) * v.0.hypot(v.1)).max(1e-6);
            // the ways in and out away from the bend (the bend rounds the chords near it)
            let (m0, m1) = (pts[i - chord / 2], pts[i + chord / 2]);
            let (win, wout) = ((m0.0 - p.0, m0.1 - p.1), (r.0 - m1.0, r.1 - m1.1));
            cos >= 40f32.to_radians().cos() || !(goes_on(q, win) || goes_on(q, (-wout.0, -wout.1)))
        })
    };
    let Some((states, ways)) = search(&[]) else { return (Trace::default(), false) };
    let at_edge = states.iter().any(|&s| {
        let (i, j) = ((s / HEADS) % w, (s / HEADS) / w);
        i == 0 || j == 0 || i + 1 == w || j + 1 == h
    });
    if !is_curve(&states, &ways) {
        return (Trace::default(), false);
    }
    let pts: Vec<(f32, f32)> = states.iter().map(|&s| at((s / HEADS) % w, (s / HEADS) / w)).collect();
    // the second best way: the cheapest that keeps off this one (its cells and a point round them cost 6 more);
    // where it leaves this one by more than 1.5 points for 5 points at least and is a curve too, costing at most
    // 1.3 times as much (and 2) as this one between the same places, which line the ends are on is in doubt there
    // (two curves crossing at a slant twice, or touching, so the path could go along either between)
    let mut extra = vec![0.0f32; w * h];
    let mut near = vec![false; w * h];
    for &s in &states {
        let (ci, cj) = (((s / HEADS) % w) as i64, ((s / HEADS) / w) as i64);
        for (i, j) in (ci - 3..=ci + 3).flat_map(|i| (cj - 3..=cj + 3).map(move |j| (i, j))) {
            if i >= 0 && j >= 0 && (i as usize) < w && (j as usize) < h {
                let d2 = (i - ci) * (i - ci) + (j - cj) * (j - cj);
                if d2 <= 4 {
                    extra[j as usize * w + i as usize] = 6.0;
                }
                if d2 <= 9 {
                    near[j as usize * w + i as usize] = true;
                }
            }
        }
    }
    let mut doubtful = vec![];
    if let Some((s2, w2)) = search(&extra).filter(|(s2, w2)| is_curve(s2, w2)) {
        let (c1, c2) = (costs_along(&states, &ways), costs_along(&s2, &w2));
        let far: Vec<bool> = s2.iter().map(|&s| !near[s / HEADS]).collect();
        let mut n = 0;
        while n < far.len() {
            if !far[n] {
                n += 1;
                continue;
            }
            let start = n;
            while n < far.len() && far[n] {
                n += 1;
            }
            let (l, r) = (start.saturating_sub(1), n.min(far.len() - 1));
            // the same places on this way: its states nearest where the other leaves and comes back
            let p2 = |m: usize| at((s2[m] / HEADS) % w, (s2[m] / HEADS) / w);
            // (not where it leaves or comes back within 4 points of an end: curves meet at the ends, the doubt is
            // only which the click meant)
            let by_end = |q: (f32, f32)| [a, b].iter().any(|e| (e.0 - q.0).hypot(e.1 - q.1) < 4.0);
            if (r - l) as f32 * CELL < 5.0 || by_end(p2(l)) || by_end(p2(r)) {
                continue;
            }
            let nearest = |q: (f32, f32)| (0..pts.len()).min_by(|&x, &y| (pts[x].0 - q.0).hypot(pts[x].1 - q.1).total_cmp(&(pts[y].0 - q.0).hypot(pts[y].1 - q.1))).unwrap_or(0);
            let (pl, pr) = (nearest(p2(l)), nearest(p2(r)));
            let here = (c1[pl.max(pr)] - c1[pl.min(pr)]).max(0.0);
            let other = c2[r] - c2[l];
            if other <= 1.3 * here + 2.0 {
                doubtful.push((l..=r).map(p2).collect::<Vec<_>>());
            }
        }
    }
    let mut path = pts;
    path[0] = a;
    if let Some(l) = path.last_mut() {
        *l = b;
    }
    // left to right by its ends, as a trace
    if path.first().zip(path.last()).is_some_and(|(f, l)| f.0 > l.0) {
        path.reverse();
    }
    (Trace { path, doubtful, ..Trace::default() }, at_edge)
}

fn trace_full(img: &crate::PageImage, px_per_pt: f32, seed: (f32, f32), skip: &[crate::Rect], given: Colour, cut: bool) -> Trace {
    let (sx, found) = crossings(img, px_per_pt, seed.0, seed.1 - 6.0, seed.1 + 6.0, skip, false, false, given, true);
    // nothing above or below the seed (beside a steep curve, or in a gap of a dashed one): from the nearest ink within
    // 6 points any way
    let (sx, found) = if found.is_empty() {
        let k = px_per_pt;
        let Some(q) = snap_to_ink(img, k, (seed.0 * k, seed.1 * k), 6.0, given) else { return Trace::default() };
        // (not shifted off it: next to the end of a dash the column with the least ink is the gap)
        crossings(img, px_per_pt, q.0 / k, q.1 / k - 6.0, q.1 / k + 6.0, skip, false, false, given, false)
    } else {
        (sx, found)
    };
    let Some(run) = found.into_iter().min_by(|a, b| ((a.0 + a.1) / 2.0 - seed.1).abs().total_cmp(&((b.0 + b.1) / 2.0 - seed.1).abs())) else { return Trace::default() };
    let sy = (run.0 + run.1) / 2.0;
    let colour = if given == Colour::Any { colour_at(img, px_per_pt, sx, sy) } else { given };
    // a steep curve at the seed (its run down the column much longer than across the row) is followed up and down
    let across = crossings(img, px_per_pt, sy, sx - 6.0, sx + 6.0, skip, true, true, colour, false).1.into_iter().find(|r| r.0 - 0.5 <= sx && sx <= r.1 + 0.5).map_or(f32::MAX, |r| r.1 - r.0);
    let steep = run.1 - run.0 > 2.0 * across + 1.0 / px_per_pt;
    let (mut a, mut merged) = follow(img, px_per_pt, (sx, sy), -1.0, steep, skip, colour);
    let (b, m) = follow(img, px_per_pt, (sx, sy), 1.0, steep, skip, colour);
    a.reverse();
    a.push((sx, sy));
    a.extend(b);
    merged.extend(m);
    // left to right by its ends (a steep start went up first)
    if a.first().zip(a.last()).is_some_and(|(f, l)| f.0 > l.0 || (f.0 == l.0 && f.1 < l.1)) {
        a.reverse();
    }
    let changes = style_changes(img, px_per_pt, &a, colour);
    let style_changes = changes.iter().map(|&i| a[i]).collect();
    if cut {
        // the seed's stretch: from the last change before it to the first after it
        let si = a.iter().position(|&p| p == (sx, sy)).unwrap_or(0);
        let lo = changes.iter().copied().filter(|&i| i < si).max().unwrap_or(0);
        let hi = changes.iter().copied().filter(|&i| i > si).min().unwrap_or(a.len() - 1);
        a = a[lo..=hi].to_vec();
    }
    let (x0, x1) = (a.first().map_or(0.0, |p| p.0) - 1e-3, a.last().map_or(0.0, |p| p.0) + 1e-3);
    let merged: Vec<_> = merged.into_iter().filter(|(p, q)| (x0..=x1).contains(&p.0) && (x0..=x1).contains(&q.0)).collect();
    let mut merged: Vec<_> = merged.into_iter().map(|(p, q)| if p.0 > q.0 { (q, p) } else { (p, q) }).collect();
    merged.sort_by(|p, q| p.0.0.total_cmp(&q.0.0));
    Trace { path: a, merged, style_changes, doubtful: vec![] }
}

/// Where a path changes between dashed and solid. The picture is looked at along the path itself, every quarter
/// point: a stretch of 0.6 to 6 points with no ink of the curve's colour within half a point across it (ink along it for
/// less than 1.5 points is a thin line crossing it) is a gap (a column scan misses the
/// gaps of a steep dashed curve: its stroke covers them). Gaps less than 10 points apart, three or more, make a dashed
/// stretch (from 5 points before its first gap to 5 after its last); ink without a break for 15 points or more is a
/// solid one. A change is where a dashed stretch meets a solid one (within 20 points): its index in the path.
fn style_changes(img: &crate::PageImage, px_per_pt: f32, path: &[(f32, f32)], colour: Colour) -> Vec<usize> {
    let mut s = vec![0.0f32];
    for w in path.windows(2) {
        s.push(s[s.len() - 1] + ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt());
    }
    let total = s.last().copied().unwrap_or(0.0);
    // ink on the path every quarter point (by its length along it), across it within half a point (the path runs off
    // the stroke's middle by that at times)
    let mut on: Vec<bool> = vec![];
    let mut j = 0usize;
    let mut d = 0.0f32;
    while d <= total && path.len() >= 2 {
        while j + 2 < s.len() && s[j + 1] < d {
            j += 1;
        }
        let f = if s[j + 1] > s[j] { ((d - s[j]) / (s[j + 1] - s[j])).clamp(0.0, 1.0) } else { 0.0 };
        let (x, y) = (path[j].0 + f * (path[j + 1].0 - path[j].0), path[j].1 + f * (path[j + 1].1 - path[j].1));
        let (tx, ty) = (path[j + 1].0 - path[j].0, path[j + 1].1 - path[j].1);
        let tl = tx.hypot(ty).max(1e-6);
        let (nx, ny) = (-ty / tl, tx / tl);
        on.push((-4..=4).any(|i| {
            let o = i as f32 * 0.125;
            ink_of(img, ((x + nx * o) * px_per_pt).floor() as i64, ((y + ny * o) * px_per_pt).floor() as i64, colour)
        }));
        d += 0.25;
    }
    // ink along the path for less than 1.5 points is a thin line across it (a black grid line through a gap, longer
    // along a steep path), not the curve: dashes are longer
    let mut i = 0;
    while i < on.len() {
        let e = (i..on.len()).find(|&e| !on[e]).unwrap_or(on.len());
        if e > i && (e - i) < 6 && i > 0 && e < on.len() {
            on[i..e].iter_mut().for_each(|v| *v = false);
        }
        i = e.max(i + 1);
    }
    // the gaps: 0.6 to 6 points without ink
    let mut gaps: Vec<f32> = vec![];
    let mut from = None::<usize>;
    for (i, &v) in on.iter().enumerate() {
        match (v, from) {
            (false, None) => from = Some(i),
            (true, Some(f0)) => {
                let len = (i - f0) as f32 * 0.25;
                if (0.6..=6.0).contains(&len) {
                    gaps.push((f0 + i) as f32 * 0.125);
                }
                from = None;
            }
            _ => {}
        }
    }
    // the dashed stretches along the path (from, to)
    let mut dashed: Vec<(f32, f32, usize)> = vec![];
    for &g in &gaps {
        match dashed.last_mut() {
            Some(d) if g - d.1 < 10.0 => {
                d.1 = g;
                d.2 += 1;
            }
            _ => dashed.push((g, g, 1)),
        }
    }
    let dashed: Vec<(f32, f32)> = dashed.into_iter().filter(|d| d.2 >= 3).map(|d| ((d.0 - 5.0).max(0.0), (d.1 + 5.0).min(total))).collect();
    // solid: ink without a break for 15 points or more (a stretch with no ink at all is the path off its line, not
    // a solid one)
    let mut solid: Vec<(f32, f32)> = vec![];
    let mut i = 0;
    while i < on.len() {
        let e = (i..on.len()).find(|&e| !on[e]).unwrap_or(on.len());
        if e > i && (e - i) as f32 * 0.25 >= 15.0 {
            solid.push((i as f32 * 0.25, e as f32 * 0.25));
        }
        i = e.max(i + 1);
    }
    let at = |d: f32| s.partition_point(|&x| x < d).min(path.len().saturating_sub(1));
    // a change: a dashed stretch that ends where a solid one starts, or starts where one ends (within 20 points: in
    // between, where the dashed curve runs into the solid line, a gap may still show)
    let mut out = vec![];
    for sl in &solid {
        if dashed.iter().any(|d| d.1 <= sl.0 + 6.0 && d.1 >= sl.0 - 20.0) {
            out.push(at(sl.0));
        }
        if dashed.iter().any(|d| d.0 >= sl.1 - 6.0 && d.0 <= sl.1 + 20.0) {
            out.push(at(sl.1));
        }
    }
    out.sort();
    out.dedup();
    out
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

/// How far ink of `colour` runs along the pixel row (or column, `vertical`) through page point (x, y), both ways
/// together (page points; gaps of 2 pixels allowed), up to `cap` points each way.
fn line_extent(img: &crate::PageImage, px_per_pt: f32, x: f32, y: f32, colour: Colour, cap: f32, vertical: bool) -> f32 {
    let (cx, cy, cap) = ((x * px_per_pt).round() as i64, (y * px_per_pt).round() as i64, (cap * px_per_pt) as i64);
    let reach = |dir: i64| {
        let (mut l, mut gap) = (0i64, 0);
        while gap <= 2 && l.abs() <= cap {
            l += dir;
            let hit = if vertical { ink_of(img, cx, cy + l, colour) } else { ink_of(img, cx + l, cy, colour) };
            gap = if hit { 0 } else { gap + 1 };
        }
        l.abs() - gap as i64
    };
    (reach(-1) + reach(1)) as f32 / px_per_pt
}

/// One side of [`trace_curve`]: from `start`, not including it, towards `dir` along x (+1 right, -1 left), or along y
/// when `steep` (+1 down). The curve is followed in steps of half a point along whichever axis it runs more along
/// (a diode's forward curve stands nearly upright at the bottom and leans over at the top): each step scans across
/// the curve around the place its slope so far predicts. A run much thinner than the curve's own stroke (a label's
/// arrow, a hairline) is not the curve; a gap (a dashed curve) is crossed along the slope for up to 6 points; a run
/// much wider than the stroke (another curve over this one) is crossed along the slope for up to 40 points, as long as
/// it covers the prediction, and returned as a merged stretch.
fn follow(img: &crate::PageImage, px_per_pt: f32, start: (f32, f32), dir: f32, steep: bool, skip: &[crate::Rect], colour: Colour) -> (Vec<(f32, f32)>, Vec<((f32, f32), (f32, f32))>) {
    const STEP: f32 = 0.5;
    const MAX_GAP: f32 = 6.0;
    const MAX_MERGED: f32 = 40.0;
    // a line of the curve's colour this long is a frame or grid line, not the curve
    const FRAME: f32 = 100.0;
    let (page_w, page_h) = (img.width as f32 / px_per_pt, img.height as f32 / px_per_pt);
    // (u, v): along the steps and across them; (x, y) when flat, (y, x) when steep
    let mut steep = steep;
    let uv = |p: (f32, f32), steep: bool| if steep { (p.1, p.0) } else { p };
    let xy = |u: f32, v: f32, steep: bool| if steep { (v, u) } else { (u, v) };
    let (mut du, mut slope) = (dir, None::<f32>);
    let (mut lu, mut lv) = uv(start, steep);
    let mut probe = lu;
    let mut out: Vec<(f32, f32)> = vec![];
    let mut merged_spans = vec![];
    let mut merged_from: Option<(f32, f32)> = None;
    let mut on_line = 0;
    // the way the trace goes over its last 4 points (page x, y)
    let mut heading: Option<(f32, f32)> = None;
    // the curve's own stroke across it (page points), from the runs taken so far
    let mut strokes: Vec<f32> = vec![];
    let px = 1.0 / px_per_pt;
    loop {
        probe += du * STEP;
        let limit = if steep { page_h } else { page_w };
        if probe < 0.0 || probe > limit {
            break;
        }
        let s = slope.unwrap_or(0.0);
        let pred = lv + s * (probe - lu);
        // wide enough for the step's rise on a slanting stretch, and for the first step (no slope known yet)
        let w = (3.0 + s.abs() * (probe - lu).abs() * 2.0).min(40.0) + if slope.is_none() { 3.0 } else { 0.0 };
        let scan = |keep_thin: bool| crossings(img, px_per_pt, probe, pred - w, pred + w, skip, steep, keep_thin, colour, false).1;
        // a steep stretch that is thin and nearly upright for 15 points looks like a grid line to the scan: looked for
        // again keeping thin lines
        let mut found = scan(false);
        if found.is_empty() {
            found = scan(true);
        }
        let stroke = {
            let mut t = strokes.clone();
            t.sort_by(f32::total_cmp);
            (t.len() >= 5).then(|| t[t.len() / 2])
        };
        let norm = (1.0 + s * s).sqrt();
        // a run much thinner than the stroke: an arrow or a hairline crossing, not this curve
        let thin = |r: &(f32, f32)| stroke.is_some_and(|t| t > 3.0 * px && (r.1 - r.0 + px) * 2.2 < t * norm);
        let dist = |r: &(f32, f32)| if r.0 <= pred && pred <= r.1 { 0.0 } else { (r.0 - pred).abs().min((r.1 - pred).abs()) };
        // once the curve's slope and stroke are known, a run off the prediction by more than about a stroke is another
        // line beside it (the next curve, seen through a gap of a dashed one), not this one; the further the trace has
        // gone without ink, the more room
        let off = |r: &(f32, f32)| slope.is_some() && stroke.is_some_and(|t| dist(r) > 0.75 * t * norm + 0.5 + 0.15 * (probe - lu).abs());
        let near = found.iter().copied().filter(|r| !thin(r) && !off(r)).min_by(|a, b| dist(a).total_cmp(&dist(b)));
        // a run filling the whole window says nothing about where the curve is (a steep stretch, a grid line along it)
        let fills = |r: &(f32, f32)| r.0 <= pred - w + px && r.1 >= pred + w - px;
        // a run wider than the stroke: this curve and another line running into it (a crossing, an arrowhead on it, two
        // curves drawn over each other). Where the curve is in it cannot be told: the trace goes on as predicted
        let tn = stroke.map(|t| t * norm);
        let wide = |r: &(f32, f32)| slope.is_some() && tn.is_some_and(|tn| r.1 - r.0 > 1.4 * tn + 2.0 * px);
        let Some(run) = near.filter(|r| !fills(r) && !wide(r)) else {
            let riding = near.is_some_and(|r| fills(&r) || wide(&r));
            if riding && merged_from.is_none() && !out.is_empty() {
                merged_from = Some(xy(lu, lv, steep));
            }
            let gap = (probe - lu).abs();
            if gap > if riding { MAX_MERGED } else { MAX_GAP } {
                break;
            }
            continue;
        };
        let nv = (run.0 + run.1) / 2.0;
        // the lines within a point of the centre: a curve merged into the frame has its centre beside the frame's line
        let (fx, fy) = xy(probe, nv, steep);
        let along_line = (-2..=2).any(|d| {
            let (ox, oy) = if steep { (fx + d as f32 * 0.5, fy) } else { (fx, fy + d as f32 * 0.5) };
            line_extent(img, px_per_pt, ox, oy, colour, FRAME, steep) >= FRAME
        });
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
        let p = xy(probe, nv, steep);
        // a reading that would take the trace back the way it came (an arrowhead or a label's leader beside a gap of a
        // dashed curve) is not the curve: crossed like a gap
        if let Some(h) = heading {
            let back = out.iter().rev().find(|q| ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt() >= 2.0).copied().unwrap_or(start);
            let (dx, dy) = (p.0 - back.0, p.1 - back.1);
            if dx * h.0 + dy * h.1 < 0.0 {
                if (probe - lu).abs() > MAX_GAP {
                    break;
                }
                continue;
            }
        }
        (lu, lv) = (probe, nv);
        // a stretch run together with another line, longer than a crossing
        if let Some(from) = merged_from.take() {
            if ((from.0 - p.0).powi(2) + (from.1 - p.1).powi(2)).sqrt() > 3.0 {
                merged_spans.push((from, p));
            }
        }
        out.push(p);
        strokes.push((run.1 - run.0 + px) / norm);
        if strokes.len() > 40 {
            strokes.remove(0);
        }
        // the slope over the last 4 points of the path: where two curves run together for a moment (their runs merge
        // into one), the centre wanders, and a slope from the last step alone would take the other curve's way
        let (x, y) = p;
        let back = out.iter().rev().find(|q| ((q.0 - x).powi(2) + (q.1 - y).powi(2)).sqrt() >= 4.0).copied().unwrap_or(start);
        let (dx, dy) = (x - back.0, y - back.1);
        if dx.abs().max(dy.abs()) > 0.1 {
            // the axis it runs more along: switched with a margin, so a 45° stretch does not flip at every step
            // (the stroke is measured across the curve, so it carries over)
            if !steep && dy.abs() > 1.5 * dx.abs() {
                steep = true;
            } else if steep && dx.abs() > 1.5 * dy.abs() {
                steep = false;
            }
            heading = Some((dx, dy));
            let (pu, pv) = uv((dx, dy), steep);
            du = pu.signum();
            (lu, lv) = uv(p, steep);
            probe = lu;
            slope = Some((pv / pu).clamp(-20.0, 20.0));
        }
    }
    (out, merged_spans)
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

/// A smooth curve through `knots` (page points: the two ends, and any points between), each piece a cubic Hermite
/// curve whose tangent at a knot (its direction and length) is half the step from the knot before to the one after
/// (Catmull-Rom); `per` points on each piece, the last knot included.
pub fn hermite(knots: &[(f32, f32)], per: usize) -> Vec<(f32, f32)> {
    if knots.len() < 2 {
        return knots.to_vec();
    }
    let n = knots.len();
    let tangent = |i: usize| {
        let (a, b) = (knots[i.saturating_sub(1)], knots[(i + 1).min(n - 1)]);
        let s = if i == 0 || i == n - 1 { 1.0 } else { 0.5 };
        ((b.0 - a.0) * s, (b.1 - a.1) * s)
    };
    let mut out = vec![];
    for i in 0..n - 1 {
        let (p0, p1, m0, m1) = (knots[i], knots[i + 1], tangent(i), tangent(i + 1));
        for j in 0..per {
            let t = j as f32 / per as f32;
            let (t2, t3) = (t * t, t * t * t);
            let (h00, h10, h01, h11) = (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, -2.0 * t3 + 3.0 * t2, t3 - t2);
            out.push((h00 * p0.0 + h10 * m0.0 + h01 * p1.0 + h11 * m1.0, h00 * p0.1 + h10 * m0.1 + h01 * p1.1 + h11 * m1.1));
        }
    }
    out.push(knots[n - 1]);
    out
}

/// The share of ink (of `colour`) in squares of the page picture, quickly: a running sum over a box of it.
struct InkSum {
    x0: i64,
    y0: i64,
    w: usize,
    h: usize,
    sum: Vec<u32>,
}

impl InkSum {
    fn new(img: &crate::PageImage, b: (i64, i64, i64, i64), colour: Colour) -> Self {
        Self::without(img, b, colour, &[], 1.0)
    }

    /// [`Self::new`] with the ink inside rectangles `skip` (page points, `px_per_pt` pixels each) left out.
    fn without(img: &crate::PageImage, b: (i64, i64, i64, i64), colour: Colour, skip: &[crate::Rect], px_per_pt: f32) -> Self {
        let (x0, y0) = (b.0.max(0), b.1.max(0));
        let (x1, y1) = (b.2.min(img.width as i64), b.3.min(img.height as i64));
        let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
        let mut out = vec![false; w * h];
        for s in skip {
            let cl = |v: f32, lo: i64, m: usize| ((v * px_per_pt).floor() as i64 - lo).clamp(0, m as i64) as usize;
            for y in cl(s.y0, y0, h)..cl(s.y1, y0, h) {
                out[y * w + cl(s.x0, x0, w)..y * w + cl(s.x1, x0, w)].fill(true);
            }
        }
        let mut sum = vec![0u32; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = 0;
            for x in 0..w {
                row += (!out[y * w + x] && ink_of(img, x0 + x as i64, y0 + y as i64, colour)) as u32;
                sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1] + row;
            }
        }
        InkSum { x0, y0, w, h, sum }
    }

    /// Share of ink in the square of half side `r` pixels around pixel (x, y).
    fn share(&self, x: f32, y: f32, r: i64) -> f32 {
        // pixel j covers [j, j + 1)
        let (cx, cy) = (x.floor() as i64 - self.x0, y.floor() as i64 - self.y0);
        let cl = |v: i64, m: usize| v.clamp(0, m as i64) as usize;
        let (a, b) = (cl(cx - r, self.w), cl(cx + r + 1, self.w));
        let (c, d) = (cl(cy - r, self.h), cl(cy + r + 1, self.h));
        let s = |x: usize, y: usize| self.sum[y * (self.w + 1) + x] as i64;
        let ink = s(b, d) - s(a, d) - s(b, c) + s(a, c);
        ink as f32 / ((2 * r + 1) * (2 * r + 1)) as f32
    }
}

/// [`hermite`] with the tangent at each knot given (its direction and length, page points per piece).
pub fn hermite_with(knots: &[(f32, f32)], tangents: &[(f32, f32)], per: usize) -> Vec<(f32, f32)> {
    let mut out = vec![];
    for i in 0..knots.len().saturating_sub(1) {
        let (p0, p1, m0, m1) = (knots[i], knots[i + 1], tangents[i], tangents[i + 1]);
        for j in 0..per {
            let t = j as f32 / per as f32;
            let (t2, t3) = (t * t, t * t * t);
            let (h00, h10, h01, h11) = (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, -2.0 * t3 + 3.0 * t2, t3 - t2);
            out.push((h00 * p0.0 + h10 * m0.0 + h01 * p1.0 + h11 * m1.0, h00 * p0.1 + h10 * m0.1 + h01 * p1.1 + h11 * m1.1));
        }
    }
    out.extend(knots.last());
    out
}

/// A smooth curve laid on the ink of a curve of the picture, from a few rough `knots` (page points: the two ends and
/// any points between, by hand or from a trace). Through each knot the curve has a tangent vector; the curve between
/// two knots is the cubic [`hermite_with`] of their positions and vectors. Knot by knot, its position across the
/// curve, its vector's direction and its length are moved to where the two pieces beside it lie most on ink. A piece
/// that lies on ink less than 6 tenths as much as the middle one (a sharp corner of a curve drawn as straight lines)
/// gets a knot in its middle, and is fitted again (twice at most). With few knots, each piece is pulled by the ink along all its length: gaps of a dashed curve,
/// a line crossing it and an arrowhead beside it each pull at a short stretch of it only.
///
/// `reach`: how far off (points) the rough knots may be: 4 for points placed by eye, 1 for a trace. Each knot is
/// first put on the nearest ink within that (the middle of the stroke there), and from there moves a point at most:
/// which line a knot is on is decided by nearness, not by ink, which would pull a dashed curve over to a solid line
/// beside it (more ink) when the knot is a little off. A knot in a gap of a dashed curve, with no ink near, stays.
pub fn fit_curve(img: &crate::PageImage, px_per_pt: f32, knots: &[(f32, f32)], colour: Colour, reach: f32) -> Vec<(f32, f32)> {
    fit_from(img, px_per_pt, knots, None, colour, reach)
}

/// A trace laid again as one smooth curve on the ink ([`fit_curve`]), with few knots: the shape first from the trace
/// itself, its two ends and the vectors there that bring the curve between them nearest to the trace (least squares);
/// where the trace is more than 3 points off that, a knot at the point furthest off, and the same on each side (5 knots
/// at most: a curve of a data sheet bends once or twice). Then
/// the knots and vectors are moved onto the ink, a point at most: a stretch where the trace went astray (onto an
/// arrowhead, along the edge of a crossing line) does not bend the curve, which holds its shape from the rest.
pub fn fit_trace(img: &crate::PageImage, px_per_pt: f32, path: &[(f32, f32)], colour: Colour) -> Vec<(f32, f32)> {
    if path.len() < 3 {
        return path.to_vec();
    }
    let mut cuts = vec![0, path.len() - 1];
    loop {
        let mut worst: Option<(f32, usize)> = None;
        for w in cuts.windows(2) {
            let (_, dev) = hermite_through(&path[w[0]..=w[1]]);
            if let Some((d, j)) = dev
                && d > 3.0
                && j > 0
                && j < w[1] - w[0]
                && worst.is_none_or(|x| d > x.0)
            {
                worst = Some((d, w[0] + j));
            }
        }
        match worst {
            Some((_, j)) if cuts.len() < 5 => {
                cuts.push(j);
                cuts.sort();
            }
            _ => break,
        }
    }
    let knots: Vec<(f32, f32)> = cuts.iter().map(|&i| path[i]).collect();
    // the vector at each knot: from the pieces beside it (the mean where there are two)
    let mut m = vec![(0.0f32, 0.0f32); knots.len()];
    let mut count = vec![0.0f32; knots.len()];
    for (i, w) in cuts.windows(2).enumerate() {
        let (ms, _) = hermite_through(&path[w[0]..=w[1]]);
        for (j, v) in [(i, ms.0), (i + 1, ms.1)] {
            m[j] = (m[j].0 + v.0, m[j].1 + v.1);
            count[j] += 1.0;
        }
    }
    let m: Vec<(f32, f32)> = m.iter().zip(&count).map(|(v, c)| (v.0 / c, v.1 / c)).collect();
    fit_from(img, px_per_pt, &knots, Some(&m), colour, 1.0)
}

/// The nearest ink of `colour` to pixel point `q` within `reach` points, put in the middle of its stroke: the mean of
/// the ink in a square of 1 point around the nearest ink pixel (in pixels). None when there is no ink that near.
/// The nearest point on a curve's stroke to page point `q` within `reach` points: the nearest ink whose stroke is at
/// least 6 tenths as wide as the widest within reach (so a click beside a curve goes to it, not to a thin grid line or
/// an arrow's line nearer to it).
fn snap_to_stroke(img: &crate::PageImage, k: f32, q: (f32, f32), reach: f32, colour: Colour) -> Option<(f32, f32)> {
    let n = (reach / 0.25) as i32;
    let mut inks: Vec<(f32, (f32, f32))> = (-n..=n)
        .flat_map(|i| (-n..=n).map(move |j| (q.0 + i as f32 * 0.25, q.1 + j as f32 * 0.25)))
        .map(|p| ((p.0 - q.0).hypot(p.1 - q.1), p))
        .filter(|&(d, p)| d <= reach && ink_of(img, (p.0 * k).floor() as i64, (p.1 * k).floor() as i64, colour))
        .collect();
    inks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let widths: Vec<f32> = inks.iter().map(|&(_, p)| stroke_at(img, k, (p.0 * k, p.1 * k), colour)).collect();
    let widest = widths.iter().copied().fold(0.0f32, f32::max);
    inks.iter().zip(&widths).find(|(_, w)| **w >= 0.6 * widest).map(|((_, p), _)| *p)
}

/// [`stroke_at`] at page point `q`.
pub(crate) fn stroke_width_at(img: &crate::PageImage, k: f32, q: (f32, f32), colour: Colour) -> f32 {
    stroke_at(img, k, (q.0 * k, q.1 * k), colour)
}

/// The width of the stroke of ink through pixel `q` (points): the shortest run of ink through it over 8 ways.
fn stroke_at(img: &crate::PageImage, k: f32, q: (f32, f32), colour: Colour) -> f32 {
    let ink = |x: f32, y: f32| ink_of(img, x.floor() as i64, y.floor() as i64, colour);
    (0..8)
        .map(|o| {
            let a = o as f32 * std::f32::consts::PI / 8.0;
            let (ux, uy) = (a.cos() * 0.5, a.sin() * 0.5);
            let run = |s: f32| (1..(8.0 * k) as i32).take_while(|&n| ink(q.0 + ux * s * n as f32, q.1 + uy * s * n as f32)).count();
            (run(1.0) + run(-1.0) + 1) as f32 * 0.5 / k
        })
        .fold(f32::MAX, f32::min)
}

fn snap_to_ink(img: &crate::PageImage, k: f32, q: (f32, f32), reach: f32, colour: Colour) -> Option<(f32, f32)> {
    let r = (reach * k).ceil() as i64;
    let (cx, cy) = (q.0.floor() as i64, q.1.floor() as i64);
    let mut best: Option<(f32, i64, i64)> = None;
    for y in cy - r..=cy + r {
        for x in cx - r..=cx + r {
            let d = ((x as f32 + 0.5 - q.0).powi(2) + (y as f32 + 0.5 - q.1).powi(2)).sqrt();
            if d <= reach * k && best.is_none_or(|b| d < b.0) && ink_of(img, x, y, colour) {
                best = Some((d, x, y));
            }
        }
    }
    let (_, bx, by) = best?;
    let h = (k.round() as i64).max(1);
    let (mut sx, mut sy, mut n) = (0.0f32, 0.0f32, 0.0f32);
    for y in by - h..=by + h {
        for x in bx - h..=bx + h {
            if ink_of(img, x, y, colour) {
                sx += x as f32 + 0.5;
                sy += y as f32 + 0.5;
                n += 1.0;
            }
        }
    }
    Some((sx / n, sy / n))
}

/// The vectors at the two ends of `path` (page points) that bring the [`hermite_with`] piece between its ends nearest
/// to it (least squares, the path's points spread by their length along it), and how far off the furthest point of
/// the path is, with its index.
fn hermite_through(path: &[(f32, f32)]) -> (((f32, f32), (f32, f32)), Option<(f32, usize)>) {
    let (p0, p1) = (path[0], path[path.len() - 1]);
    let mut s = vec![0.0f32];
    for w in path.windows(2) {
        s.push(s[s.len() - 1] + (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1));
    }
    let total = s[s.len() - 1].max(1e-6);
    let basis = |t: f32| {
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, -2.0 * t3 + 3.0 * t2, t3 - t2)
    };
    let (mut a, mut b, mut c) = (0.0f64, 0.0f64, 0.0f64);
    let (mut rx, mut ry) = ((0.0f64, 0.0f64), (0.0f64, 0.0f64));
    for (q, &d) in path.iter().zip(&s) {
        let (h00, h10, h01, h11) = basis(d / total);
        let (ex, ey) = ((q.0 - h00 * p0.0 - h01 * p1.0) as f64, (q.1 - h00 * p0.1 - h01 * p1.1) as f64);
        a += (h10 * h10) as f64;
        b += (h10 * h11) as f64;
        c += (h11 * h11) as f64;
        rx = (rx.0 + h10 as f64 * ex, rx.1 + h11 as f64 * ex);
        ry = (ry.0 + h10 as f64 * ey, ry.1 + h11 as f64 * ey);
    }
    let det = a * c - b * b;
    let chord = (p1.0 - p0.0, p1.1 - p0.1);
    let (m0, m1) = if det.abs() < 1e-9 {
        (chord, chord)
    } else {
        let solve = |r: (f64, f64)| (((c * r.0 - b * r.1) / det) as f32, ((a * r.1 - b * r.0) / det) as f32);
        let (x, y) = (solve(rx), solve(ry));
        ((x.0, y.0), (x.1, y.1))
    };
    // the furthest point of the path from the piece
    let piece = hermite_with(&[p0, p1], &[m0, m1], 64);
    let dev = path
        .iter()
        .enumerate()
        .map(|(j, q)| (piece.iter().map(|c| (c.0 - q.0).hypot(c.1 - q.1)).fold(f32::MAX, f32::min), j))
        .max_by(|x, y| x.0.total_cmp(&y.0));
    ((m0, m1), dev)
}

fn fit_from(img: &crate::PageImage, px_per_pt: f32, knots: &[(f32, f32)], tangents: Option<&[(f32, f32)]>, colour: Colour, reach: f32) -> Vec<(f32, f32)> {
    if knots.len() < 2 {
        return knots.to_vec();
    }
    let k = px_per_pt;
    let mut p: Vec<(f32, f32)> = knots.iter().map(|q| (q.0 * k, q.1 * k)).collect();
    if reach > 1.0 {
        for q in p.iter_mut() {
            if let Some(s) = snap_to_ink(img, k, *q, reach, colour) {
                *q = s;
            }
        }
    }
    let reach = reach.min(1.0);
    let catmull = |p: &[(f32, f32)]| -> Vec<(f32, f32)> {
        let n = p.len();
        (0..n)
            .map(|i| {
                let (a, b) = (p[i.saturating_sub(1)], p[(i + 1).min(n - 1)]);
                let s = if i == 0 || i == n - 1 { 1.0 } else { 0.5 };
                ((b.0 - a.0) * s, (b.1 - a.1) * s)
            })
            .collect()
    };
    let mut m = match tangents {
        Some(t) => t.iter().map(|v| (v.0 * k, v.1 * k)).collect(),
        None => catmull(&p),
    };
    let margin = ((reach + 8.0) * k) as i64;
    let rough = hermite_with(&p, &m, 16);
    let (bx0, by0) = rough.iter().fold((f32::MAX, f32::MAX), |a, q| (a.0.min(q.0), a.1.min(q.1)));
    let (bx1, by1) = rough.iter().fold((f32::MIN, f32::MIN), |a, q| (a.0.max(q.0), a.1.max(q.1)));
    let sum = InkSum::new(img, (bx0 as i64 - margin, by0 as i64 - margin, bx1 as i64 + margin, by1 as i64 + margin), colour);
    // how much of piece i (knot i to i + 1) lies on ink: samples about every pixel
    let piece = |p: &[(f32, f32)], m: &[(f32, f32)], i: usize, r: i64| -> f32 {
        let len = (p[i + 1].0 - p[i].0).hypot(p[i + 1].1 - p[i].1);
        let per = (len as usize).clamp(4, 400);
        let pts = hermite_with(&p[i..=i + 1], &m[i..=i + 1], per);
        pts.iter().map(|q| sum.share(q.0, q.1, r)).sum::<f32>() / pts.len() as f32
    };
    // the same, weighted towards one end (knot i, or knot i + 1): how a knot's own
    // position and vector lie on ink, more than the far end of its pieces
    let piece_towards = |p: &[(f32, f32)], m: &[(f32, f32)], i: usize, r: i64, start: bool| -> f32 {
        let len = (p[i + 1].0 - p[i].0).hypot(p[i + 1].1 - p[i].1);
        let per = (len as usize).clamp(4, 400);
        let pts = hermite_with(&p[i..=i + 1], &m[i..=i + 1], per);
        let (mut s, mut w) = (0.0, 0.0);
        for (j, q) in pts.iter().enumerate() {
            // by the length along the piece from the knot: half at 5 points
            let t = j as f32 / per as f32;
            let d = if start { t } else { 1.0 - t } * len / k;
            let wt = 1.0 / (1.0 + d / 5.0);
            s += wt * sum.share(q.0, q.1, r);
            w += wt;
        }
        s / w
    };
    // each knot stays within `reach` of where it was given (or put in)
    let fit = |p: &mut Vec<(f32, f32)>, m: &mut Vec<(f32, f32)>, reach: f32| {
        let origin = p.clone();
        let stages = [(4.0f32, 1.5f32), (1.5, 0.6), (0.6, 0.25)];
        let first = stages.iter().position(|s| s.0 <= reach.max(0.6) + 1e-3).unwrap_or(stages.len() - 1);
        for (si, &(reach_pt, r_pt)) in stages.iter().enumerate().skip(first) {
            let reach_px = if si == first { reach.max(0.6) } else { reach_pt } * k;
            let r = ((r_pt * k).round() as i64).max(1);
            let n = p.len();
            for _ in 0..3 {
                for i in 0..n {
                    let near = |p: &[(f32, f32)], m: &[(f32, f32)]| {
                        let before = if i > 0 { piece_towards(p, m, i - 1, r, false) } else { 0.0 };
                        let after = if i + 1 < n { piece_towards(p, m, i, r, true) } else { 0.0 };
                        before + after
                    };
                    // across the curve, and the vector's direction and length, together (one alone is stuck where
                    // the other holds it)
                    let (len, ang0) = (m[i].0.hypot(m[i].1).max(1e-3), m[i].1.atan2(m[i].0));
                    let (nx, ny) = (-m[i].1 / len, m[i].0 / len);
                    let (bp, bm) = (p[i], m[i]);
                    let mut best = (near(p, m), bp, bm);
                    let step = (reach_px / 8.0).max(0.5);
                    let steps = (reach_px / step).round() as i32;
                    for oi in -steps..=steps {
                        let o = oi as f32 * step;
                        p[i] = (bp.0 + nx * o, bp.1 + ny * o);
                        if (p[i].0 - origin[i].0).hypot(p[i].1 - origin[i].1) > reach.max(0.6) * k + 1e-3 {
                            continue;
                        }
                        for da in (-6..=6).map(|j| j as f32 * 0.05 * reach_pt / 4.0) {
                            for sc in [-1.0f32, 0.0, 1.0].map(|j| (1.0 + 0.12 * reach_pt / 1.5).powf(j)) {
                                m[i] = ((ang0 + da).cos() * len * sc, (ang0 + da).sin() * len * sc);
                                let s = near(p, m);
                                if s > best.0 + 1e-4 {
                                    best = (s, p[i], m[i]);
                                }
                            }
                        }
                    }
                    p[i] = best.1;
                    m[i] = best.2;
                }
            }
        }
    };
    fit(&mut p, &mut m, reach);
    // pieces that lie much less on ink than the middle one: a knot in the middle, then all fitted again a little
    for _ in 0..2 {
        let r = ((0.25 * k).round() as i64).max(1);
        let cov: Vec<f32> = (0..p.len() - 1).map(|i| piece(&p, &m, i, r)).collect();
        let mut sorted = cov.clone();
        sorted.sort_by(f32::total_cmp);
        let median = sorted[sorted.len() / 2];
        let split: Vec<usize> = (0..cov.len()).filter(|&i| cov[i] < 0.6 * median && (p[i + 1].0 - p[i].0).hypot(p[i + 1].1 - p[i].1) > 8.0 * k).collect();
        if split.is_empty() {
            break;
        }
        for &i in split.iter().rev() {
            let mid = hermite_with(&p[i..=i + 1], &m[i..=i + 1], 2)[1];
            let (a, b) = (m[i], m[i + 1]);
            p.insert(i + 1, mid);
            m[i] = (a.0 / 2.0, a.1 / 2.0);
            m[i + 1] = (b.0 / 2.0, b.1 / 2.0);
            m.insert(i + 1, ((p[i + 2].0 - p[i].0) / 4.0, (p[i + 2].1 - p[i].1) / 4.0));
        }
        fit(&mut p, &mut m, 1.5);
    }
    let len: f32 = p.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
    hermite_with(&p, &m, ((len / k / (p.len() - 1) as f32) as usize).clamp(4, 200)).into_iter().map(|q| (q.0 / k, q.1 / k)).collect()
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
        assert!(first.0 > 105.0, "started at {first:?}: {:?}", spread_along(&path, 30));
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

    /// A 200 x 120 point picture at 2 pixels per point: a dashed curve (4 points of ink, 2 of gap, 1.5 thick), a solid
    /// line of the same stroke crossing it, and a filled arrowhead whose tip touches it.
    fn dashed_with_crossing() -> (crate::PageImage, fn(f32) -> f32) {
        let k = 2.0f32;
        let (w, h) = (400usize, 240usize);
        let mut rgba = vec![255u8; w * h * 4];
        let mut put = |x: f32, y: f32| {
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let (px, py) = ((x * k) as i64 + dx, (y * k) as i64 + dy);
                    if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                        let i = (py as usize * w + px as usize) * 4;
                        rgba[i..i + 3].copy_from_slice(&[0, 0, 0]);
                    }
                }
            }
        };
        let c: fn(f32) -> f32 = |x| 105.0 - 0.006 * (x - 15.0).powi(2);
        let (mut x, mut s) = (15.0f32, 0.0f32);
        while x <= 140.0 {
            if s % 6.0 < 4.0 {
                put(x, c(x));
            }
            let x2 = x + 0.02;
            s += (x2 - x).hypot(c(x2) - c(x));
            x = x2;
        }
        let mut x = 10.0f32;
        while x <= 190.0 {
            put(x, 20.0 + 0.45 * x);
            x += 0.02;
        }
        // the arrowhead: tip on the curve at x = 110, 8 points long, pointing at it from the lower right
        let (tx, ty) = (110.0f32, c(110.0));
        for i in 0..=80 {
            let d = i as f32 / 10.0;
            for j in -(i as i32)..=(i as i32) {
                put(tx + d * 0.7 + j as f32 * 0.035, ty + d * 0.7 - j as f32 * 0.035);
            }
        }
        (crate::PageImage { width: w, height: h, rgba }, c)
    }

    #[test]
    fn a_hermite_curve_goes_through_its_knots() {
        let knots = [(0.0, 0.0), (10.0, 5.0), (20.0, 0.0)];
        let h = hermite(&knots, 10);
        assert_eq!(h.len(), 21);
        for (i, q) in knots.iter().enumerate() {
            let p = h[i * 10];
            assert!((p.0 - q.0).abs() < 1e-4 && (p.1 - q.1).abs() < 1e-4, "{p:?} {q:?}");
        }
        // smooth through the middle knot: the top of the arch
        assert!(h[9].1 < 5.0 && h[11].1 < 5.0);
    }

    #[test]
    fn a_curve_laid_on_the_ink_keeps_to_a_dashed_curve_through_a_crossing_and_an_arrowhead() {
        let (img, c) = dashed_with_crossing();
        // rough points, by eye: up to 2.5 points off
        // by eye, up to 1.5 points off: the ends and one point at the bend
        let knots = [(16.0, c(16.0) + 1.5), (70.0, c(70.0) - 1.0), (138.0, c(138.0) - 1.5)];
        let path = fit_curve(&img, 2.0, &knots, Colour::Any, 4.0);
        let worst = path.iter().filter(|p| p.0 > 18.0 && p.0 < 136.0).map(|p| (p.1 - c(p.0)).abs()).fold(0.0f32, f32::max);
        assert!(worst < 0.6, "{worst} points off the curve: {:?}", path.iter().filter(|p| (p.1 - c(p.0)).abs() > 0.6).map(|p| (p.0, p.1 - c(p.0))).collect::<Vec<_>>());
        // through the gaps the curve goes on: no point far from it between the ends
        assert!(path.first().unwrap().0 < 18.0 && path.last().unwrap().0 > 136.0);
        // a trace of it point by point, laid on the ink again: still on the curve
        let t = trace_curve_report(&img, 2.0, (30.0, c(30.0)), &[], Colour::Any);
        let fitted = fit_trace(&img, 2.0, &t.path, Colour::Any);
        let on = fitted.iter().filter(|p| (p.1 - c(p.0)).abs() < 0.8).count();
        assert!(on * 10 >= fitted.len() * 9, "{on} of {} on the curve", fitted.len());
    }

    #[test]
    fn points_a_little_off_go_to_the_nearest_line_not_to_the_one_with_more_ink() {
        // a dashed line and a solid one 4 points below it, both 1.5 points thick, 2 pixels per point
        let k = 2.0f32;
        let (w, h) = (400usize, 240usize);
        let mut rgba = vec![255u8; w * h * 4];
        let dashed = |x: f32| 40.0 + 0.3 * x;
        let mut x = 10.0f32;
        while x <= 190.0 {
            for (y, on) in [(dashed(x), x % 6.0 < 4.0), (dashed(x) + 4.0, true)] {
                for d in [-0.5f32, 0.0, 0.5] {
                    let (px, py) = ((x * k) as usize, ((y + d) * k) as usize);
                    if on {
                        rgba[(py * w + px) * 4..(py * w + px) * 4 + 3].copy_from_slice(&[0, 0, 0]);
                    }
                }
            }
            x += 0.05;
        }
        let img = crate::PageImage { width: w, height: h, rgba };
        // 1.5 points off towards the solid line (2.5 from it): nearer the dashed one
        let knots = [(20.0, dashed(20.0) + 1.5), (100.0, dashed(100.0) + 1.5), (180.0, dashed(180.0) + 1.5)];
        let path = fit_curve(&img, k, &knots, Colour::Any, 4.0);
        let worst = path.iter().filter(|p| p.0 > 22.0 && p.0 < 178.0).map(|p| (p.1 - dashed(p.0)).abs()).fold(0.0f32, f32::max);
        assert!(worst < 0.6, "{worst} points off the dashed line");
    }

    #[test]
    fn a_dashed_curve_traced_into_a_solid_line_stops_where_the_style_changes() {
        let (img, c) = dashed_with_crossing();
        // from the left end along the dashes: past the crossing it may run into the solid line; it does not go on
        // along it (a few points past the change at most)
        let t = trace_curve_report(&img, 2.0, (25.0, c(25.0)), &[], Colour::Any);
        let solid = |p: &(f32, f32)| (p.1 - (20.0 + 0.45 * p.0)).abs() < 1.0 && (p.1 - c(p.0)).abs() > 3.0;
        assert!(t.path.iter().filter(|p| solid(p)).count() < 15, "went along the solid line: {:?}", t.style_changes);
        assert!(t.path.iter().filter(|p| (p.1 - c(p.0)).abs() < 1.5).count() * 10 > t.path.len() * 9);
    }

    #[test]
    fn a_curve_between_two_ends_given_is_the_curve_through_both() {
        let (img, c) = dashed_with_crossing();
        let t = trace_between(&img, 2.0, (20.0, c(20.0)), (135.0, c(135.0)), &[], Colour::Any);
        let (first, last) = (t.path[0], t.path[t.path.len() - 1]);
        assert!((first.0 - 20.0).abs() < 2.0 && (last.0 - 135.0).abs() < 2.0, "from {first:?} to {last:?}");
        let off = t.path.iter().filter(|p| (p.1 - c(p.0)).abs() > 1.5).count();
        assert!(off * 20 < t.path.len(), "{off} of {} off the curve", t.path.len());
        // an end on another line: the two traces do not meet, and nothing is made up
        let other = trace_between(&img, 2.0, (20.0, c(20.0)), (180.0, 20.0 + 0.45 * 180.0), &[], Colour::Any);
        assert!(other.path.iter().all(|p| (p.1 - c(p.0)).abs() < 2.0 || p.0 > 90.0), "{:?}", other.path.len());
    }

    #[test]
    fn a_curve_between_two_ends_keeps_to_its_dashes_past_an_arrow_to_a_solid_line_beside_it() {
        // a dashed curve (1.5 points thick) and a solid one 3.5 points below it; an arrow (a thin line, half a point)
        // from the solid one to the dashed one with its head on the dashes; a thin grid line just left of the start
        let k = 2.0f32;
        let (w, h) = (400usize, 300usize);
        let mut rgba = vec![255u8; w * h * 4];
        let mut put = |x: f32, y: f32| {
            let (px, py) = ((x * k) as usize, (y * k) as usize);
            if px < w && py < h {
                rgba[(py * w + px) * 4..(py * w + px) * 4 + 3].copy_from_slice(&[0, 0, 0]);
            }
        };
        let dashed = |x: f32| 140.0 - 0.004 * (x - 10.0).powi(2);
        let mut x = 10.0f32;
        let mut s = 0.0f32;
        while x <= 180.0 {
            for d in [-0.5f32, 0.0, 0.5] {
                if s % 6.0 < 3.5 {
                    put(x, dashed(x) + d);
                }
                put(x, dashed(x) + 3.5 + d);
            }
            let x2 = x + 0.02;
            s += (x2 - x).hypot(dashed(x2) - dashed(x));
            x = x2;
        }
        // the arrow: from the solid curve at x = 80 up and to the right to the dashes at x = 95, head 3 points long
        let (from, tip) = ((80.0f32, dashed(80.0) + 3.5), (95.0f32, dashed(95.0)));
        for i in 0..=400 {
            let f = i as f32 / 400.0;
            put(from.0 + (tip.0 - from.0) * f, from.1 + (tip.1 - from.1) * f);
        }
        let (ux, uy) = ((tip.0 - from.0) / 15.0f32.hypot(tip.1 - from.1), (tip.1 - from.1) / 15.0f32.hypot(tip.1 - from.1));
        for i in 0..=60 {
            let d = i as f32 / 20.0;
            for j in -(i as i32)..=(i as i32) {
                put(tip.0 - ux * d - uy * j as f32 * 0.02, tip.1 - uy * d + ux * j as f32 * 0.02);
            }
        }
        // the grid line, 1.5 points left of the start
        for i in 0..400 {
            put(18.5, 60.0 + i as f32 * 0.25);
        }
        let img = crate::PageImage { width: w, height: h, rgba };
        // the start clicked between the grid line and the dashes, nearer the grid line (0.4 points from it, 1.4 from
        // the dashes' edge)
        let t = trace_between(&img, k, (18.9, 137.5), (170.0, dashed(170.0)), &[], Colour::Any);
        assert!(!t.path.is_empty());
        // on the dashes all along (through the arrowhead, a blob of ink on them, a little off), never on the solid line
        let off = t.path.iter().filter(|p| (p.1 - dashed(p.0)).abs() > 1.5).count();
        assert!(off * 20 < t.path.len(), "{off} of {} off the dashed curve: {:?}", t.path.len(), t.path.iter().find(|p| (p.1 - dashed(p.0)).abs() > 1.5));
        assert!(t.path.iter().all(|p| (p.1 - dashed(p.0)).abs() < 2.5), "on the solid line");
        assert!((t.path[0].1 - dashed(t.path[0].0)).abs() < 1.0, "started off the dashes at {:?}", t.path[0]);
    }

    #[test]
    fn a_curve_between_two_ends_goes_over_its_peak_far_past_the_ends_not_along_a_grid_line_under_it() {
        // a curve 1 point thick with its peak 49 points above its ends (past the first box searched, 25 points round
        // the ends), and a grid line half a point thick crossing it below the peak (a shorter way between the ends)
        let k = 2.0f32;
        let (w, h) = (400usize, 300usize);
        let mut rgba = vec![255u8; w * h * 4];
        let mut put = |x: f32, y: f32| {
            let (px, py) = ((x * k) as usize, (y * k) as usize);
            if px < w && py < h {
                rgba[(py * w + px) * 4..(py * w + px) * 4 + 3].copy_from_slice(&[0, 0, 0]);
            }
        };
        let curve = |x: f32| 60.0 + 0.01 * (x - 100.0).powi(2);
        let mut x = 20.0f32;
        while x <= 180.0 {
            for d in [-0.5f32, 0.0, 0.25] {
                put(x, curve(x) + d);
            }
            x += 0.02;
        }
        for i in 0..720 {
            put(10.0 + i as f32 * 0.25, 95.0);
        }
        let img = crate::PageImage { width: w, height: h, rgba };
        let t = trace_between(&img, k, (30.0, curve(30.0)), (170.0, curve(170.0)), &[], Colour::Any);
        assert!(!t.path.is_empty(), "no path");
        assert!(t.path.iter().all(|p| (p.1 - curve(p.0)).abs() < 1.5), "off the curve at {:?}", t.path.iter().find(|p| (p.1 - curve(p.0)).abs() >= 1.5));
        assert!(t.path.iter().any(|p| p.1 < 61.0), "not over the peak");
    }

    #[test]
    fn two_curves_crossing_twice_at_a_slant_leave_the_stretch_between_in_doubt_and_two_apart_do_not() {
        // a straight curve and a bowed one crossing it twice at about 20 degrees (x = 37 and 163), both 1 point thick
        let k = 2.0f32;
        let (w, h) = (400usize, 300usize);
        let draw = |bowed: bool| {
            let mut rgba = vec![255u8; w * h * 4];
            let mut put = |x: f32, y: f32| {
                let (px, py) = ((x * k) as usize, (y * k) as usize);
                if px < w && py < h {
                    rgba[(py * w + px) * 4..(py * w + px) * 4 + 3].copy_from_slice(&[0, 0, 0]);
                }
            };
            let mut x = 10.0f32;
            while x <= 190.0 {
                // the other curve: bowed across the straight one, or 15 points below it all along
                let other = if bowed { 112.0 - 0.003 * (x - 100.0).powi(2) } else { 115.0 };
                for d in [-0.5f32, 0.0, 0.25] {
                    put(x, 100.0 + d);
                    put(x, other + d);
                }
                x += 0.02;
            }
            crate::PageImage { width: w, height: h, rgba }
        };
        let t = trace_between(&draw(true), k, (20.0, 100.0), (180.0, 100.0), &[], Colour::Any);
        assert!(!t.path.is_empty() && t.path.iter().all(|p| (p.1 - 100.0).abs() < 1.5), "not along the straight curve");
        assert!(!t.doubtful.is_empty(), "no doubt");
        // the doubt is the bowed curve between the crossings
        assert!(t.doubtful.iter().flatten().any(|p| p.1 > 108.0 && (p.0 - 100.0).abs() < 20.0), "{:?}", t.doubtful);
        let t = trace_between(&draw(false), k, (20.0, 100.0), (180.0, 100.0), &[], Colour::Any);
        assert!(!t.path.is_empty() && t.doubtful.is_empty(), "{:?}", t.doubtful);
    }

    #[test]
    fn a_seed_beside_a_steep_curve_starts_on_it() {
        let (img, curves) = crossing_curves();
        let c = curves.iter().find(|c| c.0 == "exp").unwrap().1;
        // 2 points to the right of the steep part, where its own column has no ink (nor any other line within 6)
        let y = 60.0;
        let x = 120.0 + 10.0 * (110.0f32 - y).ln();
        let path = trace_curve(&img, 2.0, (x + 2.0, y), &[]);
        assert!(path.iter().any(|p| p.1 < 20.0) && path.iter().any(|p| p.1 > 90.0), "{} points", path.len());
        // near the curve (by distance: on the steep part a small step across is a large one up)
        for &(x, y) in &path {
            let d = (0..=2000).map(|i| 10.0 + i as f32 * 0.09).map(|t| ((t - x).powi(2) + (c(t) - y).powi(2)).sqrt()).fold(f32::MAX, f32::min);
            assert!(d < 1.5, "({x}, {y}) is {d} from the curve");
        }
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
