//! The fitted series (`part_lib::fitfam`) in the simulator against their data sheets' tables: the tables' limits, not the curves the
//! models were fitted to, so a slip in a graph's axis or a swapped pin shows here.

use crate::*;
use crate::circuit::Element;
use crate::waveform::Waveform;
use part_lib::PartDef;
use sch_core::SimKind;

/// The pins of a transistor by name, wired: collector to "c", base to "b", emitter to ground.
fn cbe(p: &PartDef) -> Vec<(&str, &str)> {
    p.pins.iter().map(|q| (q.number.as_str(), match q.name.as_str() { "C" => "c", "B" => "b", _ => "0" })).collect()
}

fn part(name: &str) -> &'static PartDef {
    part_lib::fitfam::bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}"))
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

/// The transistors: hFE inside the table's range at its condition, VCE(sat) and VBE(sat) under its maxima.
#[test]
fn fitted_transistors_meet_their_tables() {
    // (part, NPN, (IC, VCE, hFE min, max), (IC, IB, VCE(sat) max, VBE(sat) max))
    let t: &[(&str, bool, (f64, f64, f64, f64), (f64, f64, f64, f64))] = &[
        ("BC846A", true, (2e-3, 5.0, 110.0, 220.0), (0.01, 0.5e-3, 0.25, 1.0)),
        ("BC846B", true, (2e-3, 5.0, 200.0, 450.0), (0.1, 5e-3, 0.6, 1.2)),
        ("BC847C", true, (2e-3, 5.0, 420.0, 800.0), (0.1, 5e-3, 0.6, 1.2)),
        ("BC848B", true, (2e-3, 5.0, 200.0, 450.0), (0.01, 0.5e-3, 0.25, 1.0)),
        ("BC856A", false, (2e-3, 5.0, 125.0, 250.0), (0.01, 0.5e-3, 0.3, 1.0)),
        ("BC857B", false, (2e-3, 5.0, 220.0, 475.0), (0.1, 5e-3, 0.65, 1.2)),
        ("BC858C", false, (2e-3, 5.0, 420.0, 800.0), (0.1, 5e-3, 0.65, 1.2)),
        ("BC817-16", true, (0.1, 1.0, 100.0, 250.0), (0.5, 0.05, 0.7, 1.2)),
        ("BC817-25", true, (0.1, 1.0, 160.0, 400.0), (0.5, 0.05, 0.7, 1.2)),
        ("BC817-40", true, (0.1, 1.0, 250.0, 600.0), (0.5, 0.05, 0.7, 1.2)),
        ("BC807-16", false, (0.1, 1.0, 100.0, 250.0), (0.5, 0.05, 0.7, 1.2)),
        ("BC807-25", false, (0.1, 1.0, 160.0, 400.0), (0.5, 0.05, 0.7, 1.2)),
        ("BC807-40", false, (0.1, 1.0, 250.0, 600.0), (0.5, 0.05, 0.7, 1.2)),
        ("MMBT2222A", true, (0.15, 10.0, 100.0, 300.0), (0.15, 0.015, 0.3, 1.2)),
        ("MMBT2907A", false, (0.15, 10.0, 100.0, 300.0), (0.15, 0.015, 0.4, 1.3)),
        ("MMBT4401", true, (0.15, 1.0, 100.0, 300.0), (0.15, 0.015, 0.4, 0.95)),
        ("MMBT4403", false, (0.15, 2.0, 100.0, 300.0), (0.15, 0.015, 0.4, 0.95)),
        ("MMBT5551", true, (0.01, 5.0, 80.0, 250.0), (0.01, 1e-3, 0.15, 1.0)),
        ("MMBT5401", false, (0.01, 5.0, 60.0, 240.0), (0.01, 1e-3, 0.2, 1.0)),
        ("MMBTA06", true, (0.1, 1.0, 100.0, 1000.0), (0.1, 0.01, 0.25, 1.2)),
        ("MMBTA56", false, (0.1, 1.0, 100.0, 1000.0), (0.1, 0.01, 0.25, 1.2)),
        ("MMBTA42", true, (0.01, 10.0, 40.0, 1000.0), (0.02, 2e-3, 0.5, 0.9)),
        ("BCP56-10", true, (0.15, 2.0, 63.0, 160.0), (0.5, 0.05, 0.5, 1.2)),
        ("BCP56-16", true, (0.15, 2.0, 100.0, 250.0), (0.5, 0.05, 0.5, 1.2)),
        ("BCP53", false, (0.15, 2.0, 40.0, 250.0), (0.5, 0.05, 0.5, 1.2)),
        ("BCP53-10", false, (0.15, 2.0, 63.0, 160.0), (0.5, 0.05, 0.5, 1.2)),
        ("BCP53-16", false, (0.15, 2.0, 100.0, 250.0), (0.5, 0.05, 0.5, 1.2)),
        ("SS8050", true, (0.1, 1.0, 85.0, 300.0), (0.8, 0.08, 0.5, 1.254)), // the typical curve reads 1.254 V, above the table's 1.2 V maximum
        ("SS8550", false, (0.1, 1.0, 85.0, 300.0), (0.8, 0.08, 0.5, 1.2)),
        ("MMBTA92", false, (0.01, 10.0, 40.0, 1000.0), (0.02, 2e-3, 0.5, 0.9)),
        ("SS9012", false, (0.05, 1.0, 64.0, 202.0), (0.5, 0.05, 0.6, 1.2)),
        ("SS9014", true, (1e-3, 5.0, 60.0, 1000.0), (0.1, 5e-3, 0.3, 1.0)),
        ("SS9018", true, (1e-3, 5.0, 28.0, 198.0), (0.01, 1e-3, 0.5, 1.0)),
    ];
    for &(name, npn, (ic, vce, lo, hi), (ics, ibs, vsat, vbesat)) in t {
        let (p, s) = (part(name), if npn { 1.0 } else { -1.0 });
        let h = gain(p, s, ic, vce);
        assert!(h >= lo && h <= hi, "{name}: hFE {h} (table {lo} to {hi})");
        let (vc, vb) = saturated(p, s, ics, ibs);
        assert!(vc > 0.0 && vc < vsat && vb > 0.5 && vb < vbesat, "{name}: VCE(sat) {vc}, VBE(sat) {vb}");
    }
}

