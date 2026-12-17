//! All the curves of a plot at once: the list of its curves, each its points, for picking one (rather than tracing
//! one from a click).
//!
//! Many tracks at once, after multiple-target tracking (each track carrying on its way, and at a meeting the tracks
//! given out to the lines leaving it so that each goes on most nearly straight, two never taking one line):
//! - seeds: in columns 6 points apart across the plot, the middle of each run of curve-wide ink (lines narrower than
//!   6 tenths of the curves' stroke left out; 2 points off the frame);
//! - each seed not on a curve found already is traced both ways (`graph::trace_curve_report`, which goes through
//!   another line along its slope and stops where a dashed line turns solid);
//! - a trace lying for 6 tenths of its length or more along a curve found already is that curve (the longer kept);
//! - a straight line across nearly all the plot, level or upright, is a grid line or the frame, not a curve;
//! - where two curves come together and part, if the one that leaves along the other's way goes on more nearly
//!   straight (by 10 degrees in all), their parts after the meeting are swapped: each track goes on its way.

use crate::graph::{self, Colour};
use crate::Rect;

/// One curve of a plot: its points (page points, left to right) and whether it is dashed.
#[derive(Clone, Debug)]
pub struct Curve {
    pub path: Vec<(f32, f32)>,
    pub dashed: bool,
}

/// The curves of the plot inside `frame` (page points, the plot's frame) of ink of `colour`, words' rectangles `skip`
/// left out; `axes` (read off the tick labels) say where the grid's lines are.
///
/// When the grid's lines are 4 tenths as wide as the curves or more, the grid is taken out of the picture first
/// ([`crate::gridmask::without_grid`]): the width does not tell them apart well, and a tracer turns along a grid line
/// where curves cross on one (BSS138's three curves crossing on a grid crossing). A thinner grid is left: the widths
/// tell it, and taking it out of SS22's fine log grid sent a curve up a label's leader. The ends of the curves are
/// carried on in the picture as it was (a flat curve lying on a grid line went with it), their widths measured there.
pub fn all_curves(img: &crate::PageImage, k: f32, frame: Rect, skip: &[Rect], colour: Colour, axes: Option<&crate::axes::ReadAxes>) -> Vec<Curve> {
    let places = axes.map(|a| crate::gridmask::grid_places(img, k, frame, a));
    let Some((_, stroke)) = runs_and_stroke(img, k, frame, skip, colour, places.as_ref()) else { return vec![] };
    let mut grid: Vec<f32> = crate::gridmask::grid_bands(img, k, frame, places.as_ref()).iter().map(|&(_, a, b)| (b - a - 1) as f32 / k).collect();
    grid.sort_by(f32::total_cmp);
    if grid.get(grid.len() / 2).is_some_and(|&g| g >= 0.4 * stroke) {
        let clean = crate::gridmask::without_grid(img, k, frame, colour, places.as_ref());
        curves_on(&clean, img, k, frame, skip, colour, places.as_ref())
    } else {
        curves_on(img, img, k, frame, skip, colour, places.as_ref())
    }
}

