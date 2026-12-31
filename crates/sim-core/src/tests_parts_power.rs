//! Power and sensor parts of the bundled library, simulated through their own models.

use crate::test_kit::{part, place, vs};
use crate::*;
use part_lib::PartDef;

fn res(c: &mut Circuit, name: &str, a: &str, b: &str, ohms: f64) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Resistor { name: name.into(), a, b, r: ohms });
}

fn v(r: &DcResult, node: &str) -> f64 {
    r.voltage(node).unwrap_or_else(|| panic!("no node {node}"))
}

#[test]
fn temp_in_an_expression_follows_the_circuit_temperature() {
    let mut c = Circuit::new();
    let n = c.node("n");
    let expr = Expr::parse("temp/100", &mut |_: &str| n, &|s: &str| s.to_string()).unwrap();
    c.add(Element::BSource { name: "B1".into(), p: n, n: 0, voltage: true, expr });
    res(&mut c, "R1", "n", "0", 1e3);
    assert!((v(&dc_op(&c).unwrap(), "n") - 0.27).abs() < 1e-6, "27 degrees when nothing is set");
    assert!((v(&dc_op(&c.at_temperature(100.0)).unwrap(), "n") - 1.0).abs() < 1e-6);
    assert!((v(&dc_op(&c.at_temperature(-10.0)).unwrap(), "n") + 0.1).abs() < 1e-6);
}

#[test]
fn the_temperature_sensors_follow_the_temperature() {
    let run = |name: &str, vcc: f64, t: f64| {
        let def = part(name);
        let mut c = Circuit::new();
        vs(&mut c, "Vcc", "vcc", "0", vcc);
        res(&mut c, "Rl", "out", "0", 100e3);
        place(&mut c, &def, "U1", &[("1", "vcc"), ("2", "out"), ("3", "0")]);
        v(&dc_op(&c.at_temperature(t)).unwrap(), "out")
    };
    for (t, want) in [(25.0, 0.25), (100.0, 1.0)] {
        let got = run("LM35", 5.0, t);
        assert!((got - want).abs() < 0.01, "LM35 at {t}: {got}");
    }
    assert!(run("LM35", 5.0, -20.0) < 0.01, "single supply LM35 stops at 0 V");
    assert!(run("LM35", 2.0, 25.0) < 0.05, "LM35 is off below its supply range");
    for (t, want) in [(25.0, 0.75), (100.0, 1.5), (-20.0, 0.3)] {
        let got = run("TMP36", 3.3, t);
        assert!((got - want).abs() < 0.01, "TMP36 at {t}: {got}");
    }
}

#[test]
fn thermistors_change_resistance_with_the_temperature() {
    // 1 V -> thermistor -> 1 kohm to ground: the resistance follows from the divider
    let ohms = |name: &str, t: f64| {
        let def = part(name);
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", 1.0);
        res(&mut c, "Rs", "x", "0", 1e3);
        place(&mut c, &def, "RT1", &[("1", "in"), ("2", "x")]);
        let vx = v(&dc_op(&c.at_temperature(t)).unwrap(), "x");
        (1.0 - vx) / vx * 1e3
    };
    let r25 = ohms("NTC_10k_B3950", 25.0);
    assert!((r25 - 10e3).abs() < 50.0, "{r25}");
    let r100 = ohms("NTC_10k_B3950", 100.0);
    assert!(r100 > 600.0 && r100 < 760.0, "{r100}");
    assert!(ohms("NTC_10k_B3950", 0.0) > 30e3);
    assert!((ohms("PT100", 0.0) - 100.0).abs() < 0.05);
    assert!((ohms("PT100", 100.0) - 138.5).abs() < 0.2);
}

#[test]
fn the_tl431_holds_its_reference_and_sets_a_voltage_with_a_divider() {
    let def = part("TL431");
    // reference tied to the cathode: 2.495 V
    let mut c = Circuit::new();
    vs(&mut c, "Vin", "in", "0", 12.0);
    res(&mut c, "R1", "in", "k", 1e3);
    place(&mut c, &def, "U1", &[("1", "k"), ("2", "k"), ("3", "0")]);
    let k = v(&dc_op(&c).unwrap(), "k");
    assert!((k - 2.495).abs() < 0.02, "{k}");
    // 2.495 * (1 + 10k/10k) = 5 V
    let mut c = Circuit::new();
    vs(&mut c, "Vin", "in", "0", 12.0);
    res(&mut c, "R1", "in", "k", 1e3);
    res(&mut c, "Ra", "k", "ref", 10e3);
    res(&mut c, "Rb", "ref", "0", 10e3);
    place(&mut c, &def, "U1", &[("1", "k"), ("2", "ref"), ("3", "0")]);
    let k = v(&dc_op(&c).unwrap(), "k");
    assert!((k - 5.0).abs() < 0.1, "{k}");
    // the input falls below what is needed: the cathode just follows it
    let mut c = Circuit::new();
    vs(&mut c, "Vin", "in", "0", 3.0);
    res(&mut c, "R1", "in", "k", 1e3);
    res(&mut c, "Ra", "k", "ref", 10e3);
    res(&mut c, "Rb", "ref", "0", 10e3);
    place(&mut c, &def, "U1", &[("1", "k"), ("2", "ref"), ("3", "0")]);
    assert!(v(&dc_op(&c).unwrap(), "k") < 3.0);
}

#[test]
fn the_tl431_converges_from_zero_at_any_supply_and_holds_the_reference_within_a_millivolt() {
    // The cathode current used to be clipped at both ends (flat, so Newton's iteration had no slope to follow) and the iterate jumped
    // between the two flat parts for ever whenever a second nonlinear part (a comparator, an op-amp macro model) shared the circuit.
    let def = part("TL431");
    for vin in [3.5, 4.5, 5.0, 7.0, 12.0, 20.0, 36.0] {
        let mut c = Circuit::new();
        vs(&mut c, "Vin", "in", "0", vin);
        res(&mut c, "R1", "in", "k", 2.2e3);
        place(&mut c, &def, "U1", &[("1", "k"), ("2", "k"), ("3", "0")]);
        let k = v(&dc_op(&c).unwrap_or_else(|e| panic!("{vin} V: {e}")), "k");
        // from about 1 mA up the reference sits on 2.495 V
        if (vin - 2.495) / 2.2e3 > 1e-3 {
            assert!((k - 2.495).abs() < 0.002, "{vin} V: {k}");
        }
    }
}

/// The ADS124S08's equivalent model draws the data sheet's supply currents (SBAS660C 7.5: AVDD 120 µA with the PGA at gain 1-2
/// plus the positive reference buffer's 35 µA, DVDD and IOVDD together 225 µA), the reference input 5 nA at 2.5 V through its
/// buffer, and nothing from an unpowered supply.
#[test]
fn the_ads124s08_draws_its_supply_currents() {
    let def = part("ADS124S08");
    let mut c = Circuit::new();
    vs(&mut c, "Va", "avdd", "0", 3.3);
    vs(&mut c, "Vd", "dvdd", "0", 3.3);
    vs(&mut c, "Vref", "refp", "0", 2.5);
    vs(&mut c, "Vin", "in", "0", 1.65);
    let mut nets: Vec<(&str, &str)> = vec![("26", "avdd"), ("27", "0"), ("16", "dvdd"), ("15", "dvdd"), ("14", "0"), ("30", "refp"), ("29", "0"), ("23", "refout")];
    nets.extend(["7", "6", "5", "4", "3", "2", "1", "32", "31", "22", "21", "20", "19"].iter().map(|p| (*p, "in")));
    place(&mut c, &def, "U1", &nets);
    let r = dc_op(&c).unwrap();
    let amps = |name: &str| -r.element(name).unwrap().current;
    // 155 µA of its own, and 10 µA (4 µA/V of the 2.5 V reference) out of REFN0 through the REFP0 buffer
    assert!((amps("Va") - 165e-6).abs() < 2e-6, "AVDD {} A", amps("Va"));
    assert!((amps("Vd") - 225e-6).abs() < 3e-6, "DVDD + IOVDD {} A", amps("Vd"));
    assert!((amps("Vref") - 5e-9).abs() < 1e-9, "REFP0 {} A", amps("Vref"));
    assert!(amps("Vin").abs() < 13.0 * 0.2e-9, "the 13 inputs about 0.1 nA each: {} A", amps("Vin"));
    // no supply: no current, and the supply does not go below 0 V
    let mut c = Circuit::new();
    vs(&mut c, "Vd", "dvdd", "0", 3.3);
    nets[0] = ("26", "avdd");
    place(&mut c, &def, "U1", &nets);
    let ra = c.node("avdd");
    c.add(Element::Resistor { name: "Rleak".into(), a: ra, b: 0, r: 1e6 });
    let r = dc_op(&c).unwrap();
    assert!(v(&r, "avdd").abs() < 0.01, "an unpowered AVDD stays near 0 V: {}", v(&r, "avdd"));
}

/// The BAV199's diodes: below the forward voltages' maxima of the data sheet's table 7 and near the fig. 2 typical curve, and a
/// reverse current at 75 V under the table's maximum (the model's own 3 pA plus the simulator's gmin).
#[test]
fn the_bav199_keeps_its_leakage_in_picoamps_and_its_forward_drops() {
    let def = part("BAV199");
    let drop = |amps: f64| {
        let mut c = Circuit::new();
        let n = c.node("a");
        c.add(Element::ISource { name: "If".into(), from: 0, to: n, wave: Waveform::Dc(amps), ac: None });
        place(&mut c, &def, "D1", &[("1", "a"), ("3", "k"), ("2", "x")]);
        res(&mut c, "Rx", "x", "0", 1e15);
        res(&mut c, "Rk", "k", "0", 1e-3);
        v(&dc_op(&c).unwrap(), "a")
    };
    for (amps, max, curve) in [(1e-3, 0.9, 0.745), (10e-3, 1.0, 0.85), (50e-3, 1.1, 0.96), (150e-3, 1.25, 1.05)] {
        let vf = drop(amps);
        assert!(vf < max && (vf - curve).abs() < 0.03, "{amps} A: {vf} V (max {max}, curve about {curve})");
    }
    let mut c = Circuit::new();
    vs(&mut c, "Vr", "k", "0", 75.0);
    place(&mut c, &def, "D1", &[("1", "0"), ("3", "k"), ("2", "x")]);
    res(&mut c, "Rx", "x", "k", 1e-3);
    // the model's own leakage is IS = 3 pA; the simulator's gmin (1e-12 S across the junction and from each node to ground) adds
    // about 75 pA for each place at 75 V, so the reverse current read here is a few hundred pA: under the data sheet's 5 nA
    let leak = dc_op(&c).unwrap().element("Vr").unwrap().current.abs();
    assert!(leak < 5e-9 && leak > 3e-12, "reverse current {leak} A (typ 3 pA, max 5 nA)");
}

/// The TQ2-L2-5V: 40 mA in each coil from 5 V (125 Ω), and contacts held by a latch: a pulse on the set coil moves COM to SET and
/// it stays there when the pulse ends; a pulse on the reset coil moves it back. It starts reset.
#[test]
fn the_tq2_l2_5v_latches_on_a_pulse_and_stays() {
    let def = part("TQ2-L2-5V");
    let wire = |c: &mut Circuit| {
        place(c, &def, "K1", &[("1", "s"), ("5", "0"), ("10", "r"), ("6", "0"), ("3", "com"), ("4", "set1"), ("2", "rst1"), ("8", "com"), ("7", "set2"), ("9", "rst2")]);
        vs(c, "Vc", "com", "0", 1.0);
        for n in ["set1", "rst1", "set2", "rst2"] {
            res(c, &format!("R{n}"), n, "0", 1000.0);
        }
    };
    // the coils at 5 V
    let mut c = Circuit::new();
    vs(&mut c, "Vs", "s", "0", 5.0);
    vs(&mut c, "Vr", "r", "0", 0.0);
    wire(&mut c);
    let r = dc_op(&c).unwrap();
    assert!((-r.element("Vs").unwrap().current - 0.040).abs() < 1e-4, "set coil {} A", -r.element("Vs").unwrap().current);
    // pulses: set at 1 ms for 2 ms, reset at 5 ms for 2 ms
    let pulse = |td: f64| Waveform::Pulse { v1: 0.0, v2: 5.0, td, tr: 1e-5, tf: 1e-5, pw: 2e-3, per: 1.0 };
    let mut c = Circuit::new();
    let (s, r) = (c.node("s"), c.node("r"));
    c.add(Element::VSource { name: "Vs".into(), p: s, n: 0, wave: pulse(1e-3), ac: None });
    c.add(Element::VSource { name: "Vr".into(), p: r, n: 0, wave: pulse(5e-3), ac: None });
    wire(&mut c);
    let t = transient(&c, &TranSettings { tstop: 10e-3, tstep: 1e-5, uic: false }).unwrap();
    let at = |node: &str, when: f64| {
        let sig = t.signal(&format!("V({node})")).unwrap();
        let k = t.time.iter().position(|x| *x >= when).unwrap();
        sig.values[k]
    };
    // the contacts move 3 ms after the coil reaches its set / reset voltage (set / reset time: max 3 ms)
    for (when, set) in [(0.5e-3, false), (3.5e-3, false), (4.5e-3, true), (7.5e-3, true), (9.5e-3, false)] {
        let (on, off) = if set { ("set1", "rst1") } else { ("rst1", "set1") };
        assert!(at(on, when) > 0.99 && at(off, when) < 1e-3, "{} ms: {on} {} V, {off} {} V", when * 1e3, at(on, when), at(off, when));
    }
    assert!(at("set2", 4.5e-3) > 0.99 && at("rst2", 4.5e-3) < 1e-3, "the second contact moves with the first");
}

/// The relays made from the coil tables (`part_lib::relay`), each at its rated voltage: the table's current; the contacts moved at
/// the must-operate voltage and back (or, for a latching one, still there) below the must-release one, on every pole.
#[test]
fn table_relays_move_their_contacts_at_the_tables_voltages() {
    use part_lib::relay::Coil;
    let jobs: Vec<_> = part_lib::relay::bundled().iter().flat_map(|s| s.rows.iter().map(move |r| (s, r))).collect();
    par_map(&jobs, |&(s, (name, [volts, ohms, _]))| {
        let def = part_lib::relay::bundled_parts().iter().find(|p| &p.name == name).unwrap();
        // the pin of a port, and each pole's contacts
        let pin = |port: &str| s.pins.iter().find(|p| p.3 == port).map(|p| p.0.as_str());
        let falls = s.coil == Coil::Falls;
        let circuit = |coil: Waveform, reset: Waveform| {
            let mut c = Circuit::new();
            for (net, w) in [("p", coil), ("r", reset)] {
                let n = c.node(net);
                c.add(Element::VSource { name: format!("V{net}"), p: n, n: 0, wave: w, ac: None });
            }
            vs(&mut c, "Vcom", "com", "0", 1.0);
            let nets: Vec<(&str, String)> = s
                .pins
                .iter()
                .map(|(number, _, _, port)| {
                    let net = match port.trim_end_matches('\'') {
                        "a" | "cp" | "setp" => "p".into(),
                        "b" | "cn" | "setn" | "rstn" => "0".into(),
                        "rstp" => "r".into(),
                        x if x.starts_with("com") => "com".into(),
                        x => x.to_string(),
                    };
                    (number.as_str(), net)
                })
                .collect();
            let nets: Vec<(&str, &str)> = nets.iter().map(|(p, n)| (*p, n.as_str())).collect();
            place(&mut c, def, "K1", &nets);
            for x in s.pins.iter().filter(|p| ["no", "nc", "set", "rst"].iter().any(|k| p.3.starts_with(k)) && !p.3.starts_with("setp") && !p.3.starts_with("setn") && !p.3.starts_with("rstp") && !p.3.starts_with("rstn")) {
                res(&mut c, &format!("R{}", x.3), &x.3, "0", 1e3);
            }
            c
        };
        let on = circuit(Waveform::Dc(*volts), Waveform::Dc(0.0));
        let r = dc_op(&on).unwrap();
        let ma = r.element("Vp").unwrap().current.abs();
        assert!((ma * ohms / volts - 1.0).abs() < 0.005, "{name}: {ma} A in the coil");
        // up past the operate voltage at 1 ms, below the release voltage from 41 ms (a latching one is reset at 61 ms)
        let step = |from: f64, to: f64, td: f64, pw: f64| Waveform::Pulse { v1: from, v2: to, td, tr: 1e-5, tf: 1e-5, pw, per: 1.0 };
        let (up, down) = (1.02 * s.operate * volts, 0.9 * s.release * volts);
        let (coil, reset) = match s.coil {
            Coil::Falls => (step(down, up, 1e-3, 40e-3), Waveform::Dc(0.0)),
            Coil::TwoLatching => (step(0.0, up, 1e-3, 40e-3), step(0.0, up, 61e-3, 20e-3)),
            Coil::OneLatching => (Waveform::Pwl(vec![(0.0, 0.0), (1e-3, 0.0), (1.01e-3, up), (41e-3, up), (41.01e-3, 0.0), (61e-3, 0.0), (61.01e-3, -up), (81e-3, -up), (81.01e-3, 0.0)]), Waveform::Dc(0.0)),
        };
        let t = transient(&circuit(coil, reset), &TranSettings { tstop: 90e-3, tstep: 2e-4, uic: false }).unwrap();
        let at = |net: &str, when: f64| t.signal(&format!("V({net})")).unwrap().values[t.time.iter().position(|x| *x >= when).unwrap()];
        for k in 1..=s.poles {
            let n = if k == 1 && falls { String::new() } else { k.to_string() };
            let (made, broken) = if falls { (format!("no{n}"), format!("nc{n}")) } else { (format!("set{n}"), format!("rst{n}")) };
            assert!(pin(&made).is_some(), "{name}: {made}");
            // before, just before the operate time is over, after it, after the coil is let go, at the end
            for (when, want) in [(0.5e-3, false), (1e-3 + 0.8 * s.operate_t, false), (1e-3 + 1.2 * s.operate_t, true), (41e-3 + 1.2 * s.release_t, !falls), (85e-3, false)] {
                assert_eq!(at(&made, when) > 0.99, want, "{name}: {made} at {} ms: {} V", when * 1e3, at(&made, when));
                if pin(&broken).is_some() {
                    assert_eq!(at(&broken, when) > 0.99, !want, "{name}: {broken} at {} ms", when * 1e3);
                }
            }
        }
    });
}