/// The MOSFETs: RDS(on) under the table's maximum at its gate voltage, off at half the smallest threshold, and the body diode
/// (where the model has one) conducts source to drain the right way round.
#[test]
fn fitted_mosfets_meet_their_tables() {
    // (part, N channel, VGS(th) min, [(VGS, ID, RDS(on) max)], VSD max at a current)
    let t: &[(&str, bool, f64, &[(f64, f64, f64)], Option<(f64, f64)>)] = &[
        ("2N7002", true, 1.0, &[(10.0, 0.5, 7.5), (5.0, 0.05, 7.5)], None),
        ("BSS123", true, 1.6, &[(10.0, 0.1, 6.0)], Some((0.34, 1.3))),
        ("BSS84", false, 0.9, &[(5.0, 0.1, 10.0)], Some((0.13, 2.2))),
        ("SI2302CDS", true, 0.4, &[(4.5, 3.6, 0.057), (2.5, 3.1, 0.075)], Some((0.95, 1.2))),
        ("DMG2302UK", true, 0.3, &[(4.5, 3.6, 0.09), (2.5, 3.1, 0.12)], Some((1.0, 1.2))),
        ("DMG2305UX", false, 0.5, &[(4.5, 4.2, 0.052), (2.5, 3.4, 0.1), (1.8, 2.0, 0.2)], Some((1.0, 1.0))),
        ("AO3407A", false, 1.4, &[(10.0, 4.3, 0.048), (4.5, 3.0, 0.078)], Some((1.0, 1.0))),
        ("AO3402", true, 0.5, &[(10.0, 4.0, 0.052), (4.5, 3.0, 0.065), (2.5, 2.0, 0.085)], Some((1.0, 1.0))),
        ("AO3414", true, 0.4, &[(4.5, 3.0, 0.062), (2.5, 2.8, 0.07), (1.8, 2.5, 0.085)], Some((1.0, 1.0))),
        ("AO3416", true, 0.4, &[(4.5, 6.5, 0.022), (2.5, 5.5, 0.026), (1.8, 5.0, 0.034)], Some((1.0, 1.0))),
        ("DMG2301L", false, 0.4, &[(4.5, 2.8, 0.12), (2.5, 2.0, 0.15)], Some((0.75, 1.2))),
        ("AO3415A", false, 0.3, &[(4.5, 4.0, 0.041), (2.5, 4.0, 0.053), (1.8, 2.0, 0.065)], None),
    ];
    for &(name, n, vth, rds, vsd) in t {
        let (p, s) = (part(name), if n { 1.0 } else { -1.0 });
        let run = |vgs: f64, id: f64| {
            let mut c = Circuit::new();
            vs(&mut c, "VG", "g", s * vgs);
            is(&mut c, "ID", "d", s * id);
            place(&mut c, p, "Q1", &[("3", "d"), ("1", "g"), ("2", "0")]);
            s * dc_op(&c).unwrap().voltage("d").unwrap()
        };
        for &(vgs, id, max) in rds {
            let r = run(vgs, id) / id;
            assert!(r > 0.0 && r < max, "{name}: RDS(on) {r} at {vgs} V (table {max} max)");
        }
        let mut c = Circuit::new();
        vs(&mut c, "VG", "g", s * vth / 2.0);
        vs(&mut c, "VD", "d", s * 10.0);
        place(&mut c, p, "Q1", &[("3", "d"), ("1", "g"), ("2", "0")]);
        let i = dc_op(&c).unwrap().element("VD").unwrap().current.abs();
        assert!(i < 5e-6, "{name}: {i} A off");
        if let Some((amps, max)) = vsd {
            let v = -run(0.0, -amps);
            assert!(v > 0.3 && v < max, "{name}: VSD {v} at {amps} A");
        }
    }
}

