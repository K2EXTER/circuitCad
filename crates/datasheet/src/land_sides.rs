//! The drawn pads (`land_drawn`) that do not stand in two equal rows (候補 Q3): on four sides (QFN, LQFP, as many a side or not),
//! and a row of leads facing one big tab (DPAK, D2PAK, SOT-223).
//!
//! As there, the figure gives how the pads stand and the printed numbers their sizes. A tab's distance is printed in many ways
//! (over all, between centres, the gap), so it is looked for among the numbers no other size has taken.

use crate::land_drawn::FIT;
use crate::text::Rect;

fn mid(r: &Rect) -> (f64, f64) {
    (((r.x0 + r.x1) / 2.0) as f64, ((r.y0 + r.y1) / 2.0) as f64)
}

fn dims(r: &Rect) -> (f64, f64) {
    ((r.x1 - r.x0) as f64, (r.y1 - r.y0) as f64)
}

/// How far `v` is from the drawn length at a scale, in parts of it.
fn off(v: f64, drawn: f64, s: f64) -> f64 {
    (v / (drawn * s) - 1.0).abs()
}

/// The printed size nearest a drawn length at a scale.
fn nearest(sizes: &[f64], drawn: f64, s: f64) -> Option<(f64, f64)> {
    sizes.iter().map(|v| (*v, off(*v, drawn, s))).filter(|v| v.1 < FIT).min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Evenly spaced positions: their step.
fn step(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let p = (v[n - 1] - v[0]) / (n - 1) as f64;
    (n >= 2 && v.windows(2).all(|w| (w[1] - w[0] - p).abs() < 1.0)).then_some(p)
}

/// Pads on four sides, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FourSides {
    /// Pads on the left (as on the right) and on the top (as at the bottom).
    pub left: usize,
    pub top: usize,
    pub len: f64,
    pub width: f64,
    pub pitch: f64,
    /// Between the centres of the left and the right pads, and of the top and the bottom ones.
    pub span_x: f64,
    pub span_y: f64,
    /// mm per point.
    pub scale: f64,
    /// The figure's extent.
    pub all: Rect,
}

/// The pads of a figure when they stand on four sides: `lying` the ones wider than high (left and right), `standing` the others.
/// None when they do not, or their sizes are not printed.
pub fn four_sides(lying: &[Rect], standing: &[Rect], sizes: impl Fn(Rect) -> Vec<f64>) -> Option<FourSides> {
    // two columns (or rows) of as many, at the same height
    let halves = |pads: &[Rect], across: fn(&Rect) -> f64, along: fn(&Rect) -> f64| -> Option<(usize, f64, f64, f64)> {
        let c = pads.iter().map(across).sum::<f64>() / pads.len() as f64;
        let (a, b): (Vec<&Rect>, Vec<&Rect>) = pads.iter().partition(|r| across(r) < c);
        let level = |v: &[&Rect]| v.iter().all(|r| (across(r) - across(v[0])).abs() < 1.5);
        if a.len() != b.len() || a.len() < 2 || !level(&a) || !level(&b) {
            return None;
        }
        let p = step(a.iter().map(|r| along(r)).collect())?;
        let q = step(b.iter().map(|r| along(r)).collect())?;
        ((p - q).abs() < 0.5).then_some((a.len(), p, across(b[0]) - across(a[0]), c))
    };
    let (left, p1, span_x, cx) = halves(lying, |r| mid(r).0, |r| mid(r).1)?;
    let (top, p2, span_y, cy) = halves(standing, |r| mid(r).1, |r| mid(r).0)?;
    // one ring: the same middle, the same pitch, the top row between the columns
    let (mx, my) = (standing.iter().map(|r| mid(r).0).sum::<f64>() / standing.len() as f64, lying.iter().map(|r| mid(r).1).sum::<f64>() / lying.len() as f64);
    if (p1 - p2).abs() > 0.05 * p1 || (cx - mx).abs() > 2.0 || (cy - my).abs() > 2.0 {
        return None;
    }
    let every = lying.iter().chain(standing);
    let all = every.fold(lying[0], |a, r| Rect { x0: a.x0.min(r.x0), y0: a.y0.min(r.y0), x1: a.x1.max(r.x1), y1: a.y1.max(r.y1) });
    let sizes = sizes(all);
    let (len, width) = dims(&lying[0]);
    let mut best: Option<(f64, FourSides)> = None;
    for l in &sizes {
        let s = *l / len;
        let row = |d: f64| [nearest(&sizes, d, s), nearest(&sizes, d - len, s).map(|v| (v.0 + *l, v.1)), nearest(&sizes, d + len, s).map(|v| (v.0 - *l, v.1))].into_iter().flatten().min_by(|a, b| a.1.total_cmp(&b.1));
        let pitch = || nearest(&sizes, p1, s).or_else(|| [left, top].iter().find_map(|n| nearest(&sizes, p1 * (n - 1) as f64, s).map(|v| (v.0 / (n - 1) as f64, v.1))));
        let (Some(w), Some(p), Some(x), Some(y)) = (nearest(&sizes, width, s), pitch(), row(span_x), row(span_y)) else { continue };
        // (a square one says its span once: the same number for both)
        let score = w.1 + p.1 + x.1 + y.1;
        if w.0 < p.0 && *l < x.0.min(y.0) && p.0 >= 0.3 && best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, FourSides { left, top, len: *l, width: w.0, pitch: p.0, span_x: x.0, span_y: y.0, scale: s, all }));
        }
    }
    best.map(|b| b.1)
}

