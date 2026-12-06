//! Darlington pair (TIP120, TIP125): the bundled `.subckt` with the driver `Q1`, the output `Q2`, the resistors `R1`
//! (base to the inner node) and `R2` (inner node to emitter) and the diode across collector and emitter. Data sheets give
//! the pair as one part (its hFE, its "ON" voltages), so the pair is solved as a circuit for each reading: four junction
//! voltages from Kirchhoff's current law at the inner node and the given collector current (and VCE, or the forced
//! IC/IB). One Gummel-Poon model is fitted for the output transistor; the driver is the same, `area` times smaller.
//!
//! A driver array (ULN2003A) is read the way its data sheet gives it: an input resistor `rb` in front of the pair, the
//! saturation voltage at fixed input currents (`sat_ib`), the input current against the input voltage with the output
//! open (`input`), no hFE curve; `array` writes the channels with their clamp diodes to COM into one `.subckt` (without `clamp`: separate
//! Darlington chips in one package sharing the emitter, MP4104).

use super::bjt::{P, ev};
use super::num::{g, nelder_mead, ohms};
use super::{LAST_WORD, Out, Row, amps, cap_at, fit_cap, row};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct DarlingtonSpec {
    #[serde(flatten)]
    pub common: super::Common,
    #[serde(default)]
    pub pnp: bool,
    /// The built-in resistors (ohm): base to the inner node, inner node to emitter (the data sheet's schematic).
    pub r1: f64,
    pub r2: f64,
    /// How much larger the output transistor is than the driver (not in data sheets: an assumption, said in the limits).
    pub area: f64,
    /// Where the readings come from, for the limits text: the hFE figure, the "ON" voltages figure, the capacitances.
    pub figs: super::bjt::Figs,
    /// (IC A, hFE of the pair) at `hfe_vce`.
    #[serde(default)]
    pub hfe: Vec<[f64; 2]>,
    #[serde(default)]
    pub hfe_vce: f64,
    /// (IC A, VBE of the pair V) at `on_vce`.
    #[serde(default)]
    pub vbe_on: Vec<[f64; 2]>,
    #[serde(default)]
    pub on_vce: f64,
    /// (IC A, V) at IC/IB = `sat_ratio`.
    #[serde(default)]
    pub vbe_sat: Vec<[f64; 2]>,
    #[serde(default)]
    pub vce_sat: Vec<[f64; 2]>,
    #[serde(default)]
    pub sat_ratio: f64,
    /// A resistor in series with the base terminal (ohm; the ULN2003A's 2.7 kΩ): in the model and in `input`.
    #[serde(default)]
    pub rb: Option<f64>,
    /// (IC A, input current A, VCE(sat) V): the saturation voltage with the input current held (a driver array's curves
    /// for II = 250 / 350 / 500 µA), instead of a fixed IC/IB.
    #[serde(default)]
    pub sat_ib: Vec<[f64; 3]>,
    /// (input voltage V, input current A) with the collector open (the ULN2003A's Figure 5-6, test circuit 6-4).
    #[serde(default)]
    pub input: Vec<[f64; 2]>,
    /// A driver array: the number of channels and the clamp diodes from each output to COM.
    #[serde(default)]
    pub array: Option<Array>,
    /// (reverse voltage V, F) of the pair: input (emitter-base) and output (collector-base).
    #[serde(default)]
    pub cib: Vec<[f64; 2]>,
    #[serde(default)]
    pub cob: Vec<[f64; 2]>,
    /// The pair's fT (Hz) and where it comes from ("|hfe| の min 4 (1 MHz) から").
    #[serde(default)]
    pub ft: Option<(f64, String)>,
    /// VAF (V) and why (no output characteristics in the data sheet).
    pub vaf: (f64, String),
    /// The diode across collector and emitter: `.model` parameters and where they come from.
    pub diode: (String, String),
}

#[derive(Clone, Debug, Deserialize)]
pub struct Array {
    pub channels: usize,
    /// The clamp diode's `.model` parameters and where they come from. None: separate chips in one package (MP4104),
    /// no clamp, no COM pin and no substrate diode at the inputs; only the pair's own collector-emitter diode.
    #[serde(default)]
    pub clamp: Option<(String, String)>,
    /// The table's typical clamp forward voltage: (IF A, VF V), compared only.
    #[serde(default)]
    pub clamp_vf: Option<[f64; 2]>,
    /// Pins of the common emitter (MP4104: 1 and 10). From the second on each is a port `e_2`, `e_3` … tied to `e`
    /// by 1 mΩ inside, so either pin may be the one wired. 0 or 1: one `e`.
    #[serde(default)]
    pub e_pins: usize,
}

