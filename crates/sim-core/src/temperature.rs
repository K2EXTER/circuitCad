//! Circuit temperature. The solver itself runs at the nominal 27 °C (kT/q = 25.865 mV); a different
//! temperature is applied by rewriting the semiconductor models, so every analysis (DC, transient,
//! AC) picks it up without knowing about temperature:
//!
//! * diodes / BJTs: the saturation current grows steeply with temperature (the reason a silicon
//!   junction drops about 2 mV less per °C), `n` is scaled so that `n·VT` equals `n·kT/q` at the
//!   new temperature, and the current gain `bf` rises slowly;
//! * MOSFETs: the mobility falls (`kp ∝ T^-1.5`) and the threshold shrinks by about 2 mV per °C.
//!
//! Resistors, capacitors and inductors keep their value unless they carry `TC1` / `TC2` (library parts made
//! from a data sheet do; see `Circuit::tempcos`): the value is then scaled by `1 + tc1·ΔT + tc2·ΔT²`.

use crate::circuit::{Circuit, Element};
use crate::dc::{dc_op, SimError};
use crate::dcsweep::{DcSweepResult, DcSweepSignal};

/// Temperature the models are specified at.
pub const T_NOM_C: f64 = 27.0;
const K_OVER_Q: f64 = 8.617333e-5; // V/K

impl Circuit {
    /// A copy of the circuit whose semiconductors behave as at `temp_c` degrees Celsius.
    pub fn at_temperature(&self, temp_c: f64) -> Circuit {
        self.at_temperatures(temp_c, &[])
    }

    /// Like `at_temperature`, but the elements named in `own` (element name, °C) are at their own temperature instead of `base`: a part that
    /// warms itself is hotter than the air around it.
    pub fn at_temperatures(&self, base: f64, own: &[(String, f64)]) -> Circuit {
        let mut c = self.clone();
        let tcs = std::mem::take(&mut c.tempcos);
        for e in &mut c.elements {
            let temp = own.iter().find(|(n, _)| n == e.name()).map_or(base, |x| x.1);
            retemper(e, temp, &tcs);
        }
        c.tempcos = tcs;
        c
    }
}

/// One element rewritten for the temperature `temp_c` (see the module comment).
pub(crate) fn retemper(e: &mut Element, temp_c: f64, tcs: &[(String, f64, f64)]) {
    if (temp_c - T_NOM_C).abs() < 1e-9 {
        return;
    }
    let (t, tn) = (temp_c + 273.15, T_NOM_C + 273.15);
    let ratio = t / tn;
    let vt = K_OVER_Q * t;
    // saturation current of a junction with emission coefficient n, band gap eg and temperature exponent xti
    let is_at = |is: f64, n: f64, xti: f64, eg: f64| is * ratio.powf(xti / n) * ((eg / (n * vt)) * (ratio - 1.0)).exp();
    let d_t = temp_c - T_NOM_C;
    let scale = |name: &str| tcs.iter().find(|(n, _, _)| n == name).map_or(1.0, |(_, a, b)| (1.0 + a * d_t + b * d_t * d_t).max(0.01));
    match e {
        Element::Resistor { name, r, .. } => *r *= scale(name),
        Element::Capacitor { name, c: cap, .. } => *cap *= scale(name),
        Element::Inductor { name, l, .. } => *l *= scale(name),
        Element::Diode { model, .. } => {
            model.is = is_at(model.is, model.n, model.xti, model.eg);
            model.isr = is_at(model.isr, model.nr, model.xti, model.eg);
            model.n *= ratio;
            model.nr *= ratio;
        }
        Element::Bjt { model, .. } => {
            model.is = is_at(model.is, model.nf, model.xti, model.eg);
            model.ise = is_at(model.ise, model.ne, model.xti, model.eg);
            model.isc = is_at(model.isc, model.nc, model.xti, model.eg);
            model.bf *= ratio.powf(model.xtb);
            model.nf *= ratio;
            model.nr *= ratio;
            model.ne *= ratio;
            model.nc *= ratio;
        }
        Element::Mosfet { model, .. } if !model.jfet => {
            model.kp *= ratio.powf(-1.5);
            // the threshold falls 2 mV/°C in the n-channel orientation; an enhancement device stays one
            let shrink = 0.002 * (temp_c - T_NOM_C);
            let vt = model.vt_n();
            let vt = if vt > 0.0 { (vt - shrink).max(0.05) } else { vt - shrink };
            model.vto = if model.pmos { -vt } else { vt };
        }
        Element::BSource { expr, .. } => *expr = expr.at_temperature(temp_c),
        Element::ChargeCap { q, .. } => *q = q.at_temperature(temp_c),
        _ => {}
    }
}

/// DC operating point at every temperature from `t0` to `t1` (inclusive, `step` apart). The
/// result has the same shape as a DC sweep, with the temperature (°C) as the x axis.
pub fn temp_sweep(circuit: &Circuit, t0: f64, t1: f64, step: f64) -> Result<DcSweepResult, SimError> {
    if !(t0.is_finite() && t1.is_finite() && step.is_finite()) || step <= 0.0 || t1 < t0 {
        return Err(SimError::Invalid("温度の開始・終了・刻みを確認してください (開始 ≦ 終了、刻み > 0)".into()));
    }
    let n = ((t1 - t0) / step + 1e-9).floor() as usize + 1;
    if n > 2_000 {
        return Err(SimError::Invalid("点数が多すぎます。刻みを大きくしてください".into()));
    }
    let mut signals: Vec<DcSweepSignal> = vec![];
    let mut warnings = vec![];
    let mut xs = vec![];
    for k in 0..n {
        let temp = t0 + step * k as f64;
        let r = dc_op(&circuit.at_temperature(temp)).map_err(|e| match e {
            SimError::NoConvergence => SimError::Invalid(format!("{temp} ℃ で収束しませんでした")),
            other => other,
        })?;
        if k == 0 {
            warnings = r.warnings.clone();
            for (name, _) in r.voltages.iter().filter(|(name, _)| name != "GND") {
                signals.push(DcSweepSignal { name: format!("V({name})"), unit: "V", values: vec![] });
            }
            for el in &r.elements {
                signals.push(DcSweepSignal { name: format!("I({})", el.name), unit: "A", values: vec![] });
            }
        }
        for sg in signals.iter_mut() {
            let v = if let Some(name) = sg.name.strip_prefix("V(").and_then(|x| x.strip_suffix(')')) {
                r.voltage(name)
            } else {
                sg.name.strip_prefix("I(").and_then(|x| x.strip_suffix(')')).and_then(|name| r.element(name)).map(|el| el.current)
            };
            sg.values.push(v.unwrap_or(f64::NAN));
        }
        xs.push(temp);
    }
    Ok(DcSweepResult { source: "温度".into(), x: xs, signals, warnings })
}
