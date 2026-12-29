//! A land pattern from the pads as they are drawn (候補 Q3): the figure gives how many pads there are and how they stand, the
//! numbers printed beside it give the sizes, and one scale has to turn the first into the second. So it does not matter how a
//! maker writes a count or which side its numbers stand on (onsemi's "SOLDERING FOOTPRINT*" with millimetres over inches,
//! International Rectifier's "Recommended Footprint"); a drawing that is not to scale, or whose numbers were not read, gives
//! nothing.
//!
//! The values are always the printed numbers, never a length measured off the figure: where the two disagree the figure is the
//! one that is wrong.

use crate::land::LandPattern;
use crate::text::{Rect, Stroke, Word, normalize};

/// How far from the page's heading the figure is looked for (points).
const REACH: f32 = 300.0;
/// How far a printed size may be from the drawn one, in parts of it.
const FIT: f64 = 0.03;
/// How far the scale along the rows may be from the one across them: a figure stretched one way as it was placed on its page
/// (IRLML6344's, 5 %).
const STRETCH: f64 = 0.08;

/// The upright rectangles drawn on a page inside `area`: filled ones, closed ones, and ones made of four lines.
fn rectangles(strokes: &[Stroke], boxes: &[Rect], area: Rect) -> Vec<Rect> {
    let inside = |p: &(f32, f32)| p.0 >= area.x0 && p.0 <= area.x1 && p.1 >= area.y0 && p.1 <= area.y1;
    // (from, to, at): the lines across and the lines down
    let (mut across, mut down): (Vec<[f32; 3]>, Vec<[f32; 3]>) = (vec![], vec![]);
    let paths = strokes.iter().filter(|s| !s.dashed).map(|s| &s.points[..]);
    for p in paths {
        for w in p.windows(2).filter(|w| inside(&w[0]) && inside(&w[1])) {
            let ((ax, ay), (bx, by)) = (w[0], w[1]);
            if (ay - by).abs() < 0.3 && (ax - bx).abs() > 2.5 {
                across.push([ax.min(bx), ax.max(bx), (ay + by) / 2.0]);
            } else if (ax - bx).abs() < 0.3 && (ay - by).abs() > 2.5 {
                down.push([ay.min(by), ay.max(by), (ax + bx) / 2.0]);
            }
        }
    }
    let near = |a: f32, b: f32| (a - b).abs() < 0.8;
    let mut out: Vec<Rect> = vec![];
    let known = |out: &[Rect], r: &Rect| out.iter().any(|o| near(o.x0, r.x0) && near(o.x1, r.x1) && near(o.y0, r.y0) && near(o.y1, r.y1));
    for b in boxes.iter().filter(|b| inside(&(b.x0, b.y0)) && inside(&(b.x1, b.y1))) {
        if !known(&out, b) {
            out.push(*b);
        }
    }
    for (i, t) in across.iter().enumerate() {
        for b in across[i + 1..].iter().filter(|b| near(t[0], b[0]) && near(t[1], b[1])) {
            let (y0, y1) = (t[2].min(b[2]), t[2].max(b[2]));
            if !(2.5..150.0).contains(&(y1 - y0)) {
                continue;
            }
            let side = |x: f32| down.iter().any(|d| near(d[2], x) && near(d[0], y0) && near(d[1], y1));
            if side(t[0]) && side(t[1]) {
                let r = Rect { x0: t[0], y0, x1: t[1], y1 };
                if !known(&out, &r) {
                    out.push(r);
                }
            }
        }
    }
    out
}

/// How a group of equal pads stands, in points: the pad's length (across the rows) and width (along them), the pitch, the
/// distance between the rows' centres.
#[derive(Clone, Copy, Debug)]
struct Layout {
    pins: usize,
    len: f64,
    width: f64,
    pitch: f64,
    row: f64,
    /// Pads in the fuller row.
    in_row: usize,
}

