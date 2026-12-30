//! M3: the measuring of a voltage reference's and a SET-pin LDO's model (`part_lib::fit::reference`, `setldo`).

use super::{Measured, res, vdc};
use crate::value::format_value as si;
use crate::*;

/// What to measure a reference with (`.subckt NAME vin gnd vout [nr] [temp]`).
pub struct ReferenceTest {
    /// Its nominal output (V) and the input the table is at.
    pub vout: f64,
    pub vin0: f64,
    /// The model has an NR pin (left open) and a TEMP pin.
    pub nr: bool,
    pub temp_pin: bool,
    /// The load the regulation and the dropout are taken at (A), and the dropout expected there (V).
    pub load: f64,
    pub expected_dropout: f64,
    /// The band of the noise (Hz); the same frequency twice: the density there.
    pub noise_band: (f64, f64),
    /// Also the 0.1 to 10 Hz noise.
    pub noise_lf: bool,
}

/// The total noise of V(out) over a band (V rms), or its density (V/√Hz) when both ends are the same.
fn noise_of(c: &Circuit, (lo, hi): (f64, f64)) -> Option<f64> {
    let st = NoiseSettings { sweep: AcSettings { fstart: lo, fstop: hi, sweep: AcSweep::Decade(20) }, output: "out".into(), output_ref: None, input: None, temp_c: 26.85 };
    let r = noise_analysis(c, &st).ok()?;
    if hi > lo { Some(crate::noise::integrate_psd(&r.freq, &r.out_psd).sqrt()) } else { r.out_psd.first().map(|p| p.sqrt()) }
}

fn band_text((lo, hi): (f64, f64)) -> String {
    if hi > lo { format!("{}〜{} Hz", si(lo), si(hi)) } else { format!("{} Hz の密度", si(lo)) }
}

/// "vout", "line" (ppm/V), "load_src" and "load_snk" (ppm/mA), "iq", "dropout", "isc_src", "isc_snk", "noise", "noise_lf" (V p-p),
/// "temp_pin" (V).
pub fn reference(name: &str, text: &str, t: &ReferenceTest) -> Result<Vec<Measured>, String> {
    // the output loaded with `load` A (sinking when negative), or held at a voltage by VS
    let build = |vin: f64, load: f64, held: Option<f64>| -> Result<Circuit, String> {
        let mut c = Circuit::new();
        let (vi, out) = (c.node("in"), c.node("out"));
        let mut pins = vec![vi, 0, out];
        if t.nr {
            pins.push(c.node("nr"));
        }
        if t.temp_pin {
            pins.push(c.node("temp"));
        }
        add_subckt_instance(&mut c, "U1", name, text, &pins)?;
        vdc(&mut c, "VIN", vi, 0, vin);
        if t.nr {
            // (an open pin: only to give it a way to ground)
            let n = c.node("nr");
            res(&mut c, "RNR", n, 0, 1e12);
        }
        if t.temp_pin {
            let n = c.node("temp");
            res(&mut c, "RT", n, 0, 1e12);
        }
        match held {
            Some(v) => vdc(&mut c, "VS", out, 0, v),
            None => c.add(Element::ISource { name: "IL".into(), from: out, to: 0, wave: Waveform::Dc(load), ac: None }),
        }
        Ok(c)
    };
    let vout = |vin: f64, load: f64| -> Option<f64> { dc_op(&build(vin, load, None).ok()?).ok()?.voltage("out") };
    let mut rows = vec![];
    let mut put = |key: &'static str, value: Option<f64>, condition: String| {
        if let Some(value) = value.filter(|v| v.is_finite()) {
            rows.push(Measured { key, value, condition });
        }
    };
    let quiet = dc_op(&build(t.vin0, 0.0, None)?).map_err(|e| e.to_string())?;
    let v0 = quiet.voltage("out").ok_or("動作点が求まりません")?;
    let vin0 = si(t.vin0);
    put("vout", Some(v0), format!("入力 {vin0} V、無負荷"));
    put("iq", quiet.element("VIN").map(|e| e.current.abs()), format!("入力 {vin0} V、無負荷"));
    put("temp_pin", quiet.voltage("temp").filter(|_| t.temp_pin), "27 ℃".into());
    put("line", vout(t.vin0 + 5.0, 0.0).map(|v| (v - v0).abs() / t.vout * 1e6 / 5.0), format!("入力 {vin0} → {} V の出力の変化", si(t.vin0 + 5.0)));
    let ma = t.load * 1e3;
    put("load_src", vout(t.vin0, t.load).map(|v| (v0 - v) / t.vout * 1e6 / ma), format!("0 → {} mA の吐き出し", si(ma)));
    put("load_snk", vout(t.vin0, -t.load).map(|v| (v - v0) / t.vout * 1e6 / ma), format!("0 → {} mA の吸い込み", si(ma)));
    let low = t.vout + t.expected_dropout * 0.8;
    put("dropout", vout(low, t.load).map(|v| low - v), format!("入力を {} V に下げ、{} mA の吐き出し", si(low), si(ma)));
    let into = |v: f64| -> Option<f64> { Some(dc_op(&build(t.vin0, 0.0, Some(v)).ok()?).ok()?.element("VS")?.current.abs()) };
    put("isc_src", into(0.0), format!("入力 {vin0} V、出力を GND に短絡"));
    put("isc_snk", into(t.vin0), format!("入力 {vin0} V、出力を入力の電圧に"));
    let c = build(t.vin0, 0.0, None)?;
    put("noise", noise_of(&c, t.noise_band), band_text(t.noise_band));
    if t.noise_lf {
        // peak to peak as 6.6 times the rms (99.9 % of the time inside)
        put("noise_lf", noise_of(&c, (0.1, 10.0)).map(|r| r * 6.6), "0.1〜10 Hz、rms × 6.6".into());
    }
    Ok(rows)
}

