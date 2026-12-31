//! The fitted series (`part_lib::fitfam`) in the simulator against their data sheets' tables: the tables' limits, not the curves the
//! models were fitted to, so a slip in a graph's axis or a swapped pin shows here.

use crate::*;
use crate::ac::{AcSettings, AcSweep};
use crate::circuit::Element;
use crate::waveform::Waveform;
use part_lib::PartDef;
use part_lib::tables::{Check, Limit};
use sch_core::SimKind;

/// The pins of a transistor by name, wired: collector to "c", base to "b", emitter to ground.
fn cbe(p: &PartDef) -> Vec<(&str, &str)> {
    p.pins.iter().map(|q| (q.number.as_str(), match q.name.as_str() { "C" => "c", "B" => "b", _ => "0" })).collect()
}

fn part(name: &str) -> &'static PartDef {
    parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}"))
}

/// Every bundled part with a model.
fn parts() -> &'static [PartDef] {
    static PARTS: std::sync::OnceLock<Vec<PartDef>> = std::sync::OnceLock::new();
    PARTS.get_or_init(part_lib::tables::modelled_parts)
}

fn place(c: &mut Circuit, def: &PartDef, inst: &str, nets: &[(&str, &str)]) {
    let sim = def.sim.as_ref().unwrap_or_else(|| panic!("{} has no model", def.name));
    let nodes: Vec<usize> = sim
        .pins
        .iter()
        .map(|p| {
            let net = nets.iter().find(|(n, _)| n == p).unwrap_or_else(|| panic!("pin {p} of {} is not wired", def.name)).1;
            c.node(net)
        })
        .collect();
    match sim.kind {
        SimKind::Model => add_model_instance(c, inst, &sim.element, &sim.name, &sim.text, &nodes).unwrap(),
        SimKind::Subckt => add_subckt_instance(c, inst, &sim.name, &sim.text, &nodes).unwrap(),
    }
}

fn vs(c: &mut Circuit, name: &str, p: &str, volts: f64) {
    let (p, n) = (c.node(p), c.node("0"));
    c.elements.push(Element::VSource { name: name.into(), p, n, wave: Waveform::Dc(volts), ac: None });
}

fn is(c: &mut Circuit, name: &str, to: &str, amps: f64) {
    let (from, to) = (c.node("0"), c.node(to));
    c.elements.push(Element::ISource { name: name.into(), from, to, wave: Waveform::Dc(amps), ac: None });
}

/// hFE at the table's condition: the collector current a base current makes, by halving.
fn gain(p: &PartDef, s: f64, ic: f64, vce: f64) -> f64 {
    let at = |ib: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "VC", "c", s * vce);
        is(&mut c, "IB", "b", s * ib);
        place(&mut c, p, "Q1", &cbe(p));
        -s * dc_op(&c).unwrap().element("VC").unwrap().current
    };
    let (mut lo, mut hi) = (ic / 5000.0, ic / 5.0);
    for _ in 0..30 {
        let m = (lo * hi).sqrt();
        if at(m) >= ic { hi = m } else { lo = m }
    }
    ic / hi
}

/// VCE(sat) and VBE(sat) at the table's currents.
fn saturated(p: &PartDef, s: f64, ic: f64, ib: f64) -> (f64, f64) {
    let mut c = Circuit::new();
    is(&mut c, "IC", "c", s * ic);
    is(&mut c, "IB", "b", s * ib);
    place(&mut c, p, "Q1", &cbe(p));
    let r = dc_op(&c).unwrap();
    (s * r.voltage("c").unwrap(), s * r.voltage("b").unwrap())
}

