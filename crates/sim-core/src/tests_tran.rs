use crate::*;
use sch_core::{Kind, Schematic, Wire};

fn sample(res: &TranResult, name: &str, t: f64) -> f64 {
    let s = res.signal(name).unwrap_or_else(|| panic!("no signal {name}"));
    let i = res.time.partition_point(|&x| x < t).clamp(1, res.time.len() - 1);
    let (t0, t1) = (res.time[i - 1], res.time[i]);
    let f = if t1 > t0 { (t - t0) / (t1 - t0) } else { 0.0 };
    s.values[i - 1] + f * (s.values[i] - s.values[i - 1])
}

fn max_err(res: &TranResult, name: &str, f: impl Fn(f64) -> f64) -> f64 {
    let s = res.signal(name).unwrap();
    res.time.iter().zip(&s.values).map(|(&t, &v)| (v - f(t)).abs()).fold(0.0, f64::max)
}

fn src(c: &mut Circuit, name: &str, p: &str, n: &str, spec: &str) {
    let (p, n) = (c.node(p), c.node(n));
    c.add(Element::VSource { name: name.into(), p, n, wave: parse_source(spec).unwrap(), ac: None });
}

fn res(c: &mut Circuit, name: &str, a: &str, b: &str, ohms: f64) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Resistor { name: name.into(), a, b, r: ohms });
}

fn cap(c: &mut Circuit, name: &str, a: &str, b: &str, farads: f64) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Capacitor { name: name.into(), a, b, c: farads });
}

fn ind(c: &mut Circuit, name: &str, a: &str, b: &str, henries: f64) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Inductor { name: name.into(), a, b, l: henries });
}

fn settings(tstop: f64, tstep: f64, uic: bool) -> TranSettings {
    TranSettings { tstop, tstep, uic }
}

#[test]
fn rc_charging_from_zero_state() {
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "5");
    res(&mut c, "R1", "in", "a", 1000.0);
    cap(&mut c, "C1", "a", "0", 1e-6);
    let r = transient(&c, &settings(5e-3, 20e-6, true)).unwrap();
    let tau = 1e-3;
    // first backward-Euler step costs ~1 mV, trapezoidal steps after that are far tighter
    assert!(max_err(&r, "V(a)", |t| 5.0 * (1.0 - (-t / tau).exp())) < 2e-3);
    // capacitor current i = (5 - v)/R. At t = 0 the zero-state start has no meaningful current
    // (it jumps to 5 mA instantly), so compare from the second point on.
    let i = r.signal("I(C1)").unwrap();
    let err = r.time.iter().zip(&i.values).skip(2).map(|(&t, &v)| (v - 5e-3 * (-t / tau).exp()).abs()).fold(0.0, f64::max);
    assert!(err < 5e-5, "{err}");
}

#[test]
fn rc_charging_with_a_pulse_from_the_dc_point() {
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "PULSE(0 5 0 1n 1n)");
    res(&mut c, "R1", "in", "a", 1000.0);
    cap(&mut c, "C1", "a", "0", 1e-6);
    let r = transient(&c, &settings(5e-3, 20e-6, false)).unwrap();
    assert!(max_err(&r, "V(a)", |t| 5.0 * (1.0 - (-t / 1e-3).exp())) < 2e-3);
    assert_eq!(r.signal("V(a)").unwrap().values[0], 0.0);
}

#[test]
fn dc_source_without_uic_stays_at_the_operating_point() {
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "5");
    res(&mut c, "R1", "in", "a", 1000.0);
    cap(&mut c, "C1", "a", "0", 1e-6);
    let r = transient(&c, &settings(2e-3, 50e-6, false)).unwrap();
    assert!(max_err(&r, "V(a)", |_| 5.0) < 1e-6);
}

#[test]
fn rl_current_rise() {
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "10");
    res(&mut c, "R1", "in", "a", 10.0);
    ind(&mut c, "L1", "a", "0", 10e-3);
    let r = transient(&c, &settings(5e-3, 20e-6, true)).unwrap();
    assert!(max_err(&r, "I(L1)", |t| 1.0 - (-t / 1e-3).exp()) < 2e-3);
}

