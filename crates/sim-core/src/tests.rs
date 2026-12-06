use crate::*;
use sch_core::{Kind, Label, Schematic, Wire};

use crate::dc::VT;

fn r(c: &mut Circuit, name: &str, a: &str, b: &str, ohms: f64) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Resistor { name: name.into(), a, b, r: ohms });
}

fn vs(c: &mut Circuit, name: &str, p: &str, n: &str, dc: f64) {
    let (p, n) = (c.node(p), c.node(n));
    c.add(Element::vdc(name, p, n, dc));
}

fn diode(c: &mut Circuit, name: &str, a: &str, k: &str, m: DiodeModel) {
    let (a, k) = (c.node(a), c.node(k));
    c.add(Element::Diode { name: name.into(), a, k, model: m });
}

fn close(a: f64, b: f64, tol: f64) {
    // gmin (1e-12 S per node) leaks a few nA, so values are exact only to ~1e-7 relative
    let tol = tol.max(2e-8 * b.abs().max(1.0));
    assert!((a - b).abs() <= tol, "{a} != {b} (tol {tol})");
}

/// Tellegen: absorbed powers of all elements sum to zero.
fn assert_power_balance(res: &DcResult) {
    let total: f64 = res.elements.iter().map(|e| e.power).sum();
    let scale: f64 = res.elements.iter().map(|e| e.power.abs()).sum::<f64>().max(1e-3);
    assert!(total.abs() < 1e-7 * scale.max(1.0), "power imbalance {total} (scale {scale})");
}

/// Series loop  V -> R -> junction(IS, nVt)  solved by bisection.
fn diode_oracle(v: f64, r_total: f64, is: f64, nvt: f64) -> (f64, f64) {
    let f = |vj: f64| is * ((vj / nvt).exp() - 1.0) * r_total + vj - v;
    let (mut lo, mut hi) = (-1.0_f64.max(-v.abs() - 1.0), 2.0);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if f(mid) > 0.0 { hi = mid } else { lo = mid }
    }
    let vj = 0.5 * (lo + hi);
    (vj, is * ((vj / nvt).exp() - 1.0))
}

#[test]
fn voltage_divider() {
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 10.0);
    r(&mut c, "R1", "in", "mid", 1000.0);
    r(&mut c, "R2", "mid", "GND", 1000.0);
    let res = dc_op(&c).unwrap();
    close(res.voltage("in").unwrap(), 10.0, 1e-9);
    close(res.voltage("mid").unwrap(), 5.0, 1e-9);
    close(res.element("R1").unwrap().current, 5e-3, 1e-12);
    // the source delivers: current into its + terminal is negative
    close(res.element("V1").unwrap().current, -5e-3, 1e-12);
    close(res.element("V1").unwrap().power, -0.05, 1e-9);
    assert_eq!(res.strategy, "direct");
    assert_power_balance(&res);
}

#[test]
fn capacitor_is_open_inductor_is_short() {
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 5.0);
    r(&mut c, "R1", "in", "a", 1000.0);
    let (a, g) = (c.node("a"), 0);
    c.add(Element::Capacitor { name: "C1".into(), a, b: g, c: 1e-6 });
    let res = dc_op(&c).unwrap();
    close(res.voltage("a").unwrap(), 5.0, 1e-9);
    close(res.element("R1").unwrap().current, 0.0, 1e-12);

    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 5.0);
    r(&mut c, "R1", "in", "a", 1000.0);
    let a = c.node("a");
    c.add(Element::Inductor { name: "L1".into(), a, b: 0, l: 1e-3 });
    let res = dc_op(&c).unwrap();
    close(res.voltage("a").unwrap(), 0.0, 1e-9);
    close(res.element("L1").unwrap().current, 5e-3, 1e-12);
    assert_power_balance(&res);
}

#[test]
fn current_source_into_resistor() {
    let mut c = Circuit::new();
    let a = c.node("a");
    c.add(Element::ISource { name: "I1".into(), from: 0, to: a, wave: Waveform::Dc(2e-3), ac: None });
    r(&mut c, "R1", "a", "0", 1500.0);
    let res = dc_op(&c).unwrap();
    close(res.voltage("a").unwrap(), 3.0, 1e-9);
    assert_power_balance(&res);
}

#[test]
fn diode_matches_scalar_solution() {
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 5.0);
    r(&mut c, "R1", "in", "a", 1000.0);
    diode(&mut c, "D1", "a", "0", DiodeModel::default());
    let res = dc_op(&c).unwrap();
    let (vj, i) = diode_oracle(5.0, 1000.0, 1e-14, VT);
    close(res.voltage("a").unwrap(), vj, 1e-6);
    close(res.element("D1").unwrap().current, i, 1e-9);
    assert_power_balance(&res);
}

