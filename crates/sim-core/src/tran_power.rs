//! What a part takes in during a transient run, worked out after the run from the waveforms it already recorded: its power at each
//! moment (`part_power`, the sum over the elements of the part's model), numbers over a window of time (`window`: mean, rms, the
//! integral, the energy of a power, the I²t of a current), and the temperature its junction reaches (`junction_temperature`): the
//! power through the thermal impedance of the part (the data sheet's Zth when the part has one, else an estimate from its package).

use crate::circuit::{Circuit, Element};
use crate::tran::TranResult;

/// The power `refdes` takes in at each recorded moment (W): over the elements of the part (the part itself, or `refdes.*` inside its
/// model), the voltage across each resistor, diode, transistor and switch times its current. Capacitors and inductors store energy
/// rather than turn it to heat and are left out, so are sources, but for the behavioural current source of a part with two terminals
/// that lies right between them (a current regulating diode: it is the part itself). `None` when a voltage or a current it needs was not recorded
/// (a run that kept only its probes) or the part has no such element.
pub fn part_power(c: &Circuit, tr: &TranResult, refdes: &str) -> Option<Vec<f64>> {
    let n = tr.time.len();
    let zeros = vec![0.0; n];
    let node = |i: usize| -> Option<&[f64]> {
        if i == 0 {
            return Some(&zeros);
        }
        tr.signal(&format!("V({})", c.names.get(i)?)).map(|s| s.values.as_slice())
    };
    let inner = format!("{refdes}.");
    let mut total = vec![0.0; n];
    let mut any = false;
    let own: Vec<&Element> = c.elements.iter().filter(|e| e.name() == refdes || (e.name().starts_with(&inner) && !crate::is_board_wiring(e.name()))).collect();
    let is_inner = |i: usize| i != 0 && c.names.get(i).is_some_and(|n| n.starts_with(&inner));
    let mut outer: Vec<usize> = own.iter().flat_map(|e| e.nodes()).filter(|&i| !is_inner(i)).collect();
    outer.sort_unstable();
    outer.dedup();
    for e in own {
        let (a, b) = match e {
            Element::Resistor { a, b, .. } | Element::Switch { a, b, .. } => (*a, *b),
            Element::Diode { a, k, .. } => (*a, *k),
            Element::Mosfet { d, s, .. } => (*d, *s),
            Element::Bjt { c, e, .. } => (*c, *e),
            Element::BSource { p, n, voltage: false, .. } if outer.len() == 2 && !is_inner(*p) && !is_inner(*n) => (*p, *n),
            _ => continue,
        };
        let (va, vb, i) = (node(a)?, node(b)?, tr.signal(&format!("I({})", e.name()))?);
        for k in 0..n {
            total[k] += (va[k] - vb[k]) * i.values[k];
        }
        any = true;
    }
    any.then(|| total.into_iter().map(|p| p.max(0.0)).collect())
}

/// `P(refdes)` for every transistor of the schematic (a part whose main element is a MOSFET or a bipolar transistor), as signals
/// beside the run's own: what the waveform window offers to show (the power a switch takes in while it turns on, a shoot-through).
pub fn transistor_power_signals(sch: &sch_core::Schematic, c: &Circuit, tr: &TranResult) -> Vec<crate::tran::Signal> {
    let flat = sch.flat();
    flat.components
        .iter()
        .filter(|comp| {
            crate::ratings::main_element_names(&comp.refdes)
                .iter()
                .find_map(|n| c.elements.iter().find(|e| e.name() == n))
                .is_some_and(|e| matches!(e, Element::Mosfet { .. } | Element::Bjt { .. }))
        })
        .filter_map(|comp| part_power(c, tr, &comp.refdes).map(|values| crate::tran::Signal { name: format!("P({})", comp.refdes), unit: "W", values }))
        .collect()
}

/// A signal over a window of time: its mean, rms, largest size, the integral (V·s, the charge of a current in C, the energy of a
/// power in J) and the integral of its square (a current's I²t in A²s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub from: f64,
    pub to: f64,
    pub mean: f64,
    pub rms: f64,
    pub peak: f64,
    pub integral: f64,
    pub square_integral: f64,
}

