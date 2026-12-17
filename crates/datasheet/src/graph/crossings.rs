//! Where the curves cross a column or a row of the picture, and the curves' values on a graph there.

use super::*;

/// Where curves cross the vertical line at page x (points), between page y0 and y1: the centre (page points) of
/// each run of ink in that pixel column. `px_per_pt` is the picture's scale. Straight horizontal lines (the grid,
/// an axis) are left out: their pixels go on at the same height well to both sides. A curve that crosses a grid
/// line keeps the grid's pixels. When the column runs along a black vertical grid line, the column 2 pixels over
/// is used. Crossings inside `skip` (the boxes of the words printed in the plot: "25°C") are left out.
pub fn curve_crossings(img: &crate::PageImage, px_per_pt: f32, x: f32, y0: f32, y1: f32, skip: &[crate::Rect]) -> Vec<f32> {
    crossings(img, px_per_pt, x, y0, y1, skip, false, false, Colour::Any, true).1.iter().map(|r| (r.0 + r.1) / 2.0).collect()
}

/// [`curve_crossings`] that keeps the thin straight lines: for graphs whose curves are thin and flat for long stretches
/// (JCET's hFE curves) and whose minor grid is dotted. The solid grid lines then come back too, at their ticks' values.
pub fn curve_crossings_keep_thin(img: &crate::PageImage, px_per_pt: f32, x: f32, y0: f32, y1: f32, skip: &[crate::Rect]) -> Vec<f32> {
    crossings(img, px_per_pt, x, y0, y1, skip, false, true, Colour::Any, true).1.iter().map(|r| (r.0 + r.1) / 2.0).collect()
}

/// [`curve_crossings`] of one colour only ([`Colour::Near`] for a pale curve).
pub fn curve_crossings_of(img: &crate::PageImage, px_per_pt: f32, x: f32, y0: f32, y1: f32, skip: &[crate::Rect], colour: Colour) -> Vec<f32> {
    crossings(img, px_per_pt, x, y0, y1, skip, false, false, colour, true).1.iter().map(|r| (r.0 + r.1) / 2.0).collect()
}

/// [`curve_crossings`] along the horizontal line at page y, between page x0 and x1: where the curves are at that
/// height (a diode's forward voltage at a current). Straight vertical lines (the grid) are left out the same way.
pub fn curve_crossings_row(img: &crate::PageImage, px_per_pt: f32, y: f32, x0: f32, x1: f32, skip: &[crate::Rect]) -> Vec<f32> {
    crossings(img, px_per_pt, y, x0, x1, skip, true, false, Colour::Any, true).1.iter().map(|r| (r.0 + r.1) / 2.0).collect()
}