/// The crystals and ceramic resonators made from the tables (`part_lib::crystal`): at its nominal frequency a crystal is the
/// inductance its load capacitance needs; at its series resonance a resonator is its R1, with its two capacitors to the middle lead.
#[test]
fn table_crystals_resonate_at_their_frequencies() {
    for s in part_lib::crystal::bundled() {
        for (name, _, [mhz, r1, _, _, cl]) in &s.rows {
            let def = part_lib::crystal::bundled_parts().iter().find(|p| &p.name == name).unwrap();
            let f = mhz * 1e6;
            let mut c = Circuit::new();
            let a = c.node("a");
            c.add(Element::ISource { name: "I1".into(), from: 0, to: a, wave: Waveform::Dc(0.0), ac: Some((1.0, 0.0)) });
            res(&mut c, "Rdc", "a", "0", 1e12);
            if s.resonator {
                place(&mut c, def, "Y1", &[("1", "a"), ("2", "0"), ("3", "0")]);
            } else {
                place(&mut c, def, "Y1", &[("1", "a"), ("2", "0")]);
            }
            let r = ac_analysis(&c, &AcSettings { fstart: f, fstop: f, sweep: AcSweep::Decade(1) }).unwrap();
            let z = r.signal("V(a)").unwrap();
            let (re, im) = (z.re[0], z.im[0]);
            if s.resonator {
                assert!((re.hypot(im) / r1 - 1.0).abs() < 0.03, "{name}: {re} + j{im} Ohm");
            } else {
                let want = 1.0 / (2.0 * std::f64::consts::PI * f * cl * 1e-12);
                assert!((im / want - 1.0).abs() < 0.04, "{name}: {re} + j{im} Ohm for j{want}");
            }
        }
    }
}

/// The ferrite beads shown with a drum (`part_lib::bead::families`): each model's |Z| against the curve its row holds, at every
/// frequency read off the catalogue (within 25 %, most within 10 %).
#[test]
fn table_beads_follow_their_curves() {
    let parts = part_lib::bead::bundled_parts();
    let rows: Vec<_> = part_lib::bead::Series::drums().iter().flat_map(|s| s.rows.iter().map(move |r| (s, r))).collect();
    let worst = par_map(&rows, |&(s, r)| {
        let def = parts.iter().find(|p| p.name == r.part).unwrap();
        let mut c = Circuit::new();
        let a = c.node("a");
        c.add(Element::ISource { name: "I1".into(), from: 0, to: a, wave: Waveform::Dc(0.0), ac: Some((1.0, 0.0)) });
        place(&mut c, def, "FB1", &[("1", "a"), ("2", "0")]);
        s.freqs_mhz.iter().zip(&r.zc).fold(0.0f64, |w, (mhz, z)| {
            let f = mhz * 1e6;
            let x = ac_analysis(&c, &AcSettings { fstart: f, fstop: f, sweep: AcSweep::Decade(1) }).unwrap();
            let v = x.signal("V(a)").unwrap();
            w.max((v.re[0].hypot(v.im[0]) / z - 1.0).abs())
        })
    });
    for ((_, r), w) in rows.iter().zip(&worst) {
        assert!(*w < 0.25, "{}: {:.0} % off its curve", r.part, w * 100.0);
    }
    assert!(worst.iter().filter(|w| **w < 0.1).count() * 3 > worst.len() * 2, "{worst:?}");
}

/// The NTC thermistors made from the table (`part_lib::ntc`): the resistance at 25 °C and at each temperature the table gives a B to.
#[test]
fn table_thermistors_follow_their_b_constants() {
    for s in part_lib::ntc::bundled() {
        for (name, r25, _, b, _, _) in s.sizes.iter().flat_map(|z| &z.rows) {
            let def = part_lib::ntc::bundled_parts().iter().find(|p| &p.name == name).unwrap();
            let mut c = Circuit::new();
            vs(&mut c, "V1", "a", "0", 0.1);
            place(&mut c, def, "RT1", &[("1", "a"), ("2", "0")]);
            let ohms = |t: f64| 0.1 / dc_op(&c.at_temperature(t)).unwrap().element("V1").unwrap().current.abs();
            assert!((ohms(25.0) / r25 - 1.0).abs() < 1e-3, "{name}: {} Ohm", ohms(25.0));
            for (t, b) in s.b_to.iter().zip(b) {
                let want = r25 * (b * (1.0 / (t + 273.15) - 1.0 / 298.15)).exp();
                assert!((ohms(*t) / want - 1.0).abs() < 4e-3, "{name} at {t}: {} Ohm for {want}", ohms(*t));
            }
        }
    }
}

/// The LM4040 references fed through a resistor from 3 V above: the table's voltage at its current, its change from 1 to 15 mA, and a
/// voltage that falls when the current is under the minimum.
#[test]
fn the_lm4040_hold_their_voltages() {
    for p in part_lib::shuntref::bundled_parts() {
        let (k, a) = if p.name.contains("IZ") { ("2", "3") } else { ("1", "2") };
        let volts = |amps: f64| {
            let mut c = Circuit::new();
            let n = c.node("k");
            c.add(Element::ISource { name: "I1".into(), from: 0, to: n, wave: Waveform::Dc(amps), ac: None });
            place(&mut c, p, "U1", &[(k, "k"), (a, "0")]);
            v(&dc_op(&c).unwrap(), "k")
        };
        let vr: f64 = match p.name.rsplit('-').next().unwrap() { "2.0" => 2.048, "4.1" => 4.096, "8.2" => 8.192, x => x.parse().unwrap() };
        let at = if vr > 6.0 { 150e-6 } else { 100e-6 };
        assert!((volts(at) - vr).abs() < 1e-4, "{}: {} V", p.name, volts(at));
        let rise = (volts(15e-3) - volts(1e-3)) * 1e3;
        assert!((2.4..8.1).contains(&rise), "{}: {rise} mV", p.name);
        assert!(volts(30e-6) < 0.9 * vr, "{} starved: {} V", p.name, volts(30e-6));
    }
}

/// The MAX809: the output is low while the supply comes up and for the time-out after it, high then, low within some 10 µs when the supply
/// falls below the threshold, and the time starts again when it comes back.
#[test]
fn the_max809_holds_the_reset_until_the_supply_is_good() {
    let jobs: Vec<&PartDef> = part_lib::supervisor::bundled_parts().iter().collect();
    par_map(&jobs, |p| {
        let vth = part_lib::supervisor::families()[0].members.iter().find(|m| m.name == p.name).unwrap().key;
        let (good, bad) = (vth + 0.1, vth - 0.1);
        let mut c = Circuit::new();
        let n = c.node("vcc");
        let wave = Waveform::Pwl(vec![(0.0, 0.0), (1e-3, good), (0.4, good), (0.4 + 1e-6, bad), (0.41, bad), (0.41 + 1e-6, good)]);
        c.add(Element::VSource { name: "V1".into(), p: n, n: 0, wave, ac: None });
        res(&mut c, "RL", "rst", "0", 1e6);
        place(&mut c, p, "U1", &[("1", "0"), ("2", "rst"), ("3", "vcc")]);
        let t = transient(&c, &TranSettings { tstop: 0.8, tstep: 1e-3, uic: false }).unwrap();
        let s = t.signal("V(rst)").unwrap();
        let at = |when: f64| s.values[t.time.iter().position(|x| *x >= when).unwrap()];
        for (when, high) in [(0.1, false), (0.23, false), (0.27, true), (0.39, true), (0.4 + 100e-6, false), (0.6, false), (0.7, true)] {
            assert_eq!(at(when) > 0.9 * bad, high, "{} at {when} s: {} V", p.name, at(when));
            assert!(high || at(when) < 0.3, "{} at {when} s: {} V", p.name, at(when));
        }
    });
}

/// Bourns MF-MSMF150/24X (a PTC, resettable): 1 A (below its 1.5 A hold) flows on; 5 A (over its 3 A trip) trips it within a few
/// seconds, and then only what keeps it near 1 W flows (about 0.2 A at 5 V).
#[test]
fn the_mf_msmf150_trips_over_its_trip_current_and_holds_below() {
    let def = part("MF-MSMF150/24X");
    let run = |load: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", 5.0);
        place(&mut c, &def, "F1", &[("1", "in"), ("2", "out")]);
        res(&mut c, "RL", "out", "0", load);
        let t = transient(&c, &TranSettings { tstop: 20.0, tstep: 0.01, uic: false }).unwrap();
        let v = t.signal("V(out)").unwrap();
        let at = |when: f64| v.values[t.time.iter().position(|x| *x >= when).unwrap()] / load;
        (at(0.05), at(19.9))
    };
    let (start, end) = run(5.0);
    assert!((start - 1.0).abs() < 0.02 && (end - 1.0).abs() < 0.02, "1 A holds: {start} A, then {end} A");
    let (start, end) = run(1.0);
    assert!(start > 4.5 && end < 0.3, "5 A trips: {start} A, then {end} A");
}

/// The resettable fuses made from the makers' tables (`part_lib::ptc`): a small one of each maker and kind holds at its hold
/// current and trips at twice its trip current within a minute, then lets little flow (Bel 0ZCJ0050FF2G: 0.5 A / 1 A;
/// Murata PRG18BC6R8MM1RB: 120 mA / 260 mA, a 6.8 ohm ceramic one; Bel 0ZCF0500FF2A: 5 A / 10 A, the largest).
#[test]
fn table_ptcs_hold_their_hold_current_and_trip_over_their_trip_current() {
    for name in ["0ZCJ0050FF2G", "PRG18BC6R8MM1RB", "0ZCF0500FF2A"] {
        let def = part_lib::ptc::bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}"));
        let r = def.ratings.as_ref().unwrap();
        let hold = r.i_max.unwrap();
        let trip: f64 = r.rows.iter().find(|x| x.name.starts_with("切れる電流")).map(|x| {
            let v = x.value.split(' ').collect::<Vec<_>>();
            v[0].parse::<f64>().unwrap() * if v[1] == "mA" { 1e-3 } else { 1.0 }
        }).unwrap();
        // a current source through the fuse into a 1 ohm sense resistor, 5 V across at most
        let run = |amps: f64, tstop: f64| {
            let mut c = Circuit::new();
            vs(&mut c, "V1", "in", "0", 5.0);
            res(&mut c, "RS", "in", "a", 5.0 / amps);
            place(&mut c, &def.clone(), "F1", &[("1", "a"), ("2", "0")]);
            let t = transient(&c, &TranSettings { tstop, tstep: tstop / 2000.0, uic: false }).unwrap();
            let v = t.signal("V(a)").unwrap();
            let i = |k: usize| (5.0 - v.values[k]) * amps / 5.0;
            (i(1), i(v.values.len() - 1))
        };
        let (start, end) = run(hold * 0.95, 300.0);
        assert!(end > 0.9 * start, "{name} at {} A: {start} A, then {end} A (should hold)", hold * 0.95);
        let (start, end) = run(trip * 2.0, 120.0);
        assert!(end < 0.3 * start, "{name} at {} A: {start} A, then {end} A (should trip)", trip * 2.0);
    }
}

/// The fuses that blow once (`part_lib::fuse`): each kind carries its rated current, melts at two and ten times it when its data sheet's
/// curve says (within a fifth), and stays open; a short pulse under its I²t leaves the slow one whole and opens the fast one.
#[test]
fn table_fuses_melt_where_their_curves_say() {
    let run = |name: &str, wave: Waveform, tstop: f64| {
        let def = part_lib::fuse::bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}"));
        let mut c = Circuit::new();
        let (s, a) = (c.node("s"), c.node("a"));
        // 100 ohm in front of the fuse sets the current
        c.elements.push(Element::VSource { name: "V1".into(), p: s, n: 0, wave, ac: None });
        c.elements.push(Element::Resistor { name: "R1".into(), a: s, b: a, r: 100.0 });
        place(&mut c, def, "F1", &[("1", "a"), ("2", "0")]);
        let t = transient(&c, &TranSettings { tstop, tstep: tstop / 1000.0, uic: false }).unwrap();
        let (vs, va) = (t.signal("V(s)").unwrap().values.clone(), t.signal("V(a)").unwrap().values.clone());
        // open: the whole voltage is across it
        let open = (0..va.len()).find(|&k| vs[k] > 0.0 && va[k] > 0.5 * vs[k]).map(|k| t.time[k]);
        (open, va[va.len() - 1] > 0.5 * vs[vs.len() - 1])
    };
    let all = part_lib::fuse::Series::bundled();
    for name in ["SF-1206F100-2", "SF-1206S200-2", "SF-0603S150M-2", "5SF500-R", "5ST63-R", "5ST10-R"] {
        let row = all.iter().flat_map(|s| &s.rows).find(|r| r.part == name).unwrap();
        let stages = part_lib::fuse::stages(row).unwrap();
        assert_eq!(run(name, Waveform::Dc((100.0 + row.ohms) * row.amps), 1000.0).0, None, "{name} at its rated current");
        for k in [2.5, 10.0] {
            let want = part_lib::fuse::melts_in(&stages, k * row.amps).unwrap();
            let (got, stays) = run(name, Waveform::Dc((100.0 + row.ohms) * k * row.amps), 3.0 * want);
            let got = got.unwrap_or_else(|| panic!("{name} at {k} times: never ({want} s)"));
            assert!(stays && (got / want - 1.0).abs() < 0.2, "{name} at {k} times: {got} s, the curve {want} s");
        }
    }
    // 15 A for 5 ms: 1.1 A2s, over the 1 A fast chip's 0.034 A2s and under the time-lag tube's 2.4 A2s
    let pulse = || Waveform::Pulse { v1: 0.0, v2: 1500.0, td: 1e-3, tr: 1e-6, tf: 1e-6, pw: 5e-3, per: 1.0 };
    assert!(run("SF-1206F100-2", pulse(), 0.02).0.is_some());
    assert!(run("5ST1-R", pulse(), 0.02).0.is_none());
}

/// The coils of the tables (`part_lib::coil`): the leaded ones resonate at their self-resonant frequency and lose a tenth of their
/// inductance at Isat, the radio frequency ones have the table's Q at its frequency.
#[test]
fn table_coils_have_their_tables_resonance_and_q() {
    for name in ["RLB0608-101KL", "RLB0914-101KL", "RLB1314-103KL", "LQW15AN10NJ00D", "LQW18ANR10J00D"] {
        let def = part_lib::coil::bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}"));
        let row = part_lib::coil::Series::for_part(name).unwrap().row(name).unwrap().clone();
        let mut c = Circuit::new();
        let a = c.node("a");
        c.elements.push(Element::ISource { name: "I1".into(), from: 0, to: a, wave: Waveform::Dc(0.0), ac: Some((1.0, 0.0)) });
        place(&mut c, def, "L1", &[("1", "a"), ("2", "0")]);
        let z = |f: f64| {
            let r = ac_analysis(&c, &AcSettings { fstart: f, fstop: f, sweep: AcSweep::Decade(1) }).unwrap();
            let s = r.signal("V(a)").unwrap();
            (s.re[0], s.im[0])
        };
        let (f0, q, fq) = (row.srf_hz.unwrap(), row.q.unwrap(), row.q_hz.unwrap());
        // at the resonance the reactance is gone
        let x = z(f0);
        assert!(x.1.abs() < 0.05 * x.0, "{name}: {x:?} at {f0} Hz");
        let x = z(fq);
        assert!((x.1 / x.0 / q - 1.0).abs() < 0.05, "{name}: Q {} at {fq} Hz, the table {q}", x.1 / x.0);
    }
}

/// The fusible resistors (Vishay NFR25, `part_lib::series` with `fusing`): a 10 ohm one at a constant voltage, as the data
/// sheet measures, is a 10 ohm resistor at its rated power and opens at an overload within its graph's band (and near the
/// formula laid on it); a 1 kohm NFR25H too, on its own graph.
#[test]
fn fusible_resistors_hold_at_rated_power_and_open_within_their_fusing_band() {
    for (series, ohms) in [("NFR25", 10.0), ("NFR25H", 1000.0)] {
        let s = part_lib::series::by_name(series).unwrap();
        let def = s.part(ohms);
        let band = s.fusing.as_ref().unwrap().band(ohms).unwrap();
        // the voltage that puts `watts` into the resistor, across it alone
        let run = |watts: f64, tstop: f64| {
            let mut c = Circuit::new();
            vs(&mut c, "V1", "a", "0", (watts * ohms).sqrt());
            place(&mut c, &def, "R1", &[("1", "a"), ("2", "0")]);
            let t = transient(&c, &TranSettings { tstop, tstep: tstop / 4000.0, uic: false }).unwrap();
            let i = t.signal("I(V1)").unwrap();
            let start = i.values[1].abs();
            // the moment the current falls below a tenth of its start
            let open = i.values.iter().position(|x| x.abs() < 0.1 * start).map(|k| t.time[k]);
            (start, open)
        };
        let rated = s.power_at(ohms);
        let (start, open) = run(rated, 120.0);
        assert!((start - (rated / ohms).sqrt()).abs() < 0.01 * start, "{series} {ohms}: {start} A at its rated power");
        assert!(open.is_none(), "{series} {ohms}: opened at its rated power at {open:?} s");
        let (lo, hi) = band.span();
        let p = lo + (hi - lo) / 2.0;
        let (short, long) = band.band_at(p).unwrap();
        let (_, open) = run(p, long * 2.0);
        let t = open.unwrap_or_else(|| panic!("{series} {ohms}: did not open at {p} W"));
        let want = band.time(p).unwrap();
        assert!(t > short && t < long && (t / want - 1.0).abs() < 0.1, "{series} {ohms}: {p} W opened at {t} s (formula {want} s, band {short}..{long} s)");
    }
}

/// The supply currents of ADR4525 and LP5907-4.5 (formula elements: a 0 A source the variation analyses move) and the TL431's REF
/// current (its resistor) spread between the data sheets' typ and max (M2); every other analysis takes the typ.
#[test]
fn supply_and_ref_currents_spread_up_to_their_data_sheet_max() {
    for (name, nets, element, lo, hi) in [
        ("ADR4525", vec![("VIN", "in"), ("GND", "0"), ("VOUT", "out")], "X1.Iqs", 0.0, 250e-6f64),
        ("LP5907-4.5", vec![("IN", "in"), ("GND", "0"), ("OUT", "out"), ("EN", "in")], "X1.Iqs", 0.0, 13e-6),
        ("TL431", vec![("CATHODE", "out"), ("REF", "out"), ("ANODE", "0")], "X1.Rref", 2.495 / 4e-6, 2.495 / 2e-6),
    ] {
        let def = part(name);
        let numbers: Vec<(String, &str)> = nets.iter().map(|(pin, net)| (def.pins.iter().find(|p| p.name == *pin).unwrap_or_else(|| panic!("{name} {pin}")).number.clone(), *net)).collect();
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", 5.0);
        res(&mut c, "R1", "in", "out", 1e3);
        place(&mut c, &def, "X1", &numbers.iter().map(|(n, net)| (n.as_str(), *net)).collect::<Vec<_>>());
        assert!(c.warnings.is_empty(), "{name}: {:?}", c.warnings);
        let s = c.spreads.iter().find(|s| s.element == element).unwrap_or_else(|| panic!("{name}: {:?}", c.spreads));
        assert!((s.lo - lo).abs() <= 1e-9 * hi.abs().max(1.0) && (s.hi - hi).abs() <= 1e-9 * hi.abs().max(1.0), "{name}: {s:?}");
    }
    // the typ: ADR4525 draws 700 uA (no load) with its spread source at 0
    let def = part("ADR4525");
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 5.0);
    let pin = |n: &str| def.pins.iter().find(|p| p.name == n).unwrap().number.clone();
    let (a, b, o) = (pin("VIN"), pin("GND"), pin("VOUT"));
    place(&mut c, &def, "X1", &[(a.as_str(), "in"), (b.as_str(), "0"), (o.as_str(), "out")]);
    res(&mut c, "RL", "out", "0", 1e9);
    let r = dc_op(&c).unwrap();
    assert!((-r.element("V1").unwrap().current - 700e-6).abs() < 2e-6, "{}", r.element("V1").unwrap().current);
}

