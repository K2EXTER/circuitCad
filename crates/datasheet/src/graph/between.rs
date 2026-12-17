//! The curve between two points given ("both ends"): the least-cost way along the ink (live-wire), the second-best way
//! in doubt.

use super::*;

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
pub(super) fn between_within(img: &crate::PageImage, k: f32, a: (f32, f32), b: (f32, f32), skip: &[crate::Rect], colour: Colour, margin: f32) -> (Trace, bool) {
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

