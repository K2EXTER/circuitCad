//! Small-signal noise analysis (thermal + shot noise), SPICE `.noise` style.
//!
//! Every noisy element becomes an uncorrelated current source `S_i` (A^2/Hz) across two nodes.
//! One adjoint solve `A^T y = e_out` per frequency gives the transfer from any such source to the
//! output, so the output noise is `sum |H_i|^2 S_i` without one solve per source.
//!
//! Modelled sources: resistor thermal `4kT/R`; diode shot `2q|Id|` and series-resistance thermal;
//! BJT collector/base shot `2q|Ic|`, `2q|Ib|`; MOSFET channel thermal `4kT max(2/3 gm, gds)`.
//! Flicker (1/f) noise: SPICE `KF·|I|^AF/f` of the diode current, the BJT's base current and the MOSFET's drain current
//! (the level-1 form, without Cox·L²), as `name.fl`; and a part model's resistors named in `* flicker` lines, whose noise is
//! `4kT/R · (1 + fc/f)` (the model's noise rises below the data sheet's corner).
//! Capacitors, inductors and controlled sources are noiseless.

use crate::dc::{bjt_qbc, bjt_qbe};
use crate::ac::{check_sweep, frequencies, solve_complex, AcSettings, C64};
use crate::circuit::Circuit;
use crate::dc::{bjt_eval, compile, exp_safe, floating_warnings, has_ground, mos_eval, v, Ce, Ctx, SimError};
use std::f64::consts::PI;

const K_B: f64 = 1.380649e-23;
const Q_E: f64 = 1.602176634e-19;

#[derive(Clone, Debug)]
pub struct NoiseSettings {
    pub sweep: AcSettings,
    /// Output node name; with `output_ref` the output is the difference of the two.
    pub output: String,
    pub output_ref: Option<String>,
    /// Name of a V or I source to refer the noise to the input (optional).
    pub input: Option<String>,
    /// Temperature in degrees Celsius.
    pub temp_c: f64,
}

#[derive(Clone, Debug)]
pub struct NoiseContribution {
    pub name: String,
    /// Output-referred power spectral density, V^2/Hz.
    pub psd: Vec<f64>,
    /// RMS over the swept band, V.
    pub rms: f64,
}

#[derive(Clone, Debug)]
pub struct NoiseResult {
    pub freq: Vec<f64>,
    /// Total output noise PSD, V^2/Hz.
    pub out_psd: Vec<f64>,
    /// Per-element contributions, largest total first.
    pub contributions: Vec<NoiseContribution>,
    /// |Vout / source| when an input source was given.
    pub gain: Option<Vec<f64>>,
    /// Input-referred PSD (V^2/Hz for a voltage source, A^2/Hz for a current source).
    pub in_psd: Option<Vec<f64>>,
    pub out_rms: f64,
    pub in_rms: Option<f64>,
    /// Peak-to-peak output noise from 0.1 to 10 Hz (6.6 × its RMS, as data sheets give it), when the sweep covers that band.
    pub out_pp_lf: Option<f64>,
    pub warnings: Vec<String>,
}

impl NoiseResult {
    /// Output noise density in V/√Hz.
    pub fn out_density(&self) -> Vec<f64> {
        self.out_psd.iter().map(|p| p.sqrt()).collect()
    }
    pub fn in_density(&self) -> Option<Vec<f64>> {
        self.in_psd.as_ref().map(|v| v.iter().map(|p| p.sqrt()).collect())
    }
    pub fn contribution(&self, name: &str) -> Option<&NoiseContribution> {
        self.contributions.iter().find(|c| c.name == name)
    }
}

/// Data sheets' peak-to-peak noise from its RMS: ±3.3σ, which Gaussian noise stays inside 99.9 % of the time.
pub const PP_PER_RMS: f64 = 6.6;

