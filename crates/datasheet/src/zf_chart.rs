//! The impedance chart of a ferrite bead or a choke on a maker's product page (Murata draws |Z|, R and X against a log
//! frequency axis as an SVG), saved from the browser and read into curves of (Hz, Ω) without setting anything by hand:
//! the frequency axis from the row of tick labels with a unit's letter ("1M", "10M", "1G"), the impedance axis from the
//! column of the other number labels (linear, or log when they go up by decades), and the curves from the coloured lines
//! (grey and black are the grid and the frame). Which curve is |Z| is the one above the others; R is the one that meets
//! |Z| at |Z|'s peak (the reactance is zero there), X the rest. The page's own legend is not in the SVG, so the
//! roles are a guess the form shows and lets the person change.

use crate::svg::{self, SvgPage};

/// What a curve of the chart is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// |Z|
    Z,
    /// The resistive part R
    R,
    /// The reactance X (or |X|)
    X,
    /// Not told (a fourth curve)
    Other,
}

/// One curve: its colour as the SVG writes it and its points (Hz, Ω), low frequencies first.
#[derive(Clone, Debug, PartialEq)]
pub struct ZfCurve {
    pub colour: String,
    pub role: Role,
    pub points: Vec<(f64, f64)>,
}

impl ZfCurve {
    /// The value at `f` (Hz): straight between the points on the log frequency axis; None outside the curve.
    pub fn at(&self, f: f64) -> Option<f64> {
        let (first, last) = (self.points.first()?, self.points.last()?);
        // the ends within a hundredth of a decade (a curve drawn to the frame's edge, a label's frequency at it)
        if (f.log10() - first.0.log10()).abs() < 0.01 {
            return Some(first.1);
        }
        if (f.log10() - last.0.log10()).abs() < 0.01 {
            return Some(last.1);
        }
        self.points.windows(2).find(|w| w[0].0 <= f && f <= w[1].0).map(|w| {
            let t = if w[1].0 > w[0].0 { (f.ln() - w[0].0.ln()) / (w[1].0.ln() - w[0].0.ln()) } else { 0.0 };
            w[0].1 + t * (w[1].1 - w[0].1)
        })
    }

    /// The frequency span (Hz).
    pub fn span(&self) -> Option<(f64, f64)> {
        Some((self.points.first()?.0, self.points.last()?.0))
    }
}

/// The chart read.
#[derive(Clone, Debug, Default)]
pub struct ZfChart {
    pub curves: Vec<ZfCurve>,
    /// The impedance axis is logarithmic.
    pub y_log: bool,
    /// The frequency labels and the impedance labels the axes were set from.
    pub x_ticks: Vec<f64>,
    pub y_ticks: Vec<f64>,
}

impl ZfChart {
    pub fn curve(&self, role: Role) -> Option<&ZfCurve> {
        self.curves.iter().find(|c| c.role == role)
    }

    /// The frequencies a curve is read at for a fit: 1, 2, 3, 5 and 7 of each decade, inside the span of |Z|.
    pub fn sample_freqs(&self) -> Vec<f64> {
        let Some((a, b)) = self.curve(Role::Z).and_then(ZfCurve::span) else { return vec![] };
        let mut out = vec![];
        let mut d = 10f64.powf(a.log10().floor());
        while d <= b * 1.001 {
            for k in [1.0, 2.0, 3.0, 5.0, 7.0] {
                let f = d * k;
                if f >= a * 0.999 && f <= b * 1.001 {
                    out.push(f);
                }
            }
            d *= 10.0;
        }
        out
    }
}

/// A straight-line fit v = a + b·p of (position, value) points: (a, b).
fn line(pts: &[(f64, f64)]) -> Option<(f64, f64)> {
    let n = pts.len() as f64;
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
    let (sxx, sxy) = pts.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 * p.0, s.1 + p.0 * p.1));
    let d = n * sxx - sx * sx;
    if pts.len() < 2 || d.abs() < 1e-12 {
        return None;
    }
    let b = (n * sxy - sx * sy) / d;
    Some(((sy - b * sx) / n, b))
}

/// The labels with their places: (text, value, x of the centre, y as the SVG places the text). The y is the text's own `y`
/// (the baseline), not the middle of its letters: a chart script puts the text's y on the tick and moves the letters with
/// `dy`, which the reader does not follow (Raphaël's labels sit 4 points below their y, the middle 3.6 points above it).
fn labels(page: &SvgPage) -> Vec<(String, f64, f64, f64)> {
    page.words
        .iter()
        .filter_map(|w| {
            let v = crate::graph::tick_value(&w.text)?;
            Some((w.text.clone(), v, ((w.rect.x0 + w.rect.x1) / 2.0) as f64, (w.rect.y0 + 0.8 * (w.rect.y1 - w.rect.y0)) as f64))
        })
        .collect()
}

