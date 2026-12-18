//! A transient run whose transistors warm themselves as it goes: every MOSFET and bipolar transistor of the schematic takes in its power
//! (`tran_power::part_power`), which goes through its thermal impedance (the data sheet's Zth stages, or the package's guess, as the
//! rating check uses: `tran_power::package_thermal`) to a junction temperature, and that temperature goes back into the transistor's
//! model (`TranRun::set_device_temperature`, the rules of `temperature.rs`: a MOSFET's threshold and mobility, a BJT's saturation
//! current and gain). A hot MOSFET has a higher on-resistance and a lower saturation current, so a shoot-through or a short eases a
//! little as the die heats; a bipolar transistor without emitter resistance takes more current hot (the start of thermal runaway).
//!
//! The run is solved in pieces (`CHUNKS` of the run, shorter where the fastest thermal stage needs it); within a piece the model's
//! temperature is that of the piece's start, and the junction follows the power sample by sample. The temperatures are recorded as
//! signals `T(Q1)` in °C. The junctions start at the surroundings' temperature (the circuit just switched on).

use crate::circuit::{Circuit, Element};
use crate::dc::SimError;
use crate::tran::{Signal, TranResult, TranRun, TranSettings};
use sch_core::Schematic;

/// The run is cut into at least this many pieces.
pub const CHUNKS: usize = 400;

/// A transistor that warms: its reference, the transistor elements of its model, its thermal stages `[R K/W, τ s]`.
#[derive(Clone, Debug, PartialEq)]
pub struct ThermalPart {
    pub refdes: String,
    pub elements: Vec<String>,
    pub stages: Vec<[f64; 2]>,
}

/// Every transistor of the schematic (a part whose main element is a MOSFET or a BJT), with the stages the rating check uses.
pub fn thermal_parts(sch: &Schematic, c: &Circuit) -> Vec<ThermalPart> {
    let flat = sch.flat();
    flat.components
        .iter()
        .filter(|comp| {
            crate::ratings::main_element_names(&comp.refdes)
                .iter()
                .find_map(|n| c.elements.iter().find(|e| e.name() == n))
                .is_some_and(|e| matches!(e, Element::Mosfet { .. } | Element::Bjt { .. }))
        })
        .map(|comp| {
            let prefix = format!("{}.", comp.refdes);
            let elements = c
                .elements
                .iter()
                .filter(|e| matches!(e, Element::Mosfet { .. } | Element::Bjt { .. }) && (e.name() == comp.refdes || e.name().starts_with(&prefix)))
                .map(|e| e.name().to_string())
                .collect();
            let ratings = comp.custom.as_ref().and_then(|s| s.ratings.as_ref());
            let zth = ratings.map(|x| x.zth.as_slice()).unwrap_or(&[]);
            let jc = crate::theta_jc(comp);
            let (stages, _) = crate::tran_power::package_thermal(&comp.footprint_name(), crate::own_theta(comp), (!jc.1).then_some(jc.0), zth);
            ThermalPart { refdes: comp.refdes.clone(), elements, stages }
        })
        .filter(|p| !p.elements.is_empty() && !p.stages.is_empty())
        .collect()
}

