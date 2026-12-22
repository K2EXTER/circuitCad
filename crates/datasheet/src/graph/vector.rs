//! Curves read from the PDF's own lines and filled outlines (exact, no picture).

/// A curve a page draws as vectors: its centre line in page points, top to bottom of the page or left to right as it was
/// drawn, and how it was drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct VectorCurve {
    pub points: Vec<(f32, f32)>,
    pub dashed: bool,
    /// From a filled outline (else a stroked line).
    pub filled: bool,
    /// How wide it is drawn (points): the stroke's width, or a filled outline's across.
    pub width: f32,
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
pub(super) fn outline_crossings(outlines: &[Vec<(f32, f32)>], y: f32) -> Vec<f32> {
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
    let mut chains: Vec<(Vec<(f32, f32)>, bool, f32)> = vec![];
    // a curve drawn past the frame and clipped by it (Infineon's transfer curves start below the bottom edge) keeps
    // its runs of points inside the area
    let pieces = strokes.iter().filter(|s| s.points.len() >= 2).flat_map(|s| {
        s.points.split(|p| !inside(p)).filter(|run| run.len() >= 2).map(move |run| (run, s.dashed, s.width))
    });
    for (run, dashed, width) in pieces {
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.3 && (a.1 - b.1).abs() < 0.3;
        match chains.last_mut() {
            Some((pts, d, w)) if *d == dashed && *w == width && near(*pts.last().unwrap(), run[0]) => pts.extend_from_slice(&run[1..]),
            _ => chains.push((run.to_vec(), dashed, width)),
        }
    }
    let mut out: Vec<VectorCurve> = chains.into_iter().filter(|(p, _, _)| p.len() >= 3).map(|(points, dashed, width)| VectorCurve { points, dashed, filled: false, width }).collect();
    for f in fills.iter().filter(|f| f.outlines.iter().flatten().all(inside)) {
        let (y0, y1) = f.outlines.iter().flatten().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        let (x0, x1) = f.outlines.iter().flatten().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
        // a curve is long in one way at least: a letter, a box or an arrow head is not
        if (y1 - y0).max(x1 - x0) < 15.0 {
            continue;
        }
        let steps = ((y1 - y0) * 4.0).ceil().max(2.0) as usize;
        let mut points = vec![];
        let mut across = vec![];
        for k in 0..=steps {
            let y = y0 + (y1 - y0) * k as f32 / steps as f32;
            let xs = outline_crossings(&f.outlines, y);
            if xs.len() == 2 && xs[1] - xs[0] < 4.0 {
                points.push(((xs[0] + xs[1]) / 2.0, y));
                across.push(xs[1] - xs[0]);
            }
        }
        if points.len() >= 3 {
            across.sort_by(f32::total_cmp);
            out.push(VectorCurve { points, dashed: f.outlines.len() > 3, filled: true, width: across[across.len() / 2] });
        }
    }
    out
}

/// Lines of one style whose ends meet (0.3 points) joined into one, whatever order the page draws them in: onsemi's S1MFL draws a
/// curve as five pieces, the short ones last. Where more than two ends meet nothing is joined, and nothing that would turn back
/// (two curves that run into one another at their ends).
pub fn joined(lines: &[VectorCurve]) -> Vec<VectorCurve> {
    let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.3 && (a.1 - b.1).abs() < 0.3;
    let same = |a: &VectorCurve, b: &VectorCurve| a.dashed == b.dashed && a.filled == b.filled && (a.width - b.width).abs() < 0.05;
    let mut out: Vec<VectorCurve> = lines.to_vec();
    let ends_at = |all: &[VectorCurve], l: &VectorCurve, p: (f32, f32)| all.iter().filter(|o| same(o, l)).map(|o| usize::from(near(o.points[0], p)) + usize::from(near(o.points[o.points.len() - 1], p))).sum::<usize>();
    // the way a line leaves its point `a` (its next point a point or more away), and whether two such ways go on from each other
    let way = |p: &[(f32, f32)]| {
        let a = p[0];
        let b = *p.iter().find(|q| (q.0 - a.0).hypot(q.1 - a.1) >= 1.0).unwrap_or(&p[p.len() - 1]);
        let d = (b.0 - a.0).hypot(b.1 - a.1).max(1e-6);
        ((b.0 - a.0) / d, (b.1 - a.1) / d)
    };
    let back = |l: &VectorCurve| l.points.iter().rev().copied().collect::<Vec<_>>();
    let on = |u: (f32, f32), v: (f32, f32)| u.0 * v.0 + u.1 * v.1 < -0.5;
    'again: loop {
        for i in 0..out.len() {
            for j in 0..out.len() {
                if i == j || !same(&out[i], &out[j]) || out[i].points.is_empty() || out[j].points.is_empty() {
                    continue;
                }
                let end = out[i].points[out[i].points.len() - 1];
                let (first, last) = (out[j].points[0], out[j].points[out[j].points.len() - 1]);
                if !(near(end, first) || near(end, last)) || ends_at(&out, &out[i], end) != 2 {
                    continue;
                }
                let mut tail = out[j].points.clone();
                if !near(end, first) {
                    tail.reverse();
                }
                if !on(way(&back(&out[i])), way(&tail)) {
                    continue;
                }
                out[i].points.extend_from_slice(&tail[1..]);
                out.remove(j);
                continue 'again;
            }
        }
        // two pieces that both end where they meet, drawn away from there: one turned round for the next pass
        let turn = (0..out.len()).find(|&i| {
            let p = out[i].points[0];
            (0..out.len()).any(|j| j != i && same(&out[i], &out[j]) && near(out[j].points[0], p) && on(way(&out[i].points), way(&out[j].points))) && ends_at(&out, &out[i], p) == 2
        });
        match turn {
            Some(i) => out[i].points.reverse(),
            None => return out,
        }
    }
}