/// A row of leads and the tab facing them, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tab {
    /// The tab's size across (the way the leads point) and along the row of leads.
    pub across: f64,
    pub along: f64,
    /// Between the leads' centres and the tab's.
    pub dist: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tabbed {
    pub leads: usize,
    pub len: f64,
    pub width: f64,
    pub pitch: f64,
    pub tab: Tab,
    pub all: Rect,
}

/// `leads` in one row with `tab` in front of the middle.
pub fn tabbed(leads: &[Rect], tab: &Rect, sizes: impl Fn(Rect) -> Vec<f64>) -> Option<Tabbed> {
    if !(2..=9).contains(&leads.len()) {
        return None;
    }
    // turned so that the leads stand side by side and the tab is over or under them
    let level = |f: fn(&Rect) -> f64| leads.iter().all(|r| (f(r) - f(&leads[0])).abs() < 1.0);
    let flat = level(|r| mid(r).1);
    if !flat && !level(|r| mid(r).0) {
        return None;
    }
    let turn = |r: &Rect| if flat { *r } else { Rect { x0: r.y0, y0: r.x0, x1: r.y1, y1: r.x1 } };
    let (row, t): (Vec<Rect>, Rect) = (leads.iter().map(turn).collect(), turn(tab));
    let ((width, len), (along, across)) = (dims(&row[0]), dims(&t));
    let pitch = step(row.iter().map(|r| mid(r).0).collect())?;
    let middle = row.iter().map(|r| mid(r).0).sum::<f64>() / row.len() as f64;
    let dist = (mid(&t).1 - mid(&row[0]).1).abs();
    let gap = dist - (len + across) / 2.0;
    if (middle - mid(&t).0).abs() > 2.0 || gap < 0.3 * len.min(across) || along < 1.8 * width || pitch <= width {
        return None;
    }
    let all = leads.iter().fold(*tab, |a, r| Rect { x0: a.x0.min(r.x0), y0: a.y0.min(r.y0), x1: a.x1.max(r.x1), y1: a.y1.max(r.y1) });
    let sizes = sizes(all);
    let mut best: Option<(f64, Tabbed)> = None;
    for l in &sizes {
        // the scale across the row of leads, and along it (a figure may be stretched one way)
        let s = *l / len;
        let Some(tab_across) = nearest(&sizes, across, s) else { continue };
        for w in &sizes {
            let k = *w / width;
            if (k / s - 1.0).abs() > crate::land_drawn::STRETCH {
                continue;
            }
            let Some(tab_along) = nearest(&sizes, along, k) else { continue };
            // the pitch, or half of it to either side of the middle (ST's F and G)
            let Some((p, half)) = nearest(&sizes, pitch, k).map(|v| (v, 1.0)).or_else(|| nearest(&sizes, pitch / 2.0, k).map(|v| (v, 2.0))) else { continue };
            // the distance, by a number that is none of these: over all, or between the centres
            let taken = [*l, *w, tab_across.0, tab_along.0, p.0];
            let free: Vec<f64> = sizes.iter().filter(|v| taken.iter().all(|t| (**v - t).abs() > 1e-9)).copied().collect();
            let ends = (*l + tab_across.0) / 2.0;
            let whole = nearest(&free, dist, s).or_else(|| nearest(&free, dist + (len + across) / 2.0, s).map(|v| (v.0 - ends, v.1)));
            // two numbers from the package's middle, one to each (TI's 4.2 and 2.5)
            let two = || {
                let pairs = free.iter().enumerate().flat_map(|(i, a)| free[i + 1..].iter().map(move |b| a + b));
                pairs.map(|v| (v, off(v, dist, s))).filter(|v| v.1 < 0.5 * FIT).min_by(|a, b| a.1.total_cmp(&b.1))
            };
            let Some(d) = whole.or_else(two).or_else(|| nearest(&free, gap, s).map(|v| (v.0 + ends, v.1))) else { continue };
            let score = tab_across.1 + tab_along.1 + p.1 + d.1 + (k / s - 1.0).abs();
            if best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((score, Tabbed { leads: leads.len(), len: *l, width: *w, pitch: p.0 * half, tab: Tab { across: tab_across.0, along: tab_along.0, dist: d.0 }, all }));
            }
        }
    }
    // (in inches alone, or the inches under the millimetres: a lead pitch under 0.6 is not a tabbed package's)
    // and nothing of a size no such package has (numbers of a page taken for millimetres: 34 and 48)
    best.map(|b| b.1).filter(|t| t.pitch > 0.6 && t.pitch < 12.0 && t.len < 10.0 && t.width < 6.0 && t.tab.along < 25.0 && t.tab.across < 25.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxes(at: &[(f32, f32)], w: f32, h: f32) -> Vec<Rect> {
        at.iter().map(|(x, y)| Rect { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 }).collect()
    }

    fn numbers(v: &[f64]) -> Vec<f64> {
        v.to_vec()
    }

    #[test]
    fn a_rectangular_qfn() {
        // 6 a side left and right, 4 top and bottom, 20 points a millimetre: pads 0.8 x 0.25, pitch 0.5, 3.4 by 4.4 between centres
        let lying = boxes(&(0..12).map(|k| (if k < 6 { -34.0 } else { 34.0 }, (k % 6) as f32 * 10.0 - 25.0)).collect::<Vec<_>>(), 16.0, 5.0);
        let standing = boxes(&(0..8).map(|k| ((k % 4) as f32 * 10.0 - 15.0, if k < 4 { -44.0 } else { 44.0 })).collect::<Vec<_>>(), 5.0, 16.0);
        // printed: over all across (4.2), between the inner ends down (3.6)
        let f = four_sides(&lying, &standing, |_| numbers(&[0.8, 0.25, 0.5, 4.2, 3.6])).unwrap();
        assert_eq!((f.left, f.top, f.len, f.width, f.pitch), (6, 4, 0.8, 0.25, 0.5));
        assert!((f.span_x - 3.4).abs() < 1e-9 && (f.span_y - 4.4).abs() < 1e-9, "{f:?}");
        // a side's distance not printed; two rows alone
        assert_eq!(four_sides(&lying, &standing, |_| numbers(&[0.8, 0.25, 0.5, 4.2])), None);
        assert_eq!(four_sides(&lying, &standing[..4], |_| numbers(&[0.8, 0.25, 0.5, 4.2, 3.6])), None);
    }

    #[test]
    fn a_tab_and_its_distance_however_it_is_printed() {
        // onsemi's D2PAK, 5 points a millimetre: leads 3.504 x 1.016 at 5.08, tab 8.38 x 10.49, 16.155 over all
        let (leads, d) = (boxes(&[(-12.7, 0.0), (12.7, 0.0)], 5.08, 17.52), 10.213f32);
        let tab = boxes(&[(0.0, -5.0 * d)], 52.45, 41.9)[0];
        let t = tabbed(&leads, &tab, |_| numbers(&[3.504, 1.016, 5.08, 8.38, 10.49, 16.155])).unwrap();
        assert_eq!((t.leads, t.len, t.width, t.pitch, t.tab.across, t.tab.along), (2, 3.504, 1.016, 5.08, 8.38, 10.49));
        assert!((t.tab.dist - 10.213).abs() < 1e-9, "{t:?}");
        // from the middle to either side, in two numbers
        let t = tabbed(&leads, &tab, |_| numbers(&[3.504, 1.016, 5.08, 8.38, 10.49, 6.1, 4.113])).unwrap();
        assert!((t.tab.dist - 10.213).abs() < 1e-9, "{t:?}");
        // the gap between them
        let t = tabbed(&leads, &tab, |_| numbers(&[3.504, 1.016, 5.08, 8.38, 10.49, 4.271])).unwrap();
        assert!((t.tab.dist - 10.213).abs() < 1e-9, "{t:?}");
        // no number for it
        assert_eq!(tabbed(&leads, &tab, |_| numbers(&[3.504, 1.016, 5.08, 8.38, 10.49])), None);
    }
}