/// The ways a diode part conducts, by its pins' names: anode and cathode, as pin numbers.
fn paths(p: &PartDef) -> Vec<(String, String)> {
    let by = |f: &dyn Fn(&str) -> bool| p.pins.iter().filter(|q| f(&q.name)).map(|q| q.number.clone()).collect::<Vec<_>>();
    let pairs = |a: Vec<String>, k: Vec<String>| a.iter().flat_map(|x| k.iter().map(move |y| (x.clone(), y.clone()))).collect::<Vec<_>>();
    let (ac, plus, minus, mid) = (by(&|n| n.starts_with("AC")), by(&|n| n == "+"), by(&|n| n == "-"), by(&|n| n == "MID"));
    if !ac.is_empty() {
        return [pairs(ac.clone(), plus), pairs(minus, ac)].concat();
    }
    let (a, k) = (by(&|n| n.starts_with('A')), by(&|n| n.starts_with('K')));
    if mid.is_empty() { pairs(a, k) } else { [pairs(a, mid.clone()), pairs(mid, k)].concat() }
}

/// The part's circuit with pin `a` on net "a" and pin `k` on the ground, its other pins held by a large resistor.
fn between(p: &PartDef, a: &str, k: &str) -> Circuit {
    let nets: Vec<(&str, &str)> = p.sim.as_ref().unwrap().pins.iter().map(|n| (n.as_str(), if n == a { "a" } else if n == k { "0" } else { "x" })).collect();
    let mut c = Circuit::new();
    place(&mut c, p, "D1", &nets);
    let (x, g) = (c.node("x"), c.node("0"));
    c.elements.push(Element::Resistor { name: "RX".into(), a: x, b: g, r: 1e13 });
    c
}

/// The capacitance (F) from net "a" to the ground at a DC voltage, from the 1 MHz current.
fn capacitance(mut c: Circuit, dc: f64) -> Result<f64, SimError> {
    let (p, n) = (c.node("a"), c.node("0"));
    c.elements.push(Element::VSource { name: "V1".into(), p, n, wave: Waveform::Dc(dc), ac: Some((1.0, 0.0)) });
    let r = ac_analysis(&c, &AcSettings { fstart: 1e6, fstop: 1e6, sweep: AcSweep::Decade(1) })?;
    Ok(r.signal("I(V1)").unwrap().im[0].abs() / (2.0 * std::f64::consts::PI * 1e6))
}

/// −1 for a PNP, a P channel or a negative regulator: every voltage and current the other way round.
fn polarity(p: &PartDef) -> f64 {
    let text = p.sim.as_ref().map_or("", |s| s.text.as_str()).to_uppercase();
    let negative = matches!(p.glyph.as_str(), "pnp" | "pmos") || text.contains(" PNP(") || text.contains(" PMOS(") || p.name.starts_with("MC79") || ["TIP125", "TIP126", "TIP127"].contains(&p.name.as_str());
    if negative { -1.0 } else { 1.0 }
}

