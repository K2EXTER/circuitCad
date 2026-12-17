//! Names for the curves of a plot (`curves::all_curves`) from the labels printed in it ("TJ = 25 °C", "VGS = 3.0 V",
//! "IF = 10 mA"): a label names the curve its leader points at, or, without a leader, the curve it sits beside. (For
//! one curve picked by hand, `pick` finds a label's leader by its colour; this is for all the curves at once.)
//!
//! - Labels: the words inside the plot on one line (centres within 6 tenths of a word's height, gaps under 6 tenths of
//!   it; a smaller word or one touching is a subscript, joined without a space), with a digit among them.
//! - Leaders: from ink within 8 points outside a label's box (every half point; not on a curve, a word or the frame's
//!   edge; a leader may start across a curve that runs by the label), every way 2 degrees apart pointing away from the
//!   label that goes on in ink for 6 points (8 tenths, 7 tenths of it off the curves), the best within 10 degrees of
//!   each other. Each is walked on straight (the way fitted again to its ink every 5 points) across the curves it
//!   crosses to where the ink ends (a gap of 1.5 points). Not a leader: 6 points or shorter, a level or upright line
//!   on a place of the grid, running to the frame or over 40 points long, one that goes on behind the label (3 points
//!   of ink past its other side: a grid line under it), or one half on a curve (it ran along one). One label may have
//!   several (a solid and a dashed curve at the same temperature); found from several starts, the same way is kept once,
//!   the longest.
//! - A leader names the last curve it touched (within 8 points of its end: an arrowhead stops on the curve or just
//!   past it), else the curve its end is on.
//! - Without a leader: the curve nearest the label's box, within 1.5 times its height (6 points at least), the next
//!   one at least half as far again (a label between two curves names neither: a condition for all of them,
//!   "VDS = 10 V", is not next to any).
//! - A curve takes one name: the nearest leader's first, then the nearest label's.

use crate::graph::{self, Colour};
use crate::{Rect, Word};

/// A label of a plot: its text and box (page points).
#[derive(Clone, Debug)]
pub struct Label {
    pub text: String,
    pub rect: Rect,
}

/// The labels inside `frame`: its words on a line joined.
pub fn plot_labels(words: &[Word], frame: Rect) -> Vec<Label> {
    let mut ws: Vec<&Word> = words
        .iter()
        .filter(|w| {
            let (cx, cy) = ((w.rect.x0 + w.rect.x1) / 2.0, (w.rect.y0 + w.rect.y1) / 2.0);
            cx > frame.x0 && cx < frame.x1 && cy > frame.y0 && cy < frame.y1 && !w.text.trim().is_empty()
        })
        .collect();
    ws.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
    let mut labels: Vec<Label> = vec![];
    let mut used = vec![false; ws.len()];
    for i in 0..ws.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut rect = ws[i].rect;
        let mut text = ws[i].text.clone();
        loop {
            let h = rect.y1 - rect.y0;
            let cy = (rect.y0 + rect.y1) / 2.0;
            let next = (0..ws.len()).filter(|&j| !used[j]).find(|&j| {
                let r = ws[j].rect;
                let hj = r.y1 - r.y0;
                let gap = r.x0 - rect.x1;
                ((r.y0 + r.y1) / 2.0 - cy).abs() <= 0.6 * h.max(hj) && gap > -0.5 * hj && gap < 0.6 * h.max(hj)
            });
            let Some(j) = next else { break };
            used[j] = true;
            let r = ws[j].rect;
            // (a subscript joins the word before it without a space: "T" "J" is "TJ")
            let sub = r.y1 - r.y0 < 0.8 * (rect.y1 - rect.y0) || r.x0 - rect.x1 < 0.05 * (r.y1 - r.y0);
            text.push_str(if sub { "" } else { " " });
            text.push_str(&ws[j].text);
            rect = Rect { x0: rect.x0.min(r.x0), y0: rect.y0.min(r.y0), x1: rect.x1.max(r.x1), y1: rect.y1.max(r.y1) };
        }
        if text.chars().any(|c| c.is_ascii_digit()) {
            labels.push(Label { text, rect });
        }
    }
    labels
}

/// A label's leader: from where it leaves the label to its far end (page points).
#[derive(Clone, Debug)]
pub struct Leader {
    pub from: (f32, f32),
    pub to: (f32, f32),
    /// The last curve it touched (an index into the curves given), and how far it went on past it (points); with an
    /// arrowhead, the curve at its tip.
    pub curve: Option<(usize, f32)>,
    /// It ends in an arrowhead (a filled triangle narrowing to its tip, [`arrow_tip`]): `to` is the tip.
    pub arrow: bool,
    /// The curves near its end, each with how far (points): the ones it crossed last, or near the arrow's tip; the
    /// leader names one of them ([`name_curves`] gives each leader its own curve).
    pub near: Vec<(usize, f32)>,
}

