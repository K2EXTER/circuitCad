//! Ferrite beads and common-mode chokes from their impedance curves (P6): parallel L‖R‖C sections in series, fitted
//! to |Z| (and, for a bead, its resistive part R) read off the data sheet's graph against the frequency.
//! A bead is its DC resistance and `sections` (usually 2) sections. A common-mode choke is, on each of its two lines,
//! the DC resistance, the leakage sections (what the differential-mode current sees) and the coupled winding sections
//! (two inductors with K = `k`, near 1, each with its own R and C across it): the common-mode current sees the
//! windings' L(1 + k), the differential-mode current only L(1 − k), so the two curves are fitted to two sets of
//! sections and do not pull on each other.

use super::num::{g, levenberg_marquardt};
use super::{LAST_WORD, Out, Row, best_of, row};
use serde::Deserialize;
use std::f64::consts::PI;

/// A curve read off the graph: points (frequency in MHz, |Z| in Ω), or (MHz, S21 in dB) when `s21_ref` is set.
#[derive(Clone, Debug, Deserialize)]
pub struct Curve {
    /// Where it was read (the figure).
    pub at: String,
    pub points: Vec<[f64; 2]>,
    /// The resistive part R (MHz, Ω): a bead's R curve.
    #[serde(default)]
    pub r: Vec<[f64; 2]>,
    /// The points are the transmission S21 (dB, ≤ 0) of the part in series between two ports of this impedance (Ω):
    /// 100 for the differential Sdd21 of the mixed-mode measurement, 25 for the common-mode Scc21.
    #[serde(default)]
    pub s21_ref: Option<f64>,
    /// The number of L‖R‖C sections fitted to it.
    #[serde(default = "one")]
    pub sections: usize,
}

fn one() -> usize {
    1
}

/// A table value: the impedance (Ω) or inductance (H) at a frequency (Hz).
#[derive(Clone, Debug, Deserialize)]
pub struct AtFreq {
    pub value: f64,
    pub f: f64,
    #[serde(default)]
    pub note: String,
}

/// A ferrite bead.
#[derive(Clone, Debug, Deserialize)]
pub struct BeadSpec {
    #[serde(flatten)]
    pub common: super::Common,
    /// The DC resistance (Ω; the table's max).
    pub rdc: f64,
    /// The impedance curve: |Z| and its resistive part R.
    pub impedance: Curve,
    /// The table's impedance (typ, at 100 MHz): compared only.
    #[serde(default)]
    pub z_table: Option<AtFreq>,
    /// The rated current (A), for the notes.
    #[serde(default)]
    pub i_rated: Option<f64>,
}

/// A common-mode choke (two windings).
#[derive(Clone, Debug, Deserialize)]
pub struct CmChokeSpec {
    #[serde(flatten)]
    pub common: super::Common,
    /// The DC resistance of one winding (Ω; the table's max).
    pub rdc: f64,
    /// The common-mode curve (both lines together, |Z| or Scc21).
    pub cm: Curve,
    /// The differential-mode curve (through one line and back through the other, |Z| or Sdd21).
    pub dm: Curve,
    /// The table's common-mode impedance or inductance: compared only.
    #[serde(default)]
    pub z_table: Option<AtFreq>,
    #[serde(default)]
    pub l_table: Option<AtFreq>,
    /// A power choke on a toroid: its leakage is the windings' own imperfect coupling (k from the differential curve
    /// instead of `k`), and its differential-mode resonance is the capacitance between the lines (R and C across a1–b1),
    /// which the common mode does not see. Leakage in series along the lines would meet the windings' C in a series
    /// resonance the common-mode curve does not have. With a |Z| curve and one section for `dm`.
    #[serde(default)]
    pub between_lines: bool,
    /// The windings' coupling.
    #[serde(default = "default_k")]
    pub k: f64,
    /// The rated current (A), for the notes.
    #[serde(default)]
    pub i_rated: Option<f64>,
}

fn default_k() -> f64 {
    0.9999
}

/// A small complex number (re, im).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cx(f64, f64);