/// `values` over `[t0, t1]` (clipped to the run), by the trapezoid rule on the samples; `None` when the window holds no time.
pub fn window(time: &[f64], values: &[f64], t0: f64, t1: f64) -> Option<Window> {
    if time.len() < 2 || values.len() != time.len() {
        return None;
    }
    let (from, to) = (t0.max(time[0]), t1.min(time[time.len() - 1]));
    if !(to > from) {
        return None;
    }
    let (mut sum, mut sq, mut peak) = (0.0, 0.0, 0.0f64);
    for k in 1..time.len() {
        let (a, b) = (time[k - 1].max(from), time[k].min(to));
        if b <= a || time[k] <= time[k - 1] {
            continue;
        }
        let lerp = |x: f64| values[k - 1] + (values[k] - values[k - 1]) * (x - time[k - 1]) / (time[k] - time[k - 1]);
        let (va, vb) = (lerp(a), lerp(b));
        sum += 0.5 * (va + vb) * (b - a);
        // the square of a straight piece, exactly
        sq += (va * va + va * vb + vb * vb) / 3.0 * (b - a);
        peak = peak.max(va.abs()).max(vb.abs());
    }
    let span = to - from;
    Some(Window { from, to, mean: sum / span, rms: (sq / span).sqrt(), peak, integral: sum, square_integral: sq })
}

/// Where the thermal impedance of a part came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThermalSource {
    /// The data sheet's transient thermal impedance (`PartRatings::zth`).
    DataSheet,
    /// The package's usual figures (`package_thermal`): an estimate.
    Package,
}

/// How slowly a package warms: a scale on the time constants of its thermal impedance (a SOT-23's die and leads warm in a fraction
/// of a TO-220's time).
fn package_scale(footprint: &str) -> f64 {
    let f = footprint.to_ascii_uppercase();
    let has = |k: &str| f.contains(k);
    if has("TO-247") || has("TO-3P") || has("TO-264") {
        4.0
    } else if has("TO-220") || has("TO-263") || has("D2PAK") {
        2.0
    } else if has("TO-252") || has("DPAK") || has("TO-251") || has("IPAK") {
        1.0
    } else if has("TO-92") || has("TO-18") {
        0.5
    } else if has("SOT-23") || has("SOT-323") || has("SC-70") || has("SOT-523") || has("SOT-563") || has("SOT-363") {
        0.3
    } else {
        0.7
    }
}

/// The thermal impedance of a part from the junction to the air as Foster stages `[R K/W, τ s]` (the temperature a power step brings
/// is `P · Σ R (1 − e^(−t/τ))`), and where it came from. `ja` is its whole θ to the air (K/W), `jc` its θ to the case when known.
/// The data sheet's Zth (junction to case, `zth`) when the part has one, with one slow stage for the case to the air; else the usual
/// shape of a discrete package's curve (the die in about 0.1 ms, the case in a few ms, the leads and the board in tenths of a second,
/// the air in tens of seconds) scaled to `ja` and `jc`, with time constants by the package's size.
pub fn package_thermal(footprint: &str, ja: f64, jc: Option<f64>, zth: &[[f64; 2]]) -> (Vec<[f64; 2]>, ThermalSource) {
    let scale = package_scale(footprint);
    let slow_tau = 30.0 * scale;
    if !zth.is_empty() {
        let mut stages = zth.to_vec();
        let zjc: f64 = stages.iter().map(|s| s[0]).sum();
        stages.push([(ja - zjc).max(0.0), slow_tau]);
        return (stages, ThermalSource::DataSheet);
    }
    // shares of θJA: two stages for the die and the case (θJC), two for the leads, the board and the air
    let (fast, slow) = ([[0.01, 1e-4 * scale], [0.04, 2e-3 * scale]], [[0.15, 0.05 * scale], [0.80, slow_tau]]);
    let (kf, ks) = match jc.filter(|t| *t > 0.0 && *t < ja) {
        Some(jc) => (jc / 0.05, (ja - jc) / 0.95),
        None => (ja, ja),
    };
    let stages = fast.iter().map(|s| [s[0] * kf, s[1]]).chain(slow.iter().map(|s| [s[0] * ks, s[1]])).collect();
    (stages, ThermalSource::Package)
}