#[test]
fn diode_with_series_resistance_and_emission_coefficient() {
    let m = DiodeModel { is: 1e-14, n: 2.0, rs: 5.0, ..DiodeModel::default() };
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 5.0);
    r(&mut c, "R1", "in", "a", 100.0);
    diode(&mut c, "D1", "a", "0", m);
    let res = dc_op(&c).unwrap();
    let (vj, i) = diode_oracle(5.0, 105.0, 1e-14, 2.0 * VT);
    close(res.element("D1").unwrap().current, i, 1e-8);
    close(res.voltage("a").unwrap(), vj + i * 5.0, 1e-6);
    assert_power_balance(&res);
}

#[test]
fn reverse_biased_diode_blocks() {
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", -5.0);
    r(&mut c, "R1", "in", "a", 1000.0);
    diode(&mut c, "D1", "a", "0", DiodeModel::default());
    let res = dc_op(&c).unwrap();
    close(res.voltage("a").unwrap(), -5.0, 1e-6);
    assert!(res.element("D1").unwrap().current.abs() < 1e-12);
}

#[test]
fn high_voltage_into_diode_converges() {
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 100.0);
    r(&mut c, "R1", "in", "a", 10.0);
    diode(&mut c, "D1", "a", "0", DiodeModel::default());
    let res = dc_op(&c).unwrap();
    let vd = res.voltage("a").unwrap();
    assert!(vd > 0.6 && vd < 1.0, "{vd}");
    close(res.element("R1").unwrap().current, (100.0 - vd) / 10.0, 1e-9);
    assert_power_balance(&res);
}

#[test]
fn diode_chain_converges() {
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 20.0);
    r(&mut c, "R1", "in", "n0", 100.0);
    for i in 0..10 {
        let (a, k) = (format!("n{i}"), if i == 9 { "0".to_string() } else { format!("n{}", i + 1) });
        diode(&mut c, &format!("D{i}"), &a, &k, DiodeModel::default());
    }
    let res = dc_op(&c).unwrap();
    let i = res.element("R1").unwrap().current;
    assert!(i > 0.1 && i < 0.2, "{i}");
    for k in 0..10 {
        close(res.element(&format!("D{k}")).unwrap().current, i, 1e-9);
    }
    assert_power_balance(&res);
}

fn bjt_stage(rb: f64, pnp: bool) -> DcResult {
    let model = BjtModel { bf: 200.0, pnp, ..BjtModel::default() };
    let mut c = Circuit::new();
    if pnp {
        // emitter at +10 V, collector load and base resistor to ground
        vs(&mut c, "V1", "vcc", "0", 10.0);
        r(&mut c, "Rb", "b", "0", rb);
        r(&mut c, "Rc", "c", "0", 1000.0);
        let (cc, b, e) = (c.node("c"), c.node("b"), c.node("vcc"));
        c.add(Element::Bjt { name: "Q1".into(), c: cc, b, e, model });
    } else {
        vs(&mut c, "V1", "vcc", "0", 10.0);
        r(&mut c, "Rb", "vcc", "b", rb);
        r(&mut c, "Rc", "vcc", "c", 1000.0);
        let (cc, b) = (c.node("c"), c.node("b"));
        c.add(Element::Bjt { name: "Q1".into(), c: cc, b, e: 0, model });
    }
    dc_op(&c).unwrap()
}

#[test]
fn npn_forward_active() {
    let res = bjt_stage(1e6, false);
    let q = res.element("Q1").unwrap();
    let ib = q.extra.iter().find(|(n, _)| n == "Ib").unwrap().1;
    let ratio = q.current / ib;
    assert!(ratio > 190.0 && ratio < 200.5, "beta {ratio}");
    let vbe = res.voltage("b").unwrap();
    assert!(vbe > 0.5 && vbe < 0.8, "vbe {vbe}");
    close(res.voltage("c").unwrap(), 10.0 - q.current * 1000.0, 1e-9);
    // terminal currents sum to zero
    let ie = q.extra.iter().find(|(n, _)| n == "Ie").unwrap().1;
    close(q.current + ib + ie, 0.0, 1e-12);
    assert_power_balance(&res);
}

#[test]
fn npn_saturation() {
    let res = bjt_stage(10e3, false);
    let q = res.element("Q1").unwrap();
    assert!(q.voltage < 0.3, "vce {}", q.voltage);
    let ib = q.extra.iter().find(|(n, _)| n == "Ib").unwrap().1;
    assert!(q.current / ib < 100.0, "saturated: beta_forced {}", q.current / ib);
    assert_power_balance(&res);
}

