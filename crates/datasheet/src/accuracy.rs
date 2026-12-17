//! How right the curves read off a plot's picture are, against the curves the PDF itself draws as lines (exact): many
//! data sheets keep their graphs as vectors, so their figures are answers to measure the picture reading by
//! (`ds accuracy`, `tools/ds_compare.py accuracy`). Each line of the PDF that is a curve (long enough, not a level or
//! upright line of the grid or the frame, not a short straight leader) is matched to the curve read that lies nearest
//! along it; how much of it the reading covers (within 1 point) and how far off it is there.

use crate::graph::VectorCurve;
use crate::Rect;

/// A curve of the PDF against the reading: the curve read nearest along it (None: none comes within 1 point of a
/// tenth of it), the share of it within 1 point of that curve, and the mean and 95th-percentile distance there
/// (points).
#[derive(Clone, Debug, PartialEq)]
pub struct CurveAccuracy {
    pub read: Option<usize>,
    pub cover: f32,
    pub mean: f32,
    pub p95: f32,
}

/// A plot's reading against its PDF lines: one entry per line of the PDF, and the curves read that match none (lying
/// within 1 point of a PDF line for less than half of their length).
#[derive(Clone, Debug, PartialEq)]
pub struct Accuracy {
    pub curves: Vec<CurveAccuracy>,
    pub extra: usize,
}

impl Accuracy {
    /// The lines read well: four fifths of them covered.
    pub fn matched(&self) -> usize {
        self.curves.iter().filter(|c| c.cover >= 0.8).count()
    }

    /// The mean distance over all the covered stretches (points), weighted by how much each covers.
    pub fn mean(&self) -> f32 {
        let w: f32 = self.curves.iter().map(|c| c.cover).sum();
        if w == 0.0 { 0.0 } else { self.curves.iter().map(|c| c.mean * c.cover).sum::<f32>() / w }
    }
}

/// The PDF's lines inside `frame` that are curves: 20 points long or a fifth of the frame's smaller side, whichever is
/// more; not straight and level or upright (the grid, the frame, a tick) and not straight and under 60 points (a
/// leader, a legend's sample); not made of level and upright pieces only (a table's cells); one of two drawn on top of
/// each other.
pub fn truth_curves(lines: &[VectorCurve], frame: Rect) -> Vec<Vec<(f32, f32)>> {
    let least = (0.2 * (frame.x1 - frame.x0).min(frame.y1 - frame.y0)).max(20.0);
    let mut out: Vec<Vec<(f32, f32)>> = vec![];
    for l in lines {
        let p: Vec<(f32, f32)> = l.points.iter().copied().filter(|q| q.0 >= frame.x0 + 1.0 && q.0 <= frame.x1 - 1.0 && q.1 >= frame.y0 + 1.0 && q.1 <= frame.y1 - 1.0).collect();
        if p.len() < 2 {
            continue;
        }
        let len = crate::curves::length(&p);
        if len < least {
            continue;
        }
        let (a, b) = (p[0], p[p.len() - 1]);
        let chord = (b.0 - a.0).hypot(b.1 - a.1).max(1e-3);
        let off = p.iter().map(|q| ((q.0 - a.0) * (b.1 - a.1) - (q.1 - a.1) * (b.0 - a.0)).abs() / chord).fold(0.0, f32::max);
        // made of level and upright pieces only (a table's cells, a box, a step of a legend): no curve
        if p.windows(2).all(|w| (w[1].0 - w[0].0).abs() < 0.05 || (w[1].1 - w[0].1).abs() < 0.05) {
            continue;
        }
        let straight = off < 1.0;
        let level_or_upright = (b.1 - a.1).abs() < 0.02 * chord || (b.0 - a.0).abs() < 0.02 * chord;
        if straight && (level_or_upright || len < 60.0) {
            continue;
        }
        let samples = along(&p, 0.5);
        if out.iter().any(|o| samples.iter().all(|&q| distance(q, o) < 0.5)) {
            continue;
        }
        out.push(p);
    }
    out
}

/// The points every `step` along a path.
fn along(p: &[(f32, f32)], step: f32) -> Vec<(f32, f32)> {
    let mut out = vec![p[0]];
    let mut left = step;
    for w in p.windows(2) {
        let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let l = dx.hypot(dy);
        let mut t = left;
        while t <= l {
            out.push((w[0].0 + dx * t / l, w[0].1 + dy * t / l));
            t += step;
        }
        left = t - l;
    }
    out
}