#[test]
fn underdamped_series_rlc_step_response() {
    let (rr, l, cc) = (10.0, 1e-3, 1e-6);
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "5");
    res(&mut c, "R1", "in", "a", rr);
    ind(&mut c, "L1", "a", "b", l);
    cap(&mut c, "C1", "b", "0", cc);
    let r = transient(&c, &settings(1e-3, 1e-6, true)).unwrap();
    let alpha = rr / (2.0 * l);
    let w0 = (1.0 / (l * cc)).sqrt();
    let wd = (w0 * w0 - alpha * alpha).sqrt();
    let exact = |t: f64| 5.0 * (1.0 - (-alpha * t).exp() * ((wd * t).cos() + alpha / wd * (wd * t).sin()));
    assert!(max_err(&r, "V(b)", exact) < 0.05);
    // it really rings: overshoot well above the final value
    let peak = r.signal("V(b)").unwrap().values.iter().cloned().fold(0.0, f64::max);
    assert!(peak > 7.0 && peak < 8.5, "{peak}");
}

#[test]
fn lowpass_filter_steady_state_amplitude() {
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "SIN(0 1 1k)");
    res(&mut c, "R1", "in", "out", 1000.0);
    cap(&mut c, "C1", "out", "0", 159.155e-9); // fc = 1 kHz
    let r = transient(&c, &settings(10e-3, 10e-6, false)).unwrap();
    let s = r.signal("V(out)").unwrap();
    let peak = r.time.iter().zip(&s.values).filter(|(t, _)| **t > 9e-3).map(|(_, v)| *v).fold(f64::MIN, f64::max);
    assert!((peak - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.01, "{peak}");
    // the source itself is reproduced exactly
    assert!(max_err(&r, "V(in)", |t| (2.0 * std::f64::consts::PI * 1e3 * t).sin()) < 1e-6);
}

#[test]
fn half_wave_rectifier() {
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "SIN(0 5 1k)");
    let (a, o) = (c.node("in"), c.node("out"));
    c.add(Element::Diode { name: "D1".into(), a, k: o, model: DiodeModel::default() });
    res(&mut c, "RL", "out", "0", 1000.0);
    let r = transient(&c, &settings(3e-3, 5e-6, false)).unwrap();
    let s = &r.signal("V(out)").unwrap().values;
    let (max, min) = (s.iter().cloned().fold(f64::MIN, f64::max), s.iter().cloned().fold(f64::MAX, f64::min));
    assert!(max > 4.2 && max < 4.5, "peak {max}");
    assert!(min > -1e-3, "negative half must be blocked, min {min}");
}

#[test]
fn integrator_lands_on_source_corners() {
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "PULSE(0 5 1m 1u 1u 2m 5m)");
    res(&mut c, "R1", "in", "0", 1000.0);
    let r = transient(&c, &settings(8e-3, 0.5e-3, false)).unwrap();
    for t in [1e-3, 1.001e-3, 3.001e-3, 3.002e-3, 6e-3, 6.001e-3] {
        assert!(r.time.iter().any(|x| (x - t).abs() < 1e-12), "no sample at {t}");
    }
    assert!((sample(&r, "V(in)", 1.0005e-3) - 2.5).abs() < 1e-6);
    assert!((sample(&r, "V(in)", 2e-3) - 5.0).abs() < 1e-9);
    assert!(sample(&r, "V(in)", 4e-3).abs() < 1e-9);
    // monotonic time
    assert!(r.time.windows(2).all(|w| w[1] > w[0]));
    assert!((r.time.last().unwrap() - 8e-3).abs() < 1e-12);
}

#[test]
fn invalid_settings_are_rejected() {
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "5");
    res(&mut c, "R1", "in", "0", 1000.0);
    for s in [settings(0.0, 1e-6, false), settings(1e-3, 0.0, false), settings(1.0, 1e-9, false), settings(f64::NAN, 1e-6, false)] {
        assert!(matches!(transient(&c, &s), Err(SimError::Invalid(_))), "{s:?}");
    }
}