/// TI REF5025 (the reference template, P6): 2.5 V from 5 V, 20 ppm/mA under load, the TEMP pin at 575 mV + 2.64 mV/°C, the
/// data sheet's trim circuit (figure 8-5: a 10 k pot over VOUT and 2 k, 1 M into TRIM/NR) moving the output by tens of mV, the
/// short-circuit current, a 1 µF on NR halving the output noise, and the 0.1 to 10 Hz noise.
#[test]
fn the_ref5025_holds_two_and_a_half_volts_and_its_pins_work() {
    let def = part("REF5025");
    let build = |load: f64, nr: Option<&dyn Fn(&mut Circuit)>| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", 5.0);
        place(&mut c, &def, "U1", &[("2", "in"), ("4", "0"), ("6", "out"), ("5", "nr"), ("3", "tmp")]);
        res(&mut c, "RL", "out", "0", load);
        if let Some(f) = nr {
            f(&mut c);
        }
        c
    };
    let r = dc_op(&build(1e9, None)).unwrap();
    assert!((v(&r, "out") - 2.5).abs() < 2e-4, "2.5 V: {}", v(&r, "out"));
    let spreads: Vec<_> = build(1e9, None).spreads.iter().map(|x| x.what.clone()).collect();
    assert_eq!(spreads, ["iq", "vout"], "the supply current and the output vary from part to part");
    // 27 °C: 575 + 2 x 2.64 mV
    assert!((v(&r, "tmp") - 0.58028).abs() < 1e-4, "TEMP: {}", v(&r, "tmp"));
    let loaded = v(&dc_op(&build(250.0, None)).unwrap(), "out");
    assert!((v(&r, "out") - loaded - 0.5e-3).abs() < 0.05e-3, "10 mA drops 20 ppm/mA x 10 mA = 0.5 mV: {}", v(&r, "out") - loaded);
    // the short circuit: the table's 25 mA
    let short = v(&dc_op(&build(0.1, None)).unwrap(), "out") / 0.1;
    assert!((short - 0.025).abs() < 1e-3, "short-circuit current {short}");
    // the trim circuit: the wiper at VOUT raises the output, at the bottom of the pot (VOUT x 2k / 12k) lowers it
    let trim = |top: bool| {
        let c = build(1e9, Some(&|c: &mut Circuit| {
            res(c, "R1a", "out", "w", if top { 1e-3 } else { 10e3 });
            res(c, "R1b", "w", "b", if top { 10e3 } else { 1e-3 });
            res(c, "R2", "b", "0", 2e3);
            res(c, "R3", "w", "nr", 1e6);
        }));
        v(&dc_op(&c).unwrap(), "out") - 2.5
    };
    let (up, down) = (trim(true), trim(false));
    assert!(up > 0.01 && up < 0.04 && down < -0.01 && down > -0.04, "trim range {up} .. {down} V (data sheet: about 15 mV)");
    // the noise over 10 Hz to 1 kHz: the table's 0.9 uVrms/V (2.25 uVrms); with 1 uF on NR about half
    let rms = |c: &Circuit| {
        let st = NoiseSettings { sweep: AcSettings { fstart: 10.0, fstop: 1e3, sweep: AcSweep::Decade(20) }, output: "out".into(), output_ref: None, input: None, temp_c: 26.85 };
        let r = noise_analysis(c, &st).unwrap();
        integrate_psd(&r.freq, &r.out_psd).sqrt()
    };
    let plain = rms(&build(1e9, None));
    let filtered = rms(&build(1e9, Some(&|c: &mut Circuit| {
        let (a, b) = (c.node("nr"), c.node("0"));
        c.add(Element::Capacitor { name: "CNR".into(), a, b, c: 1e-6 });
    })));
    assert!((plain - 2.25e-6).abs() < 0.1e-6, "noise {plain}");
    assert!(filtered / plain > 0.45 && filtered / plain < 0.65, "1 uF on NR: {filtered} of {plain}");
    // 0.1 to 10 Hz: the table's 3 uVpp/V (7.5 uVp-p), from the 1/f corner the two figures give together (O1)
    let st = NoiseSettings { sweep: AcSettings { fstart: 0.1, fstop: 10.0, sweep: AcSweep::Decade(20) }, output: "out".into(), output_ref: None, input: None, temp_c: 26.85 };
    let pp = noise_analysis(&build(1e9, None), &st).unwrap().out_pp_lf.unwrap();
    assert!((pp / 7.5e-6 - 1.0).abs() < 0.03, "0.1 to 10 Hz: {pp} V p-p");
}

/// ADI LT3045 (the SET-pin LDO template, P6): 100 uA into RSET sets the output, the dropout at 500 mA, the internal current limit
/// folding back at a large input - output difference, ILIM's 150 mA.kOhm, EN/UV off, PG low while PGFB is below 300 mV, and the
/// noise with CSET 4.7 uF (the data sheet's 0.8 uVrms over 10 Hz to 100 kHz).
#[test]
fn the_lt3045_follows_its_set_resistor_and_limits() {
    let def = part("LT3045");
    struct Opt {
        vin: f64,
        load: f64,
        en: bool,
        pgfb_low: bool,
        rilim: Option<f64>,
        cset: Option<f64>,
    }
    let build = |o: &Opt| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", o.vin);
        place(&mut c, &def, "U1", &[("1", "in"), ("9", "0"), ("11", "out"), ("10", "out"), ("8", "set"), ("4", "en"), ("5", "pg"), ("7", "pgfb"), ("6", "ilim")]);
        res(&mut c, "RSET", "set", "0", 33.2e3);
        res(&mut c, "RL", "out", "0", o.load);
        res(&mut c, "REN", "in", "en", if o.en { 1.0 } else { 1e9 });
        res(&mut c, "RENL", "en", "0", if o.en { 1e9 } else { 1.0 });
        res(&mut c, "RPGFB", "pgfb", if o.pgfb_low { "0" } else { "in" }, 1.0);
        res(&mut c, "RPG", "in", "pg", 100e3);
        res(&mut c, "RILIM", "ilim", "0", o.rilim.unwrap_or(1e-3));
        if let Some(cs) = o.cset {
            let (a, b) = (c.node("set"), c.node("0"));
            c.add(Element::Capacitor { name: "CSET".into(), a, b, c: cs });
        }
        c
    };
    let base = Opt { vin: 5.0, load: 33.0, en: true, pgfb_low: false, rilim: None, cset: None };
    let r = dc_op(&build(&base)).unwrap();
    assert!((v(&r, "out") - 3.32).abs() < 2e-3, "100 uA x 33.2 k: {}", v(&r, "out"));
    let spreads: Vec<_> = build(&base).spreads.iter().map(|x| x.what.clone()).collect();
    assert_eq!(spreads, ["iset", "offset"], "the SET current and the offset vary from part to part");
    assert!(v(&r, "pg") > 4.9, "PG high with PGFB above 300 mV: {}", v(&r, "pg"));
    // dropout: 3.4 V in, 500 mA out (6.6 ohm): 0.21 + 0.1 x 0.5 = 0.26 V
    let d = v(&dc_op(&build(&Opt { vin: 3.4, load: 6.0, ..base })).unwrap(), "out");
    assert!((3.4 - d - 0.27).abs() < 0.03, "dropout {} V", 3.4 - d);
    // the internal limit into a short: 0.7 A from 5 V, folded back to 0.33 A from 20 V
    let short = |vin: f64, rilim: Option<f64>| v(&dc_op(&build(&Opt { vin, load: 0.01, rilim, ..base })).unwrap(), "out") / 0.01;
    assert!((short(5.0, None) - 0.7).abs() < 0.02, "{}", short(5.0, None));
    assert!((short(20.0, None) - 0.33).abs() < 0.02, "{}", short(20.0, None));
    // ILIM: 1 k programs 150 mA
    assert!((short(5.0, Some(1e3)) - 0.15).abs() < 0.005, "{}", short(5.0, Some(1e3)));
    // EN/UV low: off
    let off = dc_op(&build(&Opt { en: false, ..base })).unwrap();
    assert!(v(&off, "out").abs() < 1e-3, "off: {}", v(&off, "out"));
    // PGFB below 300 mV: PG low (and the fast start-up current pushes the output to the dropout)
    let low = dc_op(&build(&Opt { pgfb_low: true, ..base })).unwrap();
    assert!(v(&low, "pg") < 0.05, "PG low: {}", v(&low, "pg"));
    // noise, 10 Hz to 100 kHz: with CSET 4.7 uF the buffer's own (0.8 uVrms); without it the SET current's noise on RSET is far more
    let rms = |c: &Circuit| {
        let st = NoiseSettings { sweep: AcSettings { fstart: 10.0, fstop: 1e5, sweep: AcSweep::Decade(20) }, output: "out".into(), output_ref: None, input: None, temp_c: 26.85 };
        let r = noise_analysis(c, &st).unwrap();
        integrate_psd(&r.freq, &r.out_psd).sqrt()
    };
    let quiet = rms(&build(&Opt { cset: Some(4.7e-6), ..base }));
    let loud = rms(&build(&base));
    assert!((quiet - 0.8e-6).abs() < 0.1e-6, "with CSET 4.7 uF: {quiet}");
    assert!(loud > 50e-6, "without CSET: {loud}");
    // M8: at 125 °C the SET current is up 0.094 % from 25 °C (figure G01; the output follows through RSET) and the quiescent
    // current 19 % (figure G10), less what they already are at the model's 27 °C
    let unloaded = Opt { load: 1e9, ..base };
    let at = |t: f64| {
        let r = dc_op(&build(&unloaded).at_temperature(t)).unwrap();
        let supply = r.elements.iter().find(|e| e.name == "V1").unwrap().current.abs();
        (v(&r, "out"), supply)
    };
    let ((out27, in27), (out125, in125)) = (at(27.0), at(125.0));
    assert!((out125 / out27 - 1.0 - (0.000936 - 0.0000043)).abs() < 2e-5, "output {out27} -> {out125}");
    assert!((in125 - in27 - 2.2e-3 * (0.192334 - 0.003284)).abs() < 0.01e-3, "supply current {in27} -> {in125}");
}

/// TI TPS62933 (synchronous buck, the data sheet's design example: 6.8 uH, 44 uF, RT open = 500 kHz): 12 V to 5 V at 2 A, the soft
/// start (CSS 0.47 nF here: 68 us, to keep the test short), the switching frequency, and no 5 V without the bootstrap capacitor
/// (the high side's gate rides on BST). The two runs in parallel: each cycle takes a few hundred steps.
#[test]
fn the_tps62933_steps_twelve_volts_down_to_five() {
    let def = part("TPS62933");
    let build = |cbst: bool| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", 12.0);
        place(&mut c, &def, "U1", &[("3", "in"), ("4", "0"), ("5", "sw"), ("6", "bst"), ("8", "fb"), ("2", "en"), ("1", "rt"), ("7", "ss")]);
        let caps = [("CBST", "bst", "sw", if cbst { 0.1e-6 } else { 1e-15 }), ("CSS", "ss", "0", 0.47e-9), ("COUT", "out", "0", 44e-6)];
        for (n, a, b, f) in caps {
            let (a, b) = (c.node(a), c.node(b));
            c.add(Element::Capacitor { name: n.into(), a, b, c: f });
        }
        let (a, b) = (c.node("sw"), c.node("out"));
        c.add(Element::Inductor { name: "L1".into(), a, b, l: 6.8e-6 });
        res(&mut c, "RFBT", "out", "fb", 52.5e3);
        res(&mut c, "RFBB", "fb", "0", 10e3);
        res(&mut c, "RL", "out", "0", 2.5);
        c
    };
    let runs = par_map(&[true, false], |&cbst| transient(&build(cbst), &TranSettings { tstop: if cbst { 0.2e-3 } else { 0.1e-3 }, tstep: 20e-9, uic: true }).unwrap());
    let t = &runs[0];
    let (out, sw) = (t.signal("V(out)").unwrap(), t.signal("V(sw)").unwrap());
    let at = |when: f64| out.values[t.time.iter().position(|x| *x >= when).unwrap()];
    // soft start: 0.47 nF x 0.8 V / 5.5 uA = 68 us, the output half way at half of it
    assert!((at(34e-6) - 2.5).abs() < 0.6, "soft start at 34 us: {}", at(34e-6));
    // the average over the last 0.05 ms (weighted by the steps' lengths): 0.8 V x (1 + 52.5 k / 10 k) = 5 V
    let k: Vec<usize> = (0..t.time.len()).filter(|&k| t.time[k] >= 0.15e-3).collect();
    let area: f64 = k.windows(2).map(|w| out.values[w[0]] * (t.time[w[1]] - t.time[w[0]])).sum();
    let vo = area / (t.time[k[k.len() - 1]] - t.time[k[0]]);
    assert!((vo - 5.0).abs() < 0.03, "5 V: {vo}");
    // RT open: 500 kHz (rising edges of SW over the same 0.05 ms)
    let edges = k.windows(2).filter(|w| sw.values[w[0]] < 6.0 && sw.values[w[1]] >= 6.0).count();
    assert!((edges as f64 / 0.05e-3 - 500e3).abs() < 25e3, "{edges} edges in 0.05 ms");
    // without the bootstrap capacitor the gate stays near the internal 5 V and the high side is a source follower: SW and the
    // output stop a threshold below it, far from 5 V
    let worst = runs[1].signal("V(out)").unwrap().values.iter().cloned().fold(f64::MIN, f64::max);
    assert!(worst < 3.5, "without CBST: {worst}");
}

/// The TPS62933's efficiency from 12 V to 5 V against the data sheet's figure 10-2: 95.6 % at 1 A, and 93.5 % at 0.3 A, where it skips
/// cycles (switching at 500 kHz all the way down, with current straight through both switches, gave 77 % at 0.1 A).
#[test]
fn the_tps62933_has_the_efficiency_of_its_data_sheet() {
    let def = part("TPS62933");
    let runs = par_map(&[(5.0, 0.956), (16.67, 0.935)], |&(rl, want)| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", 12.0);
        place(&mut c, &def, "U1", &[("3", "in"), ("4", "0"), ("5", "sw"), ("6", "bst"), ("8", "fb"), ("2", "en"), ("1", "rt"), ("7", "ss")]);
        for (n, a, b, f) in [("CBST", "bst", "sw", 0.1e-6), ("CSS", "ss", "0", 0.2e-9), ("COUT", "out", "0", 22e-6)] {
            let (a, b) = (c.node(a), c.node(b));
            c.add(Element::Capacitor { name: n.into(), a, b, c: f });
        }
        let (a, x, b) = (c.node("sw"), c.node("lx"), c.node("out"));
        c.add(Element::Inductor { name: "L1".into(), a, b: x, l: 6.8e-6 });
        c.add(Element::Resistor { name: "RL1".into(), a: x, b, r: 0.027 });
        res(&mut c, "RFBT", "out", "fb", 52.5e3);
        res(&mut c, "RFBB", "fb", "0", 10e3);
        res(&mut c, "RL", "out", "0", rl);
        // (the means may still move by half a per cent: enough here, and sooner)
        let s = crate::settle::SettleSettings { tstep: 40e-9, limit: 0.4e-3, tol: 5e-3, loads: vec!["RL".into()], ..Default::default() };
        (crate::settle::settle(&c, &s, None).unwrap().0, want)
    });
    for (r, want) in runs {
        let e = r.efficiency.unwrap();
        assert!((e - want).abs() < 0.012, "{e} for {want}: {r:?}");
    }
}

/// MPS MP1584EN (peak current mode, a catch diode, the compensation outside on COMP; the data sheet's 5 V design of figure 4:
/// 15 uH, 22 uF, 210 k and 40.2 k, COMP 100 k + 150 pF, FREQ 100 k = 900 kHz, a 1N5819) from 12 V into 5 Ohm: the internal soft
/// start brings the reference up over 1.5 ms, so the output is 0.8 V x 0.25 / 1.5 x 6.22 = 0.83 V at 0.25 ms (the whole start takes
/// half a minute to compute); EN at GND keeps the switch off.
#[test]
fn the_mp1584_starts_up_on_its_soft_start() {
    let (def, diode) = (part("MP1584EN"), part("1N5819"));
    let build = |en: bool| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", 12.0);
        place(&mut c, &def, "U1", &[("7", "in"), ("5", "0"), ("1", "sw"), ("8", "bst"), ("4", "fb"), ("2", "en"), ("6", "fq"), ("3", "comp")]);
        place(&mut c, &diode, "D1", &[("K", "sw"), ("A", "0")]);
        for (n, a, b, f) in [("C4", "bst", "sw", 0.1e-6), ("C2", "out", "0", 22e-6), ("C3", "comp", "cz", 150e-12)] {
            let (a, b) = (c.node(a), c.node(b));
            c.add(Element::Capacitor { name: n.into(), a, b, c: f });
        }
        let (a, b) = (c.node("sw"), c.node("out"));
        c.add(Element::Inductor { name: "L1".into(), a, b, l: 15e-6 });
        for (n, a, b, r) in [("R1", "out", "fb", 210e3), ("R2", "fb", "0", 40.2e3), ("R3", "cz", "0", 100e3), ("R4", "fq", "0", 100e3), ("R6", "en", "0", 24.9e3), ("RL", "out", "0", 5.0)] {
            res(&mut c, n, a, b, r);
        }
        if en {
            res(&mut c, "R5", "in", "en", 100e3);
        }
        c
    };
    let runs = par_map(&[true, false], |&en| transient(&build(en), &TranSettings { tstop: if en { 0.25e-3 } else { 0.05e-3 }, tstep: 20e-9, uic: true }).unwrap());
    let out = runs[0].signal("V(out)").unwrap();
    let last = *out.values.last().unwrap();
    assert!((last - 0.8 * 0.25 / 1.5 * (1.0 + 210.0 / 40.2)).abs() < 0.15, "on the soft start at 0.25 ms: {last}");
    // EN at GND: the switch never turns on (SW stays far below VIN; the bootstrap capacitor's first charge through the inductor
    // lifts it a few volts at the start)
    let off = runs[1].signal("V(sw)").unwrap().values.iter().cloned().fold(f64::MIN, f64::max);
    assert!(off < 6.0, "EN at GND: {off}");
}

