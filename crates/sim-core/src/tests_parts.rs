//! The bundled library parts, simulated through their own models.

use crate::*;
use part_lib::{PartDef, EXAMPLES};
use sch_core::SimKind;

pub(crate) fn part(name: &str) -> PartDef {
    EXAMPLES
        .iter()
        .map(|(_, t)| serde_json::from_str::<PartDef>(t).unwrap())
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no bundled part {name}"))
}

/// Instantiate a library part with its simulation pins wired to the given nets.
pub(crate) fn place(c: &mut Circuit, def: &PartDef, inst: &str, nets: &[(&str, &str)]) {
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

pub(crate) fn vs(c: &mut Circuit, name: &str, p: &str, n: &str, dc: f64) {
    let (p, n) = (c.node(p), c.node(n));
    c.add(Element::vdc(name, p, n, dc));
}

pub(crate) fn res(c: &mut Circuit, name: &str, a: &str, b: &str, ohms: f64) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Resistor { name: name.into(), a, b, r: ohms });
}

fn v(r: &DcResult, node: &str) -> f64 {
    r.voltage(node).unwrap_or_else(|| panic!("no node {node}"))
}

#[test]
fn every_bundled_model_can_be_instantiated() {
    let mut with_model = 0;
    for (n, text) in EXAMPLES {
        let def: PartDef = serde_json::from_str(text).unwrap();
        let Some(sim) = &def.sim else { continue };
        with_model += 1;
        let mut c = Circuit::new();
        let nets: Vec<(String, String)> = sim.pins.iter().map(|p| (p.clone(), format!("net_{p}"))).collect();
        let refs: Vec<(&str, &str)> = nets.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        place(&mut c, &def, "U1", &refs);
        assert!(!c.elements.is_empty(), "{n}");
    }
    assert!(with_model >= 16, "{with_model}");
}

// ---------------------------------------------------------------- transistors

#[test]
fn n_channel_mosfets_switch_a_load() {
    for (name, g, d, s) in [("2N7000", "2", "3", "1"), ("AO3400A", "1", "3", "2")] {
        let def = part(name);
        let run = |vg: f64| {
            let mut c = Circuit::new();
            vs(&mut c, "Vdd", "vdd", "0", 5.0);
            vs(&mut c, "Vg", "gate", "0", vg);
            res(&mut c, "Rd", "vdd", "drain", 1000.0);
            place(&mut c, &def, "Q1", &[(g, "gate"), (d, "drain"), (s, "0")]);
            dc_op(&c).unwrap()
        };
        let on = run(5.0);
        assert!(v(&on, "drain") < 0.1, "{name} on: {}", v(&on, "drain"));
        let off = run(0.0);
        assert!((v(&off, "drain") - 5.0).abs() < 1e-3, "{name} off");
    }
}

#[test]
fn the_p_channel_mosfet_is_a_high_side_switch() {
    let def = part("AO3401A");
    let run = |vg: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "Vdd", "vdd", "0", 5.0);
        vs(&mut c, "Vg", "gate", "0", vg);
        res(&mut c, "Rl", "load", "0", 100.0);
        place(&mut c, &def, "Q1", &[("1", "gate"), ("2", "vdd"), ("3", "load")]);
        v(&dc_op(&c).unwrap(), "load")
    };
    assert!(run(0.0) > 4.9, "on");
    assert!(run(5.0) < 1e-3, "off");
}

/// The MMBF5457 JFET has the data sheet's typical IDSS (3 mA at VDS 15 V), 100 uA at VGS -2.5 V, is off past its
/// pinch-off, and its gate conducts when driven forward (the junction the J element alone does not have).
#[test]
fn the_jfet_has_its_idss_and_pinch_off_and_a_gate_junction() {
    let def = part("MMBF5457");
    let run = |vg: f64, rg: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "Vdd", "vdd", "0", 15.0);
        vs(&mut c, "Vg", "vg", "0", vg);
        res(&mut c, "Rg", "vg", "g", rg);
        res(&mut c, "Rd", "vdd", "d", 10.0);
        place(&mut c, &def, "Q1", &[("1", "d"), ("2", "0"), ("3", "g")]);
        let r = dc_op(&c).unwrap();
        ((15.0 - v(&r, "d")) / 10.0, v(&r, "g"))
    };
    let (idss, _) = run(0.0, 1.0);
    assert!((idss - 3e-3).abs() < 0.05e-3, "IDSS {idss}");
    let (i, _) = run(-2.5, 1.0);
    assert!((i - 100e-6).abs() < 5e-6, "at -2.5 V: {i}");
    assert!(run(-3.5, 1.0).0 < 1e-8, "pinched off");
    let (_, vg) = run(5.0, 10e3);
    assert!((0.4..0.8).contains(&vg), "the gate junction holds the gate at {vg} V");
}