/// The noise in a band (V or A RMS) from a PSD swept past both ends of it: the sweep cut at `lo` and `hi` (power-law between the
/// points, as `integrate_psd`). `None` when the sweep does not cover the band.
pub fn band_rms(freq: &[f64], psd: &[f64], lo: f64, hi: f64) -> Option<f64> {
    let (first, last) = (*freq.first()?, *freq.last()?);
    if freq.len() < 2 || first > lo * 1.0001 || last < hi * 0.9999 {
        return None;
    }
    let at = |f: f64| -> f64 {
        let k = freq.partition_point(|x| *x < f).clamp(1, freq.len() - 1);
        let (f0, f1, s0, s1) = (freq[k - 1], freq[k], psd[k - 1], psd[k]);
        if s0 > 0.0 && s1 > 0.0 && f0 > 0.0 && f1 > f0 {
            s0 * (s1 / s0).powf((f / f0).ln() / (f1 / f0).ln())
        } else {
            s0
        }
    };
    let mut fs = vec![lo];
    let mut ps = vec![at(lo)];
    for (f, p) in freq.iter().zip(psd) {
        if *f > lo && *f < hi {
            fs.push(*f);
            ps.push(*p);
        }
    }
    fs.push(hi);
    ps.push(at(hi));
    Some(integrate_psd(&fs, &ps).sqrt())
}

/// Integral of a PSD over the sweep, interpolating each segment as a power law in f
/// (exact for flat and 1/f parts, good for roll-offs on a log grid).
pub fn integrate_psd(freq: &[f64], psd: &[f64]) -> f64 {
    let mut total = 0.0;
    for k in 1..freq.len() {
        let (f0, f1, s0, s1) = (freq[k - 1], freq[k], psd[k - 1], psd[k]);
        if f1 <= f0 {
            continue;
        }
        total += if s0 > 0.0 && s1 > 0.0 && f0 > 0.0 {
            let alpha = (s1 / s0).ln() / (f1 / f0).ln();
            if (alpha + 1.0).abs() < 1e-9 {
                s0 * f0 * (f1 / f0).ln()
            } else {
                s0 * f0 / (alpha + 1.0) * ((f1 / f0).powf(alpha + 1.0) - 1.0)
            }
        } else {
            0.5 * (s0 + s1) * (f1 - f0)
        };
    }
    total
}

struct Src {
    name: String,
    /// Noise current flows from `p` to `n`.
    p: usize,
    n: usize,
    /// PSD in A^2/Hz: `s + sf / f`.
    s: f64,
    sf: f64,
}

fn node_index(c: &Circuit, name: &str) -> Result<usize, SimError> {
    let t = name.trim();
    if t == "0" || t.eq_ignore_ascii_case("gnd") {
        return Ok(0);
    }
    c.names.iter().position(|n| n == t).ok_or_else(|| crate::dc::no_such_net(c, t))
}

