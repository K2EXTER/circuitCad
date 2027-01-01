//! Pieces of a line: what is left of a stretch where others lie over it. Two versions of a drawing are compared with it (`diff` of the
//! schematic and of the board): a line cut in two, or drawn in another order, is the same line.

/// What is left of the stretch `from`..`to` (in any order) outside all of `covers`, in order along the line. Pieces not longer than
/// `least` are dropped.
pub fn minus(from: f64, to: f64, covers: &[(f64, f64)], least: f64) -> Vec<(f64, f64)> {
    let (lo, hi) = (from.min(to), from.max(to));
    let mut over: Vec<(f64, f64)> = covers.iter().map(|c| (c.0.min(c.1), c.0.max(c.1))).filter(|c| c.1 > lo && c.0 < hi).collect();
    over.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut out, mut at) = (vec![], lo);
    for (a, b) in over {
        if a - at > least {
            out.push((at, a));
        }
        at = at.max(b);
    }
    if hi - at > least {
        out.push((at, hi));
    }
    out
}

/// The pieces of the segment `a`-`b` that no segment of `others` covers: those that lie on the same line (within `off` of it).
pub fn uncovered(a: (f64, f64), b: (f64, f64), others: impl Iterator<Item = ((f64, f64), (f64, f64))>, off: f64, least: f64) -> Vec<((f64, f64), (f64, f64))> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    if len <= least {
        return vec![];
    }
    let (ux, uy) = (dx / len, dy / len);
    let along = |p: (f64, f64)| (p.0 - a.0) * ux + (p.1 - a.1) * uy;
    let beside = |p: (f64, f64)| ((p.0 - a.0) * uy - (p.1 - a.1) * ux).abs() <= off;
    let covers: Vec<(f64, f64)> = others.filter(|(p, q)| beside(*p) && beside(*q)).map(|(p, q)| (along(p), along(q))).collect();
    let at = |t: f64| (a.0 + ux * t, a.1 + uy * t);
    minus(0.0, len, &covers, least).into_iter().map(|(s, e)| (at(s), at(e))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_cut_in_two_is_the_same_line() {
        let none = uncovered((0.0, 0.0), (10.0, 0.0), [((6.0, 0.0), (0.0, 0.0)), ((5.0, 0.0), (10.0, 0.0))].into_iter(), 1e-3, 1e-3);
        assert!(none.is_empty(), "{none:?}");
        // a gap is left, a line beside it or across it covers nothing
        let left = uncovered((0.0, 0.0), (10.0, 0.0), [((0.0, 0.0), (4.0, 0.0)), ((7.0, 0.0), (12.0, 0.0)), ((4.0, 1.0), (7.0, 1.0)), ((5.0, -1.0), (5.0, 1.0))].into_iter(), 1e-3, 1e-3);
        assert_eq!(left, vec![((4.0, 0.0), (7.0, 0.0))]);
    }
}