#[test]
fn pnp_mirrors_npn() {
    let npn = bjt_stage(1e6, false);
    let pnp = bjt_stage(1e6, true);
    let icn = npn.element("Q1").unwrap().current;
    let icp = pnp.element("Q1").unwrap().current;
    close(icp, -icn, 1e-7); // collector current flows out of the PNP collector
    close(pnp.voltage("c").unwrap(), icn * 1000.0, 1e-4);
    assert_power_balance(&pnp);
}

#[test]
fn controlled_sources() {
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 2.0);
    let (o, i) = (c.node("o"), c.node("in"));
    c.add(Element::Vcvs { name: "E1".into(), p: o, n: 0, cp: i, cn: 0, gain: 3.0 });
    r(&mut c, "RL", "o", "0", 1000.0);
    let g = c.node("g");
    c.add(Element::Vccs { name: "G1".into(), p: 0, n: g, cp: i, cn: 0, gm: 1e-3 }); // 2 mA into node g
    r(&mut c, "RG", "g", "0", 1000.0);
    let res = dc_op(&c).unwrap();
    close(res.voltage("o").unwrap(), 6.0, 1e-9);
    close(res.element("E1").unwrap().current, -6e-3, 1e-9); // delivering: current enters the + terminal negatively
    close(res.voltage("g").unwrap(), 2.0, 1e-9);
    assert_power_balance(&res);
}

#[test]
fn error_cases() {
    // parallel voltage sources with different values
    let mut c = Circuit::new();
    vs(&mut c, "V1", "a", "0", 5.0);
    vs(&mut c, "V2", "a", "0", 3.0);
    assert_eq!(dc_op(&c).unwrap_err(), SimError::Singular);

    // nothing connected to ground
    let mut c = Circuit::new();
    r(&mut c, "R1", "a", "b", 1.0);
    assert_eq!(dc_op(&c).unwrap_err(), SimError::NoGround);
}

#[test]
fn floating_node_is_reported() {
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 5.0);
    r(&mut c, "R1", "in", "0", 1000.0);
    let (a, b) = (c.node("a"), c.node("b"));
    c.add(Element::Capacitor { name: "C1".into(), a, b, c: 1e-6 });
    // a net only a pin outside a part's model is on (an NC pin) touches no element: not reported
    c.node("nc");
    let res = dc_op(&c).unwrap();
    assert!(res.warnings.iter().any(|w| w.contains('a')));
    assert_eq!(res.warnings.len(), 2, "{:?}", res.warnings);
}

// ---------------------------------------------------------------- schematic level

fn wire(s: &mut Schematic, a: (i32, i32), b: (i32, i32)) {
    s.wires.push(Wire { a, b });
}

fn lib_part(name: &str) -> part_lib::PartDef {
    let text = part_lib::EXAMPLES.iter().find(|(n, _)| n.starts_with(name)).unwrap().1;
    serde_json::from_str(text).unwrap()
}

#[test]
fn schematic_divider_end_to_end() {
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "12".into();
    s.add(Kind::Resistor, (6, -6), 0); // R1 10k default
    s.add(Kind::Resistor, (12, 0), 1); // R2
    s.components[2].value = "2.2k".into();
    s.components[1].value = "4.7k".into();
    s.add(Kind::Ground, (0, 6), 0);
    let r2 = s.components[2].pins();
    wire(&mut s, (0, -2), (0, -6));
    wire(&mut s, (0, -6), (4, -6));
    wire(&mut s, (8, -6), (12, -6));
    wire(&mut s, (12, -6), r2[0].1);
    wire(&mut s, r2[1].1, (12, 6));
    wire(&mut s, (12, 6), (0, 6));
    wire(&mut s, (0, 2), (0, 6));
    let c = from_schematic(&s).unwrap();
    let res = dc_op(&c).unwrap();
    let mid = res.element("R2").unwrap().voltage;
    close(mid, 12.0 * 2200.0 / (4700.0 + 2200.0), 1e-9);
    assert_power_balance(&res);
}

