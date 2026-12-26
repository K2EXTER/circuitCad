//! A graph for the report as an SVG on white paper: lines over linear or logarithmic axes, thinned to what the paper shows.

use super::escape;

/// The colours of the lines, dark enough for white paper and print.
const COLORS: [&str; 8] = ["#1565c0", "#c62828", "#2e7d32", "#e07b00", "#6a1b9a", "#00838f", "#5d4037", "#455a64"];

pub fn color(k: usize) -> &'static str {
    COLORS[k % COLORS.len()]
}

#[derive(Clone, Debug, Default)]
pub struct Axis {
    /// "時間", "周波数".
    pub label: String,
    pub unit: String,
    pub log: bool,
    /// No SI prefix on the numbers (dB, degrees, %).
    pub plain: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub name: String,
    pub pts: Vec<[f64; 2]>,
    pub color: String,
    /// A dot at every point (a few measured ones).
    pub dots: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Chart {
    pub x: Axis,
    pub y: Axis,
    pub lines: Vec<Line>,
    /// (at, colour): a ring round a point.
    pub marks: Vec<([f64; 2], String)>,
}

/// The picture, and the room round the plot for the numbers.
const W: f64 = 900.0;
const H: f64 = 300.0;
const LEFT: f64 = 72.0;
const RIGHT: f64 = 30.0;
const TOP: f64 = 10.0;
const BOTTOM: f64 = 44.0;

fn tick_text(v: f64, a: &Axis) -> String {
    let v = if v.abs() < 1e-12 { 0.0 } else { v };
    let n = if a.plain {
        let s = format!("{v:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        sim_core::format_value((v * 1e12).round() / 1e12).replace('u', "µ")
    };
    format!("{n}{}", a.unit)
}

/// The ticks of `lo..hi`: steps of 1, 2 or 5; the decades of a logarithmic axis (more between them when there are few).
fn ticks(lo: f64, hi: f64, log: bool, about: f64) -> Vec<f64> {
    if log {
        let (a, b) = (lo.log10().floor() as i32, hi.log10().ceil() as i32);
        let between: &[f64] = if hi / lo < 200.0 { &[1.0, 2.0, 5.0] } else { &[1.0] };
        return (a..=b).flat_map(|d| between.iter().map(move |m| m * 10f64.powi(d))).filter(|x| *x >= lo * 0.999 && *x <= hi * 1.001).collect();
    }
    let raw = (hi - lo) / about;
    let p = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * p).find(|s| *s >= raw).unwrap_or(raw);
    let first = (lo / step - 1e-9).ceil() as i64;
    (first..).map(|k| k as f64 * step).take_while(|x| *x <= hi + 1e-9 * step).take(50).collect()
}

fn span(v: impl Iterator<Item = f64>, log: bool, pad: f64) -> (f64, f64) {
    let (lo, hi) = v.filter(|x| x.is_finite() && (!log || *x > 0.0)).fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
    if lo > hi {
        return if log { (1.0, 10.0) } else { (0.0, 1.0) };
    }
    if log {
        return if hi > lo * 1.01 { (lo, hi) } else { (lo / 2.0, hi * 2.0) };
    }
    let room = if hi - lo > 1e-9 * hi.abs().max(lo.abs()) { pad * (hi - lo) } else { (0.1 * hi.abs()).max(1e-6) };
    (lo - room, hi + room)
}

impl Chart {
    pub fn svg(&self) -> String {
        let pts = || self.lines.iter().flat_map(|l| &l.pts);
        let (x0, x1) = span(pts().map(|p| p[0]), self.x.log, 0.0);
        let (y0, y1) = span(pts().map(|p| p[1]), self.y.log, 0.06);
        let f = |v: f64, a: f64, b: f64, log: bool| if log { (v.max(1e-300) / a).ln() / (b / a).ln() } else { (v - a) / (b - a) };
        let px = |v: f64| LEFT + f(v, x0, x1, self.x.log) * (W - LEFT - RIGHT);
        let py = |v: f64| H - BOTTOM - f(v, y0, y1, self.y.log) * (H - TOP - BOTTOM);
        let mut s = format!("<svg class=\"chart\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {W} {H}\">");
        for t in ticks(x0, x1, self.x.log, 8.0) {
            let x = px(t);
            s += &format!("<path class=\"grid\" d=\"M{x:.1} {TOP}V{:.1}\"/><text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{}</text>", H - BOTTOM, H - BOTTOM + 15.0, escape(&tick_text(t, &self.x)));
        }
        for t in ticks(y0, y1, self.y.log, 5.0) {
            let y = py(t);
            s += &format!("<path class=\"grid\" d=\"M{LEFT} {y:.1}H{:.1}\"/><text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\">{}</text>", W - RIGHT, LEFT - 5.0, y + 4.0, escape(&tick_text(t, &self.y)));
        }
        s += &format!("<rect class=\"frame\" x=\"{LEFT}\" y=\"{TOP}\" width=\"{:.1}\" height=\"{:.1}\"/>", W - LEFT - RIGHT, H - TOP - BOTTOM);
        s += &format!("<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\">{}</text>", 0.5 * (LEFT + W - RIGHT), H - 8.0, escape(&self.x.label));
        for l in &self.lines {
            let shown: Vec<(f64, f64)> = l.pts.iter().filter(|p| p[0].is_finite() && p[1].is_finite() && (!self.y.log || p[1] > 0.0) && (!self.x.log || p[0] > 0.0)).map(|p| (px(p[0]), py(p[1]))).collect();
            let d: Vec<String> = thin(&shown).iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
            s += &format!("<polyline points=\"{}\" stroke=\"{}\"/>", d.join(" "), l.color);
            if l.dots {
                for (x, y) in &shown {
                    s += &format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"3\" fill=\"{}\"/>", l.color);
                }
            }
        }
        for (p, c) in &self.marks {
            s += &format!("<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"5\" fill=\"none\" stroke=\"{c}\" stroke-width=\"2\"/>", px(p[0]), py(p[1]));
        }
        s += "</svg>";
        let names: Vec<String> = self.lines.iter().filter(|l| !l.name.is_empty()).map(|l| format!("<span style=\"color:{}\">■</span> {}", l.color, escape(&l.name))).collect();
        format!("<figure>{s}<figcaption>{}</figcaption></figure>", names.join("　"))
    }
}

