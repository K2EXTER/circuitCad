//! The holes of a "PC hole layout" (the board's holes of a through-hole part seen from above, as switch, connector and relay
//! catalogues draw them) read off the drawing: the holes are the circles drawn (a ring, or a filled disc for the fixing lugs),
//! found in the page's picture because catalogues often scan these drawings (Nidec's MFS has only the lugs' blue discs as lines);
//! the drawing's scale is the one that makes the most printed lengths ("4", "16.2") a distance between two holes' centres, and the
//! sizes come from the notes "6−φ1.4" (6 holes of 1.4 mm) by the number of holes of each drawn size. Each hole takes the pin number
//! printed next to it ("(1)", "1"), or none (a fixing lug, or a drawing without numbers: the person numbers them).
//! What is read is offered, not trusted: the form shows it over the drawing for the person to check.

use crate::text::{Rect, Word};
use crate::PageImage;

/// A circle found in the picture, in page points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnHole {
    pub x: f32,
    pub y: f32,
    /// The drawn diameter (the middle of the line).
    pub d: f32,
    /// A filled disc (catalogues fill the fixing lugs' holes).
    pub filled: bool,
}

/// A hole of the layout, in millimetres from the middle of the holes' extent, y up (as a part's pads).
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub x: f64,
    pub y: f64,
    /// The hole's diameter: from a "φ" note, else the drawn size.
    pub d: f64,
    /// The size is a printed one ("6−φ1.4"), not measured off the drawing.
    pub d_printed: bool,
    /// The pin number printed next to it.
    pub pin: Option<String>,
    pub filled: bool,
    /// Where it is drawn (page points), to show it over the drawing.
    pub at: (f32, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct HoleLayout {
    pub holes: Vec<Hole>,
    /// Millimetres per page point.
    pub mm_per_pt: f64,
    /// The printed lengths the scale was had from (as printed), or empty when it was given.
    pub scaled_by: Vec<String>,
    /// Lengths printed in the drawing that are no distance between holes at that scale: the drawing may not be to scale (Nidec
    /// draws some layouts wider than tall), or they measure something else (the body).
    pub unmatched: Vec<String>,
}

fn dark(img: &PageImage, x: i32, y: i32) -> bool {
    if x < 0 || y < 0 || x as usize >= img.width || y as usize >= img.height {
        return false;
    }
    let i = (y as usize * img.width + x as usize) * 4;
    let (r, g, b) = (img.rgba[i] as u32, img.rgba[i + 1] as u32, img.rgba[i + 2] as u32);
    // the dark lines, and the coloured fill of a lug (blue, red): not the pale tints behind a drawing
    (r * 30 + g * 59 + b * 11) / 100 < 150 || r.max(g).max(b) - r.min(g).min(b) > 90
}

/// The share of points of the circle round (cx, cy) of radius r that land on a dark pixel within `band` pixels of the circle.
fn ring(img: &PageImage, cx: f32, cy: f32, r: f32, n: usize, band: f32) -> f32 {
    let mut hit = 0;
    let steps = band.ceil() as i32;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let (c, s) = (a.cos(), a.sin());
        if (-steps..=steps).any(|j| {
            let q = r + j as f32 * band / steps.max(1) as f32;
            dark(img, (cx + q * c).round() as i32, (cy + q * s).round() as i32)
        }) {
            hit += 1;
        }
    }
    hit as f32 / n as f32
}

