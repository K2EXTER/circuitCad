//! Readings that cannot be right, told before a part is made of them: a graph read on the wrong lines (the frame cut short, the axis of
//! the graph beside it) still gives a smooth curve, and its fit is as good as any. What gives it away is the physics (a junction's
//! current grows no faster than e-fold in VT) and the data sheet's own table (`tables::Check`).

use super::Spec;
use super::num::g;
use crate::tables::{Check, Limit};

/// kT/q at 25 °C.
const VT25: f64 = 0.025_69;

/// `points` (x, y) at `x`, straight in the logarithm of x; None outside them.
fn at(points: &[[f64; 2]], x: f64) -> Option<f64> {
    let mut p = points.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]));
    p.windows(2).find(|w| w[0][0] <= x * 1.000_001 && x <= w[1][0] * 1.000_001).map(|w| w[0][1] + (w[1][1] - w[0][1]) * (x / w[0][0]).ln() / (w[1][0] / w[0][0]).ln())
}

/// The smallest emission coefficient between two points of a forward curve (A, V) a factor of four or more apart in current: below 1
/// for no junction.
pub fn least_n(points: &[[f64; 2]]) -> Option<f64> {
    let mut p: Vec<[f64; 2]> = points.iter().copied().filter(|p| p[0] > 0.0).collect();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut least: Option<f64> = None;
    for i in 0..p.len() {
        if let Some(q) = p[i + 1..].iter().find(|q| q[0] >= 4.0 * p[i][0]) {
            let n = (q[1] - p[i][1]) / (VT25 * (q[0] / p[i][0]).ln());
            least = Some(least.map_or(n, |l: f64| l.min(n)));
        }
    }
    least
}

/// The current a row of the fit was read at ("10 mA (25 °C)", "0.22 A", "250 µA"), in amps.
pub fn amps_of(at: &str) -> Option<f64> {
    let mut w = at.split_whitespace();
    let (v, unit) = (w.next()?.parse::<f64>().ok()?, w.next()?);
    Some(v * match unit { "A" => 1.0, "mA" => 1e-3, "µA" => 1e-6, "nA" => 1e-9, _ => return None })
}

/// What to look at again in a forward curve alone (the form's too).
pub fn forward_doubt(points: &[[f64; 2]]) -> Option<String> {
    let n = least_n(points).filter(|n| *n < 0.95)?;
    Some(format!("順方向の曲線が急すぎます (傾きから求めた N = {}。ダイオードは 1 より小さくなりません)。グラフの枠か縦軸の値を取り違えていないか、絵と見比べてください", g(n, 2)))
}

