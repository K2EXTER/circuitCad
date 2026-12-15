//! Chip multilayer ceramic capacitors of a maker's series made from a table (`mlccs/*.mlcc.json`): the sizes with their
//! recommended lands, and one row per part number with what its "Electrical Characteristics Data" shows (the capacitance
//! against DC bias, |Z| and ESR against frequency), read with `ccad mlcc` (`datasheet::murata`). The rows are the E6
//! values of each size, temperature characteristic and rated voltage; the bundled table becomes parts at start-up.
//!
//! The model is the one of the hand-made GRM parts (`examples/GRM*.part.json`): `Resr` + `Lesl` + the capacitor, which
//! for a class 2 dielectric (X5R, X7R) loses capacitance with the DC voltage as C(V) = C0 (a + (1 − a) / (1 + (V/V0)²)),
//! written as its charge Q = C0 (a V + (1 − a) V0 atan(V/V0)).
//!
//! A series whose data sheet has no per-part curves (KYOCERA AVX KGM, `mlccs/KGM.mlcc.json`; TDK's commercial C series,
//! `mlccs/C.mlcc.json`, from its catalog's capacitance range table) is made from its
//! capacitance table only: its rows leave out `z_min_mohm` and `f0_mhz` and take the stand-in ESR and ESL of `standin`
//! (from the bundled GRM rows), no DC bias (`no_bias`), and the maker's notice (`notice`) and where to
//! get the maker's model (`model_hint`) in each part. KYOCERA and 京セラ are registered trademarks of KYOCERA
//! Corporation; those parts are circuitCad's own models from the published data sheet's numbers, not KYOCERA's and not
//! covered by any KYOCERA warranty.

use crate::PartDef;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A maker's series of chip capacitors.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Series {
    pub maker: String,
    pub series: String,
    /// What the series is ("一般用").
    pub feature: String,
    /// The product page of a part number (`{part}` is the number).
    pub datasheet: String,
    /// Where the rows were read and when ("Electrical Characteristics Data (2026 年 12 月時点)").
    pub source: String,
    pub checked: String,
    /// What to know before ordering (the packing letter at the end of the part number).
    pub order_note: String,
    /// What each temperature characteristic is, for the family's line ("X7R" → "−55〜125 ℃ で ±15 %").
    pub dielectrics: Vec<(String, String)>,
    /// The temperature characteristics shown as one family in the parts list (C0G and CH, the temperature compensating ones).
    pub families: Vec<Vec<String>>,
    pub sizes: Vec<Size>,
    /// Where the lands are from.
    pub lands_source: String,
    /// Whose recommended lands they are, in the description ("TDK"). Empty: "村田".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub land_by: String,
    /// What the numbers were read from, in the model's origin. Empty: the Electrical Characteristics Data's charts.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub read_from: String,
    /// How ESR and ESL were found, in the model's note. Empty: the lowest point of the |Z| curve.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub esr_from: String,
    /// Why a class 2 row without a DC bias curve has none, in its description and notes. Empty: every class 2 row has
    /// its curve (a row without one is temperature compensating).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub no_bias: String,
    /// The maker's trademark and that the model is not the maker's, at the end of the description and in the notes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notice: String,
    /// Where to get the maker's own model for the details the table lacks, in the description and the notes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model_hint: String,
    /// The part numbers shown first for each temperature characteristic.
    #[serde(default)]
    pub bundle: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Row>,
}

/// A case size and its recommended reflow lands.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Size {
    /// The inch code ("0603").
    pub code: String,
    /// The metric code ("1608").
    pub metric: String,
    /// Nominal length and width (mm).
    pub l: f64,
    pub w: f64,
    /// By the body's dimension tolerance, tightest first.
    pub lands: Vec<Land>,
}

/// A recommended land: a = between the pads, b = pad length, c = pad width (mm, the table's range).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Land {
    pub footprint: String,
    /// The largest body dimension tolerance it is for (mm).
    pub tol_max: f64,
    /// The table's row as the description quotes it ("1.6×0.8 (±0.10 以内)").
    pub text: String,
    pub a: (f64, f64),
    pub b: (f64, f64),
    pub c: (f64, f64),
}

/// One part number.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Row {
    /// Without the packing letter ("GRM188R61C106MA73").
    pub part: String,
    /// The inch size code ("0603").
    pub size: String,
    /// "X5R", "X7R", "C0G"
    pub diel: String,
    pub cap_pf: f64,
    /// The tolerance as printed ("±10%", "±0.25pF").
    pub tol: String,
    pub volts: f64,
    /// Length, width, thickness as printed ("1.6±0.2").
    pub dims: [String; 3],
    /// The lowest |Z| (the self-resonance, mΩ) and its frequency (MHz). Both 0 (left out) in a series made from a
    /// capacitance table only: `make_row` takes the stand-in of `standin`.
    #[serde(skip_serializing_if = "is_zero")]
    pub z_min_mohm: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub f0_mhz: f64,
    /// The capacitance change at 25, 50 and 100 % of the rated voltage (%), empty for C0G.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bias_pct: Vec<f64>,
    /// The fitted DC bias (`bias_ratio`): a, V1 and the most the fit is off the curve (points of %), and with a second term
    /// its weight and corner voltage. Empty for C0G and CH.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bias_fit: Vec<f64>,
}