/// TI LM2596-ADJ (voltage-mode buck with a catch diode, the data sheet's design example of figures 9-11 and 9-12: 32 uH, 220 uF with
/// 50 mOhm of ESR, a 1N5822): 20 V to 5 V at 2 A. No soft start: the inductor's current rises to the 4.5 A limit and the output
/// settles at 1.23 V x (1 + 3.07 k / 1 k) within 0.6 ms; 150 kHz; ON/OFF pulled above 1.3 V keeps the output at 0.
#[test]
fn the_lm2596_steps_twenty_volts_down_to_five() {
    let (def, diode) = (part("LM2596-ADJ"), part("1N5822"));
    let build = |off: bool| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", 20.0);
        vs(&mut c, "VOFF", "onoff", "0", if off { 5.0 } else { 0.0 });
        place(&mut c, &def, "U1", &[("1", "in"), ("2", "sw"), ("3", "0"), ("4", "fb"), ("5", "onoff")]);
        place(&mut c, &diode, "D1", &[("K", "sw"), ("A", "0")]);
        let (a, b) = (c.node("out"), c.node("esr"));
        c.add(Element::Capacitor { name: "COUT".into(), a, b, c: 220e-6 });
        res(&mut c, "RESR", "esr", "0", 0.05);
        let (a, b) = (c.node("sw"), c.node("out"));
        c.add(Element::Inductor { name: "L1".into(), a, b, l: 32e-6 });
        res(&mut c, "R2", "out", "fb", 3.07e3);
        res(&mut c, "R1", "fb", "0", 1e3);
        res(&mut c, "RL", "out", "0", 2.5);
        c
    };
    let runs = par_map(&[false, true], |&off| transient(&build(off), &TranSettings { tstop: if off { 0.1e-3 } else { 0.8e-3 }, tstep: 100e-9, uic: true }).unwrap());
    let t = &runs[0];
    let (out, sw, il) = (t.signal("V(out)").unwrap(), t.signal("V(sw)").unwrap(), t.signal("I(L1)").unwrap());
    let peak = il.values.iter().cloned().fold(f64::MIN, f64::max);
    assert!((4.3..4.8).contains(&peak), "the start-up current stops at the limit: {peak}");
    let k: Vec<usize> = (0..t.time.len()).filter(|&k| t.time[k] >= 0.6e-3).collect();
    let area: f64 = k.windows(2).map(|w| out.values[w[0]] * (t.time[w[1]] - t.time[w[0]])).sum();
    let vo = area / (t.time[k[k.len() - 1]] - t.time[k[0]]);
    assert!((vo - 1.23 * 4.07).abs() < 0.05, "5 V: {vo}");
    let edges = k.windows(2).filter(|w| sw.values[w[0]] < 10.0 && sw.values[w[1]] >= 10.0).count();
    assert!((edges as f64 / 0.2e-3 - 150e3).abs() < 10e3, "{edges} edges in 0.2 ms");
    let worst = runs[1].signal("V(out)").unwrap().values.iter().cloned().fold(f64::MIN, f64::max);
    assert!(worst < 0.1, "turned off: {worst}");
}

/// The LM2596 with a fixed output, FEEDBACK straight to the output: 3.3 V, 5 V and 12 V at 1 A, from 20 V and 25 V.
#[test]
fn the_fixed_lm2596_give_their_voltages() {
    let diode = part("1N5822");
    let given = par_map(&[("LM2596-3.3", 3.3, 20.0), ("LM2596-5.0", 5.0, 20.0), ("LM2596-12", 12.0, 25.0)], |&(name, want, vin)| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", vin);
        place(&mut c, &part(name), "U1", &[("1", "in"), ("2", "sw"), ("3", "0"), ("4", "out"), ("5", "0")]);
        place(&mut c, &diode, "D1", &[("K", "sw"), ("A", "0")]);
        let (a, b) = (c.node("out"), c.node("esr"));
        c.add(Element::Capacitor { name: "COUT".into(), a, b, c: 220e-6 });
        res(&mut c, "RESR", "esr", "0", 0.05);
        let (a, b) = (c.node("sw"), c.node("out"));
        c.add(Element::Inductor { name: "L1".into(), a, b, l: 32e-6 });
        res(&mut c, "RL", "out", "0", want);
        let t = transient(&c, &TranSettings { tstop: 1.2e-3, tstep: 200e-9, uic: true }).unwrap();
        let out = t.signal("V(out)").unwrap();
        let k: Vec<usize> = (0..t.time.len()).filter(|&k| t.time[k] >= 1.0e-3).collect();
        let area: f64 = k.windows(2).map(|w| out.values[w[0]] * (t.time[w[1]] - t.time[w[0]])).sum();
        (name, want, area / (t.time[k[k.len() - 1]] - t.time[k[0]]))
    });
    for (name, want, vo) in given {
        assert!((vo / want - 1.0).abs() < 0.02, "{name}: {vo}");
    }
}

/// The onsemi LM2576 (52 kHz) at 3 A: each voltage, and the table's typical efficiency within 3 points
/// (100 uH of 50 mOhm and a 1N5822; the one switching loss is set over all of them). The template runs in the LM2596's tests, and the
/// models are the readings' to the character (`part_lib::fit`), so this is only run after a change to either.
#[test]
#[ignore = "10 s: run after a change to fit/buck_vm.rs or LM2576.family.fit.json"]
fn the_lm2576_give_their_voltages_and_their_efficiency() {
    let diode = part("1N5822");
    let given = par_map(&[("LM2576TV-ADJ", 5.0, 12.0, 0.77), ("LM2576TV-5", 5.0, 12.0, 0.77), ("LM2576D2T-12", 12.0, 15.0, 0.88), ("LM2576D2T-15", 15.0, 18.0, 0.88)], |&(name, want, vin, eff)| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", vin);
        let fb = if name.ends_with("ADJ") { "fb" } else { "out" };
        place(&mut c, &part(name), "U1", &[("1", "in"), ("2", "sw"), ("3", "0"), ("4", fb), ("5", "0")]);
        place(&mut c, &diode, "D1", &[("K", "sw"), ("A", "0")]);
        if fb == "fb" {
            res(&mut c, "R2", "out", "fb", 6.12e3);
            res(&mut c, "R1", "fb", "0", 2e3);
        }
        let (a, b) = (c.node("out"), c.node("esr"));
        c.add(Element::Capacitor { name: "COUT".into(), a, b, c: 680e-6 });
        res(&mut c, "RESR", "esr", "0", 0.05);
        let (a, x, b) = (c.node("sw"), c.node("lx"), c.node("out"));
        c.add(Element::Inductor { name: "L1".into(), a, b: x, l: 100e-6 });
        c.add(Element::Resistor { name: "RL1".into(), a: x, b, r: 0.05 });
        res(&mut c, "RL", "out", "0", want / 3.0);
        let s = crate::settle::SettleSettings { tstep: 385e-9, limit: 8e-3, tol: 2e-3, loads: vec!["RL".into()], ..Default::default() };
        let (r, t) = crate::settle::settle(&c, &s, None).unwrap();
        let out = t.signal("V(out)").unwrap();
        let from = t.time[t.time.len() - 1] - 10.0 / 52e3;
        let k: Vec<usize> = (0..t.time.len()).filter(|&k| t.time[k] >= from).collect();
        let area: f64 = k.windows(2).map(|w| out.values[w[0]] * (t.time[w[1]] - t.time[w[0]])).sum();
        (name, want, area / (t.time[k[k.len() - 1]] - t.time[k[0]]), eff, r.efficiency.unwrap())
    });
    for (name, want, vo, eff, e) in given {
        println!("{name}: {vo} V, {e}");
        assert!((vo / want - 1.0).abs() < 0.03, "{name}: {vo} V");
        assert!((e - eff).abs() < 0.03, "{name}: {e} for {eff}");
    }
}

/// The REF50xx of the other voltages measure as their data sheet's one table (2 V over the output, no load).
#[test]
fn the_ref50xx_give_their_voltages_and_their_noise() {
    for (name, v) in [("REF5020", 2.048), ("REF5030", 3.0), ("REF5040", 4.096), ("REF5045", 4.5), ("REF5050", 5.0), ("REF5010", 10.0)] {
        let sim = part(name).sim.unwrap();
        let t = crate::model_meas::ReferenceTest { vout: v, vin0: v + 2.0, nr: true, temp_pin: true, load: 10e-3, expected_dropout: 0.56, noise_band: (10.0, 1e3), noise_lf: true };
        let m = crate::model_meas::reference(&sim.name, &sim.text, &t).unwrap();
        for (key, want, tol) in [("vout", v, 1e-4), ("line", 1.0, 0.05), ("load_src", 20.0, 0.03), ("dropout", 0.56, 0.03), ("noise", 0.9e-6 * v, 0.05), ("noise_lf", 3e-6 * v, 0.1)] {
            let got = m.iter().find(|x| x.key == key).unwrap_or_else(|| panic!("{name}: no {key}")).value;
            assert!((got / want - 1.0).abs() < tol, "{name} {key}: {got:e} for {want:e}");
        }
    }
}

/// The MC34063A in its data sheet's voltage-inverting converter (figure 8: 5 V in, CT 1500 pF, 88 uH, RSC 0.24 Ohm, R1 953,
/// R2 8.2 k, a 1N5819; the IC's GND on the output): -12 V at 100 mA (the output capacitor 33 uF, not 1000, to settle
/// sooner). And its switch in the Darlington connection with FB low (the switch on while CT charges): 1.0 V at 1 A.
#[test]
fn the_mc34063a_inverts_five_volts_to_minus_twelve() {
    let (mc, diode) = (part("MC34063A"), part("1N5819"));
    let runs = par_map(&[false, true], |&darlington| {
        let mut c = Circuit::new();
        if darlington {
            vs(&mut c, "V1", "vcc", "0", 5.0);
            vs(&mut c, "V2", "vl", "0", 10.0);
            place(&mut c, &mc, "U1", &[("1", "c"), ("2", "0"), ("3", "ct"), ("4", "0"), ("5", "0"), ("6", "vcc"), ("7", "vcc"), ("8", "c")]);
            res(&mut c, "RL", "vl", "c", 9.0);
            let (a, b) = (c.node("ct"), 0);
            c.add(Element::Capacitor { name: "CT".into(), a, b, c: 1e-9 });
            return transient(&c, &TranSettings { tstop: 0.2e-3, tstep: 50e-9, uic: true }).unwrap();
        }
        vs(&mut c, "V1", "in", "0", 5.0);
        res(&mut c, "RSC", "in", "ipk", 0.24);
        place(&mut c, &mc, "U1", &[("1", "ipk"), ("2", "e"), ("3", "ct"), ("4", "out"), ("5", "fb"), ("6", "in"), ("7", "ipk"), ("8", "ipk")]);
        place(&mut c, &diode, "D1", &[("K", "e"), ("A", "out")]);
        let (a, b) = (c.node("ct"), c.node("out"));
        c.add(Element::Capacitor { name: "CT".into(), a, b, c: 1.5e-9 });
        let a = c.node("e");
        c.add(Element::Inductor { name: "L1".into(), a, b: 0, l: 88e-6 });
        let a = c.node("out");
        c.add(Element::Capacitor { name: "COUT".into(), a, b: 0, c: 33e-6 });
        res(&mut c, "R1", "fb", "out", 953.0);
        res(&mut c, "R2", "fb", "0", 8.2e3);
        res(&mut c, "RL", "out", "0", 120.0);
        transient(&c, &TranSettings { tstop: 4e-3, tstep: 250e-9, uic: true }).unwrap()
    });
    let t = &runs[0];
    let out = t.signal("V(out)").unwrap();
    let k: Vec<usize> = (0..t.time.len()).filter(|&k| t.time[k] >= 3e-3).collect();
    let vo = k.windows(2).map(|w| out.values[w[0]] * (t.time[w[1]] - t.time[w[0]])).sum::<f64>() / (t.time[k[k.len() - 1]] - t.time[k[0]]);
    assert!((vo + 1.25 * (1.0 + 8.2e3 / 953.0)).abs() < 0.3, "-12 V: {vo}");
    // the Darlington switch: the lowest collector voltage while on, at the current it carries
    let t = &runs[1];
    let (vc, i) = (t.signal("V(c)").unwrap(), t.signal("I(RL)").unwrap());
    let k = (0..t.time.len()).filter(|&k| t.time[k] > 0.05e-3).min_by(|&a, &b| vc.values[a].total_cmp(&vc.values[b])).unwrap();
    assert!((vc.values[k] - 1.0).abs() < 0.05 && (i.values[k].abs() - 1.0).abs() < 0.05, "{} V at {} A", vc.values[k], i.values[k]);
}

/// The LM386 on 6 V into an 8 Ohm speaker through 250 uF (the data sheet's figure 9-1, the bypass pin on 10 uF): a 10 mV, 1 kHz
/// sine comes out 20 times larger (26 dB; the model's 21), 200 times with 10 uF between pins 1 and 8, and a 0.3 V one clips
/// at about 4 V peak to peak (figure 6-3: 4.0 V on 8 Ohm at 6 V).
#[test]
fn the_lm386_drives_a_speaker() {
    let amp = part("LM386");
    let runs = par_map(&[(0.01, false), (0.001, true), (0.3, false)], |&(va, bypass)| {
        let mut c = Circuit::new();
        vs(&mut c, "VS", "vs", "0", 6.0);
        let i = c.node("in");
        c.add(Element::VSource { name: "VI".into(), p: i, n: 0, wave: Waveform::Sin { vo: 0.0, va, freq: 1e3, td: 0.0, theta: 0.0, phase: 0.0 }, ac: None });
        place(&mut c, &amp, "U1", &[("1", "g1"), ("2", "0"), ("3", "in"), ("4", "0"), ("5", "out"), ("6", "vs"), ("7", "byp"), ("8", if bypass { "g8" } else { "nc8" })]);
        for (name, a, b, f) in [("CB", "byp", "0", 10e-6), ("CO", "out", "spk", 250e-6), ("CG", "g1", "g8", 10e-6)] {
            let (a, b) = (c.node(a), c.node(b));
            c.add(Element::Capacitor { name: name.into(), a, b, c: f });
        }
        res(&mut c, "RL", "spk", "0", 8.0);
        res(&mut c, "RX", "g8", "0", 1e9);
        let t = transient(&c, &TranSettings { tstop: 60e-3, tstep: 10e-6, uic: false }).unwrap();
        // at pin 5: on the speaker the coupling capacitor's own ripple (0.28 A for half a millisecond on 250 uF) adds to a clipped wave
        let v = t.signal("V(out)").unwrap();
        let last: Vec<f64> = (0..t.time.len()).filter(|&k| t.time[k] >= 55e-3).map(|k| v.values[k]).collect();
        let (lo, hi) = last.iter().fold((f64::MAX, f64::MIN), |(a, b), &x| (a.min(x), b.max(x)));
        (hi - lo) / (2.0 * va)
    });
    assert!((runs[0] - 21.0).abs() < 1.0, "gain 20: {}", runs[0]);
    assert!((runs[1] - 201.0).abs() < 10.0, "gain 200: {}", runs[1]);
    let pp = runs[2] * 0.6;
    assert!((3.6..4.4).contains(&pp), "clipped: {pp} V peak to peak");
}

/// The motor drivers' truth tables, enables and protections: the DRV8833 runs a 4 Ω, 1 mH motor from 6 V forward and back
/// (its current held near 1 A by the chopping, 0.2 V on a 0.2 Ω sense resistor), stops in sleep and below its UVLO; the
/// L298N drives a 10 Ω motor from 12 V with its 2.5 V of drops, and lets go with EN low.
#[test]
fn the_motor_drivers_follow_their_truth_tables() {
    let (drv, l298) = (part("DRV8833"), part("L298N"));
    // (DRV8833?, VM, in1, in2, enable) -> the motor's current at the end
    let cases: [(bool, f64, f64, f64, f64); 6] =
        [(true, 6.0, 3.3, 0.0, 3.3), (true, 6.0, 0.0, 3.3, 3.3), (true, 6.0, 3.3, 0.0, 0.0), (true, 2.5, 3.3, 0.0, 3.3), (false, 12.0, 5.0, 0.0, 5.0), (false, 12.0, 5.0, 0.0, 0.0)];
    let runs = par_map(&cases, |&(is_drv, vm, in1, in2, en)| {
        let mut c = Circuit::new();
        vs(&mut c, "VM", "vm", "0", vm);
        vs(&mut c, "VI1", "in1", "0", in1);
        vs(&mut c, "VI2", "in2", "0", in2);
        vs(&mut c, "VEN", "en", "0", en);
        if is_drv {
            let nets = [("1", "en"), ("2", "o1"), ("3", "s"), ("4", "o2"), ("5", "b2"), ("6", "0"), ("7", "b1"), ("8", "f"), ("9", "0"), ("10", "0"), ("11", "cp"), ("12", "vm"), ("13", "0"), ("14", "vint"), ("15", "in2"), ("16", "in1")];
            place(&mut c, &drv, "U1", &nets);
            res(&mut c, "RS", "s", "0", 0.2);
            res(&mut c, "RM", "o1", "m", 4.0);
        } else {
            let nets = [("1", "0"), ("2", "o1"), ("3", "o2"), ("4", "vm"), ("5", "in1"), ("6", "en"), ("7", "in2"), ("8", "0"), ("9", "en"), ("10", "0"), ("11", "0"), ("12", "0"), ("13", "b1"), ("14", "b2"), ("15", "0")];
            place(&mut c, &l298, "U1", &nets);
            res(&mut c, "RM", "o1", "m", 10.0);
        }
        let (a, b) = (c.node("m"), c.node("o2"));
        c.add(Element::Inductor { name: "LM".into(), a, b, l: 1e-3 });
        let t = transient(&c, &TranSettings { tstop: 1e-3, tstep: 200e-9, uic: true }).unwrap();
        let i = t.signal("I(LM)").unwrap();
        // the mean over the last 0.2 ms (ten cycles of the chopping)
        let k: Vec<usize> = (0..t.time.len()).filter(|&k| t.time[k] >= 0.8e-3).collect();
        k.windows(2).map(|w| i.values[w[0]] * (t.time[w[1]] - t.time[w[0]])).sum::<f64>() / (t.time[k[k.len() - 1]] - t.time[k[0]])
    });
    // without the chopping 6 V / 4.36 Ω would be 1.38 A
    assert!((0.85..1.05).contains(&runs[0]), "forward, chopped near 1 A: {}", runs[0]);
    assert!((-1.05..-0.85).contains(&runs[1]), "reverse: {}", runs[1]);
    assert!(runs[2].abs() < 1e-3 && runs[3].abs() < 1e-3, "sleep {}, under-voltage {}", runs[2], runs[3]);
    assert!((runs[4] - (12.0 - 1.35 - 1.2) / 10.0).abs() < 0.03, "the L298N's drops: {}", runs[4]);
    assert!(runs[5].abs() < 1e-3, "EN low: {}", runs[5]);
}