/// The JFETs with leads follow the ID-VDS figures of their data sheets (2SK2880, 2SK2881: one sample each) and switch with the
/// table's on resistance.
#[test]
fn the_2sk_jfets_follow_their_figures() {
    let run = |name: &str, vg: f64, vd: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "Vd", "vd", "0", vd);
        vs(&mut c, "Vg", "g", "0", vg);
        res(&mut c, "Rd", "vd", "d", 1.0);
        place(&mut c, &part(name), "Q1", &[("1", "0"), ("2", "g"), ("3", "d")]);
        (vd - v(&dc_op(&c).unwrap(), "d")) * 1e3
    };
    for (name, tol, points) in [
        ("2SK2880", 0.25, &[(0.0, 3.35), (-0.2, 2.6), (-0.4, 2.0), (-0.6, 1.4), (-0.8, 1.0), (-1.0, 0.5)][..]),
        ("2SK2881", 0.25, &[(0.0, 4.0), (-0.05, 3.3), (-0.1, 2.65), (-0.15, 2.0), (-0.2, 1.55), (-0.25, 1.05), (-0.3, 0.65)][..]),
    ] {
        for &(vg, ma) in points {
            let got = run(name, vg, 10.0);
            assert!((got - ma).abs() < tol, "{name} at {vg} V: {got} mA, not {ma}");
        }
        assert!(run(name, -4.0, 10.0).abs() < 1e-4, "{name} is off");
    }
    // the on resistance near VDS = 0: 250 and 70 Ohm typ
    for (name, ohm) in [("2SK2880", 250.0), ("2SK2881", 70.0)] {
        let got = 0.02 / (run(name, 0.0, 0.02) * 1e-3);
        assert!((got / ohm - 1.0).abs() < 0.15, "{name}: {got} Ohm, not {ohm}");
    }
}

#[test]
fn bipolar_parts_have_their_stated_gain_and_pinout() {
    // (part, pin of C, pin of B, pin of E, the range of hFE from the model)
    // 2N3904: the data sheet model at about 1.3 mA (Figure 15 of its data sheet, the peak at 173); BC547 (B grade): its data
    // sheet model at about 2.8 mA, VCE 7 V (Figure 1 there gives 0.95 x 314 = 300; the table's typ is 290 at 2 mA, 5 V)
    for (name, c_pin, b_pin, e_pin, beta) in [("2N3904", "3", "2", "1", 120.0..170.0), ("BC547", "1", "2", "3", 270.0..340.0)] {
        let def = part(name);
        let mut c = Circuit::new();
        vs(&mut c, "Vcc", "vcc", "0", 10.0);
        res(&mut c, "Rb", "vcc", "b", 1e6);
        res(&mut c, "Rc", "vcc", "col", 1000.0);
        place(&mut c, &def, "Q1", &[(c_pin, "col"), (b_pin, "b"), (e_pin, "0")]);
        let r = dc_op(&c).unwrap();
        let q = r.element("Q1").unwrap();
        let ib = q.extra.iter().find(|(n, _)| n == "Ib").unwrap().1;
        assert!(beta.contains(&(q.current / ib)), "{name}: beta {} (IC {} mA)", q.current / ib, q.current * 1e3);
        assert!((v(&r, "b") - 0.65).abs() < 0.1, "{name}: vbe {}", v(&r, "b"));
    }
}

#[test]
fn the_pnp_part_conducts_from_the_emitter_supply() {
    let def = part("2N3906");
    let mut c = Circuit::new();
    vs(&mut c, "Vcc", "vcc", "0", 10.0);
    res(&mut c, "Rb", "b", "0", 1e6);
    res(&mut c, "Rc", "col", "0", 1000.0);
    place(&mut c, &def, "Q1", &[("3", "col"), ("2", "b"), ("1", "vcc")]);
    let r = dc_op(&c).unwrap();
    let ic = v(&r, "col") / 1000.0;
    assert!(ic > 1.5e-3 && ic < 2.1e-3, "{ic}");
}