impl Row {
    pub fn cap_uf(&self) -> f64 {
        self.cap_pf * 1e-6
    }

    /// ESL from the self-resonance: 1 / ((2π f0)² C) in nH.
    pub fn esl_nh(&self) -> f64 {
        let w = 2.0 * std::f64::consts::PI * self.f0_mhz * 1e6;
        1e9 / (w * w * self.cap_pf * 1e-12)
    }

    /// The body's dimension tolerance (mm): the largest of length and width ("1.6±0.2" → 0.2; "1.0+0.1/-0.05" → 0.1).
    pub fn dim_tol(&self) -> f64 {
        self.dims[..2].iter().flat_map(|d| d.split(['±', '+', '-', '/']).skip(1).filter_map(|x| x.trim().parse::<f64>().ok())).fold(0.0, f64::max)
    }

    /// The tolerance as a fraction of the capacitance (±0.25 pF of 10 pF is 0.025).
    pub fn tol_frac(&self) -> Option<f64> {
        let t = self.tol.trim().trim_start_matches('±');
        if let Some(p) = t.strip_suffix('%') {
            return p.trim().parse::<f64>().ok().map(|x| x / 100.0);
        }
        t.strip_suffix("pF").and_then(|p| p.trim().parse::<f64>().ok()).map(|x| x / self.cap_pf)
    }
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

/// The stand-in ESR and ESL of a row whose maker gives no per-part curve (KGM, TDK C), from the bundled GRM rows: ESL
/// the median of the GRM rows of its size, ESR a power law of the capacitance (a straight line through log ESR and log C)
/// fitted to the GRM rows of its class (C0G and CH, or the rest). Returns the ESR (mΩ) and the self-resonance (MHz) that
/// ESL makes with the capacitance, both to three figures; None for a size GRM has no row of.
pub fn standin(size: &str, diel: &str, cap_pf: f64) -> Option<(f64, f64)> {
    struct Fit {
        esl_nh: Vec<(String, f64)>,
        /// (A, k): ESR = A mΩ × C[pF]^k, for class 1 and class 2
        esr: [(f64, f64); 2],
    }
    static FIT: std::sync::OnceLock<Fit> = std::sync::OnceLock::new();
    let class1 = |d: &str| matches!(d, "C0G" | "CH" | "NP0");
    let fit = FIT.get_or_init(|| {
        let grm: Series = serde_json::from_str(include_str!("../mlccs/GRM.mlcc.json")).expect("bundled GRM table");
        let mut sizes: Vec<String> = grm.rows.iter().map(|r| r.size.clone()).collect();
        sizes.sort();
        sizes.dedup();
        let esl_nh = sizes
            .into_iter()
            .map(|z| {
                let mut v: Vec<f64> = grm.rows.iter().filter(|r| r.size == z).map(Row::esl_nh).collect();
                v.sort_by(f64::total_cmp);
                let n = v.len();
                let median = if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
                (z, median)
            })
            .collect();
        let line = |one: bool| {
            let pts: Vec<(f64, f64)> = grm.rows.iter().filter(|r| class1(&r.diel) == one).map(|r| (r.cap_pf.ln(), r.z_min_mohm.ln())).collect();
            let n = pts.len() as f64;
            let (mx, my) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n);
            let k = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / pts.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>();
            ((my - k * mx).exp(), k)
        };
        Fit { esl_nh, esr: [line(true), line(false)] }
    });
    let esl = fit.esl_nh.iter().find(|(z, _)| z == size)?.1 * 1e-9;
    let (a, k) = fit.esr[if class1(diel) { 0 } else { 1 }];
    let three = |x: f64| format!("{x:.2e}").parse::<f64>().unwrap_or(x);
    let f0 = 1.0 / (2.0 * std::f64::consts::PI * (esl * cap_pf * 1e-12).sqrt()) / 1e6;
    Some((three(a * cap_pf.powf(k)), three(f0)))
}

/// E6 values (1, 1.5, 2.2, 3.3, 4.7, 6.8 times a power of ten).
pub fn is_e6(pf: f64) -> bool {
    crate::elcap::is_e6(pf)
}

/// The DC bias curve's a and V0 (C(V) = C0 (a + (1 − a) / (1 + (V/V0)²))) with the least of the largest differences from
/// the read points (V, change %) from 0 to the rated voltage, and that difference in points of %.
pub fn fit_bias(points: &[(f64, f64)], rated: f64) -> (f64, f64, f64) {
    let pts: Vec<(f64, f64)> = points.iter().copied().filter(|p| p.0 >= 0.0 && p.0 <= rated * 1.001).collect();
    let worst = |a: f64, v0: f64| pts.iter().map(|&(v, pct)| ((a + (1.0 - a) / (1.0 + (v / v0).powi(2)) - 1.0) * 100.0 - pct).abs()).fold(0.0, f64::max);
    let mut best = (0.0, rated, f64::INFINITY);
    // V0 from a hundredth of the rated voltage to ten times it, on a log grid; a by steps of 0.005
    for i in 0..=200 {
        let v0 = rated * 10f64.powf(-2.0 + 3.0 * i as f64 / 200.0);
        for j in 0..=200 {
            let a = j as f64 / 200.0;
            let e = worst(a, v0);
            if e < best.2 {
                best = (a, v0, e);
            }
        }
    }
    best
}