/// The TB6612FNG's control table (bridge A, a 10 Ohm + 1 mH motor on 6 V, Vcc 3.3 V): IN1 = H, IN2 = L forward and the
/// other way round reverse; a 20 kHz PWM at half duty brakes (both low sides) between the pulses, so the motor's current
/// keeps about half the full one (its time constant is 95 us); IN1 = IN2 = L lets go (Z) and STBY low stops it.
#[test]
fn the_tb6612_follows_its_control_table() {
    let tb = part("TB6612FNG");
    // (in1, in2, pwm: None = high, Some = 20 kHz at half duty, stby)
    let cases: [(f64, f64, bool, f64); 5] = [(3.3, 0.0, false, 3.3), (0.0, 3.3, false, 3.3), (3.3, 0.0, true, 3.3), (0.0, 0.0, false, 3.3), (3.3, 0.0, false, 0.0)];
    let runs = par_map(&cases, |&(in1, in2, pwm, stby)| {
        let mut c = Circuit::new();
        vs(&mut c, "VM", "vm", "0", 6.0);
        vs(&mut c, "VCC", "vcc", "0", 3.3);
        vs(&mut c, "VI1", "in1", "0", in1);
        vs(&mut c, "VI2", "in2", "0", in2);
        vs(&mut c, "VSB", "stby", "0", stby);
        let p = c.node("pwm");
        let wave = if pwm { Waveform::Pulse { v1: 0.0, v2: 3.3, td: 0.0, tr: 0.1e-6, tf: 0.1e-6, pw: 24.9e-6, per: 50e-6 } } else { Waveform::Dc(3.3) };
        c.add(Element::VSource { name: "VPWM".into(), p, n: 0, wave, ac: None });
        let nets = [
            ("1", "o1"), ("2", "o1"), ("3", "0"), ("4", "0"), ("5", "o2"), ("6", "o2"), ("7", "b2"), ("8", "b2"), ("9", "0"), ("10", "0"), ("11", "b1"), ("12", "b1"),
            ("13", "vm"), ("14", "vm"), ("15", "0"), ("16", "0"), ("17", "0"), ("18", "0"), ("19", "stby"), ("20", "vcc"), ("21", "in1"), ("22", "in2"), ("23", "pwm"), ("24", "vm"),
        ];
        place(&mut c, &tb, "U1", &nets);
        res(&mut c, "RM", "o1", "m", 10.0);
        let (a, b) = (c.node("m"), c.node("o2"));
        c.add(Element::Inductor { name: "LM".into(), a, b, l: 1e-3 });
        let t = transient(&c, &TranSettings { tstop: 1e-3, tstep: 200e-9, uic: true }).unwrap();
        let i = t.signal("I(LM)").unwrap();
        let k: Vec<usize> = (0..t.time.len()).filter(|&k| t.time[k] >= 0.8e-3).collect();
        k.windows(2).map(|w| i.values[w[0]] * (t.time[w[1]] - t.time[w[0]])).sum::<f64>() / (t.time[k[k.len() - 1]] - t.time[k[0]])
    });
    // 6 V over 10 Ohm and the two switches' 0.5 Ohm
    let full = 6.0 / 10.5;
    assert!((runs[0] - full).abs() < 0.01, "forward: {}", runs[0]);
    assert!((runs[1] + full).abs() < 0.01, "reverse: {}", runs[1]);
    assert!((runs[2] - full / 2.0).abs() < 0.03, "PWM with brake between: {}", runs[2]);
    assert!(runs[3].abs() < 1e-3 && runs[4].abs() < 1e-3, "stop {}, standby {}", runs[3], runs[4]);
}

/// The triac and its coupler: a MOC3021M (17 mA in its LED from 2 to 32 ms) fires a BT136-600E that lights a 100 Ohm lamp on
/// 100 V AC; the lamp's current runs both ways while the LED is on and stops at the zero crossing after it goes off (40 ms).
/// A BT136 alone on 12 V DC with a 1 ms gate pulse: it holds 120 mA after the pulse, and lets 1.2 mA go (below IH and IL).
#[test]
fn the_triac_fires_on_its_coupler_and_holds_until_the_zero_crossing() {
    let (bt, moc) = (part("BT136-600E"), part("MOC3021M"));
    let mut c = Circuit::new();
    let (ac, led) = (c.node("ac"), c.node("p"));
    c.add(Element::VSource { name: "VAC".into(), p: ac, n: 0, wave: Waveform::Sin { vo: 0.0, va: 141.0, freq: 50.0, td: 0.0, theta: 0.0, phase: 0.0 }, ac: None });
    c.add(Element::VSource { name: "VLED".into(), p: led, n: 0, wave: Waveform::Pulse { v1: 0.0, v2: 5.0, td: 2e-3, tr: 1e-6, tf: 1e-6, pw: 30e-3, per: 1.0 }, ac: None });
    res(&mut c, "RLED", "p", "la", 220.0);
    res(&mut c, "RL", "ac", "t2", 100.0);
    res(&mut c, "RG", "t2", "g6", 360.0);
    res(&mut c, "RGK", "g", "0", 330.0);
    place(&mut c, &bt, "Q1", &[("1", "0"), ("2", "t2"), ("3", "g")]);
    place(&mut c, &moc, "U1", &[("1", "la"), ("2", "0"), ("3", "nc3"), ("4", "g"), ("5", "nc5"), ("6", "g6")]);
    let t = transient(&c, &TranSettings { tstop: 60e-3, tstep: 20e-6, uic: true }).unwrap();
    let i = t.signal("I(RL)").unwrap();
    let peak = |a: f64, b: f64, f: fn(f64, f64) -> f64, z: f64| (0..t.time.len()).filter(|&k| t.time[k] >= a && t.time[k] < b).map(|k| i.values[k]).fold(z, f);
    assert!(peak(2e-3, 32e-3, f64::max, f64::MIN) > 1.3 && peak(2e-3, 32e-3, f64::min, f64::MAX) < -1.3, "both ways while the LED is on");
    assert!(peak(32e-3, 39e-3, f64::min, f64::MAX) < -0.5, "still on after the LED goes off, until the zero crossing");
    assert!(peak(41e-3, 60e-3, f64::max, f64::MIN).abs() < 1e-3 && peak(41e-3, 60e-3, f64::min, f64::MAX).abs() < 1e-3, "off after it");
    // the gate pulse on DC: held at 120 mA, let go at 1.2 mA
    let held = par_map(&[100.0, 10e3], |&rl| {
        let mut c = Circuit::new();
        vs(&mut c, "V1", "v", "0", 12.0);
        let g = c.node("gp");
        c.add(Element::VSource { name: "VG".into(), p: g, n: 0, wave: Waveform::Pulse { v1: 0.0, v2: 5.0, td: 1e-3, tr: 1e-6, tf: 1e-6, pw: 1e-3, per: 1.0 }, ac: None });
        res(&mut c, "RG", "gp", "g", 330.0);
        res(&mut c, "RL", "v", "t2", rl);
        place(&mut c, &bt, "Q1", &[("1", "0"), ("2", "t2"), ("3", "g")]);
        let t = transient(&c, &TranSettings { tstop: 5e-3, tstep: 10e-6, uic: true }).unwrap();
        *t.signal("I(RL)").unwrap().values.last().unwrap()
    });
    assert!((held[0] - (12.0 - 1.0) / 100.0).abs() < 0.01, "held: {}", held[0]);
    assert!(held[1].abs() < 1e-5, "let go: {}", held[1]);
}

/// Every bundled triac, thyristor and phototriac coupler, whatever its data sheet: a 1 ms trigger on DC turns it on, and it still
/// conducts 0.2 s later (their latch once leaked away in 20 ms); a load below the holding current lets it go.
#[test]
fn everything_that_latches_stays_latched() {
    let latching: Vec<PartDef> = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<PartDef>(t).unwrap()).filter(|p| ["トライアック", "サイリスタ"].contains(&p.category.as_str())).collect();
    assert!(latching.len() >= 23, "{}", latching.len());
    let got = par_map(&latching, |p| {
        let pin = |names: &[&str]| p.pins.iter().find(|q| names.contains(&q.name.as_str())).map(|q| q.number.clone());
        let coupler = pin(&["A"]).is_some() && pin(&["MT2"]).is_some();
        let (a, k) = if pin(&["MT2"]).is_some() { (pin(&["MT2"]).unwrap(), pin(&["MT1"]).unwrap()) } else { (pin(&["A"]).unwrap(), pin(&["K"]).unwrap()) };
        // (a zero-cross type triggers near zero volts only)
        let supply = if coupler { 10.0 } else { 12.0 };
        let run = |load: f64| {
            let mut c = Circuit::new();
            vs(&mut c, "V1", "v", "0", supply);
            let gp = c.node("gp");
            c.add(Element::VSource { name: "VG".into(), p: gp, n: 0, wave: Waveform::Pulse { v1: 0.0, v2: 20.0, td: 1e-3, tr: 1e-6, tf: 1e-6, pw: 1e-3, per: 1.0 }, ac: None });
            res(&mut c, "RL", "v", "a", load);
            let (ka, kk) = (k.clone(), pin(&["K"]).unwrap_or_default());
            let gate = if coupler { pin(&["A"]).unwrap() } else { pin(&["G"]).unwrap() };
            res(&mut c, "RG", "gp", "g", if coupler { 500.0 } else { 150.0 });
            let mut pins: Vec<(&str, &str)> = vec![(&a, "a"), (&ka, "0"), (&gate, "g")];
            if coupler {
                pins.push((&kk, "0"));
            }
            let open: Vec<(String, String)> = p.pins.iter().filter(|q| !pins.iter().any(|(n, _)| *n == q.number)).map(|q| (q.number.clone(), format!("nc{}", q.number))).collect();
            pins.extend(open.iter().map(|(n, net)| (n.as_str(), net.as_str())));
            place(&mut c, p, "Q1", &pins);
            let t = transient(&c, &TranSettings { tstop: 0.2, tstep: 1e-4, uic: true }).unwrap();
            *t.signal("I(RL)").unwrap().values.last().unwrap()
        };
        (run(if coupler { 100.0 } else { 50.0 }), run(10e6))
    });
    for (p, (held, dropped)) in latching.iter().zip(got) {
        assert!(held > 0.07, "{}: {held} A after 0.2 s", p.name);
        assert!(dropped.abs() < 1e-7 + 12.0 / 10e6 * 0.2, "{}: {dropped} A below its holding current", p.name);
    }
}

/// The thyristors: a 1 ms gate pulse at 1 ms turns each on for good on 12 V DC, a negative one or a negative supply does not; on AC the
/// BT151 with its gate held passes the positive half waves only. A BTA16-600BW (three quadrants) stays off with a positive gate
/// current while MT2 is negative, and the standard BTA16-600B lights there.
#[test]
fn the_thyristors_latch_one_way_and_the_snubberless_triac_leaves_its_fourth_quadrant() {
    // (part, its pins A / K / G, supply, gate pulse, load) → the load's current at 60 ms (held, without the gate, for longer than the model's 20 ms leak)
    let runs: [(&str, [&str; 3], f64, f64, f64, f64); 9] = [
        ("BT151-500R", ["2", "1", "3"], 12.0, 5.0, 10.0, 1.1),
        ("BT151-500R", ["2", "1", "3"], 12.0, -5.0, 10.0, 0.0),
        ("BT151-500R", ["2", "1", "3"], -12.0, 5.0, 10.0, 0.0),
        ("BT169D", ["1", "3", "2"], 12.0, 5.0, 100.0, 0.11),
        ("BT169D", ["1", "3", "2"], -12.0, 5.0, 100.0, 0.0),
        ("BTA16-600B", ["2", "1", "3"], 12.0, 20.0, 10.0, 1.08),
        ("BTA16-600B", ["2", "1", "3"], -12.0, 20.0, 10.0, -1.08),
        ("BTA16-600BW", ["2", "1", "3"], 12.0, 20.0, 10.0, 1.08),
        ("BTA16-600BW", ["2", "1", "3"], -12.0, 20.0, 10.0, 0.0),
    ];
    let got = par_map(&runs, |&(name, [a, k, g], supply, pulse, load, _)| {
        let p = part(name);
        let mut c = Circuit::new();
        vs(&mut c, "V1", "v", "0", supply);
        let gp = c.node("gp");
        c.add(Element::VSource { name: "VG".into(), p: gp, n: 0, wave: Waveform::Pulse { v1: 0.0, v2: pulse, td: 1e-3, tr: 1e-6, tf: 1e-6, pw: 1e-3, per: 1.0 }, ac: None });
        res(&mut c, "RG", "gp", "g", if name.starts_with("BTA") { 100.0 } else { 330.0 });
        res(&mut c, "RL", "v", "a", load);
        place(&mut c, &p, "Q1", &[(a, "a"), (k, "0"), (g, "g")]);
        let t = transient(&c, &TranSettings { tstop: 60e-3, tstep: 10e-6, uic: true }).unwrap();
        *t.signal("I(RL)").unwrap().values.last().unwrap()
    });
    for (r, i) in runs.iter().zip(&got) {
        assert!((i - r.5).abs() < 0.03, "{} on {} V with a {} V pulse: {i} A", r.0, r.2, r.3);
    }
    let mut c = Circuit::new();
    let ac = c.node("ac");
    c.add(Element::VSource { name: "VAC".into(), p: ac, n: 0, wave: Waveform::Sin { vo: 0.0, va: 34.0, freq: 50.0, td: 0.0, theta: 0.0, phase: 0.0 }, ac: None });
    vs(&mut c, "VG", "gp", "0", 5.0);
    res(&mut c, "RG", "gp", "g", 330.0);
    res(&mut c, "RL", "ac", "a", 10.0);
    place(&mut c, &part("BT151-500R"), "Q1", &[("2", "a"), ("1", "0"), ("3", "g")]);
    let t = transient(&c, &TranSettings { tstop: 40e-3, tstep: 20e-6, uic: true }).unwrap();
    let i = &t.signal("I(RL)").unwrap().values;
    assert!(i.iter().copied().fold(f64::MIN, f64::max) > 3.2 && i.iter().copied().fold(f64::MAX, f64::min) > -1e-3, "half waves only");
}