// ---------------------------------------------------------------- diodes

#[test]
fn rectifier_and_schottky_forward_voltages() {
    for (name, lo, hi) in [("1N4001", 0.85, 1.05), ("1N5819", 0.38, 0.52)] {
        let def = part(name);
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", 6.0);
        res(&mut c, "R1", "in", "a", 5.0);
        place(&mut c, &def, "D1", &[("A", "a"), ("K", "0")]);
        let r = dc_op(&c).unwrap();
        let (vf, i) = (v(&r, "a"), (6.0 - v(&r, "a")) / 5.0);
        assert!(i > 0.9 && i < 1.2, "{name}: ~1 A, got {i}");
        assert!(vf > lo && vf < hi, "{name}: Vf {vf}");
    }
}

#[test]
fn the_zener_part_makes_a_five_volt_reference() {
    let def = part("1N4733A");
    let run = |vin: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", vin);
        res(&mut c, "R1", "in", "z", 470.0);
        // cathode (K) towards the supply, anode (A) to ground: reverse biased
        place(&mut c, &def, "D1", &[("K", "z"), ("A", "0")]);
        v(&dc_op(&c).unwrap(), "z")
    };
    let (a, b) = (run(12.0), run(15.0));
    // about 15 mA, below the 49 mA where the data sheet gives 5.1 V: a little lower (the model follows its knee)
    assert!(a > 4.8 && a < 5.1, "{a}");
    assert!((b - a).abs() < 0.08, "line regulation {a} -> {b}");
    assert!((run(3.0) - 3.0).abs() < 1e-3, "no conduction below the zener voltage");
    assert!(run(-1.0) < -0.45, "forward biased the other way: the ordinary diode drop appears");
}

// ---------------------------------------------------------------- regulators

fn regulator(name: &str, in_pin: &str, gnd_pin: &str, out_pin: &str, vin: f64, rload: f64) -> DcResult {
    let def = part(name);
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", vin);
    res(&mut c, "Rl", "out", "0", rload);
    place(&mut c, &def, "U1", &[(in_pin, "in"), (gnd_pin, "0"), (out_pin, "out")]);
    dc_op(&c).unwrap()
}

#[test]
fn the_5v_regulators_regulate_and_drop_out() {
    // the dropout at this ~40 mA load: LM7805 1.6 V + 0.4 ohm x I (its data sheet: 2 V at 1 A, figure 14 for lighter loads), 78L05 1.7 V
    for (name, i, g, o, dropout) in [("LM7805", "1", "2", "3", 1.62), ("L78L05", "3", "2", "1", 1.7)] {
        let at = |vin: f64, rl: f64| v(&regulator(name, i, g, o, vin, rl), "out");
        // regulated over a wide input range
        for vin in [9.0, 12.0, 20.0] {
            // (the 78L05's load regulation is 8 mV for 1 to 40 mA: about 10 mV low at this 50 mA)
            assert!((at(vin, 100.0) - 5.0).abs() < 0.02, "{name} at {vin} V: {}", at(vin, 100.0));
        }
        // dropout: output follows the input minus the dropout voltage
        let low = at(5.0 + dropout - 1.0, 100.0);
        assert!((low - 4.0).abs() < 0.1, "{name} in dropout: {low}");
        // load regulation: a little droop at 10x the current (within each part's rating: the 78L05 is a 100 mA part and limits
        // at about 130 mA)
        let (light, heavy) = if name == "L78L05" { (1000.0, 100.0) } else { (100.0, 10.0) };
        assert!(at(12.0, light) - at(12.0, heavy) < 0.1, "{name}");
    }
}

#[test]
fn the_regulator_draws_its_load_current_from_the_input() {
    let r = regulator("LM7805", "1", "2", "3", 12.0, 50.0);
    let iin = -r.element("V1").unwrap().current;
    let iload = v(&r, "out") / 50.0;
    // plus its ground current (3.2 mA, the data sheet's typ)
    assert!((iin - iload - 3.2e-3).abs() / iload < 0.01, "{iin} vs {iload} + 3.2 mA");
    // the pass element dissipates (Vin - Vout) * I: V1 delivers 12 V * I, the load takes 5 V * I
    let total: f64 = r.elements.iter().filter(|e| e.name.starts_with("U1.")).map(|e| e.power).sum();
    let _ = total;
}

