//! M3: the measuring of a synchronous buck's switching model (`part_lib::fit::buck`): a short transient analysis of a converter
//! around it, one with its output shorted for the current limit, one at a point of its RT table; its supply currents at DC.

use super::{Measured, res, vdc};
use crate::value::format_value as si;
use crate::*;

/// What to measure a buck with (`.subckt NAME vin gnd sw bst fb [en] [rt] [ss]`).
pub struct BuckTest {
    pub vref: f64,
    /// The output it is set to, the output capacitor, and the bandwidth of its loop there (how long it takes to settle).
    pub vout: f64,
    pub cout: f64,
    pub bandwidth: f64,
    /// The input's lock-out (rising).
    pub uvlo: f64,
    pub en: bool,
    /// A point of the RT table (kΩ, Hz), when there is an RT pin; the frequency with it open (or fixed).
    pub rt: Option<(f64, f64)>,
    pub fsw: f64,
    /// The SS pin's current (A), or the internal soft start's time (s).
    pub iss: Option<f64>,
    pub tss: f64,
    /// The high side's current limit (A).
    pub limit: f64,
}

/// "vref", "fsw", "fsw_rt", "rds_hs", "rds_ls", "ihs", "iq", "ishdn", "iss".
pub fn buck(name: &str, text: &str, t: &BuckTest) -> Result<Vec<Measured>, String> {
    // the soft start made as short as the output capacitor allows (the internal one by its capacitor), to have the steady state sooner
    let start = (t.cout * t.vout / (0.4 * t.limit)).max(20.0 / t.fsw);
    let text = match t.iss {
        Some(_) => text.to_string(),
        None => text.replace("Cssi ssi gnd 1n", &format!("Cssi ssi gnd {:e}", 1e-9 * (start / t.tss).min(1.0))),
    };
    let start = if t.iss.is_some() { start } else { start.min(t.tss) };
    let vin = (2.4 * t.vout).max(t.uvlo * 1.3);
    let full = 0.4 * t.limit;
    let duty = t.vout / vin;
    let coil = |f: f64| (vin - t.vout) * duty / (0.3 * full * f);
    let pins = |c: &mut Circuit| -> Vec<usize> {
        let mut p = vec![c.node("in"), 0, c.node("sw"), c.node("bst"), c.node("fb")];
        for (has, n) in [(t.en, "en"), (t.rt.is_some(), "rt"), (t.iss.is_some(), "ss")] {
            if has {
                p.push(c.node(n));
            }
        }
        p
    };
    // the converter: RT open or a resistor (kΩ), the coil (H), the load (Ω)
    let converter = |rt: Option<f64>, l: f64, load: f64| -> Result<Circuit, String> {
        let mut c = Circuit::new();
        let p = pins(&mut c);
        add_subckt_instance(&mut c, "U1", name, &text, &p)?;
        let (vi, sw, bst, fb, out) = (p[0], p[2], p[3], p[4], c.node("out"));
        vdc(&mut c, "VIN", vi, 0, vin);
        c.add(Element::Inductor { name: "L1".into(), a: sw, b: out, l });
        c.add(Element::Capacitor { name: "CB".into(), a: bst, b: sw, c: 0.1e-6 });
        c.add(Element::Capacitor { name: "CO".into(), a: out, b: 0, c: t.cout });
        res(&mut c, "RT1", out, fb, (t.vout / t.vref - 1.0).max(1e-6) * 10e3);
        res(&mut c, "RB1", fb, 0, 10e3);
        res(&mut c, "RL", out, 0, load);
        if t.rt.is_some() {
            let n = c.node("rt");
            res(&mut c, "RRT", n, 0, rt.map_or(1e9, |k| k * 1e3));
        }
        if let Some(iss) = t.iss {
            let n = c.node("ss");
            c.add(Element::Capacitor { name: "CSS".into(), a: n, b: 0, c: iss * start / t.vref });
        }
        Ok(c)
    };
    let rl = t.vout / full;
    // (what, circuit, frequency, how long, how much of the end to look at)
    let mut runs = vec![("run", converter(None, coil(t.fsw), rl)?, t.fsw, start + 4.0 / t.bandwidth + 20.0 / t.fsw, 20.0 / t.fsw)];
    if let Some((k, f)) = t.rt {
        // (the frequency does not wait for the output to settle)
        runs.push(("rt", converter(Some(k), coil(f), rl)?, f, start + 20.0 / f, 10.0 / f));
    }
    // the output all but shorted: the coil's current climbs until the switch is turned off. A small coil, so that it gets there early
    // in the cycle, before the slope compensation has taken much off the limit (the data sheet's figure is a static one)
    runs.push(("short", converter(None, coil(t.fsw) / 5.0, 0.05 * t.vout / t.limit)?, t.fsw, start, start * 0.5));
    let done = crate::par::par_map(&runs, |(_, c, f, stop, _)| transient(c, &TranSettings { tstop: *stop, tstep: 1.0 / (100.0 * f), uic: true }).map_err(|e| e.to_string()));
    let mut rows = vec![];
    let base = format!("入力 {} V、出力 {} V", si(vin), si(t.vout));
    for ((what, _, _, stop, tail), r) in runs.iter().zip(done) {
        let r = r?;
        let first = r.time.partition_point(|x| *x < stop - tail);
        let time = &r.time[first..];
        let of = |n: &str| r.signal(n).map(|s| &s.values[first..]);
        let (Some(sw), Some(fb), Some(il)) = (of("V(sw)"), of("V(fb)"), of("I(L1)")) else { continue };
        // the switching frequency: between the first and the last rising edge of SW
        let edges: Vec<f64> = (1..time.len()).filter(|&k| sw[k - 1] < vin / 2.0 && sw[k] >= vin / 2.0).map(|k| time[k]).collect();
        let freq = (edges.len() > 2).then(|| (edges.len() - 1) as f64 / (edges[edges.len() - 1] - edges[0]));
        match *what {
            "run" => {
                let area: f64 = (1..time.len()).map(|k| (fb[k] + fb[k - 1]) / 2.0 * (time[k] - time[k - 1])).sum();
                let load = format!("{base}、負荷 {}A", si(full));
                rows.push(Measured { key: "vref", value: area / (time[time.len() - 1] - time[0]), condition: format!("{load}、FB の平均") });
                if let Some(value) = freq {
                    rows.push(Measured { key: "fsw", value, condition: format!("{load}{}", if t.rt.is_some() { "、RT は開放" } else { "" }) });
                }
                // the on-resistances: the middle one of the voltages over the current while each switch carries the coil's
                for (key, high) in [("rds_hs", true), ("rds_ls", false)] {
                    let mut v: Vec<f64> = (0..time.len()).filter(|&k| (sw[k] > vin / 2.0) == high && il[k].abs() > full / 2.0).map(|k| if high { (vin - sw[k]) / il[k] } else { -sw[k] / il[k] }).collect();
                    v.sort_by(f64::total_cmp);
                    if let Some(value) = v.get(v.len() / 2) {
                        rows.push(Measured { key, value: *value, condition: format!("{load}、{}の電圧 ÷ コイルの電流", if high { "上側" } else { "下側" }) });
                    }
                }
            }
            "rt" => {
                if let (Some(value), Some((k, _))) = (freq, t.rt) {
                    rows.push(Measured { key: "fsw_rt", value, condition: format!("{base}、RT = {} kΩ", si(k)) });
                }
            }
            _ => rows.push(Measured { key: "ihs", value: il.iter().copied().fold(0.0, f64::max), condition: format!("入力 {} V、出力をほぼ短絡、コイルの電流の山", si(vin)) }),
        }
    }
    // the supply current at DC: FB above the reference, so nothing switches; SW and BST at the input, so nothing flows through them
    let quiet = |en: Option<f64>| -> Option<DcResult> {
        let mut c = Circuit::new();
        let p = pins(&mut c);
        add_subckt_instance(&mut c, "U1", name, &text, &p).ok()?;
        vdc(&mut c, "VIN", p[0], 0, vin);
        vdc(&mut c, "VSW", p[2], 0, vin);
        vdc(&mut c, "VB", p[3], 0, vin);
        vdc(&mut c, "VFB", p[4], 0, 1.05 * t.vref);
        if let Some(v) = en {
            let n = c.node("en");
            vdc(&mut c, "VEN", n, 0, v);
        }
        if t.rt.is_some() {
            let n = c.node("rt");
            res(&mut c, "RRT", n, 0, 1e9);
        }
        if t.iss.is_some() {
            let n = c.node("ss");
            vdc(&mut c, "VSS", n, 0, 0.0);
        }
        dc_op(&c).ok()
    };
    let amps = |r: &DcResult, n: &str| r.element(n).map(|e| e.current.abs());
    if let Some(r) = quiet(t.en.then_some(5.0)) {
        if let Some(value) = amps(&r, "VIN") {
            rows.push(Measured { key: "iq", value, condition: format!("入力 {} V、FB を基準の 1.05 倍に (スイッチしない)", si(vin)) });
        }
        if let Some(value) = amps(&r, "VSS").filter(|_| t.iss.is_some()) {
            rows.push(Measured { key: "iss", value, condition: "SS を 0 V に".into() });
        }
    }
    if t.en
        && let Some(value) = quiet(Some(0.0)).and_then(|r| amps(&r, "VIN"))
    {
        rows.push(Measured { key: "ishdn", value, condition: format!("入力 {} V、EN = 0 V", si(vin)) });
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bundled TPS62933 gives back the values of its data sheet's table (`fits/TPS62933_SOT583.fit.json`).
    #[test]
    fn the_bundled_buck_measures_as_its_table() {
        let sim = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|p| p.name == "TPS62933").unwrap().sim.unwrap();
        let t = BuckTest { vref: 0.8, vout: 5.0, cout: 44e-6, bandwidth: 49.4e3, uvlo: 3.6, en: true, rt: Some((71.5, 310e3)), fsw: 500e3, iss: Some(5.5e-6), tss: 0.0, limit: 5.0 };
        let m = buck(&sim.name, &sim.text, &t).unwrap();
        let mut bad = vec![];
        for (k, w, tol) in [("vref", 0.8, 0.01), ("fsw", 500e3, 0.02), ("fsw_rt", 310e3, 0.02), ("rds_hs", 76e-3, 0.05), ("rds_ls", 32e-3, 0.05), ("ihs", 5.0, 0.04), ("iq", 12e-6, 0.05), ("ishdn", 2e-6, 0.05), ("iss", 5.5e-6, 0.02)] {
            match m.iter().find(|x| x.key == k) {
                Some(x) if (x.value / w - 1.0).abs() <= tol => {}
                x => bad.push(format!("{k}: want {w:e}, {x:?}")),
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