/// The TDK CGA NP0 capacitors in an AC analysis (1 A of AC into the part: the voltage is |Z|) against the |Z| of TDK's product
/// pages (the "Download data as CSV" of the Impedance graph, 2026-11): a tenth of the self-resonance, the CSV's lowest point and
/// twice it (the 10 pF's CSV ends at 1.5 times). The models' ESR and ESL were fitted to the curve up to three times the
/// resonance, within 9 % there.
#[test]
fn the_tdk_cga_capacitors_follow_their_impedance_curves() {
    let table: &[(&str, &[(f64, f64)])] = &[
        ("CGA3E2NP01H100D080AA", &[(1.9865e+08, 7.7139e+01), (1.9828e+09, 3.4925e-01), (3.0000e+09, 6.9017e+00)]),
        ("CGA3E2NP01H220J080AA", &[(1.2539e+08, 5.7679e+01), (1.2515e+09, 3.8824e-01), (2.4957e+09, 8.2095e+00)]),
        ("CGA3E2NP01H101J080AA", &[(5.7351e+07, 2.7755e+01), (5.7242e+08, 2.0391e-01), (1.1415e+09, 4.2114e+00)]),
        ("CGA3E2NP01H102J080AA", &[(1.8442e+07, 8.4661e+00), (1.8570e+08, 5.4809e-02), (3.7417e+08, 1.2826e+00)]),
        ("CGA3E2NP01H472J080AA", &[(8.1274e+06, 4.1158e+00), (8.1232e+07, 3.2811e-02), (1.6142e+08, 5.7355e-01)]),
        ("CGA3E2NP01H103J080AA", &[(6.1849e+06, 2.5168e+00), (6.1817e+07, 2.5459e-02), (1.2444e+08, 3.8467e-01)]),
        // X8R and X8L (2026-11-24): fitted to within 10 to 17 % up to three times the resonance
        ("CGA3E3X8R1H104K080AB", &[(2.0839e+06, 8.1407e-01), (2.0748e+07, 1.8951e-02), (4.1960e+07, 1.3208e-01)]),
        ("CGA3E1X8L1C105K080AC", &[(7.5749e+05, 2.4202e-01), (7.5640e+06, 8.4306e-03), (1.5086e+07, 3.6703e-02)]),
        ("CGA4J1X8L1H105K125AC", &[(5.0913e+05, 3.2155e-01), (5.0887e+06, 6.0742e-03), (1.0271e+07, 5.0169e-02)]),
        ("CGA4J1X8L1E475K125AC", &[(2.6228e+05, 1.4580e-01), (2.6214e+06, 3.1267e-03), (5.2912e+06, 2.2780e-02)]),
        ("CGA5L1X8L1H225K160AC", &[(3.4641e+05, 2.3760e-01), (3.4591e+06, 7.1190e-03), (6.8988e+06, 3.7326e-02)]),
        ("CGA5L1X8L1C106K160AC", &[(1.3415e+05, 1.2847e-01), (1.3356e+06, 2.3409e-03), (2.7012e+06, 1.8054e-02)]),
    ];
    let mut bad = vec![];
    for (pn, points) in table {
        let def = part(pn);
        let mut c = Circuit::new();
        place(&mut c, &def, "C1", &[("1", "a"), ("2", "0")]);
        let a = c.node("a");
        c.add(Element::ISource { name: "I1".into(), from: 0, to: a, wave: Waveform::Dc(0.0), ac: Some((1.0, 0.0)) });
        for (f, z) in points.iter() {
            let r = ac_analysis(&c, &AcSettings { fstart: *f, fstop: *f, sweep: AcSweep::Decade(1) }).unwrap();
            let s = r.signal("V(a)").unwrap();
            let model = s.re[0].hypot(s.im[0]);
            if (model / z - 1.0).abs() > if pn.contains("NP0") { 0.10 } else { 0.18 } {
                bad.push(format!("{pn} at {f:.3e} Hz: model {model:.4} ohm, TDK {z:.4} ohm"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// P5: the Bourns SRN6045 coils' Q at the data sheet's test frequency (the table's "Q (Ref.)": 15 at 7.96 MHz, 17 at 2.52 MHz,
/// 22 at 796 kHz), from the resistance across them for the core's loss.
#[test]
fn the_srn6045_coils_have_their_q_and_a_core_loss() {
    for (pn, q, f) in [("SRN6045-2R2Y", 15.0, 7.96e6), ("SRN6045-150M", 17.0, 2.52e6), ("SRN6045-101M", 22.0, 796e3)] {
        let def = part(pn);
        let mut c = Circuit::new();
        place(&mut c, &def, "L1", &[("1", "a"), ("2", "0")]);
        let a = c.node("a");
        c.add(Element::ISource { name: "I1".into(), from: 0, to: a, wave: Waveform::Dc(0.0), ac: Some((1.0, 0.0)) });
        let r = ac_analysis(&c, &AcSettings { fstart: f, fstop: f, sweep: AcSweep::Decade(1) }).unwrap();
        let s = r.signal("V(a)").unwrap();
        let model = s.im[0] / s.re[0];
        assert!((model / q - 1.0).abs() < 0.01, "{pn}: Q {model} at {f} Hz, data sheet {q}");
    }
    // the core's resistance is part of the model's text: 4.225 k for the 15 uH
    let def = part("SRN6045-150M");
    assert!(def.sim.as_ref().unwrap().text.contains("Rcore 1 2 4.225k"));
}

/// The TDK CGA X8R and X8L capacitors lose capacitance with DC voltage as their product pages' DC bias curves show: the small-signal
/// capacitance (AC at 1 kHz over a DC bias) at half and at the full rated voltage, within 5 points of the curve.
#[test]
fn the_tdk_cga_x8r_and_x8l_lose_capacitance_with_dc_bias() {
    let table: &[(&str, f64, &[(f64, f64)])] = &[
        ("CGA3E3X8R1H104K080AB", 100e-9, &[(25.0, 8.5508e-08), (50.0, 5.67107e-08)]),
        ("CGA3E1X8L1C105K080AC", 1e-6, &[(8.0, 7.58064e-07), (16.0, 4.47886e-07)]),
        ("CGA4J1X8L1H105K125AC", 1e-6, &[(25.0, 6.07421e-07), (50.0, 2.96899e-07)]),
        ("CGA4J1X8L1E475K125AC", 4.7e-6, &[(12.5, 2.93873e-06), (25.0, 1.41326e-06)]),
        ("CGA5L1X8L1H225K160AC", 2.2e-6, &[(25.0, 1.47592e-06), (50.0, 7.58772e-07)]),
        ("CGA5L1X8L1C106K160AC", 10e-6, &[(8.0, 7.75404e-06), (16.0, 4.61094e-06)]),
    ];
    let mut bad = vec![];
    for (pn, c0, points) in table {
        let def = part(pn);
        for (v, want) in points.iter() {
            let mut c = Circuit::new();
            place(&mut c, &def, "C1", &[("1", "a"), ("2", "0")]);
            let a = c.node("a");
            c.add(Element::VSource { name: "V1".into(), p: a, n: 0, wave: Waveform::Dc(*v), ac: Some((1.0, 0.0)) });
            let r = ac_analysis(&c, &AcSettings { fstart: 1e3, fstop: 1e3, sweep: AcSweep::Decade(1) }).unwrap();
            let s = r.signal("I(V1)").unwrap();
            let cap = s.re[0].hypot(s.im[0]) / (2.0 * std::f64::consts::PI * 1e3);
            if ((cap - want) / c0).abs() > 0.05 {
                bad.push(format!("{pn} at {v} V: model {cap:.4e} F, TDK {want:.4e} F"));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Würth 74437324033 (3.3 uH) saturates along its data sheet's "Typical Inductance vs. Current" curve: its AC inductance at a DC
/// bias is 3.3 uH at none, 10 % less at 2.75 A and 30 % less at 5.45 A (the table's two saturation currents).
#[test]
fn the_wurth_coil_loses_inductance_as_its_data_sheet_shows() {
    let l_at = |name: &str, bias: f64| {
        let def = part(name);
        let mut c = Circuit::new();
        place(&mut c, &def, "L1", &[("1", "a"), ("2", "0")]);
        let a = c.node("a");
        c.add(Element::ISource { name: "Ib".into(), from: 0, to: a, wave: Waveform::Dc(bias), ac: None });
        c.add(Element::ISource { name: "Iac".into(), from: 0, to: a, wave: Waveform::Dc(0.0), ac: Some((1.0, 0.0)) });
        let r = ac_analysis(&c, &AcSettings { fstart: 1e5, fstop: 1e5, sweep: AcSweep::Decade(1) }).unwrap();
        let s = r.signal("V(a)").unwrap();
        // the imaginary part is w L (the DCR is the real part)
        s.im[0] / (2.0 * std::f64::consts::PI * 1e5)
    };
    // the Murata multilayer LQM2HPN2R2MG0L falls sooner: its figure's 20 °C curve passes 1.79 uH at 0.4 A and 0.81 uH at 1 A
    for (name, bias, want) in [
        ("74437324033", 0.0, 3.3e-6),
        ("74437324033", 2.75, 0.9 * 3.3e-6),
        ("74437324033", 5.45, 0.7 * 3.3e-6),
        ("LQM2HPN2R2MG0L", 0.0, 2.2e-6),
        ("LQM2HPN2R2MG0L", 0.4, 1.79e-6),
        ("LQM2HPN2R2MG0L", 0.53, 0.7 * 2.2e-6),
        ("LQM2HPN2R2MG0L", 1.0, 0.81e-6),
    ] {
        let l = l_at(name, bias);
        assert!((l / want - 1.0).abs() < 0.02, "{name} {bias} A: {l} H, want {want}");
    }
}

/// The ICL7660 makes -5 V from +5 V with two 10 uF: with 250 ohm on the output, the drop gives an output resistance near the
/// data sheet's 55 ohm, and the pump runs at half the oscillator's 10 kHz; 100 pF on OSC slows the oscillator to about 1 kHz.
#[test]
fn the_icl7660_pumps_minus_five_volts() {
    let pump = part("ICL7660");
    let runs = par_map(&[0.0f64, 100e-12], |&cosc| {
        let mut c = Circuit::new();
        vs(&mut c, "VS", "vp", "0", 5.0);
        place(&mut c, &pump, "U1", &[("2", "cp"), ("3", "0"), ("4", "cm"), ("5", "vo"), ("6", "lv"), ("7", "osc"), ("8", "vp")]);
        for (name, a, b, f) in [("C1", "cp", "cm", 10e-6), ("C2", "0", "vo", 10e-6), ("CO", "osc", "0", cosc.max(1e-18))] {
            let (a, b) = (c.node(a), c.node(b));
            c.add(Element::Capacitor { name: name.into(), a, b, c: f });
        }
        res(&mut c, "RL", "vo", "0", 250.0);
        let tstop = if cosc > 0.0 { 12e-3 } else { 10e-3 };
        let t = transient(&c, &TranSettings { tstop, tstep: 2e-6, uic: false }).unwrap();
        let (vo, cm) = (t.signal("V(vo)").unwrap(), t.signal("V(cm)").unwrap());
        let late: Vec<usize> = (0..t.time.len()).filter(|&k| t.time[k] >= tstop - 4e-3).collect();
        let mean = late.iter().map(|&k| vo.values[k]).sum::<f64>() / late.len() as f64;
        // the pump's cycles: CAP- going up through -2 V
        let ups = late.windows(2).filter(|w| cm.values[w[0]] < -2.0 && cm.values[w[1]] >= -2.0).count();
        (mean, ups as f64 / 4e-3)
    });
    let (vo, f) = runs[0];
    let ro = 250.0 * (-5.0 / vo - 1.0);
    assert!((45.0..70.0).contains(&ro), "output resistance {ro} ohm ({vo} V)");
    assert!((4e3..6e3).contains(&f), "pump {f} Hz");
    let f100 = runs[1].1;
    assert!((350.0..650.0).contains(&f100), "pump with 100 pF {f100} Hz");
}

/// The negative regulators: the MC7905 gives -5 V from -10 V, the LM337 -1.25 V x (1 + 720/240) = -5 V (and 65 uA of
/// ADJ current through 720 ohm).
#[test]
fn the_negative_regulators_give_minus_five_volts() {
    let (fixed, adj) = (part("MC7905"), part("LM337"));
    let mut c = Circuit::new();
    vs(&mut c, "Vin", "in", "0", -10.0);
    place(&mut c, &fixed, "U1", &[("1", "0"), ("2", "in"), ("3", "o1")]);
    res(&mut c, "RL1", "o1", "0", 100.0);
    place(&mut c, &adj, "U2", &[("1", "a"), ("2", "in"), ("3", "o2")]);
    res(&mut c, "R1", "o2", "a", 240.0);
    res(&mut c, "R2", "a", "0", 720.0);
    res(&mut c, "RL2", "o2", "0", 100.0);
    let r = dc_op(&c).unwrap();
    let (o1, o2) = (v(&r, "o1"), v(&r, "o2"));
    assert!((o1 + 5.0).abs() < 0.05, "MC7905: {o1}");
    assert!((o2 + 5.05).abs() < 0.05, "LM337: {o2}");
    // M8: the MC7905's -1.0 mV/C (its data sheet's table): 98 mV further from 0 V at 125 °C than at 27 °C
    let hot = v(&dc_op(&c.at_temperature(125.0)).unwrap(), "o1");
    assert!((hot - o1 + 0.098).abs() < 2e-3, "MC7905 at 125 C: {hot}");
}

#[test]
fn the_lm7809_gives_nine_volts() {
    let def = part("LM7809");
    let mut c = Circuit::new();
    vs(&mut c, "Vin", "in", "0", 12.0);
    res(&mut c, "Rl", "out", "0", 100.0);
    place(&mut c, &def, "U1", &[("1", "in"), ("2", "0"), ("3", "out")]);
    let o = v(&dc_op(&c).unwrap(), "out");
    assert!((o - 9.0).abs() < 0.2, "{o}");
}

#[test]
fn the_power_mosfets_switch_and_their_body_diodes_conduct_backwards() {
    // low-side switch: 12 V across 100 ohm, gate 0 V / 10 V
    for name in ["IRF540N", "IRFZ44N"] {
        let def = part(name);
        let run = |vg: f64, vdd: f64| {
            let mut c = Circuit::new();
            vs(&mut c, "Vdd", "vdd", "0", vdd);
            vs(&mut c, "Vg", "g", "0", vg);
            res(&mut c, "Rd", "vdd", "d", 100.0);
            place(&mut c, &def, "Q1", &[("1", "g"), ("2", "d"), ("3", "0")]);
            dc_op(&c).unwrap()
        };
        assert!(v(&run(10.0, 12.0), "d") < 0.1, "{name} on: {}", v(&run(10.0, 12.0), "d"));
        assert!((v(&run(0.0, 12.0), "d") - 12.0).abs() < 1e-3, "{name} off");
        // drain pulled below the source: the body diode clamps near -0.7 V
        let d = v(&run(0.0, -5.0), "d");
        assert!(d < -0.4 && d > -1.2, "{name} body diode: {d}");
    }
    // P-channel high-side switch: source on 12 V, gate 12 V (off) / 2 V (on)
    let def = part("IRF9540N");
    let run = |vg: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "Vdd", "vdd", "0", 12.0);
        vs(&mut c, "Vg", "g", "0", vg);
        res(&mut c, "Rl", "d", "0", 100.0);
        place(&mut c, &def, "Q1", &[("1", "g"), ("2", "d"), ("3", "vdd")]);
        dc_op(&c).unwrap()
    };
    assert!(v(&run(2.0), "d") > 11.5, "on: {}", v(&run(2.0), "d"));
    assert!(v(&run(12.0), "d").abs() < 1e-3, "off");
}

#[test]
fn the_darlingtons_and_power_transistors_switch_a_load() {
    // NPN low-side: base through 10k from 5 V, 12 V across 100 ohm (max 120 mA)
    for (name, c_pin, b_pin, e_pin) in [("TIP120", "2", "1", "3"), ("BD139", "2", "3", "1")] {
        let def = part(name);
        let mut c = Circuit::new();
        vs(&mut c, "Vcc", "vcc", "0", 12.0);
        vs(&mut c, "Vb", "vb", "0", 5.0);
        res(&mut c, "Rb", "vb", "base", 10e3);
        res(&mut c, "Rc", "vcc", "col", 100.0);
        place(&mut c, &def, "Q1", &[(c_pin, "col"), (b_pin, "base"), (e_pin, "0")]);
        let r = dc_op(&c).unwrap();
        // BD139 only gets ~0.4 mA of base current: about 50 mA at hFE 120
        let limit = if name == "TIP120" { 1.0 } else { 8.0 };
        assert!(v(&r, "col") < limit, "{name} collector: {}", v(&r, "col"));
        if name == "TIP120" {
            // two base-emitter drops
            assert!(v(&r, "base") > 1.1 && v(&r, "base") < 1.9, "TIP120 base: {}", v(&r, "base"));
        }
    }
    // PNP high-side: base pulled to ground through 1k
    for (name, c_pin, b_pin, e_pin) in [("TIP125", "2", "1", "3"), ("BD140", "2", "3", "1")] {
        let def = part(name);
        let mut c = Circuit::new();
        vs(&mut c, "Vcc", "vcc", "0", 12.0);
        res(&mut c, "Rb", "base", "0", 1e3);
        res(&mut c, "Rl", "load", "0", 100.0);
        place(&mut c, &def, "Q1", &[(c_pin, "load"), (b_pin, "base"), (e_pin, "vcc")]);
        let r = dc_op(&c).unwrap();
        assert!(v(&r, "load") > 9.0, "{name} passes the supply: {}", v(&r, "load"));
    }
    // off with the base at the emitter level
    let def = part("TIP120");
    let mut c = Circuit::new();
    vs(&mut c, "Vcc", "vcc", "0", 12.0);
    res(&mut c, "Rc", "vcc", "col", 100.0);
    place(&mut c, &def, "Q1", &[("2", "col"), ("1", "0"), ("3", "0")]);
    assert!((v(&dc_op(&c).unwrap(), "col") - 12.0).abs() < 0.01);
}

#[test]
fn the_new_diodes_have_the_right_forward_drops_and_the_12v_zener_clamps() {
    let drop = |name: &str, a: &str, k: &str, vin: f64, r: f64| {
        let def = part(name);
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", vin);
        res(&mut c, "R1", "in", "anode", r);
        place(&mut c, &def, "D1", &[(a, "anode"), (k, "0")]);
        v(&dc_op(&c).unwrap(), "anode")
    };
    // the 3 A diodes at about 1 A
    let sch = drop("1N5822", "A", "K", 5.0, 4.5);
    assert!(sch > 0.2 && sch < 0.5, "1N5822 {sch}");
    let si = drop("1N5408", "A", "K", 5.0, 4.0);
    assert!(si > 0.75 && si < 1.1, "1N5408 {si}");
    let fast = drop("UF4007", "A", "K", 5.0, 4.0);
    assert!(fast > 1.0 && fast < 1.8, "UF4007 {fast}");
    // BAT54 at 10 mA
    let b = drop("BAT54", "1", "3", 5.0, 470.0);
    assert!(b > 0.3 && b < 0.5, "BAT54 {b}");
    // 12 V zener
    let def = part("1N4742A");
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 24.0);
    res(&mut c, "R1", "in", "k", 470.0);
    place(&mut c, &def, "D1", &[("A", "0"), ("K", "k")]);
    let z = v(&dc_op(&c).unwrap(), "k");
    assert!((z - 12.0).abs() < 0.6, "{z}");
}

#[test]
fn the_stimulus_sensors_respond_to_their_input_pin() {
    // photocell: 1 V = 100 lx
    let ldr = |light: f64| {
        let def = part("LDR_GL5528");
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", 1.0);
        vs(&mut c, "Vl", "l", "0", light);
        res(&mut c, "Rs", "x", "0", 1e3);
        place(&mut c, &def, "RL1", &[("1", "in"), ("2", "x"), ("L", "l")]);
        let vx = v(&dc_op(&c).unwrap(), "x");
        (1.0 - vx) / vx * 1e3
    };
    assert!((ldr(0.1) - 15e3).abs() < 200.0, "10 lx: {}", ldr(0.1));
    assert!((ldr(1.0) - 3.77e3).abs() < 100.0, "100 lx: {}", ldr(1.0));
    assert!(ldr(0.0) > 0.9e6, "dark: {}", ldr(0.0));

    // photodiode, reverse biased through 10k: 50 uA per mW/cm2 (the data sheet's Ira at 950 nm)
    let pd = |irr: f64| {
        let def = part("BPW34");
        let mut c = Circuit::new();
        vs(&mut c, "V1", "vcc", "0", 5.0);
        vs(&mut c, "Vl", "l", "0", irr);
        res(&mut c, "R1", "vcc", "k", 10e3);
        place(&mut c, &def, "D1", &[("K", "k"), ("A", "0"), ("L", "l")]);
        v(&dc_op(&c).unwrap(), "k")
    };
    assert!(pd(0.0) > 4.99, "dark: {}", pd(0.0));
    assert!((pd(1.0) - 4.5).abs() < 0.03, "1 mW/cm2: {}", pd(1.0));

    // Hall sensor: Vs/2 with no field, 1.4 mV/G at 5 V, saturates near the rails
    let hall = |b: f64, vcc: f64| {
        let def = part("SS49E");
        let mut c = Circuit::new();
        vs(&mut c, "Vcc", "vcc", "0", vcc);
        vs(&mut c, "Vb", "b", "0", b);
        res(&mut c, "Rl", "out", "0", 100e3);
        place(&mut c, &def, "U1", &[("1", "vcc"), ("2", "0"), ("3", "out"), ("B", "b")]);
        v(&dc_op(&c).unwrap(), "out")
    };
    assert!((hall(0.0, 5.0) - 2.5).abs() < 0.01);
    assert!((hall(1.0, 5.0) - 2.64).abs() < 0.01, "{}", hall(1.0, 5.0));
    assert!((hall(-1.0, 5.0) - 2.36).abs() < 0.01);
    assert!((hall(100.0, 5.0) - 4.8).abs() < 0.02, "{}", hall(100.0, 5.0));
    assert!((hall(0.0, 3.3) - 1.65).abs() < 0.01, "ratiometric");

    // ACS712: Vcc/2 + 185 mV/A
    let acs = |vin: f64| {
        let def = part("ACS712-05B");
        let mut c = Circuit::new();
        vs(&mut c, "Vcc", "vcc", "0", 5.0);
        vs(&mut c, "Vt", "t", "0", vin);
        res(&mut c, "Rt", "t", "ip", 0.5);
        res(&mut c, "Rl", "out", "0", 100e3);
        place(&mut c, &def, "U1", &[("1", "ip"), ("3", "0"), ("5", "0"), ("6", "filt"), ("7", "out"), ("8", "vcc")]);
        v(&dc_op(&c).unwrap(), "out")
    };
    assert!((acs(0.0) - 2.5).abs() < 0.01);
    let i = 1.0 / (0.5 + 0.0012);
    assert!((acs(1.0) - (2.5 + 0.185 * i)).abs() < 0.01, "{}", acs(1.0));
    assert!((acs(-1.0) - (2.5 - 0.185 * i)).abs() < 0.01);

    // INA180A2: 30 mV across a 10 mohm shunt -> 1.5 V
    for (name, gain) in [("INA180A1", 20.0), ("INA180A2", 50.0), ("INA180A3", 100.0)] {
        let def = part(name);
        let mut c = Circuit::new();
        vs(&mut c, "Vcc", "vcc", "0", 5.0);
        vs(&mut c, "Vs", "bus", "0", 12.0);
        res(&mut c, "Rsh", "bus", "load", 0.01);
        res(&mut c, "Rload", "load", "0", 12.0 / 3.0 - 0.01);
        res(&mut c, "Rout", "out", "0", 100e3);
        place(&mut c, &def, "U1", &[("3", "bus"), ("4", "load"), ("5", "vcc"), ("2", "0"), ("1", "out")]);
        let o = v(&dc_op(&c).unwrap(), "out");
        let want = (gain * 0.03_f64).min(4.8);
        assert!((o - want).abs() < 0.03, "{name}: {o} vs {want}");
    }
}

#[test]
fn the_buck_demo_works_with_its_output_as_the_system_ground() {
    // The IC sits on a floating negative rail: the battery's minus is the gnd pin, the inductor's far end is the circuit's 0 V.
    // Every voltage inside the model used to be taken against node 0, so this wiring did not regulate.
    let def = part("BUCK_DEMO");
    let mut c = Circuit::new();
    vs(&mut c, "Vbat", "bat", "neg", 9.0);
    place(&mut c, &def, "U1", &[("1", "bat"), ("2", "neg"), ("3", "sw"), ("4", "fb")]);
    let (sw, out, neg, fb, gnd) = (c.node("sw"), c.node("0"), c.node("neg"), c.node("fb"), 0);
    let _ = out;
    c.add(Element::Inductor { name: "L1".into(), a: sw, b: gnd, l: 33e-6 });
    c.add(Element::Diode { name: "D1".into(), a: neg, k: sw, model: DiodeModel { rs: 0.05, ..DiodeModel::default() } });
    c.add(Element::Capacitor { name: "C1".into(), a: gnd, b: neg, c: 470e-6 });
    res(&mut c, "Rt", "0", "fb", 4.64e3);
    res(&mut c, "Rb", "fb", "neg", 10e3);
    res(&mut c, "Rl", "0", "neg", 1.8);
    let _ = fb;
    let r = transient(&c, &TranSettings { tstop: 8e-3, tstep: 1e-7, uic: false }).unwrap();
    let vneg = &r.signal("V(neg)").unwrap().values;
    let tail: Vec<f64> = vneg.iter().zip(&r.time).filter(|(_, t)| **t > 6e-3).map(|(v, _)| -v).collect();
    let mean = tail.iter().sum::<f64>() / tail.len() as f64;
    assert!((mean - 1.8).abs() < 0.05, "the output should settle at 1.8 V, not {mean}");
}

#[test]
fn the_74hc4017_counts_one_output_at_a_time_and_wraps_after_ten() {
    let def = part("74HC4017");
    let pin = |n: &str| def.pins.iter().find(|p| p.name == n).unwrap().number.clone();
    let mut c = Circuit::new();
    vs(&mut c, "Vcc", "vcc", "0", 5.0);
    let a = c.node("cp");
    let s = parse_source_full("PULSE(0 5 100u 1u 1u 50u 100u)").unwrap();
    c.add(Element::VSource { name: "Vcp".into(), p: a, n: 0, wave: s.wave, ac: s.ac });
    // MR is high at the start (the operating point is then a reset counter) and falls at 40 us
    let m = c.node("mr");
    let s = parse_source_full("PULSE(5 0 40u 1u 1u 1 2)").unwrap();
    c.add(Element::VSource { name: "Vmr".into(), p: m, n: 0, wave: s.wave, ac: s.ac });
    let names: Vec<String> = (0..10).map(|k| format!("q{k}")).collect();
    let mut nets: Vec<(String, String)> = vec![(pin("VCC"), "vcc".into()), (pin("GND"), "0".into()), (pin("CE"), "0".into()), (pin("CP"), "cp".into()), (pin("MR"), "mr".into()), (pin("CO"), "co".into())];
    for (k, n) in names.iter().enumerate() {
        nets.push((pin(&format!("Q{k}")), n.clone()));
    }
    let wiring: Vec<(&str, &str)> = nets.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    place(&mut c, &def, "U1", &wiring);
    let r = transient(&c, &TranSettings { tstop: 1.45e-3, tstep: 1e-6, uic: false }).unwrap();
    let at = |net: &str, t: f64| {
        let i = r.time.iter().position(|x| *x >= t).unwrap();
        r.signal(&format!("V({net})")).unwrap().values[i]
    };
    // the clock rises at 100 us, 200 us, ...: after n rising edges output n mod 10 is the only one that is high
    for edges in 0..=12usize {
        let t = 100e-6 * edges as f64 + 90e-6;
        if t < 60e-6 {
            continue;
        }
        let want = edges % 10;
        let high: Vec<usize> = (0..10).filter(|k| at(&names[*k], t) > 2.5).collect();
        assert_eq!(high, vec![want], "after {edges} clock edges (t = {t})");
    }
    // carry out: high while the count is 0..4
    assert!(at("co", 100e-6 * 2.0 + 90e-6) > 2.5 && at("co", 100e-6 * 7.0 + 90e-6) < 2.5);
}

/// The 74HC4017 counts on a 3.3 V supply and on a floating one (GND pin at -1.8 V, VCC pin at +3.0 V): the levels follow the supply pins.
#[test]
fn the_74hc4017_counts_on_3v3_and_on_a_floating_supply() {
    for (vss, vcc) in [(0.0, 3.3), (-1.8, 3.0)] {
        let def = part("74HC4017");
        let pin = |n: &str| def.pins.iter().find(|p| p.name == n).unwrap().number.clone();
        let mut c = Circuit::new();
        vs(&mut c, "Vss", "vss", "0", vss);
        vs(&mut c, "Vcc", "vcc", "0", vcc);
        let span = vcc - vss;
        let a = c.node("cp");
        let s = parse_source_full(&format!("PULSE({vss} {} 100u 1u 1u 50u 100u)", vss + span)).unwrap();
        c.add(Element::VSource { name: "Vcp".into(), p: a, n: 0, wave: s.wave, ac: s.ac });
        let m = c.node("mr");
        let s = parse_source_full(&format!("PULSE({} {vss} 40u 1u 1u 1 2)", vss + span)).unwrap();
        c.add(Element::VSource { name: "Vmr".into(), p: m, n: 0, wave: s.wave, ac: s.ac });
        let names: Vec<String> = (0..10).map(|k| format!("q{k}")).collect();
        let mut nets: Vec<(String, String)> = vec![(pin("VCC"), "vcc".into()), (pin("GND"), "vss".into()), (pin("CE"), "vss".into()), (pin("CP"), "cp".into()), (pin("MR"), "mr".into()), (pin("CO"), "co".into())];
        for (k, n) in names.iter().enumerate() {
            nets.push((pin(&format!("Q{k}")), n.clone()));
        }
        let wiring: Vec<(&str, &str)> = nets.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        place(&mut c, &def, "U1", &wiring);
        let r = transient(&c, &TranSettings { tstop: 1.45e-3, tstep: 1e-6, uic: false }).unwrap();
        let at = |net: &str, t: f64| {
            let i = r.time.iter().position(|x| *x >= t).unwrap();
            r.signal(&format!("V({net})")).unwrap().values[i]
        };
        for edges in 1..=12usize {
            let t = 100e-6 * edges as f64 + 90e-6;
            let want = edges % 10;
            let high: Vec<usize> = (0..10).filter(|k| at(&names[*k], t) > vss + 0.5 * span).collect();
            assert_eq!(high, vec![want], "after {edges} clock edges on {vss}..{vcc}");
            // and the high level is the supply, not 5 V
            assert!((at(&names[want], t) - vcc).abs() < 0.15, "high output {} on {vss}..{vcc}", at(&names[want], t));
        }
    }
}

/// The TVS diodes made from Bourns' tables (`part_lib::tvs`) at their DC operating point: SMAJ12A passes 12 V with almost
/// nothing flowing, clamps 30 V through 10 ohm between its breakdown and its clamping voltage, and conducts forward on a
/// negative voltage; SMAJ12CA clamps either way.
#[test]
fn table_tvs_diodes_clamp_between_their_breakdown_and_clamping_voltages() {
    let tvs = |name: &str| part_lib::tvs::bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}")).clone();
    let run = |def: &PartDef, volts: f64, ohms: f64| {
        let pins = &def.sim.as_ref().unwrap().pins;
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", volts);
        res(&mut c, "R1", "in", "k", ohms);
        // the first model pin is the anode (A, or 1 of a bidirectional one): to ground; the other to the line
        place(&mut c, def, "D1", &[(pins[0].as_str(), "0"), (pins[1].as_str(), "k")]);
        let r = dc_op(&c).unwrap();
        (v(&r, "k"), (volts - v(&r, "k")) / ohms)
    };
    let uni = tvs("SMAJ12A");
    let (_, i) = run(&uni, 12.0, 1e3);
    assert!(i.abs() < 1e-6, "12 V: {i} A (the table: 1 uA at most)");
    let (vk, i) = run(&uni, 30.0, 10.0);
    assert!(vk > 13.3 && vk < 19.9 && i > 1.0, "30 V through 10 ohm: {vk} V, {i} A");
    let (vk, _) = run(&uni, -5.0, 10.0);
    assert!((-1.2..-0.5).contains(&vk), "forward: {vk} V");
    let bi = tvs("SMAJ12CA");
    for s in [1.0, -1.0] {
        let (vk, _) = run(&bi, 30.0 * s, 10.0);
        assert!(vk * s > 13.3 && vk * s < 19.9, "{s}: {vk} V");
    }
}

/// The Schottky rectifiers made from the tables (`part_lib::schottky`): at the rated current the drop is within 15 mV of
/// the 25 °C curve's reading and below the table's maximum, the reverse voltage at the rated VRRM draws less than the
/// table's maximum leakage, and the 60 V parts drop more than the 40 V ones.
#[test]
fn table_schottky_rectifiers_drop_like_their_curves_and_block_reverse() {
    let diode = |name: &str| part_lib::schottky::bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}")).clone();
    let run = |def: &PartDef, volts: f64, ohms: f64| {
        let pins = &def.sim.as_ref().unwrap().pins;
        let mut c = Circuit::new();
        vs(&mut c, "V1", "in", "0", volts);
        res(&mut c, "R1", "in", "a", ohms);
        place(&mut c, def, "D1", &[(pins[0].as_str(), "a"), (pins[1].as_str(), "0")]);
        let r = dc_op(&c).unwrap();
        (v(&r, "a"), (volts - v(&r, "a")) / ohms)
    };
    // (part, rated current, the curve at it, the table's maximum, VRRM, the maximum leakage)
    for (name, amps, typ, max, vrrm, leak) in [("SS12", 1.0, 0.4194, 0.5, 20.0, 0.2e-3), ("SS16", 1.0, 0.524, 0.75, 60.0, 0.2e-3), ("SS24", 2.0, 0.4308, 0.5, 40.0, 0.4e-3), ("SS26", 2.0, 0.513, 0.7, 60.0, 0.4e-3), ("SS35", 3.0, 0.5378, 0.75, 50.0, 0.5e-3)] {
        let d = diode(name);
        // 10 V through (10 V - VF) / IF: about the rated current
        let (vf, i) = run(&d, 10.0, (10.0 - typ) / amps);
        assert!((i - amps).abs() < 0.02 * amps && (vf - typ).abs() < 0.015 && vf < max, "{name}: {vf} V at {i} A");
        let (_, i) = run(&d, -vrrm * 0.99, 1.0);
        assert!(i.abs() < leak, "{name}: {i} A at {vrrm} V reverse");
    }
    let (v40, _) = run(&diode("SS24"), 10.0, 5.0);
    let (v60, _) = run(&diode("SS26"), 10.0, 5.0);
    assert!(v60 > v40 + 0.05, "the 60 V part drops more: {v40} V, {v60} V");
}

/// The USB ESD arrays (`part_lib::esdarray`): a line at 3.3 V draws almost nothing, a line driven to 20 V through 10 ohm
/// is clamped below the table's clamping voltage at that current, and a line driven to -5 V is held at a diode's drop.
#[test]
fn esd_arrays_clamp_a_line_and_leave_a_signal_alone() {
    for name in ["USBLC6-2SC6", "USBLC6-4SC6", "TPD2E2U06DRL"] {
        let def = part_lib::esdarray::bundled_parts().iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}")).clone();
        let run = |volts: f64, ohms: f64| {
            let mut c = Circuit::new();
            vs(&mut c, "V1", "in", "0", volts);
            vs(&mut c, "VB", "vbus", "0", 5.0);
            res(&mut c, "R1", "in", "io", ohms);
            let nets: Vec<(&str, &str)> = def.sim.as_ref().unwrap().pins.iter().map(|p| (p.as_str(), match p.as_str() { "IO1" => "io", "VBUS" => "vbus", "GND" => "0", _ => "quiet" })).collect();
            place(&mut c, &def, "U1", &nets);
            res(&mut c, "RQ", "quiet", "0", 1e6);
            let r = dc_op(&c).unwrap();
            (v(&r, "io"), (volts - v(&r, "io")) / ohms)
        };
        let (_, i) = run(3.3, 1e3);
        assert!(i.abs() < 1e-7, "{name} at 3.3 V: {i} A");
        let (vio, i) = run(20.0, 10.0);
        let max = if name.starts_with("TPD") { 10.5 } else { 12.5 };
        assert!(vio > 6.0 && vio < max && i > 0.7, "{name} at 20 V: {vio} V, {i} A");
        let (vio, _) = run(-5.0, 10.0);
        assert!((-1.6..-0.5).contains(&vio), "{name} at -5 V: {vio} V");
    }
}

/// The 600 V MOSFETs made from PANJIT's tables (`part_lib::mosfet`), as the simulator runs them: the 1 A die (PJD1NA60A) carries
/// its on resistance at 10 V on the gate, levels off near the data sheet's 1.9 A however hard it is driven (the drift region: the
/// current of a shoot-through), its on resistance about doubles at 150 °C as the data sheet's curve, and its body diode
/// conducts from source to drain.
#[test]
fn the_pjd1na60a_levels_off_near_its_data_sheet_current_and_doubles_its_on_resistance_hot() {
    let def = part_lib::mosfet::bundled_parts().iter().find(|p| p.name == "PJD1NA60A").expect("no PJD1NA60A").clone();
    // the drain from `vd` through 1 mohm (the current), the gate at `vg`
    let circuit = |vg: f64, vd: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "VD", "dd", "0", vd);
        res(&mut c, "RI", "dd", "d", 1e-3);
        vs(&mut c, "VG", "g", "0", vg);
        place(&mut c, &def, "Q1", &[("2", "d"), ("1", "g"), ("3", "0")]);
        c
    };
    let id = |c: &Circuit| {
        let r = dc_op(c).unwrap();
        (v(&r, "dd") - v(&r, "d")) / 1e-3
    };
    // on: 0.5 A (100 V through 193 ohm) at 10 V on the gate is 7.2 ohm (typ), as the data sheet measures it
    let r_on_at = |temp: f64| {
        let mut c = Circuit::new();
        vs(&mut c, "VD", "dd", "0", 100.0);
        res(&mut c, "RL", "dd", "d", 193.0);
        vs(&mut c, "VG", "g", "0", 10.0);
        place(&mut c, &def, "Q1", &[("2", "d"), ("1", "g"), ("3", "0")]);
        let r = dc_op(&c.at_temperature(temp)).unwrap();
        let vds = v(&r, "d");
        vds / ((100.0 - vds) / 193.0)
    };
    let r_on = r_on_at(25.0);
    assert!((r_on - 7.2).abs() < 0.3, "RDS(on) {r_on} ohm");
    // saturation at 30 V: the curve's 1.87 A at 8 V and 1.91 A at 9 V, and no more at 15 V
    for vg in [8.0, 9.0, 15.0] {
        let i = id(&circuit(vg, 30.0));
        assert!((1.7..2.05).contains(&i), "VGS {vg} V: {i} A");
    }
    // hot: 2.09 times at 150 °C
    let hot = r_on_at(150.0);
    assert!((hot / r_on - 2.09).abs() < 0.12, "RDS(on) at 150 °C {hot} ohm ({}×)", hot / r_on);
    // the body diode: 0.84 V at 0.62 A (the data sheet's curve)
    let mut c = Circuit::new();
    vs(&mut c, "VS", "s", "0", 5.0);
    res(&mut c, "R", "s", "q", (5.0 - 0.84) / 0.624);
    place(&mut c, &def, "Q1", &[("2", "0"), ("1", "q"), ("3", "q")]);
    let vf = v(&dc_op(&c).unwrap(), "q");
    assert!((vf - 0.84).abs() < 0.05, "VSD {vf} V");
}

/// ROHM's digital transistors (`part_lib::digitr`): every one meets its table at 25 °C — off below VI(off) max (under 100 µA out), on
/// at VI(on) min (the table's output current with the output at 0.3 V or less), GI at least the table's minimum, VO(on) under 300 mV
/// (250 mV for the 023) — with the PNPs' voltages turned round. The 023's curve (Fig.3): 17 mA at II 0.4 mA and 55 mA at 0.6 mA, VO 10 V.
#[test]
fn rohms_digital_transistors_meet_their_tables() {
    // (code, VI(on) min and its IO in A, VI(off) max, GI min at its IO, VO(on) max at IO / II)
    let table = [
        ("023", 2.6, 5e-3, 0.8, 20.0, 20e-3, 0.25, 10e-3, 1e-3),
        ("123", 3.0, 20e-3, 0.5, 20.0, 20e-3, 0.3, 10e-3, 0.5e-3),
        ("143", 3.0, 20e-3, 0.5, 30.0, 10e-3, 0.3, 10e-3, 0.5e-3),
        ("114", 3.0, 10e-3, 0.5, 30.0, 5e-3, 0.3, 10e-3, 0.5e-3),
        ("124", 3.0, 5e-3, 0.5, 56.0, 5e-3, 0.3, 10e-3, 0.5e-3),
        ("144", 3.0, 2e-3, 0.5, 68.0, 5e-3, 0.3, 10e-3, 0.5e-3),
    ];
    for (code, von, ion, voff, gi_min, gi_io, vo_max, vo_io, vo_ii) in table {
        for npn in [true, false] {
            let name = format!("{}{code}EEB", if npn { "DTC" } else { "DTA" });
            let def = part_lib::digitr::bundled_parts().iter().find(|p| p.name == name).unwrap().clone();
            let s = if npn { 1.0 } else { -1.0 };
            // the output from `vcc` through 1 ohm (its current), the input at `vin`
            let out_current = |vin: f64, vcc: f64| {
                let mut c = Circuit::new();
                vs(&mut c, "VC", "cc", "0", s * vcc);
                res(&mut c, "RI", "cc", "o", 1.0);
                vs(&mut c, "VI", "i", "0", s * vin);
                place(&mut c, &def, "Q1", &[("3", "o"), ("1", "i"), ("2", "0")]);
                let r = dc_op(&c).unwrap();
                s * (v(&r, "cc") - v(&r, "o"))
            };
            assert!(out_current(voff, 5.0) < 100e-6, "{name}: on at VI(off) {voff} V");
            // on: with VI(on) min the output takes its current at 0.3 V (a load that leaves 0.3 V at that current)
            let mut c = Circuit::new();
            vs(&mut c, "VC", "cc", "0", s * 5.0);
            res(&mut c, "RL", "cc", "o", 4.7 / ion);
            vs(&mut c, "VI", "i", "0", s * von);
            place(&mut c, &def, "Q1", &[("3", "o"), ("1", "i"), ("2", "0")]);
            let vo = s * v(&dc_op(&c).unwrap(), "o");
            assert!(vo < 0.3, "{name}: VO {vo} V at VI(on) {von} V");
            // GI at VO 5 V (10 V for the 023): the input current that gives the table's output current
            let vce = if code == "023" { 10.0 } else { 5.0 };
            let gain_at = |ii: f64| {
                let mut c = Circuit::new();
                vs(&mut c, "VC", "o", "0", s * vce);
                let n_ii = c.node("i");
                c.elements.push(crate::circuit::Element::ISource { name: "II".into(), from: 0, to: n_ii, wave: crate::waveform::Waveform::Dc(s * ii), ac: None });
                place(&mut c, &def, "Q1", &[("3", "o"), ("1", "i"), ("2", "0")]);
                let r = dc_op(&c).unwrap();
                -s * r.element("VC").map_or(0.0, |e| e.current)
            };
            // the smallest input current that reaches the output current, by halving
            let (mut lo, mut hi) = (1e-6_f64, 10e-3_f64);
            for _ in 0..40 {
                let mid = (lo * hi).sqrt();
                if gain_at(mid) >= gi_io { hi = mid } else { lo = mid }
            }
            let gi = gi_io / hi;
            assert!(gi >= gi_min, "{name}: GI {gi} at {gi_io} A (table {gi_min} min)");
            // VO(on) at IO / II
            let mut c = Circuit::new();
            let n_io = c.node("o");
                c.elements.push(crate::circuit::Element::ISource { name: "IO".into(), from: 0, to: n_io, wave: crate::waveform::Waveform::Dc(s * vo_io), ac: None });
            let n_ii = c.node("i");
                c.elements.push(crate::circuit::Element::ISource { name: "II".into(), from: 0, to: n_ii, wave: crate::waveform::Waveform::Dc(s * vo_ii), ac: None });
            place(&mut c, &def, "Q1", &[("3", "o"), ("1", "i"), ("2", "0")]);
            let von_out = s * v(&dc_op(&c).unwrap(), "o");
            assert!(von_out < vo_max, "{name}: VO(on) {von_out} V at {vo_io} A / {vo_ii} A");
            if code == "023" {
                for (ii, want) in [(0.4e-3, 17e-3), (0.6e-3, 55e-3)] {
                    let io = gain_at(ii);
                    assert!((io / want - 1.0).abs() < 0.3, "{name}: {io} A at II {ii} A (Fig.3 {want} A)");
                }
            }
        }
    }
}

/// A pulse from 0 V that starts at `td` and lasts `pw`, once.
fn pulse(c: &mut Circuit, name: &str, node: &str, v: f64, td: f64, pw: f64) {
    let p = c.node(node);
    c.add(Element::VSource { name: name.into(), p, n: 0, wave: Waveform::Pulse { v1: 0.0, v2: v, td, tr: 1e-8, tf: 1e-8, pw, per: 1e3 }, ac: None });
}

/// The first time after `from` at which `sig` passes `level` (upwards or downwards).
fn cross(t: &TranResult, sig: &str, from: f64, level: f64, up: bool) -> f64 {
    let s = t.signal(sig).unwrap();
    (1..t.time.len()).find(|&k| t.time[k] > from && ((s.values[k] >= level) == up)).map_or(f64::NAN, |k| t.time[k])
}

/// The photorelays at their data sheets' switching conditions (VDD = 20 V, RL = 200 Ohm): closed after tON, open after tOFF,
/// slower with a small LED current; the pair of MOSFETs carries both directions, the single one conducts backwards when off.
#[test]
fn photorelays_close_and_open_in_their_data_sheets_times() {
    // (part, IF, VF at it, tON, tOFF): tOFF is one value for all currents, so 20 %
    let cases = [("TLP241A", 10e-3, 1.27, 2.7e-3, 0.28e-3), ("TLP241A", 3e-3, 1.22, 8.2e-3, 0.26e-3), ("TLP241B", 5e-3, 1.58, 0.9e-3, 0.08e-3), ("TLP225A", 10e-3, 1.15, 1e-3, 1e-3)];
    let times = par_map(&cases, |&(name, i, vf, ton, toff)| {
        let mut c = Circuit::new();
        pulse(&mut c, "VF", "f", 5.0, 0.1e-3, 3.0 * ton);
        res(&mut c, "RF", "f", "la", (5.0 - vf) / i);
        vs(&mut c, "VDD", "v", "0", 20.0);
        res(&mut c, "RL", "v", "o", 200.0);
        place(&mut c, &part(name), "U1", &[("1", "la"), ("2", "0"), ("3", "0"), ("4", "o")]);
        let t = transient(&c, &TranSettings { tstop: 0.1e-3 + 3.0 * ton + 3.0 * toff, tstep: toff / 50.0, uic: false }).unwrap();
        let off = 0.1e-3 + 3.0 * ton;
        (cross(&t, "V(o)", 0.1e-3, 2.0, false) - 0.1e-3, cross(&t, "V(o)", off, 18.0, true) - off)
    });
    for (&(name, i, _, ton, toff), (on, off)) in cases.iter().zip(times) {
        assert!((on / ton - 1.0).abs() < 0.15, "{name} at {i} A: closes after {on} s, not {ton}");
        assert!((off / toff - 1.0).abs() < 0.25, "{name} at {i} A: opens after {off} s, not {toff}");
    }
    // backwards: the AC types block it, the DC type's body diode does not
    let back = par_map(&["TLP241A", "TLP225A"], |name| {
        let mut c = Circuit::new();
        vs(&mut c, "VDD", "v", "0", -20.0);
        res(&mut c, "RL", "v", "o", 200.0);
        res(&mut c, "RF", "la", "0", 1e3);
        place(&mut c, &part(name), "U1", &[("1", "la"), ("2", "0"), ("3", "0"), ("4", "o")]);
        v(&dc_op(&c).unwrap(), "o")
    });
    assert!(back[0] < -19.9 && back[1] > -1.0, "{back:?}");
}

/// The gate drivers: the output follows the LED after the delay and drives a 10 nF gate through 20 Ohm; below 0.8 of IFLH it
/// stays low. The TLP250H keeps its output low while the supply is under 8.7 V, the TLP250 does not.
#[test]
fn gate_drivers_follow_their_led_after_the_delay() {
    let run = |name: &str, i: f64, vcc: f64| {
        let mut c = Circuit::new();
        pulse(&mut c, "VF", "f", 5.0, 1e-6, 10e-6);
        res(&mut c, "RF", "f", "la", 3.4 / i);
        vs(&mut c, "VCC", "v", "0", vcc);
        res(&mut c, "RG", "o", "g", 20.0);
        let g = c.node("g");
        c.add(Element::Capacitor { name: "CG".into(), a: g, b: 0, c: 10e-9 });
        place(&mut c, &part(name), "U1", &[("1", "n1"), ("2", "la"), ("3", "0"), ("4", "n4"), ("5", "0"), ("6", "o"), ("7", "n7"), ("8", "v")]);
        transient(&c, &TranSettings { tstop: 16e-6, tstep: 10e-9, uic: false }).unwrap()
    };
    for (name, td) in [("TLP250", 0.15e-6), ("TLP250H", 0.25e-6)] {
        let t = run(name, 8e-3, 15.0);
        let (up, down) = (cross(&t, "V(o)", 1e-6, 7.5, true) - 1e-6, cross(&t, "V(o)", 11e-6, 7.5, false) - 11e-6);
        assert!((up / td - 1.0).abs() < 0.3 && (down / td - 1.0).abs() < 0.3, "{name}: {up} s up, {down} s down");
        let g = t.signal("V(g)").unwrap();
        let at = |s: f64| g.values[t.time.iter().position(|&x| x >= s).unwrap()];
        assert!(at(10.9e-6) > 12.0 && at(15.9e-6) < 1.0, "{name}: gate {} V on, {} V off", at(10.9e-6), at(15.9e-6));
        let peak = |i: f64, vcc: f64| run(name, i, vcc).signal("V(o)").unwrap().values.iter().cloned().fold(f64::MIN, f64::max);
        assert!(peak(0.7e-3, 15.0) < 1.0, "{name}: 0.7 mA does not turn it on");
        assert_eq!(peak(8e-3, 8.0) > 4.0, name == "TLP250", "{name} on 8 V: only the H version waits for its supply");
    }
}

/// The TLP627M's switching at the table's condition (VCC = 10 V, IC = 10 mA, RL = 100 Ohm; tr 60 us, tf 30 us typ), and the
/// zero-cross TLP3062: lit in the middle of a half wave it waits for the next zero, where the MOC3021M closes at once.
#[test]
fn the_darlington_is_slow_and_the_zero_cross_triac_waits() {
    let mut c = Circuit::new();
    pulse(&mut c, "VF", "f", 5.0, 0.1e-3, 1e-3);
    res(&mut c, "RF", "f", "la", (5.0 - 1.08) / 0.12e-3);
    vs(&mut c, "VCC", "v", "0", 10.0);
    res(&mut c, "RL", "v", "o", 100.0);
    place(&mut c, &part("TLP627M"), "U1", &[("1", "la"), ("2", "0"), ("3", "0"), ("4", "o")]);
    let t = transient(&c, &TranSettings { tstop: 2e-3, tstep: 2e-6, uic: false }).unwrap();
    let o = t.signal("V(o)").unwrap();
    let low = o.values.iter().cloned().fold(f64::MAX, f64::min);
    let swing = 10.0 - low;
    assert!((0.8..1.3).contains(&swing), "about 10 mA: {swing} V over 100 Ohm");
    let fall = cross(&t, "V(o)", 0.1e-3, 10.0 - 0.9 * swing, false) - cross(&t, "V(o)", 0.1e-3, 10.0 - 0.1 * swing, false);
    let rise = cross(&t, "V(o)", 1.1e-3, 10.0 - 0.1 * swing, true) - cross(&t, "V(o)", 1.1e-3, 10.0 - 0.9 * swing, true);
    assert!((30e-6..70e-6).contains(&fall) && (30e-6..70e-6).contains(&rise), "tr {fall} s, tf {rise} s");

    let lit = par_map(&["TLP3062", "MOC3021M"], |name| {
        let mut c = Circuit::new();
        let ac = c.node("ac");
        c.add(Element::VSource { name: "VAC".into(), p: ac, n: 0, wave: Waveform::Sin { vo: 0.0, va: 141.0, freq: 50.0, td: 0.0, theta: 0.0, phase: 0.0 }, ac: None });
        // lit at 4 ms (134 V), off at 24 ms: the last half wave runs to 30 ms
        pulse(&mut c, "VLED", "p", 5.0, 4e-3, 20e-3);
        res(&mut c, "RLED", "p", "la", 220.0);
        res(&mut c, "RL", "ac", "m", 3.3e3);
        place(&mut c, &part(name), "U1", &[("1", "la"), ("2", "0"), ("3", "nc3"), ("4", "0"), ("5", "nc5"), ("6", "m")]);
        let t = transient(&c, &TranSettings { tstop: 36e-3, tstep: 20e-6, uic: true }).unwrap();
        let i = t.signal("I(RL)").unwrap();
        let most = |a: f64, b: f64| (0..t.time.len()).filter(|&k| t.time[k] >= a && t.time[k] < b).map(|k| i.values[k].abs()).fold(0.0, f64::max);
        // (50 V, the inhibit voltage, is 1.2 ms before the zero)
        [most(4.5e-3, 8.6e-3), most(11e-3, 19e-3), most(24.5e-3, 26e-3), most(31e-3, 36e-3)]
    });
    let [z, r] = [lit[0], lit[1]];
    assert!(z[0] < 1e-3 && z[1] > 0.035 && z[2] > 0.035 && z[3] < 1e-3, "zero-cross: {z:?}");
    assert!(r[0] > 0.035 && r[1] > 0.035 && r[3] < 1e-3, "random: {r:?}");
}

/// A varistor from the table (MOV-14D271K) across a 100 V AC line: next to nothing flows at the line's peak, and a 50 A surge is
/// held at the data sheet's highest clamping voltage; every one of the series holds its own at its test current.
#[test]
fn varistors_leave_the_line_alone_and_clamp_a_surge() {
    let of = |name: &str| part_lib::varistor::bundled_parts().iter().find(|p| p.name == name).unwrap();
    let across = |def: &PartDef, i: f64| {
        let mut c = Circuit::new();
        let a = c.node("a");
        c.add(Element::ISource { name: "I1".into(), from: 0, to: a, wave: Waveform::Dc(i), ac: None });
        res(&mut c, "R1", "a", "0", 1e6);
        place(&mut c, def, "RV1", &[("1", "a"), ("2", "0")]);
        v(&dc_op(&c).unwrap(), "a")
    };
    for s in part_lib::varistor::bundled() {
        for (name, x) in &s.rows {
            let got = across(of(name), x[3]);
            assert!((got / x[4] - 1.0).abs() < 0.02, "{name}: {got} V at {} A, not {}", x[3], x[4]);
        }
    }
    let mut c = Circuit::new();
    let (l, s) = (c.node("l"), c.node("s"));
    c.add(Element::VSource { name: "VAC".into(), p: l, n: 0, wave: Waveform::Sin { vo: 0.0, va: 141.4, freq: 50.0, td: 0.0, theta: 0.0, phase: 0.0 }, ac: None });
    // a 3 kV surge through 60 Ohm at the top of the wave
    res(&mut c, "RL", "s", "a", 60.0);
    c.add(Element::VSource { name: "VS".into(), p: s, n: l, wave: Waveform::Pulse { v1: 0.0, v2: 3e3, td: 5e-3, tr: 1e-6, tf: 10e-6, pw: 10e-6, per: 1.0 }, ac: None });
    place(&mut c, of("MOV-14D271K"), "RV1", &[("1", "a"), ("2", "0")]);
    let t = transient(&c, &TranSettings { tstop: 20e-3, tstep: 10e-6, uic: false }).unwrap();
    let i = t.signal("I(RL)").unwrap();
    let quiet = (0..t.time.len()).filter(|&k| t.time[k] < 4.9e-3 || t.time[k] > 6e-3).map(|k| i.values[k].abs()).fold(0.0, f64::max);
    assert!(quiet < 1e-3, "under 1 mA on 100 V AC: {quiet} A");
    let top = t.signal("V(a)").unwrap().values.iter().cloned().fold(0.0, f64::max);
    assert!((400.0..460.0).contains(&top), "the surge is held near 455 V: {top} V");
}

/// The current regulating diodes (SEMITEC E series) hold their current from the knee to the highest voltage, fall with the
/// temperature, and conduct like a diode the other way round.
#[test]
fn current_regulating_diodes_hold_their_current() {
    let at = |def: &PartDef, volts: f64, temp: f64| {
        let mut c = Circuit::new();
        let a = c.node("a");
        c.add(Element::VSource { name: "V1".into(), p: a, n: 0, wave: Waveform::Dc(volts), ac: None });
        res(&mut c, "R1", "a", "b", 1.0);
        place(&mut c, def, "D1", &[("A", "b"), ("K", "0")]);
        volts - v(&dc_op(&c.at_temperature(temp)).unwrap(), "b")
    };
    let parts = part_lib::crd::bundled_parts();
    for s in part_lib::crd::bundled() {
        for (name, x, _) in &s.rows {
            let def = parts.iter().find(|p| &p.name == name).unwrap();
            let ma = |volts: f64, temp: f64| at(def, volts, temp) * 1e3;
            let ip = ma(10.0, 25.0);
            assert!((ip / x[0] - 1.0).abs() < 0.01, "{name}: {ip} mA at 10 V, not {}", x[0]);
            // the table: at least 80 % at the knee voltage, at most 1.1 times at the highest one
            assert!(ma(x[3], 25.0) > 0.79 * x[0], "{name} at its knee: {}", ma(x[3], 25.0));
            assert!((0.99..1.1).contains(&(ma(x[4], 25.0) / ip)), "{name} at {} V", x[4]);
            let tc = (ma(10.0, 75.0) / ip - 1.0) / 50.0 * 100.0;
            assert!((x[5]..=x[6]).contains(&tc), "{name}: {tc} %/C");
        }
    }
    let e103 = parts.iter().find(|p| p.name == "E-103").unwrap();
    // the figure (its sample holds 9.4 mA): 43 %, 73 %, 86 % of the current at 1, 2, 3 V
    for (volts, k) in [(1.0, 0.43), (2.0, 0.727), (3.0, 0.86)] {
        let got = at(e103, volts, 25.0) / 10e-3;
        assert!((got - k).abs() < 0.04, "{volts} V: {got}, not {k}");
    }
    // what it takes in during a transient run is the voltage across it times its current
    let mut c = Circuit::new();
    let a = c.node("a");
    c.add(Element::VSource { name: "V1".into(), p: a, n: 0, wave: Waveform::Dc(12.0), ac: None });
    place(&mut c, e103, "D1", &[("A", "a"), ("K", "0")]);
    let t = transient(&c, &TranSettings { tstop: 1e-3, tstep: 1e-4, uic: false }).unwrap();
    let p = *crate::tran_power::part_power(&c, &t, "D1").unwrap().last().unwrap();
    assert!((p - 0.12).abs() < 0.002, "{p} W");
    // backwards: tens of mA under a volt
    assert!(at(e103, -1.0, 25.0) < -30e-3);
}

/// The photoreflector LBR-127HLD with the reflecting card in front (REFL 1 V): the light current of the figures, nothing without
/// it, and the table's response time in its order.
#[test]
fn the_photoreflector_sees_the_card() {
    let def = part("LBR-127HLD");
    let circuit = |refl: Waveform, i_f: f64, vcc: f64, rl: f64| {
        let mut c = Circuit::new();
        let (a, r) = (c.node("a"), c.node("refl"));
        c.add(Element::ISource { name: "IF".into(), from: 0, to: a, wave: Waveform::Dc(i_f), ac: None });
        c.add(Element::VSource { name: "VR".into(), p: r, n: 0, wave: refl, ac: None });
        let vc = c.node("vcc");
        c.add(Element::VSource { name: "VCC".into(), p: vc, n: 0, wave: Waveform::Dc(vcc), ac: None });
        res(&mut c, "RL", "vcc", "c", rl);
        place(&mut c, &def, "U1", &[("1", "a"), ("2", "0"), ("3", "0"), ("4", "c"), ("L", "refl")]);
        c
    };
    let ic = |refl: f64, i_f: f64, vce: f64| {
        let r = dc_op(&circuit(Waveform::Dc(refl), i_f, vce, 1.0)).unwrap();
        ((vce - v(&r, "c")) * 1e6, v(&r, "a"))
    };
    for (i_f, ua) in [(4e-3, 46.0), (7e-3, 100.0), (20e-3, 390.0), (30e-3, 625.0)] {
        let got = ic(1.0, i_f, 2.0).0;
        assert!((got / ua - 1.0).abs() < 0.08, "IF {i_f}: {got} uA, not {ua}");
    }
    // the slope of IC against VCE: 260 uA at 0.5 V, 350 at 11.5 V (15 mA)
    let slope = ic(1.0, 15e-3, 11.5).0 / ic(1.0, 15e-3, 0.5).0;
    assert!((slope - 1.346).abs() < 0.08, "{slope}");
    let (seen, vf) = ic(1.0, 20e-3, 5.0);
    assert!(seen > 200.0, "the table's min 0.2 mA: {seen}");
    assert!((vf - 1.2).abs() < 0.03, "VF {vf}");
    assert!(ic(0.0, 20e-3, 5.0).0 < 1.0);
    // the card gone by at 1 ms: the collector's rise through 1 kOhm, 10 to 90 %
    let c = circuit(Waveform::Pulse { v1: 0.0, v2: 2.2, td: 0.2e-3, tr: 1e-7, tf: 1e-7, pw: 0.5e-3, per: 1.0 }, 20e-3, 5.0, 1e3);
    let t = transient(&c, &TranSettings { tstop: 1e-3, tstep: 0.5e-6, uic: false }).unwrap();
    let vc = &t.signal("V(c)").unwrap().values;
    let low = vc.iter().cloned().fold(f64::MAX, f64::min);
    let when = |k: f64| (0..t.time.len()).find(|&i| t.time[i] > 0.7e-3 && vc[i] > low + k * (5.0 - low)).map(|i| t.time[i]).unwrap();
    let rise = when(0.9) - when(0.1);
    assert!((8e-6..25e-6).contains(&rise), "{rise} s, the table's 15 us");
}
