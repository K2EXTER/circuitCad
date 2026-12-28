//! Diode: `IS`, `N`, `RS` through the forward points (the same least squares as the part form's diode,
//! `part_lib::diode`), the band gap `EG` from a hot curve, `CJO`/`VJ`/`M` from the capacitance curve, `TT` from `trr`.
//! A zener (`zener`): `BV`/`IBV` from the nominal voltage at the test current, `NBV` (the breakdown's slope) from the
//! dynamic resistance read at a few currents.

use super::num::g;
use super::{LAST_WORD, Out, Row, amps, cap_at, fit_cap, row};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct DiodeSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub forward: Forward,
    /// The forward curve at another temperature (fits `EG` with `XTI` = 2).
    #[serde(default)]
    pub hot: Option<Hot>,
    pub breakdown: Breakdown,
    pub capacitance: Capacitance,
    #[serde(default)]
    pub recovery: Option<Recovery>,
    /// The sentence shown instead of the rectifier's "no trr" note (a Schottky diode: no stored charge).
    #[serde(default)]
    pub no_recovery: Option<String>,
    /// A zener's breakdown (then `BV`/`IBV`/`NBV` come from here, not from `breakdown`).
    #[serde(default)]
    pub zener: Option<Zener>,
    /// The largest saturation current allowed (A), below the table's reverse leakage: a forward graph too flat at its small currents
    /// (US1A to US1M: N = 3) otherwise gives an IS that leaks tens of µA in reverse. IS is then held there, and N and RS fitted.
    #[serde(default)]
    pub is_max: Option<f64>,
    /// A bridge rectifier (DB107): the readings are of one element, and the model is a `.subckt NAME ac1 ac2 p n` of
    /// four such diodes (the AC pins to + through two, - to the AC pins through the other two).
    #[serde(default)]
    pub bridge: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Zener {
    /// Where the dynamic resistance was read ("図 7 (動抵抗とツェナー電圧の代表特性) の 1・5・20 mA").
    pub at: String,
    /// The table's nominal zener voltage (V) at the test current `izt` (A).
    pub vz: f64,
    pub izt: f64,
    /// (current A, dynamic resistance Ω) from the typical curves, two or more.
    pub zz: Vec<[f64; 2]>,
    /// The table's typical Zzt at `izt` (Ω) and where it is from: compared only (often another maker or frequency).
    #[serde(default)]
    pub zzt_typ: Option<(f64, String)>,
    /// Typical leakage below the knee: (reverse voltage V, current A) and where it is from. Compared only.
    #[serde(default)]
    pub leak: Vec<[f64; 2]>,
    #[serde(default)]
    pub leak_at: String,
    /// The temperature coefficient of the zener voltage, in words (the model does not have it).
    pub tc: String,
}

/// The rise of the zener voltage from the first reading to each of the others, integrating the dynamic resistance
/// through the readings as power laws (straight lines on the data sheet's log-log graph).
fn rise_from_readings(zz: &[[f64; 2]]) -> Vec<f64> {
    let mut out = vec![0.0];
    for w in zz.windows(2) {
        let ([i0, z0], [i1, z1]) = (w[0], w[1]);
        let k = (z1 / z0).ln() / (i1 / i0).ln();
        let seg = if (k + 1.0).abs() < 1e-9 { z0 * i0 * (i1 / i0).ln() } else { z0 * i0.powf(-k) * (i1.powf(k + 1.0) - i0.powf(k + 1.0)) / (k + 1.0) };
        out.push(out.last().unwrap() + seg);
    }
    out
}

/// A typical leakage point at least this large is the breakdown's own tail (a low-voltage zener's soft knee) and goes into
/// the fit; a smaller one is surface leakage below an abrupt knee and is only compared.
const KNEE_LEAK: f64 = 1e-6;

