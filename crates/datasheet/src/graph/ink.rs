//! Ink: which pixels are a curve's (black or a strong colour, a given colour), the colour near a point, and how wide
//! a stroke is there.

/// Is the pixel ink of a curve: black or a strong colour. Grey (the usual grid), paper, light fills and pale
/// watermarks ("OBSOLETE" in pink across a page) are not.
pub(super) fn ink(img: &crate::PageImage, x: i64, y: i64) -> bool {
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
    /// Pixels of this curve colour mixed with the paper's white (a curve's smooth edges, all of a pale curve): near the
    /// line from white to the colour in red, green and blue ([`tint_of`]), told from the grey grid and from curves of
    /// other colours, of one hue too (ADI's navy and blue).
    Tint([u8; 3]),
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
    if let Colour::Tint(t) = colour {
        if x < 0 || y < 0 || x as usize >= img.width || y as usize >= img.height {
            return false;
        }
        return tint_of(rgb(img, x, y), t);
    }
    if !ink(img, x, y) {
        return false;
    }
    match colour {
        Colour::Any => true,
        Colour::Near(_) | Colour::Tint(_) => unreachable!(),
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
pub(super) fn near_colour(img: &crate::PageImage, x: i64, y: i64, t: [u8; 3]) -> bool {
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

/// The colour of the curve at page point (x, y): its darkest or most coloured pixel within a pixel around.
pub(super) fn colour_at(img: &crate::PageImage, px_per_pt: f32, x: f32, y: f32) -> Colour {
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
pub(super) fn line_extent(img: &crate::PageImage, px_per_pt: f32, x: f32, y: f32, colour: Colour, cap: f32, vertical: bool) -> f32 {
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

/// The nearest ink of `colour` to pixel point `q` within `reach` points, put in the middle of its stroke: the mean of
/// the ink in a square of 1 point around the nearest ink pixel (in pixels). None when there is no ink that near.
/// The nearest point on a curve's stroke to page point `q` within `reach` points: the nearest ink whose stroke is at
/// least 6 tenths as wide as the widest within reach (so a click beside a curve goes to it, not to a thin grid line or
/// an arrow's line nearer to it).
pub(super) fn snap_to_stroke(img: &crate::PageImage, k: f32, q: (f32, f32), reach: f32, colour: Colour) -> Option<(f32, f32)> {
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

/// The middle (median) stroke width along a path, every fourth point (page points; 1 for an empty path).
pub(crate) fn middle_width(img: &crate::PageImage, k: f32, path: &[(f32, f32)], colour: Colour) -> f32 {
    let mut w: Vec<f32> = path.iter().step_by(4).map(|&p| stroke_width_at(img, k, p, colour)).collect();
    w.sort_by(f32::total_cmp);
    w.get(w.len() / 2).copied().unwrap_or(1.0)
}

/// [`stroke_at`] at page point `q`.
pub(crate) fn stroke_width_at(img: &crate::PageImage, k: f32, q: (f32, f32), colour: Colour) -> f32 {
    stroke_at(img, k, (q.0 * k, q.1 * k), colour)
}

/// The width of the stroke of ink through pixel `q` (points): the shortest run of ink through it over 8 ways.
pub(super) fn stroke_at(img: &crate::PageImage, k: f32, q: (f32, f32), colour: Colour) -> f32 {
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

pub(super) fn snap_to_ink(img: &crate::PageImage, k: f32, q: (f32, f32), reach: f32, colour: Colour) -> Option<(f32, f32)> {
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

/// The share of ink (of `colour`) in squares of the page picture, quickly: a running sum over a box of it.
pub(super) struct InkSum {
    x0: i64,
    y0: i64,
    w: usize,
    h: usize,
    sum: Vec<u32>,
}

impl InkSum {
    pub(super) fn new(img: &crate::PageImage, b: (i64, i64, i64, i64), colour: Colour) -> Self {
        Self::without(img, b, colour, &[], 1.0)
    }

    /// [`Self::new`] with the ink inside rectangles `skip` (page points, `px_per_pt` pixels each) left out.
    pub(super) fn without(img: &crate::PageImage, b: (i64, i64, i64, i64), colour: Colour, skip: &[crate::Rect], px_per_pt: f32) -> Self {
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
    pub(super) fn share(&self, x: f32, y: f32, r: i64) -> f32 {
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

/// The ways of the straight lines of ink through `p` (page points; a polyvector field of the drawing at one place, after
/// Bessmeltsev and Solomon: where two curves cross, two ways, where one runs, one): the ways 1.5 degrees apart along
/// which the ink of `colour` goes on through `p` for `r` points either side (nine tenths of it, a sample a quarter point
/// and its neighbours across), each run of them one way at its middle (unit vectors, x right, y down), the best first.
pub(crate) fn line_ways(img: &crate::PageImage, k: f32, p: (f32, f32), colour: Colour, r: f32) -> Vec<(f32, f32)> {
    let ink = |x: f32, y: f32| ink_of(img, (x * k).floor() as i64, (y * k).floor() as i64, colour);
    let steps = (r / 0.25) as i32;
    let score: Vec<f32> = (0..120)
        .map(|a| {
            let t = (a as f32 * 1.5).to_radians();
            let (u, n) = ((t.cos(), t.sin()), (-t.sin(), t.cos()));
            let hit = (-steps..=steps).filter(|&i| {
                let q = (p.0 + u.0 * 0.25 * i as f32, p.1 + u.1 * 0.25 * i as f32);
                [0.0f32, 0.25, -0.25].iter().any(|&o| ink(q.0 + n.0 * o, q.1 + n.1 * o))
            });
            hit.count() as f32 / (2 * steps + 1) as f32
        })
        .collect();
    // the runs of ways in the ink (nine tenths), each one way at its middle (around the half turn), the best first
    let good = |i: usize| score[i % 120] >= 0.9;
    let Some(gap) = (0..120).find(|&i| !good(i)) else { return vec![] };
    let mut runs: Vec<(f32, f32)> = vec![];
    let mut i = gap;
    while i < gap + 120 {
        if !good(i) {
            i += 1;
            continue;
        }
        let start = i;
        while i < gap + 120 && good(i) {
            i += 1;
        }
        let mid = (start + i - 1) as f32 / 2.0 * 1.5;
        let best = (start..i).map(|j| score[j % 120]).fold(0.0, f32::max);
        runs.push((best, mid.to_radians()));
    }
    runs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let out: Vec<f32> = runs.into_iter().map(|r| r.1).collect();
    out.into_iter().map(|t| (t.cos(), t.sin())).collect()
}

/// The darkness of the page picture at page point `p` (0 paper, 255 black), between the pixels (bilinear).
fn darkness(img: &crate::PageImage, k: f32, p: (f32, f32)) -> f32 {
    let (x, y) = (p.0 * k - 0.5, p.1 * k - 0.5);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |xi: i64, yi: i64| -> f32 {
        if xi < 0 || yi < 0 || xi as usize >= img.width || yi as usize >= img.height {
            return 0.0;
        }
        let c = rgb(img, xi, yi);
        // (a coloured line is as dark as it is far from the paper's white)
        (255 - c.iter().copied().min().unwrap_or(255).min(lum(c))) as f32
    };
    let (xi, yi) = (x0 as i64, y0 as i64);
    at(xi, yi) * (1.0 - fx) * (1.0 - fy) + at(xi + 1, yi) * fx * (1.0 - fy) + at(xi, yi + 1) * (1.0 - fx) * fy + at(xi + 1, yi + 1) * fx * fy
}

/// The centre line of a curve read off the picture, finer than its pixels (Steger's unbiased detector of curvilinear
/// structures, 1998, across the line only): at each point of `path`, the darkness across the line (every eighth of a
/// point, between pixels) is smoothed by the derivative of a Gaussian fitted to the line's width (sigma = width / 2√3,
/// Steger's least for a bar-shaped line), and the point goes to where that crosses zero from rising to falling (the top
/// of the line's profile), nearest where it was. Where the ink across is not one line of about the curve's `stroke` (a
/// crossing, another curve touching it, a gap of a dashed curve), the point stays; no point moves more than half the
/// stroke.
pub(crate) fn centre_line(img: &crate::PageImage, k: f32, path: &[(f32, f32)], colour: Colour, stroke: f32) -> Vec<(f32, f32)> {
    let n = path.len();
    let ink = |q: (f32, f32)| ink_of(img, (q.0 * k).floor() as i64, (q.1 * k).floor() as i64, colour);
    let step = 0.125f32;
    let reach = stroke + 1.5;
    let m = (reach / step) as i32;
    (0..n)
        .map(|i| {
            let p = path[i];
            let (a, b) = (path[i.saturating_sub(2)], path[(i + 2).min(n - 1)]);
            let l = (b.0 - a.0).hypot(b.1 - a.1);
            if l < 1e-3 {
                return p;
            }
            let nrm = (-(b.1 - a.1) / l, (b.0 - a.0) / l);
            let at = |t: f32| (p.0 + nrm.0 * t, p.1 + nrm.1 * t);
            // the run of ink across through the point (within half a point of it)
            let Some(c) = (0..=4).flat_map(|j| [j, -j]).map(|j| j as f32 * step).find(|&t| ink(at(t))) else { return p };
            let (mut lo, mut hi) = (c, c);
            while lo - step >= -reach && ink(at(lo - step)) {
                lo -= step;
            }
            while hi + step <= reach && ink(at(hi + step)) {
                hi += step;
            }
            let w = hi - lo + step;
            if w > 1.8 * stroke + 0.5 || lo - step < -reach || hi + step > reach {
                return p;
            }
            // the profile, the derivative of a Gaussian across it
            let sigma = (w / (2.0 * 3f32.sqrt())).max(0.15);
            // (only the line's own darkness: a grid line or another curve beside it would pull the top its way)
            let prof: Vec<f32> = (-m..=m).map(|j| j as f32 * step).map(|t| if t >= lo - step && t <= hi + step { darkness(img, k, at(t)) } else { 0.0 }).collect();
            let h = (3.0 * sigma / step).ceil() as i32;
            let slope = |j: i32| -> f32 {
                (-h..=h)
                    .map(|d| {
                        let x = d as f32 * step;
                        let g = -x / (sigma * sigma) * (-x * x / (2.0 * sigma * sigma)).exp();
                        prof.get((j - d + m) as usize).copied().unwrap_or(0.0) * g
                    })
                    .sum()
            };
            // the zero of the slope, rising to falling, between the run's ends, nearest the point
            let (jl, jh) = ((lo / step).round() as i32, (hi / step).round() as i32);
            let mut best: Option<f32> = None;
            let mut prev = slope(jl - 1);
            for j in jl..=jh {
                let cur = slope(j);
                if prev > 0.0 && cur <= 0.0 {
                    let t = (j as f32 - 1.0 + prev / (prev - cur)) * step;
                    if best.is_none_or(|b| t.abs() < b.abs()) {
                        best = Some(t);
                    }
                }
                prev = cur;
            }
            match best {
                Some(t) if t.abs() <= 0.5 * stroke => at(t),
                _ => p,
            }
        })
        .collect()
}

/// Is pixel `p` the colour `t` mixed with the paper's white (a share of 15 hundredths of it at least: a curve's edge,
/// a pale curve's whole)? Near the line from white to `t` in red, green and blue: a fraction of the way from `t`'s
/// distance from white at that share (3 tenths, from 10 to 45), up to 1.3 times `t` (a little darker where two edges
/// add up), and coloured.
pub(crate) fn tint_of(p: [i32; 3], t: [u8; 3]) -> bool {
    tint_fit(p, t).is_some()
}

/// How far pixel `p` is off the line from white to `t`, as a share of the room [`tint_of`] gives (0 on it, under 1
/// within): None when it is not `t` mixed with white.
pub(crate) fn tint_fit(p: [i32; 3], t: [u8; 3]) -> Option<f32> {
    let d = [255.0 - t[0] as f32, 255.0 - t[1] as f32, 255.0 - t[2] as f32];
    let q = [255.0 - p[0] as f32, 255.0 - p[1] as f32, 255.0 - p[2] as f32];
    let dd = d.iter().map(|v| v * v).sum::<f32>();
    if dd < 1.0 {
        return None;
    }
    let a = (0..3).map(|i| q[i] * d[i]).sum::<f32>() / dd;
    let off = (0..3).map(|i| (q[i] - a * d[i]).powi(2)).sum::<f32>().sqrt();
    // (and as coloured as that share of `t`, half at least: a light grey grid line is near the line from white to a
    // dark teal, not coloured)
    let chroma_t = t.iter().map(|&v| v as i32).max().unwrap_or(0) - t.iter().map(|&v| v as i32).min().unwrap_or(0);
    let room = (0.3 * a.min(1.0) * dd.sqrt()).clamp(10.0, 45.0);
    ((0.15..=1.3).contains(&a) && off < room && chroma(p) as f32 >= (0.5 * a.min(1.0) * chroma_t as f32).max(10.0)).then_some(off / room)
}

/// The page with the pixels in `area` that are nearer another of `tints` than `tints[i]` (an orange curve's pale edge
/// is near the line from white to red as well) put to a grey as dark: ink still, of no curve colour.
pub fn only_tint(img: &crate::PageImage, px_per_pt: f32, area: crate::Rect, tints: &[[u8; 3]], i: usize) -> crate::PageImage {
    let mut out = crate::PageImage { width: img.width, height: img.height, rgba: img.rgba.clone() };
    let (x0, y0) = ((area.x0 * px_per_pt).max(0.0) as usize, (area.y0 * px_per_pt).max(0.0) as usize);
    let (x1, y1) = (((area.x1 * px_per_pt) as usize).min(img.width), ((area.y1 * px_per_pt) as usize).min(img.height));
    for y in y0..y1 {
        for x in x0..x1 {
            let p = rgb(img, x as i64, y as i64);
            let Some(mine) = tint_fit(p, tints[i]) else { continue };
            if tints.iter().enumerate().any(|(j, &t)| j != i && tint_fit(p, t).is_some_and(|f| f < mine)) {
                let g = lum(p).clamp(0, 255) as u8;
                let o = (y * img.width + x) * 4;
                out.rgba[o..o + 3].copy_from_slice(&[g, g, g]);
            }
        }
    }
    out
}

/// The colours of the coloured curves in `area`: the colours of the lines' cores (pixels darker than both their
/// neighbours across a line, up and down or left and right, and coloured: chroma 30 or more), grouped (the most common
/// first, taking the others within 40 in red, green and blue), each group with a fortieth of the cores and 60 of them
/// at least and with a hundredth of all the ink (400 pixels at least) of its [`tint_of`].
pub fn curve_tints(img: &crate::PageImage, px_per_pt: f32, area: crate::Rect) -> Vec<[u8; 3]> {
    let (x0, y0) = ((area.x0 * px_per_pt).max(1.0) as usize, (area.y0 * px_per_pt).max(1.0) as usize);
    let (x1, y1) = (((area.x1 * px_per_pt) as usize).min(img.width - 1), ((area.y1 * px_per_pt) as usize).min(img.height - 1));
    let mut cores: Vec<([i32; 3], usize)> = vec![];
    let mut inked = 0usize;
    let mut pixels: Vec<[i32; 3]> = vec![];
    for y in y0..y1 {
        for x in x0..x1 {
            let c = rgb(img, x as i64, y as i64);
            if !not_paper(c) {
                continue;
            }
            inked += 1;
            if chroma(c) < 30 {
                continue;
            }
            pixels.push(c);
            let l = lum(c);
            let (xi, yi) = (x as i64, y as i64);
            let core = (lum(rgb(img, xi - 1, yi)) >= l && lum(rgb(img, xi + 1, yi)) >= l && (lum(rgb(img, xi - 1, yi)) > l || lum(rgb(img, xi + 1, yi)) > l))
                || (lum(rgb(img, xi, yi - 1)) >= l && lum(rgb(img, xi, yi + 1)) >= l && (lum(rgb(img, xi, yi - 1)) > l || lum(rgb(img, xi, yi + 1)) > l));
            if core {
                // (counted by colour, a step of 8 a channel)
                let key = [c[0] / 8, c[1] / 8, c[2] / 8];
                match cores.iter_mut().find(|g| g.0 == key) {
                    Some(g) => g.1 += 1,
                    None => cores.push((key, 1)),
                }
            }
        }
    }
    let total: usize = cores.iter().map(|g| g.1).sum();
    cores.sort_by(|a, b| b.1.cmp(&a.1));
    let mut groups: Vec<([i64; 3], usize)> = vec![];
    for (key, n) in cores {
        let c = [key[0] * 8 + 4, key[1] * 8 + 4, key[2] * 8 + 4];
        match groups.iter_mut().find(|g| (0..3).map(|i| (g.0[i] / g.1 as i64 - c[i] as i64).pow(2)).sum::<i64>() < 1600) {
            Some(g) => {
                (0..3).for_each(|i| g.0[i] += c[i] as i64 * n as i64);
                g.1 += n;
            }
            None => groups.push(([c[0] as i64 * n as i64, c[1] as i64 * n as i64, c[2] as i64 * n as i64], n)),
        }
    }
    let least = (inked / 100).max(400);
    groups
        .into_iter()
        .filter(|g| g.1 * 40 >= total && g.1 >= 60)
        .map(|g| g.0.map(|v| (v / g.1 as i64).clamp(0, 255) as u8))
        .filter(|&t| pixels.iter().filter(|&&p| tint_of(p, t)).count() >= least)
        .collect()
}