/// The circles drawn in a picture (`px_per_pt` pixels a point, its top left at `origin` in page points) between `min_r` and
/// `max_r` points in radius: a circle is a ring of dark pixels all round (centre lines crossing it are allowed) with light just
/// outside it, and light inside it (a drawn hole) or dark all through (a filled one). A centre is tried where the four diagonals
/// (which the centre lines do not run along) meet the dark at the same distance: the first dark past the centre's cross for a
/// ring, the first light for a disc.
pub fn find_circles(img: &PageImage, px_per_pt: f32, origin: (f32, f32), min_r: f32, max_r: f32) -> Vec<DrawnHole> {
    let (w, h) = (img.width as i32, img.height as i32);
    if w < 4 || h < 4 {
        return vec![];
    }
    let (r0, r1) = ((min_r * px_per_pt).max(3.0), (max_r * px_per_pt).max(4.0));
    let cap = (r1 / std::f32::consts::SQRT_2) as i32 + 4;
    let on: Vec<bool> = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| dark(img, x, y)).collect();
    let at = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && on[(y * w + x) as usize];
    // steps along each diagonal to the first pixel that is (or is not) dark, capped
    let dirs = [(1, 1), (-1, 1), (1, -1), (-1, -1)];
    let run = |want: bool| -> Vec<Vec<i32>> {
        dirs.iter()
            .map(|&(dx, dy)| {
                let mut f = vec![cap; (w * h) as usize];
                let ys: Vec<i32> = if dy > 0 { (0..h).rev().collect() } else { (0..h).collect() };
                let xs: Vec<i32> = if dx > 0 { (0..w).rev().collect() } else { (0..w).collect() };
                for &y in &ys {
                    for &x in &xs {
                        let i = (y * w + x) as usize;
                        f[i] = if at(x, y) == want {
                            0
                        } else {
                            let (nx, ny) = (x + dx, y + dy);
                            if nx < 0 || ny < 0 || nx >= w || ny >= h { cap } else { (f[(ny * w + nx) as usize] + 1).min(cap) }
                        };
                    }
                }
                f
            })
            .collect()
    };
    let (to_dark, to_light) = (run(true), run(false));
    let mut found: Vec<(f32, f32, f32, f32, bool)> = vec![]; // x, y, r (pixels), score, filled
    let sq = std::f32::consts::SQRT_2;
    let idx = |x: i32, y: i32| (x >= 0 && y >= 0 && x < w && y < h).then(|| (y * w + x) as usize);
    for cy in 0..h {
        for cx in 0..w {
            let (fx, fy) = (cx as f32, cy as f32);
            // a ring: along each diagonal, past the centre lines' cross (2 steps), the distance to the line and its width
            let open: Option<Vec<(i32, i32)>> = dirs
                .iter()
                .enumerate()
                .map(|(k, &(dx, dy))| {
                    let d = 2 + to_dark[k][idx(cx + 2 * dx, cy + 2 * dy)?];
                    let t = to_light[k][idx(cx + d * dx, cy + d * dy)?];
                    (d < cap && t < cap).then_some((d, t))
                })
                .collect();
            if let Some(dt) = open {
                let (lo, hi) = dt.iter().fold((i32::MAX, i32::MIN), |a, v| (a.0.min(v.0), a.1.max(v.0)));
                let inner = dt.iter().map(|v| v.0).sum::<i32>() as f32 / 4.0 * sq;
                let width = (dt.iter().map(|v| v.1).sum::<i32>() as f32 / 4.0 * sq).max(1.0);
                let r = inner + width / 2.0 - 0.5;
                if (hi - lo) as f32 <= 1.0 + 0.2 * lo as f32 && r >= r0 && r <= r1 && width < r * 0.6 {
                    let on = ring(img, fx, fy, r, 40, width / 2.0 + 1.0);
                    let outside = ring(img, fx, fy, inner + width + 2.0, 40, 0.0);
                    let inside = ring(img, fx, fy, inner * 0.6, 24, 0.0);
                    if on >= 0.9 && outside <= 0.35 && inside <= 0.4 {
                        // the middle from the four distances: half the difference of each opposite pair, along its diagonal
                        // (0 and 3 along (1, 1), 1 and 2 along (-1, 1))
                        let a = (dt[0].0 - dt[3].0) as f32 / 2.0;
                        let b = (dt[1].0 - dt[2].0) as f32 / 2.0;
                        found.push((fx + a - b, fy + a + b, r, on - outside, false));
                    }
                }
            }
            // a disc: the centre dark, the edge at the same distance along each diagonal
            if at(cx, cy) {
                let d: Vec<i32> = (0..4).filter_map(|k| idx(cx, cy).map(|i| to_light[k][i])).collect();
                let (lo, hi) = d.iter().fold((i32::MAX, i32::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
                let r = (d.iter().sum::<i32>() as f32 / 4.0 - 0.5) * sq;
                if d.len() == 4 && hi < cap && (hi - lo) as f32 <= 1.0 + 0.2 * lo as f32 && r >= r0 && r <= r1 {
                    let on = ring(img, fx, fy, r * 0.5, 24, 1.0).min(ring(img, fx, fy, r - 0.5, 40, 1.0));
                    let outside = ring(img, fx, fy, r + 2.5, 40, 0.0);
                    if on >= 0.9 && outside <= 0.35 {
                        found.push((fx, fy, r, on - outside, true));
                    }
                }
            }
        }
    }
    // one circle where many centres pass (a thick or scanned line passes a little off the middle too): centres closer than a
    // radius are one circle (two holes cannot be), its middle the mean of the passing centres
    found.sort_by(|a, b| b.3.total_cmp(&a.3));
    let mut groups: Vec<Vec<(f32, f32, f32, f32, bool)>> = vec![];
    for f in found {
        match groups.iter_mut().find(|g| g[0].4 == f.4 && (g[0].0 - f.0).hypot(g[0].1 - f.1) < g[0].2.max(f.2)) {
            Some(g) => g.push(f),
            None => groups.push(vec![f]),
        }
    }
    // groups chained a little apart: merged while two middles are closer than the two radii (holes do not overlap)
    loop {
        let mid = |g: &Vec<(f32, f32, f32, f32, bool)>| {
            let n = g.len() as f32;
            (g.iter().map(|f| f.0).sum::<f32>() / n, g.iter().map(|f| f.1).sum::<f32>() / n, g.iter().map(|f| f.2).sum::<f32>() / n)
        };
        let pair = (0..groups.len()).flat_map(|i| (i + 1..groups.len()).map(move |j| (i, j))).find(|&(i, j)| {
            let (a, b) = (mid(&groups[i]), mid(&groups[j]));
            groups[i][0].4 == groups[j][0].4 && (a.0 - b.0).hypot(a.1 - b.1) < a.2 + b.2
        });
        let Some((i, j)) = pair else { break };
        let g = groups.remove(j);
        groups[i].extend(g);
    }
    groups
        .into_iter()
        .map(|g| {
            let n = g.len() as f32;
            let (x, y) = (g.iter().map(|f| f.0).sum::<f32>() / n, g.iter().map(|f| f.1).sum::<f32>() / n);
            let r = g.iter().map(|f| f.2).sum::<f32>() / n;
            let filled = g.iter().filter(|f| f.4).count() * 2 > g.len();
            DrawnHole { x: origin.0 + (x + 0.5) / px_per_pt, y: origin.1 + (y + 0.5) / px_per_pt, d: 2.0 * r / px_per_pt, filled }
        })
        .collect()
}

/// A printed number ("4", "16.2", "2.5"), not a size note or a pin label.
fn length_of(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.contains(['(', ')', '+', '−', 'φ', 'ø', 'Φ', 'Ø', 'ф', 'Ф']) || t.starts_with('-') {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| *v > 0.0 && *v < 200.0)
}

/// "6−φ1.4", "2-ø1.8", "φ1.3": the count (None when not written) and the diameter. The OCR reads the φ of a scanned drawing as
/// "+" or "ф" ("6+1.4"): a "+" counts when a number with a point follows it.
pub fn size_note(text: &str) -> Option<(Option<usize>, f64)> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let at = t.find(['φ', 'ø', 'Φ', 'Ø', 'ф', 'Ф', '+'])?;
    if t[at..].starts_with('+') && !t[at + 1..].contains('.') {
        return None;
    }
    let d: f64 = t[at..].chars().skip(1).take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse().ok()?;
    let head: String = t[..at].chars().take_while(|c| c.is_ascii_digit()).collect();
    Some((head.parse().ok(), d))
}

