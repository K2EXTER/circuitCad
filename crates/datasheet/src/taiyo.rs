//! Taiyo Yuden's spec sheet of a chip multilayer ceramic capacitor (the "_SS" PDF of a part's page in TY-COMPAS): the first
//! page's L, W, T rows ("L寸法 3.2 ±0.30 mm"), and the "Electrical Characteristics Data" page after it: the line under the
//! part number ("25V 3225 X7R 10uF +/- 10% t=2.1mmMAX") and two of its charts, which are vectors with text tick labels:
//! the impedance and ESR against frequency (both logarithmic, MHz) and the capacitance change against DC bias (%).
//! The result is the same as Murata's sheet's (`murata::MlccSheet`).

use crate::murata::MlccSheet;
use crate::{Datasheet, Rect, Word};

/// Reads a spec sheet. The error says in Japanese what could not be read.
pub fn read(ds: &Datasheet) -> Result<MlccSheet, String> {
    let page = (0..ds.page_count()).find(|&p| ds.words(p).iter().any(|w| w.text.starts_with("Impedance"))).ok_or("インピーダンスと ESR の図がありません。太陽誘電のスペックシート (特性データ) ではないようです")?;
    let words = ds.words(page);
    let mut s = header(words)?;
    s.dims = dims(ds).ok_or("寸法 (L寸法・W寸法・T寸法) が読めません。特性データだけの PDF ではなく、スペックシート (…_SS.pdf) を使ってください")?;
    let zh = words.iter().find(|w| w.text.starts_with("Impedance")).ok_or("インピーダンスの図の見出しがありません")?;
    let (xs, ys, area) = chart(words, zh).ok_or("インピーダンスの図の目盛りが読めません")?;
    // the frequency axis is in MHz (its title says)
    let k = if words.iter().any(|w| w.text.contains("[MHz]")) { 1e6 } else if words.iter().any(|w| w.text.contains("[kHz]")) { 1e3 } else { 1.0 };
    let mut long: Vec<Vec<(f64, f64)>> = ds.vector_curves(page, area).into_iter().filter(|c| c.points.len() >= 50).map(|c| c.points.iter().map(|p| (xs.at(p.0) * k, ys.at(p.1))).collect()).collect();
    if long.len() < 2 {
        return Err(format!("インピーダンスの図の線が 2 本ありません ({} 本)", long.len()));
    }
    for c in &mut long {
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    // |Z| lies above the ESR (at the low frequencies by far)
    long.sort_by(|a, b| b[0].1.total_cmp(&a[0].1));
    s.z = long[0].clone();
    s.esr = long[1].clone();
    // the DC bias chart (a temperature compensating part's may be left out)
    if let Some(bh) = words.iter().find(|w| w.text == "Bias" && words.iter().any(|c| c.text.starts_with("Char") && (c.rect.y0 - w.rect.y0).abs() < 2.0)) {
        let (xs, ys, area) = chart(words, bh).ok_or("DC バイアスの図の目盛りが読めません")?;
        if let Some(c) = ds.vector_curves(page, area).into_iter().filter(|c| c.points.len() >= 20).max_by_key(|c| c.points.len()) {
            let mut v: Vec<(f64, f64)> = c.points.iter().map(|p| (xs.at(p.0), ys.at(p.1))).collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            s.dc_bias = v;
        }
    }
    Ok(s)
}

/// The line under the part number: "25V 3225 X7R 10uF +/- 10% t=2.1mmMAX" (the first of the two, the metric one).
fn header(words: &[Word]) -> Result<MlccSheet, String> {
    // "○MLAST32NSB7106KTNB25_(TMK325B7106KN-TR)", or without the old name in the newer sheets
    let is_pn = |t: &str| {
        let p = t.trim_start_matches('○').split("_(").next().unwrap_or("");
        p.len() >= 15 && p.starts_with('M') && p.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    };
    let pn = words.iter().find(|w| is_pn(&w.text)).ok_or("型番 (MSAS…・MLAS… など) が見つかりません。太陽誘電のスペックシートではないようです")?;
    let part = pn.text.trim_start_matches('○').split("_(").next().unwrap_or("").to_string();
    // the next line down that starts with the rated voltage ("25V"; the first chart's title is beside it, a little higher)
    let below: Vec<&Word> = words.iter().filter(|w| w.rect.y0 > pn.rect.y1 && w.rect.y0 < pn.rect.y1 + 30.0).collect();
    let y = below.iter().filter(|w| w.text.strip_suffix('V').is_some_and(|v| v.parse::<f64>().is_ok())).map(|w| w.rect.y0).fold(f32::MAX, f32::min);
    let mut line: Vec<&Word> = below.into_iter().filter(|w| (w.rect.y0 - y).abs() < 2.0).collect();
    line.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
    let t: Vec<String> = line.iter().map(|w| w.text.replace(['μ', 'µ'], "u")).collect();
    let bad = || format!("型番の下の行が読めません: {}", t.join(" "));
    if t.len() < 6 {
        return Err(bad());
    }
    let volts: f64 = t[0].trim_end_matches('V').parse().map_err(|_| bad())?;
    let size = inch(&t[1]).ok_or_else(|| format!("大きさ {} の inch の呼び名が分かりません", t[1]))?;
    let cap = cap_value(&t[3]).ok_or_else(|| format!("容量が読めません: {}", t[3]))?;
    // "+/- 10%", "+/- 0.25pF"
    let tol = match t.iter().position(|x| x == "+/-") {
        Some(i) => format!("±{}", t.get(i + 1).ok_or_else(bad)?),
        None => return Err(bad()),
    };
    Ok(MlccSheet { part, size_code: format!("{}/{size}", t[1]), temp_char: t[2].clone(), cap, tol, volts, ..Default::default() })
}

/// The metric size's inch name.
fn inch(metric: &str) -> Option<&'static str> {
    Some(match metric {
        "0603" => "0201",
        "1005" => "0402",
        "1608" => "0603",
        "2012" => "0805",
        "3216" => "1206",
        "3225" => "1210",
        "4532" => "1812",
        "5750" => "2220",
        _ => return None,
    })
}