/// The run of `c` with its transistors warming themselves from `ambient` (°C). The answer is the usual transient result with a
/// `T(REF)` signal (°C) for each transistor.
pub fn transient_thermal(sch: &Schematic, c: &Circuit, s: &TranSettings, ambient: f64) -> Result<TranResult, SimError> {
    let parts = thermal_parts(sch, c);
    if parts.is_empty() {
        return crate::transient(c, s);
    }
    // a piece no longer than a third of the fastest stage (and at most 20 000 pieces: a 10 µs stage in a 1 s run is still followed
    // sample by sample; only the model's temperature lags)
    let fastest = parts.iter().flat_map(|p| p.stages.iter().map(|st| st[1])).fold(f64::INFINITY, f64::min);
    let piece = (s.tstop / CHUNKS as f64).min((fastest / 3.0).max(s.tstop / 20_000.0));
    let mut run = TranRun::start(c, s, None)?;
    let mut full = run.drain();
    // the stages' rises (K): the junctions start at the surroundings' temperature, as when the circuit is switched on (the operating
    // point's power held for ever would put a shorted part at thousands of degrees before the run begins)
    let power_of = |tr: &TranResult, p: &ThermalPart| crate::tran_power::part_power(c, tr, &p.refdes).unwrap_or_else(|| vec![0.0; tr.time.len()]);
    let mut rises: Vec<Vec<f64>> = parts.iter().map(|p| vec![0.0; p.stages.len()]).collect();
    let mut temps: Vec<Vec<f64>> = rises.iter().map(|r| vec![ambient + r.iter().sum::<f64>(); full.time.len()]).collect();
    let mut last_p: Vec<f64> = parts.iter().map(|p| power_of(&full, p).last().copied().unwrap_or(0.0).max(0.0)).collect();
    let mut last_t = full.time.last().copied().unwrap_or(0.0);
    let set = |run: &mut TranRun, k: usize, t: f64| {
        for e in &parts[k].elements {
            run.set_device_temperature(c, e, t);
        }
    };
    for (k, t) in temps.iter().enumerate() {
        set(&mut run, k, *t.last().unwrap_or(&ambient));
    }
    while run.time() < s.tstop * (1.0 - 1e-12) {
        let next = (run.time() + piece).min(s.tstop);
        run.advance_to(next)?;
        let chunk = run.drain();
        if chunk.time.is_empty() {
            break;
        }
        let powers: Vec<Vec<f64>> = parts.iter().map(|p| power_of(&chunk, p)).collect();
        for (i, &t) in chunk.time.iter().enumerate() {
            let dt = (t - last_t).max(0.0);
            for (k, p) in parts.iter().enumerate() {
                let now = powers[k][i].max(0.0);
                let pw = 0.5 * (last_p[k] + now);
                for (r, st) in rises[k].iter_mut().zip(&p.stages) {
                    let a = (-dt / st[1]).exp();
                    *r = *r * a + st[0] * pw * (1.0 - a);
                }
                temps[k].push(ambient + rises[k].iter().sum::<f64>());
                last_p[k] = now;
            }
            last_t = t;
        }
        for k in 0..parts.len() {
            set(&mut run, k, *temps[k].last().unwrap());
        }
        full.time.extend(chunk.time);
        for (a, b) in full.signals.iter_mut().zip(chunk.signals) {
            a.values.extend(b.values);
        }
    }
    let end = run.finish();
    full.warnings = end.warnings;
    full.retries = end.retries;
    full.rejected = end.rejected;
    full.timing = end.timing;
    for (p, t) in parts.iter().zip(temps) {
        full.signals.push(Signal { name: format!("T({})", p.refdes), unit: "°C", values: t });
    }
    Ok(full)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PJD1NA60A held at 30 V with its gate at 10 V: 1.85 A (55 W) cold. As its die heats over 20 ms (to about 100 °C) the saturation
    /// current falls to about 1.36 A (the mobility), and its junction is recorded; the cold run keeps its first current.
    #[test]
    fn a_mosfet_held_in_saturation_takes_less_current_as_it_heats() {
        let s: Schematic = serde_json::from_str(include_str!("../../../docs/examples/gate_leak.schjson")).unwrap();
        // the sample's low MOSFET alone: its gate driven hard, its drain on a 30 V source through 0.1 Ω
        let mut c = crate::from_schematic(&s).unwrap();
        let q2 = c.elements.iter().position(|e| e.name() == "V3").unwrap();
        if let Element::VSource { wave, .. } = &mut c.elements[q2] {
            *wave = crate::waveform::Waveform::Dc(10.0);
        }
        // the 100 V rail to 30 V, and the high MOSFET kept off: Q1's drive source at 0
        for e in &mut c.elements {
            match e {
                Element::VSource { name, wave, .. } if name == "V1" => *wave = crate::waveform::Waveform::Dc(30.0),
                Element::VSource { name, wave, .. } if name == "V4" => *wave = crate::waveform::Waveform::Dc(0.0),
                _ => {}
            }
        }
        // the switch node straight onto the rail through 0.1 Ω (a short), so that Q2 holds 30 V
        let (hv, sw) = (c.find_node("HV").unwrap(), c.find_node("SW").unwrap());
        c.elements.push(Element::Resistor { name: "RSHORT".into(), a: hv, b: sw, r: 0.1 });
        let set = TranSettings { tstop: 20e-3, tstep: 20e-6, uic: false };
        let hot = transient_thermal(&s, &c, &set, crate::T_NOM_C).unwrap();
        let cold = crate::transient(&c, &set).unwrap();
        let i = |tr: &TranResult| tr.signal("I(RSHORT)").unwrap().values.iter().map(|x| x.abs()).collect::<Vec<f64>>();
        let (ih, ic) = (i(&hot), i(&cold));
        let tj = hot.signal("T(Q2)").unwrap().values.clone();
        assert_eq!(tj.len(), hot.time.len());
        // 55 W for 20 ms through the TO-252's Zth: about 100 °C, and the current down by a quarter (the mobility, (T/T0)^-1.5)
        assert!((80.0..130.0).contains(tj.last().unwrap()), "Tj at the end {}", tj.last().unwrap());
        assert!((ic[ic.len() - 1] / ic[1] - 1.0).abs() < 0.02, "the cold run keeps its current: {} → {}", ic[1], ic[ic.len() - 1]);
        assert!((0.65..0.85).contains(&(ih[ih.len() - 1] / ih[1])), "hot: {} → {} A", ih[1], ih[ih.len() - 1]);
    }
}