/// The pair's largest gain read: the hFE curve's top, or for a driver array the largest IC / II of its saturation points
/// (the curves leave saturation about there). Bounds BF and starts the fit.
fn top_gain(d: &DarlingtonSpec) -> f64 {
    let h = d.hfe.iter().map(|r| r[1]).fold(0.0, f64::max);
    let s = d.sat_ib.iter().map(|r| r[0] / r[1]).fold(0.0, f64::max);
    h.max(s)
}

/// The largest collector current read (bounds IKF).
fn top_current(d: &DarlingtonSpec) -> f64 {
    d.hfe.iter().map(|r| r[0]).chain(d.sat_ib.iter().map(|r| r[0])).fold(0.0, f64::max)
}

/// The pair's state from the four intrinsic junction voltages [vbe1, vbc1, vbe2, vbc2]: (total IC, base current from
/// outside, base terminal voltage, collector voltage seen through Q2, collector voltage seen through Q1, the current
/// left over at the inner node, relative).
struct State {
    ic: f64,
    ib: f64,
    vb: f64,
    vc2: f64,
    vc1: f64,
    kcl: f64,
}

fn state(q1: &P, q2: &P, r1: f64, r2: f64, x: &[f64; 4]) -> State {
    let (ic2, ib2) = ev(q2, x[2], x[3]);
    let ie2 = ic2 + ib2;
    let vn1 = x[2] + ib2 * q2.rb + ie2 * q2.re;
    let vc2 = (x[2] - x[3]) + ic2 * q2.rc + ie2 * q2.re;
    let (ic1, ib1) = ev(q1, x[0], x[1]);
    let ie1 = ic1 + ib1;
    let vb = vn1 + x[0] + ib1 * q1.rb + ie1 * q1.re;
    let vc1 = vn1 + (x[0] - x[1]) + ic1 * q1.rc + ie1 * q1.re;
    let kcl = (ie1 - ib2 - vn1 / r2) / (ie1.abs() + ib2.abs() + 1e-12);
    State { ic: ic1 + ic2, ib: ib1 + (vb - vn1) / r1, vb, vc2, vc1, kcl }
}

/// Damped Newton on four unknowns (steps at most 50 mV), from a few starting points.
fn solve(f: &impl Fn(&[f64; 4]) -> [f64; 4], starts: &[[f64; 4]]) -> Option<[f64; 4]> {
    for s in starts {
        let mut x = *s;
        for _ in 0..300 {
            let r = f(&x);
            if r.iter().all(|v| v.abs() < 1e-10) {
                return Some(x);
            }
            let h = 1e-7;
            let mut a = [[0.0; 5]; 4];
            for k in 0..4 {
                let mut xp = x;
                xp[k] += h;
                let rp = f(&xp);
                for i in 0..4 {
                    a[i][k] = (rp[i] - r[i]) / h;
                }
            }
            for i in 0..4 {
                a[i][4] = -r[i];
            }
            // Gauss elimination
            let mut ok = true;
            for c in 0..4 {
                let Some(piv) = (c..4).max_by(|&p, &q| a[p][c].abs().total_cmp(&a[q][c].abs())) else { ok = false; break };
                if !(a[piv][c].abs() > 1e-300) {
                    ok = false;
                    break;
                }
                a.swap(c, piv);
                let row = a[c];
                for (i, ri) in a.iter_mut().enumerate() {
                    if i != c {
                        let m = ri[c] / row[c];
                        for k in c..5 {
                            ri[k] -= m * row[k];
                        }
                    }
                }
            }
            if !ok {
                break;
            }
            let mut d: [f64; 4] = std::array::from_fn(|i| a[i][4] / a[i][i]);
            let big = d.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            if !big.is_finite() {
                break;
            }
            if big > 0.05 {
                d = d.map(|v| v * 0.05 / big);
            }
            for i in 0..4 {
                x[i] += d[i];
            }
        }
        if f(&x).iter().all(|v| v.abs() < 1e-8) {
            return Some(x);
        }
    }
    None
}

