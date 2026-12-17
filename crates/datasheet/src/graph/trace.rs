//! Following one curve from a point on it (one click): through crossings, stopping where the line turns from dashed
//! to solid, the stretches run together with another line.

use super::*;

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

pub(super) fn trace_with(img: &crate::PageImage, px_per_pt: f32, seed: (f32, f32), skip: &[crate::Rect], given: Colour) -> Vec<(f32, f32)> {
    trace_full(img, px_per_pt, seed, skip, given, true).path
}

pub(super) fn trace_full(img: &crate::PageImage, px_per_pt: f32, seed: (f32, f32), skip: &[crate::Rect], given: Colour, cut: bool) -> Trace {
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
pub(super) fn style_changes(img: &crate::PageImage, px_per_pt: f32, path: &[(f32, f32)], colour: Colour) -> Vec<usize> {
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

/// One side of [`trace_curve`]: from `start`, not including it, towards `dir` along x (+1 right, -1 left), or along y
/// when `steep` (+1 down). The curve is followed in steps of half a point along whichever axis it runs more along
/// (a diode's forward curve stands nearly upright at the bottom and leans over at the top): each step scans across
/// the curve around the place its slope so far predicts. A run much thinner than the curve's own stroke (a label's
/// arrow, a hairline) is not the curve; a gap (a dashed curve) is crossed along the slope for up to 6 points; a run
/// much wider than the stroke (another curve over this one) is crossed along the slope for up to 40 points, as long as
/// it covers the prediction, and returned as a merged stretch.
pub(super) fn follow(img: &crate::PageImage, px_per_pt: f32, start: (f32, f32), dir: f32, steep: bool, skip: &[crate::Rect], colour: Colour) -> (Vec<(f32, f32)>, Vec<((f32, f32), (f32, f32))>) {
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
