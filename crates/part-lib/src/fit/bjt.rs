//! Bipolar transistor (Gummel-Poon, the simulator's `bjt_eval` in sim-core `dc/devices.rs`): `IS`, `BF`, `ISE`, `NE`,
//! `IKF`, `BR`, `RB`, `RE`, `RC` fitted at once to the hFE curve and the "ON" voltages graph (Nelder-Mead from three
//! starting points, as the Python generator did with SciPy); `CJE`/`CJC` from the Cibo/Cobo curves, `TF` from fT,
//! `VAF` from hoe. A PNP is fitted with magnitudes (the equations are the same).

use super::num::{brentq, g, nelder_mead, ohms};
use super::{LAST_WORD, Out, Row, amps, cap_at, fit_cap, row};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct BjtSpec {
    #[serde(flatten)]
    pub common: super::Common,
    #[serde(default)]
    pub pnp: bool,
    /// The figure names for the limits text: the hFE curve, the "ON" voltages, the capacitances.
    pub figs: Figs,
    /// The hFE where the normalised curve is 1 (at `hfe_vce`); `hfe_norm` is the normalised curve.
    pub hfe_peak: f64,
    /// How `hfe_peak` was chosen and how much real parts vary (one or two sentences for the limits text).
    pub hfe_note: String,
    /// (IC A, hFE / hfe_peak).
    pub hfe_norm: Vec<[f64; 2]>,
    /// The hFE graph is the gain itself, not a curve normalised to 1 (then `hfe_peak` is 1 and `hfe_norm` holds hFE).
    #[serde(default)]
    pub hfe_absolute: bool,
    /// Fit the forward emission coefficient NF too (1 when false): a VBE(on) graph that rises more than 60 mV a decade
    /// (Fairchild's straight lines for the PN2222A: 73 mV) cannot be followed with NF = 1, and the fit then bends hFE.
    #[serde(default)]
    pub fit_nf: bool,
    /// The collector-emitter voltage of the hFE curve (V; 1 V when not given).
    #[serde(default = "one_volt")]
    pub hfe_vce: f64,
    /// How much the hFE points weigh against the voltages (4 when not given: 10 mV of VBE counts as much as 50 % of hFE; 40: as 16 %).
    #[serde(default = "four")]
    pub hfe_weight: f64,
    /// (IC A, VBE V) at `on_vce`.
    pub vbe_on: Vec<[f64; 2]>,
    /// (IC A, V) at IC/IB = `sat_ratio`.
    pub vbe_sat: Vec<[f64; 2]>,
    pub vce_sat: Vec<[f64; 2]>,
    /// The IC/IB of the saturation curves (10 when not given; onsemi's BC846 series: 20).
    #[serde(default = "ten")]
    pub sat_ratio: f64,
    /// (reverse voltage V, F): emitter-base with the collector open, collector-base with the emitter open.
    /// Empty when the data sheet gives no capacitance (BD140): no CJE / CJC, and the limits say so.
    #[serde(default)]
    pub cibo: Vec<[f64; 2]>,
    #[serde(default)]
    pub cobo: Vec<[f64; 2]>,
    /// fT (Hz); the min when no typ is given (the model is then as slow as the min allows).
    #[serde(default)]
    pub ft_min: Option<f64>,
    /// fT typ (Hz), when the data sheet gives one: used instead of the min.
    #[serde(default)]
    pub ft_typ: Option<f64>,
    /// The collector-emitter voltage of the VBE(on) curve (V; 1 V when not given).
    #[serde(default = "one_volt")]
    pub on_vce: f64,
    /// hoe min and max (S) at IC = 1 mA, VCE = 10 V: VAF from their geometric mean.
    #[serde(default)]
    pub hoe: Option<[f64; 2]>,
    /// VAF (V) and where it comes from, when there is no hoe ("データシートに出力の特性が無いので仮定").
    #[serde(default)]
    pub vaf: Option<(f64, String)>,
}

