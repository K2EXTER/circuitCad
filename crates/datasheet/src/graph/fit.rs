//! Smooth curves laid on the ink: Hermite curves through knots, fitted to a trace or to points placed by hand.

use super::*;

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

/// The vectors at the two ends of `path` (page points) that bring the [`hermite_with`] piece between its ends nearest
/// to it (least squares, the path's points spread by their length along it), and how far off the furthest point of
/// the path is, with its index.
pub(super) fn hermite_through(path: &[(f32, f32)]) -> (((f32, f32), (f32, f32)), Option<(f32, usize)>) {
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

pub(super) fn fit_from(img: &crate::PageImage, px_per_pt: f32, knots: &[(f32, f32)], tangents: Option<&[(f32, f32)]>, colour: Colour, reach: f32) -> Vec<(f32, f32)> {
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
    let len = crate::curves::length(&p);
    hermite_with(&p, &m, ((len / k / (p.len() - 1) as f32) as usize).clamp(4, 200)).into_iter().map(|q| (q.0 / k, q.1 / k)).collect()
}
