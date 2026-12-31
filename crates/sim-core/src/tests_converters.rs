//! The switching converters (TPS54331, TPS5430, TPS563201, AP6320x and the boost LM2577), each in its data sheet's circuit: the output
//! voltage and the efficiency its figures show.

use crate::settle::{SettleReading, SettleSettings, settle};
use crate::*;
use part_lib::{EXAMPLES, PartDef};

fn def(name: &str) -> PartDef {
    EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<PartDef>(t).unwrap()).find(|p| p.name == name).unwrap_or_else(|| panic!("{name}"))
}

/// The part with its pins on nets of their names in lower case (GND is ground); the soft start inside made `quick` (ms), so as not to wait for it.
fn place(c: &mut Circuit, name: &str, quick: Option<(&str, &str)>) {
    let d = def(name);
    let sim = d.sim.as_ref().unwrap();
    let nodes: Vec<usize> = sim
        .pins
        .iter()
        .map(|n| {
            let p = d.pins.iter().find(|p| &p.number == n).unwrap().name.to_lowercase();
            c.node(match p.as_str() {
                "gnd" => "0",
                "boot" | "vbst" => "bst",
                "ph" => "sw",
                "vsense" | "vfb" => "fb",
                "ena" => "en",
                p => p,
            })
        })
        .collect();
    let mut text = sim.text.clone();
    if let Some((from, to)) = quick {
        assert!(text.contains(from), "{name}: no {from}");
        text = text.replace(from, to);
    }
    add_subckt_instance(c, "U1", &sim.name, &text, &nodes).unwrap();
}

fn diode(c: &mut Circuit, k: &str, a: &str) {
    let d = def("1N5822");
    let sim = d.sim.unwrap();
    let nodes: Vec<usize> = sim.pins.iter().map(|n| c.node(if d.pins.iter().find(|p| &p.number == n).unwrap().name == "K" { k } else { a })).collect();
    if sim.kind == sch_core::SimKind::Model {
        add_model_instance(c, "D1", &sim.element, &sim.name, &sim.text, &nodes).unwrap();
    } else {
        add_subckt_instance(c, "D1", &sim.name, &sim.text, &nodes).unwrap();
    }
}

fn r(c: &mut Circuit, name: &str, a: &str, b: &str, ohms: f64) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Resistor { name: name.into(), a, b, r: ohms });
}

fn cap(c: &mut Circuit, name: &str, a: &str, f: f64, b: &str) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Capacitor { name: name.into(), a, b, c: f });
}

struct Buck {
    name: &'static str,
    vin: f64,
    l: f64,
    dcr: f64,
    cout: f64,
    /// The divider (none: FB on the output).
    fb: Option<(f64, f64)>,
    amps: f64,
    vout: f64,
    eff: f64,
    quick: (&'static str, &'static str),
}

fn run_buck(b: &Buck) -> SettleReading {
    let mut c = Circuit::new();
    let vin = c.node("vin");
    c.add(Element::vdc("V1", vin, 0, b.vin));
    place(&mut c, b.name, (!b.quick.0.is_empty()).then_some(b.quick));
    let (sw, lx) = (c.node("sw"), c.node("lx"));
    let out = if b.fb.is_some() { "out" } else { "fb" };
    c.add(Element::Inductor { name: "L1".into(), a: sw, b: lx, l: b.l });
    r(&mut c, "RL1", "lx", out, b.dcr);
    // (an electrolytic with its ESR for the one whose compensation counts on it)
    if b.name.starts_with("XL1509") {
        cap(&mut c, "COUT", out, b.cout, "esr");
        r(&mut c, "RESR", "esr", "0", 0.05);
    } else {
        cap(&mut c, "COUT", out, b.cout, "0");
    }
    cap(&mut c, "CBST", "bst", 100e-9, "sw");
    if let Some((hi, lo)) = b.fb {
        r(&mut c, "R1", "out", "fb", hi);
        r(&mut c, "R2", "fb", "0", lo);
    }
    r(&mut c, "RL", out, "0", b.vout / b.amps);
    match b.name {
        "TPS54331D" => {
            cap(&mut c, "CSS", "ss", 200e-12, "0");
            r(&mut c, "RC", "comp", "cz", 29.4e3);
            cap(&mut c, "CC", "cz", 1e-9, "0");
            cap(&mut c, "CP", "comp", 47e-12, "0");
            diode(&mut c, "sw", "0");
        }
        "TPS5430DDA" | "XL1509-3.3" | "XL1509-5.0" | "XL1509-12" => diode(&mut c, "sw", "0"),
        "TPS563201DDC" => r(&mut c, "REN", "vin", "en", 10e3),
        _ => {}
    }
    settle(&c, &SettleSettings { tstep: 40e-9, limit: if b.name.starts_with("XL1509") { 6e-3 } else { 1.5e-3 }, tol: 5e-3, loads: vec!["RL".into()], ..Default::default() }, None).unwrap().0
}