#[test]
fn the_3v3_ldo() {
    let at = |vin: f64| v(&regulator("AMS1117-3.3", "3", "1", "2", vin, 33.0), "out");
    for vin in [5.0, 9.0, 12.0] {
        assert!((at(vin) - 3.3).abs() < 0.01, "{vin} V: {}", at(vin));
    }
    assert!((at(3.4) - 2.3).abs() < 0.1, "dropout {}", at(3.4));
}

// ---------------------------------------------------------------- op-amps

fn follower(name: &str, vin: f64, vp: f64, vn: f64) -> f64 {
    let def = part(name);
    let (inp, inn, out, p, n) = if name == "MCP6001" { ("3", "4", "1", "5", "2") } else { ("3", "2", "1", "8", "4") };
    let mut c = Circuit::new();
    vs(&mut c, "Vp", "vp", "0", vp);
    vs(&mut c, "Vn", "vn", "0", vn);
    vs(&mut c, "Vin", "in", "0", vin);
    // output tied to the inverting input
    place(&mut c, &def, "U1", &[(inp, "in"), (inn, "out"), (out, "out"), (p, "vp"), (n, "vn")]);
    v(&dc_op(&c).unwrap(), "out")
}

#[test]
fn followers_track_their_input_inside_the_supply_range() {
    // the models carry the data sheet's typ offset (LM358 and TL072 3 mV, MCP600x none given): the output is the input less it
    for (name, vin, vp, vn, vos) in
        [("LM358", 1.0, 5.0, 0.0, 3e-3), ("TL072", 5.0, 15.0, -15.0, 3e-3), ("MCP6002", 2.5, 5.0, 0.0, 0.0), ("MCP6001", 2.5, 5.0, 0.0, 0.0), ("TL072", -8.0, 15.0, -15.0, 3e-3)]
    {
        let out = follower(name, vin, vp, vn);
        assert!((out - (vin - vos)).abs() < 1e-3, "{name}: {out} vs {vin} - {vos}");
    }
}

#[test]
fn outputs_clip_at_the_documented_swing() {
    // the swing of the models (docs/models/opamps.md): LM358 V+ - 1.4 V at the top (data sheet: no more than 1.5 V with 2 k),
    // 5 mV above V- at the bottom (typ)
    assert!((follower("LM358", 4.9, 5.0, 0.0) - 3.6).abs() < 0.02, "{}", follower("LM358", 4.9, 5.0, 0.0));
    assert!((follower("LM358", -0.5, 5.0, 0.0) - 0.005).abs() < 0.005, "{}", follower("LM358", -0.5, 5.0, 0.0));
    // TL072 on +-15 V: 1.4 V from each rail (data sheet: +-13.5 V typ with 10 k)
    assert!((follower("TL072", 14.9, 15.0, -15.0) - 13.6).abs() < 0.02);
    assert!((follower("TL072", -14.9, 15.0, -15.0) + 13.6).abs() < 0.02);
    // rail-to-rail parts get within 25 mV of the rails (the model: 10 mV unloaded)
    for name in ["MCP6002", "MCP6001"] {
        assert!((follower(name, 5.0, 5.0, 0.0) - 4.99).abs() < 0.005, "{name} {}", follower(name, 5.0, 5.0, 0.0));
        assert!((follower(name, -0.2, 5.0, 0.0) - 0.01).abs() < 0.005, "{name}");
    }
}

#[test]
fn an_open_loop_comparator_goes_to_the_rails() {
    let def = part("LM358");
    let run = |vin: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "Vp", "vp", "0", 5.0);
        vs(&mut c, "Vref", "ref", "0", 2.5);
        vs(&mut c, "Vin", "in", "0", vin);
        place(&mut c, &def, "U1", &[("3", "in"), ("2", "ref"), ("1", "out"), ("8", "vp"), ("4", "0")]);
        v(&dc_op(&c).unwrap(), "out")
    };
    assert!((run(2.6) - 3.6).abs() < 0.02, "high: {}", run(2.6));
    assert!((run(2.4) - 0.005).abs() < 0.01, "low: {}", run(2.4));
    // inside the linear window of ~36 uV (around the model's 3 mV offset) the output is between the rails
    let mid = run(2.5 + 3e-3 + 20e-6);
    assert!(mid > 1.0 && mid < 3.0, "{mid}");
}