/// What the simulator gives for one limit of the part's table: (what, value, least, most), one or more.
fn measured(p: &PartDef, c: &Check, table: &[Check]) -> Result<Vec<(String, f64, f64, f64)>, SimError> {
    let inf = f64::INFINITY;
    let most = |max: f64| c.allow.unwrap_or(max);
    let s = polarity(p);
    let v_at = |mut k: Circuit, amps: f64| -> Result<f64, SimError> {
        is(&mut k, "I1", "a", amps);
        Ok(dc_op(&k)?.voltage("a").unwrap())
    };
    let i_at = |mut k: Circuit, volts: f64| -> Result<f64, SimError> {
        vs(&mut k, "V1", "a", volts);
        Ok(dc_op(&k)?.element("V1").unwrap().current)
    };
    // a protector's lines against its ground; a diode's or a zener's cathode against its anode
    let lines: Vec<(String, String)> = match p.pins.iter().find(|q| q.name == "GND") {
        Some(g) => p.pins.iter().filter(|q| q.name.starts_with("IO")).map(|q| (q.number.clone(), g.number.clone())).collect(),
        // (a bidirectional TVS has no ends)
        None if p.pins.len() == 2 && paths(p).is_empty() => vec![(p.pins[0].number.clone(), p.pins[1].number.clone())],
        None => paths(p).into_iter().map(|(a, k)| (k, a)).collect(),
    };
    let way = if c.below { -1.0 } else { 1.0 };
    let side = if c.below { " below" } else { "" };
    let mos = |vg: Option<f64>, id: f64| -> Result<f64, SimError> {
        let mut k = Circuit::new();
        let g = if vg.is_some() { "g" } else { "d" };
        if let Some(v) = vg {
            vs(&mut k, "VG", "g", s * v);
        }
        is(&mut k, "ID", "d", s * id);
        let pins: Vec<(&str, &str)> = p.pins.iter().map(|q| (q.number.as_str(), match q.name.as_str() { "D" => "d", "G" => g, _ => "0" })).collect();
        place(&mut k, p, "Q1", &pins);
        Ok(s * dc_op(&k)?.voltage("d").unwrap())
    };
    let nets: Vec<(&str, &str)> = p.pins.iter().map(|q| (q.number.as_str(), match q.name.as_str() { "IN" | "VIN" | "EN" | "EN/UVLO" => "in", "OUT" | "VOUT" | "SENSE" | "SENSE/ADJ" => "out", "GND" | "EPAD" | "EP" => "0", _ => q.name.as_str() })).collect();
    let reg = |vin: f64, load: f64| -> Result<(f64, f64), SimError> {
        let mut k = Circuit::new();
        vs(&mut k, "VI", "in", s * vin);
        place(&mut k, p, "U1", &nets);
        is(&mut k, "IL", "out", -s * load);
        let r = dc_op(&k)?;
        Ok((s * r.voltage("out").unwrap(), r.element("VI").unwrap().current.abs()))
    };
    // a regulator's nominal output: the middle of the table's
    let nominal = table.iter().find_map(|c| if let Limit::Vout { min, max, .. } = c.limit { Some((min + max) / 2.0) } else { None }).unwrap_or(0.0);
    let mut out = vec![];
    match c.limit {
        Limit::Hfe { min, max, ic, vce } => out.push(("hFE".into(), gain(p, s, ic, vce), min, most(max.unwrap_or(inf)))),
        Limit::Sat { vce, vbe, ic, ib } => {
            let (vc, vb) = saturated(p, s, ic, ib);
            out.push(("VCE(sat)".into(), vc, 1e-4, vce));
            if let Some(vbe) = vbe {
                out.push(("VBE(sat)".into(), vb, 0.5, most(vbe)));
            }
        }
        Limit::Vf { max, at } => {
            for (a, k) in paths(p) {
                out.push((format!("VF {a}-{k}"), v_at(between(p, &a, &k), at)?, 0.1, most(max)));
            }
        }
        Limit::Ir { max, vr } => {
            for (k, a) in &lines {
                out.push((format!("IR {k}-{a}{side}"), i_at(between(p, k, a), way * vr)?.abs(), 0.0, most(max)));
            }
        }
        Limit::Cap { max, vr } => {
            for (k, a) in &lines {
                out.push((format!("C {k}-{a}"), capacitance(between(p, k, a), vr)?, 0.01 * max, most(max)));
            }
        }
        Limit::Vz { min, max, at } => {
            for (k, a) in &lines {
                out.push((format!("VZ {k}-{a}{side}"), way * v_at(between(p, k, a), way * at)?, min, most(max.unwrap_or(1.3 * min))));
            }
        }
        Limit::Clamp { max, at } => {
            for (k, a) in &lines {
                out.push((format!("VC {k}-{a}{side}"), way * v_at(between(p, k, a), way * at)?, 0.9 * max, most(max)));
            }
        }
        Limit::Vth { min, max, id } => out.push(("VGS(th)".into(), mos(None, id)?, min, most(max.unwrap_or(4.0 * min)))),
        Limit::Rds { max, vgs, id } => out.push((format!("RDS(on) at {vgs} V"), mos(Some(vgs), id)? / id, 0.1 * max, most(max))),
        Limit::Vsd { max, at } => out.push(("VSD".into(), -mos(Some(0.0), -at)?, 0.3, most(max))),
        Limit::Vout { min, max, vin, io } => out.push(("VOUT".into(), reg(vin, io)?.0, min, most(max))),
        Limit::Dropout { max, io } => {
            // the input at the nominal output (the smallest input a low-voltage LDO works from)
            let vin = nominal.max(1.6);
            out.push(("dropout".into(), vin - reg(vin, io)?.0, 0.0, most(max)));
        }
        Limit::Iq { max } => {
            out.push(("IQ".into(), reg(nominal.max(1.5) + 1.5, 0.0)?.1, 0.0, most(max)));
        }
    }
    Ok(out)
}