/// A pin number printed by a hole: "(1)", "1", "(12)".
fn pin_label(text: &str) -> Option<String> {
    let t = text.trim();
    // the OCR's "(l)" for "(1)"
    let t: String = if t.starts_with('(') { t.chars().map(|c| if matches!(c, 'l' | 'I' | '|') { '1' } else { c }).collect() } else { t.to_string() };
    let t = t.trim_start_matches('(').trim_end_matches(')');
    (!t.is_empty() && t.len() <= 3 && t.chars().all(|c| c.is_ascii_digit()) && t != "0").then(|| t.to_string())
}

/// The layout of the circles `drawn` with the words printed round them: the scale from the printed lengths (or `mm_per_pt` given),
/// the sizes from the "φ" notes, the pin numbers from the labels by the holes.
pub fn layout(drawn: &[DrawnHole], words: &[Word], mm_per_pt: Option<f64>) -> Result<HoleLayout, String> {
    // a count read apart from its note ("2" and "+1.8" of "2−φ1.8"): joined into one word
    let mut words: Vec<Word> = words.to_vec();
    let mut k = 0;
    while k < words.len() {
        if size_note(&words[k].text).is_some_and(|n| n.0.is_none()) {
            let r = words[k].rect;
            let left = words.iter().position(|w| {
                w.text.chars().all(|c| c.is_ascii_digit()) && !w.text.is_empty() && w.rect.x1 <= r.x0 + 1.0 && r.x0 - w.rect.x1 < 12.0 && w.rect.y1 > r.y0 && w.rect.y0 < r.y1
            });
            if let Some(j) = left {
                let joined = format!("{}−{}", words[j].text, words[k].text);
                words[k].text = joined;
                words[k].rect.x0 = words[j].rect.x0;
                words.remove(j);
                continue;
            }
        }
        k += 1;
    }
    let words = &words[..];
    // a ring inside a word is a letter ("0", "6", "φ"); a small ring of a size no other has is an arrowhead or a stray letter
    let in_word = |h: &DrawnHole| words.iter().any(|w| h.x >= w.rect.x0 - 0.5 && h.x <= w.rect.x1 + 0.5 && h.y >= w.rect.y0 - 0.5 && h.y <= w.rect.y1 + 0.5);
    let kept: Vec<DrawnHole> = drawn.iter().copied().filter(|h| !in_word(h)).collect();
    let alike = |a: &DrawnHole, b: &DrawnHole| a.filled == b.filled && (a.d / b.d - 1.0).abs() < 0.22;
    let paired = |h: &DrawnHole| kept.iter().filter(|o| alike(h, o)).count() >= 2;
    let smallest_pair = kept.iter().filter(|h| paired(h)).map(|h| h.d).fold(f32::MAX, f32::min);
    let drawn: Vec<DrawnHole> = kept.iter().copied().filter(|h| paired(h) || h.d > smallest_pair).collect();
    let drawn = &drawn[..];
    if drawn.len() < 2 {
        return Err("穴 (図の中の円) が 2 つ以上見つかりません。穴の図だけを囲んでください".into());
    }
    let centre = |w: &Word| (((w.rect.x0 + w.rect.x1) / 2.0) as f64, ((w.rect.y0 + w.rect.y1) / 2.0) as f64);
    let (scale, scaled_by) = match mm_per_pt {
        Some(s) => (s, vec![]),
        None => {
            // the distances along x and along y between the holes' centres (a dimension measures one of them)
            let mut gaps: Vec<f64> = vec![];
            for (i, a) in drawn.iter().enumerate() {
                for b in &drawn[i + 1..] {
                    for g in [(a.x - b.x).abs(), (a.y - b.y).abs()] {
                        if g > a.d.min(b.d) {
                            gaps.push(g as f64);
                        }
                    }
                }
            }
            let lengths: Vec<(f64, &str)> = words.iter().filter_map(|w| length_of(&w.text).map(|v| (v, w.text.as_str()))).collect();
            // catalogues print the overall size between the two holes farthest apart: a scale that makes it so counts more
            let longest_gap = gaps.iter().copied().fold(0.0, f64::max);
            let longest = lengths.iter().map(|l| l.0).fold(0.0, f64::max);
            // each length against each gap proposes a scale; the one most lengths agree with (within 3 %) wins, the longer
            // lengths settling a tie (they are measured more closely)
            let mut best: Option<(f64, f64, f64, Vec<String>)> = None;
            for &(l, _) in &lengths {
                for &g in &gaps {
                    let s = l / g;
                    let agree: Vec<&(f64, &str)> = lengths.iter().filter(|(l2, _)| gaps.iter().any(|g2| (g2 * s - l2).abs() <= 0.03 * l2)).collect();
                    let total: f64 = agree.iter().map(|a| a.0).sum();
                    let score = agree.len() as f64 + if (longest_gap * s - longest).abs() <= 0.03 * longest { 1.5 } else { 0.0 };
                    if best.as_ref().is_none_or(|b| score > b.0 + 1e-9 || ((score - b.0).abs() < 1e-9 && total > b.1 + 1e-9)) {
                        // the scale from all the agreeing lengths together: each with its nearest gap
                        let (mut num, mut den) = (0.0, 0.0);
                        for (l2, _) in &agree {
                            let g2 = gaps.iter().copied().min_by(|x, y| (x * s - l2).abs().total_cmp(&(y * s - l2).abs())).unwrap_or(g);
                            num += l2 * g2;
                            den += g2 * g2;
                        }
                        best = Some((score, total, num / den, agree.iter().map(|a| a.1.to_string()).collect()));
                    }
                }
            }
            // one length alone: the longest printed one is the overall size, between the two holes farthest apart along x or y
            // (catalogues measure the lugs' or the outer pins' distance so)
            let alone = lengths.iter().copied().max_by(|a, b| a.0.total_cmp(&b.0)).filter(|_| longest_gap > 0.0).map(|(l, t)| (l / longest_gap, vec![t.to_string()]));
            match best {
                Some((n, _, s, by)) if n >= 2.0 => (s, by),
                _ if alone.is_some() => alone.unwrap_or_default(),
                _ => return Err("穴の間の寸法の数字が 2 つ以上読めません。穴の間の長さを 1 つ入れてください (例: 2.5)".into()),
            }
        }
    };
    // sizes: the drawn sizes in groups (within 15 %), smallest first, matched to the notes smallest first by their counts
    let mut groups: Vec<Vec<usize>> = vec![];
    let mut order: Vec<usize> = (0..drawn.len()).collect();
    order.sort_by(|&a, &b| drawn[a].d.total_cmp(&drawn[b].d));
    for i in order {
        // within 22 % of the group's mean size (a scanned circle's size wobbles by a tenth or more)
        let mean = |g: &Vec<usize>| g.iter().map(|&j| drawn[j].d).sum::<f32>() / g.len() as f32;
        match groups.last_mut() {
            Some(g) if drawn[i].d <= mean(g) * 1.22 && drawn[i].filled == drawn[g[0]].filled => g.push(i),
            _ => groups.push(vec![i]),
        }
    }
    let mut notes: Vec<(Option<usize>, f64)> = words.iter().filter_map(|w| size_note(&w.text)).collect();
    notes.sort_by(|a, b| a.1.total_cmp(&b.1));
    notes.dedup();
    let mut size: Vec<Option<f64>> = vec![None; drawn.len()];
    let mut free: Vec<bool> = vec![true; notes.len()];
    for g in &groups {
        // a note with this group's count first, else the next unused one when the groups and notes pair off one to one
        let pick = notes.iter().enumerate().find(|(k, n)| free[*k] && n.0 == Some(g.len())).map(|(k, _)| k).or_else(|| {
            (groups.len() == notes.len()).then(|| free.iter().position(|f| *f)).flatten().filter(|&k| notes[k].0.is_none_or(|c| c == g.len()))
        });
        if let Some(k) = pick {
            free[k] = false;
            for &i in g {
                size[i] = Some(notes[k].1);
            }
        }
    }
    // pin numbers: each label to the nearest hole within 1.5 of the usual hole's size and 4 points (a big lug does not reach out
    // further), each hole one label
    let mut sizes: Vec<f32> = drawn.iter().map(|h| h.d).collect();
    sizes.sort_by(f32::total_cmp);
    let usual = sizes[sizes.len() / 2] as f64;
    let mut pins: Vec<Option<(String, f64)>> = vec![None; drawn.len()];
    for w in words {
        let Some(p) = pin_label(&w.text) else { continue };
        let (x, y) = centre(w);
        let near = drawn
            .iter()
            .enumerate()
            .map(|(i, h)| (i, (h.x as f64 - x).hypot(h.y as f64 - y)))
            .filter(|(i, d)| *d < 1.5 * usual.min(drawn[*i].d as f64) + 4.0)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, d)) = near
            && pins[i].as_ref().is_none_or(|q| d < q.1)
        {
            pins[i] = Some((p, d));
        }
    }
    // one number of a group not read ("(4)" of six): the one hole of the group without a number takes it
    for g in &groups {
        let missing: Vec<usize> = g.iter().copied().filter(|&i| pins[i].is_none()).collect();
        let have: Vec<u32> = g.iter().filter_map(|&i| pins[i].as_ref()?.0.parse().ok()).collect();
        if missing.len() == 1 && !have.is_empty() && have.len() + 1 == g.len() {
            let mut all: Vec<u32> = have.clone();
            all.sort();
            let lo = all[0].min(1);
            if let Some(n) = (lo..=lo + g.len() as u32).find(|n| !have.contains(n)).filter(|&n| n <= *all.last().unwrap_or(&0) + 1) {
                pins[missing[0]] = Some((n.to_string(), 0.0));
            }
        }
    }
    let (x0, x1) = drawn.iter().fold((f32::MAX, f32::MIN), |a, h| (a.0.min(h.x), a.1.max(h.x)));
    let (y0, y1) = drawn.iter().fold((f32::MAX, f32::MIN), |a, h| (a.0.min(h.y), a.1.max(h.y)));
    let (mx, my) = (((x0 + x1) / 2.0) as f64, ((y0 + y1) / 2.0) as f64);
    let round = |v: f64, to: f64| (v / to).round() * to;
    // holes in one column or one row (within 0.4 mm) stand on one line: their mean, which the scan's wobble averages out
    let line_up = |vals: Vec<f64>| -> Vec<f64> {
        let mut order: Vec<usize> = (0..vals.len()).collect();
        order.sort_by(|&a, &b| vals[a].total_cmp(&vals[b]));
        let mut out = vals.clone();
        let mut k = 0;
        while k < order.len() {
            let mut e = k + 1;
            while e < order.len() && vals[order[e]] - vals[order[e - 1]] < 0.4 {
                e += 1;
            }
            let m = order[k..e].iter().map(|&i| vals[i]).sum::<f64>() / (e - k) as f64;
            for &i in &order[k..e] {
                out[i] = m;
            }
            k = e;
        }
        out
    };
    let xs = line_up(drawn.iter().map(|h| (h.x as f64 - mx) * scale).collect());
    let ys = line_up(drawn.iter().map(|h| -(h.y as f64 - my) * scale).collect());
    let holes = drawn
        .iter()
        .enumerate()
        .map(|(i, h)| Hole {
            x: round(xs[i], 0.05) + 0.0,
            y: round(ys[i], 0.05) + 0.0,
            d: size[i].unwrap_or_else(|| round(h.d as f64 * scale, 0.05)),
            d_printed: size[i].is_some(),
            pin: pins[i].as_ref().map(|p| p.0.clone()),
            filled: h.filled,
            at: (h.x, h.y),
        })
        .collect();
    // the lengths that fit no distance between the holes at that scale (each gap along x or y, within 3 %)
    let mut gaps: Vec<f64> = vec![];
    for (i, a) in drawn.iter().enumerate() {
        for b in &drawn[i + 1..] {
            gaps.extend([(a.x - b.x).abs() as f64 * scale, (a.y - b.y).abs() as f64 * scale]);
        }
    }
    let unmatched = words.iter().filter_map(|w| length_of(&w.text).map(|v| (v, &w.text))).filter(|(v, _)| !gaps.iter().any(|g| (g - v).abs() <= 0.03 * v)).map(|(_, t)| t.clone()).collect();
    Ok(HoleLayout { holes, mm_per_pt: scale, scaled_by, unmatched })
}