/// (VBE, hFE) of the pair at collector current `ic` and `vce`.
fn on(q1: &P, q2: &P, r1: f64, r2: f64, ic: f64, vce: f64) -> Option<(f64, f64)> {
    let f = |x: &[f64; 4]| {
        let s = state(q1, q2, r1, r2, x);
        [(s.ic - ic) / ic, s.vc2 - vce, s.vc1 - vce, s.kcl]
    };
    let starts = [[0.6, 0.6 + 0.7 - vce, 0.7, 0.7 - vce], [0.5, 0.5 + 0.6 - vce, 0.6, 0.6 - vce], [0.7, 0.7 + 0.8 - vce, 0.8, 0.8 - vce]];
    let x = solve(&f, &starts)?;
    let s = state(q1, q2, r1, r2, &x);
    Some((s.vb, s.ic / s.ib))
}

/// (VBE(sat), VCE(sat)) of the pair at `ic` with IC/IB = `ratio`.
fn sat(q1: &P, q2: &P, r1: f64, r2: f64, ic: f64, ratio: f64) -> Option<(f64, f64)> {
    sat_at(q1, q2, r1, r2, ic, ic / ratio)
}

/// The junction voltages each driver-array point was last solved at, per search: the next cost (a nearby model) starts its
/// Newton steps there (a few steps instead of a hundred from the fixed guesses; the ULN2003A's fit 24 s -> a few seconds).
type Warm = std::cell::RefCell<Vec<Option<[f64; 4]>>>;

/// Solve from `hint` first (the point's last solution, when there is one), then from the fixed guesses.
fn solve_from(f: &impl Fn(&[f64; 4]) -> [f64; 4], hint: Option<[f64; 4]>, starts: &[[f64; 4]]) -> Option<[f64; 4]> {
    hint.and_then(|h| solve(f, &[h])).or_else(|| solve(f, starts))
}

/// The base terminal's voltage with `ib` flowing in and the collector open (both transistors saturated, no IC), and the
/// junction voltages it was solved at.
fn open_input(q1: &P, q2: &P, r1: f64, r2: f64, ib: f64, hint: Option<[f64; 4]>) -> Option<(f64, [f64; 4])> {
    let f = |x: &[f64; 4]| {
        let s = state(q1, q2, r1, r2, x);
        [s.ic / ib, (s.ib - ib) / ib, s.vc1 - s.vc2, s.kcl]
    };
    let starts = [[0.6, 0.55, 0.65, 0.6], [0.5, 0.45, 0.55, 0.5], [0.7, 0.65, 0.75, 0.7], [0.4, 0.3, 0.45, 0.4]];
    let x = solve_from(&f, hint, &starts)?;
    Some((state(q1, q2, r1, r2, &x).vb, x))
}

/// (VBE(sat), VCE(sat)) of the pair at `ic` with `ib` flowing into its base.
fn sat_at(q1: &P, q2: &P, r1: f64, r2: f64, ic: f64, ib: f64) -> Option<(f64, f64)> {
    sat_from(q1, q2, r1, r2, ic, ib, None).map(|o| o.0)
}

/// `sat_at` from a hint, with the junction voltages it was solved at.
fn sat_from(q1: &P, q2: &P, r1: f64, r2: f64, ic: f64, ib: f64, hint: Option<[f64; 4]>) -> Option<((f64, f64), [f64; 4])> {
    let f = |x: &[f64; 4]| {
        let s = state(q1, q2, r1, r2, x);
        [(s.ic - ic) / ic, (s.ib - ib) / ib, s.vc1 - s.vc2, s.kcl]
    };
    let starts = [[0.65, 0.5, 0.75, 0.0], [0.7, 0.6, 0.8, -0.2], [0.6, 0.55, 0.7, 0.1], [0.75, 0.7, 0.85, 0.2]];
    let x = solve_from(&f, hint, &starts)?;
    let s = state(q1, q2, r1, r2, &x);
    Some(((s.vb, s.vc2), x))
}

