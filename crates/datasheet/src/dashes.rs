//! Dashed and dotted curves of a graph found as rows of short strokes (after the vectorisation of dashed lines in
//! Dori & Liu Wenyin's sparse pixel vectorisation: a dashed line is short strokes of one width along one line, their
//! lengths and the gaps between them alike).
//!
//! The ink of the curve's colour, thinned of every line narrower than 6 tenths of the curve's stroke (an opening: a
//! grid's, an arrow's, a label's leader line go), falls into pieces; a piece no longer than 8 points and no wider than
//! the stroke 1.6 times is a dash (a dot when it is about as long as wide). Each end of a dash is linked to the end of
//! another dash facing it within the gap (3.5 points, or 3 strokes) along its line (30 degrees, both dashes), the
//! nearest; links make rows, and a row of 3 dashes at least whose lengths are alike (within 0.4 to 2.5 times their
//! median) is a dashed curve. A row's free end also reaches over a gap to other ink along it (a dashed curve crossing
//! a solid one runs into it: its dash there is part of the solid line's piece).
//!
//! What the rows are for: the gaps between their dashes ([`bridges`]) are where a path along a dashed curve may cross
//! paper (`graph::trace_between`).

use crate::graph::{ink_of, Colour};
use crate::Rect;

/// One dash of a row: its ends `a` and `b` (page points, along its line), its length.
#[derive(Clone, Debug)]
pub struct Dash {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub len: f32,
    /// a dot: about as long as wide (its way comes from its neighbours)
    pub dot: bool,
}

/// A dashed (or dotted) curve: its dashes in order along it, the gaps between them, and the ends reaching on to
/// other ink.
#[derive(Clone, Debug)]
pub struct DashRow {
    pub dashes: Vec<Dash>,
    /// the gaps between neighbouring dashes, and from a free end on to other ink: (from, to), page points
    pub gaps: Vec<((f32, f32), (f32, f32))>,
}