/// The junction temperature at each recorded moment (°C) for the power `p` through the Foster stages, from `ambient`. The run is
/// taken to start warm with the power it starts at (the operating point it starts from has been on a long time); each step holds the
/// power of its two ends' mean.
pub fn junction_temperature(time: &[f64], p: &[f64], stages: &[[f64; 2]], ambient: f64) -> Vec<f64> {
    let Some(p0) = p.first() else { return vec![] };
    let mut rise: Vec<f64> = stages.iter().map(|s| s[0] * p0).collect();
    let mut out = Vec::with_capacity(time.len());
    out.push(ambient + rise.iter().sum::<f64>());
    for k in 1..time.len().min(p.len()) {
        let dt = (time[k] - time[k - 1]).max(0.0);
        let pk = 0.5 * (p[k] + p[k - 1]);
        for (r, s) in rise.iter_mut().zip(stages) {
            let a = if s[1] > 0.0 { (-dt / s[1]).exp() } else { 0.0 };
            *r = *r * a + pk * s[0] * (1.0 - a);
        }
        out.push(ambient + rise.iter().sum::<f64>());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_gives_the_mean_the_rms_and_the_integrals() {
        let t = [0.0, 1.0, 2.0, 3.0];
        let v = [0.0, 2.0, 2.0, 0.0];
        let w = window(&t, &v, 0.0, 3.0).unwrap();
        assert!((w.integral - 4.0).abs() < 1e-12, "{w:?}");
        // ∫ v² = 4/3 + 4 + 4/3
        assert!((w.square_integral - 20.0 / 3.0).abs() < 1e-12, "{w:?}");
        assert!((w.mean - 4.0 / 3.0).abs() < 1e-12 && w.peak == 2.0);
        // clipped to the run, and inside one sample pair
        let w = window(&t, &v, 0.5, 0.75).unwrap();
        assert!((w.integral - 0.25 * 1.25).abs() < 1e-12, "{w:?}");
        assert!(window(&t, &v, 5.0, 6.0).is_none());
    }

    #[test]
    fn a_power_step_warms_the_junction_along_its_stages() {
        // one stage of 10 K/W, 1 s: after 1 s of 10 W the junction is 100·(1 − 1/e) K above the air
        let t: Vec<f64> = (0..=1000).map(|k| k as f64 * 1e-3).collect();
        let mut p = vec![10.0; t.len()];
        p[0] = 0.0;
        let tj = junction_temperature(&t, &p, &[[10.0, 1.0]], 25.0);
        assert!((tj[1000] - 25.0 - 100.0 * (1.0 - (-1.0f64).exp())).abs() < 0.1, "{}", tj[1000]);
        // started warm: a steady power stays at its steady temperature
        let tj = junction_temperature(&t, &[5.0; 1001], &[[10.0, 1.0], [2.0, 1e-3]], 25.0);
        assert!(tj.iter().all(|x| (x - 85.0).abs() < 1e-9));
    }

    #[test]
    fn the_package_sets_the_heat_path_unless_the_data_sheet_gives_it() {
        let (dpak, src) = package_thermal("TO-252-2", 90.0, None, &[]);
        assert_eq!(src, ThermalSource::Package);
        assert!((dpak.iter().map(|s| s[0]).sum::<f64>() - 90.0).abs() < 1e-9);
        // a 100 µs pulse sees about a K/W of a DPAK, the whole of it only after minutes
        let z = |st: &[[f64; 2]], t: f64| st.iter().map(|s| s[0] * (1.0 - (-t / s[1]).exp())).sum::<f64>();
        assert!(z(&dpak, 1e-4) > 0.3 && z(&dpak, 1e-4) < 3.0, "{}", z(&dpak, 1e-4));
        assert!(z(&dpak, 1.0) < 30.0 && z(&dpak, 600.0) > 89.0);
        // θJC sets the fast stages
        let (to220, _) = package_thermal("TO-220-3", 62.0, Some(2.0), &[]);
        assert!((to220[0][0] + to220[1][0] - 2.0).abs() < 1e-9 && (to220.iter().map(|s| s[0]).sum::<f64>() - 62.0).abs() < 1e-9);
        // the data sheet's Zth, with the rest of θJA as a slow stage
        let (st, src) = package_thermal("TO-220-3", 50.0, None, &[[0.5, 1e-3], [1.0, 0.05]]);
        assert_eq!(src, ThermalSource::DataSheet);
        assert_eq!(st.len(), 3);
        assert!((st[2][0] - 48.5).abs() < 1e-9);
    }
}