/// Every bundled part with a table against its limits (`part_lib::tables`), not the curves its model was fitted to.
/// 1 % past a limit is let through (a model held to the limit itself), 5 % for a leakage (a bridge's other diodes add theirs).
#[test]
fn every_part_meets_its_table() {
    let (mut wrong, mut n) = (vec![], 0);
    for (name, table) in part_lib::tables::all() {
        let p = part(&name);
        for c in &table {
            match measured(p, c, &table) {
                Ok(rows) => {
                    assert!(!rows.is_empty(), "{name}: nothing to measure for {:?}", c.limit);
                    for (what, v, lo, hi) in rows {
                        n += 1;
                        let over = if matches!(c.limit, Limit::Ir { .. }) { 1.05 } else { 1.01 };
                        if !(v >= lo * 0.99 && v <= hi * over) {
                            wrong.push(format!("{name}: {what} {v:.4e} (table {lo} to {hi})"));
                        }
                    }
                }
                Err(e) => wrong.push(format!("{name}: {:?}: {e:?}", c.limit)),
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {n} limits:\n{}", wrong.len(), wrong.join("\n"));
    assert!(n > 2500, "{n}");
}

/// What goes wrong with `p` miswired (`every_part_solves_miswired`).
fn miswired(p: &PartDef, passive: bool) -> Vec<String> {
    let mut wrong = vec![];
    let pins = &p.sim.as_ref().unwrap().pins;
    if pins.len() > 20 {
        return wrong;
    }
    for (k, volts) in std::iter::once((0, 0.0)).chain((0..pins.len()).flat_map(|k| [(k, 5.0), (k, -5.0)])) {
        let nets: Vec<String> = (0..pins.len()).map(|i| format!("n{i}")).collect();
        let mut c = Circuit::new();
        place(&mut c, p, "X1", &pins.iter().zip(&nets).map(|(p, n)| (p.as_str(), n.as_str())).collect::<Vec<_>>());
        vs(&mut c, "V1", "s", volts);
        for (i, n) in nets.iter().enumerate() {
            let (a, b) = (c.node(n), c.node(if i == k { "s" } else { "0" }));
            c.elements.push(Element::Resistor { name: format!("R{i}"), a, b, r: 10.0 });
        }
        match dc_op(&c) {
            // nothing drives more than the source through its two resistors, or gives a current of its own (a soft-kneed zener's
            // breakdown exponential is not quite nothing at 0 V: 4 uA for the 1N4730A, 6.4 uA for the 1N4729A)
            Ok(r) => {
                let i = r.element("V1").unwrap().current.abs();
                // (a regulator without an input: its reference's or ADJ's tens of microamps)
                let own = if p.category == "レギュレータ" { 1e-4 } else { 7e-6 };
                if passive && !(i <= 1.01 * volts.abs() / 10.0 + own) {
                    wrong.push(format!("{}: {i} A with pin {} on {volts} V", p.name, pins[k]));
                }
            }
            // known: an op amp whose V+ is below its V− (`diagnose` says so), and the 9 V ADP710x with its input below the ground
            Err(_) if matches!(p.category.as_str(), "オペアンプ" | "オーディオアンプ") && p.pins.iter().any(|q| q.number == pins[k] && (matches!(q.name.as_str(), "V+" | "VDD") && volts < 0.0 || matches!(q.name.as_str(), "V-" | "VSS") && volts > 0.0)) => {}
            Err(_) if p.name.starts_with("ADP710") && p.name.contains("-9.0") && volts < 0.0 => {}
            Err(e) => wrong.push(format!("{}: {e:?} with pin {} on {volts} V", p.name, pins[k])),
        }
    }
    wrong
}

/// Every part with up to 20 pins solves in the circuits a beginner makes by mistake: all pins on the ground, one pin at a time on plus or
/// minus 5 V with the rest on the ground, through 10 ohm; a regulator's shorted output is such a pin. A passive one gives no current
/// of its own.
#[test]
fn every_part_solves_miswired() {
    let mut wrong = vec![];
    // parts that hold a source by nature: cells, supplies, sensors with an output of their own, logic and the like are only solved
    let passive = |p: &PartDef| matches!(p.category.as_str(), "整流ダイオード" | "スイッチングダイオード" | "ショットキー" | "ツェナー" | "トランジスタ" | "MOSFET" | "保護" | "LED" | "ダイオード" | "レギュレータ" | "JFET");
    // on all cores: 860 parts, 6 circuits each
    let parts = parts();
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|t| {
        let runs: Vec<_> = (0..n).map(|k| t.spawn(move || parts.iter().skip(k).step_by(n).flat_map(|p| miswired(p, passive(p))).collect::<Vec<String>>())).collect();
        wrong.extend(runs.into_iter().flat_map(|r| r.join().unwrap()));
    });
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// The Kingbright chip LEDs: the table's typical VF at 20 mA (the graphs run a little off it), under the maximum, and dark at 1.2 V.
#[test]
fn fitted_leds_light_at_their_voltage() {
    let mut n = 0;
    for p in part_lib::fitfam::bundled_parts().iter().filter(|p| p.name.starts_with("APT")) {
        let row = &p.ratings.as_ref().unwrap().rows[0];
        let v: Vec<f64> = row.value.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|t| t.parse().ok()).collect();
        let mut c = Circuit::new();
        is(&mut c, "I1", "a", 0.02);
        place(&mut c, p, "D1", &[("A", "a"), ("K", "0")]);
        let vf = dc_op(&c).unwrap().voltage("a").unwrap();
        assert!((vf - v[0]).abs() < 0.06 && vf < v[1], "{}: VF {vf} (table {v:?})", p.name);
        let mut c = Circuit::new();
        vs(&mut c, "V1", "a", 1.2);
        place(&mut c, p, "D1", &[("A", "a"), ("K", "0")]);
        let i = dc_op(&c).unwrap().element("V1").unwrap().current.abs();
        assert!(i < 20e-6, "{}: {i} A at 1.2 V", p.name);
        n += 1;
    }
    assert_eq!(n, 14);
}

/// Every fixed regulator: its output inside the table's limits at a light load, the table's dropout when the input is too low, a load
/// past the current limit pulls it down, and the ground current is the table's.
#[test]
fn fitted_regulators_hold_their_output() {
    // (prefix, rated load, the largest dropout there, quiescent current max)
    let t: &[(&str, f64, f64, f64)] = &[("AMS1117", 0.8, 1.3, 0.011), ("NCP1117ST", 0.8, 1.2, 0.01), ("LD1117", 0.8, 1.2, 0.01), ("AP2112K", 0.6, 1.3, 80e-6), ("MC78L", 0.04, 1.8, 6.5e-3), ("MC78M", 0.35, 2.1, 6.5e-3)];
    let mut n = 0;
    for p in part_lib::fitfam::bundled_parts() {
        let Some(&(_, amps, drop, iq)) = t.iter().find(|x| p.name.starts_with(x.0)) else { continue };
        let vout = p.sim.as_ref().unwrap().params["vout"];
        // by the pins' names: a slip in the pin order would show
        let nets: Vec<(&str, &str)> = p.pins.iter().map(|q| (q.number.as_str(), match q.name.as_str() { "IN" | "EN" => "in", "OUT" => "out", "GND" => "0", _ => "nc" })).collect();
        let at = |vin: f64, load: f64| {
            let mut c = Circuit::new();
            vs(&mut c, "VI", "in", vin);
            place(&mut c, p, "U1", &nets);
            is(&mut c, "IL", "out", -load);
            let r = dc_op(&c).unwrap_or_else(|e| panic!("{} at {vin} V, {load} A: {e:?}", p.name));
            (r.voltage("out").unwrap(), r.element("VI").unwrap().current.abs())
        };
        // the AP2112's input goes no higher than 6 V
        let vin = if p.name.starts_with("AP") { vout.max(1.5) + 1.0 } else { vout + 3.0 };
        let (v, i) = at(vin, 1e-3);
        assert!((v / vout - 1.0).abs() < 0.015, "{}: {v} V", p.name);
        assert!(i - 1e-3 < iq && i > 1e-3, "{}: {i} A drawn", p.name);
        let (v, _) = at(vin, amps);
        assert!((v / vout - 1.0).abs() < 0.02, "{}: {v} V at {amps} A", p.name);
        let low = vout.max(1.6);
        let (v, _) = at(low, amps);
        assert!(low - v < drop && low - v > 0.0, "{}: {v} V from {low} V in", p.name);
        if p.name == "AP2112K-3.3" {
            assert!((low - v - 0.25).abs() < 0.02, "{} V dropped at 0.6 A", low - v);
        }
        // a short: the current limit, not the ideal source's
        let mut c = Circuit::new();
        vs(&mut c, "VI", "in", vin);
        place(&mut c, p, "U1", &nets);
        let (o, g) = (c.node("out"), c.node("0"));
        c.elements.push(Element::Resistor { name: "RS".into(), a: o, b: g, r: 0.01 });
        let i = dc_op(&c).unwrap_or_else(|e| panic!("{} short: {e:?}", p.name)).element("VI").unwrap().current.abs();
        assert!(i > amps && i < 2.5, "{}: {i} A into a short", p.name);
        n += 1;
    }
    assert_eq!(n, 4 + 7 + 7 + 5 + 8 + 6);
}

/// The AP2112K stops with EN low (its output falls, its input current with it).
#[test]
fn the_ap2112_stops_with_en_low() {
    let p = part("AP2112K-3.3");
    let run = |en: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "VI", "in", 5.0);
        vs(&mut c, "VE", "en", en);
        place(&mut c, p, "U1", &[("1", "in"), ("2", "0"), ("3", "en"), ("5", "out")]);
        let (o, g) = (c.node("out"), c.node("0"));
        c.elements.push(Element::Resistor { name: "RL".into(), a: o, b: g, r: 33.0 });
        let r = dc_op(&c).unwrap();
        (r.voltage("out").unwrap(), r.element("VI").unwrap().current.abs())
    };
    let ((on, i), (off, j)) = (run(1.5), run(0.4));
    assert!((on - 3.3).abs() < 0.01 && i > 0.09, "{on} V, {i} A");
    assert!(off < 0.02 && j < 1e-3, "{off} V, {j} A with EN low");
}