/// The arrowhead at the far end of a straight leader from `from` towards `to` (ink `free`, curves `curve_at`): along
/// the line, the width of the ink across it jumps from the thin line to 2 to 7 points (the triangle's base, a third
/// of it off the curves) and narrows from there, nearly evenly over 2 to 10 points, to the tip; the tip where the narrowing comes
/// to the line's width (the triangle's point usually sits on the curve, whose own ink would hide it). Dori and Liu
/// Wenyin read arrowheads of drawings so (MDUS). Its tip and how far along from `from`, None without one.
pub(crate) fn arrow_tip(free: &dyn Fn(f32, f32) -> bool, curve_at: &dyn Fn(f32, f32) -> Option<usize>, from: (f32, f32), to: (f32, f32)) -> Option<((f32, f32), f32)> {
    let len = (to.0 - from.0).hypot(to.1 - from.1);
    if len < 4.0 {
        return None;
    }
    let u = ((to.0 - from.0) / len, (to.1 - from.1) / len);
    let n = (-u.1, u.0);
    let at = |s: f32| (from.0 + u.0 * s, from.1 + u.1 * s);
    // the width of the ink across the line at s (the ink through the line, out to 4 points either side)
    let width = |s: f32| -> f32 {
        let q = at(s);
        let Some(o) = [0.0f32, 0.25, -0.25].into_iter().find(|&o| free(q.0 + n.0 * o, q.1 + n.1 * o)) else { return 0.0 };
        let reach = |sign: f32| {
            let mut t = o;
            while (t - o).abs() < 4.0 && free(q.0 + n.0 * (t + sign * 0.25), q.1 + n.1 * (t + sign * 0.25)) {
                t += sign * 0.25;
            }
            t
        };
        reach(1.0) - reach(-1.0) + 0.25
    };
    let step = 0.25;
    let ws: Vec<f32> = (0..=((len + 2.0) / step) as usize).map(|i| width(i as f32 * step)).collect();
    let thin = {
        let mut v: Vec<f32> = ws.iter().copied().filter(|w| *w > 0.0).collect();
        v.sort_by(f32::total_cmp);
        v.get(v.len() / 4).copied().unwrap_or(0.5).max(0.25)
    };
    let mut best: Option<((f32, f32), f32)> = None;
    for b in 2..ws.len() {
        let wb = ws[b];
        // the base: a jump from the thin line (two samples before) to 2 points or more
        if !(2.0..=7.0).contains(&wb) || ws[b - 2] > 0.6 * wb {
            continue;
        }
        // the narrowing: from the base on, never much wider than the narrowest so far (a quarter of the base, half a
        // point: the ink's own roughness), until the width comes to a third of the base or grows again (the curve at the
        // tip)
        let give = (0.25 * wb).max(0.5);
        let (mut e, mut least) = (b, wb);
        while e + 1 < ws.len() && ws[e + 1] <= least + give && ws[e + 1] > 0.0 && ws[e + 1] > wb / 3.0 {
            e += 1;
            least = least.min(ws[e]);
        }
        let span = (e - b) as f32 * step;
        if span < 1.5 || span > 10.0 {
            continue;
        }
        // nearly even: the width halfway along between 35 % and 85 % of the base, the triangle off the curves for a third
        // of it or more (its base may lie on a curve it crosses)
        let mid = ws[b + (e - b) / 2];
        let off = (b..=e).filter(|&i| curve_at(at(i as f32 * step).0, at(i as f32 * step).1).is_none()).count();
        if mid < 0.35 * wb || mid > 0.85 * wb || (off as f32) < 0.35 * (e - b + 1) as f32 {
            continue;
        }
        // the tip: the straight narrowing (fitted over the run) carried on to the line's width
        let pts: Vec<(f32, f32)> = (b..=e).map(|i| (i as f32 * step, ws[i])).collect();
        let m = pts.len() as f32;
        let (sx, sy) = (pts.iter().map(|p| p.0).sum::<f32>() / m, pts.iter().map(|p| p.1).sum::<f32>() / m);
        let sxx: f32 = pts.iter().map(|p| (p.0 - sx).powi(2)).sum();
        let slope = pts.iter().map(|p| (p.0 - sx) * (p.1 - sy)).sum::<f32>() / sxx.max(1e-6);
        if slope >= -0.1 {
            continue;
        }
        let end = e as f32 * step;
        let tip = (sx + (thin - sy) / slope).clamp(end, end + 3.0);
        // the arrow farthest along (an arrowhead on the way, as in a bundle of curves, is a curve crossing it)
        if best.is_none_or(|b| tip > b.1) {
            best = Some((at(tip), tip));
        }
    }
    best
}

/// A straight line of ink walked from near a box ([`line_walks`]): where it starts and ends (page points), its way at the
/// end (a unit vector), its length, how many of its steps found ink and how many of those were on a curve, and the last
/// curve it touched and where.
pub(crate) struct Walk {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub way: (f32, f32),
    pub len: f32,
    pub hits: usize,
    pub along: usize,
    pub touched: Option<(usize, (f32, f32))>,
}