/// The dashed and dotted curves inside `area` (page points) of ink of `colour`, words' rectangles `skip` left out, for
/// curves `stroke` points wide.
pub fn dash_rows(img: &crate::PageImage, k: f32, area: Rect, colour: Colour, skip: &[Rect], stroke: f32) -> Vec<DashRow> {
    let (x0, y0) = (((area.x0 * k).floor() as i64).max(0), ((area.y0 * k).floor() as i64).max(0));
    let (x1, y1) = (((area.x1 * k).ceil() as i64).min(img.width as i64), ((area.y1 * k).ceil() as i64).min(img.height as i64));
    if x1 - x0 < 3 || y1 - y0 < 3 {
        return vec![];
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut ink: Vec<bool> = (0..w * h).map(|i| ink_of(img, x0 + (i % w) as i64, y0 + (i / w) as i64, colour)).collect();
    for s in skip {
        let cl = |v: f32, lo: i64, m: usize| ((v * k).floor() as i64 - lo).clamp(0, m as i64) as usize;
        for y in cl(s.y0, y0, h)..cl(s.y1, y0, h) {
            ink[y * w + cl(s.x0, x0, w)..y * w + cl(s.x1, x0, w)].fill(false);
        }
    }
    // the opening: a square of 2e + 1 pixels, so lines narrower than 6 tenths of the stroke go
    let stroke_px = stroke.max(0.3) * k;
    let e = (((0.6 * stroke_px - 1.0) / 2.0).round() as i64).max(if stroke_px >= 3.0 { 1 } else { 0 });
    let thick = if e > 0 { open(&ink, w, h, e) } else { ink };
    // the pieces (8 neighbours)
    let mut label = vec![u32::MAX; w * h];
    let mut pieces: Vec<Vec<usize>> = vec![];
    for start in 0..w * h {
        if !thick[start] || label[start] != u32::MAX {
            continue;
        }
        let id = pieces.len() as u32;
        let mut stack = vec![start];
        let mut px = vec![];
        label[start] = id;
        while let Some(p) = stack.pop() {
            px.push(p);
            let (x, y) = ((p % w) as i64, (p / w) as i64);
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                    continue;
                }
                let n = ny as usize * w + nx as usize;
                if thick[n] && label[n] == u32::MAX {
                    label[n] = id;
                    stack.push(n);
                }
            }
        }
        pieces.push(px);
    }
    // each piece's line: its middle, its way (the main axis of its pixels), its extent along and across (page points)
    let max_len = 8.0f32.max(4.0 * stroke);
    let mut dashes: Vec<Dash> = vec![];
    let mut big: Vec<bool> = vec![false; pieces.len()];
    let mut dash_of_piece = vec![usize::MAX; pieces.len()];
    for (pi, px) in pieces.iter().enumerate() {
        let pts: Vec<(f32, f32)> = px.iter().map(|&p| ((x0 + (p % w) as i64) as f32 + 0.5, (y0 + (p / w) as i64) as f32 + 0.5)).collect();
        let n = pts.len() as f32;
        let (mx, my) = (pts.iter().map(|p| p.0).sum::<f32>() / n, pts.iter().map(|p| p.1).sum::<f32>() / n);
        let (mut sxx, mut syy, mut sxy) = (0.0f32, 0.0f32, 0.0f32);
        for p in &pts {
            sxx += (p.0 - mx) * (p.0 - mx);
            syy += (p.1 - my) * (p.1 - my);
            sxy += (p.0 - mx) * (p.1 - my);
        }
        let ang = 0.5 * (2.0 * sxy).atan2(sxx - syy);
        let (ux, uy) = (ang.cos(), ang.sin());
        let along = |p: &(f32, f32)| (p.0 - mx) * ux + (p.1 - my) * uy;
        let across = |p: &(f32, f32)| -(p.0 - mx) * uy + (p.1 - my) * ux;
        let (lo, hi) = pts.iter().map(along).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let (clo, chi) = pts.iter().map(across).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let (len, wid) = ((hi - lo + 1.0) / k, (chi - clo + 1.0) / k);
        if len > max_len {
            big[pi] = true;
            continue;
        }
        if wid > 1.6 * stroke.max(0.3) + 1.0 / k || len < 0.5 * stroke {
            continue;
        }
        let end = |t: f32| ((mx + ux * t) / k, (my + uy * t) / k);
        dash_of_piece[pi] = dashes.len();
        dashes.push(Dash { a: end(lo), b: end(hi), len, dot: len < 1.5 * wid });
    }
    if dashes.len() < 3 {
        return vec![];
    }
    // links: each end of a dash to the nearest facing end of another dash in line with both
    let gap_max = 3.5f32.max(3.0 * stroke);
    let ends = |d: &Dash| [d.a, d.b];
    let way = |d: &Dash| {
        let l = (d.b.0 - d.a.0).hypot(d.b.1 - d.a.1).max(1e-6);
        ((d.b.0 - d.a.0) / l, (d.b.1 - d.a.1) / l)
    };
    let cos30 = 30f32.to_radians().cos();
    // (dash, end) -> (dash, end) linked
    let mut link: Vec<[Option<(usize, usize)>; 2]> = vec![[None, None]; dashes.len()];
    let mut cands: Vec<(f32, usize, usize, usize, usize)> = vec![];
    for i in 0..dashes.len() {
        for j in i + 1..dashes.len() {
            let (di, dj) = (&dashes[i], &dashes[j]);
            for (ei, pi) in ends(di).into_iter().enumerate() {
                for (ej, pj) in ends(dj).into_iter().enumerate() {
                    let d = (pj.0 - pi.0).hypot(pj.1 - pi.1);
                    if d > gap_max {
                        continue;
                    }
                    // the way out of each end (from its other end), and the way across the gap
                    let out_i = if ei == 1 { way(di) } else { (-way(di).0, -way(di).1) };
                    let out_j = if ej == 1 { way(dj) } else { (-way(dj).0, -way(dj).1) };
                    let g = if d > 1e-3 { ((pj.0 - pi.0) / d, (pj.1 - pi.1) / d) } else { out_i };
                    let ok_i = di.dot || out_i.0 * g.0 + out_i.1 * g.1 >= cos30;
                    let ok_j = dj.dot || -(out_j.0 * g.0 + out_j.1 * g.1) >= cos30;
                    // the two dashes along one line (not side by side, a dash of a curve beside another)
                    let par = di.dot || dj.dot || (way(di).0 * way(dj).0 + way(di).1 * way(dj).1).abs() >= cos30;
                    if ok_i && ok_j && par {
                        cands.push((d, i, ei, j, ej));
                    }
                }
            }
        }
    }
    cands.sort_by(|a, b| a.0.total_cmp(&b.0));
    for &(_, i, ei, j, ej) in &cands {
        // an end links once; a dash does not link both its ends to one other dash
        if link[i][ei].is_some() || link[j][ej].is_some() || link[i][1 - ei].is_some_and(|l| l.0 == j) {
            continue;
        }
        link[i][ei] = Some((j, ej));
        link[j][ej] = Some((i, ei));
    }
    // rows: walk the links from a dash with a free end (or any, for a closed ring)
    let mut seen = vec![false; dashes.len()];
    let mut rows = vec![];
    let starts: Vec<usize> = (0..dashes.len()).filter(|&i| link[i][0].is_none() || link[i][1].is_none()).chain(0..dashes.len()).collect();
    for s in starts {
        if seen[s] {
            continue;
        }
        let mut order = vec![];
        // go out of the linked end (the free end first)
        let (mut cur, mut exit) = (s, if link[s][0].is_none() { 1 } else { 0 });
        loop {
            seen[cur] = true;
            // the dash with its ends in walking order
            let d = &dashes[cur];
            order.push(if exit == 1 { d.clone() } else { Dash { a: d.b, b: d.a, ..d.clone() } });
            match link[cur][exit] {
                Some((n, ne)) if !seen[n] => {
                    cur = n;
                    exit = 1 - ne;
                }
                _ => break,
            }
        }
        if order.len() < 3 {
            continue;
        }
        let mut lens: Vec<f32> = order.iter().map(|d| d.len).collect();
        lens.sort_by(f32::total_cmp);
        let median = lens[lens.len() / 2];
        // a run of alike dashes: split where one is much longer or shorter (not a dash of this row)
        let mut run: Vec<Dash> = vec![];
        let mut runs = vec![];
        for d in order {
            if d.len < 0.4 * median || d.len > 2.5 * median {
                runs.push(std::mem::take(&mut run));
            } else {
                run.push(d);
            }
        }
        runs.push(run);
        for dashes in runs.into_iter().filter(|r| r.len() >= 3) {
            let mut gaps: Vec<_> = dashes.windows(2).map(|p| (p[0].b, p[1].a)).collect();
            // the free ends reach on along the row to other ink (a solid line it crosses, a dash merged with it)
            let first = (dashes[1].a, dashes[0].b, dashes[0].a);
            let n = dashes.len();
            let last = (dashes[n - 2].b, dashes[n - 1].a, dashes[n - 1].b);
            for (_, from, end) in [first, last] {
                let l = (end.0 - from.0).hypot(end.1 - from.1).max(1e-6);
                let (ux, uy) = ((end.0 - from.0) / l, (end.1 - from.1) / l);
                let hit = (1..=(gap_max / 0.25) as i32).map(|s| (end.0 + ux * s as f32 * 0.25, end.1 + uy * s as f32 * 0.25)).find(|q| {
                    let (px, py) = ((q.0 * k).floor() as i64 - x0, (q.1 * k).floor() as i64 - y0);
                    px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h && {
                        let l = label[py as usize * w + px as usize];
                        l != u32::MAX && (big[l as usize] || dash_of_piece[l as usize] == usize::MAX)
                    }
                });
                if let Some(q) = hit {
                    gaps.push((end, q));
                }
            }
            rows.push(DashRow { dashes, gaps });
        }
    }
    rows
}

