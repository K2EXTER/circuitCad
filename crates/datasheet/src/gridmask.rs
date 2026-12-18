//! A plot's grid taken out of its picture before its curves are read: the grid lines and the frame painted white, but
//! not where a curve is on them. The grid's lines are the straight lines where the axes' tick labels put them
//! ([`grid_places`]); without the axes, those dark over 6 tenths of the plot and along both its ends (a flat curve is
//! dark over most of it too, but starts rising or falling at one end).
//!
//! A grid line's band (its pixels and one more either side, for the grey of its edges) is kept along a stretch where
//! ink lies just outside it (within 3 pixels of its edge, not on another grid line's band), or the band holds more ink
//! across than the line's own thickness and a pixel, within `reach` pixels along the line: a curve crossing it, or
//! running on it. `reach` is how far a curve crossing at a slant of 1 in 6 is hidden
//! inside the band (half of it, from each side), at least 2 pixels: so a curve is not cut where it crosses, and a
//! crossing leaves the grid only that much either side.

use crate::graph::{self, Colour};
use crate::Rect;

/// Where a plot's grid lines are to be (page x of the vertical ones, page y of the across ones), from its axes read off
/// the tick labels ([`crate::axes::read`]): each label's value at the place a straight line (least squares, in the
/// value's log on a log axis) puts it, and between them the finest of the usual minor grids that the lines found
/// bear out (7 tenths of its places have a line): halves, quarters, fifths or tenths of a step on a linear axis; 2 and
/// 5, or 2 to 9, of each decade on a log one. The places are moved by how far the lines found sit from them (the
/// middle of a label is not always on its line).
#[derive(Clone, Debug, Default)]
pub struct GridPlaces {
    pub xs: Vec<f32>,
    pub ys: Vec<f32>,
}

/// [`GridPlaces`] of the plot in `frame` from its axes, the lines found in the picture to bear out a minor grid.
pub fn grid_places(img: &crate::PageImage, k: f32, frame: Rect, axes: &crate::axes::ReadAxes) -> GridPlaces {
    let b = Rect { x0: frame.x0 - 1.5, y0: frame.y0 - 1.5, x1: frame.x1 + 1.5, y1: frame.y1 + 1.5 };
    let found = |vertical: bool| graph::grid_lines_filled(img, k, b, vertical, 0.3).into_iter().map(|l| l.0).collect::<Vec<f32>>();
    GridPlaces { xs: axis_places(&axes.x, &found(true), (frame.x0, frame.x1)), ys: axis_places(&axes.y, &found(false), (frame.y0, frame.y1)) }
}

fn axis_places(axis: &crate::axes::ReadAxis, found: &[f32], (lo, hi): (f32, f32)) -> Vec<f32> {
    let unit = |v: f64| if axis.log { (v > 0.0).then(|| v.log10()) } else { Some(v) };
    let mut pts: Vec<(f64, f64)> = axis.ticks.iter().filter_map(|(at, t)| Some((unit(graph::tick_value(t)?)?, *at as f64))).collect();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    pts.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9);
    if pts.len() < 2 {
        return vec![];
    }
    // place = a + b·unit
    let n = pts.len() as f64;
    let (mu, mp) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n);
    let var = pts.iter().map(|p| (p.0 - mu).powi(2)).sum::<f64>();
    if var <= 0.0 {
        return vec![];
    }
    let slope = pts.iter().map(|p| (p.0 - mu) * (p.1 - mp)).sum::<f64>() / var;
    let at = |u: f64| (mp + slope * (u - mu)) as f32;
    let inside = |p: f32| p >= lo - 2.0 && p <= hi + 2.0;
    // the units of each choice of grid, finest first
    let mut gaps: Vec<f64> = pts.windows(2).map(|w| w[1].0 - w[0].0).collect();
    gaps.sort_by(f64::total_cmp);
    let step = gaps[gaps.len() / 2];
    // (from where the ends of the frame are, a step past each)
    let (u_lo, u_hi) = {
        let (a, b) = (mu + (lo as f64 - mp) / slope, mu + (hi as f64 - mp) / slope);
        (a.min(b) - step, a.max(b) + step)
    };
    let choices: Vec<Vec<f64>> = if axis.log {
        let decades: Vec<f64> = ((u_lo.floor() as i32)..=(u_hi.ceil() as i32)).map(f64::from).collect();
        [&[1.0][..], &[1.0, 2.0, 5.0], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]]
            .iter()
            .rev()
            .map(|js| decades.iter().flat_map(|d| js.iter().map(move |j| d + f64::log10(*j))).collect())
            .collect()
    } else {
        let first = pts[0].0;
        [10.0, 5.0, 4.0, 2.0, 1.0]
            .iter()
            .map(|m| {
                let s = step / m;
                let (i0, i1) = (((u_lo - first) / s).floor() as i64, ((u_hi - first) / s).ceil() as i64);
                (i0..=i1).map(|i| first + i as f64 * s).collect()
            })
            .collect()
    };
    let place_all = |us: &[f64]| -> Vec<f32> {
        let mut p: Vec<f32> = us.iter().map(|&u| at(u)).filter(|&p| inside(p)).collect();
        p.sort_by(f32::total_cmp);
        p
    };
    // (a line is at a place within 15 % of the narrowest gap between places, 0.4 to 1.5 points)
    let tol_of = |places: &[f32]| (0.15 * places.windows(2).map(|w| w[1] - w[0]).fold(f32::MAX, f32::min)).clamp(0.4, 1.5);
    let coarsest = place_all(&choices[choices.len() - 1]);
    let mut chosen = coarsest.clone();
    for us in &choices {
        let places = place_all(us);
        if places.len() < 2 {
            continue;
        }
        let tol = tol_of(&places);
        let hit = places.iter().filter(|&&p| found.iter().any(|&f| (f - p).abs() <= tol)).count();
        if hit as f32 >= 0.7 * places.len() as f32 {
            chosen = places;
            break;
        }
    }
    // moved by the middle offset of the lines found near the places
    let tol = tol_of(&chosen);
    let mut offs: Vec<f32> = found.iter().filter_map(|&f| chosen.iter().map(|&p| f - p).min_by(|a, b| a.abs().total_cmp(&b.abs())).filter(|d| d.abs() <= 3.0 * tol)).collect();
    offs.sort_by(f32::total_cmp);
    let off = offs.get(offs.len() / 2).copied().unwrap_or(0.0);
    chosen.into_iter().map(|p| p + off).collect()
}