/// Two rows of pads one above the other: as many in each and facing one another, or two and one between them (SOT-23).
fn two_rows(pads: &[Rect]) -> Option<Layout> {
    let mid = |r: &Rect| (((r.x0 + r.x1) / 2.0) as f64, ((r.y0 + r.y1) / 2.0) as f64);
    let mut c: Vec<(f64, f64)> = pads.iter().map(mid).collect();
    c.sort_by(|a, b| a.1.total_cmp(&b.1));
    let cut = (1..c.len()).max_by(|&a, &b| (c[a].1 - c[a - 1].1).total_cmp(&(c[b].1 - c[b - 1].1)))?;
    let (top, bottom) = c.split_at(cut);
    let level = |r: &[(f64, f64)]| r[r.len() - 1].1 - r[0].1 < 1.5;
    if !level(top) || !level(bottom) {
        return None;
    }
    let xs = |r: &[(f64, f64)]| {
        let mut x: Vec<f64> = r.iter().map(|v| v.0).collect();
        x.sort_by(f64::total_cmp);
        x
    };
    let (a, b) = (xs(top), xs(bottom));
    let pitch = match (a.len(), b.len()) {
        (n, m) if n == m && n >= 2 => {
            let p = (a[n - 1] - a[0]) / (n - 1) as f64;
            let even = a.windows(2).all(|w| (w[1] - w[0] - p).abs() < 1.0) && a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1.5);
            even.then_some(p)?
        }
        (2, 1) | (1, 2) => {
            let (two, one) = if a.len() == 2 { (&a, b[0]) } else { (&b, a[0]) };
            ((two[0] + two[1]) / 2.0 - one).abs().lt(&1.5).then_some((two[1] - two[0]) / 2.0)?
        }
        _ => return None,
    };
    let p = &pads[0];
    Some(Layout { pins: pads.len(), len: (p.y1 - p.y0) as f64, width: (p.x1 - p.x0) as f64, pitch, row: (bottom[0].1 - top[0].1).abs(), in_row: a.len().max(b.len()) })
}

/// The two rows of a group whichever way they run; of four pads in a square, the way the pads are long across the rows.
fn layout(pads: &[Rect]) -> Option<Layout> {
    let turned: Vec<Rect> = pads.iter().map(|r| Rect { x0: r.y0, y0: r.x0, x1: r.y1, y1: r.x1 }).collect();
    match (two_rows(pads), two_rows(&turned)) {
        (Some(a), Some(b)) => Some(if a.len >= a.width { a } else { b }),
        (a, b) => a.or(b),
    }
}