#[test]
fn wiring_resistance_sits_in_series_with_the_pin() {
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "12".into();
    s.add(Kind::Resistor, (6, -6), 0);
    s.add(Kind::Resistor, (12, 0), 1);
    s.components[1].value = "4.7k".into();
    s.components[2].value = "2.2k".into();
    s.add(Kind::Ground, (0, 6), 0);
    let r2 = s.components[2].pins();
    wire(&mut s, (0, -2), (0, -6));
    wire(&mut s, (0, -6), (4, -6));
    wire(&mut s, (8, -6), (12, -6));
    wire(&mut s, (12, -6), r2[0].1);
    wire(&mut s, r2[1].1, (12, 6));
    wire(&mut s, (12, 6), (0, 6));
    wire(&mut s, (0, 2), (0, 6));
    let w = [
        WiringR { refdes: "R2".into(), pin: "1".into(), ohm: 2200.0, henry: 0.0, farad: 0.0 },
        WiringR { refdes: "R9".into(), pin: "1".into(), ohm: 1.0, henry: 0.0, farad: 0.0 }, // not in the schematic: ignored
    ];
    let res = dc_op(&from_schematic_with_wiring(&s, &w).unwrap()).unwrap();
    close(res.element("R2").unwrap().voltage, 12.0 * 2200.0 / (4700.0 + 2200.0 + 2200.0), 1e-9);
    // no wiring list: the same as from_schematic
    let plain = dc_op(&from_schematic_with_wiring(&s, &[]).unwrap()).unwrap();
    close(plain.element("R2").unwrap().voltage, 12.0 * 2200.0 / 6900.0, 1e-9);
}

#[test]
fn the_wiring_of_the_legs_of_one_pin_is_in_parallel() {
    // a pin with two pads (a switch with two legs a side) comes as two entries: one resistor and one inductor in the
    // circuit, the legs in parallel, not two elements of one name
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "12".into();
    s.add(Kind::Resistor, (6, -6), 0);
    s.add(Kind::Resistor, (12, 0), 1);
    s.components[1].value = "4.7k".into();
    s.components[2].value = "2.2k".into();
    s.add(Kind::Ground, (0, 6), 0);
    let r2 = s.components[2].pins();
    wire(&mut s, (0, -2), (0, -6));
    wire(&mut s, (0, -6), (4, -6));
    wire(&mut s, (8, -6), (12, -6));
    wire(&mut s, (12, -6), r2[0].1);
    wire(&mut s, r2[1].1, (12, 6));
    wire(&mut s, (12, 6), (0, 6));
    wire(&mut s, (0, 2), (0, 6));
    let leg = |ohm: f64| WiringR { refdes: "R2".into(), pin: "1".into(), ohm, henry: 1e-6, farad: 0.0 };
    let c = from_schematic_with_wiring(&s, &[leg(4400.0), leg(4400.0)]).unwrap();
    assert_eq!(c.elements.iter().filter(|e| e.name() == "R2.1.LW").count(), 1);
    close(dc_op(&c).unwrap().element("R2").unwrap().voltage, 12.0 * 2200.0 / (4700.0 + 2200.0 + 2200.0), 1e-9);
}

#[test]
fn wiring_inductance_matters_for_ac_and_not_for_dc() {
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "0 AC 1".into();
    s.add(Kind::Resistor, (6, -6), 0);
    s.add(Kind::Resistor, (12, 0), 1);
    s.add(Kind::Ground, (0, 6), 0);
    let r2 = s.components[2].pins();
    wire(&mut s, (0, -2), (0, -6));
    wire(&mut s, (0, -6), (4, -6));
    wire(&mut s, (8, -6), (12, -6));
    wire(&mut s, (12, -6), r2[0].1);
    wire(&mut s, r2[1].1, (12, 6));
    wire(&mut s, (12, 6), (0, 6));
    wire(&mut s, (0, 2), (0, 6));
    let w = |henry: f64| [WiringR { refdes: "R2".into(), pin: "1".into(), ohm: 0.1, henry, farad: 0.0 }];
    let (flat, coil) = (from_schematic_with_wiring(&s, &w(0.0)).unwrap(), from_schematic_with_wiring(&s, &w(0.1)).unwrap());
    assert!(coil.elements.iter().any(|e| e.name() == "R2.1.LW") && !flat.elements.iter().any(|e| e.name() == "R2.1.LW"));
    let (d0, d1) = (dc_op(&flat).unwrap(), dc_op(&coil).unwrap());
    close(d0.element("R2").unwrap().voltage, d1.element("R2").unwrap().voltage, 1e-9);
    let at = |c: &Circuit| {
        let r = ac_analysis(c, &AcSettings { fstart: 100e3, fstop: 100e3, sweep: AcSweep::Linear(2) }).unwrap();
        r.signal("I(R2)").unwrap().mag()[0]
    };
    // R2 is 10 kohm; 0.1 H is 63 kohm at 100 kHz, so the current through R2 falls to about a third
    let (m0, m1) = (at(&flat), at(&coil));
    assert!(m1 < 0.5 * m0, "0.1 H in front of R2 cuts 100 kHz: {m0} -> {m1}");
}