/// The distance from `q` to the path `p` (its segments).
fn distance(q: (f32, f32), p: &[(f32, f32)]) -> f32 {
    if p.len() == 1 {
        return (q.0 - p[0].0).hypot(q.1 - p[0].1);
    }
    p.windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l2 = dx * dx + dy * dy;
            let t = if l2 == 0.0 { 0.0 } else { (((q.0 - a.0) * dx + (q.1 - a.1) * dy) / l2).clamp(0.0, 1.0) };
            (q.0 - a.0 - t * dx).hypot(q.1 - a.1 - t * dy)
        })
        .fold(f32::MAX, f32::min)
}

/// The curves `read` against the PDF's `truth` ([`truth_curves`]).
pub fn measure(truth: &[Vec<(f32, f32)>], read: &[Vec<(f32, f32)>]) -> Accuracy {
    let near = 1.0;
    let curves = truth
        .iter()
        .map(|t| {
            let samples = along(t, 0.5);
            let best = read
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let d: Vec<f32> = samples.iter().map(|&q| distance(q, r)).collect();
                    let cover = d.iter().filter(|&&x| x <= near).count() as f32 / d.len() as f32;
                    (i, cover, d)
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            match best {
                Some((i, cover, d)) if cover >= 0.1 => {
                    let mut on: Vec<f32> = d.into_iter().filter(|&x| x <= near).collect();
                    on.sort_by(f32::total_cmp);
                    let mean = on.iter().sum::<f32>() / on.len() as f32;
                    let p95 = on[((on.len() as f32 * 0.95) as usize).min(on.len() - 1)];
                    CurveAccuracy { read: Some(i), cover, mean, p95 }
                }
                _ => CurveAccuracy { read: None, cover: 0.0, mean: 0.0, p95: 0.0 },
            }
        })
        .collect();
    let extra = read
        .iter()
        .filter(|r| {
            let s = along(r, 0.5);
            let on = s.iter().filter(|&&q| truth.iter().any(|t| distance(q, t) <= near)).count();
            (on as f32) < 0.5 * s.len() as f32
        })
        .count();
    Accuracy { curves, extra }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_read_half_a_point_off_over_most_of_its_length_is_covered_there() {
        let truth = vec![(0..=100).map(|i| (i as f32, 50.0 + 0.2 * i as f32)).collect::<Vec<_>>()];
        // read 0.5 points off over its first 80 points, nothing after; and a stray line far away
        let read = vec![(0..=80).map(|i| (i as f32, 50.5 + 0.2 * i as f32)).collect::<Vec<_>>(), vec![(0.0, 0.0), (50.0, 0.0)]];
        let a = measure(&truth, &read);
        let c = &a.curves[0];
        assert_eq!(c.read, Some(0));
        assert!((c.cover - 0.8).abs() < 0.03, "{c:?}");
        assert!((c.mean - 0.49).abs() < 0.03, "{c:?}");
        assert_eq!((a.matched(), a.extra), (1, 1));
    }

    #[test]
    fn the_grid_the_frame_a_leader_and_a_box_are_no_curves_and_a_bent_line_is() {
        let frame = Rect { x0: 0.0, y0: 0.0, x1: 200.0, y1: 200.0 };
        let line = |points: Vec<(f32, f32)>| VectorCurve { points, dashed: false, filled: false };
        let lines = vec![
            line(vec![(0.0, 100.0), (100.0, 100.0), (200.0, 100.0)]),
            line(vec![(50.0, 0.0), (50.0, 100.0), (50.0, 200.0)]),
            line(vec![(100.0, 100.0), (120.0, 120.0), (140.0, 140.0)]),
            line(vec![(20.0, 20.0), (120.0, 20.0), (120.0, 60.0), (20.0, 60.0), (20.0, 20.0)]),
            line((0..=50).map(|i| (10.0 + 3.0 * i as f32, 190.0 - 0.06 * (i * i) as f32)).collect()),
        ];
        let t = truth_curves(&lines, frame);
        assert_eq!(t.len(), 1);
        assert!(t[0].len() > 40);
    }
}