/// The straight lines of ink from near the box `r`: from usable ink (`free`, not on a curve of `curve_at`) within `near`
/// points outside it, every half point, every way 2 degrees apart pointing away from the box that goes on in ink for 6
/// points (8 tenths of it, 7 tenths off the curves), the best of those within 10 degrees of each other; each walked on
/// straight (the way fitted again to its ink off the curves every 5 points), across the curves it crosses, to where the
/// ink ends (a gap of 1.5 points) or `area` does, 150 points at most. A label's leader is one of them
/// ([`leaders`], and `pick` for a label beside the plot).
pub(crate) fn line_walks(r: Rect, near: f32, area: &dyn Fn(f32, f32) -> bool, free: &dyn Fn(f32, f32) -> bool, curve_at: &dyn Fn(f32, f32) -> Option<usize>) -> Vec<Walk> {
    let on_curve = |x: f32, y: f32| curve_at(x, y).is_some();
    let mut starts: Vec<(f32, f32)> = vec![];
    let mut y = r.y0 - near;
    while y <= r.y1 + near {
        let mut x = r.x0 - near;
        while x <= r.x1 + near {
            let d = r.distance_to((x, y));
            if d > 0.0 && d <= near && area(x, y) && free(x, y) && !on_curve(x, y) {
                starts.push((x, y));
            }
            x += 0.5;
        }
        y += 0.5;
    }
    let centre = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
    let mut out = vec![];
    for c in starts {
        let mut ways: Vec<(f32, (f32, f32))> = vec![];
        for a in 0..180 {
            let t = a as f32 * 2.0f32.to_radians();
            let u = (t.cos(), t.sin());
            if u.0 * (c.0 - centre.0) + u.1 * (c.1 - centre.1) <= 0.0 {
                continue;
            }
            let n = 24;
            let (mut inked, mut off) = (0, 0);
            for i in 1..=n {
                let s = i as f32 * 0.25;
                let q = (c.0 + u.0 * s, c.1 + u.1 * s);
                if let Some(p) = [-0.25f32, 0.0, 0.25].iter().map(|&o| (q.0 - u.1 * o, q.1 + u.0 * o)).find(|p| free(p.0, p.1)) {
                    inked += 1;
                    if !on_curve(p.0, p.1) {
                        off += 1;
                    }
                }
            }
            let score = inked as f32 / n as f32;
            if score >= 0.8 && off as f32 >= 0.7 * n as f32 {
                ways.push((score, u));
            }
        }
        ways.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut chosen: Vec<(f32, f32)> = vec![];
        for (_, u) in ways {
            if chosen.iter().all(|v| u.0 * v.0 + u.1 * v.1 < 10.0f32.to_radians().cos()) {
                chosen.push(u);
            }
        }
        for u in chosen {
            let (mut u, mut s, mut gap, mut end) = (u, 0.0f32, 0.0f32, c);
            let mut fit: Vec<(f32, f32)> = vec![c];
            let mut steps = 0;
            let (mut hits, mut along) = (0usize, 0usize);
            let mut touched: Option<(usize, (f32, f32))> = None;
            while s < 150.0 {
                s += 0.25;
                steps += 1;
                let q = (c.0 + u.0 * s, c.1 + u.1 * s);
                if !area(q.0, q.1) {
                    break;
                }
                match [0.0f32, -0.25, 0.25, -0.5, 0.5, -0.75, 0.75].iter().map(|&o| (q.0 - u.1 * o, q.1 + u.0 * o)).find(|p| free(p.0, p.1)) {
                    Some(p) => {
                        gap = 0.0;
                        end = p;
                        hits += 1;
                        match curve_at(p.0, p.1) {
                            Some(ci) => {
                                along += 1;
                                touched = Some((ci, p));
                            }
                            None if steps % 4 == 0 => fit.push(p),
                            None => {}
                        }
                    }
                    None => {
                        gap += 0.25;
                        if gap > 1.5 {
                            break;
                        }
                    }
                }
                if steps % 20 == 0 && fit.len() >= 6 {
                    // the way from the start to the mean of the far half of the points fitted
                    let far = &fit[fit.len() / 2..];
                    let m = (far.iter().map(|p| p.0).sum::<f32>() / far.len() as f32, far.iter().map(|p| p.1).sum::<f32>() / far.len() as f32);
                    let l = (m.0 - c.0).hypot(m.1 - c.1);
                    if l > 2.0 {
                        u = ((m.0 - c.0) / l, (m.1 - c.1) / l);
                    }
                }
            }
            out.push(Walk { from: c, to: end, way: u, len: (end.0 - c.0).hypot(end.1 - c.1), hits, along, touched });
        }
    }
    out
}