/// The capacitance (as a fraction of C0) of a fitted DC bias at a voltage: `fit` is [a, V1, err] for
/// a + (1 − a) / (1 + (V/V1)²), or [a, V1, err, w2, V2] for a + (1 − a − w2) / (1 + (V/V1)²) + w2 / (1 + (V/V2)²).
pub fn bias_ratio(fit: &[f64], v: f64) -> f64 {
    let lor = |v0: f64| 1.0 / (1.0 + (v / v0).powi(2));
    match fit {
        [a, v1, _, w2, v2, ..] => a + (1.0 - a - w2) * lor(*v1) + w2 * lor(*v2),
        [a, v1, ..] => a + (1.0 - a) * lor(*v1),
        _ => 1.0,
    }
}

/// The DC bias with a second term (`bias_ratio`'s five numbers) when it comes nearer the curve than one term by more than
/// a point and a half; else the one term's three. A curve that stays flat and then falls fast (X7R 0.22 µF in 0402) is
/// 6 to 10 points off one term.
pub fn fit_bias_best(points: &[(f64, f64)], rated: f64) -> Vec<f64> {
    let (a, v0, e) = fit_bias(points, rated);
    if e <= 3.0 {
        return vec![a, v0, e];
    }
    let pts: Vec<(f64, f64)> = points.iter().copied().filter(|p| p.0 >= 0.0 && p.0 <= rated * 1.001).collect();
    let worst = |f: &[f64]| pts.iter().map(|&(v, pct)| ((bias_ratio(f, v) - 1.0) * 100.0 - pct).abs()).fold(0.0, f64::max);
    let mut best: (Vec<f64>, f64) = (vec![a, v0, e], e);
    for k in [0.2, 0.5, 2.0, 5.0] {
        // a in 0..1, w2 in −1..1 (negative: a curve that first goes up, as many X7R do), the first term's weight
        // 1 − a − w2 not negative, the corner voltages on a log scale; the capacitance stays above zero far past the rating
        let mut cost = |x: &[f64]| {
            let (a, w2) = (x[0], x[1]);
            if !(0.0..=1.0).contains(&a) || !(-1.0..=1.0).contains(&w2) || a + w2 > 1.0 {
                return 1e9;
            }
            let f = [a, x[2].exp(), 0.0, w2, x[3].exp()];
            if (0..=200).any(|i| bias_ratio(&f, rated * 0.05 * i as f64) < 0.01) {
                return 1e9;
            }
            worst(&f)
        };
        for w in [0.3, -0.1] {
            let (x, c) = crate::fit::num::nelder_mead(&mut cost, &[a.min(0.9), w, v0.ln(), (v0 * k).ln()], 4000, 8000, 1e-6, 1e-6);
            if c < best.1 {
                best = (vec![x[0], x[2].exp(), c, x[1], x[3].exp()], c);
            }
        }
    }
    if best.1 + 1.5 < e { best.0 } else { vec![a, v0, e] }
}

/// The change (%) of the read DC bias curve at a voltage, straight between the read points.
pub fn bias_at(points: &[(f64, f64)], v: f64) -> Option<f64> {
    // the chart's last pixel column is a little short of its right edge
    let Some(i) = points.iter().position(|p| p.0 >= v) else { return points.last().filter(|p| p.0 >= v * 0.97).map(|p| p.1) };
    if i == 0 {
        return Some(points[0].1);
    }
    let (a, b) = (points[i - 1], points[i]);
    Some(a.1 + (b.1 - a.1) * (v - a.0) / (b.0 - a.0).max(1e-12))
}

/// The self-resonance of a |Z| curve (Hz, Ω): the lowest |Z|, at the frequency in the middle (on the log scale) of where
/// the curve is √2 times its lowest on either side, which for a series R, L, C is 1/(2π√(LC)) and does not depend on where
/// in the flat bottom the pixels' lowest point happens to be. None when the curve does not come up again on the right
/// (the resonance is above the chart).
pub fn self_resonance(z: &[(f64, f64)]) -> Option<(f64, f64)> {
    let i = (0..z.len()).min_by(|&a, &b| z[a].1.total_cmp(&z[b].1))?;
    let zmin = z[i].1;
    let lim = zmin * std::f64::consts::SQRT_2;
    // where the curve crosses the limit, straight between two points on a log frequency scale
    let cross = |a: (f64, f64), b: (f64, f64)| (a.0.ln() + (b.0.ln() - a.0.ln()) * (lim - a.1) / (b.1 - a.1)).exp();
    let left = (1..=i).rev().find(|&k| z[k - 1].1 >= lim).map(|k| cross(z[k - 1], z[k]))?;
    let right = (i..z.len() - 1).find(|&k| z[k + 1].1 >= lim).map(|k| cross(z[k], z[k + 1]))?;
    Some(((left * right).sqrt(), zmin))
}