/// The grid's lines in a frame: (vertical, first pixel, last pixel) of each band, the frame's own edges among them.
/// With `places` ([`grid_places`]), a line is the grid's where it is to be (dark over 3 tenths of the plot: a legend
/// may hide much of it) or at the frame's edge; without, where it is dark over 6 tenths of the plot and along both its
/// ends.
pub fn grid_bands(img: &crate::PageImage, k: f32, frame: Rect, places: Option<&GridPlaces>) -> Vec<(bool, i64, i64)> {
    let mut bands = vec![];
    // a little outside the frame, for its own edges
    let b = Rect { x0: frame.x0 - 1.5, y0: frame.y0 - 1.5, x1: frame.x1 + 1.5, y1: frame.y1 + 1.5 };
    let ink = |x: i64, y: i64| graph::ink_of(img, x, y, Colour::Any);
    for vertical in [true, false] {
        let lines = graph::grid_lines_filled(img, k, b, vertical, if places.is_some() { 0.3 } else { 0.6 });
        for (c, t) in lines {
            let ok = match places {
                Some(g) => {
                    let (want, (e0, e1)) = if vertical { (&g.xs, (frame.x0, frame.x1)) } else { (&g.ys, (frame.y0, frame.y1)) };
                    let edge = (c - e0).abs() <= 2.0 || (c - e1).abs() <= 2.0;
                    let mut gaps: Vec<f32> = want.windows(2).map(|w| w[1] - w[0]).collect();
                    gaps.sort_by(f32::total_cmp);
                    let tol = gaps.first().map_or(1.0, |g| (0.15 * g).clamp(0.4, 1.5));
                    edge || want.iter().any(|w| (w - c).abs() <= tol + t / 2.0)
                }
                None => {
                    // a grid line reaches both sides of the frame (a flat curve, dark over most of the plot too, starts
                    // rising or falling at one end; other curves crossing there are dark at a few places only): dark
                    // over 7 tenths of the 3 % of the plot at each end (just inside the frame: its own edges are dark
                    // all along)
                    let (a0, a1) = if vertical { (frame.y0 + 2.0, frame.y1 - 2.0) } else { (frame.x0 + 2.0, frame.x1 - 2.0) };
                    let end = |from: f32, to: f32| {
                        let (p0, p1) = ((from.min(to) * k) as i64, (from.max(to) * k) as i64);
                        let across = ((c - t / 2.0) * k).floor() as i64..=((c + t / 2.0) * k).ceil() as i64;
                        let dark = (p0..=p1).filter(|&s| across.clone().any(|q| if vertical { ink(q, s) } else { ink(s, q) })).count();
                        dark as f32 >= 0.7 * (p1 - p0 + 1) as f32
                    };
                    let span = 0.03 * (a1 - a0);
                    end(a0, a0 + span) && end(a1 - span, a1)
                }
            };
            if !ok {
                continue;
            }
            let first = ((c - t / 2.0) * k).round() as i64 - 1;
            let last = first + (t * k).round().max(1.0) as i64 + 1;
            bands.push((vertical, first, last, t));
        }
    }
    // a band much thicker than the grid's lines (4 times their middle, 3 points at least) is a bundle of curves
    // running along a grid line (LM139's 62 channels lying flat across the plot, 32 points of red): not the grid's
    let mut widths: Vec<f32> = bands.iter().map(|b| b.3).collect();
    widths.sort_by(f32::total_cmp);
    let most = widths.get(widths.len() / 2).map_or(f32::MAX, |&m| (4.0 * m).max(3.0));
    bands.into_iter().filter(|b| b.3 <= most).map(|(v, a, b, _)| (v, a, b)).collect()
}