fn one_volt() -> f64 {
    1.0
}

fn four() -> f64 {
    4.0
}

fn ten() -> f64 {
    10.0
}

#[derive(Clone, Debug, Deserialize)]
pub struct Figs {
    pub hfe: String,
    pub on: String,
    pub cap: String,
}

const VT: f64 = crate::diode::VT;

#[derive(Clone, Copy, Debug)]
pub(super) struct P {
    pub(super) is: f64,
    pub(super) bf: f64,
    pub(super) ise: f64,
    pub(super) ne: f64,
    pub(super) ikf: f64,
    pub(super) rb: f64,
    pub(super) re: f64,
    pub(super) br: f64,
    pub(super) rc: f64,
    pub(super) vaf: f64,
    pub(super) nf: f64,
}

/// (collector current, base current) of the intrinsic transistor.
pub(super) fn ev(p: &P, vbe: f64, vbc: f64) -> (f64, f64) {
    let (ef, er) = ((vbe / (p.nf * VT)).min(200.0).exp(), (vbc / VT).min(200.0).exp());
    let (iff, ir) = (p.is * (ef - 1.0), p.is * (er - 1.0));
    let q2 = iff / p.ikf;
    let h = if q2 > 0.0 { 2.0 / (1.0 + (1.0 + 4.0 * q2).sqrt()) } else { 1.0 };
    let ile = p.ise * ((vbe / (p.ne * VT)).min(200.0).exp() - 1.0);
    let k = 1.0 - vbc / p.vaf;
    ((iff - ir) * k * h - ir / p.br, iff / p.bf + ile + ir / p.br)
}

/// VBE at the pins and hFE at collector current `ic` and collector-emitter voltage `vce`.
fn on(p: &P, ic: f64, vce: f64) -> Option<(f64, f64)> {
    let v = brentq(|v| ev(p, v, v - vce).0 - ic, 0.2, 1.3)?;
    let ib = ev(p, v, v - vce).1;
    Some((v + ib * p.rb + (ic + ib) * p.re, ic / ib))
}

/// VBE(sat) and VCE(sat) at the pins with IC/IB = `ratio` (Newton on the two junction voltages).
fn sat(p: &P, ic: f64, ratio: f64) -> Option<(f64, f64)> {
    let ib = ic / ratio;
    let f = |x: [f64; 2]| {
        let (c, b) = ev(p, x[0], x[1]);
        [(c - ic) / ic, (b - ib) / ib]
    };
    for guess in [[0.75, 0.65], [0.8, 0.7], [0.7, 0.6], [0.85, 0.8]] {
        let mut x = guess;
        for _ in 0..200 {
            let r = f(x);
            let h = 1e-7;
            let (a, b) = (f([x[0] + h, x[1]]), f([x[0], x[1] + h]));
            let j = [[(a[0] - r[0]) / h, (b[0] - r[0]) / h], [(a[1] - r[1]) / h, (b[1] - r[1]) / h]];
            let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
            if !det.is_finite() || det == 0.0 {
                break;
            }
            let mut d = [(-r[0] * j[1][1] + r[1] * j[0][1]) / det, (-r[1] * j[0][0] + r[0] * j[1][0]) / det];
            let big = d[0].abs().max(d[1].abs());
            if big > 0.05 {
                d = [d[0] * 0.05 / big, d[1] * 0.05 / big];
            }
            x = [x[0] + d[0], x[1] + d[1]];
            if big < 1e-13 {
                break;
            }
        }
        let r = f(x);
        if r[0].abs() + r[1].abs() <= 1e-9 {
            let (vbe, vbc) = (x[0], x[1]);
            let ie = ic + ib;
            return Some((vbe + ib * p.rb + ie * p.re, (vbe - vbc) + ic * p.rc + ie * p.re));
        }
    }
    None
}