impl crate::Datasheet {
    /// The PC hole layout drawn inside `area` of a page (`holes::layout`): the circles found in the page's picture, the words
    /// printed there and those the drawing has as a picture (read by the OCR, at 8 pixels a point).
    pub fn hole_layout(&self, page: usize, area: Rect, mm_per_pt: Option<f64>) -> Result<HoleLayout, String> {
        let (w, h) = (area.x1 - area.x0, area.y1 - area.y0);
        if w < 10.0 || h < 10.0 {
            return Err("穴の図を囲んでください (囲みが小さすぎます)".into());
        }
        // 4 to 8 pixels a point, at most 1600 pixels across
        let k = (900.0 / w.max(h)).clamp(4.0, 6.0);
        let img = self.render(page, k)?;
        let k = img.width as f32 / self.page_size(page).map_or(1.0, |s| s.0);
        let (cx0, cy0) = (((area.x0 * k).max(0.0) as usize).min(img.width), ((area.y0 * k).max(0.0) as usize).min(img.height));
        let (cw, ch) = (((w * k) as usize).min(img.width - cx0), ((h * k) as usize).min(img.height - cy0));
        let mut rgba = Vec::with_capacity(cw * ch * 4);
        for y in cy0..cy0 + ch {
            rgba.extend_from_slice(&img.rgba[(y * img.width + cx0) * 4..(y * img.width + cx0 + cw) * 4]);
        }
        let crop = PageImage { width: cw, height: ch, rgba };
        // holes of 0.5 to 6 mm drawn at 2:1 to 4:1 in a drawing of 50 to 100 mm on the page: 0.6 to 6 points in radius
        let drawn = find_circles(&crop, k, (cx0 as f32 / k, cy0 as f32 / k), 0.9, 6.0);
        let inside = |r: &Rect| {
            let (x, y) = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
            x >= area.x0 && x <= area.x1 && y >= area.y0 && y <= area.y1
        };
        let mut words: Vec<Word> = self.words(page).iter().filter(|w| inside(&w.rect)).cloned().collect();
        // small labels read better large and lone digits ("4") at the page's size: both, a word read twice kept once
        for w in self.drawn_words_at(page, area, 8.0).into_iter().chain(self.drawn_words_at(page, area, 4.0)) {
            let c = ((w.rect.x0 + w.rect.x1) / 2.0, (w.rect.y0 + w.rect.y1) / 2.0);
            if !words.iter().any(|o| c.0 >= o.rect.x0 && c.0 <= o.rect.x1 && c.1 >= o.rect.y0 && c.1 <= o.rect.y1) {
                words.push(w);
            }
        }
        layout(&drawn, &words, mm_per_pt)
    }

