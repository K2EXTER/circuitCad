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
    /// The last curve it touched (an index into the curves given), and how far it went on past it (points).
    pub curve: Option<(usize, f32)>,
}

/// The leaders of a label in the picture `img` (`k` pixels a point; the grid best taken out): from ink just outside the
/// label's box (not on a curve of `curves`, each with its stroke width, nor a word of `words`, nor the frame), the way
/// the ink goes on straight for 6 points (8 tenths of it ink, 7 tenths off the curves), followed along the ink across
/// the curves it crosses (gaps of 1.5 points) to where it ends.
#[allow(clippy::too_many_arguments)]
pub fn leaders(img: &crate::PageImage, k: f32, frame: Rect, places: Option<&crate::gridmask::GridPlaces>, label: &Label, words: &[Rect], curves: &[(Vec<(f32, f32)>, f32)], colour: Colour) -> Vec<Leader> {
    let r = label.rect;
    let on_word = |x: f32, y: f32| words.iter().any(|w| w.x0 <= x && x <= w.x1 && w.y0 <= y && y <= w.y1);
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
    let on_curve = |x: f32, y: f32| curve_at(x, y).is_some();
    let inside = |x: f32, y: f32| x > frame.x0 + 2.0 && x < frame.x1 - 2.0 && y > frame.y0 + 2.0 && y < frame.y1 - 2.0;
    let ink = |x: f32, y: f32| graph::ink_of(img, (x * k).floor() as i64, (y * k).floor() as i64, colour);
    let to_box = |x: f32, y: f32| ((r.x0 - x).max(x - r.x1).max(0.0)).hypot((r.y0 - y).max(y - r.y1).max(0.0));
    // the starts: free ink within 8 points of the box (a leader may start across a curve by the label), every half point
    let mut starts: Vec<(f32, f32)> = vec![];
    let mut y = r.y0 - 8.0;
    while y <= r.y1 + 8.0 {
        let mut x = r.x0 - 8.0;
        while x <= r.x1 + 8.0 {
            let d = to_box(x, y);
            if d > 0.0 && d <= 8.0 && inside(x, y) && !on_word(x, y) && ink(x, y) && !on_curve(x, y) {
                starts.push((x, y));
            }
            x += 0.5;
        }
        y += 0.5;
    }
    let centre = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
    let mut out: Vec<Leader> = vec![];
    for c in starts {
        // the ways: every 2 degrees away from the label, the best of those within 10 degrees of each other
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
                let hit = [-0.25f32, 0.0, 0.25].iter().map(|&o| (q.0 - u.1 * o, q.1 + u.0 * o)).find(|p| ink(p.0, p.1) && !on_word(p.0, p.1));
                if let Some(p) = hit {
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
            // along it, straight (the way fitted again to the ink off the curves every 5 points), across the curves it
            // crosses, to where the ink ends (a gap of 1.5 points)
            let (mut u, mut s, mut gap, mut end) = (u, 0.0f32, 0.0f32, c);
            let mut fit: Vec<(f32, f32)> = vec![c];
            let mut steps = 0;
            let (mut hits, mut along) = (0usize, 0usize);
            let mut touched: Option<(usize, (f32, f32))> = None;
            while s < 150.0 {
                s += 0.25;
                steps += 1;
                let q = (c.0 + u.0 * s, c.1 + u.1 * s);
                if !inside(q.0, q.1) {
                    break;
                }
                let hit = [0.0f32, -0.25, 0.25, -0.5, 0.5, -0.75, 0.75].iter().map(|&o| (q.0 - u.1 * o, q.1 + u.0 * o)).find(|p| ink(p.0, p.1) && !on_word(p.0, p.1));
                match hit {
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
            let len = (end.0 - c.0).hypot(end.1 - c.1);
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
            let curve = touched.map(|(ci, p)| (ci, (end.0 - p.0).hypot(end.1 - p.1)));
            // (one leader found from several starts, or stopped where it crosses a curve: the same way, the longest kept)
            let same = |o: &Leader| {
                let (a, b) = ((o.to.0 - o.from.0, o.to.1 - o.from.1), (end.0 - c.0, end.1 - c.1));
                let (la, lb) = (a.0.hypot(a.1), b.0.hypot(b.1));
                (o.to.0 - end.0).hypot(o.to.1 - end.1) < 2.0 || (a.0 * b.0 + a.1 * b.1) / (la * lb).max(1e-6) > 5.0f32.to_radians().cos()
            };
            match out.iter().position(same) {
                Some(i) if len > (out[i].to.0 - out[i].from.0).hypot(out[i].to.1 - out[i].from.1) => out[i] = Leader { from: c, to: end, curve },
                Some(_) => {}
                None => out.push(Leader { from: c, to: end, curve }),
            }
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
    // (label, curve, how near): leaders first
    let mut claims: Vec<(usize, usize, f32)> = vec![];
    for (li, l) in labels.iter().enumerate() {
        let ls = leaders(img, k, frame, places, l, words, curves, colour);
        let mut any = false;
        for ld in &ls {
            // (the leader ends on the curve it touched last: at its tip or the far side of it, or a little past it)
            if let Some((ci, d)) = ld.curve.filter(|c| c.1 <= 8.0).or_else(|| nearest(ld.to).filter(|n| n.1 <= curves[n.0].1 / 2.0 + 1.5)) {
                claims.push((li, ci, d));
                any = true;
            }
        }
        if !any {
            leaderless.push(li);
        }
    }
    claims.sort_by(|a, b| a.2.total_cmp(&b.2));
    for &(li, ci, _) in &claims {
        if names[ci].is_none() {
            names[ci] = Some(labels[li].text.clone());
        }
    }
    // labels without a leader: the curve beside
    let to_box = |p: &(f32, f32), r: &Rect| ((r.x0 - p.0).max(p.0 - r.x1).max(0.0)).hypot((r.y0 - p.1).max(p.1 - r.y1).max(0.0));
    let mut beside: Vec<(usize, usize, f32)> = vec![];
    for li in leaderless {
        let r = labels[li].rect;
        let mut d: Vec<(usize, f32)> = curves.iter().enumerate().map(|(i, (p, _))| (i, p.iter().map(|q| to_box(q, &r)).fold(f32::MAX, f32::min))).collect();
        d.sort_by(|a, b| a.1.total_cmp(&b.1));
        let reach = (1.5 * (r.y1 - r.y0)).max(6.0);
        if let Some(&(ci, best)) = d.first()
            && best <= reach
            && d.get(1).is_none_or(|second| second.1 >= 1.5 * best.max(1.0))
        {
            beside.push((li, ci, best));
        }
    }
    beside.sort_by(|a, b| a.2.total_cmp(&b.2));
    for &(li, ci, _) in &beside {
        if names[ci].is_none() {
            names[ci] = Some(labels[li].text.clone());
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
        .map(|c| {
            let mut w: Vec<f32> = c.path.iter().step_by(4).map(|&p| graph::stroke_width_at(img, k, p, colour)).collect();
            w.sort_by(f32::total_cmp);
            (c.path.clone(), w.get(w.len() / 2).copied().unwrap_or(1.0).max(0.5))
        })
        .collect();
    name_curves(img, k, frame, places.as_ref(), &labels, &rects, &with_width, colour)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: usize, h: usize) -> crate::PageImage {
        crate::PageImage { width: w, height: h, rgba: vec![255u8; w * h * 4] }
    }

    fn line(img: &mut crate::PageImage, a: (f32, f32), b: (f32, f32), wide: f32) {
        let n = ((b.0 - a.0).hypot(b.1 - a.1) / 0.05) as usize;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let m = (wide / 0.1) as i32;
            for j in -m / 2..=m / 2 {
                let (px, py) = ((x * 2.0) as usize, ((y + j as f32 * 0.1) * 2.0) as usize);
                let at = (py * img.width + px) * 4;
                img.rgba[at..at + 3].copy_from_slice(&[0, 0, 0]);
            }
        }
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