/// What to measure a SET-pin LDO with (`.subckt NAME in gnd out outs set [en] [pg pgfb] [ilim]`).
pub struct SetLdoTest {
    /// The SET current expected (A), to choose the resistor, and the input the table is at (V).
    pub iset: f64,
    pub vin0: f64,
    /// The dropout: at no load (V) and its growth (Ω).
    pub dropout: (f64, f64),
    /// The internal current limit: (input − output, A) twice.
    pub limits: [(f64, f64); 2],
    pub en_threshold: Option<f64>,
    pub pg: bool,
    /// The ILIM pin: (ratio, threshold), to choose its resistor.
    pub ilim_pin: Option<(f64, f64)>,
    pub noise_band: (f64, f64),
    pub iset_noise_band: (f64, f64),
}

/// How the SET-pin LDO's circuit is set up for one measurement.
struct Setup {
    vin: f64,
    vset: f64,
    load: f64,
    en: f64,
    rilim: f64,
    short: bool,
    cset: f64,
}

/// "iset", "line_iset" (A/V), "rout", "dropout", "iq", "iq_load" (at `load`: the condition says how much), "iq_off", "ilim1", "ilim2",
/// "en", "ilim_pin" (the limit the pin sets, A), "noise", "iset_noise" (A). Also returns the heavy load used.
pub fn setldo(name: &str, text: &str, t: &SetLdoTest) -> Result<(Vec<Measured>, f64), String> {
    let build = |s: &Setup| -> Result<Circuit, String> {
        let mut c = Circuit::new();
        let (vi, out, set) = (c.node("in"), c.node("out"), c.node("set"));
        let mut pins = vec![vi, 0, out, out, set];
        if t.en_threshold.is_some() {
            let en = c.node("en");
            pins.push(en);
            vdc(&mut c, "VEN", en, 0, s.en);
        }
        if t.pg {
            // PGFB at the input: no fast start-up
            let pg = c.node("pg");
            pins.extend([pg, vi]);
            res(&mut c, "RPG", pg, vi, 1e6);
        }
        if t.ilim_pin.is_some() {
            let il = c.node("ilim");
            pins.push(il);
            res(&mut c, "RILIM", il, 0, s.rilim);
        }
        add_subckt_instance(&mut c, "U1", name, text, &pins)?;
        vdc(&mut c, "VIN", vi, 0, s.vin);
        res(&mut c, "RSET", set, 0, s.vset / t.iset);
        c.add(Element::Capacitor { name: "CSET".into(), a: set, b: 0, c: s.cset });
        if s.short {
            vdc(&mut c, "VS", out, 0, 0.0);
        } else {
            // (a resistor: a current source would also be content with an output far below ground, where the limit has folded back)
            res(&mut c, "RL", out, 0, if s.load > 0.0 { s.vset / s.load } else { 1e12 });
        }
        Ok(c)
    };
    let limit_at = |d: f64| {
        let [(d1, i1), (d2, i2)] = t.limits;
        let k = if (d2 - d1).abs() > 1e-12 { (i2 - i1) / (d2 - d1) } else { 0.0 };
        (i1 + k * (d - d1)).clamp(i1.min(i2), i1.max(i2))
    };
    // half of what the part can give, and an output the table's input can still make at that load
    let heavy = 0.5 * limit_at(t.vin0);
    let drop = t.dropout.0 + t.dropout.1 * heavy;
    let light = heavy * 2e-3;
    let vset = (t.vin0 - drop - 0.2).max(0.3 * t.vin0);
    let at = Setup { vin: t.vin0, vset, load: light, en: 5.0f64.max(t.en_threshold.unwrap_or(0.0) * 2.0), rilim: 1e-3, short: false, cset: 1e-6 };
    let op = |s: &Setup| -> Option<DcResult> { dc_op(&build(s).ok()?).ok() };
    let mut rows = vec![];
    let mut put = |key: &'static str, value: Option<f64>, condition: String| {
        if let Some(value) = value.filter(|v| v.is_finite()) {
            rows.push(Measured { key, value, condition });
        }
    };
    let quiet = dc_op(&build(&at)?).map_err(|e| e.to_string())?;
    let vs0 = quiet.voltage("set").ok_or("動作点が求まりません")?;
    let rset = vset / t.iset;
    let base = format!("入力 {} V、RSET {}Ω", si(t.vin0), si(rset));
    put("iset", Some(vs0 / rset), base.clone());
    put("line_iset", op(&Setup { vin: t.vin0 + 5.0, ..at }).and_then(|r| r.voltage("set")).map(|v| (v - vs0) / rset / 5.0), format!("入力 {} → {} V", si(t.vin0), si(t.vin0 + 5.0)));
    let through = |r: &DcResult, n: &str| r.element(n).map_or(0.0, |e| e.current.abs());
    let load_of = |r: &DcResult| r.element("RL").map(|e| e.current.abs());
    // the part's own current (out of its GND pin): without the load's, and what comes out of SET and ILIM
    let supply = |r: &DcResult| Some(r.element("VIN")?.current.abs() - load_of(r)? - through(r, "RSET") - through(r, "RILIM"));
    put("iq", supply(&quiet), format!("{base}、負荷 {}A", si(light)));
    let loaded = op(&Setup { load: heavy, ..at });
    let error = |r: &DcResult| Some(r.voltage("out")? - r.voltage("set")?);
    put("rout", loaded.as_ref().and_then(|r| Some((error(&quiet)? - error(r)?) / (load_of(r)? - load_of(&quiet)?))), format!("{base}、負荷 {} → {}A", si(light), si(heavy)));
    put("iq_load", loaded.as_ref().and_then(supply), format!("{base}、負荷 {}A", si(heavy)));
    // the dropout: a high output, the input held under what the buffer needs
    let vs = 3.3f64.max(t.vin0);
    let vin = vs + 0.7 * drop;
    put("dropout", op(&Setup { vin, vset: vs, load: heavy, ..at }).and_then(|r| r.voltage("out")).map(|v| vin - v), format!("入力を {} V に下げ (設定は {} V)、負荷 {}A", si(vin), si(vs), si(heavy)));
    let short = |s: &Setup| op(s).and_then(|r| r.element("VS").map(|e| e.current.abs()));
    for (key, (d, _)) in ["ilim1", "ilim2"].into_iter().zip(t.limits) {
        put(key, short(&Setup { vin: d, vset: 1.0, short: true, ..at }), format!("入力 {} V、出力を短絡", si(d)));
    }
    if let Some((ratio, threshold)) = t.ilim_pin {
        let r = ratio * threshold / heavy;
        put("ilim_pin", short(&Setup { rilim: r, short: true, ..at }), format!("ILIM と GND の間に {}Ω、入力 {} V、出力を短絡", si(r), si(t.vin0)));
    }
    if let Some(th) = t.en_threshold {
        // (at 6 V or more, as the data sheets have it: next to nothing flows at a low input)
        let vin = t.vin0.max(6.0);
        put("iq_off", op(&Setup { vin, en: 0.0, load: 0.0, ..at }).and_then(|r| supply(&r)), format!("入力 {} V、EN = 0 V", si(vin)));
        let on = |en: f64| op(&Setup { en, load: 0.0, ..at }).and_then(|r| r.voltage("set")).map(|v| v > vs0 / 2.0);
        let (mut lo, mut hi) = (0.0, 2.0 * th);
        if on(lo) == Some(false) && on(hi) == Some(true) {
            for _ in 0..20 {
                let mid = (lo + hi) / 2.0;
                if on(mid) == Some(true) { hi = mid } else { lo = mid }
            }
            put("en", Some(hi), format!("入力 {} V、EN を上げて出力が出る電圧", si(t.vin0)));
        }
    }
    // the buffer's own noise with SET held still by a huge capacitor; the SET current's by what RSET turns it into without one
    let quiet_set = build(&Setup { cset: 1.0, ..at })?;
    put("noise", noise_of(&quiet_set, t.noise_band), format!("{}、CSET を大きくして", band_text(t.noise_band)));
    let bare = build(&Setup { cset: 1e-18, ..at })?;
    let own = build(&Setup { cset: 1.0, ..at })?;
    let band = t.iset_noise_band;
    let width = if band.1 > band.0 { band.1 - band.0 } else { 1.0 };
    let thermal = 4.0 * 1.380649e-23 * 300.0 * rset * width;
    put(
        "iset_noise",
        noise_of(&bare, band).zip(noise_of(&own, band)).map(|(a, b)| (a * a - b * b - thermal).max(0.0).sqrt() / rset),
        format!("{}、CSET なしの出力の雑音から (RSET の熱雑音を引く)", band_text(band)),
    );
    Ok((rows, heavy))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(m: &[Measured], want: &[(&str, f64, f64)]) {
        let mut bad = vec![];
        for (k, w, tol) in want {
            match m.iter().find(|x| x.key == *k) {
                Some(x) if (x.value / w - 1.0).abs() <= *tol => {}
                x => bad.push(format!("{k}: want {w:e}, {x:?}")),
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    fn model(name: &str) -> (String, String) {
        let sim = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|p| p.name == name).unwrap().sim.unwrap();
        (sim.name, sim.text)
    }

    /// The bundled REF5025 and LT3045 give back the values of their data sheets' tables they were made from (`fits/*.fit.json`).
    #[test]
    fn the_bundled_reference_and_set_pin_ldo_measure_as_their_tables() {
        let (name, text) = model("REF5025");
        let t = ReferenceTest { vout: 2.5, vin0: 4.5, nr: true, temp_pin: true, load: 10e-3, expected_dropout: 0.56, noise_band: (10.0, 1e3), noise_lf: true };
        let m = reference(&name, &text, &t).unwrap();
        close(&m, &[("vout", 2.5, 1e-4), ("line", 1.0, 0.03), ("load_src", 20.0, 0.03), ("load_snk", 20.0, 0.03), ("iq", 0.8e-3, 0.03), ("dropout", 0.56, 0.03), ("isc_src", 25e-3, 0.03), ("isc_snk", 20e-3, 0.03), ("noise", 2.25e-6, 0.05), ("noise_lf", 7.5e-6, 0.1), ("temp_pin", 0.575 + 2.64e-3 * 2.0, 0.01)]);
        let (name, text) = model("LT3045");
        let t = SetLdoTest { iset: 100e-6, vin0: 2.0, dropout: (0.21, 0.1), limits: [(12.0, 0.7), (20.0, 0.33)], en_threshold: Some(1.24), pg: true, ilim_pin: Some((500.0, 0.3)), noise_band: (10.0, 1e5), iset_noise_band: (10.0, 1e5) };
        let (m, heavy) = setldo(&name, &text, &t).unwrap();
        close(&m, &[("iset", 100e-6, 0.003), ("line_iset", 0.5e-9, 0.03), ("rout", 0.2e-3, 0.03), ("dropout", 0.21 + 0.1 * heavy, 0.03), ("iq", 2.2e-3, 0.03), ("iq_load", 2.2e-3 + 0.02 * heavy, 0.03), ("iq_off", 0.3e-6, 0.02), ("ilim1", 0.7, 0.03), ("ilim2", 0.33, 0.03), ("en", 1.24, 0.02), ("ilim_pin", heavy, 0.03), ("noise", 0.8e-6, 0.05), ("iset_noise", 6e-9, 0.05)]);
    }
}