/// The opening of a picture of ink by a square of `2e + 1` pixels: the ink a square fits in, grown back by the square.
fn open(ink: &[bool], w: usize, h: usize, e: i64) -> Vec<bool> {
    let sums = |v: &[bool]| {
        let mut s = vec![0u32; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = 0;
            for x in 0..w {
                row += v[y * w + x] as u32;
                s[(y + 1) * (w + 1) + x + 1] = s[y * (w + 1) + x + 1] + row;
            }
        }
        s
    };
    let count = |s: &[u32], x: usize, y: usize| -> (u32, u32) {
        let cl = |v: i64, m: usize| v.clamp(0, m as i64) as usize;
        let (a, b) = (cl(x as i64 - e, w), cl(x as i64 + e + 1, w));
        let (c, d) = (cl(y as i64 - e, h), cl(y as i64 + e + 1, h));
        let at = |x: usize, y: usize| s[y * (w + 1) + x];
        (at(b, d) + at(a, c) - at(a, d) - at(b, c), ((b - a) * (d - c)) as u32)
    };
    let s = sums(ink);
    let side = ((2 * e + 1) * (2 * e + 1)) as u32;
    let eroded: Vec<bool> = (0..w * h).map(|i| ink[i] && count(&s, i % w, i / w).0 == side).collect();
    let s = sums(&eroded);
    (0..w * h).map(|i| count(&s, i % w, i / w).0 > 0).collect()
}

