//! Values chosen by the computer (V1): the parts the person picked are moved inside their ranges until the goals of the spec table
//! are met, then rounded to values that can be bought and checked again.
//!
//! The search needs no derivative (a goal may be a -3 dB point or a ripple): in the logarithm of the values, a spread of trial
//! points first (a goal may have several valleys, or be unmeasurable over half the range), then the simplex of Nelder and Mead from
//! the best of them. Rounding tries the neighbours of every part together: the nearest value of each part alone is often not the
//! best pair (a divider's ratio). A solution is only offered with its goals measured at the rounded values.

use crate::spec::{evaluate, evaluate_worst, Inputs, Spec, SpecEval, SpecKind};
use crate::{ac_analysis, dc_op, transient, with_number, worst_case, AcSettings, Circuit, McMeasure, TranSettings, WcSettings};
use sch_core::{Kind, Schematic};

/// The values that can be bought.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Series {
    E6,
    E12,
    E24,
    E96,
}

impl Series {
    pub const ALL: [Series; 4] = [Series::E6, Series::E12, Series::E24, Series::E96];

    pub fn label(self) -> &'static str {
        match self {
            Series::E6 => "E6",
            Series::E12 => "E12",
            Series::E24 => "E24",
            Series::E96 => "E96",
        }
    }

    pub fn from_label(s: &str) -> Option<Series> {
        Series::ALL.into_iter().find(|x| x.label().eq_ignore_ascii_case(s.trim()))
    }

    /// The values of one decade, 1.0 up to (not with) 10.
    fn decade(self) -> Vec<f64> {
        const E24: [f64; 24] = [1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1];
        match self {
            Series::E6 => E24.iter().step_by(4).copied().collect(),
            Series::E12 => E24.iter().step_by(2).copied().collect(),
            Series::E24 => E24.to_vec(),
            Series::E96 => (0..96).map(|i| (10f64.powf(i as f64 / 96.0) * 100.0).round() / 100.0).collect(),
        }
    }

    /// Every value of the series from `lo` to `hi`, rising.
    pub fn values(self, lo: f64, hi: f64) -> Vec<f64> {
        let mut out = vec![];
        if !(lo > 0.0 && hi >= lo) {
            return out;
        }
        let decade = self.decade();
        for e in lo.log10().floor() as i32..=hi.log10().floor() as i32 {
            // 4.7 × 10^-9 written as the text a person would read ("4.7e-9"): no digits of the power's rounding
            out.extend(decade.iter().filter_map(|m| format!("{m}e{e}").parse::<f64>().ok()).filter(|v| *v >= lo * (1.0 - 1e-9) && *v <= hi * (1.0 + 1e-9)));
        }
        out
    }
}

/// A part whose value may move, and how far.
#[derive(Clone, Debug, PartialEq)]
pub struct FitPart {
    pub refdes: String,
    pub lo: f64,
    pub hi: f64,
    pub series: Series,
}

/// How many parts may move at once.
pub const MAX_PARTS: usize = 5;