fn wire(s: &mut Schematic, a: (i32, i32), b: (i32, i32)) {
    s.wires.push(Wire { a, b });
}

#[test]
fn schematic_rc_with_pulse_source() {
    let mut s = Schematic::default();
    s.add(Kind::VSource, (0, 0), 0);
    s.components[0].value = "PULSE(0 5 0 1n 1n)".into();
    s.add(Kind::Resistor, (6, -6), 0);
    s.components[1].value = "1k".into();
    s.add(Kind::Capacitor, (12, 0), 1);
    s.components[2].value = "1u".into();
    s.add(Kind::Ground, (0, 6), 0);
    for (a, b) in [((0, -2), (0, -6)), ((0, -6), (4, -6)), ((8, -6), (12, -6)), ((12, -6), (12, -2)), ((12, 2), (12, 6)), ((12, 6), (0, 6)), ((0, 2), (0, 6))] {
        wire(&mut s, a, b);
    }
    let c = from_schematic(&s).unwrap();
    let r = transient(&c, &settings(4e-3, 10e-6, false)).unwrap();
    assert!((sample(&r, "I(R1)", 1e-3) - 5e-3 * (-1.0f64).exp()).abs() < 5e-5);
    assert!((sample(&r, "I(R1)", 3e-3) - 5e-3 * (-3.0f64).exp()).abs() < 5e-5);

    // a malformed waveform is reported against the part
    s.components[0].value = "SIN(0 1)".into();
    let errs = from_schematic(&s).unwrap_err();
    assert_eq!(errs[0].refdes, "V1");
}

#[test]
fn a_capacitor_starts_at_its_initial_voltage() {
    let mut c = Circuit::new();
    let a = c.node("a");
    c.add(Element::Resistor { name: "R1".into(), a, b: 0, r: 1e3 });
    c.add(Element::Capacitor { name: "C1".into(), a, b: 0, c: 1e-6 });
    c.set_initial_voltage("C1", 2.0);
    let r = transient(&c, &TranSettings { tstop: 3e-3, tstep: 10e-6, uic: false }).unwrap();
    let v = &r.signal("V(a)").unwrap().values;
    assert!((v[0] - 2.0).abs() < 1e-6, "{}", v[0]);
    let k = r.time.iter().position(|t| *t >= 1e-3).unwrap();
    assert!((v[k] / (2.0 * (-r.time[k] / 1e-3f64).exp()) - 1.0).abs() < 0.01, "discharges with tau = RC: {}", v[k]);
}

#[test]
fn uic_keeps_a_capacitors_initial_voltage_as_spice_does() {
    // V1 5 V → R1 1k → a, C1 a–0 1 µF IC=2; C2 a–b 1 µF IC=0.5 with R2 1k b–0 (a chain from a grounded capacitor),
    // C3 c–d IC=1 with resistors to ground (a capacitor with neither end fixed)
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "5");
    res(&mut c, "R1", "in", "a", 1e3);
    cap(&mut c, "C1", "a", "0", 1e-6);
    cap(&mut c, "C2", "a", "b", 1e-6);
    res(&mut c, "R2", "b", "0", 1e3);
    cap(&mut c, "C3", "c", "d", 1e-6);
    res(&mut c, "R3", "c", "0", 1e3);
    res(&mut c, "R4", "d", "0", 1e3);
    c.set_initial_voltage("C1", 2.0);
    c.set_initial_voltage("C2", 0.5);
    c.set_initial_voltage("C3", 1.0);
    let r = transient(&c, &settings(3e-3, 10e-6, true)).unwrap();
    let v = |n: &str| r.signal(n).unwrap().values[0];
    assert!((v("V(a)") - 2.0).abs() < 1e-9, "{}", v("V(a)"));
    assert!((v("V(a)") - v("V(b)") - 0.5).abs() < 1e-9, "{}", v("V(b)"));
    assert!((v("V(c)") - v("V(d)") - 1.0).abs() < 1e-9);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    // a node with no IC= still starts at zero, as SPICE's UIC (the supply's node is fixed by its source at once)
    let k = r.time.iter().position(|t| *t >= 0.5e-3).unwrap();
    let va = r.signal("V(a)").unwrap().values[k];
    assert!(va > 2.0 && va < 5.0, "charges up from IC=2 toward 5 V: {va}");
}

