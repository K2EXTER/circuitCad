//! A switched-capacitor voltage converter (ICL7660: the flying capacitor C1 on CAP+ and CAP- is charged from V+ to GND in
//! one phase and laid across GND and VOUT in the other, so VOUT goes to -V+): a model that really switches, so that the
//! output resistance, the ripple and what the capacitors' size does come out of the circuit as on the real part.
//!
//! The four switches have one resistance each, which falls with the supply as a MOSFET's does (`rfix + rm / (V+ - vth)`);
//! it is found from the data sheet's curve of the output resistance against the supply (measured with its 10 uF), whose
//! two-phase law is RO = coth(1 / (4 f R C)) / (f C) with R the two switches of a phase in series and f the pump's
//! frequency. The oscillator runs at the pump's frequency (half the data sheet's oscillator), a capacitor inside and the
//! OSC pin's capacitance charged and discharged between a third and two thirds of V+, so that a capacitor on OSC slows it
//! as the data sheet's figure shows. Built from the data sheet's values; the two curves are fitted by a small search.

use super::Out;
use super::num::g;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct ChargePumpSpec {
    #[serde(flatten)]
    pub common: super::Common,
    pub cite: String,
    #[serde(default)]
    pub from_figures: String,
    /// The oscillator's frequency with nothing on OSC (Hz; the pump runs at half of it).
    pub fosc: f64,
    /// The oscillator's frequency with a capacitor on OSC: [F, Hz].
    pub fosc_cosc: Vec<[f64; 2]>,
    /// The output resistance against the supply: [V, Ω], measured with `test_cap` (F) as C1 and C2.
    pub rout: Vec<[f64; 2]>,
    pub test_cap: f64,
    /// The supply current with no load (A) at `vs0` (V).
    pub iq: f64,
    pub vs0: f64,
}

/// The switches' resistance against the supply and the oscillator's law, from the readings.
struct Parts {
    rfix: f64,
    rm: f64,
    vth: f64,
    /// The oscillator's capacitance inside (F): fosc = fosc0 x c0 / (c0 + C).
    c0: f64,
}

/// The output resistance of a two-phase pump with `r` per switch at pump frequency `f` and capacitor `c`.
fn ro_of(r: f64, f: f64, c: f64) -> f64 {
    let x = 1.0 / (4.0 * f * 2.0 * r * c);
    1.0 / (f * c * x.tanh())
}

/// The resistance per switch that gives `ro` (bisection on ln r), or None if `ro` is below what the capacitor alone gives.
fn r_for(ro: f64, f: f64, c: f64) -> Option<f64> {
    if ro <= 1.0 / (f * c) * 1.0001 {
        return None;
    }
    let (mut lo, mut hi) = (1e-6f64.ln(), 1e6f64.ln());
    for _ in 0..200 {
        let m = 0.5 * (lo + hi);
        if ro_of(m.exp(), f, c) < ro {
            lo = m;
        } else {
            hi = m;
        }
    }
    Some((0.5 * (lo + hi)).exp())
}

fn rsw(q: &Parts, v: f64) -> f64 {
    let x = (v - q.vth).max(1e-9);
    q.rfix + q.rm / x
}