/// The lines of a plot in `frame` that are curves, by their shape, each cut to the frame (less a point at its edges):
/// 20 points long or a fifth of the frame's smaller side, whichever is more; not straight and level or upright (the
/// grid, the frame, a tick) and not straight and under 60 points (a leader, a legend's sample); not made of level and
/// upright pieces only (a table's cells, a box); one of two drawn on top of each other.
pub fn curve_lines(lines: &[VectorCurve], frame: crate::Rect) -> Vec<VectorCurve> {
    let least = (0.2 * (frame.x1 - frame.x0).min(frame.y1 - frame.y0)).max(20.0);
    let mut out: Vec<VectorCurve> = vec![];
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
        if p.windows(2).all(|w| (w[1].0 - w[0].0).abs() < 0.05 || (w[1].1 - w[0].1).abs() < 0.05) {
            continue;
        }
        let straight = off < 1.0;
        let level_or_upright = (b.1 - a.1).abs() < 0.02 * chord || (b.0 - a.0).abs() < 0.02 * chord;
        if straight && (level_or_upright || len < 60.0) {
            continue;
        }
        let samples = crate::accuracy::along(&p, 0.5);
        if out.iter().any(|o| samples.iter().all(|&q| crate::accuracy::distance(q, &o.points) < 0.5)) {
            continue;
        }
        out.push(VectorCurve { points: p, ..l.clone() });
    }
    out
}

/// The curves of a plot in `frame` from the page's lines, exact (no picture to read): its [`curve_lines`] as wide as the
/// curves (6 tenths of the widest at least, of the widths up to twice their middle: a leader or a label's line is
/// drawn thinner).
pub fn plot_lines(lines: &[VectorCurve], frame: crate::Rect) -> Vec<VectorCurve> {
    let c = curve_lines(lines, frame);
    let mut w: Vec<f32> = c.iter().map(|l| l.width).collect();
    w.sort_by(f32::total_cmp);
    let middle = w.get(w.len() / 2).copied().unwrap_or(0.0);
    let widest = w.iter().copied().filter(|&x| x <= 2.0 * middle).fold(0.0, f32::max);
    c.into_iter().filter(|l| l.width >= 0.6 * widest).collect()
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

    /// A plot's lines: two curves 1.5 points wide, a bent leader 0.5 wide (to a label), the grid and the frame: the two
    /// curves are its curves.
    #[test]
    fn a_plots_curves_are_its_wide_bent_lines_not_its_leader_grid_or_frame() {
        let line = |points: Vec<(f32, f32)>, width: f32| VectorCurve { points, dashed: false, filled: false, width };
        let frame = crate::Rect { x0: 0.0, y0: 0.0, x1: 200.0, y1: 200.0 };
        let curve = |a: f32| (0..=50).map(|i| (10.0 + 3.6 * i as f32, 190.0 - a * (i * i) as f32)).collect::<Vec<_>>();
        let lines = vec![
            line(vec![(0.0, 0.0), (200.0, 0.0), (200.0, 200.0), (0.0, 200.0), (0.0, 0.0)], 1.0),
            line(vec![(0.0, 100.0), (100.0, 100.0), (200.0, 100.0)], 0.5),
            line(curve(0.06), 1.5),
            line(curve(0.04), 1.5),
            line(vec![(150.0, 30.0), (120.0, 30.0), (90.0, 70.0), (85.0, 80.0)], 0.5),
        ];
        let c = plot_lines(&lines, frame);
        assert_eq!(c.len(), 2, "{c:?}");
        assert!(c.iter().all(|l| l.width == 1.5));
    }

    #[test]
    fn pieces_of_a_curve_are_joined_and_two_curves_are_not() {
        let line = |p: &[(f32, f32)]| VectorCurve { points: p.to_vec(), dashed: false, filled: false, width: 1.0 };
        // drawn first, last, middle (the middle the other way round)
        let c = joined(&[line(&[(0.0, 0.0), (5.0, 1.0), (10.0, 3.0)]), line(&[(20.0, 9.0), (25.0, 13.0), (30.0, 18.0)]), line(&[(20.1, 9.0), (15.0, 5.5), (10.0, 3.1)])]);
        assert_eq!(c.len(), 1);
        assert!((c[0].y_at(17.0).unwrap() - 6.9).abs() < 0.2 && c[0].points.len() == 7, "{c:?}");
        // two diode curves that run into one another at the top stay two
        assert_eq!(joined(&[line(&[(0.0, 50.0), (10.0, 20.0), (20.0, 0.0)]), line(&[(5.0, 50.0), (14.0, 20.0), (20.0, 0.0)])]).len(), 2);
    }
}