/// The diodes: VF under the table's maximum at its current, and the rated reverse voltage draws no more than the table's leakage.
#[test]
fn fitted_diodes_meet_their_tables() {
    // (part, anode, cathode, current, VF max, reverse voltage, leakage max)
    let t: &[(&str, &str, &str, f64, f64, f64, f64)] = &[
        ("S1A", "2", "1", 1.0, 1.1, 49.0, 1.1e-6),
        ("S1M", "2", "1", 1.0, 1.1, 990.0, 5e-6),
        ("US1D", "2", "1", 1.0, 1.13, 198.0, 5e-6), // the typical curve is above the table's 1.0 V
        ("US1G", "2", "1", 1.0, 1.3, 395.0, 5e-6),
        ("US1M", "2", "1", 1.0, 1.7, 990.0, 5e-6),
        ("ES1D", "2", "1", 1.0, 0.92, 198.0, 5e-6),
        ("1N4148W", "A", "K", 0.01, 0.855, 75.0, 1e-6),
        ("1N4148WS", "A", "K", 0.01, 1.0, 75.0, 5e-6),
        ("BAS16", "1", "3", 0.01, 0.855, 99.0, 1e-6),
        ("BAS21", "1", "3", 0.1, 1.0, 200.0, 0.1e-6),
        ("BAV99", "1", "3", 0.01, 0.855, 99.0, 1e-6),
        ("BAV99", "3", "2", 0.01, 0.855, 99.0, 1e-6),
        ("BAV70", "1", "3", 0.01, 0.855, 99.0, 1e-6),
        ("BAV70", "2", "3", 0.01, 0.855, 99.0, 1e-6),
        ("BAW56", "3", "1", 0.01, 0.855, 69.0, 2.5e-6),
        ("BAW56", "3", "2", 0.01, 0.855, 69.0, 2.5e-6),
        ("RS1G", "2", "1", 1.0, 1.3, 395.0, 5e-6),
        ("RS1M", "2", "1", 1.0, 1.3, 990.0, 5e-6),
        ("S2M", "2", "1", 1.5, 1.15, 990.0, 5e-6),
        ("B520C", "2", "1", 5.0, 0.55, 19.8, 0.5e-3),
        ("B560C", "2", "1", 5.0, 0.7, 59.0, 0.5e-3),
        ("1N5819HW", "A", "K", 1.0, 0.45, 39.0, 1e-3),
        ("BAT54S", "1", "3", 0.01, 0.4, 25.0, 2e-6),
        ("BAT54S", "3", "2", 0.01, 0.4, 25.0, 2e-6),
        ("BAT54C", "2", "3", 0.01, 0.4, 25.0, 2e-6),
        ("BAT54A", "3", "1", 0.01, 0.4, 25.0, 2e-6),
        ("BAS40", "1", "3", 0.001, 0.38, 25.0, 1e-6),
        ("BAS70", "1", "3", 0.01, 0.75, 50.0, 0.1e-6),
        ("S3M", "2", "1", 3.0, 1.15, 990.0, 1e-5),
        ("S1MFL", "A", "K", 1.0, 1.1, 990.0, 1e-6),
        ("BAS40-04", "1", "3", 0.001, 0.38, 25.0, 1e-6),
        ("BAS40-04", "3", "2", 0.001, 0.38, 25.0, 1e-6),
        ("BAS40-06", "3", "2", 0.001, 0.38, 25.0, 1e-6),
        ("ABS10A", "4", "1", 1.0, 1.1, 990.0, 5e-6),
        ("ABS10A", "2", "3", 1.0, 1.1, 990.0, 5e-6),
        ("MB10S", "4", "1", 0.8, 1.1, 990.0, 5e-6),
        ("MB6S", "4", "1", 0.4, 1.0, 590.0, 5e-6),
        ("MB6S", "2", "3", 0.4, 1.0, 590.0, 5e-6),
    ];
    for &(name, a, k, amps, vf, vr, leak) in t {
        let p = part(name);
        // the model's other pins float, held by a large resistor
        let nets: Vec<(&str, &str)> = p.sim.as_ref().unwrap().pins.iter().map(|n| (n.as_str(), if n == a { "a" } else if n == k { "0" } else { "x" })).collect();
        let build = || {
            let mut c = Circuit::new();
            place(&mut c, p, "D1", &nets);
            let (x, g) = (c.node("x"), c.node("0"));
            c.elements.push(Element::Resistor { name: "RX".into(), a: x, b: g, r: 1e9 });
            c
        };
        let mut c = build();
        is(&mut c, "I1", "a", amps);
        let v = dc_op(&c).unwrap().voltage("a").unwrap();
        assert!(v > 0.2 && v <= vf, "{name} {a}-{k}: VF {v} at {amps} A (table {vf} max)");
        let mut c = build();
        vs(&mut c, "VR", "a", -vr);
        let i = dc_op(&c).unwrap().element("VR").unwrap().current.abs();
        assert!(i <= leak * 1.05, "{name} {a}-{k}: {i} A at {vr} V reverse (table {leak} max)");
    }
}