/// Is a colour a grey (the grid, the frame, the labels): its red, green and blue within a few steps of each other.
fn grey(colour: &str) -> bool {
    let c = colour.trim().to_ascii_lowercase();
    let rgb: Option<[u8; 3]> = if let Some(h) = c.strip_prefix('#') {
        let h: String = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
        (h.len() == 6).then(|| [0, 2, 4].map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0)))
    } else if let Some(inner) = c.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let v: Vec<u8> = inner.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        (v.len() == 3).then(|| [v[0], v[1], v[2]])
    } else {
        Some(match c.as_str() {
            "black" | "gray" | "grey" | "silver" | "white" | "lightgray" | "lightgrey" | "darkgray" | "darkgrey" => [0, 0, 0],
            _ => [255, 0, 0],
        })
    };
    rgb.is_none_or(|[r, g, b]| r.max(g).max(b) - r.min(g).min(b) < 24)
}

/// Reads an impedance chart saved as SVG.
pub fn read(svg_text: &str) -> Result<ZfChart, String> {
    let page = svg::read(svg_text)?;
    let all = labels(&page);
    // the frequency axis: the row of labels (one height) with the most different values that carry a unit's letter
    let mut rows: Vec<Vec<&(String, f64, f64, f64)>> = vec![];
    for l in all.iter().filter(|l| l.0.ends_with(['k', 'K', 'M', 'G']) && l.1 > 0.0) {
        match rows.iter_mut().find(|r| (r[0].3 - l.3).abs() < 2.0) {
            Some(r) => r.push(l),
            None => rows.push(vec![l]),
        }
    }
    let distinct = |r: &Vec<&(String, f64, f64, f64)>| {
        let mut v: Vec<i64> = r.iter().map(|l| (l.1.log10() * 100.0).round() as i64).collect();
        v.sort();
        v.dedup();
        v.len()
    };
    let xrow = rows.into_iter().filter(|r| distinct(r) >= 2).max_by_key(distinct).ok_or("周波数の目盛り (1M・10M・1G のような、単位の文字の付いた数) が見つかりません。製品ページのインピーダンスの図を SVG で保存したものを使ってください")?;
    let x_fit = line(&xrow.iter().map(|l| (l.2, l.1.log10())).collect::<Vec<_>>()).ok_or("周波数の目盛りから軸を決められません")?;
    let xrow_y = xrow[0].3;
    let mut x_ticks: Vec<f64> = xrow.iter().map(|l| l.1).collect();
    x_ticks.sort_by(f64::total_cmp);
    x_ticks.dedup();
    // the impedance axis: the column (one x) of the other labels with the most different heights; 0 is left out (a log
    // axis has none, and the page sets its 0 a few points off its line)
    let mut cols: Vec<Vec<&(String, f64, f64, f64)>> = vec![];
    for l in all.iter().filter(|l| (l.3 - xrow_y).abs() > 3.0 && l.1 > 0.0) {
        match cols.iter_mut().find(|c| (c[0].2 - l.2).abs() < 3.0) {
            Some(c) => c.push(l),
            None => cols.push(vec![l]),
        }
    }
    let heights = |c: &Vec<&(String, f64, f64, f64)>| {
        let mut v: Vec<i64> = c.iter().map(|l| l.3.round() as i64).collect();
        v.sort();
        v.dedup();
        v.len()
    };
    let ycol = cols.into_iter().filter(|c| heights(c) >= 2).max_by_key(heights).ok_or("インピーダンスの目盛り (縦の軸の数) が見つかりません")?;
    let mut yv: Vec<(f64, f64)> = ycol.iter().map(|l| (l.3, l.1)).collect();
    yv.sort_by(|a, b| b.0.total_cmp(&a.0));
    yv.dedup_by(|a, b| (a.0 - b.0).abs() < 0.5);
    // a log axis: the labels go up by the same factor of ten or more
    let ratios: Vec<f64> = yv.windows(2).map(|w| w[1].1 / w[0].1).collect();
    let y_log = ratios.len() >= 2 && ratios.iter().all(|r| *r >= 9.0 && (r / ratios[0] - 1.0).abs() < 0.01);
    let y_fit = line(&yv.iter().map(|(y, v)| (*y, if y_log { v.log10() } else { *v })).collect::<Vec<_>>()).ok_or("インピーダンスの目盛りから軸を決められません")?;
    let mut y_ticks: Vec<f64> = yv.iter().map(|p| p.1).collect();
    y_ticks.sort_by(f64::total_cmp);
    // the plot's span on the frequency axis: from the lowest to the highest label
    let (xmin, xmax) = (xrow.iter().map(|l| l.2).fold(f64::MAX, f64::min), xrow.iter().map(|l| l.2).fold(f64::MIN, f64::max));
    // the curves: the coloured lines, one per colour, their points along the frequency
    let mut colours: Vec<String> = vec![];
    for l in page.lines.iter().filter(|l| !grey(&l.colour) && !l.dashed) {
        if !colours.contains(&l.colour) {
            colours.push(l.colour.clone());
        }
    }
    let mut curves: Vec<ZfCurve> = colours
        .iter()
        .filter_map(|c| {
            let mut pts: Vec<(f64, f64)> = page.lines.iter().filter(|l| &l.colour == c).flat_map(|l| l.points.iter().map(|p| (p.0 as f64, p.1 as f64))).filter(|p| p.0 >= xmin - 1.0 && p.0 <= xmax + 1.0).collect();
            pts.sort_by(|a, b| a.0.total_cmp(&b.0));
            pts.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-3);
            let points: Vec<(f64, f64)> = pts
                .iter()
                .map(|(x, y)| {
                    let v = y_fit.0 + y_fit.1 * y;
                    (10f64.powf(x_fit.0 + x_fit.1 * x), if y_log { 10f64.powf(v) } else { v })
                })
                .collect();
            (points.len() >= 5).then(|| ZfCurve { colour: c.clone(), role: Role::Other, points })
        })
        .collect();
    if curves.is_empty() {
        return Err("色の付いた曲線が見つかりません (灰色と黒は目盛りの線として除きます)".into());
    }
    // the roles: |Z| the highest; R the one nearest |Z| at |Z|'s peak; X the next
    let mean = |c: &ZfCurve| c.points.iter().map(|p| p.1).sum::<f64>() / c.points.len() as f64;
    let z = (0..curves.len()).max_by(|a, b| mean(&curves[*a]).total_cmp(&mean(&curves[*b]))).unwrap_or(0);
    curves[z].role = Role::Z;
    let peak = curves[z].points.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or_default();
    let mut rest: Vec<(usize, f64)> = (0..curves.len()).filter(|i| *i != z).filter_map(|i| curves[i].at(peak.0).map(|v| (i, (v - peak.1).abs()))).collect();
    rest.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (k, (i, _)) in rest.iter().enumerate() {
        curves[*i].role = match k {
            0 => Role::R,
            1 => Role::X,
            _ => Role::Other,
        };
    }
    Ok(ZfChart { curves, y_log, x_ticks, y_ticks })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The x of a frequency and the y of an impedance on a chart drawn like Murata's (1 MHz at x 50.35, a decade 75.41
    /// wide; 0 Ω at y 243 and 300 Ω at y 10).
    fn px(f: f64) -> f64 {
        50.35 + 75.41 * (f / 1e6).log10()
    }
    fn py(z: f64) -> f64 {
        243.0 - z * (233.0 / 300.0)
    }

    /// A chart built like the product page's (Raphaël): the frame and grid in black and grey, the tick labels twice with
    /// a `tspan` each, the impedance labels moved left by a `matrix` and the 0 a few points off, a turned axis title, and
    /// |Z| (red), R (blue) and X (orange) as paths of many points.
    fn murata_like(z: impl Fn(f64) -> (f64, f64)) -> String {
        let mut s = String::from(r##"<svg height="290" version="1.1" width="380" xmlns="http://www.w3.org/2000/svg"><desc>Created with Raphaël 2.3.0</desc>"##);
        s += r##"<path fill="none" stroke="#000000" d="M50.34,243L352,243" stroke-width="1"></path><path fill="none" stroke="#000000" d="M50.34,10L352,10"></path>"##;
        for _ in 0..2 {
            for (t, f) in [("1M", 1e6), ("10M", 1e7), ("100M", 1e8), ("1G", 1e9), ("10G", 1e10)] {
                s += &format!(r##"<path fill="none" stroke="#aaaaaa" d="M{x},243L{x},10" stroke-width="0.5"></path><text x="{x}" y="251" text-anchor="middle" font-size="12px" transform="matrix(1,0,0,1,0,0)"><tspan dy="4">{t}</tspan></text>"##, x = px(f));
            }
        }
        s += r##"<text x="50.34" y="240" text-anchor="middle" font-size="12px" transform="matrix(1,0,0,1,-5.5,0)"><tspan dy="4">0</tspan></text>"##;
        for v in [100.0, 200.0, 300.0] {
            s += &format!(r##"<text x="50.34" y="{y}" text-anchor="middle" font-size="12px" transform="matrix(1,0,0,1,-12.17,0)"><tspan dy="4">{v}</tspan></text>"##, y = py(v));
        }
        s += r##"<text x="10" y="126.5" text-anchor="middle" font-size="14px" transform="matrix(0,-1,1,0,-116.5,136.5)"><tspan dy="5">Reactance[ohm]</tspan></text>"##;
        for (k, colour) in ["#ea002a", "#0078c0", "#e47800"].iter().enumerate() {
            let pts: Vec<String> = (0..=300).map(|i| 1e6 * 10f64.powf(i as f64 / 100.0)).map(|f| {
                let (r, x) = z(f);
                let v = [r.hypot(x), r, x.abs()][k];
                format!("{:.2},{:.2}", px(f), py(v))
            }).collect();
            s += &format!(r##"<path fill="none" stroke="{colour}" d="M{}" stroke-width="2"></path>"##, pts.join("L"));
        }
        s + "</svg>"
    }

    /// One L‖R‖C section: (R, X) at f.
    fn section(f: f64) -> (f64, f64) {
        let (l, r, c) = (0.6e-6, 280.0, 0.5e-12);
        let w = 2.0 * std::f64::consts::PI * f;
        let (g, b) = (1.0 / r, w * c - 1.0 / (w * l));
        let d = g * g + b * b;
        (g / d, -b / d)
    }

    #[test]
    fn a_product_pages_chart_reads_into_its_three_curves() {
        let c = read(&murata_like(section)).unwrap();
        assert!(!c.y_log);
        assert_eq!(c.x_ticks, vec![1e6, 1e7, 1e8, 1e9, 1e10]);
        assert_eq!(c.y_ticks, vec![100.0, 200.0, 300.0]);
        assert_eq!(c.curves.iter().map(|k| (k.colour.as_str(), k.role)).collect::<Vec<_>>(), vec![("#ea002a", Role::Z), ("#0078c0", Role::R), ("#e47800", Role::X)]);
        for f in [3e6, 30e6, 100e6, 300e6, 1e9] {
            let (r, x) = section(f);
            let z = c.curve(Role::Z).unwrap().at(f).unwrap();
            assert!((z - r.hypot(x)).abs() < 1.0, "|Z| at {f}: {z} for {}", r.hypot(x));
            assert!((c.curve(Role::R).unwrap().at(f).unwrap() - r).abs() < 1.0);
        }
        // 1 MHz to 1 GHz in 1-2-3-5-7 steps (the curves end at 1 GHz)
        let f = c.sample_freqs();
        assert_eq!((f.first().copied(), f.last().copied(), f.len()), (Some(1e6), Some(1e9), 16));
    }

    #[test]
    fn a_page_without_a_chart_says_what_is_missing() {
        assert!(read("<svg><text x='1' y='1'>hello</text></svg>").unwrap_err().contains("周波数の目盛り"));
        assert!(grey("#aaaaaa") && grey("#000") && grey("rgb(10, 12, 9)") && !grey("#ea002a") && !grey("rgb(0,120,192)"));
    }
}

/// The real chart of BLM18PG221SN1's product page, kept outside the repository (the maker's drawing is not ours to
/// ship): the readings agree with the bundled series table, which was read from the same chart by hand.
#[cfg(test)]
#[test]
fn the_product_pages_chart_of_a_bead_reads_like_its_table() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../microohm-meter/BLM18PG221SN1_zf.svg");
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let c = read(&text).unwrap();
    assert_eq!(c.curves.iter().map(|k| (k.colour.as_str(), k.role)).collect::<Vec<_>>(), vec![("#ea002a", Role::Z), ("#0078c0", Role::R), ("#e47800", Role::X)]);
    for (f, z, r) in [(100e6, 231.0, 209.7), (300e6, 276.8, f64::NAN)] {
        let zv = c.curve(Role::Z).unwrap().at(f).unwrap();
        assert!((zv / z - 1.0).abs() < 0.02, "|Z| at {f}: {zv}");
        if r.is_finite() {
            let rv = c.curve(Role::R).unwrap().at(f).unwrap();
            assert!((rv / r - 1.0).abs() < 0.02, "R at {f}: {rv}");
        }
    }
}