/// "10uF", "0.1uF", "1000pF", "4.7nF" in farads.
fn cap_value(t: &str) -> Option<f64> {
    let t = t.trim().trim_end_matches('F');
    let (num, k) = match t.chars().last()? {
        'p' => (&t[..t.len() - 1], 1e-12),
        'n' => (&t[..t.len() - 1], 1e-9),
        'u' => (&t[..t.len() - 1], 1e-6),
        _ => return None,
    };
    num.parse::<f64>().ok().map(|v| v * k)
}

/// The rows "L寸法 3.2 ±0.30 mm", "W寸法 …", "T寸法 …" of any page, as "3.2±0.30".
fn dims(ds: &Datasheet) -> Option<[String; 3]> {
    (0..ds.page_count()).find_map(|p| {
        let words = ds.words(p);
        let one = |key: &str| -> Option<String> {
            let h = words.iter().find(|w| w.text == key)?;
            let mut line: Vec<&Word> = words.iter().filter(|w| (w.rect.y0 - h.rect.y0).abs() < 2.0 && w.rect.x0 > h.rect.x1).collect();
            line.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
            let v = line.first()?;
            let t = line.get(1).filter(|w| w.text.starts_with('±') || w.text.starts_with('+'))?;
            v.text.parse::<f64>().ok()?;
            Some(format!("{}{}", v.text, t.text.replace('－', "-").replace('−', "-")))
        };
        Some([one("L寸法")?, one("W寸法")?, one("T寸法")?])
    })
}

/// An axis from its tick labels: value (or its log) against position, fitted through the labels.
#[derive(Clone, Copy, Debug)]
struct Axis {
    p0: f32,
    v0: f64,
    p1: f32,
    v1: f64,
    log: bool,
}

impl Axis {
    fn at(&self, p: f32) -> f64 {
        let t = ((p - self.p0) / (self.p1 - self.p0)) as f64;
        if self.log { 10f64.powf(self.v0 + t * (self.v1 - self.v0)) } else { self.v0 + t * (self.v1 - self.v0) }
    }

    /// From (position, value) ticks, in order along the axis; None when a label is off the line of the others (misread).
    fn of(ticks: &[(f32, f64)]) -> Option<Axis> {
        if ticks.len() < 3 {
            return None;
        }
        let log = ticks.iter().all(|t| t.1 > 0.0) && ticks.windows(3).all(|w| ((w[2].1 / w[1].1) / (w[1].1 / w[0].1) - 1.0).abs() < 0.01);
        let v = |x: f64| if log { x.log10() } else { x };
        let (a, b) = (ticks[0], ticks[ticks.len() - 1]);
        let ax = Axis { p0: a.0, v0: v(a.1), p1: b.0, v1: v(b.1), log };
        let step = (b.0 - a.0).abs() / (ticks.len() - 1) as f32;
        let ok = ticks.iter().all(|t| {
            let p = a.0 + (b.0 - a.0) * ((v(t.1) - ax.v0) / (ax.v1 - ax.v0)) as f32;
            (p - t.0).abs() < step * 0.1
        });
        ok.then_some(ax)
    }
}