/// The picture with the grid of the plot in `frame` painted white, but where a curve of `colour` is on it.
pub fn without_grid(img: &crate::PageImage, k: f32, frame: Rect, colour: Colour, places: Option<&GridPlaces>) -> crate::PageImage {
    let bands = grid_bands(img, k, frame, places);
    let mut out = crate::PageImage { width: img.width, height: img.height, rgba: img.rgba.clone() };
    let (fx0, fy0, fx1, fy1) = (((frame.x0 - 1.5) * k) as i64, ((frame.y0 - 1.5) * k) as i64, ((frame.x1 + 1.5) * k) as i64, ((frame.y1 + 1.5) * k) as i64);
    // (one more pixel either side: the grey edge of a line across)
    let on_band = |x: i64, y: i64| bands.iter().any(|&(v, a, b)| if v { a - 1 <= x && x <= b + 1 } else { a - 1 <= y && y <= b + 1 });
    // ink that is not grid: of the colour, off every band
    let curve_ink = |x: i64, y: i64| graph::ink_of(img, x, y, colour) && !on_band(x, y);
    for &(vertical, first, last) in &bands {
        let width = last - first + 1;
        let reach = ((width as f32 * 3.0).ceil() as i64).max(2);
        let (along0, along1) = if vertical { (fy0, fy1) } else { (fx0, fx1) };
        // at each place along the line: ink just outside the band on either side, or more ink across the band than
        // the line's own (a curve lying on it, thicker than it)
        let own = width - 2;
        let outside: Vec<bool> = (along0..=along1)
            .map(|s| {
                let beside = (1..=3).any(|d| {
                    let (p, q) = (first - d, last + d);
                    if vertical { curve_ink(p, s) || curve_ink(q, s) } else { curve_ink(s, p) || curve_ink(s, q) }
                });
                // (where a line across crosses it, all the band is ink)
                let crossed = bands.iter().any(|&(v, a, b)| v != vertical && a - 1 <= s && s <= b + 1);
                let across = (first..=last).filter(|&c| if vertical { graph::ink_of(img, c, s, colour) } else { graph::ink_of(img, s, c, colour) }).count() as i64;
                beside || (!crossed && across > own + 1)
            })
            .collect();
        let n = outside.len() as i64;
        // the places within reach of such ink
        let mut keep = vec![false; outside.len()];
        for (i, _) in outside.iter().enumerate().filter(|(_, o)| **o) {
            let i = i as i64;
            for j in (i - reach).max(0)..=(i + reach).min(n - 1) {
                keep[j as usize] = true;
            }
        }
        for (i, s) in (along0..=along1).enumerate() {
            if keep[i] {
                continue;
            }
            for c in first..=last {
                let (x, y) = if vertical { (c, s) } else { (s, c) };
                if x < 0 || y < 0 || x as usize >= img.width || y as usize >= img.height {
                    continue;
                }
                let at = (y as usize * img.width + x as usize) * 4;
                out.rgba[at..at + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testpic::{dot, page};

    #[test]
    fn the_axes_place_the_grid_and_its_minor_lines_where_the_lines_found_bear_them_out() {
        let axis = |log: bool, ticks: &[(f32, &str)]| crate::axes::ReadAxis { ticks: ticks.iter().map(|&(a, t)| (a, t.to_string())).collect(), log, prefix: 1.0 };
        // linear, 0 1 2 at 100 200 300 (labels 0.5 points off their lines), lines found at halves and a flat curve at 230
        let x = axis(false, &[(100.5, "0"), (200.5, "1"), (300.5, "2")]);
        let p = axis_places(&x, &[100.0, 150.0, 200.0, 230.0, 250.0, 300.0], (100.0, 300.0));
        assert_eq!(p.len(), 5, "{p:?}");
        assert!(p.iter().zip([100.0, 150.0, 200.0, 250.0, 300.0]).all(|(a, b)| (a - b).abs() < 0.1), "{p:?}");
        // without the halves found: the labelled lines only
        let p = axis_places(&x, &[100.0, 200.0, 230.0, 300.0], (100.0, 300.0));
        assert_eq!(p.len(), 3, "{p:?}");
        // log, 0.01 0.1 1 at 500 400 300 (down the page), the minor lines 2 to 9 found
        let y = axis(true, &[(500.0, "0.01"), (400.0, "0.1"), (300.0, "1")]);
        let found: Vec<f32> = (-2..0).flat_map(|d| (1..10).map(move |j| 500.0 - 100.0 * ((d as f32 + 2.0) + (j as f32).log10()))).chain([300.0]).collect();
        let p = axis_places(&y, &found, (300.0, 500.0));
        assert_eq!(p.len(), 19, "{p:?}");
        assert!(p.iter().any(|v| (v - (500.0 - 100.0 * 2f32.log10())).abs() < 0.1));
    }

    #[test]
    fn the_grid_goes_and_a_curve_across_it_and_one_on_it_stay_whole() {
        // k = 1: a frame 20..180 x 20..140, grid lines every 40 (2 px), a slanted curve (3 px) across them, a level
        // curve (4 px) lying on the grid line at y = 100 for half the plot (all along it, it would be a thick grid
        // line: nothing tells them apart)
        let mut img = page(200, 160);
        for y in 20..=140 {
            for x in 20..=180 {
                let grid = (x - 20) % 40 < 2 || (y - 20) % 40 < 2 || x == 180 || y == 140;
                if grid {
                    dot(&mut img, x, y);
                }
            }
        }
        for x in 25..175usize {
            let y = 130.0 - (x as f32 - 25.0) * 0.6;
            for j in -1..=1 {
                dot(&mut img, x, (y + j as f32) as usize);
            }
        }
        for x in 30..120 {
            for y in 99..=102 {
                dot(&mut img, x, y);
            }
        }
        let frame = Rect { x0: 20.0, y0: 20.0, x1: 180.0, y1: 140.0 };
        let clean = without_grid(&img, 1.0, frame, Colour::Any, None);
        let black = |x: usize, y: usize| clean.rgba[(y * clean.width + x) * 4] < 128;
        // grid away from the curves is gone
        // (the grid stays within `reach` of a crossing: 12 pixels here, past x = 147 where the slanted curve leaves the
        // line at y = 60)
        assert!(!black(60, 30) && !black(170, 60) && !black(100, 21));
        // the slanted curve is whole: every column has its ink
        for x in 25..175usize {
            let y = (130.0 - (x as f32 - 25.0) * 0.6) as usize;
            assert!((y - 1..=y + 1).any(|y| black(x, y)), "slanted curve cut at x = {x}");
        }
        // the level curve on the grid line is whole
        for x in 30..120 {
            assert!(black(x, 100) || black(x, 101), "level curve cut at x = {x}");
        }
    }

    #[test]
    fn a_bundle_of_flat_curves_on_a_grid_lines_place_is_no_grid_line() {
        // k = 1: grid lines every 40 (2 px), and across all the plot a bundle of level curves 30 px tall about the
        // grid line's place at y = 100 (LM139's 62 channels): the grid's places tell it to be one, its width not
        let mut img = page(200, 160);
        for y in 20..=140 {
            for x in 20..=180 {
                if (x - 20) % 40 < 2 || (y - 20) % 40 < 2 || x == 180 || y == 140 || (86..116).contains(&y) {
                    dot(&mut img, x, y);
                }
            }
        }
        let frame = Rect { x0: 20.0, y0: 20.0, x1: 180.0, y1: 140.0 };
        let places = GridPlaces { xs: (0..5).map(|i| 20.0 + 40.0 * i as f32).collect(), ys: (0..4).map(|i| 20.0 + 40.0 * i as f32).collect() };
        let bands = grid_bands(&img, 1.0, frame, Some(&places));
        assert!(bands.iter().all(|&(v, a, b)| v || b - a < 10), "{bands:?}");
        let clean = without_grid(&img, 1.0, frame, Colour::Any, Some(&places));
        let black = |x: usize, y: usize| clean.rgba[(y * clean.width + x) * 4] < 128;
        assert!((30..170).all(|x| black(x, 95) && black(x, 108)), "the bundle was taken out");
        // the thin grid lines still go
        assert!(!black(100, 61));
    }
}