fn vaf_of(b: &BjtSpec) -> Result<f64, String> {
    match (&b.hoe, &b.vaf) {
        (Some(h), _) => Ok(((1e-3 / (h[0] * h[1]).sqrt() - 10.0) / 10.0).round_ties_even() * 10.0),
        (None, Some((v, _))) => Ok(*v),
        (None, None) => Err("Early 電圧の元がありません。hoe (min と max、1 mA) か、vaf (値と、その理由) を書いてください".into()),
    }
}

/// x = log10 of IS, BF, ISE; NE; log10 of IKF, RB, RE, BR, RC.
/// x[9], when there, is NF.
fn unpack(x: &[f64], vaf: f64) -> P {
    let e = |v: f64| 10f64.powf(v);
    P { is: e(x[0]), bf: e(x[1]), ise: e(x[2]), ne: x[3], ikf: e(x[4]), rb: e(x[5]), re: e(x[6]), br: e(x[7]), rc: e(x[8]), vaf, nf: x.get(9).copied().unwrap_or(1.0) }
}

fn cost(x: &[f64], b: &BjtSpec, vaf: f64) -> f64 {
    let p = unpack(x, vaf);
    // physical ranges: the leakage's emission coefficient, the reverse gain, and the ideal gain BF within 4 times the
    // curve's top (a wide hFE curve otherwise pulls BF to tens of thousands with a tiny IKF)
    let top = b.hfe_norm.iter().map(|r| r[1]).fold(0.0, f64::max) * b.hfe_peak;
    // and the knee current IKF within a hundred times the curve's largest current: past that it no longer bends the curve, and the
    // search may wander off to 1e43 (BD139 on Linux), which the simulator then carries as a number with no meaning
    let imax = b.hfe_norm.iter().map(|r| r[0]).fold(0.0, f64::max);
    if !((1.2..=3.0).contains(&p.ne) && (0.5..=50.0).contains(&p.br) && p.bf <= 4.0 * top && (1.0..=1.5).contains(&p.nf) && p.ikf <= 100.0 * imax) {
        return 1e6;
    }
    let mut e = 0.0;
    for [ic, n] in &b.hfe_norm {
        let Some((_, h)) = on(&p, *ic, b.hfe_vce) else { return 1e6 };
        e += b.hfe_weight * (h / (b.hfe_peak * n)).ln().powi(2);
    }
    for [ic, v] in &b.vbe_on {
        let Some((m, _)) = on(&p, *ic, b.on_vce) else { return 1e6 };
        e += ((m - v) / 0.01).powi(2);
    }
    // VBE(sat) and VCE(sat) are mostly read at the same currents: each solved once
    let sat = super::once_each(|ic| sat(&p, ic, b.sat_ratio));
    for [ic, v] in &b.vbe_sat {
        let Some((m, _)) = sat(*ic) else { return 1e6 };
        e += ((m - v) / 0.015).powi(2);
    }
    for [ic, v] in &b.vce_sat {
        let Some((_, m)) = sat(*ic) else { return 1e6 };
        e += ((m - v) / 0.02).powi(2);
    }
    if e.is_finite() { e } else { 1e6 }
}

/// The fit's objective for a model card as written (`.model … NPN(IS=… BF=…)`): how far it is from the readings, as the fit measures it.
pub(super) fn objective(b: &BjtSpec, text: &str) -> Option<f64> {
    let m = super::card_params(text, None)?;
    let l = |k: &str| m.get(k).map(|v| v.log10());
    let mut x = vec![l("IS")?, l("BF")?, l("ISE")?, *m.get("NE")?, l("IKF")?, l("RB")?, l("RE")?, l("BR")?, l("RC")?];
    if b.fit_nf {
        x.push(*m.get("NF")?);
    }
    // a value the fit left on the edge of its range comes back just past it once written with four digits (BC547's BF = 1318
    // against 4 × 329.4): back just inside the edge (10^log10 of the edge itself can land a last bit past it)
    let top = b.hfe_norm.iter().map(|r| r[1]).fold(0.0, f64::max) * b.hfe_peak;
    let imax = b.hfe_norm.iter().map(|r| r[0]).fold(0.0, f64::max);
    x[1] = x[1].min((4.0 * top * (1.0 - 1e-9)).log10());
    x[3] = x[3].clamp(1.2, 3.0);
    x[4] = x[4].min((100.0 * imax * (1.0 - 1e-9)).log10());
    x[7] = x[7].clamp((0.5f64 * (1.0 + 1e-9)).log10(), (50.0f64 * (1.0 - 1e-9)).log10());
    if let Some(nf) = x.get_mut(9) {
        *nf = nf.clamp(1.0, 1.5);
    }
    Some(cost(&x, b, *m.get("VAF")?))
}