/// `NBV`·VT by least squares over two kinds of voltage: the model's rise NBV·VT·ln(I/I0) + RS·(I − I0) against the rise
/// integrated from the dynamic resistance, and the drop from the test point, NBV·VT·ln(IZT/I) + RS·(IZT − I), against a
/// DC point on the knee (`knee`: (V, I)). The dynamic resistance is measured with AC; on a soft knee it integrates to
/// more than the DC points show, so both are kept.
fn fit_nbvt(zz: &[[f64; 2]], rs: f64, vz: f64, izt: f64, knee: &[[f64; 2]]) -> f64 {
    let rise = rise_from_readings(zz);
    let (mut num, mut den) = (0.0, 0.0);
    for (j, [i, _]) in zz.iter().enumerate().skip(1) {
        let l = (i / zz[0][0]).ln();
        num += l * (rise[j] - rs * (i - zz[0][0]));
        den += l * l;
    }
    for [v, i] in knee {
        let l = (izt / i).ln();
        num += l * (vz - v - rs * (izt - i));
        den += l * l;
    }
    num / den
}

#[derive(Clone, Debug, Deserialize)]
pub struct Forward {
    /// Where the points were read ("図 1 (VF と Tj の代表特性) の 25 °C").
    pub at: String,
    /// (current A, forward voltage V).
    pub points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Hot {
    /// °C
    pub temp: f64,
    pub points: Vec<[f64; 2]>,
    /// Where the points come from, when not from a curve of the same figure (an LED's: the table's temperature
    /// coefficient of VF applied to the 25 °C curve).
    #[serde(default)]
    pub at: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Breakdown {
    pub v: f64,
    pub i: f64,
    /// Where `v` and `i` come from.
    pub note: String,
    /// `i` is the table's whole leakage at `v`: the saturation current comes off it (else the model leaks `i` + IS there).
    #[serde(default)]
    pub less_is: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Capacitance {
    /// Where the points come from (or why there are none).
    pub at: String,
    /// (reverse voltage V, capacitance F); empty when the data sheet gives none.
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Recovery {
    pub trr: f64,
    #[serde(rename = "if")]
    pub i_f: f64,
    pub ir: f64,
    pub note: String,
}

/// The simulator's thermal voltage at 27 °C and its temperature scaling (sim-core temperature.rs).
const VT: f64 = crate::diode::VT;
const K_OVER_Q: f64 = 8.617333e-5;

fn vf(is: f64, n: f64, rs: f64, i: f64) -> f64 {
    n * VT * (i / is + 1.0).ln() + i * rs
}

/// The forward voltage at `temp` °C as the simulator scales `IS` with `EG` and `XTI`.
fn vf_hot(is: f64, n: f64, rs: f64, temp: f64, eg: f64, xti: f64, i: f64) -> f64 {
    let r = (temp + 273.15) / 300.15;
    let is_t = is * r.powf(xti / n) * (eg / (n * K_OVER_Q * (temp + 273.15)) * (r - 1.0)).exp();
    n * r * K_OVER_Q * 300.15 * (i / is_t + 1.0).ln() + rs * i
}

/// `EG` to 1 mV (0.3 .. 5 eV: a Schottky's 0.6, silicon's 1.1, an LED's 2 to 3.5) that puts the hot points on the model.
fn fit_eg(is: f64, n: f64, rs: f64, hot: &Hot, xti: f64) -> f64 {
    let mut best = (f64::INFINITY, 0.3);
    for m in 300..5000 {
        let eg = m as f64 / 1000.0;
        let e: f64 = hot.points.iter().map(|[i, u]| (vf_hot(is, n, rs, hot.temp, eg, xti, *i) - u).powi(2)).sum();
        if e < best.0 {
            best = (e, eg);
        }
    }
    best.1
}

pub fn fit(p: &DiodeSpec) -> Result<Out, String> {
    let pts = &p.forward.points;
    if pts.len() < 3 {
        return Err("順方向の点が足りません。電流の小・中・大で 3 点以上読んでください (IS・N・RS の 3 つを決めるため)".into());
    }
    if pts.iter().any(|[i, v]| !(*i > 0.0 && *v > 0.0)) {
        return Err("順方向の点は、電流 (A) と電圧 (V) を 0 より大きい数で書いてください".into());
    }
    // V = a·ln(I) + c + r·I (a = N·VT, c = −a·ln IS): linear least squares
    let rows: Vec<[f64; 3]> = pts.iter().map(|[i, _]| [i.ln(), 1.0, *i]).collect();
    let vs: Vec<f64> = pts.iter().map(|[_, v]| *v).collect();
    let s = crate::diode::least_squares(&rows, &vs, 3).ok_or("順方向の点から計算できませんでした。電流の離れた点を読んでください")?;
    let (a, c, rs) = (s[0], s[1], s[2]);
    if a <= 0.0 {
        return Err("電流を増やしても電圧が増えていません。順方向の点の読みを確かめてください".into());
    }
    if rs < 0.0 {
        return Err("大きい電流で電圧の上がりが小さすぎて、直列抵抗 RS が負になりました。大きい電流の点の読みを確かめてください".into());
    }
    let (mut is, mut n, mut rs) = ((-c / a).exp(), a / VT, rs);
    let held = p.is_max.filter(|m| is > *m);
    if let Some(m) = held {
        let rows: Vec<[f64; 3]> = pts.iter().map(|[i, _]| [(i / m).ln(), *i, 0.0]).collect();
        let s = crate::diode::least_squares(&rows, &vs, 2).ok_or("順方向の点から計算できませんでした。電流の離れた点を読んでください")?;
        (is, n, rs) = (m, s[0] / VT, s[1].max(0.0));
    }
    let mut out: Vec<Row> = pts.iter().map(|[i, v]| row("VF", format!("{} (25 °C)", amps(*i)), *v, vf(is, n, rs, *i), "V")).collect();
    let mut notes = vec![];
    let mut text = match &p.zener {
        None => format!(".model {} D(IS={} N={:.3} RS={} BV={} IBV={}", p.common.name, g(is, 4), n, g(rs, 4), g(p.breakdown.v, 4), g(if p.breakdown.less_is { (p.breakdown.i - is).max(p.breakdown.i * 1e-3) } else { p.breakdown.i }, 4)),
        Some(z) => {
            let mut zz = z.zz.clone();
            zz.sort_by(|a, b| a[0].total_cmp(&b[0]));
            if zz.len() < 2 || zz.iter().any(|[i, r]| !(*i > 0.0 && *r > 0.0)) {
                return Err("ツェナーの動抵抗の点を 2 つ以上、電流 (A) と抵抗 (Ω) を 0 より大きい数で書いてください".into());
            }
            let knee: Vec<[f64; 2]> = z.leak.iter().filter(|[_, i]| *i >= KNEE_LEAK).copied().collect();
            let nbvt = fit_nbvt(&zz, rs, z.vz, z.izt, &knee);
            if !(nbvt > 0.0) {
                return Err("動抵抗の読みから降伏の傾き NBV が求まりませんでした (順方向の直列抵抗 RS が動抵抗より大きい)。読みを確かめてください".into());
            }
            // IBV at the test current: there the voltage is BV + RS·IZT
            let bv = z.vz - rs * z.izt;
            let (nbv, model_rise) = (nbvt / VT, |i: f64| nbvt * (i / zz[0][0]).ln() + rs * (i - zz[0][0]));
            let rise = rise_from_readings(&zz);
            for [i, r] in &zz {
                out.push(row("Zz", format!("IZ = {}", amps(*i)), *r, nbvt / i + rs, "Ω"));
            }
            for (j, [i, _]) in zz.iter().enumerate().skip(1) {
                out.push(row("ΔVZ", format!("IZ = {} → {}", amps(zz[0][0]), amps(*i)), rise[j], model_rise(*i), "V"));
            }
            if let Some((r, at)) = &z.zzt_typ {
                let mut x = row("Zzt", format!("IZ = {} ({at})", amps(z.izt)), *r, nbvt / z.izt + rs, "Ω");
                x.compare_only = true;
                out.push(x);
            }
            for [v, i] in &knee {
                out.push(row("VZ", format!("IZ = {} ({})", amps(*i), z.leak_at), *v, z.vz - nbvt * (z.izt / i).ln() - rs * (z.izt - i), "V"));
            }
            for [v, i] in &z.leak {
                // below the knee: the breakdown's exponential tail (RS drops nothing at these currents) and IS
                let mut x = row("IR", format!("VR = {} V ({})", g(*v, 4), z.leak_at), *i, z.izt * ((v - bv) / nbvt).exp() + is, "A");
                x.compare_only = true;
                out.push(x);
            }
            // a single breakdown slope cannot follow a soft knee at a small current and a steep rise at a large one
            for r in out.iter().filter(|r| r.item == "Zz" && r.error_pct().abs() > 25.0) {
                notes.push(format!("Zz が {} で {:+.0}% ずれています。降伏の傾きが 1 つ (NBV) の形では、小さい電流の柔らかい膝と大きい電流の急な立ち上がりを同時には合わせきれないので、電流を増やしたときの電圧の上がり (ΔVZ) に合わせました", r.at, r.error_pct()));
            }
            format!(".model {} D(IS={} N={:.3} RS={} BV={} IBV={} NBV={}", p.common.name, g(is, 4), n, g(rs, 4), g(bv, 4), g(z.izt, 4), g(nbv, 4))
        }
    };
    if !(0.5..=3.0).contains(&n) {
        notes.push(format!("N が {n:.2} になりました。ふつうのダイオードは 1〜2 ほどです。順方向の点の読みを確かめてください"));
    }
    let mut drift = None;
    if let Some(h) = &p.hot {
        let xti = 2.0;
        let eg = fit_eg(is, n, rs, h, xti);
        text += &format!(" EG={} XTI={}", g(eg, 6), g(xti, 6));
        out.extend(h.points.iter().map(|[i, v]| row("VF", format!("{} ({} °C)", amps(*i), g(h.temp, 6)), *v, vf_hot(is, n, rs, h.temp, eg, xti, *i), "V")));
        // mV per °C between 25 °C and the hot curve, at the hot curve's smallest and largest current
        let per = |i: f64| (vf_hot(is, n, rs, 25.0, eg, xti, i) - vf_hot(is, n, rs, h.temp, eg, xti, i)) / (h.temp - 25.0) * 1e3;
        let ends = [h.points.first(), h.points.last()].map(|q| q.map(|[i, _]| per(*i)).unwrap_or(0.0));
        drift = Some((ends[0].min(ends[1]), ends[0].max(ends[1])));
    }
    let cap = &p.capacitance;
    if !cap.points.is_empty() {
        let (cj0, vj, m) = fit_cap(&cap.points, 20);
        text += &format!(" CJO={} VJ={} M={}", g(cj0, 4), g(vj, 6), g(m, 6));
        out.extend(cap.points.iter().map(|[v, c]| row("CJ", format!("VR = {} V", g(*v, 4)), *c, cap_at(cj0, vj, m, *v), "F")));
    }
    if let Some(r) = &p.recovery {
        text += &format!(" TT={}", g(r.trr / (1.0 + r.i_f / r.ir).ln(), 4));
    }
    text += ")";

    let mut limits = vec![
        format!("データシートの代表特性から作った等価モデルです (メーカーのモデルではありません)。出典: {}。データシートとの比べは docs/models/diodes.md。", p.common.source),
        match held {
            None => format!("順方向: {} を読んだ {} 点に、IS・N・RS を当てはめました (部品作成フォームのダイオードと同じ計算)。", p.forward.at, pts.len()),
            Some(m) => format!("順方向: {} を読んだ {} 点に合わせました。図のとおりの傾きでは逆方向の漏れが表の最大を超えるので、IS を {} に止めて N・RS を当てはめています。", p.forward.at, pts.len(), amps(m)),
        },
        if cap.points.is_empty() { format!("接合容量: {}。", cap.at) } else { format!("接合容量: {}。逆電圧で小さくなります。", cap.at) },
        match &p.zener {
            None => format!("降伏: {}。", p.breakdown.note),
            Some(z) => format!(
                "ツェナー電圧: 表の公称 {} V ({}) に合わせ、{} の動抵抗から出した電流による電圧の上がり{}に、降伏の傾き NBV を合わせました (動抵抗は NBV·VT / I + RS)。個体差 (表の min〜max) は入っていません。",
                g(z.vz, 4),
                amps(z.izt),
                z.at,
                if z.leak.iter().any(|[_, i]| *i >= KNEE_LEAK) { format!("と、{} の膝の点", z.leak_at) } else { String::new() }
            ),
        },
    ];
    if let Some(z) = &p.zener {
        limits.push(format!("ツェナー電圧の温度係数: {}。シミュレーションのツェナー電圧は温度で変わりません。", z.tc));
    }
    if let (Some(h), Some((lo, hi))) = (&p.hot, drift) {
        let from = h.at.clone().unwrap_or_else(|| format!("同じ図の {} °C の曲線", g(h.temp, 6)));
        limits.push(format!("温度: {from}に、バンドギャップ EG を当てはめました (XTI = 2)。順方向電圧は、1 °C あたり約 {lo:.1}〜{hi:.1} mV 下がります。"));
    }
    if let Some(r) = &p.recovery {
        let which = if r.note.contains("typ") { "typ の値です。実物には、これより遅いものもあります" } else { "max の値なので、実物はふつう、これより速く戻ります" };
        limits.push(format!("逆回復: {} から、蓄積時間 TT を決めました ({which})。", r.note));
    } else if let Some(s) = &p.no_recovery {
        limits.push(s.clone());
    } else {
        limits.push("逆回復時間は扱いません (データシートに trr が無い。標準の整流用で、数 µs ほど逆向きに流れます。逆回復のレッスンのサンプルは、自分で TT を足しています)。".into());
    }
    limits.push(
        if p.hot.is_some() { "扱わないもの: " } else { "扱わないもの: 温度による順方向電圧の変化はシミュレータの標準の式 (1 °C あたり約 −2 mV)、" }.to_string()
            + &if p.zener.is_some() {
                "降伏の手前の漏れ電流 (降伏の式の裾。データシートの代表値と桁で違うことがあります)、".to_string()
            } else if is > p.breakdown.i {
                format!("逆方向の漏れ電流 (IS の {}A。順方向の曲線に合わせた N が大きいので、表の逆電流の max {}A より大きく出ます)、", crate::passive::eng(is), crate::passive::eng(p.breakdown.i))
            } else {
                "逆方向の漏れ電流 (IS の分だけ。実物は電圧と温度で増えます)、".to_string()
            }
            + "自己発熱。耐圧や定格電流を超えても壊れません。",
    );
    if p.bridge {
        let name = &p.common.name;
        let element = text.replacen(&format!(".model {name} "), ".model DE ", 1);
        text = format!(".subckt {name} ac1 ac2 p n
D1 ac1 p DE
D2 ac2 p DE
D3 n ac1 DE
D4 n ac2 DE
{element}
.ends {name}");
        limits.insert(1, "ブリッジ: 同じダイオード 4 個 (AC1・AC2 から + へ 2 個、- から AC1・AC2 へ 2 個) です。データシートの値は 1 素子あたりなので、整流した電流は 2 個を通り、電圧の落ちは VF の 2 倍になります。4 個の個体差は入っていません。".into());
    }
    limits.push(LAST_WORD.into());
    if is > p.breakdown.i {
        notes.push(format!("IS が {}A になり、表の逆電流の max {}A より大きくなりました。逆向きの漏れ電流が実物より大きく出ます (注記に書きます)", crate::passive::eng(is), crate::passive::eng(p.breakdown.i)));
    }
    // forward voltages 30 mV or more away (a hot curve at a large current: RS does not change with temperature here)
    let hot_at = p.hot.as_ref().map(|h| format!("({} °C)", g(h.temp, 6)));
    for r in out.iter().filter(|r| r.item == "ΔVZ" && (r.model - r.datasheet).abs() >= 0.03) {
        notes.push(format!("ΔVZ (ツェナー電圧の上がり) が {} で {:+.0} mV ずれています。降伏の傾きが 1 つ (NBV) の形では合わせきれません (交流で測った動抵抗を積分した値は、直流の膝の点と食い違うことがあり、両方の間を取りました)", r.at, (r.model - r.datasheet) * 1e3));
    }
    for r in out.iter().filter(|r| r.item == "VZ" && (r.model - r.datasheet).abs() >= 0.03) {
        notes.push(format!("VZ が {} で {:+.0} mV ずれています。膝の直流の点と、動抵抗から出した電圧の上がりの間を取りました", r.at, (r.model - r.datasheet) * 1e3));
    }
    for r in out.iter().filter(|r| r.item == "VF" && (r.model - r.datasheet).abs() >= 0.03) {
        let why = if hot_at.as_ref().is_some_and(|h| r.at.ends_with(h.as_str())) {
            "この形では直列抵抗 RS が温度で変わらないので、高い温度の大きい電流では合わせきれません"
        } else {
            "IS・N・RS の 3 つの形では、この電流まで合わせきれません"
        };
        notes.push(format!("{} が {} で {:+.0} mV ずれています。{why}", r.item, r.at, (r.model - r.datasheet) * 1e3));
    }
    Ok((text, limits, out, notes))
}