#[derive(Clone, Debug)]
pub struct FitSettings {
    pub parts: Vec<FitPart>,
    pub goals: Vec<Spec>,
    /// The runs the goals read; only those that a goal needs are done.
    pub tran: TranSettings,
    pub ac: AcSettings,
    /// Tolerances of the worst-case goals, as fractions: resistors, capacitors, coils, supplies.
    pub tol: [f64; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct FittedPart {
    pub refdes: String,
    pub before: f64,
    /// Where the search ended, and the value to buy.
    pub exact: f64,
    pub rounded: f64,
    /// The rounded value sits at the end of the range that was allowed.
    pub at_limit: bool,
}

/// A goal with the values as drawn, at the end of the search, and with the values to buy.
#[derive(Clone, Debug, PartialEq)]
pub struct FittedGoal {
    pub spec: Spec,
    pub before: SpecEval,
    pub exact: SpecEval,
    pub rounded: SpecEval,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValueFit {
    pub parts: Vec<FittedPart>,
    pub goals: Vec<FittedGoal>,
    /// How many times the circuit was solved.
    pub runs: usize,
}

impl ValueFit {
    pub fn exact_ok(&self) -> bool {
        self.goals.iter().all(|g| g.exact.pass == Some(true))
    }
    pub fn rounded_ok(&self) -> bool {
        self.goals.iter().all(|g| g.rounded.pass == Some(true))
    }

    /// What came out, in one or two sentences.
    pub fn summary(&self) -> String {
        let limit: Vec<&str> = self.parts.iter().filter(|p| p.at_limit).map(|p| p.refdes.as_str()).collect();
        if self.rounded_ok() {
            return "買える値に丸めても、目標を全部満たします".into();
        }
        if self.exact_ok() {
            return "計算どおりの値なら満たしますが、買える値に丸めると外れます。E 系列を細かくする (E96)、動かす部品を 1 つ増やす、目標の幅を広げる、のどれかを試しましょう".into();
        }
        let mut t = String::from("この範囲では、目標を全部は満たせません。いちばん近い値を出しています");
        if !limit.is_empty() {
            t += &format!("。{} は範囲の端に来ました。範囲を広げると届くかもしれません", limit.join("・"));
        } else if self.goals.iter().any(|g| g.exact.value.is_none()) {
            t += "。測れない目標があります (ネットの名前と解析の範囲を確かめましょう)";
        } else {
            t += "。動かす部品を変えるか増やしましょう";
        }
        t
    }
}

/// Makes the circuit of a schematic (the caller's own: with the board's wiring, the temperature ...).
pub type Build<'a> = dyn Fn(&Schematic) -> Result<Circuit, String> + Sync + 'a;

struct Search<'a> {
    base: &'a Schematic,
    idx: Vec<usize>,
    s: &'a FitSettings,
    build: &'a Build<'a>,
}

/// The cost of a goal that could not be measured, and of a circuit that could not be solved.
const UNMEASURED: f64 = 10.0;

impl Search<'_> {
    fn schematic(&self, values: &[f64]) -> Schematic {
        let mut sch = self.base.clone();
        for (&i, &v) in self.idx.iter().zip(values) {
            sch.components[i].value = with_number(&self.base.components[i].value, v);
        }
        sch
    }

    /// The goals with these values.
    fn goals(&self, values: &[f64]) -> Vec<SpecEval> {
        let failed = |note: String| -> Vec<SpecEval> { self.s.goals.iter().map(|_| SpecEval { value: None, pass: None, note: note.clone() }).collect() };
        let c = match (self.build)(&self.schematic(values)) {
            Ok(c) => c,
            Err(e) => return failed(e),
        };
        let need = |kinds: &[SpecKind]| self.s.goals.iter().any(|g| kinds.contains(&g.kind));
        let dc = need(&[SpecKind::DcVoltage, SpecKind::DcCurrent]).then(|| dc_op(&c));
        let tran = need(&[SpecKind::TranMean, SpecKind::TranPp, SpecKind::TranMax, SpecKind::TranMin]).then(|| transient(&c, &self.s.tran));
        let ac = need(&[SpecKind::AcCutoff, SpecKind::AcGainAt, SpecKind::PhaseMargin]).then(|| ac_analysis(&c, &self.s.ac));
        let why = [dc.as_ref().and_then(|r| r.as_ref().err()), tran.as_ref().and_then(|r| r.as_ref().err()), ac.as_ref().and_then(|r| r.as_ref().err())].into_iter().flatten().next().map(|e| e.to_string());
        let inputs = Inputs { dc: dc.as_ref().and_then(|r| r.as_ref().ok()), tran: tran.as_ref().and_then(|r| r.as_ref().ok()), ac: ac.as_ref().and_then(|r| r.as_ref().ok()) };
        self.s
            .goals
            .iter()
            .map(|g| {
                if !g.kind.is_worst() {
                    let e = evaluate(g, &inputs);
                    return match (&e.value, &why) {
                        (None, Some(w)) => SpecEval { note: w.clone(), ..e },
                        _ => e,
                    };
                }
                let measure = if g.kind == SpecKind::AcCutoffWorst {
                    let ppd = if let crate::AcSweep::Decade(n) = self.s.ac.sweep { n } else { 20 };
                    McMeasure::Cutoff { fstart: self.s.ac.fstart, fstop: self.s.ac.fstop, points_per_decade: ppd }
                } else {
                    McMeasure::DcVoltage
                };
                let [tol_r, tol_c, tol_l, tol_v] = self.s.tol;
                match worst_case(&c, &WcSettings { tol_r, tol_c, tol_l, tol_v, output: g.target.clone(), measure }) {
                    Ok(w) => {
                        let mut e = evaluate_worst(g, &w);
                        // how far the two ends miss, for the cost: as if the nominal value missed by that much
                        if e.pass == Some(false) {
                            let low = g.lo.map_or(0.0, |lo| (lo - w.min).max(0.0));
                            let high = g.hi.map_or(0.0, |hi| (w.max - hi).max(0.0));
                            e.value = Some(if high >= low { g.hi.unwrap_or(w.max) + high } else { g.lo.unwrap_or(w.min) - low });
                        }
                        e
                    }
                    Err(e) => SpecEval { value: None, pass: None, note: e.to_string() },
                }
            })
            .collect()
    }

    /// How far the goals are missed (each as a share of its width), a slight pull to the middle of a two-sided goal (room for the
    /// rounding and the tolerances), and a slighter one to the values as drawn where the goals leave a choice.
    fn cost(&self, u: &[f64]) -> f64 {
        let evals = self.goals(&self.values(u));
        let miss: f64 = self.s.goals.iter().zip(&evals).map(|(g, e)| goal_cost(g, e)).sum();
        let away: f64 = u.iter().zip(self.start()).map(|(a, b)| (a - b).powi(2)).sum();
        miss + 1e-4 * away
    }

    /// The values at a point of the unit cube (the logarithm of the value across its range).
    fn values(&self, u: &[f64]) -> Vec<f64> {
        self.s.parts.iter().zip(u).map(|(p, x)| p.lo * (p.hi / p.lo).powf(x.clamp(0.0, 1.0))).collect()
    }

    fn unit(&self, values: &[f64]) -> Vec<f64> {
        self.s.parts.iter().zip(values).map(|(p, v)| if p.hi > p.lo { ((v / p.lo).ln() / (p.hi / p.lo).ln()).clamp(0.0, 1.0) } else { 0.0 }).collect()
    }

    fn drawn(&self) -> Vec<f64> {
        self.idx.iter().map(|&i| crate::parse_value(self.base.components[i].value.split_whitespace().next().unwrap_or("")).unwrap_or(1.0)).collect()
    }

    fn start(&self) -> Vec<f64> {
        self.unit(&self.drawn())
    }
}

/// The cost of one goal: 0 at its middle, 0.01 at its edge, rising from there.
fn goal_cost(g: &Spec, e: &SpecEval) -> f64 {
    let Some(v) = e.value.filter(|v| v.is_finite()) else { return UNMEASURED };
    // a frequency is judged by its ratio
    let log = matches!(g.kind, SpecKind::AcCutoff | SpecKind::AcCutoffWorst);
    let t = |x: f64| if log { x.max(1e-30).ln() } else { x };
    let (v, lo, hi) = (t(v), g.lo.map(t), g.hi.map(t));
    let width = match (lo, hi) {
        (Some(a), Some(b)) if b > a => b - a,
        // a one-sided goal, or one exact value: a tenth of it stands for the width
        (Some(a), _) | (None, Some(a)) => if log { 0.1 } else { (0.1 * a.abs()).max(1e-12) },
        _ => return 0.0,
    };
    let out = lo.map_or(0.0, |a| (a - v).max(0.0)) + hi.map_or(0.0, |b| (v - b).max(0.0));
    if out > 0.0 {
        // far away the slope stays (a square root would lose it), but never beyond what cannot be measured
        return 0.01 + (out / width).min(1e3).ln_1p().min(UNMEASURED - 1.0);
    }
    match (lo, hi) {
        (Some(a), Some(b)) if b > a => 0.01 * ((v - (a + b) / 2.0) / (width / 2.0)).powi(2),
        _ => 0.0,
    }
}

/// The `k`-th number of the van der Corput sequence in base `b`: evenly spread trial points.
fn halton(mut k: usize, b: usize) -> f64 {
    let (mut f, mut r) = (1.0, 0.0);
    while k > 0 {
        f /= b as f64;
        r += f * (k % b) as f64;
        k /= b;
    }
    r
}

/// Nelder and Mead's simplex inside the unit cube, from `start`. Returns the best point, its cost and the runs it took.
fn simplex(f: &dyn Fn(&[f64]) -> f64, start: &[f64], cost: f64, max_runs: usize) -> (Vec<f64>, f64, usize) {
    let n = start.len();
    let clamp = |p: Vec<f64>| -> Vec<f64> { p.into_iter().map(|x| x.clamp(0.0, 1.0)).collect() };
    let mut pts: Vec<(Vec<f64>, f64)> = vec![(start.to_vec(), cost)];
    let mut runs = 0;
    for i in 0..n {
        let mut p = start.to_vec();
        p[i] += if p[i] > 0.5 { -0.08 } else { 0.08 };
        let c = f(&p);
        runs += 1;
        pts.push((p, c));
    }
    while runs < max_runs {
        pts.sort_by(|a, b| a.1.total_cmp(&b.1));
        let size = (0..n).map(|i| pts.iter().map(|p| (p.0[i] - pts[0].0[i]).abs()).fold(0.0, f64::max)).fold(0.0, f64::max);
        if size < 2e-4 {
            break;
        }
        let mid: Vec<f64> = (0..n).map(|i| pts[..n].iter().map(|p| p.0[i]).sum::<f64>() / n as f64).collect();
        let worst = pts[n].clone();
        let along = |t: f64| clamp(mid.iter().zip(&worst.0).map(|(m, w)| m + t * (w - m)).collect());
        let r = along(-1.0);
        let cr = f(&r);
        runs += 1;
        if cr < pts[0].1 {
            let e = along(-2.0);
            let ce = f(&e);
            runs += 1;
            pts[n] = if ce < cr { (e, ce) } else { (r, cr) };
        } else if cr < pts[n - 1].1 {
            pts[n] = (r, cr);
        } else {
            let k = along(if cr < worst.1 { -0.5 } else { 0.5 });
            let ck = f(&k);
            runs += 1;
            if ck < cr.min(worst.1) {
                pts[n] = (k, ck);
            } else {
                let best = pts[0].0.clone();
                for p in pts.iter_mut().skip(1) {
                    p.0 = p.0.iter().zip(&best).map(|(x, b)| b + 0.5 * (x - b)).collect();
                    p.1 = f(&p.0);
                    runs += 1;
                }
            }
        }
    }
    pts.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (p, c) = pts.swap_remove(0);
    (p, c, runs)
}

/// Whether a part's value can be moved: a resistor, a capacitor, a coil or a DC source with a plain number.
pub fn movable(c: &sch_core::Component) -> Option<f64> {
    if !matches!(c.kind, Kind::Resistor | Kind::Capacitor | Kind::Inductor | Kind::VSource) {
        return None;
    }
    crate::parse_value(c.value.split_whitespace().next()?).filter(|v| *v > 0.0)
}

pub fn fit_values(base: &Schematic, s: &FitSettings, build: &Build) -> Result<ValueFit, String> {
    if s.goals.is_empty() {
        return Err("目標がありません。スペックの表に、測る所と範囲を 1 つ以上入れてください".into());
    }
    if let Some(g) = s.goals.iter().find(|g| g.lo.is_none() && g.hi.is_none()) {
        return Err(format!("目標「{} {}」に範囲がありません。下限か上限を入れてください", g.kind.label(), g.target));
    }
    if s.parts.is_empty() || s.parts.len() > MAX_PARTS {
        return Err(format!("動かす部品を 1〜{MAX_PARTS} 個選んでください"));
    }
    let mut idx = vec![];
    for p in &s.parts {
        let i = base.components.iter().position(|c| c.refdes.eq_ignore_ascii_case(&p.refdes)).ok_or_else(|| format!("部品 {} が見つかりません", p.refdes))?;
        if movable(&base.components[i]).is_none() {
            return Err(format!("{} の値「{}」は動かせません。値が数字の抵抗・コンデンサ・コイル・直流の電源を選んでください", p.refdes, base.components[i].value));
        }
        if !(p.lo > 0.0 && p.hi > p.lo && p.hi.is_finite()) {
            return Err(format!("{} の範囲は、0 より大きい下限と、それより大きい上限にしてください", p.refdes));
        }
        if idx.contains(&i) {
            return Err(format!("{} が 2 回選ばれています", p.refdes));
        }
        idx.push(i);
    }
    let q = Search { base, idx, s, build };
    let n = s.parts.len();
    let before = q.goals(&q.drawn());
    let mut runs = 1;

    // trial points over the whole range, and the values as drawn
    let mut trials: Vec<Vec<f64>> = vec![q.start()];
    let count = if n == 1 { 15 } else { 14 * n };
    trials.extend((1..=count).map(|k| (0..n).map(|i| halton(k, [2, 3, 5, 7, 11][i])).collect()));
    let costs = crate::par_map(&trials, |u| q.cost(u));
    runs += trials.len();
    let mut order: Vec<usize> = (0..trials.len()).collect();
    order.sort_by(|&a, &b| costs[a].total_cmp(&costs[b]));
    if costs[order[0]] >= UNMEASURED {
        let evals = q.goals(&q.values(&trials[order[0]]));
        if let Some((g, e)) = s.goals.iter().zip(&evals).find(|(_, e)| e.value.is_none()) {
            return Err(format!("どの値でも、目標「{} {}」を測れませんでした: {}", g.kind.label(), g.target, e.note));
        }
    }
    // the simplex from the two best, side by side
    let starts: Vec<usize> = order.into_iter().take(2).collect();
    let ends = crate::par_map(&starts, |&k| simplex(&|u| q.cost(u), &trials[k], costs[k], 60 * n));
    runs += ends.iter().map(|e| e.2).sum::<usize>();
    let best = ends.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).expect("two starts").0;
    let exact = q.values(&best);