/// The leaders of a label in the picture `img` (`k` pixels a point): the straight lines of ink from within 8 points of
/// its box ([`line_walks`]; not on a word of `words`, inside the frame by 2 points, across the curves of `curves`, each
/// with its stroke width) that are not grid lines, do not go on behind the label and do not run along a curve.
#[allow(clippy::too_many_arguments)]
pub fn leaders(img: &crate::PageImage, k: f32, frame: Rect, places: Option<&crate::gridmask::GridPlaces>, label: &Label, words: &[Rect], curves: &[(Vec<(f32, f32)>, f32)], colour: Colour) -> Vec<Leader> {
    let r = label.rect;
    let on_word = |x: f32, y: f32| words.iter().any(|w| w.contains((x, y)));
    // the curves' pixels (their half width and half a point), once
    let (mw, mh) = (((frame.x1 - frame.x0) * k).ceil() as usize + 1, ((frame.y1 - frame.y0) * k).ceil() as usize + 1);
    let mut mask = vec![0u16; mw * mh];
    for (ci, (path, wd)) in curves.iter().enumerate() {
        let rad = wd / 2.0 + 0.5;
        let ri = (rad * k).ceil() as i64;
        for seg in path.windows(2) {
            let (dx, dy) = (seg[1].0 - seg[0].0, seg[1].1 - seg[0].1);
            let n = (dx.hypot(dy) / 0.25).ceil().max(1.0) as usize;
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let (cx, cy) = (((seg[0].0 + dx * t) - frame.x0) * k, ((seg[0].1 + dy * t) - frame.y0) * k);
                for yy in (cy as i64 - ri)..=(cy as i64 + ri) {
                    for xx in (cx as i64 - ri)..=(cx as i64 + ri) {
                        if xx >= 0 && yy >= 0 && (xx as usize) < mw && (yy as usize) < mh && (xx as f32 + 0.5 - cx).hypot(yy as f32 + 0.5 - cy) <= rad * k {
                            mask[yy as usize * mw + xx as usize] = ci as u16 + 1;
                        }
                    }
                }
            }
        }
    }
    let curve_at = |x: f32, y: f32| -> Option<usize> {
        let (xx, yy) = (((x - frame.x0) * k).floor(), ((y - frame.y0) * k).floor());
        if xx >= 0.0 && yy >= 0.0 && (xx as usize) < mw && (yy as usize) < mh {
            let m = mask[yy as usize * mw + xx as usize];
            (m > 0).then(|| m as usize - 1)
        } else {
            None
        }
    };
    // the curves within `reach` of a point, nearest first (each its distance, on the curves' pixels)
    let curves_near = |q: (f32, f32), reach: f32| -> Vec<(usize, f32)> {
        let mut found: Vec<(usize, f32)> = vec![];
        let mut d = 0.0f32;
        while d <= reach {
            let n = ((d * std::f32::consts::TAU / 0.5).ceil() as usize).max(1);
            for i in 0..n {
                let t = i as f32 / n as f32 * std::f32::consts::TAU;
                if let Some(ci) = curve_at(q.0 + d * t.cos(), q.1 + d * t.sin())
                    && !found.iter().any(|f| f.0 == ci)
                {
                    found.push((ci, d));
                }
            }
            d += 0.5;
        }
        found
    };
    let inside = |x: f32, y: f32| x > frame.x0 + 2.0 && x < frame.x1 - 2.0 && y > frame.y0 + 2.0 && y < frame.y1 - 2.0;
    let ink = |x: f32, y: f32| graph::ink_of(img, (x * k).floor() as i64, (y * k).floor() as i64, colour);
    let free = |x: f32, y: f32| ink(x, y) && !on_word(x, y);
    let to_box = |x: f32, y: f32| r.distance_to((x, y));
    let mut out: Vec<Leader> = vec![];
    for w in line_walks(r, 8.0, &inside, &free, &curve_at) {
        let Walk { from: c, to: end, way: u, len, hits, along, touched } = w;
        if len < 6.0 {
            continue;
        }
        // not a grid line: one level or upright on a place of the grid, running to the frame or over 40 points long
        let level = (end.1 - c.1).abs() < 1.0 + 0.03 * len;
        let upright = (end.0 - c.0).abs() < 1.0 + 0.03 * len;
        let (my, mx) = ((c.1 + end.1) / 2.0, (c.0 + end.0) / 2.0);
        let on_grid = places.is_some_and(|g| (level && g.ys.iter().any(|&y| (y - my).abs() < 1.5)) || (upright && g.xs.iter().any(|&x| (x - mx).abs() < 1.5)));
        let to_frame = (level || upright) && !inside(end.0 + u.0 * 5.0, end.1 + u.1 * 5.0);
        // nor a line that goes on behind the label (3 points of ink on its other side, along the same line)
        let diag = (r.x1 - r.x0).hypot(r.y1 - r.y0) + 4.0;
        let mut exit = None;
        let mut was_in = false;
        let mut t = 0.25;
        while t < diag {
            let d = to_box(c.0 - u.0 * t, c.1 - u.1 * t);
            if d == 0.0 {
                was_in = true;
            } else if was_in {
                exit = Some(t);
                break;
            }
            t += 0.25;
        }
        let behind = exit.is_some_and(|t0| {
            let n = (1..=12).filter(|i| {
                let t = t0 + 0.25 * *i as f32;
                let q = (c.0 - u.0 * t, c.1 - u.1 * t);
                [0.0f32, -0.25, 0.25].iter().any(|&o| ink(q.0 - u.1 * o, q.1 + u.0 * o) && !on_word(q.0 - u.1 * o, q.1 + u.0 * o))
            });
            n.count() >= 9
        });
        // nor one that runs along a curve (half its length on one)
        let on_a_curve = along * 2 > hits;
        if on_grid || to_frame || behind || on_a_curve || ((level || upright) && len > 40.0) {
            continue;
        }
        let mut curve = touched.map(|(ci, p)| (ci, (end.0 - p.0).hypot(end.1 - p.1)));
        let mut end = end;
        let mut near: Vec<(usize, f32)> = curve.into_iter().collect();
        // an arrowhead: the leader ends at its tip, on the curve there (the walk may have gone on into a bundle)
        let arrow = arrow_tip(&free, &curve_at, c, end).map(|(tip, _)| {
            end = tip;
            near = curves_near(tip, 3.0);
            curve = near.first().copied();
        });
        let arrow = arrow.is_some();
        let len = (end.0 - c.0).hypot(end.1 - c.1);
        // (one leader found from several starts, or stopped where it crosses a curve: the same way, the longest kept)
        let same = |o: &Leader| {
            let (a, b) = ((o.to.0 - o.from.0, o.to.1 - o.from.1), (end.0 - c.0, end.1 - c.1));
            let (la, lb) = (a.0.hypot(a.1), b.0.hypot(b.1));
            (o.to.0 - end.0).hypot(o.to.1 - end.1) < 2.0 || (a.0 * b.0 + a.1 * b.1) / (la * lb).max(1e-6) > 5.0f32.to_radians().cos()
        };
        // (the one with an arrowhead kept, else the longest)
        let better = |o: &Leader| (arrow, len) > (o.arrow, (o.to.0 - o.from.0).hypot(o.to.1 - o.from.1));
        let me = Leader { from: c, to: end, curve, arrow, near };
        match out.iter().position(same) {
            Some(i) if better(&out[i]) => out[i] = me,
            Some(_) => {}
            None => out.push(me),
        }
    }
    // a label whose leaders end in arrowheads draws them all so: a line without one is something else (a grid line)
    if out.iter().any(|l| l.arrow) {
        out.retain(|l| l.arrow);
    }
    out
}