/// A chart under its heading: the number words in the area below it, the lowest row of them the horizontal axis's labels,
/// the others the vertical axis's; and the plot between them.
fn chart(words: &[Word], heading: &Word) -> Option<(Axis, Axis, Rect)> {
    let (hx, hy) = (heading.rect.x0, heading.rect.y1);
    let nums: Vec<(&Word, f64)> = words.iter().filter(|w| w.rect.y0 > hy && w.rect.y0 < hy + 170.0 && w.rect.x0 > hx - 110.0 && w.rect.x1 < hx + 160.0).filter_map(|w| Some((w, crate::graph::tick_value(&w.text)?))).collect();
    let bottom = nums.iter().map(|n| n.0.rect.y0).fold(f32::MIN, f32::max);
    let mut xs: Vec<(f32, f64)> = nums.iter().filter(|n| (n.0.rect.y0 - bottom).abs() < 2.0).map(|n| ((n.0.rect.x0 + n.0.rect.x1) / 2.0, n.1)).collect();
    // the vertical labels end at one x, left of the plot
    let col: Vec<&(&Word, f64)> = nums.iter().filter(|n| (n.0.rect.y0 - bottom).abs() >= 2.0).collect();
    let right = col.iter().map(|n| n.0.rect.x1).fold(f32::MIN, f32::max);
    let mut ys: Vec<(f32, f64)> = col.iter().filter(|n| (n.0.rect.x1 - right).abs() < 2.0).map(|n| ((n.0.rect.y0 + n.0.rect.y1) / 2.0, n.1)).collect();
    xs.sort_by(|a, b| a.0.total_cmp(&b.0));
    ys.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (x, y) = (Axis::of(&xs)?, Axis::of(&ys)?);
    let area = Rect { x0: right + 1.0, y0: ys.last()?.0 - 6.0, x1: xs.last()?.0 + 6.0, y1: ys[0].0 + 1.0 };
    Some((x, y, area))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MLAST32NSB7106KTNB25 (TMK325B7106KN, 1210 X7R 10 µF 25 V; microohm-meter/taiyo/, not in git: skipped without it): the
    /// header, the dimensions, |Z| of about 8 µF at 1 kHz (19.9 Ω), its lowest point near 1 MHz at about 5 mΩ, and the DC bias
    /// as the chart draws it (−47 % at 10 V, −82 % at 25 V).
    #[test]
    fn mlast32nsb7106ktnb25() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../microohm-meter/taiyo/MLAST32NSB7106KTNB25_SS.pdf");
        let Ok(ds) = Datasheet::open_file(&path) else { return };
        let s = read(&ds).unwrap();
        assert_eq!((s.part.as_str(), s.size_code.as_str(), s.temp_char.as_str(), s.tol.as_str(), s.volts), ("MLAST32NSB7106KTNB25", "3225/1210", "X7R", "±10%", 25.0));
        assert!((s.cap / 10e-6 - 1.0).abs() < 1e-9);
        assert_eq!(s.dims, ["3.2±0.30".to_string(), "2.5±0.20".into(), "1.9±0.20".into()]);
        let near = |c: &[(f64, f64)], f: f64| c.iter().min_by(|a, b| (a.0 - f).abs().total_cmp(&(b.0 - f).abs())).unwrap().1;
        assert!((near(&s.z, 1e3) / 19.9 - 1.0).abs() < 0.05, "{}", near(&s.z, 1e3));
        let min = s.z.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        assert!(min.0 > 0.5e6 && min.0 < 3e6 && min.1 > 3e-3 && min.1 < 8e-3, "{min:?}");
        assert!(s.esr.iter().all(|e| e.1 <= near(&s.z, e.0) * 1.05), "ESR above |Z|");
        let at = |v: f64| s.dc_bias.iter().min_by(|a, b| (a.0 - v).abs().total_cmp(&(b.0 - v).abs())).unwrap().1;
        for (v, pct) in [(10.0, -47.4), (25.0, -81.6)] {
            assert!((at(v) - pct).abs() < 1.5, "{v} V: {} %", at(v));
        }
    }
}