/// The runs of ink down columns 6 points apart across the plot (column, from, to: page points), and the curves'
/// stroke: a curve is among the widest lines of a plot (the grid's are thinner, and many more in a column of a log
/// plot): 9 tenths up the widths at the runs' middles, those on the grid's `places` (within a point) left out.
#[allow(clippy::type_complexity)]
fn runs_and_stroke(img: &crate::PageImage, k: f32, frame: Rect, skip: &[Rect], colour: Colour, places: Option<&crate::gridmask::GridPlaces>) -> Option<(Vec<(f32, f32, f32)>, f32)> {
    let inside = Rect { x0: frame.x0 + 2.0, y0: frame.y0 + 2.0, x1: frame.x1 - 2.0, y1: frame.y1 - 2.0 };
    if inside.x1 - inside.x0 < 10.0 || inside.y1 - inside.y0 < 10.0 {
        return None;
    }
    let words = |x: f32, y: f32| skip.iter().any(|s| s.x0 <= x && x <= s.x1 && s.y0 <= y && y <= s.y1);
    let ink = |x: f32, y: f32| !words(x, y) && graph::ink_of(img, (x * k).floor() as i64, (y * k).floor() as i64, colour);
    let columns: Vec<f32> = (0..).map(|n| inside.x0 + 3.0 + n as f32 * 6.0).take_while(|&x| x < inside.x1).collect();
    let step = 0.5 / k;
    let mut runs = vec![];
    for &x in &columns {
        let mut y = inside.y0;
        while y < inside.y1 {
            if ink(x, y) {
                let from = y;
                while y < inside.y1 && ink(x, y) {
                    y += step;
                }
                runs.push((x, from, y));
            }
            y += step;
        }
    }
    let on_grid = |x: f32, y: f32| places.is_some_and(|g| g.xs.iter().any(|v| (v - x).abs() <= 1.0) || g.ys.iter().any(|v| (v - y).abs() <= 1.0));
    let mut widths: Vec<f32> = runs.iter().filter(|r| !on_grid(r.0, (r.1 + r.2) / 2.0)).map(|&(x, a, b)| graph::stroke_width_at(img, k, (x, (a + b) / 2.0), colour)).collect();
    if widths.is_empty() {
        return None;
    }
    widths.sort_by(f32::total_cmp);
    let stroke = widths[widths.len() * 9 / 10];
    Some((runs, stroke))
}