#[test]
fn wiring_capacitance_to_the_plane_shunts_the_pin_at_high_frequency() {
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "0 AC 1".into();
    s.add(Kind::Resistor, (6, -6), 0);
    s.add(Kind::Resistor, (12, 0), 1);
    s.add(Kind::Ground, (0, 6), 0);
    let r2 = s.components[2].pins();
    wire(&mut s, (0, -2), (0, -6));
    wire(&mut s, (0, -6), (4, -6));
    wire(&mut s, (8, -6), (12, -6));
    wire(&mut s, (12, -6), r2[0].1);
    wire(&mut s, r2[1].1, (12, 6));
    wire(&mut s, (12, 6), (0, 6));
    wire(&mut s, (0, 2), (0, 6));
    let w = |farad: f64| [WiringR { refdes: "R2".into(), pin: "1".into(), ohm: 0.1, henry: 0.0, farad }];
    let (bare, shunted) = (from_schematic_with_wiring(&s, &w(0.0)).unwrap(), from_schematic_with_wiring(&s, &w(1e-6)).unwrap());
    assert!(shunted.elements.iter().any(|e| e.name() == "R2.1.CW") && !bare.elements.iter().any(|e| e.name() == "R2.1.CW"));
    // DC is untouched: a capacitor passes nothing
    close(dc_op(&bare).unwrap().element("R2").unwrap().voltage, dc_op(&shunted).unwrap().element("R2").unwrap().voltage, 1e-9);
    let at = |c: &Circuit| {
        let r = ac_analysis(c, &AcSettings { fstart: 100e3, fstop: 100e3, sweep: AcSweep::Linear(2) }).unwrap();
        r.signal("I(R2)").unwrap().mag()[0]
    };
    // 1 uF is 1.6 ohm at 100 kHz, against R2's 10 kohm in series with the pin: most of the current goes to the plane
    assert!(at(&shunted) < 0.1 * at(&bare), "{} -> {}", at(&bare), at(&shunted));
}

/// A pad's wiring inductor and capacitor (4 nH, 0.3 pF: a 4.5 GHz resonance with only milliohms of loss) used to ring for ever, and
/// the transient took picosecond steps for the whole run. The `.RD` resistor across the inductor caps Q, so the run stays short.
#[test]
fn wiring_resonance_far_above_the_signal_does_not_make_the_transient_crawl() {
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "PULSE(0 3.3 5n 0.5n 0.5n 50n 100n)".into();
    s.add(Kind::Resistor, (6, -6), 0);
    s.add(Kind::Resistor, (12, 0), 1);
    s.add(Kind::Ground, (0, 6), 0);
    let r2 = s.components[2].pins();
    wire(&mut s, (0, -2), (0, -6));
    wire(&mut s, (0, -6), (4, -6));
    wire(&mut s, (8, -6), (12, -6));
    wire(&mut s, (12, -6), r2[0].1);
    wire(&mut s, r2[1].1, (12, 6));
    wire(&mut s, (12, 6), (0, 6));
    wire(&mut s, (0, 2), (0, 6));
    let w = [WiringR { refdes: "R1".into(), pin: "1".into(), ohm: 0.01, henry: 4e-9, farad: 0.3e-12 }];
    let c = from_schematic_with_wiring(&s, &w).unwrap();
    assert!(c.elements.iter().any(|e| e.name() == "R1.1.RD"));
    let r = transient(&c, &TranSettings { tstop: 1e-6, tstep: 1e-9, uic: false }).unwrap();
    let n = r.time.len();
    assert!(n < 20_000, "{n} points for 1 us");
}

