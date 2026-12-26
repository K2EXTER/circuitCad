//! The safe operating area check (AA3): the voltage across each transistor and its current at every moment of a transient run, against the
//! data sheet's SOA graph (`sch_core::soa`). Heat alone (`tran_ratings`) does not see it: a MOSFET that charges a big capacitor through a
//! slow gate stays cool enough on the thermal impedance and still dies where the current crowds.
//!
//! A pulse of a real circuit is no rectangle, so its share of the time allowed is added up: `∫ dt / t_allowed(v, i)`; 1 is the edge of the
//! graph. The sum starts again once the part has been back inside the "DC" line for as long as it was outside.

use crate::circuit::{Circuit, Element};
use crate::ratings::RatingLevel;
use crate::tran::TranResult;
use sch_core::soa::SoaRating;
use sch_core::Schematic;

/// The time a transistor spends outside its DC line in one go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Exposure {
    pub from: f64,
    pub to: f64,
    /// The share of the time allowed that is used up: over 1 is outside the graph.
    pub used: f64,
    /// The moment that uses it up fastest: its voltage, current, and how long the part would stand it.
    pub v: f64,
    pub i: f64,
    pub allowed: f64,
    pub at: f64,
}

/// One transistor of the run.
#[derive(Clone, Debug)]
pub struct SoaPart {
    pub refdes: String,
    /// `Vds` or `Vce`.
    pub what: &'static str,
    pub rating: SoaRating,
    /// The graph has no "DC" line: the one in `rating` is made from the rated power.
    pub dc_from_power: bool,
    /// The part of the graph's currents that is left at the temperature the run is made at.
    pub derate: f64,
    /// (V, A) along the run, thinned for drawing.
    pub path: Vec<[f64; 2]>,
    pub worst: Option<Exposure>,
}

impl SoaPart {
    pub fn used(&self) -> f64 {
        self.worst.map_or(0.0, |w| w.used)
    }

    pub fn level(&self) -> Option<RatingLevel> {
        match self.used() {
            u if u > 1.0 => Some(RatingLevel::Over),
            u if u > 0.5 => Some(RatingLevel::Caution),
            _ => None,
        }
    }

    /// The finding in words.
    pub fn message(&self) -> String {
        let Some(w) = self.worst else { return format!("{}: 安全動作領域 (SOA) の DC の線の中だけで動いています", self.refdes) };
        let num = |x: f64| {
            let d = 10f64.powf(2.0 - x.abs().max(1e-12).log10().floor());
            crate::format_value((x * d).round() / d)
        };
        let end = match self.level() {
            Some(RatingLevel::Over) => "超えています。壊れるおそれがあります",
            Some(RatingLevel::Caution) => "余裕が少ないです",
            None => "余裕があります",
        };
        format!(
            "{} が、{} {}V・{}A を通って {} の間、安全動作領域 (SOA) の DC の線の外にいます。許される時間の {:.0} % を使い、{end}",
            self.refdes,
            self.what,
            num(w.v),
            num(w.i),
            crate::format_time(w.to - w.from),
            100.0 * w.used
        )
    }
}

/// What to do about it.
pub const SOA_HINT: &str = "トランジスタに高い電圧がかかったまま、大きな電流が流れています。電圧が高いほど、流してよい電流と時間は減ります。時間を短くする (ゲートを速く動かす)、電流を減らす (コンデンサを小さくする・抵抗を直列に入れる)、安全動作領域の広い部品 (DC の線がある、リニア用) に替える、のどれかで減らします。";

/// The report: the transistors with a graph, the worst first, and the ones without.
#[derive(Clone, Debug, Default)]
pub struct SoaReport {
    pub parts: Vec<SoaPart>,
    pub without: Vec<String>,
}

/// The transistor inside part `refdes`: its voltage and current over the run, both positive while it conducts forward.
fn trace(c: &Circuit, tr: &TranResult, refdes: &str) -> Option<(&'static str, Vec<f64>, Vec<f64>)> {
    let e = crate::ratings::main_element_names(refdes).iter().find_map(|n| c.elements.iter().find(|e| e.name() == n))?;
    let (what, a, b) = match e {
        Element::Mosfet { d, s, .. } => ("Vds", *d, *s),
        Element::Bjt { c, e, .. } => ("Vce", *c, *e),
        _ => return None,
    };
    let node = |k: usize| if k == 0 { Some(vec![0.0; tr.time.len()]) } else { tr.signal(&format!("V({})", c.names[k])).map(|s| s.values.clone()) };
    let (va, vb) = (node(a)?, node(b)?);
    let i = &tr.signal(&format!("I({})", e.name()))?.values;
    // current against the voltage (a P-channel part has both negative; a body diode has them opposed, and is not this check's)
    let (mut v, mut amps) = (vec![], vec![]);
    for k in 0..tr.time.len() {
        let u = va[k] - vb[k];
        let forward = u * i[k] > 0.0;
        v.push(u.abs());
        amps.push(if forward { i[k].abs() } else { 0.0 });
    }
    Some((what, v, amps))
}