/// Keeps, of the points that fall on the same half pixel across, the first, the lowest, the highest and the last.
fn thin(p: &[(f64, f64)]) -> Vec<(f64, f64)> {
    // (a path that comes back on itself, like one on an SOA graph, is kept as it is)
    if p.len() < 3000 || p.windows(2).any(|w| w[1].0 < w[0].0 - 1e-6) {
        return p.to_vec();
    }
    let mut out = vec![];
    let mut i = 0;
    while i < p.len() {
        let bin = (2.0 * p[i].0).floor();
        let j = i + p[i..].iter().take_while(|q| (2.0 * q.0).floor() == bin).count().max(1);
        let by = |a: &usize, b: &usize| p[*a].1.total_cmp(&p[*b].1);
        let mut keep = vec![i, (i..j).min_by(by).unwrap_or(i), (i..j).max_by(by).unwrap_or(i), j - 1];
        keep.sort_unstable();
        keep.dedup();
        out.extend(keep.into_iter().map(|k| p[k]));
        i = j;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ticks_are_round_and_the_peaks_survive_the_thinning() {
        assert_eq!(ticks(-0.1, 1.0, false, 5.0), vec![0.0, 0.5, 1.0]);
        assert_eq!(ticks(10.0, 1e5, true, 5.0), vec![10.0, 100.0, 1e3, 1e4, 1e5]);
        let mut p: Vec<(f64, f64)> = (0..100_000).map(|k| (k as f64 * 0.008, 0.0)).collect();
        p[50_001].1 = 7.0;
        let t = thin(&p);
        assert!(t.len() < 7000 && t.iter().any(|q| q.1 == 7.0), "{}", t.len());
        let c = Chart { lines: vec![Line { name: "V(<a>)".into(), pts: vec![[0.0, 1.0], [1.0, 1.0]], color: color(0).into(), dots: false }], ..Default::default() };
        assert!(c.svg().contains("V(&lt;a&gt;)") && !c.svg().contains("NaN"));
    }
}