impl Cx {
    fn add(self, o: Cx) -> Cx {
        Cx(self.0 + o.0, self.1 + o.1)
    }
    fn scale(self, s: f64) -> Cx {
        Cx(self.0 * s, self.1 * s)
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn inv(self) -> Cx {
        let d = self.0 * self.0 + self.1 * self.1;
        Cx(self.0 / d, -self.1 / d)
    }
}

/// One L‖R‖C section.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Section {
    l: f64,
    r: f64,
    c: f64,
}

impl Section {
    /// Its impedance at `f` (Hz).
    fn z(&self, f: f64) -> Cx {
        let w = 2.0 * PI * f;
        Cx(1.0 / self.r, w * self.c - 1.0 / (w * self.l)).inv()
    }
    /// The section of the logs of its values, each held in a range a part can have (1 pH〜1 H, 1 mΩ〜10 MΩ, 1 fF〜1 µF):
    /// a curve that ends below a section's resonance does not say its C, and the search would take it to 0 (and its R
    /// to infinity) and stop there.
    fn from_logs(p: &[f64]) -> Section {
        Section { l: p[0].clamp(1e-12f64.ln(), 0.0).exp(), r: p[1].clamp(1e-3f64.ln(), 1e7f64.ln()).exp(), c: p[2].clamp(1e-15f64.ln(), 1e-6f64.ln()).exp() }
    }
    fn logs(&self) -> [f64; 3] {
        [self.l.ln(), self.r.ln(), self.c.ln()]
    }
}

fn sum(r0: f64, secs: &[Section], f: f64) -> Cx {
    secs.iter().fold(Cx(r0, 0.0), |z, s| z.add(s.z(f)))
}

fn sections_of(p: &[f64]) -> Vec<Section> {
    p.chunks(3).map(Section::from_logs).collect()
}

/// S21 (dB) of the impedance `z` in series between two ports of `z0`.
fn s21_db(z: Cx, z0: f64) -> f64 {
    20.0 * (2.0 * z0 / Cx(2.0 * z0 + z.0, z.1).abs()).log10()
}

/// The residuals of a model `z(f)` against a curve: ln of |Z| over the reading, the resistive part's difference over |Z|,
/// or for an S21 curve the difference in dB over the reading.
fn residuals(c: &Curve, z: &impl Fn(f64) -> Cx) -> Vec<f64> {
    let mut v = vec![];
    for &[fm, y] in &c.points {
        let zm = z(fm * 1e6);
        v.push(match c.s21_ref {
            Some(z0) => s21_db(zm, z0) / y - 1.0,
            None => (zm.abs() / y).ln(),
        });
    }
    for &[fm, r] in &c.r {
        let zm = z(fm * 1e6);
        v.push((zm.0 - r) / zm.abs());
    }
    v
}