/// [`all_curves`] in the picture `img` (the grid taken out, or not), the ends carried on in `orig`.
fn curves_on(img: &crate::PageImage, orig: &crate::PageImage, k: f32, frame: Rect, skip: &[Rect], colour: Colour, places: Option<&crate::gridmask::GridPlaces>) -> Vec<Curve> {
    let Some((runs, stroke)) = runs_and_stroke(img, k, frame, skip, colour, places) else { return vec![] };
    // dashed lines, to tell the curves found dashed
    let rows = crate::dashes::dash_rows(img, k, frame, colour, skip, stroke);
    let dash_pts: Vec<(f32, f32)> = rows.iter().flat_map(|r| r.dashes.iter().flat_map(|d| [d.a, d.b, ((d.a.0 + d.b.0) / 2.0, (d.a.1 + d.b.1) / 2.0)])).collect();
    // the curves found: a grid of their points (2 points a cell) to tell what lies on them
    let mut curves: Vec<Vec<(f32, f32)>> = vec![];
    let near = |curves: &[Vec<(f32, f32)>], q: (f32, f32), d: f32| curves.iter().position(|c| c.iter().any(|p| (p.0 - q.0).abs() <= d && (p.1 - q.1).abs() <= d && (p.0 - q.0).hypot(p.1 - q.1) <= d));
    // how much thinner than the widest curves a curve may be: with the grid's places known (its lines left out by
    // place, not by width) 4 tenths, so a dashed curve thinner than the solid ones is one (SS22); else 6 tenths
    let thin = if places.is_some() { 0.4 } else { 0.6 };
    let on_grid = |q: (f32, f32)| places.is_some_and(|g| g.xs.iter().any(|v| (v - q.0).abs() <= 0.75) || g.ys.iter().any(|v| (v - q.1).abs() <= 0.75));
    for &(x, a, b) in &runs {
        let mid = (x, (a + b) / 2.0);
        // a line thinner than the curves (a grid's, an arrow's), on a grid line, or on a curve found already
        if graph::stroke_width_at(img, k, mid, colour) < thin * stroke || (on_grid(mid) && graph::stroke_width_at(img, k, mid, colour) < stroke) || near(&curves, mid, stroke.max(1.0)).is_some() {
            continue;
        }
        let t = graph::trace_curve_report(img, k, mid, skip, colour);
        let path: Vec<(f32, f32)> = t.path.into_iter().filter(|p| p.0 >= frame.x0 && p.0 <= frame.x1 && p.1 >= frame.y0 && p.1 <= frame.y1).collect();
        if path.len() < 4 {
            continue;
        }
        let (lx, ly) = (path[path.len() - 1].0 - path[0].0, path.iter().map(|p| p.1).fold(f32::MIN, f32::max) - path.iter().map(|p| p.1).fold(f32::MAX, f32::min));
        // a level or upright straight line across 9 tenths of the plot: grid or frame
        let level = ly < 1.5 && lx > 0.9 * (frame.x1 - frame.x0);
        let upright = lx < 1.5 && ly > 0.9 * (frame.y1 - frame.y0);
        if level || upright {
            continue;
        }
        // lying along a curve found already for 6 tenths of its length: that curve (the longer kept)
        let along = |c: &[(f32, f32)], p: &[(f32, f32)]| p.iter().filter(|q| c.iter().any(|r| (r.0 - q.0).hypot(r.1 - q.1) <= stroke.max(1.0))).count() as f32 / p.len() as f32;
        match curves.iter().position(|c| along(c, &path) >= 0.6 || along(&path, c) >= 0.6) {
            Some(i) if length(&path) > length(&curves[i]) => curves[i] = path,
            Some(_) => {}
            None => curves.push(path),
        }
    }
    // each piece's ends carried on straight along curve-wide ink (the tracer does not start on a level stretch,
    // nor always go on along one: to it a level line may be a grid's)
    let curves: Vec<Vec<(f32, f32)>> = curves
        .into_iter()
        .map(|mut c| {
            let n = c.len();
            // as wide as the piece itself near the end (not a grid line a little thinner it ends on)
            let wide = |pts: &[(f32, f32)]| {
                let mut w: Vec<f32> = pts.iter().map(|&p| graph::stroke_width_at(orig, k, p, colour)).collect();
                w.sort_by(f32::total_cmp);
                w[w.len() / 2].max(stroke)
            };
            let back = (c[0].0 - c[8.min(n - 1)].0, c[0].1 - c[8.min(n - 1)].1);
            let mut head = carry_on(orig, k, c[0], back, frame, skip, colour, wide(&c[..10.min(n)]));
            let on = (c[n - 1].0 - c[n.saturating_sub(9)].0, c[n - 1].1 - c[n.saturating_sub(9)].1);
            let tail = carry_on(orig, k, c[n - 1], on, frame, skip, colour, wide(&c[n.saturating_sub(10)..]));
            head.reverse();
            head.extend(c);
            c = head;
            c.extend(tail);
            c
        })
        .collect();
    let mut curves = link_pieces(curves, stroke.max(1.0), skip);
    swap_at_meetings(&mut curves, stroke.max(1.0));
    // what is left: an upright straight line (a grid's, a leader's), a short piece no curve went on into (an arrow,
    // a label's line), or a short straight one (a label's leader, a legend's sample line): not a curve
    let size = (frame.x1 - frame.x0) + (frame.y1 - frame.y0);
    curves.retain(|c| {
        let (a, b) = (c[0], c[c.len() - 1]);
        let chord = (b.0 - a.0).hypot(b.1 - a.1).max(1e-6);
        let straight = c.iter().all(|p| ((p.0 - a.0) * (b.1 - a.1) - (p.1 - a.1) * (b.0 - a.0)).abs() / chord < 0.7);
        let len = length(c);
        // a legend's sample line: level and straight, a word just after its right end on its row
        let legend = straight && (b.1 - a.1).abs() < 1.5 && skip.iter().any(|w| w.y0 - 1.0 <= b.1 && b.1 <= w.y1 + 1.0 && w.x0 >= b.0 - 2.0 && w.x0 <= b.0 + 15.0);
        // level and straight: a grid line (a flat curve is joined to its knee, and is not straight then)
        let level = straight && (b.1 - a.1).abs() < 1.0;
        len >= 0.1 * size && !((b.0 - a.0).abs() < 1.5 && len > 5.0) && !(straight && len < 0.175 * size) && !legend && !level
    });
    // a line much thinner than the curves (a label's leader, a grid line a tracer went along): its middle width less
    // than `thin` of the widest curve's
    let middle = |c: &[(f32, f32)]| {
        let mut w: Vec<f32> = c.iter().step_by(4).map(|&p| graph::stroke_width_at(orig, k, p, colour)).collect();
        w.sort_by(f32::total_cmp);
        w[w.len() / 2]
    };
    let widths: Vec<f32> = curves.iter().map(|c| middle(c)).collect();
    let widest = widths.iter().copied().fold(0.0, f32::max);
    let mut n = 0;
    curves.retain(|_| {
        n += 1;
        widths[n - 1] >= thin * widest
    });
    curves
        .into_iter()
        .map(|path| {
            let on_dash = path.iter().filter(|q| dash_pts.iter().any(|d| (d.0 - q.0).hypot(d.1 - q.1) <= 2.5)).count();
            Curve { dashed: on_dash * 10 >= path.len() * 3, path }
        })
        .collect()
}