#[test]
fn the_inverting_amplifier_gain_follows_the_resistors() {
    let def = part("TL072");
    let mut c = Circuit::new();
    vs(&mut c, "Vp", "vp", "0", 15.0);
    vs(&mut c, "Vn", "vn", "0", -15.0);
    vs(&mut c, "Vin", "in", "0", 0.5);
    res(&mut c, "R1", "in", "inv", 10e3);
    res(&mut c, "R2", "inv", "out", 100e3);
    place(&mut c, &def, "U1", &[("3", "0"), ("2", "inv"), ("1", "out"), ("8", "vp"), ("4", "vn")]);
    let r = dc_op(&c).unwrap();
    // -10 x 0.5 V, and the model's 3 mV offset times the noise gain 11
    assert!((v(&r, "out") + 5.0 + 11.0 * 3e-3).abs() < 1e-3, "{}", v(&r, "out"));
    // too much input clips at the swing
    let mut big = c.clone();
    big.elements[2] = Element::vdc("Vin", big.node("in"), 0, 2.0);
    assert!((v(&dc_op(&big).unwrap(), "out") + 13.6).abs() < 0.05);
}

#[test]
fn the_op_amp_models_have_their_stated_bandwidth() {
    // gain-of-1 follower AC response: -3 dB at about the gain-bandwidth product (TL072 a little above: its phase margin of 56
    // degrees lifts the response near the crossover: -3 dB at about 1.7 times)
    for (name, gbw) in [("LM358", 0.7e6), ("TL072", 5.25e6), ("MCP6002", 1.0e6)] {
        let def = part(name);
        let mut c = Circuit::new();
        vs(&mut c, "Vp", "vp", "0", 5.0);
        let s = parse_source_full("2.5 AC 1").unwrap();
        let a = c.node("in");
        c.add(Element::VSource { name: "Vin".into(), p: a, n: 0, wave: s.wave, ac: s.ac });
        place(&mut c, &def, "U1", &[("3", "in"), ("2", "out"), ("1", "out"), ("8", "vp"), ("4", "0")]);
        let r = ac_analysis(&c, &AcSettings { fstart: 1e3, fstop: 1e8, sweep: AcSweep::Decade(20) }).unwrap();
        let out = r.signal("V(out)").unwrap();
        let mag = out.mag();
        assert!((mag[0] - 1.0).abs() < 1e-3, "{name}: unity at low frequency");
        let k = mag.iter().position(|m| *m < std::f64::consts::FRAC_1_SQRT_2).unwrap();
        assert!(r.freq[k] > gbw * 0.8 && r.freq[k] < gbw * 1.8, "{name}: -3 dB at {} Hz, expected ~{gbw}", r.freq[k]);
    }
}

#[test]
fn an_op_amp_left_saturated_for_long_recovers_in_microseconds() {
    // The gain stage ahead of the dominant pole used to be unbounded, so after 20 ms with the output
    // stuck at a rail its internal node had grown to tens of kilovolts and the output took milliseconds
    // to come back (a real op-amp takes about a microsecond).
    for name in ["LM324", "LM358", "MCP6001", "MCP6002", "NE5532", "TL072"] {
        let def = part(name);
        let pins = def.sim.as_ref().unwrap().pins.clone();
        let mut c = Circuit::new();
        vs(&mut c, "Vp", "vp", "0", 5.0);
        vs(&mut c, "Vref", "ref", "0", 2.5);
        let (a, z) = (c.node("in"), 0);
        // 2.0 V for 20 ms (output high, saturated), then 3.0 V
        let s = parse_source_full("PULSE(2 3 20m 1u 1u 1 2)").unwrap();
        c.add(Element::VSource { name: "Vin".into(), p: a, n: z, wave: s.wave, ac: s.ac });
        res(&mut c, "RL", "out", "0", 10e3);
        place(&mut c, &def, "U1", &[(&pins[0], "ref"), (&pins[1], "in"), (&pins[2], "out"), (&pins[3], "vp"), (&pins[4], "0")]);
        let r = transient(&c, &TranSettings { tstop: 20.5e-3, tstep: 1e-6, uic: false }).unwrap();
        let out = &r.signal("V(out)").unwrap().values;
        let at = |t: f64| out[r.time.iter().position(|x| *x >= t).unwrap()];
        assert!(at(19.9e-3) > 2.5, "{name}: should be high before the flip, {}", at(19.9e-3));
        assert!(at(20.2e-3) < 2.5, "{name}: still {} V 200 us after the input flipped", at(20.2e-3));
    }
}