    /// `hole_layout` with the scale set by the person: the two nearest holes are `pitch` millimetres apart.
    pub fn hole_layout_pitch(&self, page: usize, area: Rect, pitch: f64) -> Result<HoleLayout, String> {
        if pitch <= 0.0 {
            return Err("穴の間の長さは 0 より大きくしてください".into());
        }
        let raw = self.hole_layout(page, area, Some(1.0))?;
        let near = raw.holes.iter().enumerate().flat_map(|(i, a)| raw.holes[i + 1..].iter().map(move |c| (a.x - c.x).hypot(a.y - c.y))).fold(f64::MAX, f64::min);
        if !(near > 0.0 && near < f64::MAX) {
            return Err("穴が 2 つ以上見つかりません".into());
        }
        self.hole_layout(page, area, Some(pitch / near))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A white picture with rings (and discs) drawn at the given pixels, with centre lines through them as catalogues draw.
    fn picture(w: usize, h: usize, rings: &[(f32, f32, f32, bool)]) -> PageImage {
        let mut rgba = vec![255u8; w * h * 4];
        let mut put = |x: i32, y: i32| {
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                let i = (y as usize * w + x as usize) * 4;
                rgba[i..i + 3].copy_from_slice(&[0, 0, 0]);
            }
        };
        for &(cx, cy, r, filled) in rings {
            for yy in -(r as i32 + 2)..=(r as i32 + 2) {
                for xx in -(r as i32 + 2)..=(r as i32 + 2) {
                    let d = ((xx * xx + yy * yy) as f32).sqrt();
                    if (d - r).abs() <= 0.8 || (filled && d <= r) {
                        put(cx as i32 + xx, cy as i32 + yy);
                    }
                }
            }
            for t in -(r as i32 + 6)..=(r as i32 + 6) {
                put(cx as i32 + t, cy as i32);
                put(cx as i32, cy as i32 + t);
            }
        }
        PageImage { width: w, height: h, rgba }
    }