#[test]
fn bypass_capacitors_ringing_through_their_wiring_do_not_hold_the_steps_down() {
    // a pulsed load on a rail that two bypass capacitors share through the copper of their pins: the two pin inductors and the
    // capacitors ring, lightly damped, at a small fraction of the current they carry at the edges (9 100 points without the rule of
    // `WIRING_INDUCTOR`, 3 200 with it, and the rail within 0.2 mV)
    let run = |ending: &str| {
        let mut c = Circuit::new();
        let (vin, rail, load) = (c.node("in"), c.node("rail"), c.node("load"));
        c.add(Element::vdc("V1", vin, 0, 5.0));
        c.add(Element::Resistor { name: "RS".into(), a: vin, b: rail, r: 0.5 });
        for k in 1..=2 {
            let (w, m) = (c.node(&format!("C{k}.1.wire")), c.node(&format!("C{k}.1.wirel")));
            c.add(Element::Resistor { name: format!("C{k}.1.RW"), a: rail, b: m, r: 0.005 });
            c.add(Element::Inductor { name: format!("C{k}.1{ending}"), a: m, b: w, l: 5e-9 });
            c.add(Element::Capacitor { name: format!("C{k}"), a: w, b: 0, c: if k == 1 { 100e-9 } else { 10e-6 } });
        }
        c.add(Element::VSource { name: "VL".into(), p: load, n: 0, wave: Waveform::Pulse { v1: 0.0, v2: 1.0, td: 1e-6, tr: 5e-9, tf: 5e-9, pw: 20e-6, per: 40e-6 }, ac: None });
        c.add(Element::Switch { name: "SL".into(), a: rail, b: 0, cp: load, cn: 0, model: SwitchModel { ron: 5.0, roff: 1e9, vt: 0.5, vw: 0.1 } });
        transient(&c, &TranSettings { tstop: 200e-6, tstep: 1e-6, uic: false }).unwrap()
    };
    let (plain, wiring) = (run(".LX"), run(".LW"));
    let (n0, n1) = (plain.time.len(), wiring.time.len());
    assert!(n1 * 2 < n0, "{n1} points with the wiring rule, {n0} without");
    // the rail is the same (linear between the points of each run)
    let (a, b) = (plain.signal("V(rail)").unwrap(), wiring.signal("V(rail)").unwrap());
    let at = |r: &TranResult, v: &[f64], t: f64| {
        let i = r.time.partition_point(|x| *x < t).clamp(1, r.time.len() - 1);
        v[i - 1] + (v[i] - v[i - 1]) * (t - r.time[i - 1]) / (r.time[i] - r.time[i - 1])
    };
    for t in [0.5e-6, 10e-6, 30e-6, 50e-6, 150e-6, 199e-6] {
        let (x, y) = (at(&plain, &a.values, t), at(&wiring, &b.values, t));
        assert!((x - y).abs() < 1e-3, "V(rail) at {t}: {x} vs {y}");
    }
}

#[test]
fn coupled_supply_and_return_wiring_lowers_the_loop_inductance() {
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "0 AC 1".into();
    s.add(Kind::Resistor, (6, -6), 0);
    s.add(Kind::Resistor, (12, 0), 1);
    s.add(Kind::Ground, (0, 6), 0);
    let r2 = s.components[2].pins();
    wire(&mut s, (0, -2), (0, -6));
    wire(&mut s, (0, -6), (4, -6));
    wire(&mut s, (8, -6), (12, -6));
    wire(&mut s, (12, -6), r2[0].1);
    wire(&mut s, r2[1].1, (12, 6));
    wire(&mut s, (12, 6), (0, 6));
    wire(&mut s, (0, 2), (0, 6));
    // the supply stretch in front of R1 and the return stretch behind R2 are in one loop, 1 H each
    let w = [
        WiringR { refdes: "R1".into(), pin: "1".into(), ohm: 0.0, henry: 1.0, farad: 0.0 },
        WiringR { refdes: "R2".into(), pin: "2".into(), ohm: 0.0, henry: 1.0, farad: 0.0 },
    ];
    let k = |k: f64| [WiringK { a: ("R1".into(), "1".into()), b: ("R2".into(), "2".into()), k }];
    let at = |ks: &[WiringK]| {
        let c = from_schematic_with_layout(&s, &w, ks).unwrap();
        let r = ac_analysis(&c, &AcSettings { fstart: 2e3, fstop: 2e3, sweep: AcSweep::Linear(2) }).unwrap();
        r.signal("I(R1)").unwrap().mag()[0]
    };
    // |Z| = 20k + j25k alone; with k = 0.9 the loop L is 0.2 H: 20k + j2.5k
    let (alone, coupled) = (at(&[]), at(&k(0.9)));
    assert!(coupled > 1.4 * alone, "{alone} -> {coupled}");
    assert!((at(&k(0.0)) - alone).abs() < 1e-12, "k = 0 changes nothing");
    let c = from_schematic_with_layout(&s, &w, &[WiringK { a: ("R1".into(), "1".into()), b: ("R9".into(), "1".into()), k: 0.5 }]).unwrap();
    assert!(!c.elements.iter().any(|e| matches!(e, Element::Mutual { .. })), "a coupling to a missing inductor is ignored");
}

#[test]
fn schematic_reports_bad_values() {
    let mut s = Schematic::default();
    s.add(Kind::Resistor, (0, 0), 0);
    s.components[0].value = "abc".into();
    let errs = from_schematic(&s).unwrap_err();
    assert_eq!(errs[0].refdes, "R1");
    assert!(errs[0].message.contains("abc"));
}