/// The readings that do not agree with physics or with the part's `table`, in words; empty when nothing stands out.
pub fn doubts(spec: &Spec, table: &[Check]) -> Vec<String> {
    let mut out = vec![];
    if let Spec::Diode(d) = spec {
        let f = &d.forward.points;
        out.extend(forward_doubt(f));
        if let Some(h) = &d.hot {
            // the hot curve is on the left at small currents
            let low = f.iter().chain(&h.points).map(|p| p[0]).filter(|i| at(f, *i).is_some() && at(&h.points, *i).is_some()).fold(f64::MAX, f64::min);
            if let (Some(cold), Some(hot)) = (at(f, low), at(&h.points, low))
                && hot >= cold
            {
                out.push(format!("{} ℃ の順方向電圧 ({} V) が、25 ℃ ({} V) より低くありません ({} A)。曲線の取り違えではありませんか", g(h.temp, 3), g(hot, 3), g(cold, 3), g(low, 3)));
            }
        }
        for c in table {
            match c.limit {
                Limit::Vf { max, at: i } => {
                    if let Some(v) = at(f, i) {
                        let r = v / max;
                        if v > c.allow.unwrap_or(max) * 1.005 {
                            out.push(format!("グラフの順方向電圧 {} V ({} A) が、表の最大 {} V を超えています", g(v, 3), g(i, 3), g(max, 3)));
                        } else if r < 0.65 {
                            out.push(format!("グラフの順方向電圧 {} V ({} A) が、表の最大 {} V の {:.0} % しかありません。軸の読み違いではありませんか", g(v, 3), g(i, 3), g(max, 3), r * 100.0));
                        }
                    }
                }
                Limit::Cap { max, vr } => {
                    if let Some(v) = at(&d.capacitance.points, vr)
                        && !(0.2 * max..=1.02 * max).contains(&v)
                    {
                        out.push(format!("グラフの容量 {} pF ({} V) が、表の最大 {} pF と合いません", g(v * 1e12, 3), g(vr, 3), g(max * 1e12, 3)));
                    }
                }
                _ => {}
            }
        }
        if d.capacitance.points.windows(2).any(|w| w[1][0] > w[0][0] && w[1][1] > w[0][1] * 1.02) {
            out.push("容量が逆電圧とともに増えています。曲線の取り違えではありませんか".into());
        }
    }
    if let Spec::Bjt(b) = spec {
        for c in table {
            if let Limit::Hfe { min, max, ic, vce } = c.limit
                && (vce / b.hfe_vce - 1.0).abs() < 0.5
                && let Some(h) = at(&b.hfe_norm, ic).map(|v| v * b.hfe_peak)
                && (h < 0.8 * min || max.is_some_and(|m| h > 1.3 * m))
            {
                out.push(format!("グラフの hFE {} ({} A) が、表の範囲 ({}〜{}) から外れています", g(h, 3), g(ic, 3), g(min, 3), max.map_or("".into(), |m| g(m, 3))));
            }
        }
    }
    if let Spec::Mos(m) = spec {
        for c in table {
            if let Limit::Rds { max, vgs, id } = c.limit
                && let Some(r) = m.rds.iter().find(|r| (r[0] / vgs - 1.0).abs() < 0.02 && (r[1] / id - 1.0).abs() < 0.3)
                && !(0.15 * max..=1.02 * max).contains(&r[2])
            {
                out.push(format!("オン抵抗の代表値 {} Ω (VGS {} V) が、表の最大 {} Ω と合いません", g(r[2], 3), g(vgs, 3), g(max, 3)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MUR120 read with the frame cut at a line of the grid (2026-12-31), and read right.
    #[test]
    fn a_curve_read_on_the_wrong_lines_stands_out() {
        let wrong = [[0.02, 0.5773], [0.1, 0.6113], [0.5, 0.6466], [1.0, 0.6635], [2.0, 0.6822], [5.0, 0.7082]];
        let right = [[0.02, 0.591], [0.1, 0.6587], [0.5, 0.7513], [1.0, 0.8038], [2.0, 0.8691], [5.0, 0.9839]];
        assert!(least_n(&wrong).unwrap() < 0.95 && forward_doubt(&wrong).is_some());
        assert!(least_n(&right).unwrap() > 1.4 && forward_doubt(&right).is_none());
        assert_eq!((amps_of("10 mA (25 °C)"), amps_of("0.22 A"), amps_of("hot")), (Some(0.01), Some(0.22), None));
    }

    /// Every bundled part's readings agree with physics and with its table.
    #[test]
    fn the_readings_of_the_bundled_parts_are_plausible() {
        let mut bad = vec![];
        for (name, v) in crate::fitfam::every_variant() {
            let mut s = v.fit.clone();
            s["part"] = s["name"].clone();
            let spec: Spec = serde_json::from_value(s).unwrap();
            bad.extend(doubts(&spec, &v.table).into_iter().map(|d| format!("{name} {}: {d}", spec.common().name)));
        }
        let tables: std::collections::HashMap<String, Vec<Check>> = crate::tables::all().into_iter().collect();
        for f in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fits")).unwrap() {
            for spec in Spec::load_all(&f.unwrap().path()).unwrap() {
                let name = &spec.common().name;
                bad.extend(doubts(&spec, tables.get(name).map_or(&[][..], |t| t)).into_iter().map(|d| format!("{name}: {d}")));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