/// The least-cost assignment of rows to columns of `cost` (each row one column of its own, or none at `none` each;
/// infinite costs never), by the Hungarian method (Kuhn 1955; the potentials of Jonker and Volgenant's shortest
/// augmenting paths): the column of each row.
pub(crate) fn assign(cost: &[Vec<f32>], none: f32) -> Vec<Option<usize>> {
    let n = cost.len();
    if n == 0 {
        return vec![];
    }
    let m0 = cost[0].len();
    // the columns, then one "none" of each row
    let m = m0 + n;
    let big = 1e9f64;
    let at = |i: usize, j: usize| -> f64 {
        if j < m0 {
            let c = cost[i][j];
            if c.is_finite() { c as f64 } else { big }
        } else if j - m0 == i {
            none as f64
        } else {
            big
        }
    };
    // (1-based rows and columns, 0 the free one)
    let (mut u, mut v) = (vec![0f64; n + 1], vec![0f64; m + 1]);
    let (mut p, mut way) = (vec![0usize; m + 1], vec![0usize; m + 1]);
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![f64::INFINITY; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            used[j0] = true;
            let (i0, mut delta, mut j1) = (p[j0], f64::INFINITY, 0);
            for j in 1..=m {
                if !used[j] {
                    let cur = at(i0 - 1, j - 1) - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=m {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut out = vec![None; n];
    for j in 1..=m {
        if p[j] != 0 && j - 1 < m0 && at(p[j] - 1, j - 1) < big {
            out[p[j] - 1] = Some(j - 1);
        }
    }
    out
}

/// The names of `curves` (each with its stroke width) from the `labels`, one a curve (None where no label names it).
pub fn name_curves(img: &crate::PageImage, k: f32, frame: Rect, places: Option<&crate::gridmask::GridPlaces>, labels: &[Label], words: &[Rect], curves: &[(Vec<(f32, f32)>, f32)], colour: Colour) -> Vec<Option<String>> {
    let mut names: Vec<Option<String>> = vec![None; curves.len()];
    let nearest = |q: (f32, f32)| -> Option<(usize, f32)> {
        curves
            .iter()
            .enumerate()
            .map(|(i, (p, _))| (i, p.iter().map(|r| (r.0 - q.0).hypot(r.1 - q.1)).fold(f32::MAX, f32::min)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    };
    let mut leaderless = vec![];
    // the units to give a curve each: every leader (its label, the curves it may end on and how far), then the labels
    // without one (the curve beside, farther behind than any leader's)
    let mut units: Vec<(usize, Vec<(usize, f32)>)> = vec![];
    for (li, l) in labels.iter().enumerate() {
        let ls = leaders(img, k, frame, places, l, words, curves, colour);
        let mut mine: Vec<Vec<(usize, f32)>> = vec![];
        for ld in &ls {
            // (the leader ends on the curve it touched last: at its tip or the far side of it, or a little past it; an
            // arrow's tip on any curve within 3 points of it)
            let near: Vec<(usize, f32)> = if ld.arrow {
                ld.near.clone()
            } else {
                ld.curve.filter(|c| c.1 <= 8.0).or_else(|| nearest(ld.to).filter(|n| n.1 <= curves[n.0].1 / 2.0 + 1.5)).into_iter().collect()
            };
            // (two leaders of one label to the same curve are one)
            if near.is_empty() || mine.iter().any(|m| m[0].0 == near[0].0) {
                continue;
            }
            mine.push(near);
        }
        if mine.is_empty() {
            leaderless.push(li);
        }
        units.extend(mine.into_iter().map(|n| (li, n)));
    }
    for li in leaderless {
        let r = labels[li].rect;
        let mut d: Vec<(usize, f32)> = curves.iter().enumerate().map(|(i, (p, _))| (i, p.iter().map(|&q| r.distance_to(q)).fold(f32::MAX, f32::min))).collect();
        d.sort_by(|a, b| a.1.total_cmp(&b.1));
        let reach = (1.5 * (r.y1 - r.y0)).max(6.0);
        if let Some(&(ci, best)) = d.first()
            && best <= reach
            && d.get(1).is_none_or(|second| second.1 >= 1.5 * best.max(1.0))
        {
            units.push((li, vec![(ci, 10.0 + best)]));
        }
    }
    // each unit its own curve, the sum of the distances least (a leader whose curve another leader ends nearer to
    // takes the next curve at its tip; the assignment problem, Kuhn's Hungarian method)
    const NONE: f32 = 40.0;
    let cost: Vec<Vec<f32>> = units.iter().map(|(_, near)| (0..curves.len()).map(|ci| near.iter().find(|n| n.0 == ci).map_or(f32::INFINITY, |n| n.1)).collect()).collect();
    for (u, c) in assign(&cost, NONE).into_iter().enumerate() {
        if let Some(ci) = c
            && names[ci].is_none()
        {
            names[ci] = Some(labels[units[u].0].text.clone());
        }
    }
    names
}

/// The names of the plot's curves (`curves::all_curves`) inside `frame` from the `words` of its page; `axes` place the
/// grid's lines, not to be taken for leaders. (In the picture as it is: taking the grid out would cut the leaders
/// where they cross it.)
pub fn names(img: &crate::PageImage, k: f32, frame: Rect, words: &[Word], curves: &[crate::curves::Curve], colour: Colour, axes: Option<&crate::axes::ReadAxes>) -> Vec<Option<String>> {
    let places = axes.map(|a| crate::gridmask::grid_places(img, k, frame, a));
    let labels = plot_labels(words, frame);
    let rects: Vec<Rect> = words.iter().map(|w| w.rect).collect();
    let with_width: Vec<(Vec<(f32, f32)>, f32)> = curves
        .iter()
        .map(|c| (c.path.clone(), graph::middle_width(img, k, &c.path, colour).max(0.5)))
        .collect();
    let mut named = name_curves(img, k, frame, places.as_ref(), &labels, &rects, &with_width, colour);
    by_order(curves, &labels, frame, &mut named);
    named
}

/// The value and unit of a curve's condition as printed: "TJ = 150 °C" is 150 °C, "9 V" 9 V, "TA = −55°C" −55 °C.
pub(crate) fn condition(text: &str) -> Option<(f64, String)> {
    let t = text.rsplit('=').next()?.replace(['−', '–'], "-");
    let t = t.trim();
    let end = t.char_indices().find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (c == '-' && i == 0))).map_or(t.len(), |(i, _)| i);
    let v: f64 = t[..end].parse().ok()?;
    let unit: String = t[end..].chars().filter(|c| !c.is_whitespace()).collect();
    Some((v, unit))
}

/// The curves of a family stand in the order of their condition (left to right, the temperature or the gate voltage
/// going one way), the solid and the dashed ones each: a label no curve of a kind took goes to the curve of that kind
/// without a name where its value fits between the named ones beside it (the only one that fits, and the only label
/// that fits it), or, with one label and one curve left, to that curve when the order allows it. The order: along the
/// line across the frame (level or upright) that crosses every curve of the kind, the curves furthest apart.
pub fn by_order(curves: &[crate::curves::Curve], labels: &[Label], frame: Rect, names: &mut [Option<String>]) {
    for dashed in [false, true] {
        let kind: Vec<usize> = (0..curves.len()).filter(|&i| curves[i].dashed == dashed).collect();
        if kind.len() < 2 {
            continue;
        }
        let Some(order) = family_order(curves, &kind, frame) else { continue };
        // the values of the named, in order, of one unit
        let vals: Vec<Option<(f64, String)>> = order.iter().map(|&i| names[i].as_deref().and_then(condition)).collect();
        let Some(unit) = vals.iter().flatten().map(|v| v.1.clone()).next() else { continue };
        let known: Vec<(usize, f64)> = vals.iter().enumerate().filter_map(|(p, v)| v.as_ref().filter(|v| v.1 == unit).map(|v| (p, v.0))).collect();
        // (the named ones in order, one way)
        let up = known.windows(2).all(|w| w[1].1 > w[0].1);
        let down = known.windows(2).all(|w| w[1].1 < w[0].1);
        if !up && !down {
            continue;
        }
        let taken: Vec<&str> = kind.iter().filter_map(|&i| names[i].as_deref()).collect();
        let left: Vec<(usize, f64)> = labels.iter().enumerate().filter(|(_, l)| !taken.contains(&l.text.as_str())).filter_map(|(li, l)| condition(&l.text).filter(|c| c.1 == unit).map(|c| (li, c.0))).collect();
        let empty: Vec<usize> = (0..order.len()).filter(|&p| names[order[p]].is_none()).collect();
        // does value v fit at place p: between the named ones before and after it, the way they go
        let fits = |p: usize, v: f64| {
            let before = known.iter().rev().find(|k| k.0 < p).map(|k| k.1);
            let after = known.iter().find(|k| k.0 > p).map(|k| k.1);
            let (lo, hi) = if up || known.len() < 2 { (before, after) } else { (after, before) };
            if known.len() < 2 {
                // one named: either way
                return true;
            }
            lo.is_none_or(|lo| v > lo) && hi.is_none_or(|hi| v < hi)
        };
        let pairs: Vec<(usize, usize)> = empty.iter().flat_map(|&p| left.iter().filter(move |l| fits(p, l.1)).map(move |l| (p, l.0))).collect();
        for &(p, li) in &pairs {
            let one_label = pairs.iter().filter(|q| q.0 == p).count() == 1;
            let one_place = pairs.iter().filter(|q| q.1 == li).count() == 1;
            if one_label && one_place && (known.len() >= 2 || (left.len() == 1 && empty.len() == 1)) {
                names[order[p]] = Some(labels[li].text.clone());
            }
        }
    }
}

/// The curves `kind` in order along the line across `frame` (level or upright, at 1/40 steps) that crosses all of them,
/// where they stand furthest apart; None when no line crosses them all.
fn family_order(curves: &[crate::curves::Curve], kind: &[usize], frame: Rect) -> Option<Vec<usize>> {
    // where a path first crosses the level line y (upright: x) = at, along the other coordinate
    let cross = |path: &[(f32, f32)], at: f32, upright: bool| -> Option<f32> {
        path.windows(2).find_map(|w| {
            let (a, b) = if upright { ((w[0].0, w[0].1), (w[1].0, w[1].1)) } else { ((w[0].1, w[0].0), (w[1].1, w[1].0)) };
            ((a.0 - at) * (b.0 - at) <= 0.0 && a.0 != b.0).then(|| a.1 + (b.1 - a.1) * (at - a.0) / (b.0 - a.0))
        })
    };
    let mut best: Option<(f32, Vec<usize>)> = None;
    for upright in [false, true] {
        let (lo, hi) = if upright { (frame.x0, frame.x1) } else { (frame.y0, frame.y1) };
        for i in 1..40 {
            let at = lo + (hi - lo) * i as f32 / 40.0;
            let Some(mut pos) = kind.iter().map(|&c| cross(&curves[c].path, at, upright).map(|q| (c, q))).collect::<Option<Vec<_>>>() else { continue };
            pos.sort_by(|a, b| a.1.total_cmp(&b.1));
            let gap = pos.windows(2).map(|w| w[1].1 - w[0].1).fold(f32::MAX, f32::min);
            if best.as_ref().is_none_or(|b| gap > b.0) {
                best = Some((gap, pos.into_iter().map(|p| p.0).collect()));
            }
        }
    }
    best.filter(|b| b.0 > 0.5).map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testpic::page;

    fn line(img: &mut crate::PageImage, a: (f32, f32), b: (f32, f32), wide: f32) {
        crate::testpic::line(img, 2.0, a, b, wide, 0.0, 0.0);
    }

    /// A thin leader with a filled arrowhead whose tip sits on a curve, its line going on thin past it into a second
    /// curve 6 points on (as in a bundle): the tip is the arrow's, not where the ink ends.
    #[test]
    fn an_arrowhead_ends_its_leader_at_its_tip() {
        let k = 2.0;
        let mut img = crate::testpic::page(300, 200);
        line(&mut img, (20.0, 50.0), (60.0, 50.0), 0.4);
        // the triangle: base 4 points across at x = 60, tip at x = 66
        for i in 0..=40 {
            let y = 48.0 + 4.0 * i as f32 / 40.0;
            line(&mut img, (60.0, y), (66.0, 50.0), 0.3);
        }
        line(&mut img, (66.0, 20.0), (66.0, 80.0), 1.5);
        line(&mut img, (66.0, 50.0), (75.0, 50.0), 0.4);
        line(&mut img, (72.0, 20.0), (72.0, 80.0), 1.5);
        let ink = |x: f32, y: f32| graph::ink_of(&img, (x * k).floor() as i64, (y * k).floor() as i64, Colour::Any);
        let curve_at = |x: f32, _y: f32| [(66.0f32, 0usize), (72.0, 1)].into_iter().find(|c| (x - c.0).abs() <= 1.25).map(|c| c.1);
        let (tip, _) = arrow_tip(&ink, &curve_at, (20.0, 50.0), (75.0, 50.0)).expect("an arrowhead");
        assert!((tip.0 - 66.0).abs() < 1.5 && (tip.1 - 50.0).abs() < 0.5, "{tip:?}");
        // a plain line has none
        assert!(arrow_tip(&ink, &curve_at, (20.0, 50.0), (58.0, 50.0)).is_none());
    }

    #[test]
    fn each_leader_gets_its_own_curve_the_sum_of_distances_least() {
        // both leaders end nearest curve 0; the second is nearer the next curve than the first is
        let cost = vec![vec![1.0, 2.0], vec![1.0, 5.0]];
        assert_eq!(assign(&cost, 40.0), vec![Some(1), Some(0)]);
        // a curve out of reach (infinite) is never given; a row with nothing within reach gets none
        let cost = vec![vec![1.0, f32::INFINITY], vec![2.0, f32::INFINITY]];
        assert_eq!(assign(&cost, 40.0), vec![Some(0), None]);
    }

    #[test]
    fn a_conditions_value_and_unit_are_read_as_printed() {
        assert_eq!(condition("TJ = 150 °C"), Some((150.0, "°C".into())));
        assert_eq!(condition("TA = −55°C"), Some((-55.0, "°C".into())));
        assert_eq!(condition("9 V"), Some((9.0, "V".into())));
        assert_eq!(condition("IF = 2.5 mA"), Some((2.5, "mA".into())));
        assert_eq!(condition("typical"), None);
    }

    /// Four upright curves left to right named 10 V, (none), 3 V, 2 V; the labels left are "4.5 V" and "VDS = 10 °C"
    /// (another unit): 4.5 V goes between 10 V and 3 V, the other nowhere.
    #[test]
    fn a_label_no_curve_took_goes_where_its_value_fits_in_the_order() {
        let curve = |x: f32| crate::curves::Curve { path: (0..=20).map(|i| (x + i as f32 * 0.5, 100.0 - i as f32 * 4.0)).collect(), dashed: false };
        let curves = vec![curve(10.0), curve(30.0), curve(50.0), curve(70.0)];
        let label = |t: &str, x: f32| Label { text: t.into(), rect: Rect { x0: x, y0: 0.0, x1: x + 10.0, y1: 8.0 } };
        let labels = vec![label("VGS = 10 V", 0.0), label("4.5 V", 20.0), label("3 V", 40.0), label("2 V", 60.0), label("VDS = 10 °C", 80.0)];
        let frame = Rect { x0: 0.0, y0: 10.0, x1: 100.0, y1: 110.0 };
        let mut names = vec![Some("VGS = 10 V".to_string()), None, Some("3 V".to_string()), Some("2 V".to_string())];
        by_order(&curves, &labels, frame, &mut names);
        assert_eq!(names[1].as_deref(), Some("4.5 V"));
        // out of order: 4.5 V cannot go after 2 V
        let mut names = vec![Some("VGS = 10 V".to_string()), Some("3 V".to_string()), Some("2 V".to_string()), None];
        by_order(&curves, &labels, frame, &mut names);
        assert_eq!(names[3], None);
    }

    #[test]
    fn a_leader_names_the_curve_it_points_at_and_a_label_beside_a_curve_names_it() {
        // k = 2: two rising curves (1.5 pt), a label with a thin leader to the lower one, a label just above the upper
        // one's right end, and a condition far from both
        let k = 2.0;
        let mut img = page(400, 300);
        let lower: Vec<(f32, f32)> = (0..=100).map(|i| (20.0 + i as f32 * 1.5, 130.0 - i as f32 * 0.6)).collect();
        let upper: Vec<(f32, f32)> = (0..=100).map(|i| (20.0 + i as f32 * 1.5, 110.0 - i as f32 * 0.6)).collect();
        for c in [&lower, &upper] {
            for w in c.windows(2) {
                line(&mut img, w[0], w[1], 1.5);
            }
        }
        // the leader from the label at (120..150, 120..128) to the lower curve at x = 100 (y = 98)
        line(&mut img, (119.5, 121.0), (101.0, 99.5), 0.3);
        let word = |t: &str, x0: f32, y0: f32, x1: f32, y1: f32| Word::plain(t, Rect { x0, y0, x1, y1 });
        let words = vec![
            word("TJ", 120.0, 120.0, 127.0, 128.0),
            word("=", 128.0, 120.0, 131.0, 128.0),
            word("25", 132.0, 120.0, 140.0, 128.0),
            word("°C", 141.0, 120.0, 150.0, 128.0),
            word("3.0", 150.0, 40.0, 160.0, 48.0),
            word("V", 161.0, 40.0, 165.0, 48.0),
            word("VDS", 25.0, 20.0, 37.0, 28.0),
            word("=", 38.0, 20.0, 41.0, 28.0),
            word("10", 42.0, 20.0, 49.0, 28.0),
            word("V", 50.0, 20.0, 54.0, 28.0),
        ];
        let frame = Rect { x0: 10.0, y0: 10.0, x1: 190.0, y1: 140.0 };
        let labels = plot_labels(&words, frame);
        let texts: Vec<&str> = labels.iter().map(|l| l.text.as_str()).collect();
        assert!(texts.contains(&"TJ = 25 °C") && texts.contains(&"3.0 V") && texts.contains(&"VDS = 10 V"), "{texts:?}");
        let rects: Vec<Rect> = words.iter().map(|w| w.rect).collect();
        let curves = vec![(lower.clone(), 1.5), (upper.clone(), 1.5)];
        let names = name_curves(&img, k, frame, None, &labels, &rects, &curves, Colour::Any);
        assert_eq!(names, vec![Some("TJ = 25 °C".to_string()), Some("3.0 V".to_string())]);
    }
}