const BUNDLED: &[&str] = &[include_str!("../mlccs/GRM.mlcc.json"), include_str!("../mlccs/CGA.mlcc.json"), include_str!("../mlccs/MSAS.mlcc.json"), include_str!("../mlccs/KGM.mlcc.json"), include_str!("../mlccs/C.mlcc.json")];

impl Series {
    /// Drops the rows that have a twin of the same size, dielectric family, voltage and capacitance (a thickness code apart) when
    /// the twin is `kept` (a bundled part file); twins neither of which is kept both stay. Returns the dropped part numbers.
    pub fn drop_twins(&mut self, kept: impl Fn(&str) -> bool) -> Vec<String> {
        let fam = |d: &str| self.families.iter().position(|f| f.iter().any(|x| x == d));
        let key = |r: &Row| (r.size.clone(), fam(&r.diel), r.volts.to_bits(), r.cap_pf.to_bits());
        let gone: Vec<String> = self
            .rows
            .iter()
            .filter(|r| !kept(&r.part) && self.rows.iter().any(|o| o.part != r.part && kept(&o.part) && key(o) == key(r)))
            .map(|r| r.part.clone())
            .collect();
        self.rows.retain(|r| !gone.contains(&r.part));
        gone
    }

    pub fn bundled() -> Vec<Series> {
        BUNDLED.iter().map(|t| serde_json::from_str(t).expect("bundled mlcc table")).collect()
    }

    pub fn size(&self, code: &str) -> Option<&Size> {
        self.sizes.iter().find(|s| s.code == code)
    }

    /// The land of a row: the tightest the body's tolerance fits.
    pub fn land(&self, r: &Row) -> Option<&Land> {
        let t = r.dim_tol();
        self.size(&r.size)?.lands.iter().find(|l| t <= l.tol_max + 1e-9)
    }

    pub fn dielectric_text(&self, d: &str) -> &str {
        self.dielectrics.iter().find(|x| x.0 == d).map_or("", |x| x.1.as_str())
    }

    pub fn find(&self, part: &str) -> Option<&Row> {
        let p = part.trim().trim_end_matches('#').to_ascii_uppercase();
        self.rows.iter().find(|r| r.part == p || p.len() == r.part.len() + 1 && p.starts_with(&r.part))
    }
}

/// Every row of the bundled tables as a part.
pub fn bundled_parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| Series::bundled().iter().flat_map(|s| s.rows.iter().filter_map(move |r| make_row(s, r).ok())).collect())
}

/// The part of a part number of the series.
pub fn make(s: &Series, part: &str) -> Result<PartDef, String> {
    let r = s.find(part).ok_or_else(|| format!("{part}: {} の表にありません", s.series))?;
    make_row(s, r)
}