pub fn fit(b: &BjtSpec) -> Result<Out, String> {
    if b.hfe_norm.len() < 3 || b.vbe_on.len() + b.vbe_sat.len() < 4 || b.vbe_sat.len() < 2 || b.vce_sat.len() < 2 {
        return Err("点が足りません。hFE の曲線は 3 点以上、VBE(sat)・VCE(sat) は 2 点以上、VBE と VBE(sat) で合わせて 4 点以上読んでください".into());
    }
    // Cobo alone may be one point (the table's Cob, 2SC1815): its grading is then the usual one; Cibo, when given, needs a curve
    if b.cibo.len() == 1 || (!b.cibo.is_empty() && b.cobo.is_empty()) {
        return Err("容量の点が足りません。Cibo は逆電圧を変えて 2 点以上、Cobo は 1 点以上読んでください (データシートに無ければ空に)".into());
    }
    let vaf = vaf_of(b)?;
    // no fT in the data sheet (BD139): no TF, and the limits say so
    let ft = b.ft_typ.or(b.ft_min);
    let l = f64::log10;
    let starts = [
        [l(2e-14), l(200.0), l(1e-13), 1.6, l(0.05), 1.0, l(0.3), l(5.0), 0.0],
        [l(3e-14), l(300.0), l(5e-12), 1.8, l(0.02), 0.8, l(0.5), l(30.0), 0.4],
        [l(1e-14), l(250.0), l(1e-12), 2.0, l(0.03), 0.5, l(0.2), l(10.0), 0.2],
        // from the readings: BF a little over the curve's top, IS through the lowest VBE(on) point, IKF well above the
        // largest current (a flat hFE curve, PN2222A: the three above are made for a peaked one)
        {
            let top = b.hfe_norm.iter().map(|r| r[1]).fold(0.0, f64::max) * b.hfe_peak;
            let [ic, v] = *b.vbe_on.first().unwrap_or(&b.vbe_sat[0]);
            let imax = b.hfe_norm.iter().map(|r| r[0]).fold(0.0, f64::max);
            [l(ic / (v / VT).exp()), l(1.2 * top), l(ic / (v / VT).exp() * 10.0), 1.6, l(5.0 * imax), 0.5, l(0.2), l(10.0), l(0.5)]
        },
    ];
    // with the gain weighing more the valley is narrower: the last start again with other leakages, knees and resistances
    let mut starts = starts.to_vec();
    if b.hfe_weight > 4.0 {
        let from = starts[3];
        for (ne, ikf, r) in [(1.3, 1.5, 0.1), (1.3, 5.0, 0.5), (2.2, 1.0, 0.2), (2.8, 1.5, 0.1), (1.9, 0.6, 0.6)] {
            let mut x = from;
            x[1] += l(1.5);
            x[2] += (ne - 1.3) * 3.5;
            x[3] = ne;
            x[4] += l(ikf / 5.0);
            x[6] = l(r);
            starts.push(x);
        }
    }
    let (x, c) = super::best_of(&starts, |x0| {
        let mut f = |x: &[f64]| cost(x, b, vaf);
        let mut x0 = x0.to_vec();
        if b.fit_nf {
            x0.push(1.1);
        }
        let (x, _) = nelder_mead(&mut f, &x0, 20000, 20000, 1e-7, 1e-10);
        nelder_mead(&mut f, &x, 20000, 20000, 1e-8, 1e-11)
    });
    if c >= 1e6 {
        return Err("当てはめが収まりませんでした。点の読み (電流の単位 A、電圧 V) を確かめてください".into());
    }
    let p = unpack(&x, vaf);
    let mut caps = String::new();
    if !b.cibo.is_empty() {
        let (cje, vje, mje) = fit_cap(&b.cibo, 10);
        caps += &format!(" CJE={} VJE={} MJE={}", g(cje, 4), g(vje, 6), g(mje, 6));
    }
    if !b.cobo.is_empty() {
        let (cjc, vjc, mjc) = fit_cap(&b.cobo, 10);
        caps += &format!(" CJC={} VJC={} MJC={}", g(cjc, 4), g(vjc, 6), g(mjc, 6));
    }
    let tf = ft.map(|f| format!(" TF={}", g(1.0 / (2.0 * std::f64::consts::PI * f), 4))).unwrap_or_default();
    let kind = if b.pnp { "PNP" } else { "NPN" };
    let text = format!(
        ".model {} {kind}(IS={} BF={} NF={} VAF={} IKF={} ISE={} NE={:.3} BR={} RB={} RE={} RC={}{caps}{tf})",
        b.common.name,
        g(p.is, 4),
        g(p.bf, 4),
        if b.fit_nf { format!("{:.3}", p.nf) } else { "1".into() },
        g(vaf, 4),
        g(p.ikf, 4),
        g(p.ise, 4),
        p.ne,
        g(p.br, 4),
        ohms(p.rb),
        ohms(p.re),
        ohms(p.rc),
    );
    let speed = match (b.ft_typ, ft) {
        (Some(f), _) => format!("fT の typ {} MHz から TF を決めました", g(f / 1e6, 6)),
        (None, Some(f)) => format!("fT の min {} MHz から TF を決めました (実物は、ふつうこれより速い)", g(f / 1e6, 6)),
        (None, None) => "データシートに fT が無いので、蓄積の時間 TF は入れていません (速いスイッチングや高い周波数では、実物より速く出ます)".into(),
    };
    let early = match (&b.hoe, &b.vaf) {
        (Some(h), _) => format!("Early 電圧 VAF {} V は、hoe ({}〜{} µmho、1 mA) の中ほどから。", g(vaf, 4), g(h[0] * 1e6, 6), g(h[1] * 1e6, 6)),
        (None, Some((_, why))) => format!("Early 電圧 VAF {} V は、{why}。", g(vaf, 4)),
        (None, None) => String::new(),
    };
    let limits = vec![
        format!("データシートの表と代表特性から作った等価モデルです (メーカーのモデルではありません)。出典: {}。データシートとの比べは docs/models/transistors.md。", b.common.source),
        format!("直流: {} (hFE の電流による変化{})・{} (VBE、VBE(sat)、VCE(sat)) に、IS・BF{}・ISE・NE・IKF・BR・RB・RE・RC を当てはめました。{}", b.figs.hfe, if b.hfe_absolute { "" } else { "。相対値" }, b.figs.on, if b.fit_nf { "・NF (VBE の傾き)" } else { "" }, b.hfe_note),
        if b.cobo.is_empty() {
            format!("容量: データシートに容量の値もグラフも無いので、入れていません (速いスイッチングや高い周波数では、実物より速く出ます)。速さ: {speed}。{early}")
        } else if b.cibo.is_empty() {
            let [v, c] = b.cobo[0];
            let one = if b.cobo.len() == 1 { format!("表の Cob の 1 点 ({} pF、VCB = {} V) から、電圧による変化はよくある形 (VJC 0.7 V、MJC 0.5) で", g(c * 1e12, 4), g(v, 4)) } else { format!("{} の Cobo に", b.figs.cap) };
            format!("容量: {one} CJC を決めました。Cib (エミッタ側) はデータシートに無いので入れていません (小さい電流で速く出ます)。速さ: {speed}。{early}")
        } else {
            format!("容量: {} の Cibo・Cobo に CJE・CJC を当てはめました。速さ: {speed}。{early}", b.figs.cap)
        },
        "扱わないもの: 蓄積時間 (逆方向の蓄積 TR は入れていない。飽和から抜ける速さは実物と違います)、雑音の 1/f 成分、温度によるパラメータの変化はシミュレータの標準の式、耐圧・定格電流・許容損失を超えても壊れません。".into(),
        LAST_WORD.into(),
    ];
    let mut rows: Vec<Row> = vec![];
    for [ic, n] in &b.hfe_norm {
        rows.push(row("hFE", format!("IC = {}、VCE = {} V", amps(*ic), g(b.hfe_vce, 4)), b.hfe_peak * n, on(&p, *ic, b.hfe_vce).map_or(f64::NAN, |o| o.1), ""));
    }
    for [ic, v] in &b.vbe_on {
        rows.push(row("VBE", format!("IC = {}、VCE = {} V", amps(*ic), g(b.on_vce, 4)), *v, on(&p, *ic, b.on_vce).map_or(f64::NAN, |o| o.0), "V"));
    }
    for [ic, v] in &b.vbe_sat {
        rows.push(row("VBE(sat)", format!("IC = {}、IC/IB = {}", amps(*ic), g(b.sat_ratio, 4)), *v, sat(&p, *ic, b.sat_ratio).map_or(f64::NAN, |o| o.0), "V"));
    }
    for [ic, v] in &b.vce_sat {
        rows.push(row("VCE(sat)", format!("IC = {}、IC/IB = {}", amps(*ic), g(b.sat_ratio, 4)), *v, sat(&p, *ic, b.sat_ratio).map_or(f64::NAN, |o| o.1), "V"));
    }
    let (cje, vje, mje) = if b.cibo.is_empty() { (0.0, 1.0, 0.5) } else { fit_cap(&b.cibo, 10) };
    let (cjc, vjc, mjc) = if b.cobo.is_empty() { (0.0, 1.0, 0.5) } else { fit_cap(&b.cobo, 10) };
    for [v, cc] in &b.cibo {
        rows.push(row("Cibo", format!("VEB = {} V", g(*v, 4)), *cc, cap_at(cje, vje, mje, *v), "F"));
    }
    for [v, cc] in &b.cobo {
        rows.push(row("Cobo", format!("VCB = {} V", g(*v, 4)), *cc, cap_at(cjc, vjc, mjc, *v), "F"));
    }
    let mut notes: Vec<String> = rows
        .iter()
        .filter(|r| r.item == "hFE" && r.error_pct().abs() > 15.0)
        .map(|r| format!("hFE が {} で {:+.0}% ずれています。Gummel-Poon の形では、hFE の曲線の両端を同時に合わせきれないことがあります", r.at, r.error_pct()))
        .collect();
    // voltages: 30 mV or more (VCE(sat) at a small current is a few tens of mV, so its percent says little)
    notes.extend(rows.iter().filter(|r| r.unit == "V" && (r.model - r.datasheet).abs() >= 0.03).map(|r| {
        let why = if r.item == "VCE(sat)" { "小さい電流の飽和電圧は、この形では逆方向の電流増幅率 BR で決まり、hFE や大きい電流の点と同時には合わせきれません (シミュレーションでは実物より低く出ます)" } else { "この形の式では、この電流の電圧まで合わせきれません" };
        format!("{} が {} で {:+.0} mV ずれています。{why}", r.item, r.at, (r.model - r.datasheet) * 1e3)
    }));
    Ok((text, limits, rows, notes))
}