/// The points on from `from` along `way` while curve-wide ink goes on (its middle across the way within a stroke and a
/// half of where it was heading, its run across at least 8 tenths of `stroke` less a pixel, not a grid line a little thinner; gaps
/// of 3.5 points crossed, as a dashed
/// curve's), every half point, the way turning slowly with the ink; to the frame at most.
#[allow(clippy::too_many_arguments)]
fn carry_on(img: &crate::PageImage, k: f32, from: (f32, f32), way: (f32, f32), frame: Rect, skip: &[Rect], colour: Colour, stroke: f32) -> Vec<(f32, f32)> {
    let l = way.0.hypot(way.1);
    if l < 1e-3 {
        return vec![];
    }
    let (mut ux, mut uy) = (way.0 / l, way.1 / l);
    let words = |x: f32, y: f32| skip.iter().any(|s| s.x0 <= x && x <= s.x1 && s.y0 <= y && y <= s.y1);
    let ink = |x: f32, y: f32| !words(x, y) && graph::ink_of(img, (x * k).floor() as i64, (y * k).floor() as i64, colour);
    let (mut p, mut out, mut gap) = (from, vec![], 0.0f32);
    let reach = 1.5 * stroke.max(0.5);
    for _ in 0..4000 {
        let q = (p.0 + ux * 0.5, p.1 + uy * 0.5);
        if q.0 < frame.x0 + 1.0 || q.0 > frame.x1 - 1.0 || q.1 < frame.y0 + 1.0 || q.1 > frame.y1 - 1.0 {
            break;
        }
        // the run of ink across the way nearest q
        let samples: Vec<f32> = (-(reach / 0.125) as i32..=(reach / 0.125) as i32).map(|j| j as f32 * 0.125).filter(|&t| ink(q.0 - uy * t, q.1 + ux * t)).collect();
        let centre = samples.iter().copied().min_by(|a, b| a.abs().total_cmp(&b.abs()));
        let run = centre.map(|c| {
            let (mut lo, mut hi) = (c, c);
            while samples.contains(&(lo - 0.125)) {
                lo -= 0.125;
            }
            while samples.contains(&(hi + 0.125)) {
                hi += 0.125;
            }
            (lo, hi)
        });
        match run.filter(|r| r.1 - r.0 + 0.125 >= 0.8 * stroke - 1.0 / k) {
            Some((lo, hi)) => {
                let m = (lo + hi) / 2.0;
                let next = (q.0 - uy * m, q.1 + ux * m);
                let (dx, dy) = (next.0 - p.0, next.1 - p.1);
                let d = dx.hypot(dy).max(1e-6);
                let (nx, ny) = (0.85 * ux + 0.15 * dx / d, 0.85 * uy + 0.15 * dy / d);
                let n = nx.hypot(ny).max(1e-6);
                (ux, uy) = (nx / n, ny / n);
                p = next;
                out.push(p);
                gap = 0.0;
            }
            None => {
                gap += 0.5;
                if gap > 3.5 {
                    break;
                }
                p = q;
            }
        }
    }
    // not ending in a gap
    while gap > 0.0 && !out.is_empty() {
        let last = out[out.len() - 1];
        if ink(last.0, last.1) {
            break;
        }
        out.pop();
    }
    out
}