/// The sizes printed: "7.0", "2.742", and the millimetres of "0.024(0.61)".
fn printed(words: &[Word], area: Rect) -> Vec<f64> {
    let mut out = vec![];
    for w in words.iter().filter(|w| w.rect.x1 > area.x0 && w.rect.x0 < area.x1 && w.rect.y1 > area.y0 && w.rect.y0 < area.y1) {
        for t in w.text.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
            if let Ok(v) = t.parse::<f64>()
                && v > 0.0
                && v < 60.0
            {
                out.push(v);
            }
        }
    }
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// The layout in the printed sizes: (length, width, pitch, row) in mm, and the scales (mm per point) across the rows and along
/// them.
fn sized(l: &Layout, sizes: &[f64]) -> Option<([f64; 4], (f64, f64))> {
    // the printed size nearest a drawn length at a scale, and how far off it is
    let at = |drawn: f64, s: f64| sizes.iter().map(|v| (*v, (v / (drawn * s) - 1.0).abs())).filter(|v| v.1 < FIT).min_by(|a, b| a.1.total_cmp(&b.1));
    let least = |v: Vec<Option<(f64, f64)>>| v.into_iter().flatten().min_by(|a, b| a.1.total_cmp(&b.1));
    // the pitch, or the span of several pitches
    let n = (l.in_row - 1).max(1) as f64;
    let steps: [f64; 2] = if l.pins == 3 { [1.0, 2.0] } else { [1.0, n] };
    let mut found: Vec<([f64; 4], (f64, f64), f64)> = vec![];
    // (each printed size could be the pad's length: that fixes the scale, and the others have to be there too)
    for len in sizes {
        let s = len / l.len;
        // between the rows' centres, their inner ends or their outer ones
        let Some(row) = least(vec![at(l.row, s), at(l.row - l.len, s).map(|v| (v.0 + len, v.1)), at(l.row + l.len, s).map(|v| (v.0 - len, v.1))]) else { continue };
        for width in sizes {
            let t = width / l.width;
            if (t / s - 1.0).abs() > STRETCH {
                continue;
            }
            // (printed both as the pitch and as the span before another number that happens to be as near; else the pitch, else the span)
            let both = sizes.iter().map(|v| (*v, (v / (l.pitch * t) - 1.0).abs())).find(|v| v.1 < FIT && steps[1] > 1.0 && sizes.iter().any(|o| (o / (v.0 * steps[1]) - 1.0).abs() < 0.002));
            let Some(pitch) = both.or_else(|| steps.iter().find_map(|k| at(l.pitch * k, t).map(|v| (v.0 / k, v.1)))) else { continue };
            found.push(([*len, *width, pitch.0, row.0], (s, t), row.1 + pitch.1 + (t / s - 1.0).abs()));
        }
    }
    // millimetres over inches: the same size is printed in both, and the inches are not taken even where only they seem to fit
    let inches = |v: f64| sizes.iter().any(|o| (o / v / 25.4 - 1.0).abs() < 0.03);
    let best = found.iter().filter(|f| !(inches(f.0[0]) && inches(f.0[1]))).min_by(|a, b| a.2.total_cmp(&b.2))?;
    // inches alone
    let k = if best.0[2] < 0.25 { 25.4 } else { 1.0 };
    Some((best.0.map(|v| v * k), best.1))
}