/// The bridge made of one part rectifies: 12 V either way round gives about 12 V less two drops on the load.
#[test]
fn a_fitted_bridge_rectifies_both_ways() {
    for s in [1.0, -1.0] {
        let mut c = Circuit::new();
        let (a, b) = (c.node("a"), c.node("b"));
        c.elements.push(Element::VSource { name: "V1".into(), p: a, n: b, wave: Waveform::Dc(12.0 * s), ac: None });
        place(&mut c, part("MB6S"), "D1", &[("4", "a"), ("3", "b"), ("1", "p"), ("2", "0")]);
        let (p, g) = (c.node("p"), c.node("0"));
        c.elements.push(Element::Resistor { name: "RL".into(), a: p, b: g, r: 100.0 });
        let v = dc_op(&c).unwrap().voltage("p").unwrap();
        assert!((9.8..10.8).contains(&v), "{s}: {v} V");
    }
}

/// Bourns' trimmers (`part_lib::headers`): the wiper divides by POS, sits in the middle when POS is open, turns toward pin 3 with the
/// voltage, and the whole track keeps its resistance.
#[test]
fn a_trimmer_divides_by_its_position() {
    for name in ["3362P-1-103LF", "3296W-1-102LF"] {
        let p = part_lib::headers::bundled_parts().iter().find(|p| p.name == name).unwrap();
        let run = |pos: Option<f64>| {
            let mut c = Circuit::new();
            vs(&mut c, "V1", "cw", 5.0);
            if let Some(v) = pos {
                vs(&mut c, "VP", "pos", v);
            }
            place(&mut c, p, "RV1", &[("1", "0"), ("2", "w"), ("3", "cw"), ("P", "pos")]);
            let r = dc_op(&c).unwrap();
            (r.voltage("w").unwrap(), 5.0 / r.element("V1").unwrap().current.abs())
        };
        let ohms = if name.contains("103") { 10e3 } else { 1e3 };
        for (pos, want) in [(None, 2.5), (Some(0.8), 4.0), (Some(0.25), 1.25)] {
            let (w, r) = run(pos);
            assert!((w - want).abs() < 0.01 && (r / ohms - 1.0).abs() < 0.01, "{name} at {pos:?}: {w} V, {r} ohm");
        }
        assert!(run(Some(0.0)).0 < 0.06 && run(Some(1.0)).0 > 4.94, "{name}: the ends");
    }
}