pub fn noise_analysis(circuit: &Circuit, st: &NoiseSettings) -> Result<NoiseResult, SimError> {
    check_sweep(&st.sweep)?;
    if !(st.temp_c.is_finite() && st.temp_c > -273.15) {
        return Err(SimError::Invalid("温度は絶対零度より高くしてください".into()));
    }
    if !has_ground(circuit) {
        return Err(SimError::NoGround);
    }
    let op_node = node_index(circuit, &st.output)?;
    let on_node = match &st.output_ref {
        Some(n) => node_index(circuit, n)?,
        None => 0,
    };
    if op_node == on_node {
        return Err(SimError::Invalid("出力ノードが GND と同じです".into()));
    }
    let mut warnings = floating_warnings(circuit);
    let cm = compile(circuit);
    let (op, note) = crate::dc::small_signal_op(&cm)?;
    warnings.extend(note);
    let mut vj = op.vj.clone();
    let (jac, _) = cm.assemble(&mut vj, &op.x, &Ctx::dc(crate::options::options().gmin, 1.0));
    let n = cm.n_unknowns;

    // input source: where its unit excitation enters the system
    enum Inp {
        Branch(usize),
        Current(usize, usize),
    }
    let input = match &st.input {
        None => None,
        Some(name) => {
            let found = cm.ce.iter().find_map(|e| match e {
                Ce::V { name: nm, br, .. } if nm == name => Some(Inp::Branch(*br)),
                Ce::I { name: nm, from, to, .. } if nm == name => Some(Inp::Current(*from, *to)),
                _ => None,
            });
            Some(found.ok_or_else(|| SimError::Invalid(format!("入力ソース {name} が見つかりません (V/I 電源の名前を指定)")))?)
        }
    };

    // ---- noise sources
    let kt4 = 4.0 * K_B * (st.temp_c + 273.15);
    let mut srcs: Vec<Src> = vec![];
    for e in &cm.ce {
        match e {
            Ce::R { name, a, b, g } => {
                let fc = circuit.flickers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map_or(0.0, |f| f.1);
                srcs.push(Src { name: name.clone(), p: *a, n: *b, s: kt4 * g, sf: kt4 * g * fc })
            }
            Ce::D { name, a, ai, k, rs, is, nvt, bv, ibv, nbvt, slot, dm, .. } => {
                let lim = op.vj[*slot];
                let mut id = is * (exp_safe(lim / nvt) - 1.0) + crate::dc::diode_recomb(dm, lim).0;
                if bv.is_finite() {
                    id -= ibv * exp_safe(-(lim + bv) / nbvt);
                }
                srcs.push(Src { name: name.clone(), p: *ai, n: *k, s: 2.0 * Q_E * id.abs(), sf: 0.0 });
                if dm.kf > 0.0 {
                    srcs.push(Src { name: format!("{name}.fl"), p: *ai, n: *k, s: 0.0, sf: dm.kf * id.abs().powf(dm.af) });
                }
                if *rs > 0.0 {
                    srcs.push(Src { name: format!("{name}.rs"), p: *a, n: *ai, s: kt4 / rs, sf: 0.0 });
                }
            }
            Ce::Q { name, c, b, bi, e, ci, ei, m, slot, .. } => {
                let q = bjt_eval(m, op.vj[*slot], op.vj[*slot + 1]);
                srcs.push(Src { name: format!("{name}.ic"), p: *ci, n: *ei, s: 2.0 * Q_E * q.ic.abs(), sf: 0.0 });
                srcs.push(Src { name: format!("{name}.ib"), p: *bi, n: *ei, s: 2.0 * Q_E * q.ib.abs(), sf: 0.0 });
                if m.kf > 0.0 {
                    srcs.push(Src { name: format!("{name}.fl"), p: *bi, n: *ei, s: 0.0, sf: m.kf * q.ib.abs().powf(m.af) });
                }
                if m.rb > 0.0 {
                    srcs.push(Src { name: format!("{name}.rb"), p: *b, n: *bi, s: kt4 / m.rb, sf: 0.0 });
                }
                if m.rc > 0.0 {
                    srcs.push(Src { name: format!("{name}.rc"), p: *c, n: *ci, s: kt4 / m.rc, sf: 0.0 });
                }
                if m.re > 0.0 {
                    srcs.push(Src { name: format!("{name}.re"), p: *e, n: *ei, s: kt4 / m.re, sf: 0.0 });
                }
            }
            Ce::M { name, d, g, s, m } => {
                let pol = if m.pmos { -1.0 } else { 1.0 };
                let (vgs, vds) = (v(&op.x, *g) - v(&op.x, *s), v(&op.x, *d) - v(&op.x, *s));
                let (id, gm, gds) = mos_eval(m, pol * vgs, pol * vds);
                let g_n = (2.0 / 3.0 * gm.abs()).max(gds.abs());
                srcs.push(Src { name: name.clone(), p: *d, n: *s, s: kt4 * g_n, sf: 0.0 });
                if m.kf > 0.0 {
                    srcs.push(Src { name: format!("{name}.fl"), p: *d, n: *s, s: 0.0, sf: m.kf * id.abs().powf(m.af) });
                }
            }
            Ce::S { name, a, b, cp, cn, m } => {
                let g = m.eval(v(&op.x, *cp) - v(&op.x, *cn)).0;
                srcs.push(Src { name: name.clone(), p: *a, n: *b, s: kt4 * g, sf: 0.0 });
            }
            Ce::C { .. } | Ce::Cq { .. } | Ce::L { .. } | Ce::K { .. } | Ce::Seq { .. } | Ce::Cell { .. } | Ce::V { .. } | Ce::I { .. } | Ce::E { .. } | Ce::G { .. } | Ce::B { .. } => {}
        }
    }

    // ---- sweep
    let freqs = frequencies(&st.sweep);
    let mut contributions: Vec<NoiseContribution> = srcs.iter().map(|s| NoiseContribution { name: s.name.clone(), psd: Vec::with_capacity(freqs.len()), rms: 0.0 }).collect();
    let jd = jac.dense();
    let mut out_psd = Vec::with_capacity(freqs.len());
    let mut gain: Vec<f64> = vec![];
    for &f in &freqs {
        let w = 2.0 * PI * f;
        // A^T for the adjoint system
        let mut a = vec![C64::ZERO; n * n];
        for r in 0..n {
            for c in 0..n {
                a[c * n + r] = C64::new(jd[r * n + c], 0.0);
            }
        }
        // transposed stamp: A^T[col][row]
        let add = |a: &mut Vec<C64>, r: usize, c: usize, val: C64| {
            if r != 0 && c != 0 {
                a[(c - 1) * n + (r - 1)] = a[(c - 1) * n + (r - 1)] + val;
            }
        };
        for e in &cm.ce {
            match e {
                Ce::C { a: na, b: nb, c, .. } => {
                    let y = C64::new(0.0, w * c);
                    add(&mut a, *na, *na, y);
                    add(&mut a, *nb, *nb, y);
                    add(&mut a, *na, *nb, -y);
                    add(&mut a, *nb, *na, -y);
                }
                Ce::L { l, br, .. } => {
                    a[*br * n + *br] = a[*br * n + *br] - C64::new(0.0, w * l);
                }
                Ce::K { br1, br2, m: mutual, .. } => {
                    a[*br1 * n + *br2] = a[*br1 * n + *br2] - C64::new(0.0, w * mutual);
                    a[*br2 * n + *br1] = a[*br2 * n + *br1] - C64::new(0.0, w * mutual);
                }
                Ce::D { ai, k, nvt, dm, slot, cap: Some(_), .. } => {
                    let y = C64::new(0.0, w * crate::dc::diode_q(dm, *nvt, op.vj[*slot]).1);
                    add(&mut a, *ai, *ai, y);
                    add(&mut a, *k, *k, y);
                    add(&mut a, *ai, *k, -y);
                    add(&mut a, *k, *ai, -y);
                }
                Ce::Q { bi, ci, ei, m, slot, cap: Some(_), .. } => {
                    let (cbe, cbc) = (bjt_qbe(m, op.vj[*slot], op.vj[*slot + 1]).1, bjt_qbc(m, op.vj[*slot + 1]).1);
                    for (n1, n2, cc) in [(*bi, *ei, cbe), (*bi, *ci, cbc)] {
                        let y = C64::new(0.0, w * cc);
                        add(&mut a, n1, n1, y);
                        add(&mut a, n2, n2, y);
                        add(&mut a, n1, n2, -y);
                        add(&mut a, n2, n1, -y);
                    }
                }
                _ => {}
            }
        }
        let mut y = vec![C64::ZERO; n];
        if op_node != 0 {
            y[op_node - 1] = C64::new(1.0, 0.0);
        }
        if on_node != 0 {
            y[on_node - 1] = y[on_node - 1] - C64::new(1.0, 0.0);
        }
        if solve_complex(n, &mut a, &mut y).is_none() {
            return Err(SimError::Invalid(format!("周波数 {f:.4e} Hz で方程式が解けません")));
        }
        let yn = |node: usize| if node == 0 { C64::ZERO } else { y[node - 1] };
        let mut total = 0.0;
        for (s, c) in srcs.iter().zip(contributions.iter_mut()) {
            // current p -> n through the source: b[p] -= i, b[n] += i
            let h = yn(s.n) - yn(s.p);
            let p = h.abs().powi(2) * (s.s + s.sf / f);
            c.psd.push(p);
            total += p;
        }
        out_psd.push(total);
        if let Some(inp) = &input {
            let h = match inp {
                Inp::Branch(br) => y[*br],
                Inp::Current(from, to) => yn(*to) - yn(*from),
            };
            gain.push(h.abs());
        }
    }

    for c in contributions.iter_mut() {
        c.rms = integrate_psd(&freqs, &c.psd).sqrt();
    }
    contributions.sort_by(|a, b| b.rms.total_cmp(&a.rms));
    let out_rms = integrate_psd(&freqs, &out_psd).sqrt();
    let (gain, in_psd, in_rms) = if input.is_some() {
        let ip: Vec<f64> = out_psd.iter().zip(&gain).map(|(p, g)| if *g > 0.0 { p / (g * g) } else { f64::INFINITY }).collect();
        let r = integrate_psd(&freqs, &ip).sqrt();
        (Some(gain), Some(ip), Some(r))
    } else {
        (None, None, None)
    };
    let out_pp_lf = band_rms(&freqs, &out_psd, 0.1, 10.0).map(|r| r * PP_PER_RMS);
    Ok(NoiseResult { freq: freqs, out_psd, contributions, gain, in_psd, out_rms, in_rms, out_pp_lf, warnings })
}