#[test]
fn uic_reports_a_loop_of_capacitors_that_disagree() {
    let mut c = Circuit::new();
    src(&mut c, "V1", "in", "0", "1");
    res(&mut c, "R1", "in", "a", 1e3);
    cap(&mut c, "C1", "a", "0", 1e-6);
    cap(&mut c, "C2", "a", "0", 1e-6);
    c.set_initial_voltage("C1", 2.0);
    c.set_initial_voltage("C2", 3.0);
    let r = transient(&c, &settings(1e-4, 10e-6, true)).unwrap();
    assert!(r.warnings.iter().any(|w| w.contains("C2") && w.contains("IC=3")), "{:?}", r.warnings);
}

#[test]
fn ic_in_a_schematic_value_and_in_a_subcircuit_line_is_read() {
    let sub = ".subckt BAT p n\nC1 p n 10u IC=3.7\n.ends BAT";
    let mut c = Circuit::new();
    let p = c.node("p");
    add_subckt_instance(&mut c, "X1", "BAT", sub, &[p, 0]).unwrap();
    assert_eq!(c.initial, vec![("X1.C1".to_string(), 3.7)]);
}

#[test]
fn a_capacitor_value_can_carry_an_initial_voltage() {
    use sch_core::{Kind, Schematic, Wire};
    let mut s = Schematic::default();
    let c = s.add(Kind::Capacitor, (0, 0), 0);
    let g = s.add(Kind::Ground, (0, 6), 0);
    let _ = g;
    s.components[c].value = "100u IC=3.2".into();
    let pins = s.components[c].pins();
    s.wires.push(Wire { a: pins[1].1, b: (0, 6) });
    s.wires.push(Wire { a: pins[0].1, b: (-4, 0) });
    let circuit = from_schematic(&s).unwrap();
    assert_eq!(circuit.initial, vec![("C1".to_string(), 3.2)]);
    s.components[c].value = "100u XYZ=1".into();
    assert!(from_schematic(&s).is_err());
}

/// Series RLC (R 10, L 1 mH, C 1 uF: rings at 5 kHz, period 200 us) after a voltage step, with a
/// largest step of a quarter period. A fixed step of that size is far off; the error control must
/// refine it where the waveform bends and stay within 0.5 % of the closed form.
#[test]
fn step_control_follows_the_closed_form_even_with_a_coarse_step() {
    let mut c = Circuit::new();
    let (a, b, o) = (c.node("a"), c.node("b"), c.node("o"));
    c.add(Element::VSource {
        name: "V1".into(),
        p: a,
        n: 0,
        wave: Waveform::Pulse { v1: 0.0, v2: 1.0, td: 0.0, tr: 1e-9, tf: 1e-9, pw: 1.0, per: f64::INFINITY },
        ac: None,
    });
    c.add(Element::Resistor { name: "R1".into(), a, b, r: 10.0 });
    c.add(Element::Inductor { name: "L1".into(), a: b, b: o, l: 1e-3 });
    c.add(Element::Capacitor { name: "C1".into(), a: o, b: 0, c: 1e-6 });
    let r = transient(&c, &TranSettings { tstop: 1e-3, tstep: 50e-6, uic: false }).unwrap();
    let (alpha, w0) = (5000.0_f64, 1.0 / (1e-3_f64 * 1e-6).sqrt());
    let wd = (w0 * w0 - alpha * alpha).sqrt();
    let exact = |t: f64| 1.0 - (-alpha * t).exp() * ((wd * t).cos() + alpha / wd * (wd * t).sin());
    let err = max_err(&r, "V(o)", exact);
    assert!(err < 0.005, "worst error {err} V");
    assert!(r.rejected > 0 && r.time.len() > 21, "the step must have been refined: {} points, {} rejected", r.time.len(), r.rejected);
}