/// The first ones are run each time.
const FAST: usize = 5;
const BUCKS: &[Buck] = &[
    Buck { name: "TPS54331D", vin: 14.0, l: 6.8e-6, dcr: 0.03, cout: 94e-6, fb: Some((10.2e3, 3.24e3)), amps: 2.9, vout: 3.318, eff: 0.845, quick: ("", "") },
    Buck { name: "TPS563201DDC", vin: 12.0, l: 2.2e-6, dcr: 0.02, cout: 44e-6, fb: Some((33.2e3, 10e3)), amps: 1.0, vout: 3.318, eff: 0.892, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "AP63200WU", vin: 24.0, l: 6.8e-6, dcr: 0.03, cout: 44e-6, fb: Some((157e3, 30e3)), amps: 1.0, vout: 4.99, eff: 0.91, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "AP63203WU", vin: 12.0, l: 3.9e-6, dcr: 0.03, cout: 44e-6, fb: None, amps: 1.0, vout: 3.3, eff: 0.0, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "AP63205WU", vin: 24.0, l: 4.7e-6, dcr: 0.03, cout: 44e-6, fb: None, amps: 1.0, vout: 5.0, eff: 0.0, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "TPS54331D", vin: 14.0, l: 6.8e-6, dcr: 0.03, cout: 94e-6, fb: Some((10.2e3, 3.24e3)), amps: 1.0, vout: 3.318, eff: 0.868, quick: ("", "") },
    Buck { name: "TPS5430DDA", vin: 12.0, l: 15e-6, dcr: 0.035, cout: 220e-6, fb: Some((10e3, 3.24e3)), amps: 1.0, vout: 4.99, eff: 0.922, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "TPS5430DDA", vin: 12.0, l: 15e-6, dcr: 0.035, cout: 220e-6, fb: Some((10e3, 3.24e3)), amps: 2.9, vout: 4.99, eff: 0.887, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "TPS563201DDC", vin: 12.0, l: 2.2e-6, dcr: 0.02, cout: 44e-6, fb: Some((33.2e3, 10e3)), amps: 0.3, vout: 3.318, eff: 0.89, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "TPS563201DDC", vin: 12.0, l: 2.2e-6, dcr: 0.02, cout: 44e-6, fb: Some((33.2e3, 10e3)), amps: 2.9, vout: 3.318, eff: 0.865, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "AP63200WU", vin: 12.0, l: 6.8e-6, dcr: 0.03, cout: 44e-6, fb: Some((157e3, 30e3)), amps: 0.1, vout: 4.99, eff: 0.918, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "AP63200WU", vin: 12.0, l: 6.8e-6, dcr: 0.03, cout: 44e-6, fb: Some((157e3, 30e3)), amps: 1.0, vout: 4.99, eff: 0.942, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "AP63200WU", vin: 12.0, l: 6.8e-6, dcr: 0.03, cout: 44e-6, fb: Some((157e3, 30e3)), amps: 1.9, vout: 4.99, eff: 0.913, quick: ("Bss gnd ssi I=1n*", "Bss gnd ssi I=1n*20*") },
    Buck { name: "XL1509-5.0", vin: 12.0, l: 68e-6, dcr: 0.05, cout: 180e-6, fb: None, amps: 2.0, vout: 5.0, eff: 0.82, quick: ("", "") },
    Buck { name: "XL1509-3.3", vin: 12.0, l: 68e-6, dcr: 0.05, cout: 180e-6, fb: None, amps: 2.0, vout: 3.3, eff: 0.75, quick: ("", "") },
    Buck { name: "XL1509-12", vin: 25.0, l: 68e-6, dcr: 0.05, cout: 180e-6, fb: None, amps: 2.0, vout: 12.0, eff: 0.9, quick: ("", "") },
];