/// The scan for all: along a pixel line at `at` (a column, or a row when `row`) from `from` to `to` (page points), of
/// ink of `colour`. With `shift`, the line with the least ink within 1 point is scanned instead (off a black grid line
/// along it). Returns the line scanned and the runs of ink (start and end along the scan), in page points.
#[allow(clippy::too_many_arguments)]
pub(super) fn crossings(img: &crate::PageImage, px_per_pt: f32, at: f32, from: f32, to: f32, skip: &[crate::Rect], row: bool, keep_thin: bool, colour: Colour, shift: bool) -> (f32, Vec<(f32, f32)>) {
    // ink at (position along the scan, position of the scan line)
    let px = |along: i64, line: i64| if row { ink_of(img, along, line, colour) } else { ink_of(img, line, along, colour) };
    let (top, bottom) = ((from.min(to) * px_per_pt).round() as i64, (from.max(to) * px_per_pt).round() as i64);
    // the line with the least ink within 1 point of `at` (off a black grid line running along it), the nearest of equals
    let l0 = (at * px_per_pt).round() as i64;
    let reach = if shift { px_per_pt.round().max(1.0) as i64 } else { 0 };
    let col = (-reach..=reach)
        .map(|d| (d, (top..=bottom).filter(|&a| px(a, l0 + d)).count()))
        .min_by(|a, b| a.1.cmp(&b.1).then(a.0.abs().cmp(&b.0.abs())))
        .map_or(l0, |(d, _)| l0 + d);
    // how far ink goes across the scan from it, both ways (gaps of 2 pixels allowed, where a curve crosses a grey grid
    // line), up to `cap` pixels
    let extent = |a: i64, cap: i64| {
        let reach = |dir: i64| {
            let (mut l, mut gap) = (col, 0);
            while gap <= 2 && (l - col).abs() <= cap {
                l += dir;
                gap = if px(a, l) { 0 } else { gap + 1 };
            }
            (l - col).abs() - gap as i64
        };
        reach(-1) + reach(1)
    };
    // a run of a straight line across the scan (the grid, the frame): thin (0.8 point at most) and going on 15 points
    // or more (also a grid line cut short by the white box behind a label). A curve's flat stretch (the top of an hFE
    // curve) is thicker.
    let (long, short, thin) = ((50.0 * px_per_pt) as i64, (15.0 * px_per_pt) as i64, (0.8 * px_per_pt).ceil() as i64);
    // a black grid line up to 2 points thick (International Rectifier's graphs) goes on 120 points or more, much longer than a
    // curve's flat stretch
    let very_long = (120.0 * px_per_pt) as i64;
    let mut runs: Vec<(i64, i64)> = vec![];
    for a in top..=bottom {
        if !px(a, col) {
            continue;
        }
        match runs.last_mut() {
            Some(r) if r.1 + 1 >= a => r.1 = a,
            _ => runs.push((a, a)),
        }
    }
    let straight = |r: &(i64, i64)| {
        let min_extent = (r.0..=r.1).map(|a| extent(a, long)).min().unwrap_or(0);
        (!keep_thin && r.1 - r.0 < thin && min_extent >= short) || (r.1 - r.0 < (2.0 * px_per_pt) as i64 && extent(r.0 + (r.1 - r.0) / 2, very_long) >= very_long)
    };
    let c = col as f32 / px_per_pt;
    let found = runs
        .iter()
        .filter(|r| !straight(r))
        .map(|r| (r.0 as f32 / px_per_pt, r.1 as f32 / px_per_pt))
        .filter(|&(lo, hi)| {
            let a = (lo + hi) / 2.0;
            let (x, y) = if row { (a, c) } else { (c, a) };
            !skip.iter().any(|w| w.x0 - 1.0 <= x && x <= w.x1 + 1.0 && w.y0 - 1.0 <= y && y <= w.y1 + 1.0)
        })
        .collect();
    (c, found)
}

impl Graph {
    /// The value of the curves on this graph's vertical axis at `xv` (a value of the horizontal axis), from the
    /// page's picture: one value per curve crossing between page y `y0` and `y1` (the plot's top and bottom).
    pub fn curve_values(&self, img: &crate::PageImage, px_per_pt: f32, xv: f64, y0: f32, y1: f32, skip: &[crate::Rect]) -> Vec<f64> {
        let Some(x) = self.x.position(xv) else { return vec![] };
        curve_crossings(img, px_per_pt, x, y0, y1, skip).into_iter().filter_map(|y| self.y.value(y)).collect()
    }

    /// [`Graph::curve_values`] keeping thin straight lines ([`curve_crossings_keep_thin`]).
    pub fn curve_values_keep_thin(&self, img: &crate::PageImage, px_per_pt: f32, xv: f64, y0: f32, y1: f32, skip: &[crate::Rect]) -> Vec<f64> {
        let Some(x) = self.x.position(xv) else { return vec![] };
        curve_crossings_keep_thin(img, px_per_pt, x, y0, y1, skip).into_iter().filter_map(|y| self.y.value(y)).collect()
    }

    /// The values on the horizontal axis where the curves are at `yv` (a value of the vertical axis), between page x
    /// `x0` and `x1`, left to right: a diode's forward voltage at a current.
    pub fn curve_values_at(&self, img: &crate::PageImage, px_per_pt: f32, yv: f64, x0: f32, x1: f32, skip: &[crate::Rect]) -> Vec<f64> {
        let Some(y) = self.y.position(yv) else { return vec![] };
        curve_crossings_row(img, px_per_pt, y, x0, x1, skip).into_iter().filter_map(|x| self.x.value(x)).collect()
    }
}
