//! A land pattern from the pads as they are drawn (候補 Q3): the figure gives how many pads there are and how they stand, the
//! numbers printed beside it give the sizes, and one scale has to turn the first into the second. So it does not matter how a
//! maker writes a count or which side its numbers stand on (onsemi's "SOLDERING FOOTPRINT*" with millimetres over inches,
//! International Rectifier's "Recommended Footprint"); a drawing that is not to scale, or whose numbers were not read, gives
//! nothing.
//!
//! The values are always the printed numbers, never a length measured off the figure: where the two disagree the figure is the
//! one that is wrong.

use crate::land::LandPattern;
use crate::land_sides::{four_sides, tabbed};
use crate::text::{Rect, Stroke, Word, normalize};

/// How far from the page's heading the figure is looked for (points).
const REACH: f32 = 300.0;
/// How far a printed size may be from the drawn one, in parts of it.
pub(crate) const FIT: f64 = 0.03;
/// How far the scale along the rows may be from the one across them: a figure stretched one way as it was placed on its page
/// (IRLML6344's, 5 %).
pub(crate) const STRETCH: f64 = 0.08;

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
    // a pad with rounded corners: a closed line all of whose points are on the sides or by the corners
    for s in strokes.iter().filter(|s| !s.dashed && s.points.len() >= 8 && s.points.iter().all(inside)) {
        let (a, b) = (s.points[0], s.points[s.points.len() - 1]);
        let r = s.points.iter().fold(Rect { x0: f32::MAX, y0: f32::MAX, x1: f32::MIN, y1: f32::MIN }, |r, p| Rect { x0: r.x0.min(p.0), y0: r.y0.min(p.1), x1: r.x1.max(p.0), y1: r.y1.max(p.1) });
        let (w, h) = (r.x1 - r.x0, r.y1 - r.y0);
        let corner = 0.3 * w.min(h);
        let by = |v: f32, lo: f32, hi: f32, d: f32| (v - lo).min(hi - v) < d;
        let on = |p: &(f32, f32)| by(p.0, r.x0, r.x1, 0.2) || by(p.1, r.y0, r.y1, 0.2) || (by(p.0, r.x0, r.x1, corner) && by(p.1, r.y0, r.y1, corner));
        // (a circle's nearest point is 0.15 of its size from each corner)
        let cornered = [(r.x0, r.y0), (r.x1, r.y0), (r.x0, r.y1), (r.x1, r.y1)].iter().all(|c| s.points.iter().any(|p| (p.0 - c.0).abs().max((p.1 - c.1).abs()) < 0.12 * w.min(h)));
        if near(a.0, b.0) && near(a.1, b.1) && (2.5..150.0).contains(&w) && (2.5..150.0).contains(&h) && s.points.iter().all(on) && cornered && !known(&out, &r) {
            out.push(r);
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
            // rounded corners (TI's pads: four lines and four arcs): every line as much shorter at both ends as the others stand off it
            let round = |r: f32| r > 0.8 && r < 0.35 * (y1 - y0).min(t[1] - t[0] + 2.0 * r);
            let edge = |x: f32, out_of: f32| down.iter().map(|d| (d, (x - d[2]) * out_of)).find(|(d, r)| round(*r) && near(d[0], y0 + r) && near(d[1], y1 - r)).map(|(d, _)| d[2]);
            if let (Some(x0), Some(x1)) = (edge(t[0], 1.0), edge(t[1], -1.0)) {
                let r = Rect { x0, y0, x1, y1 };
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

/// Numbers printed up the page, whose letters come as words of their own ("6" ".7" one over the other, ST's): each joined from
/// the bottom, and the words that are in them. Pin numbers one over another have no point and are left.
fn turned_numbers(words: &[&Word]) -> (Vec<String>, Vec<usize>) {
    let part = |w: &Word| w.text.chars().count() <= 2 && w.text.chars().all(|c| c.is_ascii_digit() || c == '.');
    let mid = |w: &Word| (w.rect.x0 + w.rect.x1) / 2.0;
    // (their boxes run into one another by up to half a letter)
    let above = |w: &Word, next: &Word| (-0.6 * (w.rect.y1 - w.rect.y0)..1.5).contains(&(w.rect.y0 - next.rect.y1)) && next.rect.y0 < w.rect.y0;
    let mut order: Vec<usize> = (0..words.len()).filter(|i| part(words[*i])).collect();
    order.sort_by(|a, b| words[*b].rect.y1.total_cmp(&words[*a].rect.y1));
    let (mut out, mut taken): (Vec<String>, Vec<usize>) = (vec![], vec![]);
    for &i in &order {
        if taken.contains(&i) {
            continue;
        }
        let mut chain = vec![i];
        while let Some(&n) = order.iter().find(|&&n| !chain.contains(&n) && (mid(words[n]) - mid(words[chain[0]])).abs() < 1.5 && above(words[chain[chain.len() - 1]], words[n])) {
            chain.push(n);
        }
        let text: String = chain.iter().map(|n| words[*n].text.as_str()).collect();
        if chain.len() >= 2 && text.matches('.').count() == 1 && text.parse::<f64>().is_ok() {
            out.push(text);
            taken.extend(chain);
        }
    }
    (out, taken)
}

/// The sizes printed in `area`, each value once: "7.0", "2.742", and the millimetres of "0.024(0.61)".
fn printed(words: &[Word], area: Rect) -> Vec<f64> {
    let mut out = vec![];
    let here: Vec<&Word> = words.iter().filter(|w| w.rect.x1 > area.x0 && w.rect.x0 < area.x1 && w.rect.y1 > area.y0 && w.rect.y0 < area.y1).collect();
    let (upward, taken) = turned_numbers(&here);
    for t in here.iter().enumerate().filter(|(i, _)| !taken.contains(i)).map(|(_, w)| w.text.as_str()).chain(upward.iter().map(String::as_str)) {
        for t in t.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
            // (the OCR reads a drawn "3.80" as "3180": the point as a thin 1)
            let pointed = match t.as_bytes() {
                [a, b'1', b, c] => format!("{}.{}{}", *a as char, *b as char, *c as char).parse::<f64>().ok(),
                _ => None,
            };
            out.extend(t.parse::<f64>().ok().into_iter().chain(pointed).filter(|v| *v > 0.0 && *v < 60.0));
        }
    }
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// The package the page is titled with: the first name in its top quarter, a raised letter joined ("D" "2PAK").
fn family_of(words: &[Word], page_height: f32) -> Option<&'static str> {
    let top: Vec<Word> = words.iter().filter(|w| w.rect.y1 < page_height * 0.25).cloned().collect();
    let clean = |t: &str| normalize(t).replace('−', "-");
    let named = |t: &str| t.split(['(', ')', ',']).find_map(|t| crate::draft::package_of(t).map(|p| p.0));
    let joined = |w: &Word| top.iter().find(|n| (n.rect.x0 - w.rect.x1).abs() < 2.0 && n.rect.y0 < w.rect.y1 && n.rect.y1 > w.rect.y0).and_then(|n| named(&format!("{}{}", clean(&w.text), clean(&n.text))));
    top.iter().find_map(|w| named(&clean(&w.text))).or_else(|| top.iter().find_map(joined))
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
    let titled = family_of(words, page_height);
    for h in headings {
        // the package in the page's title, else in the figure's own ("Figure 36. LQFP48 - Footprint example")
        let family = titled.or_else(|| words.iter().filter(|w| (w.rect.y0 - h.y0).abs() < 3.0).find_map(|w| crate::draft::package_of(&w.text).map(|p| p.0)));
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
        let far = |r: &Rect| ((h.x0 + h.x1 - r.x0 - r.x1) / 2.0).hypot(h.y0 - (r.y0 + r.y1) / 2.0);
        let around = |all: Rect| printed(words, Rect { x0: all.x0 - 70.0, y0: all.y0 - 55.0, x1: all.x1 + 70.0, y1: all.y1 + 55.0 });
        // on four sides: a group and the one of the same pads turned a quarter
        let size = |r: &Rect| (r.x1 - r.x0, r.y1 - r.y0);
        let mut ring: Vec<usize> = vec![];
        for (i, a) in groups.iter().enumerate().filter(|(_, g)| g.len() >= 4 && size(&g[0]).0 > size(&g[0]).1) {
            let turned = |b: &Vec<Rect>| b.len() >= 4 && (size(&a[0]).0 - size(&b[0]).1).abs() < 0.8 && (size(&a[0]).1 - size(&b[0]).0).abs() < 0.8;
            let Some(j) = groups.iter().position(turned) else { continue };
            let Some(f) = four_sides(a, &groups[j], around) else { continue };
            ring.extend([i, j]);
            // the exposed pad: a rectangle in the middle whose sides are printed
            let near = |d: f32| around(f.all).into_iter().find(|v| (v / (d as f64 * f.scale) - 1.0).abs() < FIT);
            let centred = |r: &&Rect| (r.x0 + r.x1 - f.all.x0 - f.all.x1).abs() < 4.0 && (r.y0 + r.y1 - f.all.y0 - f.all.y1).abs() < 4.0;
            let ep = rects.iter().filter(centred).find_map(|r| Some((near(size(r).0)?, near(size(r).1)?))).filter(|e| e.0 < f.span_x - f.len && e.1 < f.span_y - f.len && e.0 > f.len);
            let pins = 2 * (f.left + f.top) as u32;
            let even = f.left == f.top && (f.span_x - f.span_y).abs() < 1e-9;
            let sides = (!even).then_some((f.left as u32, f.top as u32, f.span_y));
            found.push((LandPattern { page, family, pins, pad_l: f.len, pad_w: f.width, pitch: Some(f.pitch), row: Some(f.span_x), quad: true, ep, ep_pin: ep.map(|_| (pins + 1).to_string()), sides, tab: None }, far(&f.all)));
        }
        // a row of leads and a tab (not the resist's openings round the pads of four sides, two of them and a third, ST's LQFP32)
        for g in groups.iter().filter(|g| (2..=9).contains(&g.len()) && ring.is_empty()) {
            for t in groups.iter().filter(|t| t.len() == 1).map(|t| &t[0]) {
                if let Some(t) = tabbed(g, t, around) {
                    found.push((LandPattern { page, family, pins: t.leads as u32, pad_l: t.len, pad_w: t.width, pitch: Some(t.pitch), tab: Some(t.tab), ..Default::default() }, far(&t.all)));
                }
            }
        }
        for g in groups.iter().enumerate().filter(|(i, g)| (3..=200).contains(&g.len()) && !ring.contains(i)).map(|g| g.1) {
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
            found.push((LandPattern { page, family, pins: l.pins as u32, pad_l, pad_w, pitch: Some(pitch), row: Some(row), quad: false, ep, ep_pin: ep.map(|_| (l.pins + 1).to_string()), ..Default::default() }, far(&all)));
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

    #[test]
    fn a_number_up_the_page_is_joined_and_pin_numbers_are_not() {
        let w = |t: &str, x: f32, y0: f32, y1: f32| Word::plain(t, Rect { x0: x, y0, x1: x + 5.0, y1 });
        // ST's "6.7", from the bottom; pins 1 to 3 down a side
        let words = [w("6", 394.8, 201.8, 210.8), w(".7", 394.8, 194.3, 205.8), w("1", 200.0, 100.0, 109.0), w("2", 200.0, 110.0, 119.0), w("3", 200.0, 120.0, 129.0)];
        assert_eq!(printed(&words, Rect { x0: 0.0, y0: 0.0, x1: 600.0, y1: 800.0 }), [1.0, 2.0, 3.0, 6.7]);
    }

    /// The sheets at hand (`microohm-meter/`, not in the repository), against the numbers printed in their figures.
    #[test]
    #[ignore]
    fn footprints_drawn_to_scale() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter");
        // (file, page, pins, length, width, pitch, row): onsemi's SOIC-8 and Micro8, IR's Micro3 twice (one of them stretched),
        // onsemi's SOT-23 with its letters drawn as lines; none for MPS's, which says it is not to scale
        let want: [(&str, usize, u32, [f64; 4]); 8] = [
            ("stm32g030c6.pdf", 87, 20, [1.35, 0.4, 0.65, 5.75]),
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
        // four sides: TI's WQFN-16, from the drawing alone, as its numbers with counts say
        if let Ok(ds) = crate::Datasheet::open_file(&dir.join("lm139.pdf")) {
            let at: Vec<Rect> = ds.search_page_any(40, &crate::Heading::LandPattern.queries()).iter().map(|h| h.rect).collect();
            let l = drawn_land(40, ds.words(40), ds.strokes(40), ds.boxes(40), &at, 792.0).expect("WQFN");
            assert_eq!((l.quad, l.pins, l.pad_l, l.pad_w, l.pitch, l.ep), (true, 16, 0.6, 0.24, Some(0.5), Some((1.68, 1.68))), "{l:?}");
            assert!((l.row.unwrap() - 2.8).abs() < 0.01 && l.sides.is_none(), "{l:?}");
        }
        // ST's LQFP32 (the resist drawn round each side) and LQFP48
        if let Ok(ds) = crate::Datasheet::open_file(&dir.join("stm32g030c6.pdf")) {
            let all = ds.land_patterns();
            // (its SO8N is not to scale, by a tenth between its sizes, and does not say so)
            assert!(all.iter().all(|l| l.page + 1 != 85));
            for (page, pins, v) in [(91, 32, [1.2, 0.45, 0.8, 8.6]), (94, 48, [1.2, 0.3, 0.5, 8.5])] {
                let l = all.iter().find(|l| l.page + 1 == page).unwrap_or_else(|| panic!("p.{page}"));
                let got = [l.pad_l, l.pad_w, l.pitch.unwrap(), l.row.unwrap()];
                assert!(l.family == Some("lqfp") && l.four_sided() && l.pins == pins && got.iter().zip(v).all(|(a, b)| (a - b).abs() < 0.01), "p.{page}: {l:?}");
            }
        }
        // tabs: (file, page, family, leads, length, width, pitch, the tab across, along, between the centres)
        let tabs: [(&str, usize, &str, u32, [f64; 6]); 4] = [
            ("mc7900-d.pdf", 14, "d2pak", 2, [3.504, 1.016, 5.08, 8.38, 10.49, 16.155 - (3.504 + 8.38) / 2.0]),
            ("lm337.pdf", 21, "to-252", 2, [2.75, 1.0, 4.58, 6.15, 5.55, 6.7]),
            ("NDT3055L-D.pdf", 5, "sot-223", 3, [2.0, 1.5, 2.3, 2.0, 3.8, 6.3]),
            ("lm2576-d.pdf", 28, "d2pak", 5, [3.05, 1.016, 1.702, 8.38, 10.49, 16.02 - (3.05 + 8.38) / 2.0]),
        ];
        for (f, page, family, leads, v) in tabs {
            let Ok(ds) = crate::Datasheet::open_file(&dir.join(f)) else { continue };
            let l = ds.land_patterns().into_iter().find(|l| l.page + 1 == page).unwrap_or_else(|| panic!("{f} p.{page}"));
            let t = l.tab.unwrap_or_else(|| panic!("{f}: no tab, {l:?}"));
            let got = [l.pad_l, l.pad_w, l.pitch.unwrap(), t.across, t.along, t.dist];
            assert!(l.family == Some(family) && l.pins == leads && got.iter().zip(v).all(|(a, b)| (a - b).abs() < 0.01), "{f} p.{page}: {l:?}");
        }
        if let Ok(ds) = crate::Datasheet::open_file(&dir.join("MP1584EN-LF-Z.pdf")) {
            assert!(ds.land_patterns().is_empty());
        }
    }
}