/// A repeatable stream of numbers in [0, 1) (the starting points of the search).
fn stream(seed: u64) -> impl FnMut() -> f64 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The best `n` sections for the residuals `res` (of the sections' logs), from 40 starting points spread around a
/// guess read off the curve: L from its lowest point, R from its peak, C from the peak's frequency.
fn fit_sections(n: usize, curve: &Curve, guess_l: f64, res: &(impl Fn(&[f64]) -> Vec<f64> + Sync)) -> Vec<Section> {
    let (fp, zp) = curve.points.iter().fold((0.0, 0.0), |b, &[f, y]| if y > b.1 { (f * 1e6, y) } else { b });
    let (fp, zp) = if curve.s21_ref.is_some() { (curve.points[curve.points.len() - 1][0] * 1e6, 100.0) } else { (fp, zp) };
    let starts: Vec<Vec<f64>> = (0..40u64)
        .map(|seed| {
            let mut u = stream(seed + 1);
            let mut span = |a: f64, b: f64| (a.ln() + u() * (b.ln() - a.ln())).exp();
            let mut p = vec![];
            for _ in 0..n {
                let l = guess_l / n as f64 * span(0.3, 3.0);
                p.extend(Section { l, r: zp * span(0.2, 5.0), c: 1.0 / ((2.0 * PI * fp).powi(2) * l) * span(0.1, 10.0) }.logs());
            }
            p
        })
        .collect();
    let (x, _) = best_of(&starts, |p0| {
        let x = levenberg_marquardt(res, p0);
        let c = res(&x).iter().map(|v| v * v).sum();
        (x, c)
    });
    // the sections in the order of their inductance (the largest first), so the card does not depend on the search
    let mut s = sections_of(&x);
    s.sort_by(|a, b| b.l.total_cmp(&a.l));
    s
}

fn check_curve(c: &Curve, name: &str) -> Result<(), String> {
    if c.points.len() < 3 * c.sections.max(1) {
        return Err(format!("{name}: 点が少なすぎます (段 1 つに 3 点以上)"));
    }
    if c.sections == 0 || c.sections > 4 {
        return Err(format!("{name}: sections は 1〜4 で"));
    }
    if c.points.windows(2).any(|w| w[1][0] <= w[0][0]) || c.points.iter().any(|p| p[0] <= 0.0) {
        return Err(format!("{name}: 周波数 (MHz) の低い順に、0 より大きく"));
    }
    match c.s21_ref {
        Some(_) if c.points.iter().any(|p| p[1] >= 0.0) => Err(format!("{name}: S21 は負の dB で (0 に近すぎる点は読みの誤差が大きいので入れない)")),
        None if c.points.iter().any(|p| p[1] <= 0.0) => Err(format!("{name}: |Z| は 0 より大きく (Ω)")),
        _ => Ok(()),
    }
}

/// The frequency for a row's condition: "100 MHz", "10 kHz".
fn freq(f: f64) -> String {
    if f >= 1e9 {
        format!("{} GHz", g(f / 1e9, 4))
    } else if f >= 1e6 {
        format!("{} MHz", g(f / 1e6, 4))
    } else {
        format!("{} kHz", g(f / 1e3, 4))
    }
}

/// Rows of a curve: the reading next to the model at each point.
fn curve_rows(c: &Curve, item: &str, z: &impl Fn(f64) -> Cx, rows: &mut Vec<Row>) {
    for &[fm, y] in &c.points {
        let zm = z(fm * 1e6);
        match c.s21_ref {
            Some(z0) => rows.push(row(&format!("{item}の減衰"), freq(fm * 1e6), -y, -s21_db(zm, z0), "dB")),
            None => rows.push(row(format!("{item} |Z|").trim(), freq(fm * 1e6), y, zm.abs(), "Ω")),
        }
    }
    for &[fm, r] in &c.r {
        let zm = z(fm * 1e6);
        let mut x = row(format!("{item} R").trim(), freq(fm * 1e6), r, zm.0, "Ω");
        // R under a tenth of |Z| is a small part of it: the fit weighs it by |Z|, and a log graph does not read it closely
        x.compare_only = r < 0.1 * zm.abs();
        rows.push(x);
    }
}

/// The span of a curve's frequencies, for the notes.
fn span(c: &Curve) -> String {
    format!("{}〜{}", freq(c.points[0][0] * 1e6), freq(c.points[c.points.len() - 1][0] * 1e6))
}

/// The largest |error| of the fitted rows (%), and a note when it is large.
fn worst(rows: &[Row], what: &str, notes: &mut Vec<String>) {
    let w = rows.iter().filter(|r| !r.compare_only).map(|r| r.error_pct().abs()).fold(0.0, f64::max);
    if w > 25.0 {
        notes.push(format!("{what}: 曲線から最大 {w:.0} % ずれています。段の数 (sections) を増やすか、曲線の読みを確かめてください"));
    }
}

fn section_text(name: &str, a: &str, b: &str, s: &Section, lines: &mut Vec<String>) {
    lines.push(format!("L{name} {a} {b} {}", g(s.l, 5)));
    lines.push(format!("R{name} {a} {b} {}", g(s.r, 5)));
    lines.push(format!("C{name} {a} {b} {}", g(s.c, 5)));
}

/// A value with its unit for the notes: "10.9 mH", "89.2 kΩ", "1.2 pF".
fn si(v: f64, unit: &str) -> String {
    let (scale, prefix) = [(1e6, "M"), (1e3, "k"), (1.0, ""), (1e-3, "m"), (1e-6, "µ"), (1e-9, "n"), (1e-12, "p"), (1e-15, "f")].into_iter().find(|(s, _)| v.abs() >= *s * 0.9999).unwrap_or((1e-15, "f"));
    format!("{} {prefix}{unit}", g(v / scale, 3))
}

fn describe(s: &[Section]) -> String {
    s.iter().map(|s| format!("{}‖{}‖{}", si(s.l, "H"), si(s.r, "Ω"), si(s.c, "F"))).collect::<Vec<_>>().join("、")
}

pub(super) fn fit_bead(s: &BeadSpec) -> Result<Out, String> {
    check_curve(&s.impedance, "impedance")?;
    if s.rdc.is_nan() || s.rdc < 0.0 {
        return Err("直流抵抗 rdc は 0 以上で (Ω)".into());
    }
    let c = &s.impedance;
    let [f0, z0] = c.points[0];
    let guess_l = (z0 - s.rdc).max(z0 * 0.5) / (2.0 * PI * f0 * 1e6);
    let res = |p: &[f64]| {
        let secs = sections_of(p);
        residuals(c, &|f| sum(s.rdc, &secs, f))
    };
    let secs = fit_sections(c.sections, c, guess_l, &res);
    let z = |f: f64| sum(s.rdc, &secs, f);
    let mut rows = vec![];
    curve_rows(c, "", &z, &mut rows);
    if let Some(t) = &s.z_table {
        let mut r = row("|Z| (表の値)", freq(t.f), t.value, z(t.f).abs(), "Ω");
        r.compare_only = true;
        rows.push(r);
    }
    let mut notes = vec![];
    worst(&rows, "インピーダンス", &mut notes);
    let name = &s.common.name;
    let mut lines = vec![format!(".subckt {name} 1 2"), format!("R0 1 n0 {}", g(s.rdc, 4))];
    for (k, sec) in secs.iter().enumerate() {
        let b = if k + 1 == secs.len() { "2".to_string() } else { format!("n{}", k + 1) };
        section_text(&format!("{}", k + 1), &format!("n{k}"), &b, sec, &mut lines);
    }
    lines.push(format!(".ends {name}"));
    let rated = s.i_rated.map(|i| format!("定格電流 {} の近くでは", super::amps(i))).unwrap_or_default();
    let limits = vec![
        format!("等価回路 (直流抵抗 {} に L‖R‖C の段を {} つ直列: {}) を、データシートの |Z| と R の曲線 ({}) に合わせたものです。", si(s.rdc, "Ω"), secs.len(), describe(&secs), span(c)),
        format!("直流の電流でフェライトが飽和してインピーダンスが下がること (直流重畳特性) は入っていません。{rated}実物の |Z| はグラフよりかなり小さくなります。"),
        "直流抵抗はデータシートの最大値です。温度によるインピーダンスの変化は入っていません。".into(),
        format!("曲線の範囲 ({}) の外は等価回路の外挿で、確かめていません。", span(c)),
        LAST_WORD.into(),
    ];
    Ok((lines.join("\n"), limits, rows, notes))
}

/// One line of a choke: its leakage sections and its winding sections (with the winding's inductance as it is seen,
/// L(1 + k) for the common mode or L(1 − k) for the differential mode).
fn line_z(rdc: f64, leak: &[Section], wind: &[Section], m: f64, f: f64) -> Cx {
    let w: Vec<Section> = wind.iter().map(|s| Section { l: s.l * m, ..*s }).collect();
    sum(rdc, leak, f).add(sum(0.0, &w, f))
}

pub(super) fn fit_cmchoke(s: &CmChokeSpec) -> Result<Out, String> {
    check_curve(&s.cm, "cm")?;
    check_curve(&s.dm, "dm")?;
    if !(s.k > 0.9 && s.k < 1.0) {
        return Err("結合係数 k は 0.9〜1 の間で (ふつう 0.9999)".into());
    }
    if s.rdc.is_nan() || s.rdc < 0.0 {
        return Err("直流抵抗 rdc は 0 以上で (Ω)".into());
    }
    if s.between_lines && (s.dm.s21_ref.is_some() || s.dm.sections != 1) {
        return Err("between_lines はディファレンシャルモードの |Z| の曲線 (S21 ではなく) と、段 1 つ (sections 1) で使います".into());
    }
    // `between_lines`: the leakage section's L is the windings' own leakage (k = 1 − L / the winding's L), its R and C
    // are across the lines (2R and C/2: the same as R and C along each line, seen by the differential mode)
    let k_of = |leak: &[Section], wind: &[Section]| match leak.first() {
        Some(l) if s.between_lines => (1.0 - l.l / wind.iter().map(|w| w.l).sum::<f64>()).clamp(0.9, 0.999_999),
        _ => s.k,
    };
    // the common mode: both lines side by side (half a line); the differential: out on one and back on the other (two)
    let cm = |leak: &[Section], wind: &[Section], f: f64| {
        let along = if s.between_lines { &[][..] } else { leak };
        line_z(s.rdc, along, wind, 1.0 + k_of(leak, wind), f).scale(0.5)
    };
    let dm = |leak: &[Section], wind: &[Section], f: f64| {
        let along = if s.between_lines { &[][..] } else { leak };
        let z = line_z(s.rdc, along, wind, 1.0 - k_of(leak, wind), f).scale(2.0);
        match leak.first() {
            Some(l) if s.between_lines => z.inv().add(Cx(0.5 / l.r, 2.0 * PI * f * l.c / 2.0)).inv(),
            _ => z,
        }
    };
    let guess = |c: &Curve, per: f64| {
        let [f0, y0] = c.points[0];
        match c.s21_ref {
            // |S21| = 2 Z0 / |2 Z0 + jX|: the reactance at the first point
            Some(z0) => 2.0 * z0 * ((10f64.powf(-y0 / 10.0)) - 1.0).max(1e-6).sqrt() / (2.0 * PI * f0 * 1e6) / per,
            None => y0 / (2.0 * PI * f0 * 1e6) / per,
        }
    };
    // 1. the windings to the common mode (the leakage left out: it is small there)
    let wind = fit_sections(s.cm.sections, &s.cm, guess(&s.cm, 0.5 * (1.0 + s.k)), &|p: &[f64]| residuals(&s.cm, &|f| cm(&[], &sections_of(p), f)));
    // 2. the leakage to the differential mode, the windings as they are
    let leak = fit_sections(s.dm.sections, &s.dm, guess(&s.dm, 2.0), &|p: &[f64]| residuals(&s.dm, &|f| dm(&sections_of(p), &wind, f)));
    // 3. the windings again with the leakage in, then the leakage again with those windings (one curve at a time: fitted
    // together, the windings' C would bend to the differential peak and the common mode would pay for it)
    let refine = |x0: &[Section], res: &dyn Fn(&[f64]) -> Vec<f64>| -> Vec<Section> {
        let p0: Vec<f64> = x0.iter().flat_map(Section::logs).collect();
        let p = levenberg_marquardt(&|p: &[f64]| res(p), &p0);
        let cost = |p: &[f64]| res(p).iter().map(|v| v * v).sum::<f64>();
        let mut out = sections_of(if cost(&p) <= cost(&p0) { &p } else { &p0 });
        out.sort_by(|a, b| b.l.total_cmp(&a.l));
        out
    };
    let wind = refine(&wind, &|p: &[f64]| residuals(&s.cm, &|f| cm(&leak, &sections_of(p), f)));
    let leak = refine(&leak, &|p: &[f64]| residuals(&s.dm, &|f| dm(&sections_of(p), &wind, f)));
    let k = k_of(&leak, &wind);
    let zc = |f: f64| cm(&leak, &wind, f);
    let zd = |f: f64| dm(&leak, &wind, f);
    let mut rows = vec![];
    curve_rows(&s.cm, "コモンモード", &zc, &mut rows);
    curve_rows(&s.dm, "ディファレンシャルモード", &zd, &mut rows);
    if let Some(t) = &s.z_table {
        let mut r = row("コモンモード |Z| (表の値)", freq(t.f), t.value, zc(t.f).abs(), "Ω");
        r.compare_only = true;
        rows.push(r);
    }
    if let Some(t) = &s.l_table {
        let z = zc(t.f);
        let mut r = row("コモンモードのインダクタンス (表の値)", freq(t.f), t.value * 1e6, z.1 / (2.0 * PI * t.f) * 1e6, "µH");
        r.compare_only = true;
        rows.push(r);
    }
    let mut notes = vec![];
    worst(&rows, "曲線", &mut notes);
    let name = &s.common.name;
    let mut lines = vec![format!(".subckt {name} a1 a2 b1 b2")];
    let along = if s.between_lines { &[][..] } else { &leak[..] };
    for side in ["a", "b"] {
        lines.push(format!("R{side} {side}1 {side}n0 {}", g(s.rdc, 4)));
        let all: Vec<(String, &Section)> = along.iter().enumerate().map(|(k, x)| (format!("l{side}{}", k + 1), x)).chain(wind.iter().enumerate().map(|(k, x)| (format!("w{side}{}", k + 1), x))).collect();
        for (k, (n, sec)) in all.iter().enumerate() {
            let b = if k + 1 == all.len() { format!("{side}2") } else { format!("{side}n{}", k + 1) };
            section_text(n, &format!("{side}n{k}"), &b, sec, &mut lines);
        }
    }
    if s.between_lines {
        lines.push(format!("Rx a1 b1 {}", g(2.0 * leak[0].r, 5)));
        if let Some(c) = leak.first().map(|l| l.c / 2.0).filter(|c| *c > 1e-15) {
            lines.push(format!("Cx a1 b1 {}", g(c, 5)));
        }
    }
    for n in 1..=wind.len() {
        lines.push(format!("K{n} Lwa{n} Lwb{n} {}", g(k, 6)));
    }
    lines.push(format!(".ends {name}"));
    let rated = s.i_rated.map(|i| format!(" (定格電流 {})", super::amps(i))).unwrap_or_default();
    // the capacitance across the lines, unless the fit took it to its floor (the windings' own C already gives the peak)
    let cx = leak.first().map(|l| l.c / 2.0).filter(|c| *c > 1e-15);
    let across = match cx {
        Some(c) => format!("{} と {}", si(2.0 * leak[0].r, "Ω"), si(c, "F")),
        None => si(2.0 * leak.first().map_or(0.0, |l| l.r), "Ω"),
    };
    let first = if s.between_lines {
        format!(
            "等価回路: 各線に直流抵抗 {} と結合した巻線 ({}、結合係数 k = {}。漏れインダクタンスは 1 線あたり {})、線の間 (a1–b1) に {}。コモンモード ({}) とディファレンシャルモード ({}) の曲線に合わせたものです。",
            si(s.rdc, "Ω"),
            describe(&wind),
            g(k, 5),
            si(leak[0].l, "H"),
            across,
            span(&s.cm),
            span(&s.dm)
        )
    } else {
        format!(
            "等価回路: 各線に直流抵抗 {}、漏れの段 ({})、結合した巻線 ({}、結合係数 k = {}) を直列。コモンモード ({}) とディファレンシャルモード ({}) の曲線に合わせたものです。",
            si(s.rdc, "Ω"),
            describe(&leak),
            describe(&wind),
            g(k, 6),
            span(&s.cm),
            span(&s.dm)
        )
    };
    let limits = vec![
        first,
        format!("電流によるコアの飽和{rated}は入っていません。とくにディファレンシャルモードの電流が大きいと、実物のコモンモードのインピーダンスは下がります。"),
        if s.between_lines && cx.is_some() {
            "巻線の間の容量は、ディファレンシャルモードの共振に合わせた線の間の 1 つのコンデンサだけです。高い周波数でのモードの変換 (ディファレンシャルからコモンへ) は再現しません。".into()
        } else if s.between_lines {
            "巻線の容量は各巻線に並列の 1 つだけ (コモンモードの曲線に合わせた値) なので、ディファレンシャルモードの共振の周波数と高さはデータシートと合いません。高い周波数でのモードの変換 (ディファレンシャルからコモンへ) も再現しません。".into()
        } else {
            "2 つの巻線の間の容量は入っていないので、高い周波数でのモードの変換 (ディファレンシャルからコモンへ) は再現しません。".into()
        },
        "直流抵抗はデータシートの最大値です。温度による変化は入っていません。曲線の範囲の外は等価回路の外挿で、確かめていません。".into(),
        LAST_WORD.into(),
    ];
    Ok((lines.join("\n"), limits, rows, notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn common() -> super::super::Common {
        super::super::Common { part: "X".into(), name: "X".into(), source: "test".into(), url: String::new(), description: String::new(), read: String::new(), remarks: vec![] }
    }

    #[test]
    fn a_section_peaks_at_its_resistance() {
        let s = Section { l: 1e-6, r: 500.0, c: 1e-12 };
        let f0 = 1.0 / (2.0 * PI * (s.l * s.c).sqrt());
        let z = s.z(f0);
        assert!((z.0 - 500.0).abs() < 1e-6 && z.1.abs() < 1e-6, "{z:?}");
        // well below: the inductor
        assert!((s.z(1e5).1 - 2.0 * PI * 1e5 * 1e-6).abs() < 1e-4);
    }

    #[test]
    fn a_bead_fits_its_own_curve_back() {
        let truth = [Section { l: 1e-6, r: 500.0, c: 1.2e-12 }, Section { l: 2.5e-6, r: 180.0, c: 1.3e-12 }];
        let fs = [1.0, 3.0, 10.0, 30.0, 100.0, 200.0, 300.0, 500.0, 1000.0, 2000.0];
        let pts: Vec<[f64; 2]> = fs.iter().map(|&f| [f, sum(0.3, &truth, f * 1e6).abs()]).collect();
        let r: Vec<[f64; 2]> = fs.iter().map(|&f| [f, sum(0.3, &truth, f * 1e6).0]).collect();
        let spec = BeadSpec { common: common(), rdc: 0.3, impedance: Curve { at: String::new(), points: pts, r, s21_ref: None, sections: 2 }, z_table: None, i_rated: Some(0.5) };
        let (text, limits, rows, notes) = fit_bead(&spec).unwrap();
        assert!(rows.iter().all(|r| r.error_pct().abs() < 0.5), "{rows:?}");
        assert!(notes.is_empty(), "{notes:?}");
        assert!(text.starts_with(".subckt X 1 2") && text.contains("R0 1 n0 0.3") && text.ends_with(".ends X"), "{text}");
        assert!(limits[1].contains("500 mA"), "{limits:?}");
    }

    #[test]
    fn a_choke_fits_both_modes_back() {
        let (k, rdc) = (0.9999, 0.3);
        let wind = [Section { l: 100e-9, r: 900.0, c: 0.2e-12 }];
        let leak = [Section { l: 7e-9, r: 300.0, c: 0.05e-12 }];
        let fs = [1.0, 3.0, 10.0, 30.0, 100.0, 300.0, 500.0, 1000.0];
        let cm: Vec<[f64; 2]> = fs.iter().map(|&f| [f, line_z(rdc, &leak, &wind, 1.0 + k, f * 1e6).scale(0.5).abs()]).collect();
        let dm: Vec<[f64; 2]> = fs.iter().map(|&f| [f, s21_db(line_z(rdc, &leak, &wind, 1.0 - k, f * 1e6).scale(2.0), 100.0)]).collect();
        let curve = |points, s21_ref| Curve { at: String::new(), points, r: vec![], s21_ref, sections: 1 };
        let spec = CmChokeSpec { common: common(), rdc, cm: curve(cm, None), dm: curve(dm, Some(100.0)), z_table: None, l_table: None, between_lines: false, k, i_rated: None };
        let (text, _, rows, _) = fit_cmchoke(&spec).unwrap();
        assert!(rows.iter().all(|r| r.error_pct().abs() < 1.0), "{rows:?}");
        assert!(rows.iter().any(|r| r.item == "ディファレンシャルモードの減衰"), "{rows:?}");
        assert!(text.starts_with(".subckt X a1 a2 b1 b2") && text.contains("K1 Lwa1 Lwb1 0.9999"), "{text}");
    }

    #[test]
    fn a_curve_out_of_order_is_refused() {
        let c = Curve { at: String::new(), points: vec![[10.0, 5.0], [1.0, 1.0], [100.0, 50.0]], r: vec![], s21_ref: None, sections: 1 };
        assert!(check_curve(&c, "cm").unwrap_err().contains("低い順"));
    }
}