fn g(x: f64) -> String {
    let s = format!("{x:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Three significant figures ("5.02", "72.3", "1930").
fn g3(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let d = (2 - x.abs().log10().floor() as i32).max(0) as usize;
    let s = format!("{x:.d$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// A capacitance for people: pF below 10 nF, else µF ("1000pF", "0.1µF", "10µF").
pub fn cap_text(pf: f64) -> String {
    if pf < 1e4 { format!("{}pF", g(pf)) } else { format!("{}µF", g(pf * 1e-6)) }
}

/// A part of a row.
pub fn make_row(s: &Series, r: &Row) -> Result<PartDef, String> {
    let err = |what: &str| format!("{}: {what}", r.part);
    // a row without its own |Z|: the stand-in from GRM
    let filled;
    let r = if r.z_min_mohm > 0.0 && r.f0_mhz > 0.0 {
        r
    } else {
        let (z, f0) = standin(&r.size, &r.diel, r.cap_pf).ok_or_else(|| err(&format!("ESR・ESL の目安を出せません (同梱の GRM に大きさ {} の行がありません)", r.size)))?;
        filled = Row { z_min_mohm: z, f0_mhz: f0, ..r.clone() };
        &filled
    };
    let size = s.size(&r.size).ok_or_else(|| err(&format!("大きさ {} がシリーズの表 (sizes) にありません", r.size)))?;
    let land = s.land(r).ok_or_else(|| err(&format!("寸法の許容差 ±{} mm に合うランドが {} の表にありません", g(r.dim_tol()), r.size)))?;
    let tol = r.tol_frac().ok_or_else(|| err(&format!("許容差「{}」が読めません", r.tol)))?;
    let name = r.part.clone();
    let c = r.cap_pf * 1e-12;
    let value = crate::passive::eng(c);
    let esr = r.z_min_mohm * 1e-3;
    // three figures, as read off a chart
    let esl: f64 = g3(r.esl_nh()).parse().unwrap_or(0.0);
    let mid = |x: (f64, f64)| (x.0 + x.1) / 2.0;
    let (a, b, cw) = (mid(land.a), mid(land.b), mid(land.c));
    let x = ((a + b) / 2.0 * 1e4).round() / 1e4;
    let pad = |pin: &str, x: f64| json!({"pin": pin, "x": x, "y": 0.0, "shape": "rect", "w": b, "h": cw, "drill": null, "slot": 0.0, "slot_v": false});
    let class2 = !r.bias_fit.is_empty();
    let range = |x: (f64, f64)| if (x.0 - x.1).abs() < 1e-9 { g(x.0) } else { format!("{}〜{}", g(x.0), g(x.1)) };
    let tol_text = r.tol.replace('%', " %");
    let (cap_line, bias_rows, bias_desc, bias_note) = if class2 {
        let (fa, v0, e) = (r.bias_fit[0], r.bias_fit[1], r.bias_fit.get(2).copied().unwrap_or(0.0));
        // a second term: [a, V1, err, w2, V2]
        let (w2, v2) = (r.bias_fit.get(3).copied().unwrap_or(0.0), r.bias_fit.get(4).copied().unwrap_or(1.0));
        let term = |w: f64, v: f64| format!("{}{}*{}*atan(V(n_c,2)/{})", if w < 0.0 { "-" } else { "+" }, g3(w.abs()), g3(v), g3(v));
        let second = if w2 != 0.0 { term(w2, v2) } else { String::new() };
        let q = format!("C1 n_c 2 Q={value}*(1+V(tol,2))*({}*V(n_c,2){}{second})\nVtol tol 2 DC 0\n* spread Vtol -{t} {t} 容量 (data sheet: {})", g3(fa), term(1.0 - fa - w2, v0), tol_text, t = g(tol));
        let p = |i: usize| r.bias_pct.get(i).map_or("?".into(), |x| format!("{:.0}", x));
        let vs = [0.25, 0.5, 1.0].map(|k| g(r.volts * k));
        (
            q,
            vec![json!({"name": "DC バイアス", "value": format!("{} % / {} % / {} %", p(0), p(1), p(2)), "condition": format!("定格の 25 / 50 / 100 % ({} / {} / {} V)", vs[0], vs[1], vs[2])})],
            format!("直流電圧で容量が下がります (データシートの DC バイアス特性): 定格 {} V の 25 % ({} V) で {} %、50 % で {} %、100 % で {} %。", g(r.volts), vs[0], p(0), p(1), p(2)),
            {
                let second = if w2 != 0.0 { format!(" {} {} / (1 + (V / {} V)²)", if w2 < 0.0 { "−" } else { "+" }, g3(w2.abs()), g3(v2)) } else { String::new() };
                format!("DC バイアスは C(V) = C0 × ({} + {} / (1 + (V / {} V)²){second}) を電荷の式にしたもので、データシートの曲線との差は最大 {:.1} ポイント (0〜{} V)。AC 解析でも、直流の動作点での容量が使われます。", g3(fa), g3(1.0 - fa - w2), g3(v0), e, g(r.volts))
            },
        )
    } else if !s.no_bias.is_empty() && !matches!(r.diel.as_str(), "C0G" | "CH") {
        // a class 2 dielectric whose data sheet has no curve: the nominal capacitance, said so
        (
            format!("C1 n_c 2 {value}\n* spread C1 {} {} 容量 (data sheet: {})", crate::passive::eng(c * (1.0 - tol)), crate::passive::eng(c * (1.0 + tol)), tol_text),
            vec![json!({"name": "DC バイアス", "value": "入れていない", "condition": "データシートに型番ごとの曲線が無い"})],
            s.no_bias.clone(),
            s.no_bias.clone(),
        )
    } else {
        (
            format!("C1 n_c 2 {value}\n* spread C1 {} {} 容量 (data sheet: {})", crate::passive::eng(c * (1.0 - tol)), crate::passive::eng(c * (1.0 + tol)), tol_text),
            vec![json!({"name": "DC バイアス", "value": "0 %", "condition": format!("0〜{} V", g(r.volts))})],
            format!("温度補償用 ({}) なので、直流電圧で容量がほとんど変わりません。", r.diel),
            format!("温度補償用 ({}) なので DC バイアスはありません (データシートの曲線も 0 %)。", r.diel),
        )
    };
    let model = format!(".subckt {name} 1 2\nResr 1 n_esr {}\nLesl n_esr n_c {}\n{cap_line}\n.ends", crate::passive::eng(esr), crate::passive::eng(esl * 1e-9));
    let desc = format!(
        "{maker} {series} 積層セラミックコンデンサ {cap} {tol_text} {v} V {diel} {code} ({metric})。{bias_desc}ESR 約 {esr} mΩ・ESL 約 {esl} nH (自己共振 約 {f0} MHz)。本体 {l} × {w} mm、厚さ {t} mm。ランドは{land_by}の推奨 (リフロー、{land}: a {la}・b {lb}・c {lc} mm: a = パッドの内側の間、b = パッドの長さ、c = パッドの幅) の真ん中。{order}{source} で確かめた ({checked})。{hint}{notice}",
        maker = s.maker,
        land_by = if s.land_by.is_empty() { "村田" } else { s.land_by.as_str() },
        series = s.series,
        cap = cap_text(r.cap_pf),
        v = g(r.volts),
        diel = r.diel,
        code = size.code,
        metric = size.metric,
        esr = g3(r.z_min_mohm),
        esl = g3(esl),
        f0 = g3(r.f0_mhz),
        l = r.dims[0],
        w = r.dims[1],
        t = r.dims[2],
        land = land.text,
        la = range(land.a),
        lb = range(land.b),
        lc = range(land.c),
        order = s.order_note,
        source = s.source,
        checked = s.checked,
        hint = s.model_hint,
        notice = s.notice,
    );
    let desc = desc.trim_end_matches('。').to_string() + if s.model_hint.is_empty() && s.notice.is_empty() { "" } else { "。" };
    // a thickness given only as its largest ("≤2.80") is that
    let height = r.dims[2].trim_start_matches('≤').split(['±', '+']).next().and_then(|x| x.trim().parse::<f64>().ok()).unwrap_or(size.w);
    let mut rows = vec![
        json!({"name": "容量", "value": cap_text(r.cap_pf), "condition": r.tol}),
        json!({"name": "温度特性", "value": r.diel, "condition": s.dielectric_text(&r.diel)}),
        json!({"name": "定格電圧", "value": format!("{} V", g(r.volts)), "condition": "直流"}),
    ];
    rows.extend(bias_rows);
    rows.push(json!({"name": "ESR", "value": format!("約 {} mΩ", g3(r.z_min_mohm)), "condition": format!("自己共振 約 {} MHz で", g3(r.f0_mhz))}));
    rows.push(json!({"name": "ESL", "value": format!("約 {} nH", g3(esl)), "condition": ""}));
    let limits: Vec<String> = [
                bias_note,
                format!("ESR と ESL は、{} (自己共振 約 {} MHz で |Z| 約 {} mΩ) から決めた一定の値です。実物の ESR は周波数で変わります (低い周波数ほど大きい)。", if s.esr_from.is_empty() { "データシートの |Z| の曲線のいちばん低い所" } else { s.esr_from.as_str() }, g3(r.f0_mhz), g3(r.z_min_mohm)),
                format!("容量の許容差 ({}) は、ばらつき・最悪ケースの解析でだけ入ります (ふだんの解析は公称の容量)。温度による変化 ({}) はモデルに入れていません。", r.tol, r.diel),
                "直流の耐圧を超える電圧は、シミュレーションでは止まりません。定格電圧を守ってください。".to_string(),
            ]
            .into_iter()
            .chain([s.model_hint.clone(), s.notice.clone()].into_iter().filter(|x| !x.is_empty()))
            .collect::<Vec<_>>();
    let part = json!({
        "name": name,
        "category": "コンデンサ",
        "description": desc,
        "datasheet": s.datasheet.replace("{part}", &r.part),
        "prefix": "C",
        "value": value,
        "pins": [{"number": "1", "name": "1", "side": "left"}, {"number": "2", "name": "2", "side": "right"}],
        "package": {"type": "explicit", "pads": [pad("1", -x), pad("2", x)], "holes": []},
        "footprint_name": land.footprint,
        "height": height,
        "sim": {
            "kind": "subckt",
            "element": "",
            "name": name,
            "text": model,
            "pins": ["1", "2"],
            "params": {},
            "limits": limits,
            "origin": {"kind": "equivalent", "source": format!("{} {} の {} ({})", s.maker, r.part, if s.read_from.is_empty() { "Electrical Characteristics Data (DC バイアス特性・|Z| と ESR の周波数特性) の図を読み取った値" } else { s.read_from.as_str() }, s.checked)}
        },
        "ratings": {"v_max": r.volts, "rows": rows},
        "glyph": "capacitor"
    });
    serde_json::from_value(part).map_err(|e| err(&format!("部品にできません: {e}")))
}

/// Rewrites the `"rows"` of a table file with the given rows (one row a line), leaving the rest of the file as written.
pub fn store_rows(path: &std::path::Path, rows: &[Row]) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut s: Series = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let head = match text.find("\n  \"rows\"") {
        Some(i) => text[..i].trim_end().trim_end_matches(',').to_string(),
        None => text.trim_end().trim_end_matches('}').trim_end().to_string(),
    };
    let body: Vec<String> = rows.iter().map(|r| format!("    {}", serde_json::to_string(r).unwrap())).collect();
    let out = format!("{head},\n  \"rows\": [\n{}\n  ]\n}}\n", body.join(",\n"));
    // nothing but the rows changes
    let back: Series = serde_json::from_str(&out).map_err(|e| format!("書いた表が読めません: {e}"))?;
    s.rows = rows.to_vec();
    if serde_json::to_value(&back).ok() != serde_json::to_value(&s).ok() {
        return Err("行のほかの欄が変わってしまうので、書きませんでした".into());
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of two rows a thickness code apart, the one with a bundled file stays; twins of which neither is kept both stay, and a row of
    /// another voltage is no twin.
    #[test]
    fn a_twin_gives_way_to_the_bundled_part() {
        let mut s = Series::bundled().into_iter().next().unwrap();
        let base = s.rows[0].clone();
        let twin = |p: &str, v: f64| Row { part: p.into(), volts: v, ..base.clone() };
        s.rows = vec![twin("KEEP", base.volts), twin("TWIN", base.volts), twin("OTHER_V", base.volts * 2.0), twin("A", 1.0), twin("B", 1.0)];
        assert_eq!(s.drop_twins(|n| n == "KEEP"), ["TWIN"]);
        assert_eq!(s.rows.iter().map(|r| r.part.as_str()).collect::<Vec<_>>(), ["KEEP", "OTHER_V", "A", "B"]);
        // every bundled GRM file is a row of the table (its family's member, not a row of its own in the list)
        let rows: Vec<String> = Series::bundled().into_iter().flat_map(|s| s.rows).map(|r| r.part).collect();
        for d in crate::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<crate::PartDef>(t).ok()).filter(|d| d.name.starts_with("GRM")) {
            assert!(rows.contains(&d.name), "{} is not in mlccs/GRM.mlcc.json", d.name);
        }
        // every bundled CGA file is a row too (the 0805 and 1206 X8L ones from their own numbers: the TDK pages stopped answering before them)
        for d in crate::EXAMPLES.iter().filter_map(|(_, t)| serde_json::from_str::<crate::PartDef>(t).ok()).filter(|d| d.name.starts_with("CGA")) {
            assert!(rows.contains(&d.name), "{} is not in mlccs/CGA.mlcc.json", d.name);
        }
    }

    /// Taiyo Yuden's MSAS rows (read off the spec sheets' vector charts) are parts on the lands of the same size's GRM: the
    /// 1206 one (±0.15 mm) on the tighter of the two, the 0805 one (+0.20/−0 mm) on the wider.
    #[test]
    fn taiyo_yuden_rows_take_the_grm_lands_of_their_size() {
        let s = Series::bundled().into_iter().find(|s| s.series == "MSAS").unwrap();
        let p = make(&s, "MSAST31LSB5106KTNA01").unwrap();
        assert_eq!(p.footprint_name.as_deref(), Some("C_1206_Murata_A"));
        assert!(p.description.contains("太陽誘電") && p.description.contains("村田 (同じ大きさの GRM)"), "{}", p.description);
        assert_eq!(make(&s, "MSASE21GBB7106KTNA01").unwrap().footprint_name.as_deref(), Some("C_0805_Murata_B"));
    }

    /// KYOCERA's KGM rows come from the capacitance table only: no DC bias (a plain capacitor, said so), the GRM land of
    /// their size (2220 is ±0.5 mm long), the data sheet's dimension exception, and the trademark, the disclaimer and
    /// where to get KYOCERA's own model in the description and the notes.
    #[test]
    fn kyocera_rows_carry_their_notice_and_no_dc_bias() {
        let s = Series::bundled().into_iter().find(|s| s.series == "KGM").unwrap();
        let p = make(&s, "KGM55CR71H106K").unwrap();
        assert_eq!(p.footprint_name.as_deref(), Some("C_2220_Murata"));
        assert!(p.height.is_some_and(|h| (h - 2.8).abs() < 1e-9), "{:?}", p.height);
        let sim = p.sim.as_ref().unwrap();
        assert!(sim.text.contains("C1 n_c 2 10u\n") && !sim.text.contains("atan"), "{}", sim.text);
        for text in [p.description.as_str(), &sim.limits.join("\n")] {
            assert!(text.contains("京セラ株式会社の登録商標") && text.contains("京セラの公式の提供物ではなく") && text.contains("SpiCAT"), "{text}");
        }
        assert!(p.description.contains("DC バイアス") && !p.description.contains("温度補償用"), "{}", p.description);
        assert!(p.description.ends_with("ありません。"), "{}", p.description);
        let r = s.find("KGM32AR71H106K").unwrap();
        assert_eq!(r.dims[..2], ["3.2±0.3".to_string(), "2.5±0.2".to_string()]);
        // the other makers' parts say nothing of KYOCERA
        let grm = Series::bundled().into_iter().next().unwrap();
        assert!(!make_row(&grm, &grm.rows[0]).unwrap().description.contains("京セラ"));
    }

    /// TDK's commercial C series comes from the catalog table only: no DC bias, stand-in ESR and ESL, TDK's land up to
    /// 1206 and GRM's above, every row a part, and TDK's trademark and disclaimer in each part.
    #[test]
    fn tdk_c_series_rows_are_parts_with_their_notice() {
        let s = Series::bundled().into_iter().find(|s| s.maker == "TDK" && s.series == "C").unwrap();
        assert!(s.rows.len() > 300, "{}", s.rows.len());
        for r in &s.rows {
            make_row(&s, r).unwrap();
        }
        let p = make(&s, "C1608X7R1H104K080AA").unwrap();
        assert_eq!(p.footprint_name.as_deref(), Some("C_0603_TDK"));
        let sim = p.sim.as_ref().unwrap();
        assert!(sim.text.contains("C1 n_c 2 100n\n") && !sim.text.contains("atan"), "{}", sim.text);
        assert!(p.description.contains("TDK 株式会社の登録商標") && sim.limits.join("\n").contains("TDK の公式の提供物ではなく"), "{}", p.description);
        assert_eq!(make(&s, "C5750X7R1H106K230KB").unwrap().footprint_name.as_deref(), Some("C_2220_Murata"));
    }

    /// A catalog-only series stores no |Z|: its parts take the stand-in from the GRM rows (ESL the median of the size,
    /// ESR by class), the same for KGM and TDK C, and a size GRM lacks is an error, not a part without ESR.
    #[test]
    fn rows_without_their_own_impedance_take_the_grm_stand_in() {
        let all = Series::bundled();
        for (series, part, esr, f0) in [("KGM", "KGM55CR71H106K", 4.95, 1.69), ("C", "C1608X7R1H104K080AA", 35.8, 22.3), ("C", "C1608C0G1H101J080AA", 185.0, 706.0)] {
            let s = all.iter().find(|s| s.series == series).unwrap();
            assert_eq!((s.find(part).unwrap().z_min_mohm, s.find(part).unwrap().f0_mhz), (0.0, 0.0));
            let p = make(s, part).unwrap();
            let text = &p.sim.as_ref().unwrap().text;
            assert!(p.description.contains(&format!("ESR 約 {} mΩ", g3(esr))) && p.description.contains(&format!("自己共振 約 {} MHz", g3(f0))), "{part}: {}", p.description);
            assert!(text.contains(&format!("Resr 1 n_esr {}", crate::passive::eng(esr * 1e-3))), "{text}");
        }
        assert_eq!(standin("0402", "X7R", 1e5), standin("0402", "X5R", 1e5));
        assert_ne!(standin("0402", "C0G", 1e3).unwrap().0, standin("0402", "X7R", 1e3).unwrap().0);
        assert!(standin("0201", "X7R", 1e5).is_none());
        let mut s = all.iter().find(|s| s.series == "C").unwrap().clone();
        s.rows[0].size = "0201".into();
        s.sizes[0].code = "0201".into();
        assert!(make_row(&s, &s.rows[0]).unwrap_err().contains("目安を出せません"));
    }

    /// A curve of the model's own shape comes back with its a and V0.
    #[test]
    fn the_bias_fit_finds_the_curve_it_was_made_from() {
        let (a, v0) = (0.06, 3.84);
        let pts: Vec<(f64, f64)> = (0..=64).map(|i| i as f64 * 0.25).map(|v| (v, (a + (1.0 - a) / (1.0 + (v / v0).powi(2)) - 1.0) * 100.0)).collect();
        let (fa, fv, e) = fit_bias(&pts, 16.0);
        assert!((fa - a).abs() < 0.01 && (fv / v0 - 1.0).abs() < 0.03 && e < 0.5, "{fa} {fv} {e}");
        assert_eq!(bias_at(&pts, 4.0).map(|x| x.round()), Some(-49.0));
    }

    /// A curve that stays flat and then falls fast is one term's 6 points off; two terms come within 2.
    #[test]
    fn a_steep_bias_curve_takes_a_second_term() {
        let truth = [0.05, 1.5, 0.0, 0.6, 6.0];
        let pts: Vec<(f64, f64)> = (0..=100).map(|i| i as f64 * 0.1).map(|v| (v, (bias_ratio(&truth, v) - 1.0) * 100.0)).collect();
        let one = fit_bias(&pts, 10.0);
        let two = fit_bias_best(&pts, 10.0);
        assert!(one.2 > 3.0 && two.len() == 5 && two[2] < 2.0, "{one:?} {two:?}");
    }

    #[test]
    fn tolerances_and_dimensions() {
        let r = Row { cap_pf: 10.0, tol: "±0.25pF".into(), dims: ["1.0±0.05".into(), "0.5±0.05".into(), "0.5±0.05".into()], ..Default::default() };
        assert!((r.tol_frac().unwrap() - 0.025).abs() < 1e-12);
        assert!((r.dim_tol() - 0.05).abs() < 1e-12);
        let r = Row { cap_pf: 1e7, tol: "±20%".into(), dims: ["1.6±0.2".into(), "0.8±0.2".into(), "0.8±0.2".into()], ..Default::default() };
        assert_eq!(r.tol_frac(), Some(0.2));
        assert!((r.dim_tol() - 0.2).abs() < 1e-12);
        assert_eq!((cap_text(1000.0), cap_text(1e5), cap_text(1e7)), ("1000pF".to_string(), "0.1µF".to_string(), "10µF".to_string()));
    }

    /// Every row is a part, and a row of the hand-made GRM188R61C106MA73's numbers makes the same model.
    #[test]
    fn every_row_is_a_part_like_the_hand_made_ones() {
        for s in Series::bundled() {
            for r in &s.rows {
                make_row(&s, r).unwrap();
            }
            assert!(s.rows.iter().all(|r| is_e6(r.cap_pf)), "{}: E6 でない行", s.series);
        }
        let s = &Series::bundled()[0];
        let r = Row {
            part: "GRM188R61C106MA73".into(),
            size: "0603".into(),
            diel: "X5R".into(),
            cap_pf: 1e7,
            tol: "±20%".into(),
            volts: 16.0,
            dims: ["1.6±0.2".into(), "0.8±0.2".into(), "0.8±0.2".into()],
            z_min_mohm: 5.02,
            f0_mhz: 1.93,
            bias_pct: vec![-49.0, -76.0, -89.0],
            bias_fit: vec![0.06, 3.84, 0.9],
        };
        let p = make_row(s, &r).unwrap();
        let hand: PartDef = serde_json::from_str(include_str!("../examples/GRM188R61C106MA73.part.json")).unwrap();
        assert_eq!(p.footprint_name, hand.footprint_name);
        let sim = |d: &PartDef| d.sim.as_ref().map(|s| s.text.clone()).unwrap_or_default();
        assert_eq!(sim(&p), sim(&hand));
    }
}