#[test]
fn library_diode_model_is_used() {
    let d = lib_part("1N4148");
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0); // 5 V default
    s.add(Kind::Resistor, (6, -6), 0);
    s.components[1].value = "1k".into();
    s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (12, -6), 0); // A tip (10,-6), K tip (14,-6)
    s.add(Kind::Ground, (16, 6), 0);
    wire(&mut s, (0, -2), (0, -6));
    wire(&mut s, (0, -6), (4, -6));
    wire(&mut s, (8, -6), (10, -6));
    wire(&mut s, (14, -6), (16, -6));
    wire(&mut s, (16, -6), (16, 6));
    wire(&mut s, (0, 2), (0, 6));
    wire(&mut s, (0, 6), (16, 6));
    let c = from_schematic(&s).unwrap();
    let res = dc_op(&c).unwrap();
    // IS=4.092n RS=0.3855 N=1.906 from the part file (crates/part-lib/fits/1N4148.fit.json, 2026-11-12)
    let (vj, i) = diode_oracle(5.0, 1000.0 + 0.3855, 4.092e-9, 1.906 * VT);
    let d1 = res.element("D1").unwrap();
    close(d1.current, i, 1e-8);
    close(d1.voltage, vj + i * 0.3855, 1e-5);
    assert_power_balance(&res);
}

#[test]
fn library_opamp_subckt_follower() {
    let u = lib_part("LM358");
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "1".into();
    s.add_custom(u.symbol(), &u.default_value(), &u.footprint_name(), (20, 0), 0);
    s.add(Kind::Ground, (0, 6), 0);
    // 5 V single supply for the op-amp
    s.add(Kind::VSource, (28, 0), 0);
    s.add(Kind::Ground, (20, 6), 0);
    wire(&mut s, (0, -2), (0, -4));
    wire(&mut s, (0, -4), (16, -4));
    wire(&mut s, (16, -4), (16, -1)); // IN+
    wire(&mut s, (24, 0), (24, 8)); // OUT -> IN- (the route crosses the supply wire without touching it)
    wire(&mut s, (24, 8), (16, 8));
    wire(&mut s, (16, 8), (16, 1));
    wire(&mut s, (0, 2), (0, 6));
    wire(&mut s, (28, -2), (28, -4)); // supply +  -> V+
    wire(&mut s, (28, -4), (20, -4));
    wire(&mut s, (20, 4), (20, 6)); // V- -> ground
    wire(&mut s, (28, 2), (28, 6)); // supply - -> ground
    wire(&mut s, (28, 6), (20, 6));
    let c = from_schematic(&s).unwrap();
    let res = dc_op(&c).unwrap();
    // closed loop gain A/(1+A) with A = 1e5, on the input less the model's offset (3 mV, the data sheet's typ)
    let follower = res.element("U1.Ec2").expect("subcircuit elements are prefixed with the instance name");
    close(follower.voltage, (1.0 - 3e-3) * 1e5 / (1.0 + 1e5), 1e-5);
    assert!(res.warnings.is_empty(), "{:?}", res.warnings);
}

#[test]
fn unsupported_subckt_element_is_an_error_not_silence() {
    let mut c = Circuit::new();
    let (a, b) = (c.node("a"), c.node("b"));
    let text = ".subckt X 1 2
W1 1 0 V1 SW1
.ends X";
    let e = add_subckt_instance(&mut c, "U1", "X", text, &[a, b]).unwrap_err();
    assert!(e.contains("未対応"), "{e}");
}

#[test]
fn model_cards_parse() {
    let text = "* comment\n.model DX D(IS=1e-12 N=1.5\n+ RS=2) ; trailing\n.model QX NPN(BF=250)";
    let m = parse_models(text).unwrap();
    match &m["dx"] {
        spice_in::Model::Diode(d) => assert_eq!((d.is, d.n, d.rs), (1e-12, 1.5, 2.0)),
        _ => panic!(),
    }
    // a card of an unknown kind is skipped; an element that uses it is reported when it is read
    assert!(parse_models(".model Z JFET(X=1)").unwrap().is_empty());
}