/// The panel potentiometer divides as the trimmers do; the DIP switch closes the ones SET names (5 V: 1 and 3) and none when SET is
/// left open; the holders give their cells' voltage (`part_lib::shop_parts`).
#[test]
fn the_shop_parts_with_a_model_work() {
    let part = |name: &str| part_lib::shop_parts::bundled_parts().iter().find(|p| p.name == name).unwrap();
    let wiper = |pos: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "cw", 5.0);
        vs(&mut c, "VP", "pos", pos);
        place(&mut c, part("JH16K6B103L20KC"), "RV1", &[("1", "0"), ("2", "w"), ("3", "cw"), ("P", "pos")]);
        dc_op(&c).unwrap().voltage("w").unwrap()
    };
    assert!((wiper(0.8) - 4.0).abs() < 0.01 && wiper(0.0) < 0.01, "{} {}", wiper(0.8), wiper(0.0));
    let closed = |set: Option<f64>| -> Vec<bool> {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "vcc", 5.0);
        if let Some(v) = set {
            vs(&mut c, "VS", "set", v);
        }
        place(&mut c, part("EDS104SZ"), "SW1", &[("1", "a"), ("2", "b"), ("3", "c"), ("4", "d"), ("8", "vcc"), ("7", "vcc"), ("6", "vcc"), ("5", "vcc"), ("S", "set")]);
        for n in ["a", "b", "c", "d"] {
            let (x, g) = (c.node(n), c.node("0"));
            c.elements.push(Element::Resistor { name: format!("R{n}"), a: x, b: g, r: 10e3 });
        }
        let r = dc_op(&c).unwrap();
        ["a", "b", "c", "d"].map(|n| r.voltage(n).unwrap() > 2.5).to_vec()
    };
    assert_eq!(closed(Some(5.0)), [true, false, true, false]);
    assert_eq!(closed(Some(8.0)), [false, false, false, true]);
    assert_eq!(closed(None), [false; 4]);
    for (name, volts) in [("BH-321-2P24", 3.1), ("CH25-2032LF", 3.0), ("CH29-2032LF", 3.0)] {
        let mut c = Circuit::new();
        place(&mut c, part(name), "BT1", &[("1", "p"), ("2", "0")]);
        let (x, g) = (c.node("p"), c.node("0"));
        c.elements.push(Element::Resistor { name: "RL".into(), a: x, b: g, r: 100e3 });
        let v = dc_op(&c).unwrap().voltage("p").unwrap();
        assert!((v - volts).abs() < 0.06, "{name}: {v}");
    }
}

/// An op amp wired with its supply the wrong way round: no operating point, and the hint names it and what to do.
#[test]
fn a_reversed_op_amp_is_named() {
    let p = part("LM358");
    let mut c = Circuit::new();
    vs(&mut c, "V1", "vp", -5.0);
    place(&mut c, p, "U1", &[("8", "vp"), ("4", "0"), ("3", "0"), ("2", "out"), ("1", "out")]);
    let (o, g) = (c.node("out"), c.node("0"));
    c.elements.push(Element::Resistor { name: "RL".into(), a: o, b: g, r: 1e4 });
    let e = dc_op(&c).expect_err("the clamps contradict each other");
    let hints = crate::diagnose::diagnose(&c, &e);
    assert!(hints[0].contains("U1") && hints[0].contains("電源が逆"), "{hints:?}");
}