/// Name of the element a noise source belongs to ("Q1.ic" -> "Q1").
pub fn source_element(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoiseKind {
    Thermal,
    Shot,
    /// 1/f: grows towards low frequencies.
    Flicker,
}

/// What a noise source is, in words a beginner can use.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceInfo {
    pub kind: NoiseKind,
    pub title: &'static str,
    /// Where the noise comes from and the formula.
    pub why: &'static str,
    /// What to change to reduce it.
    pub remedy: &'static str,
}

/// Explain a contribution name as produced by `noise_analysis` ("R1", "Q1.ic", "D1.rs", ...).
pub fn describe_source(name: &str) -> SourceInfo {
    let last = name.rsplit('.').next().unwrap_or(name);
    let suffix = if name.contains('.') { last.to_ascii_lowercase() } else { String::new() };
    match suffix.as_str() {
        "fl" => {
            return SourceInfo {
                kind: NoiseKind::Flicker,
                title: "1/f 雑音 (ゆらぎの雑音)",
                why: "半導体の中の欠陥に電子が出入りして、電流がゆっくり揺らぎます。周波数が低いほど大きく (密度は 1/√f)、数 Hz〜1 kHz で白色雑音を上回ります。大きさはモデルの KF・AF (KF·I^AF/f)。",
                remedy: "電流を小さくするか、1/f 雑音の小さい品種 (データシートの 1/f の角の周波数が低いもの・0.1〜10 Hz の雑音が小さいもの) を選びます。チョッパ安定化のオペアンプは 1/f 雑音がほとんどありません。",
            }
        }
        // a part model's own noise (its data sheet's density on a 1 k resistor's noise, scaled: `Rnz`, `Rnzi`, `Rnz1`)
        s if name.contains('.') && s.starts_with("rnz") => {
            return SourceInfo {
                kind: NoiseKind::Thermal,
                title: "部品のモデルの雑音",
                why: "IC の中の雑音を、データシートの雑音の密度 (nV/√Hz) どおりにモデルに入れたものです。データシートに 0.1〜10 Hz の雑音があるモデルは、低い周波数で 1/f に上がります。",
                remedy: "雑音の小さい品種を選びます。LDO・電圧基準なら、雑音を下げるピン (NR・SET) のコンデンサを大きくすると減る品種が多くあります。",
            }
        }
        "ic" => {
            return SourceInfo {
                kind: NoiseKind::Shot,
                title: "コレクタ電流のショット雑音",
                why: "電流は電子の粒の流れなので、粒が不規則に届くぶんだけ揺らぎます。大きさは 2q·Ic (q: 電子の電荷)。",
                remedy: "コレクタ電流を小さくすると減ります。ただし電流を減らすと利得も下がるので、バランスを見ます。",
            }
        }
        "ib" => {
            return SourceInfo {
                kind: NoiseKind::Shot,
                title: "ベース電流のショット雑音",
                why: "ベースに流れ込む電流の粒状性による揺らぎ。大きさは 2q·Ib。ベース側の抵抗が大きいと、この電流雑音が電圧に変わって目立ちます。",
                remedy: "ベースを駆動する抵抗を小さくするか、hFE の大きいトランジスタを使うと減ります。",
            }
        }
        "rb" => {
            return SourceInfo {
                kind: NoiseKind::Thermal,
                title: "ベース抵抗の熱雑音",
                why: "トランジスタ内部のベース抵抗 rb の熱雑音 (4kT·rb)。信号源の抵抗が小さい低雑音アンプで効いてきます。",
                remedy: "rb の小さい品種を選びます。信号源抵抗が大きい回路では、ほとんど影響しません。",
            }
        }
        "rs" => {
            return SourceInfo {
                kind: NoiseKind::Thermal,
                title: "ダイオードの直列抵抗の熱雑音",
                why: "ダイオード内部の直列抵抗 rs の熱雑音 (4kT·rs)。",
                remedy: "rs の小さいダイオードを選びます。",
            }
        }
        _ => {}
    }
    match last.chars().next().map(|c| c.to_ascii_uppercase()) {
        Some('R') => SourceInfo {
            kind: NoiseKind::Thermal,
            title: "抵抗の熱雑音 (ジョンソン雑音)",
            why: "抵抗の中の電子は熱で絶えず動き回り、電圧が揺らぎます。電流が流れていなくても出ます。電圧の密度は √(4kT·R) で、周波数によらず一定 (白色雑音)。",
            remedy: "抵抗値を小さくすると減ります (4倍の抵抗値で雑音は2倍)。温度を下げても減ります。",
        },
        Some('D') => SourceInfo {
            kind: NoiseKind::Shot,
            title: "ダイオードのショット雑音",
            why: "接合を通る電流の粒状性による揺らぎ。大きさは 2q·Id で、電流が大きいほど増えます。",
            remedy: "順方向電流を小さくすると減ります。",
        },
        Some('S') => SourceInfo {
            kind: NoiseKind::Thermal,
            title: "スイッチの抵抗の熱雑音",
            why: "オン抵抗(オフのときは大きな抵抗)の熱雑音。導通しているスイッチは抵抗と同じく 4kT·R の雑音を出します。",
            remedy: "オン抵抗を小さくすると減ります。",
        },
        Some('M') => SourceInfo {
            kind: NoiseKind::Thermal,
            title: "MOSFET チャネルの熱雑音",
            why: "チャネルを流れる電子の熱運動による揺らぎ。飽和領域では 4kT·(2/3)·gm、線形領域では 4kT·gds。",
            remedy: "gm を小さくすれば雑音は減りますが、利得も下がります。",
        },
        _ => SourceInfo { kind: NoiseKind::Thermal, title: "雑音源", why: "この素子のノイズ源です。", remedy: "" },
    }
}

impl NoiseResult {
    /// Largest contributor and its share of the total output noise power (0..1).
    pub fn dominant(&self) -> Option<(&NoiseContribution, f64)> {
        let total: f64 = self.contributions.iter().map(|c| c.rms * c.rms).sum();
        let top = self.contributions.first()?;
        (total > 0.0).then(|| (top, top.rms * top.rms / total))
    }

    /// Share (0..1) of the total output noise power that comes from `name`.
    pub fn share(&self, name: &str) -> f64 {
        let total: f64 = self.contributions.iter().map(|c| c.rms * c.rms).sum();
        match self.contribution(name) {
            Some(c) if total > 0.0 => c.rms * c.rms / total,
            _ => 0.0,
        }
    }
}