/// Joins pieces of one curve (tracklets, as in multiple-target tracking): a piece's right end to another's left
/// end where the other starts on the piece's last half (they overlap) or within 10 points ahead of its end (60 when
/// the gap crosses a word: a label laid on the curve; not across a gap when either is level and straight), going on the same way (30 degrees across the gap and between
/// the two); the cheapest joins first (degrees off the way, and 2 a point of gap), each end once. Then a piece lying
/// along another for 6 tenths of its length is that one.
fn link_pieces(pieces: Vec<Vec<(f32, f32)>>, together: f32, skip: &[Rect]) -> Vec<Vec<(f32, f32)>> {
    let way = |p: &[(f32, f32)], from_end: bool| -> (f32, f32) {
        let n = p.len();
        let (a, b) = if from_end { (p[n.saturating_sub(9)], p[n - 1]) } else { (p[0], p[8.min(n - 1)]) };
        let l = (b.0 - a.0).hypot(b.1 - a.1).max(1e-6);
        ((b.0 - a.0) / l, (b.1 - a.1) / l)
    };
    let deg = |u: (f32, f32), v: (f32, f32)| (u.0 * v.0 + u.1 * v.1).clamp(-1.0, 1.0).acos().to_degrees();
    // (cost, i, j, where on i the join is)
    let mut joins = vec![];
    for (i, a) in pieces.iter().enumerate() {
        for (j, b) in pieces.iter().enumerate() {
            if i == j || b[b.len() - 1].0 <= a[a.len() - 1].0 {
                continue;
            }
            let s = b[0];
            let end = a[a.len() - 1];
            // overlapping: b starts on a's last half
            let on = a.iter().enumerate().skip(a.len() / 2).map(|(m, q)| ((q.0 - s.0).hypot(q.1 - s.1), m)).min_by(|x, y| x.0.total_cmp(&y.0));
            let (wa, wb) = (way(a, true), way(b, false));
            let flat = |p: &[(f32, f32)]| (p[p.len() - 1].1 - p[0].1).abs() < 1.0 && p.iter().all(|q| (q.1 - p[0].1).abs() < 0.7);
            if let Some((d, m)) = on.filter(|o| o.0 <= together) {
                let c = deg(wa, wb) + d;
                // onto a level straight piece (a grid line the curve crosses, or a flat stretch) only going level
                let most = if flat(a) || flat(b) { 12.0 } else { 30.0 };
                if deg(wa, wb) <= most {
                    joins.push((c, i, j, m));
                }
                continue;
            }
            let gap = (s.0 - end.0, s.1 - end.1);
            let g = gap.0.hypot(gap.1);
            let over_word = || (1..20).map(|n| n as f32 / 20.0).any(|t| skip.iter().any(|r| r.x0 <= end.0 + gap.0 * t && end.0 + gap.0 * t <= r.x1 && r.y0 <= end.1 + gap.1 * t && end.1 + gap.1 * t <= r.y1));
            // (a level straight piece, a seed on a flat stretch or a grid line, only by overlap)
            if g > 1e-3 && !flat(a) && !flat(b) && (g <= 10.0 || (g <= 60.0 && over_word())) {
                let wg = (gap.0 / g, gap.1 / g);
                if deg(wa, wg) <= 30.0 && deg(wg, wb) <= 30.0 && deg(wa, wb) <= 30.0 {
                    joins.push((deg(wa, wg) + deg(wg, wb) + 2.0 * g, i, j, a.len() - 1));
                }
            }
        }
    }
    joins.sort_by(|x, y| x.0.total_cmp(&y.0));
    let (mut next, mut prev) = (vec![None; pieces.len()], vec![None; pieces.len()]);
    for &(_, i, j, m) in &joins {
        if next[i].is_some() || prev[j].is_some() {
            continue;
        }
        // no ring: j does not lead back to i
        let mut k = Some(j);
        let mut ring = false;
        while let Some(x) = k {
            if x == i {
                ring = true;
                break;
            }
            k = next[x].map(|(n, _)| n);
        }
        if ring {
            continue;
        }
        next[i] = Some((j, m));
        prev[j] = Some(i);
    }
    let mut out: Vec<Vec<(f32, f32)>> = vec![];
    for start in (0..pieces.len()).filter(|&i| prev[i].is_none()) {
        let mut path = vec![];
        let mut cur = start;
        loop {
            match next[cur] {
                Some((n, m)) => {
                    path.extend_from_slice(&pieces[cur][..=m]);
                    cur = n;
                }
                None => {
                    path.extend_from_slice(&pieces[cur]);
                    break;
                }
            }
        }
        out.push(path);
    }
    // a piece along another for 6 tenths of its length, or along the others together for 9 tenths (made of two
    // curves' parts, after a wrong turn at a crossing), is no curve of its own: the most covered goes first (the
    // shorter of equals), and again
    let mut kept = out;
    loop {
        let cover = |i: usize, others: &[usize]| {
            let p = &kept[i];
            let on = |c: &[(f32, f32)], q: &(f32, f32)| c.iter().any(|r| (r.0 - q.0).abs() <= together && (r.1 - q.1).abs() <= together && (r.0 - q.0).hypot(r.1 - q.1) <= together);
            let one = others.iter().map(|&j| p.iter().filter(|q| on(&kept[j], q)).count()).max().unwrap_or(0);
            let all = p.iter().filter(|q| others.iter().any(|&j| on(&kept[j], q))).count();
            (one as f32 / p.len() as f32, all as f32 / p.len() as f32)
        };
        let worst = (0..kept.len())
            .map(|i| {
                let others: Vec<usize> = (0..kept.len()).filter(|&j| j != i).collect();
                let (one, all) = cover(i, &others);
                (i, one.max(all - 0.3))
            })
            .filter(|&(_, c)| c >= 0.6)
            .max_by(|a, b| a.1.total_cmp(&b.1).then(length(&kept[b.0]).total_cmp(&length(&kept[a.0]))));
        match worst {
            Some((i, _)) => {
                kept.remove(i);
            }
            None => break,
        }
    }
    kept.sort_by(|a, b| a[0].0.total_cmp(&b[0].0));
    kept
}