/// Adds up the time outside the DC line, and keeps the stretch that used most.
fn expose(t: &[f64], v: &[f64], i: &[f64], r: &SoaRating, k: f64) -> Option<Exposure> {
    let mut worst: Option<Exposure> = None;
    let mut now: Option<Exposure> = None;
    let mut inside = 0.0;
    let mut before = t.first().map_or(f64::INFINITY, |_| r.allowed(v[0], i[0], k));
    for n in 1..t.len() {
        let dt = t[n] - t[n - 1];
        let allowed = r.allowed(v[n], i[n], k);
        let rate = 0.5 * (1.0 / before.max(1e-15) + 1.0 / allowed.max(1e-15));
        before = allowed;
        if rate <= 0.0 {
            inside += dt;
            if now.is_some_and(|e| inside > e.to - e.from) {
                now = None;
            }
            continue;
        }
        inside = 0.0;
        let e = now.get_or_insert(Exposure { from: t[n - 1], allowed: f64::INFINITY, ..Default::default() });
        e.to = t[n];
        e.used += rate * dt;
        if allowed < e.allowed {
            (e.allowed, e.v, e.i, e.at) = (allowed, v[n], i[n], t[n]);
        }
        if worst.is_none_or(|w| e.used > w.used) {
            worst = Some(*e);
        }
    }
    worst
}

/// Every point that moved by a fiftieth of a decade from the one kept before it.
fn thin(v: &[f64], i: &[f64]) -> Vec<[f64; 2]> {
    let lg = |x: f64| x.max(1e-6).log10();
    let mut out: Vec<[f64; 2]> = vec![];
    for (v, i) in v.iter().zip(i) {
        if out.last().is_none_or(|p| (lg(p[0]) - lg(*v)).abs().max((lg(p[1]) - lg(*i)).abs()) > 0.02) {
            out.push([*v, *i]);
        }
    }
    // a converter goes round the same loop thousands of times
    let step = out.len().div_ceil(20_000).max(1);
    out.into_iter().step_by(step).collect()
}

/// Every transistor of the schematic along the run `tr`, which started with the junctions at `temp_c`.
pub fn soa_check(sch: &Schematic, c: &Circuit, tr: &TranResult, temp_c: f64) -> SoaReport {
    let mut out = SoaReport::default();
    for comp in &sch.flat().components {
        let Some((what, v, i)) = trace(c, tr, &comp.refdes) else { continue };
        let ratings = comp.custom.as_ref().and_then(|s| s.ratings.as_ref());
        let Some((rating, dc_from_power)) = ratings.and_then(|r| r.soa.as_ref().map(|s| s.with_dc(r.p_max))) else {
            out.without.push(comp.refdes.clone());
            continue;
        };
        let derate = rating.derate(temp_c);
        let worst = expose(&tr.time, &v, &i, &rating, derate);
        out.parts.push(SoaPart { refdes: comp.refdes.clone(), what, rating, dc_from_power, derate, path: thin(&v, &i), worst });
    }
    out.parts.sort_by(|a, b| b.used().total_cmp(&a.used()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sch_core::soa::SoaCurve;

    fn rating() -> SoaRating {
        let line = |t: f64, p: f64| SoaCurve { t, points: vec![[1.0, p], [100.0, p / 100.0]] };
        SoaRating { curves: vec![line(1e-3, 300.0), line(1e-2, 100.0), line(0.0, 10.0)], tj: 175.0, from: String::new() }
    }

    #[test]
    fn the_share_of_the_time_adds_up_over_a_pulse() {
        // 100 W for 5 ms: half of the 10 ms allowed; then rest
        let t: Vec<f64> = (0..=2000).map(|k| k as f64 * 1e-5).collect();
        let i: Vec<f64> = t.iter().map(|t| if (1e-3..6e-3).contains(t) { 2.0 } else { 0.0 }).collect();
        let v = vec![50.0; t.len()];
        let w = expose(&t, &v, &i, &rating(), 1.0).unwrap();
        assert!((w.used - 0.5).abs() < 0.01 && (w.to - w.from - 5e-3).abs() < 3e-5 && w.v == 50.0, "{w:?}");
        // the same twice with a short rest between adds up; after a rest as long as the pulse it starts again
        let pulses = |gap: f64| -> f64 {
            let i: Vec<f64> = t.iter().map(|t| if (1e-3..4e-3).contains(t) || (4e-3 + gap..7e-3 + gap).contains(t) { 2.0 } else { 0.0 }).collect();
            expose(&t, &v, &i, &rating(), 1.0).unwrap().used
        };
        assert!((pulses(1e-3) - 0.6).abs() < 0.01 && (pulses(5e-3) - 0.3).abs() < 0.01);
        // inside the DC line for good: nothing
        assert_eq!(expose(&t, &v, &vec![0.1; t.len()], &rating(), 1.0), None);
    }
}