/// x = log10 of IS, BF, ISE; NE; log10 of IKF, RB, RE, BR, RC: the output transistor; the driver is `area` times smaller.
fn pair(x: &[f64], d: &DarlingtonSpec) -> (P, P) {
    let e = |v: f64| 10f64.powf(v);
    let q2 = P { is: e(x[0]), bf: e(x[1]), ise: e(x[2]), ne: x[3], ikf: e(x[4]), rb: e(x[5]), re: e(x[6]), br: e(x[7]), rc: e(x[8]), vaf: d.vaf.0, nf: 1.0 };
    let a = d.area;
    let q1 = P { is: q2.is / a, ise: q2.ise / a, ikf: q2.ikf / a, rb: q2.rb * a, re: q2.re * a, rc: q2.rc * a, ..q2 };
    (q1, q2)
}

fn cost(x: &[f64], d: &DarlingtonSpec, warm: Option<&Warm>) -> f64 {
    let (q1, q2) = pair(x, d);
    // BF within 20 times the square root of the pair's top gain (each transistor gives about that root)
    // the knee current within a hundred times the largest current read (see `bjt::cost`)
    let (top, imax) = (top_gain(d), top_current(d));
    if !((1.2..=3.0).contains(&q2.ne) && (0.5..=50.0).contains(&q2.br) && q2.bf <= 20.0 * top.sqrt() && q2.ikf <= 100.0 * imax) {
        return 1e6;
    }
    let mut e = 0.0;
    for [ic, h] in &d.hfe {
        let Some((_, m)) = on(&q1, &q2, d.r1, d.r2, *ic, d.hfe_vce) else { return 1e6 };
        e += 16.0 * (m / h).ln().powi(2);
    }
    for [ic, v] in &d.vbe_on {
        let Some((m, _)) = on(&q1, &q2, d.r1, d.r2, *ic, d.on_vce) else { return 1e6 };
        e += ((m - v) / 0.02).powi(2);
    }
    // VBE(sat) and VCE(sat) are mostly read at the same currents: each solved once
    let sat = super::once_each(|ic| sat(&q1, &q2, d.r1, d.r2, ic, d.sat_ratio));
    for [ic, v] in &d.vbe_sat {
        let Some((m, _)) = sat(*ic) else { return 1e6 };
        e += ((m - v) / 0.03).powi(2);
    }
    for [ic, v] in &d.vce_sat {
        let Some((_, m)) = sat(*ic) else { return 1e6 };
        e += ((m - v) / 0.04).powi(2);
    }
    // the driver array's points: each from its last solution (`Warm`), which is then kept for the next cost
    let n = d.sat_ib.len();
    let hint = |k: usize| warm.and_then(|w| w.borrow().get(k).copied().flatten());
    let keep = |k: usize, x: [f64; 4]| {
        if let Some(w) = warm {
            let mut w = w.borrow_mut();
            if w.len() < n + d.input.len() {
                w.resize(n + d.input.len(), None);
            }
            w[k] = Some(x);
        }
    };
    for (k, [ic, ib, v]) in d.sat_ib.iter().enumerate() {
        let Some(((_, m), at)) = sat_from(&q1, &q2, d.r1, d.r2, *ic, *ib, hint(k)) else { return 1e6 };
        keep(k, at);
        e += ((m - v) / 0.04).powi(2);
    }
    for (k, [vi, ii]) in d.input.iter().enumerate() {
        let Some((vb, at)) = open_input(&q1, &q2, d.r1, d.r2, *ii, hint(n + k)) else { return 1e6 };
        keep(n + k, at);
        e += ((vb + ii * d.rb.unwrap_or(0.0) - vi) / 0.03).powi(2);
    }
    if e.is_finite() { e } else { 1e6 }
}

/// The fit's objective for a pair as written (its output transistor's card `QP`): how far it is from the readings, as the fit measures it.
pub(super) fn objective(d: &DarlingtonSpec, text: &str) -> Option<f64> {
    let m = super::card_params(text, Some("QP"))?;
    let l = |k: &str| m.get(k).map(|v| v.log10());
    let mut x = [l("IS")?, l("BF")?, l("ISE")?, *m.get("NE")?, l("IKF")?, l("RB")?, l("RE")?, l("BR")?, l("RC")?];
    // back onto the edges of the fit's ranges (see `bjt::objective`)
    let (top, imax) = (top_gain(d), top_current(d));
    x[1] = x[1].min((20.0 * top.sqrt() * (1.0 - 1e-9)).log10());
    x[3] = x[3].clamp(1.2, 3.0);
    x[4] = x[4].min((100.0 * imax * (1.0 - 1e-9)).log10());
    x[7] = x[7].clamp((0.5f64 * (1.0 + 1e-9)).log10(), (50.0f64 * (1.0 - 1e-9)).log10());
    Some(cost(&x, d, None))
}