fn length(p: &[(f32, f32)]) -> f32 {
    p.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
}

/// Where two curves come within `together` points of each other and part again, with 10 points of each before and
/// after: the ways in and out (chords of 10 points); the parts after the meeting swapped when each then goes on more
/// nearly straight (by 10 degrees in all).
fn swap_at_meetings(curves: &mut [Vec<(f32, f32)>], together: f32) {
    let angle = |u: (f32, f32), v: (f32, f32)| {
        let c = (u.0 * v.0 + u.1 * v.1) / (u.0.hypot(u.1) * v.0.hypot(v.1)).max(1e-6);
        c.clamp(-1.0, 1.0).acos().to_degrees()
    };
    // the point of a path `d` points along it from index `i` (back when `d` < 0)
    let walk = |p: &[(f32, f32)], i: usize, d: f32| {
        let mut gone = 0.0;
        let mut j = i;
        loop {
            let n = if d < 0.0 { j.checked_sub(1) } else { Some(j + 1).filter(|&n| n < p.len()) };
            let Some(n) = n else { return None };
            gone += (p[n].0 - p[j].0).hypot(p[n].1 - p[j].1);
            j = n;
            if gone >= d.abs() {
                return Some(j);
            }
        }
    };
    for a in 0..curves.len() {
        for b in a + 1..curves.len() {
            // the stretch of `a` that lies within `together` of `b`, and where on `b`
            let nearest = |p: (f32, f32), c: &[(f32, f32)]| c.iter().enumerate().map(|(i, q)| ((q.0 - p.0).hypot(q.1 - p.1), i)).min_by(|x, y| x.0.total_cmp(&y.0));
            let close: Vec<Option<usize>> = curves[a].iter().map(|&p| nearest(p, &curves[b]).filter(|n| n.0 <= together).map(|n| n.1)).collect();
            let mut n = 0;
            while n < close.len() {
                if close[n].is_none() {
                    n += 1;
                    continue;
                }
                let start = n;
                while n < close.len() && close[n].is_some() {
                    n += 1;
                }
                let (ia0, ia1) = (start, n - 1);
                let (ib0, ib1) = (close[ia0].unwrap_or(0), close[ia1].unwrap_or(0));
                let (pa, pb) = (&curves[a], &curves[b]);
                let ends = (walk(pa, ia0, -10.0), walk(pa, ia1, 10.0), walk(pb, ib0.min(ib1), -10.0), walk(pb, ib0.max(ib1), 10.0));
                let (Some(_), Some(_), Some(_), Some(_)) = ends else { continue };
                let chord = |p: &[(f32, f32)], i: usize, d: f32| -> Option<(f32, f32)> {
                    let j = walk(p, i, d)?;
                    Some(if d < 0.0 { (p[i].0 - p[j].0, p[i].1 - p[j].1) } else { (p[j].0 - p[i].0, p[j].1 - p[i].1) })
                };
                let (Some(ain), Some(aout), Some(bin), Some(bout)) = (chord(pa, ia0, -10.0), chord(pa, ia1, 10.0), chord(pb, ib0.min(ib1), -10.0), chord(pb, ib0.max(ib1), 10.0)) else { continue };
                let kept = angle(ain, aout) + angle(bin, bout);
                let swapped = angle(ain, bout) + angle(bin, aout);
                if swapped + 10.0 < kept {
                    // swap after the middle of the meeting
                    let (ma, mb) = ((ia0 + ia1) / 2, (ib0 + ib1) / 2);
                    let tail_a: Vec<_> = curves[a][ma + 1..].to_vec();
                    let tail_b: Vec<_> = curves[b][mb + 1..].to_vec();
                    curves[a].truncate(ma + 1);
                    curves[a].extend(tail_b);
                    curves[b].truncate(mb + 1);
                    curves[b].extend(tail_a);
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: usize, h: usize) -> crate::PageImage {
        crate::PageImage { width: w, height: h, rgba: vec![255u8; w * h * 4] }
    }

    fn draw(img: &mut crate::PageImage, k: f32, f: impl Fn(f32) -> f32, x0: f32, x1: f32, wide: f32) {
        let mut x = x0;
        while x <= x1 {
            let y = f(x);
            let n = (wide / 0.1) as i32;
            for j in -n / 2..=n / 2 {
                let (px, py) = ((x * k) as usize, ((y + j as f32 * 0.1) * k) as usize);
                if px < img.width && py < img.height {
                    let i = (py * img.width + px) * 4;
                    img.rgba[i..i + 3].copy_from_slice(&[0, 0, 0]);
                }
            }
            x += 0.02;
        }
    }

    #[test]
    fn three_curves_crossing_at_one_point_and_a_grid_are_three_curves_each_its_own_way() {
        let k = 2.0;
        let mut img = page(440, 340);
        let frame = Rect { x0: 20.0, y0: 20.0, x1: 200.0, y1: 160.0 };
        // the frame and a thin grid
        for x in [20.0, 200.0] {
            for y in 0..560 {
                let (px, py) = ((x * k) as usize, (20.0 * k) as usize + y / 2);
                let i = (py * img.width + px) * 4;
                img.rgba[i..i + 3].copy_from_slice(&[0, 0, 0]);
            }
        }
        draw(&mut img, k, |_| 20.0, 20.0, 200.0, 1.0);
        draw(&mut img, k, |_| 160.0, 20.0, 200.0, 1.0);
        for y in [50.0, 80.0, 110.0, 140.0] {
            draw(&mut img, k, |_| y, 20.0, 200.0, 0.4);
        }
        // three lines through (110, 90) at slopes -0.6, 0.1, 0.8
        let lines = [-0.6f32, 0.1, 0.8];
        for s in lines {
            draw(&mut img, k, move |x| 90.0 + s * (x - 110.0), 30.0, 190.0, 1.5);
        }
        let curves = all_curves(&img, k, frame, &[], Colour::Any, None);
        assert_eq!(curves.len(), 3, "{:?}", curves.iter().map(|c| (c.path[0], c.path[c.path.len() - 1])).collect::<Vec<_>>());
        // each curve is one of the lines from one end to the other, through the crossing
        for s in lines {
            let on = |p: &(f32, f32)| (p.1 - (90.0 + s * (p.0 - 110.0))).abs() < 1.5;
            let c = curves.iter().find(|c| c.path.iter().filter(|p| on(p)).count() * 10 >= c.path.len() * 9);
            let c = c.unwrap_or_else(|| panic!("no curve along slope {s}"));
            assert!(c.path[0].0 < 45.0 && c.path[c.path.len() - 1].0 > 175.0, "slope {s}: {:?} .. {:?}", c.path[0], c.path[c.path.len() - 1]);
            assert!(!c.dashed);
        }
    }
}