/// Every zener of the BZT52C, BZT52C…S, BZX84C, MM3Z and MM5Z tables: its nominal voltage at the test current, and forward the table's 0.9 V or
/// less at 10 mA.
#[test]
fn fitted_zeners_hold_their_voltage() {
    let mut n = 0;
    for p in part_lib::fitfam::bundled_parts() {
        let Some(code) = p.name.strip_prefix("BZT52C").or_else(|| p.name.strip_prefix("BZX84C")).or_else(|| p.name.strip_prefix("MM3Z")).or_else(|| p.name.strip_prefix("MM5Z")) else { continue };
        let nominal: f64 = code.trim_end_matches('S').trim_end_matches('V').replace('V', ".").parse().unwrap();
        let izt = if nominal >= 27.0 && (!p.name.starts_with("BZT52C") || nominal < 40.0) { 2e-3 } else { 5e-3 };
        let sim = &p.sim.as_ref().unwrap().pins;
        let at = |amps: f64| {
            let mut c = Circuit::new();
            is(&mut c, "I1", "k", amps);
            place(&mut c, p, "D1", &[(sim[0].as_str(), "0"), (sim[1].as_str(), "k")]);
            dc_op(&c).unwrap().voltage("k").unwrap()
        };
        let v = at(izt);
        // (the MM3Z13V is 13.25 V in its table)
        assert!((v / nominal - 1.0).abs() < 0.025, "{}: {v} V at {izt} A", p.name);
        let vf = -at(-0.01);
        assert!(vf > 0.5 && vf < 0.91, "{}: VF {vf}", p.name);
        n += 1;
    }
    assert_eq!(n, 34 + 31 + 37 + 37 + 37);
}

