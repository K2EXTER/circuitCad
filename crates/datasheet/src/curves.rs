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
    // each curve's centre line then finer than the pixels (graph::centre_line), on the picture it was read on
    let fine = |curves: Vec<Curve>, pic: &crate::PageImage| curves.into_iter().map(|c| Curve { path: graph::centre_line(pic, k, &c.path, colour, stroke), ..c }).collect();
    if grid.get(grid.len() / 2).is_some_and(|&g| g >= 0.4 * stroke) {
        let clean = crate::gridmask::without_grid(img, k, frame, colour, places.as_ref());
        fine(curves_on(&clean, img, k, frame, skip, colour, places.as_ref()), &clean)
    } else {
        fine(curves_on(img, img, k, frame, skip, colour, places.as_ref()), img)
    }
}

/// [`all_curves`] of a plot whose curves are told apart by their colours (ADI's PSRR plots: ten colours, some pale,
/// running over one another): with `colour` [`Colour::Any`] and two or more curve colours in the frame
/// ([`graph::curve_tints`]), each colour's curves ([`Colour::Tint`]: the colour mixed with the paper's white, its
/// smooth edges and pale tints too; ADI's navy apart from its blue) and the black ones (no coloured pixel), longest
/// first, each with 10 points of its own (off the curves kept: one read twice goes). Else as [`all_curves`].
pub fn all_curves_by_colour(img: &crate::PageImage, k: f32, frame: Rect, skip: &[Rect], colour: Colour, axes: Option<&crate::axes::ReadAxes>) -> Vec<Curve> {
    if colour != Colour::Any {
        return all_curves(img, k, frame, skip, colour, axes);
    }
    let tints = graph::curve_tints(img, k, frame);
    if tints.len() < 2 {
        return all_curves(img, k, frame, skip, colour, axes);
    }
    // (each curve with the colour it was read in)
    // (each colour read on the page with the pixels nearer another colour greyed)
    let mut all: Vec<(Curve, Colour)> = (0..tints.len())
        .flat_map(|i| {
            let only = graph::only_tint(img, k, frame, &tints, i);
            let t = tints[i];
            all_curves(&only, k, frame, skip, Colour::Tint(t), axes).into_iter().map(move |c| (c, Colour::Tint(t)))
        })
        .collect();
    all.extend(all_curves(img, k, frame, skip, Colour::Like([0, 0, 0]), axes).into_iter().map(|c| (c, Colour::Like([0, 0, 0]))));
    // each curve read by its colour carried on from its ends along any curve's ink: where curves run on one another
    // (ADI's outputs all at 5 V), the one drawn last hides the others, and they share its values there
    for (c, colour) in all.iter_mut() {
        if !matches!(colour, Colour::Tint(_)) || c.path.len() < 10 {
            continue;
        }
        let p = &c.path;
        let n = p.len();
        let wide = graph::middle_width(img, k, p, *colour);
        let back = (p[0].0 - p[8].0, p[0].1 - p[8].1);
        let on = (p[n - 1].0 - p[n - 9].0, p[n - 1].1 - p[n - 9].1);
        let mut head = carry_on(img, k, p[0], back, frame, skip, Colour::Any, wide, 1.0);
        let tail = carry_on(img, k, p[n - 1], on, frame, skip, Colour::Any, wide, 1.0);
        head.reverse();
        head.extend_from_slice(p);
        head.extend(tail);
        c.path = head;
    }
    all.sort_by(|a, b| length(&b.0.path).total_cmp(&length(&a.0.path)));
    let mut kept: Vec<(Curve, Colour)> = vec![];
    for c in all {
        // (curves of a plot share long stretches, ADI's outputs all flat at 5 V: a curve of 10 points of its own is one)
        let off: Vec<bool> = c.0.path.iter().map(|q| !kept.iter().any(|o| o.0.path.iter().any(|r| (r.0 - q.0).abs() <= 1.0 && (r.1 - q.1).abs() <= 1.0))).collect();
        let own: f32 = c.0.path.windows(2).zip(off.windows(2)).filter(|(_, o)| o[0] && o[1]).map(|(w, _)| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum();
        if own >= 10.0 {
            kept.push(c);
        }
    }
    // a black line much thinner than the coloured curves (the labels' leaders: read alone in
    // black, nothing wider told them from curves): under 6 tenths of the coloured curves' middle width
    let widths: Vec<f32> = kept.iter().map(|(c, colour)| graph::middle_width(img, k, &c.path, *colour)).collect();
    let mut sorted: Vec<f32> = kept.iter().zip(&widths).filter(|((_, colour), _)| matches!(colour, Colour::Tint(_))).map(|(_, &w)| w).collect();
    sorted.sort_by(f32::total_cmp);
    let middle = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    // and a black line within a small box (under 3 tenths of the frame across and 35 hundredths up: a legend's black
    // letters, broken into pieces that look dashed)
    let small = |c: &Curve| {
        let (x0, x1) = c.path.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
        let (y0, y1) = c.path.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        x1 - x0 < 0.3 * (frame.x1 - frame.x0) && y1 - y0 < 0.35 * (frame.y1 - frame.y0)
    };
    kept.into_iter().zip(widths).filter(|((c, colour), w)| matches!(colour, Colour::Tint(_)) || (*w >= 0.6 * middle && !small(c))).map(|((c, _), _)| c).collect()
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
    let words = |x: f32, y: f32| skip.iter().any(|s| s.contains((x, y)));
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
    // the curves found: a grid of their points (2 points a cell) to tell what lies on them
    let mut curves: Vec<Vec<(f32, f32)>> = vec![];
    let mut seen_style: Vec<bool> = vec![];
    let near = |curves: &[Vec<(f32, f32)>], q: (f32, f32), d: f32| curves.iter().position(|c| c.iter().any(|p| (p.0 - q.0).abs() <= d && (p.1 - q.1).abs() <= d && (p.0 - q.0).hypot(p.1 - q.1) <= d));
    // how much thinner than the widest curves a curve may be: with the grid's places known (its lines left out by
    // place, not by width) 4 tenths, so a dashed curve thinner than the solid ones is one (SS22); else 6 tenths
    let thin = if places.is_some() { 0.4 } else { 0.6 };
    // two lines are one within half a stroke (0.75 to 1.5 points): curves drawn side by side, 3 points apart in a
    // thick bundle (SS22's 25 ℃ dashed and -40 ℃ solid), are two
    let together = (0.5 * stroke).clamp(0.75, 1.5);
    let on_grid = |q: (f32, f32)| places.is_some_and(|g| g.xs.iter().any(|v| (v - q.0).abs() <= 0.75) || g.ys.iter().any(|v| (v - q.1).abs() <= 0.75));
    for &(x, a, b) in &runs {
        let mid = (x, (a + b) / 2.0);
        // a line thinner than the curves (a grid's, an arrow's), on a grid line, or on a curve found already
        if graph::stroke_width_at(img, k, mid, colour) < thin * stroke || (on_grid(mid) && graph::stroke_width_at(img, k, mid, colour) < stroke) || near(&curves, mid, together).is_some() {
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
        let along = |c: &[(f32, f32)], p: &[(f32, f32)]| p.iter().filter(|q| c.iter().any(|r| (r.0 - q.0).hypot(r.1 - q.1) <= together)).count() as f32 / p.len() as f32;
        // a curve is drawn one way all along: the seed's stretch of the path, up to where it turns from dashed to
        // solid or back (the tracer may miss where a dashed curve runs onto a solid one beside it)
        let (path, decided) = one_style(orig, k, path, mid, colour);
        if path.len() < 4 {
            continue;
        }
        // (of the same style: a dashed curve beside a solid one is another curve)
        // (the whole path's gaps tell its style; a short one, a dash or two, takes the style decided about the seed)
        let style = if length(&path) >= 20.0 { is_dashed(orig, k, &path, colour) } else { decided.unwrap_or_else(|| is_dashed(orig, k, &path, colour)) };
        match (0..curves.len()).find(|&i| seen_style[i] == style && (along(&curves[i], &path) >= 0.6 || along(&path, &curves[i]) >= 0.6)) {
            Some(i) if length(&path) > length(&curves[i]) => curves[i] = path,
            Some(_) => {}
            None => {
                curves.push(path);
                seen_style.push(style);
            }
        }
    }
    // each piece's ends carried on straight along curve-wide ink (the tracer does not start on a level stretch,
    // nor always go on along one: to it a level line may be a grid's)
    let styles = seen_style;
    let curves: Vec<Vec<(f32, f32)>> = curves
        .into_iter()
        .zip(&styles)
        .map(|(mut c, &dashed)| {
            let n = c.len();
            // as wide as the piece itself near the end (not a grid line a little thinner it ends on; a dashed curve may
            // be thinner than the solid ones, down to 4 tenths of them)
            let wide = |pts: &[(f32, f32)]| {
                let mut w: Vec<f32> = pts.iter().map(|&p| graph::stroke_width_at(orig, k, p, colour)).collect();
                w.sort_by(f32::total_cmp);
                w[w.len() / 2].max(0.4 * stroke)
            };
            let back = (c[0].0 - c[8.min(n - 1)].0, c[0].1 - c[8.min(n - 1)].1);
            let gap_max = if dashed { 3.5 } else { 1.0 };
            let mut head = carry_on(orig, k, c[0], back, frame, skip, colour, wide(&c[..10.min(n)]), gap_max);
            let on = (c[n - 1].0 - c[n.saturating_sub(9)].0, c[n - 1].1 - c[n.saturating_sub(9)].1);
            let tail = carry_on(orig, k, c[n - 1], on, frame, skip, colour, wide(&c[n.saturating_sub(10)..]), gap_max);
            let mid = c[n / 2];
            head.reverse();
            head.extend(c);
            c = head;
            c.extend(tail);
            // (carried on into the other style: a dash's piece run onto a solid curve it meets, cut back)
            one_style(orig, k, c, mid, colour).0
        })
        .collect();
    // a curve is drawn one way all along: dashed pieces are joined only to dashed ones, and taken for one only
    let mut curves = link_pieces(orig, k, colour, curves, &styles, together, skip);
    swap_at_meetings(&mut curves, together, img, k, colour);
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
    // a line on the grid's places for 8 tenths of its points: the grid's lines (a log plot's heavier decade lines, as
    // wide as the curves, joined into one line across a step)
    curves.retain(|c| (c.iter().filter(|&&q| on_grid(q)).count() as f32) < 0.8 * c.len() as f32);
    // a line much thinner than the curves (a label's leader, a grid line a tracer went along): its middle width less
    // than `thin` of the widest curve's
    let widths: Vec<f32> = curves.iter().map(|c| graph::middle_width(orig, k, c, colour)).collect();
    // a plot's curves go one way (a diode's current, a transistor's, rising with the voltage; a capacitance falling):
    // with two or more going one way and none the other but this, a curve going the other way (by 2 points or more)
    // that is short (under half the others' middle length) or thin (under 7 tenths of their middle width) is a
    // label's leader or an arrow
    let rise = |c: &[(f32, f32)]| c[c.len() - 1].1 - c[0].1;
    let (up, down) = (curves.iter().filter(|c| rise(c) < -2.0).count(), curves.iter().filter(|c| rise(c) > 2.0).count());
    let lone = if up >= 2 && down == 1 { curves.iter().position(|c| rise(c) > 2.0) } else if down >= 2 && up == 1 { curves.iter().position(|c| rise(c) < -2.0) } else { None };
    let (curves, widths) = match lone {
        Some(i) => {
            let mid = |mut v: Vec<f32>| {
                v.sort_by(f32::total_cmp);
                v[v.len() / 2]
            };
            let others = (0..curves.len()).filter(|&j| j != i);
            let (len, wide) = (mid(others.clone().map(|j| length(&curves[j])).collect()), mid(others.map(|j| widths[j]).collect()));
            if length(&curves[i]) < 0.5 * len || widths[i] < 0.7 * wide {
                let keep = |j: &usize| *j != i;
                ((0..curves.len()).filter(keep).map(|j| curves[j].clone()).collect(), (0..widths.len()).filter(keep).map(|j| widths[j]).collect())
            } else {
                (curves, widths)
            }
        }
        None => (curves, widths),
    };
    let mut curves = curves;
    let wide = wide_enough(&widths, thin);
    let mut n = 0;
    curves.retain(|_| {
        n += 1;
        wide[n - 1]
    });
    curves
        .into_iter()
        .map(|path| {
            Curve { dashed: is_dashed(orig, k, &path, colour), path }
        })
        .collect()
}

/// Which lines are wide enough to be curves: `thin` of the widest at least. The widest is of the widths up to twice
/// their middle: a curve lying along a bundle of others measures as wide as the bundle (IRF520's 9 curves meeting at
/// the lower left read 6.4 points beside their 1.5), and that is no line's width to measure the others by.
fn wide_enough(widths: &[f32], thin: f32) -> Vec<bool> {
    let mut sorted = widths.to_vec();
    sorted.sort_by(f32::total_cmp);
    let middle = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let widest = widths.iter().copied().filter(|&w| w <= 2.0 * middle).fold(0.0, f32::max);
    widths.iter().map(|&w| w >= thin * widest).collect()
}

/// The points on from `from` along `way` while curve-wide ink goes on (its middle across the way within a stroke and a
/// half of where it was heading, its run across at least 8 tenths of `stroke` less a pixel, not a grid line a little
/// thinner), every half point, the way turning slowly with the ink; to the frame at most. Gaps up to `gap_max` points
/// are crossed: 3.5 for a dashed curve, one point for a solid one (a solid curve has no gaps but where its reading
/// misses a pixel: going on across gaps, it would run on along a dashed curve it meets).
#[allow(clippy::too_many_arguments)]
pub(crate) fn carry_on(img: &crate::PageImage, k: f32, from: (f32, f32), way: (f32, f32), frame: Rect, skip: &[Rect], colour: Colour, stroke: f32, gap_max: f32) -> Vec<(f32, f32)> {
    let l = way.0.hypot(way.1);
    if l < 1e-3 {
        return vec![];
    }
    let (mut ux, mut uy) = (way.0 / l, way.1 / l);
    let words = |x: f32, y: f32| skip.iter().any(|s| s.contains((x, y)));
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
                if gap > gap_max {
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

/// Joins pieces of one curve (tracklets, as in multiple-target tracking): a piece's right end to another's left end
/// where the other starts on the piece's last half (they overlap) or within 10 points ahead of its end (60 when the gap
/// crosses a word: a label laid on the curve; not across a gap when either is level and straight), going on the same
/// way (30 degrees across the gap and between the two; 12 onto a level straight piece), both `dashed` or both solid;
/// the cheapest joins first (degrees off the way, and 2 a point of gap), each end once. Then a piece lying along
/// another of its style for 6 tenths of its length, or along the others for 9 tenths, is no curve of its own.
/// How strongly a curve ending at `end` going `wa` (a unit vector) votes for one going on from `start` the way `wb`:
/// tensor voting's stick field (Medioni, Lee and Tang). The smooth way on is the circle through both touching `wa` at
/// `end`; its arc length s and curvature κ give exp(−(s² + c κ²) / σ²), c = −16 ln 0.1 (σ − 1) / π². None beyond 45
/// degrees off `wa` (the field's reach); `wb` off the circle's way at `start` by more than 25 degrees (45 for a reach
/// σ over 20 points) is no vote, and takes from it as it grows.
fn stick_vote(end: (f32, f32), wa: (f32, f32), start: (f32, f32), wb: (f32, f32), sigma: f32) -> Option<f32> {
    let (gx, gy) = (start.0 - end.0, start.1 - end.1);
    let l = gx.hypot(gy);
    if l < 1e-4 {
        return Some(1.0);
    }
    let theta = (wa.0 * gy - wa.1 * gx).atan2(wa.0 * gx + wa.1 * gy);
    if theta.abs() > std::f32::consts::FRAC_PI_4 {
        return None;
    }
    let s = if theta.abs() < 1e-4 { l } else { theta * l / theta.sin() };
    let kappa = 2.0 * theta.sin() / l;
    let c = -16.0 * 0.1f32.ln() * (sigma - 1.0) / (std::f32::consts::PI * std::f32::consts::PI);
    // the circle's way at start: wa turned by 2θ
    let (cs, sn) = ((2.0 * theta).cos(), (2.0 * theta).sin());
    let on = (wa.0 * cs - wa.1 * sn, wa.0 * sn + wa.1 * cs);
    // (over a long reach the bend may change along the way: more room off the circle)
    let off = (on.0 * wb.0 + on.1 * wb.1).clamp(-1.0, 1.0).acos().to_degrees();
    let room = if sigma > 20.0 { 45.0 } else { 25.0 };
    if off > room {
        return None;
    }
    Some((-(s * s + c * kappa * kappa) / (sigma * sigma)).exp() * (-(off / room).powi(2)).exp())
}

#[allow(clippy::too_many_arguments)]
fn link_pieces(img: &crate::PageImage, k: f32, colour: Colour, pieces: Vec<Vec<(f32, f32)>>, dashed: &[bool], together: f32, skip: &[Rect]) -> Vec<Vec<(f32, f32)>> {
    let way = |p: &[(f32, f32)], from_end: bool| -> (f32, f32) {
        let n = p.len();
        let (a, b) = if from_end { (p[n.saturating_sub(9)], p[n - 1]) } else { (p[0], p[8.min(n - 1)]) };
        let l = (b.0 - a.0).hypot(b.1 - a.1).max(1e-6);
        ((b.0 - a.0) / l, (b.1 - a.1) / l)
    };
    let deg = |u: (f32, f32), v: (f32, f32)| (u.0 * v.0 + u.1 * v.1).clamp(-1.0, 1.0).acos().to_degrees();
    // a curve hidden along the way on: 8 tenths of the circle from `end` (going `wa`) to `start` on ink, half of it for a
    // dashed curve (where it runs alongside or over other curves, its own ink not told from theirs)
    let hidden = |end: (f32, f32), wa: (f32, f32), start: (f32, f32), dashed: bool| {
        let (gx, gy) = (start.0 - end.0, start.1 - end.1);
        let l = gx.hypot(gy);
        let theta = (wa.0 * gy - wa.1 * gx).atan2(wa.0 * gx + wa.1 * gy);
        let n = (l / 0.5).ceil().max(2.0) as usize;
        let on = (1..n)
            .filter(|&i| {
                // the point at the fraction t of the chord, moved off it onto the circle (sagitta of the arc so far)
                let t = i as f32 / n as f32;
                let (px, py) = (end.0 + gx * t, end.1 + gy * t);
                let h = l * t * (1.0 - t) * theta.tan().clamp(-1.0, 1.0);
                let (nx, ny) = (-gy / l, gx / l);
                let q = (px + nx * h, py + ny * h);
                // (a curve read by its colour is hidden under curves of other colours: any curve's ink hides it)
                let covered = |x: i64, y: i64| graph::ink_of(img, x, y, colour) || (matches!(colour, Colour::Tint(_)) && graph::ink_of(img, x, y, Colour::Any));
                [-0.5f32, 0.0, 0.5].iter().any(|&o| covered(((q.0 + nx * o) * k).floor() as i64, ((q.1 + ny * o) * k).floor() as i64))
            })
            .count();
        on as f32 >= if dashed { 0.5 } else { 0.8 } * (n - 1) as f32
    };
    // (cost, i, j, where on i the join is)
    let mut joins = vec![];
    for (i, a) in pieces.iter().enumerate() {
        for (j, b) in pieces.iter().enumerate() {
            if i == j || b[b.len() - 1].0 <= a[a.len() - 1].0 || dashed[i] != dashed[j] {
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
            let over_word = || (1..20).map(|n| n as f32 / 20.0).any(|t| skip.iter().any(|r| r.contains((end.0 + gap.0 * t, end.1 + gap.1 * t))));
            // (a level straight piece, a seed on a flat stretch or a grid line, only by overlap)
            // across a gap: as strongly as a's end votes for b's start going on smoothly (tensor voting); a wider
            // reach across a word printed over the curve
            if g > 1e-3 && !flat(a) && !flat(b) && g <= 60.0 {
                let sigma = if g > 10.0 && (over_word() || hidden(end, wa, s, dashed[i])) { 60.0 } else { 8.0 };
                if let Some(v) = stick_vote(end, wa, s, wb, sigma).filter(|&v| v >= 0.25) {
                    joins.push((60.0 * (1.0 - v), i, j, a.len() - 1));
                }
            }
        }
    }
    // all the joins at once, the least cost in all (min-cost flow, as Zhang, Li and Nevatia's tracking of many objects,
    // 2008, which joins pieces of tracks): each piece's end to at most one start, each join's cost less what a join is
    // worth (60, the most a join may cost), a piece left unjoined 0. Joins only go on rightwards: no ring
    let n = pieces.len();
    let mut cost = vec![vec![f32::INFINITY; n]; n];
    let mut at = vec![vec![0usize; n]; n];
    for &(c, i, j, m) in &joins {
        if c - 60.0 < cost[i][j] {
            cost[i][j] = c - 60.0;
            at[i][j] = m;
        }
    }
    let (mut next, mut prev) = (vec![None; n], vec![None; n]);
    for (i, j) in crate::curve_names::assign(&cost, 0.0).into_iter().enumerate() {
        if let Some(j) = j.filter(|&j| cost[i][j].is_finite()) {
            next[i] = Some((j, at[i][j]));
            prev[j] = Some(i);
        }
    }
    let mut out: Vec<Vec<(f32, f32)>> = vec![];
    let mut style: Vec<bool> = vec![];
    for start in (0..pieces.len()).filter(|&i| prev[i].is_none()) {
        style.push(dashed[start]);
        let mut path = vec![];
        let mut cur = start;
        loop {
            match next[cur] {
                Some((n, m)) => {
                    path.extend_from_slice(&pieces[cur][..=m]);
                    // across a gap of over 3 points: along the ink between (the least-cost way, as "both ends given"),
                    // where it is not much longer than the gap
                    let (e, st) = (pieces[cur][m], pieces[n][0]);
                    let g = (st.0 - e.0).hypot(st.1 - e.1);
                    if g > 3.0 {
                        let t = graph::trace_between(img, k, e, st, skip, colour).path;
                        if t.len() >= 2 && length(&t) <= 1.5 * g && (t[0].0 - e.0).hypot(t[0].1 - e.1) <= 2.0 && (t[t.len() - 1].0 - st.0).hypot(t[t.len() - 1].1 - st.1) <= 2.0 {
                            path.extend_from_slice(&t[1..t.len() - 1]);
                        }
                    }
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
        let same = |i: usize, j: usize| style[i] == style[j];
        let cover = |i: usize, others: &[usize]| {
            let p = &kept[i];
            let on = |c: &[(f32, f32)], q: &(f32, f32)| c.iter().any(|r| (r.0 - q.0).abs() <= together && (r.1 - q.1).abs() <= together && (r.0 - q.0).hypot(r.1 - q.1) <= together);
            let one = others.iter().map(|&j| p.iter().filter(|q| on(&kept[j], q)).count()).max().unwrap_or(0);
            let all = p.iter().filter(|q| others.iter().any(|&j| on(&kept[j], q))).count();
            (one as f32 / p.len() as f32, all as f32 / p.len() as f32)
        };
        let worst = (0..kept.len())
            .map(|i| {
                let others: Vec<usize> = (0..kept.len()).filter(|&j| j != i && same(i, j)).collect();
                let (one, all) = cover(i, &others);
                (i, one.max(all - 0.3))
            })
            .filter(|&(_, c)| c >= 0.6)
            .max_by(|a, b| a.1.total_cmp(&b.1).then(length(&kept[b.0]).total_cmp(&length(&kept[a.0]))));
        match worst {
            Some((i, _)) => {
                kept.remove(i);
                style.remove(i);
            }
            None => break,
        }
    }
    kept.sort_by(|a, b| a[0].0.total_cmp(&b[0].0));
    kept
}

/// The stretch of `path` round the point nearest `seed` drawn one way: every quarter point along it, whether there is
/// ink of the colour within a quarter point across; over 15 points about each point, a gap share of an eighth or more is
/// dashed, of a fortieth or less solid (between: either). The stretch goes from the seed each way until the other
/// style than the seed's; and the seed's style (the nearest decided), when any is decided.
fn one_style(img: &crate::PageImage, k: f32, path: Vec<(f32, f32)>, seed: (f32, f32), colour: Colour) -> (Vec<(f32, f32)>, Option<bool>) {
    if path.len() < 4 {
        return (path, None);
    }
    // samples: (arc length, gap), and each path point's arc length
    let mut samples: Vec<(f32, bool)> = vec![];
    let mut at = vec![0.0f32];
    let mut s0 = 0.0;
    for w in path.windows(2) {
        let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let l = dx.hypot(dy);
        if l > 1e-4 {
            let (nx, ny) = (-dy / l, dx / l);
            let n = (l / 0.25).ceil() as usize;
            for i in 0..n {
                let t = i as f32 / n as f32;
                let q = (w[0].0 + dx * t, w[0].1 + dy * t);
                let ink = [-0.25f32, 0.0, 0.25].iter().any(|&o| graph::ink_of(img, ((q.0 + nx * o) * k).floor() as i64, ((q.1 + ny * o) * k).floor() as i64, colour));
                samples.push((s0 + l * t, !ink));
            }
        }
        s0 += l;
        at.push(s0);
    }
    // the style about each path point: Some(true) dashed, Some(false) solid, None between
    let mut gap_sum = vec![0usize];
    for x in &samples {
        gap_sum.push(gap_sum[gap_sum.len() - 1] + x.1 as usize);
    }
    let first_at = |s: f32| samples.partition_point(|x| x.0 < s);
    let style = |s: f32| -> Option<bool> {
        let (a, b) = (first_at(s - 7.5), first_at(s + 7.5));
        if b <= a + 8 {
            return None;
        }
        let g = (gap_sum[b] - gap_sum[a]) as f32 / (b - a) as f32;
        if g >= 0.125 { Some(true) } else if g <= 0.025 { Some(false) } else { None }
    };
    let si = (0..path.len()).min_by(|&a, &b| (path[a].0 - seed.0).hypot(path[a].1 - seed.1).total_cmp(&(path[b].0 - seed.0).hypot(path[b].1 - seed.1))).unwrap_or(0);
    // the seed's style: the nearest decided one
    let mine = (0..path.len()).filter_map(|i| style(at[i]).map(|st| ((at[i] - at[si]).abs(), st))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
    let Some(mine) = mine else { return (path, None) };
    let other = |i: usize| style(at[i]) == Some(!mine);
    // cut where the other style starts, back by half the window (the change is about its middle)
    let hi = (si..path.len()).find(|&i| other(i)).map_or(path.len() - 1, |i| (si..i).rev().find(|&j| at[i] - at[j] >= 7.5).unwrap_or(si));
    let lo = (0..=si).rev().find(|&i| other(i)).map_or(0, |i| (i..=si).find(|&j| at[j] - at[i] >= 7.5).unwrap_or(si));
    (path[lo..=hi].to_vec(), Some(mine))
}

/// Whether a path is dashed: of the points every quarter point along it, a tenth or more have no ink of the colour
/// within a quarter point across (a dashed curve's gaps are about a third of it; a solid one has none, but where a
/// line crossing it at a slant is read through).
fn is_dashed(img: &crate::PageImage, k: f32, path: &[(f32, f32)], colour: Colour) -> bool {
    let (mut gaps, mut all) = (0usize, 0usize);
    for w in path.windows(2) {
        let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let l = dx.hypot(dy);
        if l < 1e-4 {
            continue;
        }
        let (nx, ny) = (-dy / l, dx / l);
        let n = (l / 0.25).ceil() as usize;
        for i in 0..n {
            let t = i as f32 / n as f32;
            let q = (w[0].0 + dx * t, w[0].1 + dy * t);
            let ink = [-0.25f32, 0.0, 0.25].iter().any(|&o| graph::ink_of(img, ((q.0 + nx * o) * k).floor() as i64, ((q.1 + ny * o) * k).floor() as i64, colour));
            all += 1;
            if !ink {
                gaps += 1;
            }
        }
    }
    all > 0 && gaps * 10 >= all
}

/// A path's length (page points).
pub(crate) fn length(p: &[(f32, f32)]) -> f32 {
    p.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
}

/// Where two curves come within `together` points of each other and part again, with 10 points of each before and
/// after: the ways in and out (chords of 10 points); the parts after the meeting swapped when each then goes on more
/// nearly straight (by 10 degrees in all).
fn swap_at_meetings(curves: &mut [Vec<(f32, f32)>], together: f32, img: &crate::PageImage, k: f32, colour: Colour) {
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
                // too near to tell by the ways in and out (a crossing at a few degrees): the two ways of the ink where
                // they meet (graph::line_ways), each pair of an in and an out along one of them
                let by_ink = || {
                    let m = curves[a][(ia0 + ia1) / 2];
                    let ways = graph::line_ways(img, k, m, colour, 6.0);
                    let [f, g] = ways[..] else { return false };
                    // (a line has no direction: the angle to a way or its reverse)
                    let off = |u: (f32, f32), w: (f32, f32)| angle(u, w).min(angle(u, (-w.0, -w.1)));
                    let pairs = |p: [((f32, f32), (f32, f32)); 2]| {
                        let on = |(i, o): ((f32, f32), (f32, f32)), w| off(i, w) + off(o, w);
                        (on(p[0], f) + on(p[1], g)).min(on(p[0], g) + on(p[1], f))
                    };
                    // (the ways just outside the meeting, 3 points: the 10-point ones bend away on a curve's knee)
                    let (Some(ai), Some(ao), Some(bi), Some(bo)) = (chord(pa, ia0, -3.0), chord(pa, ia1, 3.0), chord(pb, ib0.min(ib1), -3.0), chord(pb, ib0.max(ib1), 3.0)) else { return false };
                    pairs([(ai, bo), (bi, ao)]) + 2.0 < pairs([(ai, ao), (bi, bo)])
                };
                if swapped + 10.0 < kept || ((swapped - kept).abs() < 10.0 && by_ink()) {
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
    use crate::testpic::{draw, page};

    /// The widths read on IRF520's figure 2 (two curves along the bundle 6.3 points wide, the others 1.5) keep every
    /// curve; NDT3055L's figure 6 (its log grid's lines 0.25 among curves of 0.9 to 1) drops the grid's.
    /// Pieces of two curves meeting at a knee, joined all at once: a's end goes on straight into b (the cheapest join)
    /// and bent into d; c's end goes on bent into b, not into d (too sharp). Taking the cheapest join first leaves c and
    /// d alone (three curves); joined all at once, a goes on into d and c into b: two curves, end to end.
    #[test]
    fn pieces_are_joined_all_at_once_not_the_cheapest_first() {
        let piece = |from: (f32, f32), deg: f32, x1: f32| {
            let t = deg.to_radians().tan();
            (0..).map(|i| from.0 + 0.5 * i as f32).take_while(|&x| x <= x1).map(|x| (x, from.1 + t * (x - from.0))).collect::<Vec<_>>()
        };
        let knee = (50.0f32, 50.0f32);
        let back = |deg: f32| (0.0, knee.1 - deg.to_radians().tan() * knee.0);
        let pieces = vec![
            piece(back(3.0), 3.0, 50.0),
            piece((49.0, 50.0 - 0.05), 3.0, 100.0),
            piece(back(-22.0), -22.0, 50.0),
            piece((49.0, 50.0 - 0.3), 18.0, 100.0),
        ];
        let img = crate::testpic::page(400, 400);
        let curves = link_pieces(&img, 2.0, Colour::Any, pieces, &[false; 4], 2.0, &[]);
        assert_eq!(curves.len(), 2, "{:?}", curves.iter().map(|c| (c[0], c[c.len() - 1])).collect::<Vec<_>>());
        assert!(curves.iter().all(|c| c[0].0 < 1.0 && c[c.len() - 1].0 > 99.0));
    }

    #[test]
    fn a_curve_as_wide_as_a_bundle_is_no_measure_of_the_others_widths() {
        let irf = [1.75, 6.25, 1.5, 1.5, 1.5, 6.375, 4.0, 1.5, 1.5, 1.5, 1.5];
        assert!(wide_enough(&irf, 0.6).iter().all(|&w| w));
        let ndt = [0.25, 0.25, 0.875, 0.875, 1.0, 1.0, 0.875];
        assert_eq!(wide_enough(&ndt, 0.6), [false, false, true, true, true, true, true]);
    }

    /// Two curves touching (their middles a point apart, 1.2 points wide): read as any ink they are one line there,
    /// read by their colours each is read end to end: red and a pale blue, and navy and blue (one hue, told apart by
    /// how dark they are).
    #[test]
    fn two_curves_of_two_colours_running_on_one_another_are_read_apart_by_their_colours() {
        for (one, two) in [([220, 20, 20], [120, 150, 250]), ([20, 20, 130], [40, 80, 245])] {
            let k = 4.0;
            let mut img = page(1100, 900);
            let mut paint = |f: &dyn Fn(f32) -> f32, rgb: [u8; 3]| {
                let mut x = 50.0f32;
                while x <= 250.0 {
                    for j in -6..=6 {
                        let (px, py) = ((x * k) as usize, ((f(x) + j as f32 * 0.1) * k) as usize);
                        let i = (py * img.width + px) * 4;
                        img.rgba[i..i + 3].copy_from_slice(&rgb);
                    }
                    x += 0.02;
                }
            };
            // (gently sloping where they touch: the tracer starts on no level stretch, a grid line's look)
            let base = |x: f32| 100.0 + 0.05 * (x - 50.0);
            let red = move |x: f32| if x <= 150.0 { base(x) } else { base(150.0) + (x - 150.0) * 0.6 };
            let blue = move |x: f32| if x <= 100.0 { base(100.0) + 1.0 + (100.0 - x) * 0.8 } else { base(x) + 1.0 };
            paint(&red, one);
            paint(&blue, two);
            let frame = Rect { x0: 45.0, y0: 60.0, x1: 255.0, y1: 200.0 };
            assert_eq!(graph::curve_tints(&img, k, frame).len(), 2, "{one:?} {two:?}");
            let curves = all_curves_by_colour(&img, k, frame, &[], Colour::Any, None);
            for f in [&red as &dyn Fn(f32) -> f32, &blue] {
                let c = curves.iter().find(|c| c.path.iter().all(|p| (p.1 - f(p.0)).abs() < 1.0) && c.path.first().unwrap().0 < 55.0 && c.path.last().unwrap().0 > 245.0);
                assert!(c.is_some(), "{one:?} {two:?} {:?}", curves.iter().map(|c| (c.path.first(), c.path.last())).collect::<Vec<_>>());
            }
        }
    }

    /// A curve bending hard on its knee (radius 30 points) crossing a straight line at 20 degrees, the two paths come
    /// bounced off each other where they meet: the ways 10 points in and out tell nothing (both pairings bend as
    /// much), the two ways of the ink at the crossing (`graph::line_ways`) and the paths just outside it put them
    /// back through.
    #[test]
    fn two_paths_bounced_at_a_crossing_on_a_knee_are_put_back_by_the_ways_of_the_ink() {
        let k = 4.0;
        let mut img = page(800, 800);
        let o = (100.0f32, 100.0f32);
        let r = 30.0f32;
        let arc = |s: f32| {
            // from o along 10 degrees, turning down the page
            let t0 = 10f32.to_radians();
            let c = (o.0 - r * t0.sin(), o.1 + r * t0.cos());
            let t = t0 + s / r;
            (c.0 + r * t.sin(), c.1 - r * t.cos())
        };
        let straight = |s: f32| {
            let t = (-10f32).to_radians();
            (o.0 + s * t.cos(), o.1 + s * t.sin())
        };
        let span: Vec<f32> = (-28..=28).map(|i| i as f32 * 0.5).collect();
        for w in span.windows(2) {
            crate::testpic::line(&mut img, k, arc(w[0]), arc(w[1]), 1.0, 0.0, 0.0);
            crate::testpic::line(&mut img, k, straight(w[0]), straight(w[1]), 1.0, 0.0, 0.0);
        }
        let ways = graph::line_ways(&img, k, o, Colour::Any, 6.0);
        assert_eq!(ways.len(), 2, "{ways:?}");
        let one = graph::line_ways(&img, k, straight(-8.0), Colour::Any, 4.0);
        assert_eq!(one.len(), 1, "one line, one way: {one:?}");
        // bounced: the arc's first half then the line's second, and the other way round
        let a: Vec<(f32, f32)> = span.iter().map(|&s| if s <= 0.0 { arc(s) } else { straight(s) }).collect();
        let b: Vec<(f32, f32)> = span.iter().map(|&s| if s <= 0.0 { straight(s) } else { arc(s) }).collect();
        let mut curves = vec![a, b];
        swap_at_meetings(&mut curves, 1.0, &img, k, Colour::Any);
        let near = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).hypot(p.1 - q.1) < 1.0;
        let arc_path = curves.iter().find(|c| near(c[0], arc(-14.0))).unwrap();
        assert!(near(*arc_path.last().unwrap(), arc(14.0)), "the arc goes on along the arc: {:?}", arc_path.last());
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

    #[test]
    fn a_dashed_curve_beside_a_solid_one_is_its_own_and_a_lone_line_going_the_other_way_is_dropped() {
        let k = 2.0;
        let mut img = page(440, 340);
        let frame = Rect { x0: 20.0, y0: 20.0, x1: 200.0, y1: 160.0 };
        // two solid rising curves and, 6 points under the first, a dashed one (3-point dashes, 2-point gaps)
        draw(&mut img, k, |x| 150.0 - 0.6 * (x - 30.0), 30.0, 190.0, 1.5);
        draw(&mut img, k, |x| 120.0 - 0.6 * (x - 30.0), 30.0, 170.0, 1.5);
        let mut x = 30.0;
        while x < 188.0 {
            draw(&mut img, k, |x| 156.0 - 0.6 * (x - 30.0), x, x + 3.0, 1.5);
            x += 5.0;
        }
        // a falling line (a label's leader) far from them
        draw(&mut img, k, |x| 40.0 + 0.8 * (x - 150.0), 150.0, 180.0, 0.6);
        let curves = all_curves(&img, k, frame, &[], Colour::Any, None);
        let ends: Vec<_> = curves.iter().map(|c| (c.path[0], c.path[c.path.len() - 1], c.dashed)).collect();
        assert_eq!(curves.len(), 3, "{ends:?}");
        assert_eq!(curves.iter().filter(|c| c.dashed).count(), 1, "{ends:?}");
        let dashed = curves.iter().find(|c| c.dashed).unwrap();
        assert!(dashed.path.iter().all(|p| (p.1 - (156.0 - 0.6 * (p.0 - 30.0))).abs() < 1.5), "{ends:?}");
        assert!(curves.iter().all(|c| c.path[c.path.len() - 1].1 < c.path[0].1), "{ends:?}");
    }

    #[test]
    fn a_curve_votes_for_one_going_on_smoothly_and_not_for_a_turn() {
        let right = (1.0, 0.0);
        // straight on 5 points: strong; 20 points: weak
        let near = stick_vote((0.0, 0.0), right, (5.0, 0.0), right, 8.0).unwrap();
        let far = stick_vote((0.0, 0.0), right, (20.0, 0.0), right, 8.0).unwrap();
        assert!(near > 0.6 && far < 0.05, "{near} {far}");
        // on round a circle (the way at the start turned by twice the angle to it) more than going on straight there
        let t = 10.0f32.to_radians();
        let at = (5.0 * t.cos(), 5.0 * t.sin());
        let round = stick_vote((0.0, 0.0), right, at, ((2.0 * t).cos(), (2.0 * t).sin()), 8.0).unwrap();
        let straight = stick_vote((0.0, 0.0), right, at, right, 8.0).unwrap();
        assert!(round > straight, "{round} {straight}");
        // a turn of 60 degrees, or a way back: no vote
        assert!(stick_vote((0.0, 0.0), right, (2.5, 4.3), right, 8.0).is_none());
        assert!(stick_vote((0.0, 0.0), right, (5.0, 0.0), (-1.0, 0.0), 8.0).is_none());
    }
}