#[test]
fn fallback_strategies_reach_the_same_solution() {
    use crate::dc::{dc_op_with, Strategy};
    let mut c = Circuit::new();
    vs(&mut c, "V1", "in", "0", 20.0);
    r(&mut c, "R1", "in", "n0", 100.0);
    for i in 0..6 {
        let (a, k) = (format!("n{i}"), if i == 5 { "0".to_string() } else { format!("n{}", i + 1) });
        diode(&mut c, &format!("D{i}"), &a, &k, DiodeModel { is: 1e-14, n: 1.0, rs: 1.0, ..DiodeModel::default() });
    }
    let q = c.node("n0");
    let b = c.node("base");
    r(&mut c, "Rb", "n0", "base", 47e3);
    c.add(Element::Bjt { name: "Q1".into(), c: q, b, e: 0, model: BjtModel { bf: 150.0, ..BjtModel::default() } });

    let direct = dc_op_with(&c, &[Strategy::Direct]).unwrap();
    let gmin = dc_op_with(&c, &[Strategy::Gmin]).unwrap();
    let source = dc_op_with(&c, &[Strategy::Source]).unwrap();
    assert_eq!((gmin.strategy, source.strategy), ("gmin stepping", "source stepping"));
    for other in [&gmin, &source] {
        for (n, v) in &direct.voltages {
            close(other.voltage(n).unwrap(), *v, 1e-5);
        }
    }
    assert_power_balance(&gmin);
    assert_power_balance(&source);
}

#[test]
fn a_divider_split_over_two_sheets_simulates_as_one_circuit() {
    let mut s = Schematic::default();
    // sheet 1: the source, its + side labelled VIN
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "12".into();
    s.add(Kind::Ground, (0, 6), 0);
    wire(&mut s, (0, 2), (0, 6));
    s.labels.push(Label { pos: (0, -2), text: "VIN".into() });
    // sheet 2: the divider, joined to the source by the label alone
    s.add_sheet();
    s.add(Kind::Resistor, (10, 0), 0);
    s.components[0].value = "4.7k".into();
    s.add(Kind::Resistor, (20, 0), 0);
    s.components[1].value = "2.2k".into();
    s.add(Kind::Ground, (30, 0), 0);
    wire(&mut s, (22, 0), (30, 0));
    s.labels.push(Label { pos: (8, 0), text: "VIN".into() });
    s.labels.push(Label { pos: (12, 0), text: "MID".into() });
    s.labels.push(Label { pos: (18, 0), text: "MID".into() });
    let c = from_schematic(&s).unwrap();
    let res = dc_op(&c).unwrap();
    close(res.element("R2").unwrap().voltage, 12.0 * 2200.0 / (4700.0 + 2200.0), 1e-9);
    assert!(sch_core::to_spice(&s, "two sheets").contains("R2"), "the SPICE text has the parts of every sheet");
}

#[test]
fn a_parameter_sweep_reaches_a_part_on_another_sheet() {
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "10".into();
    s.add(Kind::Ground, (0, 6), 0);
    wire(&mut s, (0, 2), (0, 6));
    s.labels.push(Label { pos: (0, -2), text: "VIN".into() });
    s.add_sheet();
    // the divider is on the second sheet, but the first one is open when the sweep runs
    s.add(Kind::Resistor, (10, 0), 0);
    s.add(Kind::Resistor, (20, 0), 0);
    s.add(Kind::Ground, (30, 0), 0);
    wire(&mut s, (22, 0), (30, 0));
    s.labels.push(Label { pos: (8, 0), text: "VIN".into() });
    s.labels.push(Label { pos: (12, 0), text: "MID".into() });
    s.labels.push(Label { pos: (18, 0), text: "MID".into() });
    s.switch_sheet(0);
    assert!(s.components.iter().all(|c| c.refdes != "R2"));
    let r = param_sweep(&s, &ParamSettings { refdes: "R2".into(), values: vec![1000.0, 3000.0], node: "MID".into(), temp_c: 27.0, analysis: ParamAnalysis::Tran { tstop: 1e-3, tstep: 1e-5, uic: false } });
    assert!(r.is_ok(), "{:?}", r.err());
}

/// The operating point of a circuit with a pulse (or sine) source is the circuit at time 0: the answer says so, and names the source.
/// A circuit of plain DC sources gets no such line.
#[test]
fn dc_warns_that_a_moving_source_is_taken_at_time_zero() {
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.add(Kind::Resistor, (6, -6), 0);
    s.add(Kind::Ground, (0, 6), 0);
    wire(&mut s, (0, -2), (0, -6));
    wire(&mut s, (0, -6), (4, -6));
    wire(&mut s, (8, -6), (12, -6));
    wire(&mut s, (12, -6), (12, 6));
    wire(&mut s, (12, 6), (0, 6));
    wire(&mut s, (0, 2), (0, 6));
    let moving = |s: &Schematic| dc_op(&from_schematic(s).unwrap()).unwrap().warnings.iter().any(|w| w.contains("時間で変わる電源") && w.contains("V1"));
    assert!(!moving(&s), "a plain DC source");
    s.components[0].value = "PULSE(0 3.3 5n 0.5n 0.5n 50n 100n)".into();
    assert!(moving(&s));
}