    fn word(text: &str, x: f32, y: f32) -> Word {
        Word::plain(text, Rect { x0: x - 2.0, y0: y - 2.0, x1: x + 2.0, y1: y + 2.0 })
    }

    /// Nidec's MFS201N-16-Z as its catalogue draws it (4 points a millimetre here): two rows of three 1.4 mm holes 4 mm apart and
    /// 2.5 mm between the rows, numbered (4)(5)(6) over (1)(2)(3), and two filled 1.8 mm lugs 16.2 mm apart on the middle line.
    /// The circles are found, the scale is had from "4", "4", "2.5" and "16.2", the sizes from "6−φ1.4" and "2−φ1.8".
    #[test]
    fn the_holes_of_a_slide_switch_are_read_off_its_drawing() {
        // page points: 1 mm = 4 pt, the drawing at (100, 100); the picture at 4 px a point
        let mm = |x: f64, y: f64| (100.0 + (x * 4.0) as f32, 100.0 - (y * 4.0) as f32);
        let mut holes = vec![];
        for (k, (x, y)) in [(-4.0, -1.25), (0.0, -1.25), (4.0, -1.25), (-4.0, 1.25), (0.0, 1.25), (4.0, 1.25)].into_iter().enumerate() {
            holes.push((mm(x, y), 1.4 * 4.0 * 0.6 / 2.0, false, (k + 1).to_string()));
        }
        for x in [-8.1, 8.1] {
            holes.push((mm(x, 0.0), 1.8 * 4.0 * 0.6 / 2.0, true, String::new()));
        }
        let (k, origin) = (4.0f32, (50.0f32, 80.0f32));
        let rings: Vec<_> = holes.iter().map(|h| ((h.0.0 - origin.0) * k, (h.0.1 - origin.1) * k, h.1 * k, h.2)).collect();
        let img = picture(400, 160, &rings);
        let drawn = find_circles(&img, k, origin, 0.6, 6.0);
        assert_eq!(drawn.len(), 8, "{drawn:?}");
        assert_eq!(drawn.iter().filter(|h| h.filled).count(), 2);
        let mut words = vec![word("16.2", 100.0, 85.0), word("4", 92.0, 88.0), word("4", 108.0, 88.0), word("2.5", 120.0, 100.0), word("6−φ1.4", 115.0, 115.0), word("2−φ1.8", 125.0, 85.0)];
        for (p, h) in holes.iter().enumerate().take(6) {
            // the numbers stand beside each hole, outside its row
            let dy = if p < 3 { 5.0 } else { -5.0 };
            words.push(word(&format!("({})", h.3), h.0.0 - 3.0, h.0.1 + dy));
        }
        let l = layout(&drawn, &words, None).unwrap();
        assert!((l.mm_per_pt - 0.25).abs() < 0.005, "{}", l.mm_per_pt);
        let mut got: Vec<(String, f64, f64, f64)> = l.holes.iter().map(|h| (h.pin.clone().unwrap_or("MP".into()), h.x, h.y, h.d)).collect();
        got.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let want = [("1", -4.0, -1.25, 1.4), ("2", 0.0, -1.25, 1.4), ("3", 4.0, -1.25, 1.4), ("4", -4.0, 1.25, 1.4), ("5", 0.0, 1.25, 1.4), ("6", 4.0, 1.25, 1.4), ("MP", -8.1, 0.0, 1.8), ("MP", 8.1, 0.0, 1.8)];
        for (g, w) in got.iter().zip(want) {
            assert_eq!(g.0, w.0);
            assert!((g.1 - w.1).abs() < 0.06 && (g.2 - w.2).abs() < 0.06 && g.3 == w.3, "{g:?} vs {w:?}");
        }
        assert!(l.holes.iter().all(|h| h.d_printed));
    }

    /// A drawing without numbers between the holes is not given a scale out of nothing; with the scale given it is read.
    #[test]
    fn a_drawing_without_lengths_needs_the_scale() {
        let img = picture(200, 80, &[(50.0, 40.0, 8.0, false), (110.0, 40.0, 8.0, false)]);
        let drawn = find_circles(&img, 4.0, (0.0, 0.0), 0.6, 6.0);
        assert_eq!(drawn.len(), 2);
        assert!(layout(&drawn, &[], None).is_err());
        let l = layout(&drawn, &[], Some(2.5 / 15.0)).unwrap();
        assert_eq!((l.holes[0].x.abs(), l.holes[0].d_printed), (1.25, false));
    }

    #[test]
    fn size_notes_and_labels() {
        assert_eq!(size_note("6−φ1.4"), Some((Some(6), 1.4)));
        assert_eq!(size_note("2-ø1.8"), Some((Some(2), 1.8)));
        assert_eq!(size_note("φ 1.3"), Some((None, 1.3)));
        assert_eq!(size_note("16.2"), None);
        assert_eq!((pin_label("(4)"), pin_label("12"), pin_label("2.5")), (Some("4".into()), Some("12".into()), None));
    }
}