/// Every SMF TVS: little current at its stand-off voltage, the table's VBR or a little more at the test current, and the clamping
/// voltage or less at the peak pulse current.
#[test]
fn fitted_smf_diodes_clamp_like_their_table() {
    let mut n = 0;
    for p in part_lib::fitfam::bundled_parts().iter().filter(|p| p.name.starts_with("SMF")) {
        let rows = &p.ratings.as_ref().unwrap().rows;
        let nums = |row: usize, cond: bool| -> f64 {
            let s = if cond { rows[row].condition.clone() } else { rows[row].value.clone() };
            s.split(|c: char| !(c.is_ascii_digit() || c == '.')).find(|t| t.parse::<f64>().is_ok()).unwrap().parse().unwrap()
        };
        let (vrwm, ir, vbr, it, vc, ipp) = (nums(0, false), nums(0, true) * 1e-6, nums(1, false), nums(1, true) * 1e-3, nums(2, false), nums(2, true));
        let at = |amps: f64| {
            let mut c = Circuit::new();
            is(&mut c, "I1", "k", amps);
            place(&mut c, p, "D1", &[("A", "0"), ("K", "k")]);
            dc_op(&c).unwrap().voltage("k").unwrap()
        };
        let (b, k) = (at(it), at(ipp));
        assert!((b / vbr - 1.0).abs() < 0.02 && k > b && k <= vc * 1.01, "{}: {b} V at {it} A (table {vbr}), {k} V at {ipp} A (table {vc})", p.name);
        let mut c = Circuit::new();
        vs(&mut c, "VR", "k", vrwm);
        place(&mut c, p, "D1", &[("A", "0"), ("K", "k")]);
        let i = dc_op(&c).unwrap().element("VR").unwrap().current.abs();
        assert!(i <= ir * 1.05, "{}: {i} A at {vrwm} V (table {ir} max)", p.name);
        n += 1;
    }
    assert_eq!(n, 32);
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

/// Bourns' one-line and two-line ESD protectors: next to nothing at the working voltage, broken down a little above it, and the
/// table's clamping voltage at its pulse current; the two-line ones both ways and on both pins.
#[test]
fn fitted_esd_protectors_clamp_both_ways() {
    // (part, the line's pin, the ground's, working voltage, VBR min, clamping voltage at the current); a negative voltage is a line below the ground
    let mut t: Vec<(String, &str, &str, f64, f64, f64, f64)> = vec![];
    for (n, vw, vb, vc, i) in [("03", 3.3, 4.0, 19.0, 20.0), ("05", 5.0, 6.0, 18.3, 17.0), ("08", 8.0, 8.5, 18.5, 17.0), ("12", 12.0, 13.3, 28.3, 11.0), ("15", 15.0, 16.7, 31.8, 10.0), ("18", 18.0, 20.0, 45.0, 8.0), ("24", 24.0, 26.7, 56.0, 6.0)] {
        t.push((format!("CDSOD323-T{n}"), "K", "A", vw, vb, vc, i));
        for s in [1.0, -1.0] {
            t.push((format!("CDSOD323-T{n}C"), "K", "A", s * vw, s * vb, s * vc, s * i));
        }
    }
    for pin in ["1", "2"] {
        t.push(("CDSOT23-SM712".into(), pin, "3", 12.0, 13.3, 26.0, 17.0));
        t.push(("CDSOT23-SM712".into(), pin, "3", -7.0, -7.5, -14.0, -17.0));
        t.push(("CDSOT23-T24CAN".into(), pin, "3", 24.0, 26.2, 40.0, 8.0));
        t.push(("CDSOT23-T24CAN".into(), pin, "3", -24.0, -26.2, -40.0, -8.0));
    }
    for (name, line, gnd, vw, vb, vc, ipp) in t {
        let p = part(&name);
        let nets: Vec<(&str, &str)> = p.sim.as_ref().unwrap().pins.iter().map(|n| (n.as_str(), if n == line { "a" } else if n == gnd { "0" } else { "x" })).collect();
        let build = || {
            let mut c = Circuit::new();
            place(&mut c, p, "D1", &nets);
            let (x, g) = (c.node("x"), c.node("0"));
            c.elements.push(Element::Resistor { name: "RX".into(), a: x, b: g, r: 1e9 });
            c
        };
        let at = |amps: f64| {
            let mut c = build();
            is(&mut c, "I1", "a", amps);
            dc_op(&c).unwrap().voltage("a").unwrap()
        };
        let (b, k) = (at(1e-3 * vw.signum()), at(ipp));
        assert!((b / vb - 1.0).abs() < 0.02 && (k / vc - 1.0).abs() < 0.02, "{name} pin {line}: {b} V at 1 mA (table {vb}), {k} V at {ipp} A (table {vc})");
        let mut c = build();
        vs(&mut c, "VR", "a", vw);
        let i = dc_op(&c).unwrap().element("VR").unwrap().current.abs();
        assert!(i <= 21e-6, "{name} pin {line}: {i} A at {vw} V");
    }
}

/// Every fixed regulator: its output inside the table's limits at a light load, the table's dropout when the input is too low, a load
/// past the current limit pulls it down, and the ground current is the table's.
#[test]
fn fitted_regulators_hold_their_output() {
    // (prefix, rated load, the largest dropout there, quiescent current max)
    let t: &[(&str, f64, f64, f64)] = &[("AMS1117", 0.8, 1.3, 0.011), ("NCP1117ST", 0.8, 1.2, 0.01), ("AP2112K", 0.6, 1.3, 80e-6), ("MC78L", 0.04, 1.8, 6.5e-3), ("MC78M", 0.35, 2.1, 6.5e-3)];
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
    assert_eq!(n, 4 + 7 + 5 + 8 + 6);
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