/// The gaps of the rows to cross: (from, to), page points.
pub fn bridges(rows: &[DashRow]) -> Vec<((f32, f32), (f32, f32))> {
    rows.iter().flat_map(|r| r.gaps.iter().copied()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: usize, h: usize) -> crate::PageImage {
        crate::PageImage { width: w, height: h, rgba: vec![255u8; w * h * 4] }
    }

    fn put(img: &mut crate::PageImage, k: f32, x: f32, y: f32) {
        let (px, py) = ((x * k) as usize, (y * k) as usize);
        if px < img.width && py < img.height {
            let i = (py * img.width + px) * 4;
            img.rgba[i..i + 3].copy_from_slice(&[0, 0, 0]);
        }
    }

    /// A line from `a` to `b`, `wide` points thick, dashed `on`/`off` points (off 0: solid).
    fn line(img: &mut crate::PageImage, k: f32, a: (f32, f32), b: (f32, f32), wide: f32, on: f32, off: f32) {
        let l = (b.0 - a.0).hypot(b.1 - a.1);
        let (ux, uy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
        let steps = (l / 0.05) as i32;
        for s in 0..=steps {
            let t = s as f32 * 0.05;
            if off > 0.0 && t % (on + off) >= on {
                continue;
            }
            let n = (wide / 0.1) as i32;
            for j in -n / 2..=n / 2 {
                put(img, k, a.0 + ux * t - uy * j as f32 * 0.1, a.1 + uy * t + ux * j as f32 * 0.1);
            }
        }
    }

    #[test]
    fn a_dashed_line_is_one_row_and_a_solid_line_and_thin_grid_lines_are_none() {
        let k = 2.0;
        let mut img = page(400, 300);
        // a dashed line 1.5 points thick, 3.5 on and 2.5 off, slanted; a solid one below it; thin grid lines across both
        line(&mut img, k, (20.0, 60.0), (180.0, 100.0), 1.5, 3.5, 2.5);
        line(&mut img, k, (20.0, 80.0), (180.0, 120.0), 1.5, 0.0, 0.0);
        for x in [40.0, 80.0, 120.0, 160.0] {
            line(&mut img, k, (x, 20.0), (x, 140.0), 0.5, 0.0, 0.0);
        }
        let rows = dash_rows(&img, k, Rect { x0: 10.0, y0: 10.0, x1: 190.0, y1: 140.0 }, Colour::Any, &[], 1.5);
        assert_eq!(rows.len(), 1, "{rows:?}");
        let r = &rows[0];
        // nearly all the dashes (160 points over 6 a dash: 27), in order along the line, on it
        assert!(r.dashes.len() >= 24, "{} dashes", r.dashes.len());
        let on = |p: (f32, f32)| (p.1 - (60.0 + (p.0 - 20.0) * 0.25)).abs() < 1.0;
        assert!(r.dashes.iter().all(|d| on(d.a) && on(d.b)));
        // the gaps are short, along the line
        assert!(r.gaps.iter().all(|g| (g.1 .0 - g.0 .0).hypot(g.1 .1 - g.0 .1) < 4.0 && on(g.0) && on(g.1)), "{:?}", r.gaps);
    }

    #[test]
    fn a_dashed_line_crossing_a_solid_one_reaches_into_it_from_both_sides() {
        let k = 2.0;
        let mut img = page(400, 300);
        line(&mut img, k, (20.0, 40.0), (180.0, 120.0), 1.5, 3.5, 2.5);
        line(&mut img, k, (20.0, 120.0), (180.0, 40.0), 1.5, 0.0, 0.0);
        let rows = dash_rows(&img, k, Rect { x0: 10.0, y0: 10.0, x1: 190.0, y1: 140.0 }, Colour::Any, &[], 1.5);
        assert_eq!(rows.len(), 2, "{rows:?}");
        // each half's end next to the crossing (100, 80) reaches on to the solid line (or the dash there, one piece
        // with it)
        for r in &rows {
            assert!(r.gaps.iter().any(|g| (g.1 .0 - 100.0).hypot(g.1 .1 - 80.0) < 6.0), "{:?}", r.gaps);
        }
    }

    #[test]
    fn a_dotted_line_is_a_row_of_dots() {
        let k = 4.0;
        let mut img = page(800, 600);
        line(&mut img, k, (20.0, 60.0), (180.0, 60.0), 1.0, 1.0, 1.5);
        let rows = dash_rows(&img, k, Rect { x0: 10.0, y0: 10.0, x1: 190.0, y1: 140.0 }, Colour::Any, &[], 1.0);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].dashes.len() > 50 && rows[0].dashes.iter().all(|d| d.dot));
    }
}