fn check(rows: &[Buck]) {
    let bad: Vec<String> = par_map(rows, |b| {
        let s = run_buck(b);
        let (v, e) = (s.loads[0].volts, s.efficiency.unwrap());
        // the 1.1 MHz ones have no efficiency figure: only the voltage is the data sheet's
        let ok = (v / b.vout - 1.0).abs() < 0.01 && (b.eff == 0.0 || (e - b.eff).abs() < 0.021);
        (!ok).then(|| format!("{} at {} V, {} A: {v:.3} V for {}, {e:.3} for {}", b.name, b.vin, b.amps, b.vout, b.eff))
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn the_buck_converters_give_their_voltages_and_efficiencies() {
    check(&BUCKS[..FAST]);
}

#[test]
#[ignore = "30 s: light and full loads as well; run it when a buck's model changes"]
fn the_buck_converters_follow_their_efficiency_figures() {
    check(BUCKS);
}

/// The LM2577 in the data sheet's test circuit (5 V to 12 V at 0.8 A, 100 uH), its soft start made quick.
fn lm2577(cout: f64) -> Circuit {
    let mut c = Circuit::new();
    let vin = c.node("vin");
    c.add(Element::vdc("V1", vin, 0, 5.0));
    let d = def("LM2577T-ADJ");
    let sim = d.sim.as_ref().unwrap();
    let nodes: Vec<usize> = ["comp", "fb", "0", "sw", "vin"].iter().map(|n| c.node(n)).collect();
    assert_eq!(sim.pins, ["1", "2", "3", "4", "5"]);
    assert!(sim.text.contains(",5e-06+0.000195"));
    add_subckt_instance(&mut c, "U1", &sim.name, &sim.text.replace(",5e-06+0.000195", ",2e-4+0"), &nodes).unwrap();
    let (a, b) = (c.node("vin"), c.node("lx"));
    c.add(Element::Inductor { name: "L1".into(), a, b, l: 100e-6 });
    r(&mut c, "RL1", "lx", "sw", 0.08);
    diode(&mut c, "out", "sw");
    cap(&mut c, "COUT", "out", cout, "0");
    r(&mut c, "R1", "out", "fb", 17.4e3);
    r(&mut c, "R2", "fb", "0", 2e3);
    r(&mut c, "RC", "comp", "cz", 2.2e3);
    cap(&mut c, "CC", "cz", 330e-9, "0");
    r(&mut c, "RL", "out", "0", 15.0);
    c
}

/// 12 V and 80 % once settled.
#[test]
#[ignore = "20 s: the whole start with 680 uF; run it when the LM2577's model changes"]
fn the_lm2577_steps_five_volts_up_to_twelve() {
    let s = settle(&lm2577(680e-6), &SettleSettings { tstep: 400e-9, limit: 20e-3, tol: 3e-3, loads: vec!["RL".into()], ..Default::default() }, None).unwrap().0;
    let (v, e) = (s.loads[0].volts, s.efficiency.unwrap());
    assert!(s.settled && (v - 1.23 * 9.7).abs() < 0.1, "{v} V, {s:?}");
    assert!((s.freq - 52e3).abs() < 1e3, "{} Hz", s.freq);
    assert!((0.78..0.88).contains(&e), "efficiency {e}: {s:?}");
}

/// The start into a small capacitor: the output passes 9 V, the coil's current held at the switch's limit of 4.3 A.
#[test]
fn the_lm2577_starts_up_at_its_current_limit() {
    let t = transient(&lm2577(47e-6), &TranSettings { tstop: 1.6e-3, tstep: 400e-9, uic: true }).unwrap();
    let at = |n: &str| t.signal(n).unwrap().values.clone();
    let out = at("V(out)");
    assert!(*out.last().unwrap() > 9.0, "{:?}", out.last());
    // (from 0.6 ms on: the first charge of the capacitor through the diode is the coil's alone)
    let late: Vec<f64> = at("I(L1)").iter().zip(&t.time).filter(|(_, t)| **t > 0.6e-3).map(|(i, _)| i.abs()).collect();
    let peak = late.iter().cloned().fold(0.0, f64::max);
    assert!((2.5..4.6).contains(&peak), "{peak} A");
}