pub fn fit(d: &DarlingtonSpec) -> Result<Out, String> {
    let classic = d.hfe.len() >= 3 && d.vbe_on.len() >= 2 && d.vbe_sat.len() >= 2 && d.vce_sat.len() >= 2;
    let driver = d.sat_ib.len() >= 3 && d.input.len() >= 2;
    if !(classic || driver) {
        return Err("点が足りません。hFE は 3 点以上、VBE・VBE(sat)・VCE(sat) は 2 点以上読んでください (ドライバ IC は、入力電流を決めた VCE(sat) の点 sat_ib を 3 点以上と、入力の電圧と電流 input を 2 点以上)".into());
    }
    if d.sat_ib.iter().any(|[ic, ib, v]| !(*ic > 0.0 && *ib > 0.0 && *v > 0.0)) || d.input.iter().any(|[v, i]| !(*v > 0.0 && *i > 0.0)) {
        return Err("sat_ib は [IC A, 入力電流 A, VCE V]、input は [入力電圧 V, 入力電流 A] を 0 より大きい数で書いてください".into());
    }
    if let Some(a) = &d.array
        && (!(1..=16).contains(&a.channels) || a.e_pins > 4)
    {
        return Err("array の channels (回路の数) は 1〜16、e_pins (エミッタのピンの数) は 4 までにしてください".into());
    }
    if !(d.r1 > 0.0 && d.r2 > 0.0 && d.area >= 1.0) {
        return Err("内蔵の抵抗 r1・r2 (Ω) と、大きさの比 area (1 以上) を入れてください".into());
    }
    let l = f64::log10;
    // hFE of the pair is about the product of the two: each about its square root
    let top = top_gain(d).sqrt();
    let starts = [
        [l(1e-12), l(1.5 * top), l(1e-12), 1.5, l(3.0), 0.0, l(0.05), l(5.0), l(0.1)],
        [l(5e-12), l(2.0 * top), l(1e-11), 1.8, l(1.0), 0.5, l(0.1), l(10.0), l(0.2)],
        [l(1e-13), l(top), l(1e-13), 1.3, l(5.0), -0.5, l(0.02), l(3.0), l(0.05)],
    ];
    let (x, c) = super::best_of(&starts, |x0| {
        let warm = Warm::default();
        let mut f = |x: &[f64]| cost(x, d, Some(&warm));
        let (x, _) = nelder_mead(&mut f, x0, 6000, 6000, 1e-6, 1e-8);
        nelder_mead(&mut f, &x, 6000, 6000, 1e-7, 1e-9)
    });
    if c >= 1e6 {
        return Err("当てはめが収まりませんでした。点の読み (電流 A、電圧 V) を確かめてください".into());
    }
    let (q1, q2) = pair(&x, d);
    let kind = if d.pnp { "PNP" } else { "NPN" };
    let caps = |a: f64| {
        if d.cib.len() < 2 || d.cob.len() < 2 {
            return String::new();
        }
        let (cje, vje, mje) = fit_cap(&d.cib, 10);
        let (cjc, vjc, mjc) = fit_cap(&d.cob, 10);
        format!(" CJE={} VJE={} MJE={} CJC={} VJC={} MJC={}", g(cje / a, 4), g(vje, 6), g(mje, 6), g(cjc / a, 4), g(vjc, 6), g(mjc, 6))
    };
    let tf = d.ft.as_ref().map(|(f, _)| format!(" TF={}", g(1.0 / (2.0 * std::f64::consts::PI * f), 4))).unwrap_or_default();
    let card = |name: &str, p: &P, a: f64| {
        format!(
            ".model {name} {kind}(IS={} BF={} VAF={} IKF={} ISE={} NE={:.3} BR={} RB={} RE={} RC={}{}{tf})",
            g(p.is, 4),
            g(p.bf, 4),
            g(p.vaf, 4),
            g(p.ikf, 4),
            g(p.ise, 4),
            p.ne,
            g(p.br, 4),
            ohms(p.rb),
            ohms(p.re),
            ohms(p.rc),
            caps(a)
        )
    };
    let name = &d.common.name;
    let diode = if d.pnp { "Dd c e DD" } else { "Dd e c DD" };
    let text = if let Some(a) = &d.array {
        // each channel k: input ik -> RB -> bk, the pair to ok and e, the parasitic diode e -> ok, the clamp ok -> com,
        // the input's substrate diode e -> ik (the data sheet's block diagram)
        let ins: Vec<String> = (1..=a.channels).map(|k| format!("i{k}")).collect();
        let outs: Vec<String> = (1..=a.channels).map(|k| format!("o{k}")).collect();
        let com = if a.clamp.is_some() { " com" } else { "" };
        let more_e: Vec<String> = (2..=a.e_pins).map(|k| format!("e_{k}")).collect();
        let more = more_e.iter().map(|e| format!(" {e}")).collect::<String>();
        let mut lines = vec![format!(".subckt {name} {} {} e{more}{com}", ins.join(" "), outs.join(" "))];
        lines.extend(more_e.iter().map(|e| format!("R{e} e {e} 1m")));
        for k in 1..=a.channels {
            let b = if d.rb.is_some() { format!("b{k}") } else { format!("i{k}") };
            if let Some(rb) = d.rb {
                lines.push(format!("RB{k} i{k} b{k} {}", g(rb, 4)));
            }
            lines.extend([
                format!("QA{k} o{k} {b} n{k} QD"),
                format!("QB{k} o{k} n{k} e QP"),
                format!("RX{k} {b} n{k} {}", g(d.r1, 4)),
                format!("RY{k} n{k} e {}", g(d.r2, 4)),
                format!("DP{k} e o{k} DD"),
            ]);
            if a.clamp.is_some() {
                lines.extend([format!("DC{k} o{k} com DCL"), format!("DI{k} e i{k} DD")]);
            }
        }
        lines.extend([card("QD", &q1, d.area), card("QP", &q2, 1.0), format!(".model DD D({})", d.diode.0)]);
        if let Some(c) = &a.clamp {
            lines.push(format!(".model DCL D({})", c.0));
        }
        lines.push(format!(".ends {name}"));
        lines.join("\n")
    } else {
        let (rb_line, b) = match d.rb {
            Some(rb) => (format!("RB b bi {}\n", g(rb, 4)), "bi"),
            None => (String::new(), "b"),
        };
        format!(
            ".subckt {name} c b e\n{rb_line}Q1 c {b} n1 QD\nQ2 c n1 e QP\nR1 {b} n1 {}\nR2 n1 e {}\n{diode}\n{}\n{}\n.model DD D({})\n.ends {name}",
            g(d.r1, 4),
            g(d.r2, 4),
            card("QD", &q1, d.area),
            card("QP", &q2, 1.0),
            d.diode.0
        )
    };
    let mut limits = vec![
        format!("データシートの代表特性から作った等価モデルです (メーカーのモデルではありません)。出典: {}。データシートとの比べは docs/models/transistors.md。", d.common.source),
        if classic {
            format!(
                "ダーリントン接続 (駆動の Q1、出力の Q2、内蔵の抵抗 R1 = {}Ω・R2 = {}Ω。データシートの図の値) を 1 つの回路として解き、{} (2 個合わせた hFE)・{} (VBE、VBE(sat)、VCE(sat)) に、出力の Q2 の IS・BF・ISE・NE・IKF・BR・RB・RE・RC を当てはめました。駆動の Q1 は同じ作りで {} 分の 1 の大きさと仮定しました (データシートに無い)。",
                g(d.r1, 4),
                g(d.r2, 4),
                d.figs.hfe,
                d.figs.on,
                g(d.area, 4)
            )
        } else {
            format!(
                "ダーリントン接続 (入力の抵抗 {}Ω、駆動の Q1、出力の Q2、内蔵の抵抗 {}Ω・{}Ω。データシートのブロック図の値) を 1 つの回路として解き、{} と {} に、出力の Q2 の IS・BF・ISE・NE・IKF・BR・RB・RE・RC を当てはめました (hFE の図は無いので、増幅率は飽和の曲線が立ち上がる所から決まります)。駆動の Q1 は同じ作りで {} 分の 1 の大きさと仮定しました (データシートに無い)。",
                g(d.rb.unwrap_or(0.0), 4),
                g(d.r1, 4),
                g(d.r2, 4),
                d.figs.hfe,
                d.figs.on,
                g(d.area, 4)
            )
        },
        format!(
            "容量: {}。速さ: {}。Early 電圧 VAF {} V は、{}。コレクタとエミッタの間のダイオード: {}。",
            if d.cib.len() < 2 { "データシートに無いので入れていません".to_string() } else { format!("{} の Cib・Cob に CJE・CJC を当てはめました (Q1 は大きさの比で小さく)", d.figs.cap) },
            d.ft.as_ref().map_or("データシートに無いので TF は入れていません".to_string(), |(f, why)| format!("fT {} MHz ({why}) から TF を決めました", g(f / 1e6, 4))),
            g(d.vaf.0, 4),
            d.vaf.1,
            d.diode.1
        ),
        "扱わないもの: 蓄積時間 (TR)、温度によるパラメータの変化はシミュレータの標準の式、二次降伏、耐圧・定格電流・許容損失を超えても壊れません。".into(),
        LAST_WORD.into(),
    ];
    if let Some(a) = &d.array {
        limits.insert(
            2,
            match &a.clamp {
                Some(c) => format!(
                    "{} 回路が 1 つのパッケージに入っています (入力 i1〜i{}、出力 o1〜o{}、共通のエミッタ E、COM)。どの回路も同じモデルです。各出力から COM へのクランプダイオード: {}。入力と出力には E からの寄生ダイオードもあります。",
                    a.channels, a.channels, a.channels, c.1
                ),
                None => format!(
                    "{} 回路が 1 つのパッケージに入っています (ベース i1〜i{}、コレクタ o1〜o{}、共通のエミッタ E)。どの回路も同じモデルです。COM へのクランプダイオードは無く、各回路のコレクタとエミッタの間のダイオードだけです。",
                    a.channels, a.channels, a.channels
                ),
            },
        );
    }
    let mut rows: Vec<Row> = vec![];
    for [ic, h] in &d.hfe {
        rows.push(row("hFE", format!("IC = {}、VCE = {} V", amps(*ic), g(d.hfe_vce, 4)), *h, on(&q1, &q2, d.r1, d.r2, *ic, d.hfe_vce).map_or(f64::NAN, |o| o.1), ""));
    }
    for [ic, v] in &d.vbe_on {
        rows.push(row("VBE", format!("IC = {}、VCE = {} V", amps(*ic), g(d.on_vce, 4)), *v, on(&q1, &q2, d.r1, d.r2, *ic, d.on_vce).map_or(f64::NAN, |o| o.0), "V"));
    }
    for [ic, v] in &d.vbe_sat {
        rows.push(row("VBE(sat)", format!("IC = {}、IC/IB = {}", amps(*ic), g(d.sat_ratio, 4)), *v, sat(&q1, &q2, d.r1, d.r2, *ic, d.sat_ratio).map_or(f64::NAN, |o| o.0), "V"));
    }
    for [ic, v] in &d.vce_sat {
        rows.push(row("VCE(sat)", format!("IC = {}、IC/IB = {}", amps(*ic), g(d.sat_ratio, 4)), *v, sat(&q1, &q2, d.r1, d.r2, *ic, d.sat_ratio).map_or(f64::NAN, |o| o.1), "V"));
    }
    for [ic, ib, v] in &d.sat_ib {
        rows.push(row("VCE(sat)", format!("IC = {}、入力電流 {}", amps(*ic), amps(*ib)), *v, sat_at(&q1, &q2, d.r1, d.r2, *ic, *ib).map_or(f64::NAN, |o| o.1), "V"));
    }
    for [vi, ii] in &d.input {
        // the input voltage that drives `ii` in: the pair's base voltage and the drop on the input resistor (open output)
        let m = open_input(&q1, &q2, d.r1, d.r2, *ii, None).map_or(f64::NAN, |(vb, _)| vb + ii * d.rb.unwrap_or(0.0));
        rows.push(row("入力電圧", format!("入力電流 {} (出力は開放)", amps(*ii)), *vi, m, "V"));
    }
    if let Some(Array { clamp_vf: Some([i, v]), clamp: Some(clamp), .. }) = &d.array {
        let p = super::card_params(&format!(".model X D({})", clamp.0), None).unwrap_or_default();
        let (is, n, rs) = (p.get("IS").copied().unwrap_or(1e-14), p.get("N").copied().unwrap_or(1.0), p.get("RS").copied().unwrap_or(0.0));
        let mut r = row("クランプ VF", format!("IF = {}", amps(*i)), *v, n * crate::diode::VT * (i / is + 1.0).ln() + i * rs, "V");
        r.compare_only = true;
        rows.push(r);
    }
    if d.cib.len() >= 2 && d.cob.len() >= 2 {
        let (cje, vje, mje) = fit_cap(&d.cib, 10);
        let (cjc, vjc, mjc) = fit_cap(&d.cob, 10);
        for [v, cc] in &d.cib {
            rows.push(row("Cib", format!("VEB = {} V", g(*v, 4)), *cc, cap_at(cje, vje, mje, *v), "F"));
        }
        for [v, cc] in &d.cob {
            rows.push(row("Cob", format!("VCB = {} V", g(*v, 4)), *cc, cap_at(cjc, vjc, mjc, *v), "F"));
        }
    }
    // a driver array: how far the saturation voltage lands, in the limits (a fixed-input-current curve that still sits low
    // and the knee where it leaves saturation, which the pair's gain roll-off follows only gently)
    if !d.sat_ib.is_empty() {
        let on = |r: &&Row| r.item == "VCE(sat)" && r.at.contains("入力電流");
        let low: Vec<f64> = rows.iter().filter(on).filter(|r| r.datasheet < 1.6).map(|r| r.model - r.datasheet).collect();
        let knee: Vec<f64> = rows.iter().filter(on).filter(|r| r.datasheet >= 1.6).map(|r| r.model - r.datasheet).collect();
        let (lo, hi) = (low.iter().copied().fold(f64::INFINITY, f64::min), low.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        let mut t = format!("飽和電圧: {} の飽和している所 (1.6 V 未満) で、モデルはデータシートより {:+.2}〜{:+.2} V です。", d.figs.hfe, lo, hi);
        if let Some(w) = knee.iter().copied().max_by(|a, b| a.abs().total_cmp(&b.abs())) {
            t += &format!("入力電流が足りなくなって飽和が抜ける所 (曲線が急に立つ所) は、ゆるやかにしか上がりません (最大 {w:+.2} V)。入力電流に余裕を持たせて使ってください。");
        }
        limits.insert(limits.len() - 2, t);
    }
    // voltages: 60 mV or more (two junctions in series: twice a single transistor's 30 mV)
    let why = "2 個を同じ作りと仮定したダーリントンの形では、ここまでは合わせきれません";
    // one note per item: a driver array's 27 saturation points would otherwise give a note each
    let mut notes = vec![];
    let mut items: Vec<&str> = vec![];
    for r in rows.iter().filter(|r| !r.compare_only) {
        if !items.contains(&r.item.as_str()) {
            items.push(&r.item);
        }
    }
    for item in items {
        let off: Vec<&Row> = rows
            .iter()
            .filter(|r| !r.compare_only && r.item == item)
            .filter(|r| if r.item == "hFE" { r.error_pct().abs() > 20.0 } else { r.unit == "V" && (r.model - r.datasheet).abs() >= 0.06 })
            .collect();
        let Some(worst) = off.iter().max_by(|a, b| (a.model - a.datasheet).abs().total_cmp(&(b.model - b.datasheet).abs()).then(a.error_pct().abs().total_cmp(&b.error_pct().abs()))) else { continue };
        let size = |r: &Row| if r.item == "hFE" { format!("{:+.0}%", r.error_pct()) } else { format!("{:+.0} mV", (r.model - r.datasheet) * 1e3) };
        notes.push(if off.len() == 1 {
            format!("{} が {} で {} ずれています。{why}", worst.item, worst.at, size(worst))
        } else {
            format!("{} が {} 点で 0.06 V (hFE は 20 %) を超えてずれています。いちばん大きいのは {} の {}。{why}", worst.item, off.len(), worst.at, size(worst))
        });
    }
    Ok((text, limits, rows, notes))
}