fn parts(p: &ChargePumpSpec) -> Result<Parts, String> {
    let f = p.fosc / 2.0;
    let pts: Vec<(f64, f64)> = p
        .rout
        .iter()
        .map(|&[v, ro]| r_for(ro, f, p.test_cap).map(|r| (v, r)).ok_or_else(|| format!("{} V の出力抵抗 {} Ω は、コンデンサだけで決まる値 {} Ω 以下です", g(v, 3), g(ro, 4), g(1.0 / (f * p.test_cap), 3))))
        .collect::<Result<_, _>>()?;
    // r = rfix + rm / (v - vth): for each vth below the lowest supply, a straight line in 1 / (v - vth), in relative error
    let vmin = pts.iter().map(|p| p.0).fold(f64::MAX, f64::min);
    let mut best: Option<(f64, f64, f64, f64)> = None;
    for k in 0..400 {
        let vth = vmin * k as f64 / 400.0;
        // weighted least squares on (1, 1 / (v - vth)) with weights 1 / r (relative)
        let (mut s11, mut s12, mut s22, mut b1, mut b2) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for &(v, r) in &pts {
            let (a, w) = (1.0 / (v - vth), 1.0 / (r * r));
            s11 += w;
            s12 += w * a;
            s22 += w * a * a;
            b1 += w * r;
            b2 += w * r * a;
        }
        let det = s11 * s22 - s12 * s12;
        if det.abs() < 1e-30 {
            continue;
        }
        let (rfix, rm) = ((b1 * s22 - b2 * s12) / det, (s11 * b2 - s12 * b1) / det);
        if rfix < 0.0 || rm < 0.0 {
            continue;
        }
        let err: f64 = pts.iter().map(|&(v, r)| ((rfix + rm / (v - vth)) / r - 1.0).powi(2)).sum();
        if best.is_none_or(|b| err < b.3) {
            best = Some((rfix, rm, vth, err));
        }
    }
    let (rfix, rm, vth, _) = best.ok_or("出力抵抗の点から、スイッチの抵抗の式が決まりません (電源電圧の違う点を 2 つ以上)")?;
    // the oscillator's capacitance inside: the figure's points in log frequency
    let err = |c0: f64| p.fosc_cosc.iter().map(|&[c, fr]| (p.fosc * c0 / (c0 + c) / fr).ln().powi(2)).sum::<f64>();
    let (mut lo, mut hi) = (1e-14f64.ln(), 1e-9f64.ln());
    for _ in 0..200 {
        let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if err(m1.exp()) < err(m2.exp()) {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    let c0 = if p.fosc_cosc.is_empty() { 10e-12 } else { (0.5 * (lo + hi)).exp() };
    Ok(Parts { rfix, rm, vth, c0 })
}

/// The `.subckt` (pins: capp gnd capm vout lv osc vp, the part's pins 2 to 8; pin 1 is NC).
pub fn chargepump_model(p: &ChargePumpSpec) -> Result<String, String> {
    let n = &p.common.name;
    let q = parts(p)?;
    // the pump's frequency is K / (c0 + C) with the current V+ x 2K / 3 between V+/3 and 2V+/3
    let k = p.fosc / 2.0 * q.c0;
    let mut l = vec![format!(".subckt {n} capp gnd capm vout lv osc vp")];
    l.push(format!("* supply current {} uA at {} V, in proportion to the supply", g(p.iq * 1e6, 3), g(p.vs0, 3)));
    l.push(format!("Bq vp gnd I={}*V(vp,gnd)", g(p.iq / p.vs0, 6)));
    l.push("* LV (the regulator inside bypassed) is not modelled".into());
    l.push("Rlv lv gnd 10Meg".into());
    l.push(format!(
        "* the oscillator: {} pF inside and the OSC pin's capacitance between V+/3 and 2V+/3; the pump at {} kHz with nothing on OSC",
        g(q.c0 * 1e12, 3),
        g(p.fosc / 2e3, 3)
    ));
    l.push(format!("Cint osc gnd {}", g(q.c0, 6)));
    l.push(format!("Bosc gnd osc I={}*V(vp,gnd)*(2*V(st,gnd)-1)", g(2.0 * k / 3.0, 6)));
    l.push("Rosc osc gnd 1G".into());
    // the latch holds 0 or 1 by itself (the last term), so it cannot rest half set with the oscillator standing still,
    // which is the DC operating point's balance
    l.push("Bst gnd st I=1m*(step(V(vp,gnd)/3-V(osc,gnd),0.002)*(1-V(st,gnd))-step(V(osc,gnd)-2*V(vp,gnd)/3,0.002)*V(st,gnd))+0.4m*(V(st,gnd)-0.5)*V(st,gnd)*(1-V(st,gnd))".into());
    l.extend(["Cst st gnd 20p".into(), "Rst st gnd 1G".into()]);
    l.push(format!(
        "* the switches: {} + {} / (V+ - {} V) each ({} at 5 V); S1 V+ to CAP+ and S3 CAP- to GND while the latch is set, S2 CAP+ to GND and S4 CAP- to VOUT while not",
        super::reference::ohm_text(q.rfix),
        super::reference::ohm_text(q.rm),
        g(q.vth, 3),
        super::reference::ohm_text(rsw(&q, 5.0))
    ));
    let gs = format!("(max(V(vp,gnd)-{vth},0)/({rfix}*max(V(vp,gnd)-{vth},0)+{rm}))", vth = g(q.vth, 6), rfix = g(q.rfix, 6), rm = g(q.rm, 6));
    l.extend([
        format!("Bs1 vp capp I=V(vp,capp)*{gs}*V(st,gnd)"),
        format!("Bs3 capm gnd I=V(capm,gnd)*{gs}*V(st,gnd)"),
        format!("Bs2 capp gnd I=V(capp,gnd)*{gs}*(1-V(st,gnd))"),
        format!("Bs4 capm vout I=V(capm,vout)*{gs}*(1-V(st,gnd))"),
    ]);
    l.extend(["Rcp capp gnd 100Meg".into(), "Rcm capm gnd 100Meg".into(), "Rvo vout gnd 100Meg".into()]);
    l.push(format!(".ends {n}"));
    Ok(l.join("\n"))
}

pub fn chargepump_limits(p: &ChargePumpSpec) -> Vec<String> {
    let mut v = vec![format!(
        "{} の値から作った、実際にスイッチを入り切りする動作モデルです (発振 {} kHz、ポンプはその半分の {} kHz)。CAP+ と CAP− の間のコンデンサ (C1) を、V+ と GND の間で充電し、GND と VOUT の間へつなぎ替えるので、VOUT は −V+ に近づきます。出力の抵抗・リップル・コンデンサの大きさの効き目は回路から出ます。",
        p.cite,
        g(p.fosc / 1e3, 3),
        g(p.fosc / 2e3, 3)
    )];
    if !p.from_figures.is_empty() {
        v.push(format!("表に無い値は図から: {}。", p.from_figures));
    }
    if let Ok(q) = parts(p) {
        v.push(format!(
            "スイッチ 4 つの抵抗は 1 つ {} + {} ÷ (V+ − {} V) (5 V で {})。データシートの出力抵抗と電源電圧の図 ({} µF で測ったもの) に合わせました。OSC ピンのコンデンサは中の {} pF に足され、周波数を下げます。",
            super::reference::ohm_text(q.rfix),
            super::reference::ohm_text(q.rm),
            g(q.vth, 3),
            super::reference::ohm_text(rsw(&q, 5.0)),
            g(p.test_cap * 1e6, 3),
            g(q.c0 * 1e12, 3)
        ));
    }
    v.push("扱わないもの: LV ピン (中のレギュレータを使わない設定) の効き目、OSC ピンを外のクロックで動かすとき (実物は外のクロックの半分の周波数でポンプしますが、このモデルは同じ周波数になります)、VOUT が GND より上がったときのラッチアップ、温度による変化。".into());
    v.push(format!("時間刻みは 1 周期の 1/100 以下 ({} kHz なら {} µs) にしてください。", g(p.fosc / 2e3, 3), g(2.0 / p.fosc / 100.0 * 1e6, 2)));
    v
}

pub fn check_chargepump(p: &ChargePumpSpec) -> Result<(), String> {
    for (what, v) in [("発振の周波数", p.fosc), ("測ったときのコンデンサ", p.test_cap), ("電源電流", p.iq), ("電源電流の電圧", p.vs0)] {
        if !(v.is_finite() && v > 0.0) {
            return Err(format!("{what}は 0 より大きい数にしてください"));
        }
    }
    if p.rout.len() < 2 {
        return Err("出力抵抗の点は、電源電圧の違う所で 2 つ以上入れてください".into());
    }
    if p.rout.iter().chain(&p.fosc_cosc).any(|&[a, b]| !(a.is_finite() && b.is_finite() && a > 0.0 && b > 0.0)) {
        return Err("出力抵抗と OSC のコンデンサの点は、0 より大きい数にしてください".into());
    }
    parts(p).map(|_| ())
}

pub(super) fn fit_chargepump(p: &ChargePumpSpec) -> Result<Out, String> {
    check_chargepump(p)?;
    let q = parts(p)?;
    let f = p.fosc / 2.0;
    let mut rows: Vec<super::Row> =
        p.rout.iter().map(|&[v, ro]| super::row("ROUT", format!("V+ = {} V、{} µF", g(v, 3), g(p.test_cap * 1e6, 3)), ro, ro_of(rsw(&q, v), f, p.test_cap), "Ω")).collect();
    rows.push(super::row("fOSC", "OSC 開放".into(), p.fosc / 1e3, p.fosc / 1e3, "kHz"));
    for &[c, fr] in &p.fosc_cosc {
        rows.push(super::row("fOSC", format!("COSC = {} pF", g(c * 1e12, 6)), fr / 1e3, p.fosc * q.c0 / (q.c0 + c) / 1e3, "kHz"));
    }
    rows.push(super::row("I+", format!("V+ = {} V、無負荷", g(p.vs0, 3)), p.iq * 1e6, p.iq * 1e6, "µA"));
    Ok((chargepump_model(p)?, chargepump_limits(p), rows, vec![]))
}