    // the neighbours of every part that can be bought, all together
    let reach = [2, 4, 2, 1, 1][n - 1];
    let lists: Vec<Vec<f64>> = s
        .parts
        .iter()
        .zip(&exact)
        .map(|(p, v)| {
            let all = p.series.values(p.lo, p.hi);
            let k = all.partition_point(|x| x < v);
            let near: Vec<f64> = all[k.saturating_sub(reach)..(k + reach).min(all.len())].to_vec();
            if near.is_empty() { vec![*v] } else { near }
        })
        .collect();
    let mut combos: Vec<Vec<f64>> = vec![vec![]];
    for l in &lists {
        combos = combos.iter().flat_map(|c| l.iter().map(move |v| c.iter().copied().chain([*v]).collect())).collect();
    }
    let scores = crate::par_map(&combos, |v| q.cost(&q.unit(v)));
    runs += combos.len();
    let k = (0..combos.len()).min_by(|&a, &b| scores[a].total_cmp(&scores[b])).expect("at least one");
    let rounded = combos.swap_remove(k);

    let (at_exact, at_rounded) = (q.goals(&exact), q.goals(&rounded));
    runs += 2;
    let near = |a: f64, b: f64| (a / b).ln().abs() < 0.03;
    let parts = (0..n)
        .map(|i| FittedPart { refdes: base.components[q.idx[i]].refdes.clone(), before: q.drawn()[i], exact: exact[i], rounded: rounded[i], at_limit: near(exact[i], s.parts[i].lo) || near(exact[i], s.parts[i].hi) })
        .collect();
    let goals = s.goals.iter().zip(before).zip(at_exact).zip(at_rounded).map(|(((spec, before), exact), rounded)| FittedGoal { spec: spec.clone(), before, exact, rounded }).collect();
    Ok(ValueFit { parts, goals, runs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{from_schematic, AcSweep};
    use sch_core::Label;

    fn put(s: &mut Schematic, kind: Kind, value: &str, x: i32, nets: [&str; 2]) {
        let i = s.add(kind, (x, 20), 0);
        s.components[i].value = value.into();
        for ((_, pos), n) in s.components[i].pins().into_iter().zip(nets) {
            s.labels.push(Label { pos, text: n.into() });
        }
    }

    fn build(s: &Schematic) -> Result<Circuit, String> {
        from_schematic(s).map_err(|e| e[0].to_string())
    }

    fn goal(kind: SpecKind, target: &str, lo: f64, hi: f64) -> Spec {
        Spec { kind, target: target.into(), at: 0.0, lo: Some(lo), hi: Some(hi) }
    }

    fn part(r: &str, lo: f64, hi: f64) -> FitPart {
        FitPart { refdes: r.into(), lo, hi, series: Series::E24 }
    }

    fn settings(parts: Vec<FitPart>, goals: Vec<Spec>) -> FitSettings {
        FitSettings { parts, goals, tran: TranSettings { tstop: 1e-3, tstep: 1e-6, uic: false }, ac: AcSettings { fstart: 10.0, fstop: 1e6, sweep: AcSweep::Decade(20) }, tol: [0.01, 0.1, 0.1, 0.0] }
    }

    /// 5 V, R1 over R2 (‖ C1): a divider that is a low pass too.
    fn divider() -> Schematic {
        let mut s = Schematic::default();
        put(&mut s, Kind::VSource, "5 AC 1", 20, ["IN", "GND"]);
        put(&mut s, Kind::Resistor, "1k", 40, ["IN", "OUT"]);
        put(&mut s, Kind::Resistor, "1k", 60, ["OUT", "GND"]);
        put(&mut s, Kind::Capacitor, "1u ESR=1m", 80, ["OUT", "GND"]);
        s
    }

    #[test]
    fn the_series_have_their_values() {
        assert_eq!(Series::E12.values(1e3, 1e4), [1e3, 1.2e3, 1.5e3, 1.8e3, 2.2e3, 2.7e3, 3.3e3, 3.9e3, 4.7e3, 5.6e3, 6.8e3, 8.2e3, 1e4]);
        assert_eq!(Series::E6.values(90e-9, 230e-9), [100e-9, 150e-9, 220e-9]);
        assert_eq!(Series::E96.values(1.0, 1.05), [1.0, 1.02, 1.05]);
        assert!(Series::E24.values(0.0, 1.0).is_empty());
    }

    #[test]
    fn one_resistor_brings_a_divider_to_its_voltage() {
        let r = fit_values(&divider(), &settings(vec![part("R1", 100.0, 100e3)], vec![goal(SpecKind::DcVoltage, "OUT", 3.2, 3.4)]), &build).unwrap();
        // 3.3 V: R1 = 515 Ω, 510 Ω in E24
        assert!((r.parts[0].exact - 515.0).abs() < 5.0, "{r:?}");
        assert_eq!(r.parts[0].rounded, 510.0);
        assert!(r.rounded_ok() && r.goals[0].before.pass == Some(false));
    }

    #[test]
    fn two_goals_of_two_analyses_are_met_together() {
        // 2.0 V (R1 : R2 = 3 : 2) and 1 kHz with C = 1 µF (R1 ‖ R2 = 159 Ω): R1 = 398, R2 = 265
        let s = settings(vec![part("R1", 10.0, 100e3), part("R2", 10.0, 100e3)], vec![goal(SpecKind::DcVoltage, "OUT", 1.95, 2.05), goal(SpecKind::AcCutoff, "V(OUT)", 950.0, 1050.0)]);
        let r = fit_values(&divider(), &s, &build).unwrap();
        assert!(r.exact_ok() && r.rounded_ok(), "{r:?}");
        assert!((r.parts[0].exact / 398.0 - 1.0).abs() < 0.05 && (r.parts[1].exact / 265.0 - 1.0).abs() < 0.05, "{:?}", r.parts);
    }

    #[test]
    fn a_goal_out_of_reach_says_which_end_stopped_it() {
        let r = fit_values(&divider(), &settings(vec![part("R1", 500.0, 2e3)], vec![goal(SpecKind::DcVoltage, "OUT", 4.4, 4.6)]), &build).unwrap();
        assert!(!r.exact_ok() && r.parts[0].at_limit && r.summary().contains("範囲の端"), "{r:?}");
        // a coarse series cannot follow a narrow goal
        let mut s = settings(vec![FitPart { series: Series::E6, ..part("R1", 100.0, 10e3) }], vec![goal(SpecKind::DcVoltage, "OUT", 3.28, 3.32)]);
        let r = fit_values(&divider(), &s, &build).unwrap();
        assert!(r.exact_ok() && !r.rounded_ok() && r.summary().contains("丸めると外れ"), "{r:?}");
        // what cannot be asked for is refused with a reason
        s.goals[0].target = "NOPE".into();
        assert!(fit_values(&divider(), &s, &build).unwrap_err().contains("測れません"));
        s.goals.clear();
        assert!(fit_values(&divider(), &s, &build).unwrap_err().contains("目標がありません"));
        let s = settings(vec![part("R9", 1.0, 2.0)], vec![goal(SpecKind::DcVoltage, "OUT", 1.0, 2.0)]);
        assert!(fit_values(&divider(), &s, &build).unwrap_err().contains("R9"));
    }

    #[test]
    fn a_worst_case_goal_keeps_both_ends_inside() {
        let mut s = settings(vec![part("R1", 100.0, 10e3)], vec![goal(SpecKind::DcVoltageWorst, "OUT", 3.2, 3.4)]);
        let r = fit_values(&divider(), &s, &build).unwrap();
        assert!(r.rounded_ok(), "{r:?}");
        // ±5 % resistors swing the output by more than the goal is wide: no value helps
        s.tol[0] = 0.05;
        let r = fit_values(&divider(), &s, &build).unwrap();
        assert!(!r.exact_ok() && !r.rounded_ok(), "{r:?}");
    }
}