/// The land pattern drawn near a heading of the page (`headings`: where "Recommended Footprint" and its like stand).
pub fn drawn_land(page: usize, words: &[Word], strokes: &[Stroke], boxes: &[Rect], headings: &[Rect], page_height: f32) -> Option<LandPattern> {
    for h in headings {
        let area = Rect { x0: h.x0 - 120.0, y0: h.y0 - REACH, x1: h.x1 + 120.0, y1: h.y1 + REACH };
        let rects = rectangles(strokes, boxes, area);
        // the groups of equal rectangles
        let same = |a: &Rect, b: &Rect| (a.x1 - a.x0 - b.x1 + b.x0).abs() < 0.8 && (a.y1 - a.y0 - b.y1 + b.y0).abs() < 0.8;
        let mut groups: Vec<Vec<Rect>> = vec![];
        for r in &rects {
            match groups.iter_mut().find(|g| same(&g[0], r)) {
                Some(g) => g.push(*r),
                None => groups.push(vec![*r]),
            }
        }
        let mut found: Vec<(LandPattern, f32)> = vec![];
        for g in groups.iter().filter(|g| (3..=200).contains(&g.len())) {
            let Some(l) = layout(g) else { continue };
            let ends = |f: fn(f32, f32) -> f32, v: &dyn Fn(&Rect) -> f32| g.iter().map(v).fold(v(&g[0]), f);
            let all = Rect { x0: ends(f32::min, &|r| r.x0), y0: ends(f32::min, &|r| r.y0), x1: ends(f32::max, &|r| r.x1), y1: ends(f32::max, &|r| r.y1) };
            let sizes = printed(words, Rect { x0: all.x0 - 70.0, y0: all.y0 - 55.0, x1: all.x1 + 70.0, y1: all.y1 + 55.0 });
            let Some(([pad_l, pad_w, pitch, row], scale)) = sized(&l, &sizes) else { continue };
            if pad_w >= pitch * if l.pins == 3 { 2.0 } else { 1.0 } || pad_l >= row {
                continue;
            }
            // the exposed pad: a rectangle in the middle whose sides are printed too
            let (cx, cy) = ((all.x0 + all.x1) / 2.0, (all.y0 + all.y1) / 2.0);
            let upright = (l.len - (g[0].y1 - g[0].y0) as f64).abs() < 0.01;
            let ep = rects.iter().filter(|r| !same(r, &g[0]) && ((r.x0 + r.x1) / 2.0 - cx).abs() < 2.0 && ((r.y0 + r.y1) / 2.0 - cy).abs() < 2.0).find_map(|r| {
                let near = |d: f32, s: f64| sizes.iter().copied().find(|v| (v / (d as f64 * s) - 1.0).abs() < FIT);
                let (w, h) = (r.x1 - r.x0, r.y1 - r.y0);
                let (across, along) = if upright { (h, w) } else { (w, h) };
                let (across, along) = (near(across, scale.0)?, near(along, scale.1)?);
                (across < row - pad_l).then_some((across, along))
            });
            let family = words
                .iter()
                .filter(|w| w.rect.y1 < page_height * 0.25)
                .flat_map(|w| normalize(&w.text).replace('−', "-").split(['(', ')', ',']).map(str::to_string).collect::<Vec<_>>())
                .find_map(|t| crate::draft::package_of(&t).map(|p| p.0));
            let far = ((h.x0 + h.x1) / 2.0 - cx).hypot(h.y0 - cy);
            found.push((LandPattern { page, family, pins: l.pins as u32, pad_l, pad_w, pitch: Some(pitch), row: Some(row), quad: false, ep, ep_pin: ep.map(|_| (l.pins + 1).to_string()) }, far));
        }
        if let Some((l, _)) = found.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)) {
            return Some(l);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four_lines(r: [f32; 4]) -> Vec<Stroke> {
        let [x, y, w, h] = r;
        let line = |a: (f32, f32), b: (f32, f32)| Stroke { points: vec![a, b], width: 0.5, dashed: false };
        vec![line((x, y), (x + w, y)), line((x, y + h), (x + w, y + h)), line((x, y), (x, y + h)), line((x + w, y), (x + w, y + h))]
    }

    fn at(t: &str, x: f32, y: f32) -> Word {
        Word::for_test(t, x, y, x + 5.0 * t.chars().count() as f32, y + 8.0)
    }

    #[test]
    fn pads_to_scale_with_their_sizes_beside_them() {
        // onsemi's SOIC-8: 10 points a millimetre; outer 7.0, inner 4.0, pads 1.52 x 0.6, pitch 1.27, inches under each
        let mut strokes = vec![];
        for k in 0..4 {
            for y in [100.0, 154.8] {
                strokes.extend(four_lines([200.0 + 12.7 * k as f32, y, 6.0, 15.2]));
            }
        }
        let mut words = vec![at("SOIC−8", 200.0, 20.0)];
        for (mm, inch, x, y) in [("7.0", "0.275", 160.0, 130.0), ("4.0", "0.155", 260.0, 130.0), ("1.52", "0.060", 260.0, 100.0), ("0.6", "0.024", 180.0, 180.0), ("1.270", "0.050", 250.0, 180.0)] {
            words.extend([at(mm, x, y), at(inch, x, y + 9.0)]);
        }
        let heading = [Rect { x0: 190.0, y0: 80.0, x1: 280.0, y1: 88.0 }];
        let l = drawn_land(0, &words, &strokes, &[], &heading, 800.0).unwrap();
        assert_eq!((l.family, l.pins, l.pad_l, l.pad_w, l.pitch, l.ep), (Some("soic"), 8, 1.52, 0.6, Some(1.27), None));
        assert!((l.row.unwrap() - 5.5).abs() < 0.03, "{l:?}");
        // a figure not to scale: the pitch printed is another
        words.retain(|w| w.text != "1.270" && w.text != "0.050");
        words.push(at("1.60", 250.0, 180.0));
        assert_eq!(drawn_land(0, &words, &strokes, &[], &heading, 800.0), None);
    }

    #[test]
    fn a_sot23_and_an_exposed_pad() {
        // two pads and one over the middle: 0.802 x 0.972, 1.900 between the two, 2.742 over all
        let mut strokes = vec![];
        for (x, y) in [(200.0, 100.0), (190.5, 117.7), (209.5, 117.7)] {
            strokes.extend(four_lines([x, y, 8.02, 9.72]));
        }
        let words = [at("0.972", 150.0, 95.0), at("0.802", 150.0, 120.0), at("0.950", 230.0, 108.0), at("1.900", 200.0, 135.0), at("2.742", 240.0, 112.0)];
        let heading = [Rect { x0: 190.0, y0: 80.0, x1: 280.0, y1: 88.0 }];
        let l = drawn_land(0, &words, &strokes, &[], &heading, 800.0).unwrap();
        assert_eq!((l.pins, l.pad_l, l.pad_w, l.pitch), (3, 0.972, 0.802, Some(0.95)));
        assert!((l.row.unwrap() - 1.77).abs() < 0.001, "{l:?}");
        assert!(!l.dual());
        // two rows of three and a pad between them
        let mut strokes = four_lines([199.0, 111.0, 16.0, 10.0]);
        for k in 0..3 {
            for y in [98.0, 126.0] {
                strokes.extend(four_lines([200.0 + 5.5 * k as f32, y, 3.0, 8.0]));
            }
        }
        let words = [at("0.80", 150.0, 95.0), at("0.30", 150.0, 120.0), at("0.55", 230.0, 108.0), at("3.60", 200.0, 145.0), at("1.60", 240.0, 112.0), at("1.00", 240.0, 125.0)];
        let l = drawn_land(0, &words, &strokes, &[], &heading, 800.0).unwrap();
        assert_eq!((l.pins, l.pitch, l.ep, l.ep_pin.as_deref()), (6, Some(0.55), Some((1.0, 1.6)), Some("7")), "{l:?}");
    }

    /// The sheets at hand (`microohm-meter/`, not in the repository), against the numbers printed in their figures.
    #[test]
    #[ignore]
    fn footprints_drawn_to_scale() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter");
        // (file, page, pins, length, width, pitch, row): onsemi's SOIC-8 and Micro8, IR's Micro3 twice (one of them stretched),
        // onsemi's SOT-23 with its letters drawn as lines; none for MPS's, which says it is not to scale
        let want: [(&str, usize, u32, [f64; 4]); 7] = [
            ("lm2904.pdf", 13, 8, [1.52, 0.6, 1.27, 5.5]),
            ("lm2904.pdf", 14, 8, [0.8, 0.48, 0.65, 4.45]),
            ("irlml6344.pdf", 8, 3, [0.972, 0.802, 0.95, 1.77]),
            ("irlml6401.pdf", 7, 3, [0.972, 0.802, 0.95, 1.77]),
            // ST's grey pads
            ("usblc6-2.pdf", 13, 6, [1.2, 0.6, 0.95, 2.3]),
            ("usblc6-2.pdf", 15, 6, [0.99, 0.3, 0.5, 1.61]),
            ("bss138.pdf", 6, 3, [0.95, 0.56, 0.95, 1.95]),
        ];
        for (f, page, pins, v) in want {
            let Ok(ds) = crate::Datasheet::open_file(&dir.join(f)) else { continue };
            let l = ds.land_patterns().into_iter().find(|l| l.page + 1 == page).unwrap_or_else(|| panic!("{f} p.{page}"));
            let got = [l.pad_l, l.pad_w, l.pitch.unwrap(), l.row.unwrap()];
            assert!(l.pins == pins && got.iter().zip(v).all(|(a, b)| (a - b).abs() < 0.025), "{f} p.{page}: {l:?}");
        }
        if let Ok(ds) = crate::Datasheet::open_file(&dir.join("MP1584EN-LF-Z.pdf")) {
            assert!(ds.land_patterns().is_empty());
        }
    }
}
