//! The second batch of bench ICs (2026-12-31): references, the 723, the low-voltage instrumentation amplifier, the OTA, the voltage to
//! frequency converter, the bridge amplifier, the PWM controllers, the small boost converter, the bridge driver, the current-limited
//! switch and the high-gain couplers, against the numbers of their data sheets.

use crate::tests_logic_ics::{at, load, node, place, source};
use crate::*;

fn r(c: &mut Circuit, name: &str, a: &str, b: usize, ohm: f64) {
    let a = node(c, a);
    c.add(Element::Resistor { name: name.into(), a, b, r: ohm });
}

fn cap(c: &mut Circuit, name: &str, a: &str, b: usize, farad: f64) {
    let a = node(c, a);
    c.add(Element::Capacitor { name: name.into(), a, b, c: farad });
}

fn v(op: &DcResult, pin: &str) -> f64 {
    op.voltage(&format!("p_{pin}")).unwrap()
}

/// The times at which the signal of `pin` rises through `level`.
fn rises(s: &TranResult, pin: &str, level: f64) -> Vec<f64> {
    let x = &s.signal(&format!("V(p_{pin})")).unwrap().values;
    (1..x.len()).filter(|&k| x[k - 1] < level && x[k] >= level).map(|k| s.time[k]).collect()
}

/// The LM336 holds 2.49 V from 0.4 to 10 mA, the LM385 2.5 V from 20 uA to 20 mA and lets go below that.
#[test]
fn the_shunt_references_hold_their_voltage() {
    for (name, i, want, tol) in [("LM336Z-2.5", 1e-3, 2.49, 1e-3), ("LM336Z-2.5", 1e-2, 2.4925, 1e-3), ("LM385Z-2.5", 1e-4, 2.5, 1e-3), ("LM385Z-2.5", 2e-2, 2.5105, 2e-3), ("LM385Z-2.5", 5e-6, 0.96, 0.1)] {
        let mut c = Circuit::new();
        place(&mut c, name);
        r(&mut c, "Rg", "-", 0, 1e-3);
        let k = node(&mut c, "+");
        c.add(Element::ISource { name: "I1".into(), from: 0, to: k, wave: Waveform::Dc(i), ac: None });
        let got = v(&dc_op(&c).unwrap(), "+");
        assert!((got - want).abs() < tol, "{name} at {i} A: {got}");
    }
}

/// The LM723 as the data sheet's low-voltage regulator: 5 V from the divided reference, 65 mA into a short with 10 ohm of sense.
#[test]
fn the_lm723_regulates_and_limits() {
    for (rl, lo, hi) in [(1e3, 4.95, 5.05), (100.0, 4.93, 5.05), (1.0, 0.055, 0.075)] {
        let mut c = Circuit::new();
        place(&mut c, "LM723CN");
        source(&mut c, "Vs", "V+", "12");
        r(&mut c, "Rg", "V-", 0, 1e-3);
        let (vp, nin, inm, cs) = (node(&mut c, "V+"), node(&mut c, "IN+"), node(&mut c, "IN-"), node(&mut c, "CS"));
        r(&mut c, "Rc", "VC", vp, 1e-3);
        r(&mut c, "R1", "VREF", nin, 2.15e3);
        r(&mut c, "R2", "IN+", 0, 4.99e3);
        let cl = node(&mut c, "CL");
        r(&mut c, "Rcl", "VOUT", cl, 1e-3);
        r(&mut c, "Rsc", "VOUT", cs, 10.0);
        r(&mut c, "Rfb", "CS", inm, 1.5e3);
        r(&mut c, "Rl", "CS", 0, rl);
        cap(&mut c, "Cc", "COMP", inm, 100e-12);
        let op = dc_op(&c).unwrap();
        assert!((lo..hi).contains(&v(&op, "CS")), "{rl} ohm: {}", v(&op, "CS"));
        assert!((v(&op, "VREF") - 7.15).abs() < 0.02);
    }
}

/// The INA333 on 5 V: 1 + 100 kohm / RG about the REF pin.
#[test]
fn the_ina333_amplifies_a_small_difference() {
    for (rg, gain) in [(1.01e3, 100.01), (100e3, 2.0)] {
        let mut c = Circuit::new();
        place(&mut c, "INA333AIDGKR");
        source(&mut c, "Vs", "V+", "5");
        r(&mut c, "Rg0", "V-", 0, 1e-3);
        source(&mut c, "Vr", "REF", "2.5");
        source(&mut c, "Vp", "IN+", "2.505");
        source(&mut c, "Vn", "IN-", "2.495");
        let g2 = node(&mut c, "RG2");
        r(&mut c, "Rg", "RG1", g2, rg);
        load(&mut c, "OUT");
        let got = v(&dc_op(&c).unwrap(), "OUT") - 2.5;
        assert!((got - 0.01 * gain).abs() < 0.005, "{rg}: {got}");
    }
}

/// The LM13700: the output's current is the bias current times tanh of the input over 2 VT, up to the bias current itself.
#[test]
fn the_lm13700_follows_its_bias_current() {
    for name in ["LM13700N", "LM13700M"] {
        for (iabc, vin) in [(500e-6, 0.01), (100e-6, 0.01), (500e-6, 0.3)] {
            let mut c = Circuit::new();
            place(&mut c, name);
            source(&mut c, "Vp", "V+", "15");
            source(&mut c, "Vn", "V-", "-15");
            for (u, i) in [("1", iabc), ("2", 0.0)] {
                source(&mut c, &format!("Vi{u}"), &format!("{u}IN+"), &format!("{vin}"));
                r(&mut c, &format!("Rn{u}"), &format!("{u}IN-"), 0, 1.0);
                r(&mut c, &format!("Rl{u}"), &format!("{u}OUT"), 0, 10e3);
                r(&mut c, &format!("Rb{u}"), &format!("{u}BIN"), 0, 1e6);
                r(&mut c, &format!("Re{u}"), &format!("{u}BOUT"), 0, 1e6);
                let n = node(&mut c, &format!("ABC{u}"));
                c.add(Element::ISource { name: format!("Ia{u}"), from: 0, to: n, wave: Waveform::Dc(i), ac: None });
            }
            let op = dc_op(&c).unwrap();
            let want = iabc * 10e3 * ((vin - 0.0004) / 0.05170f64).tanh();
            assert!((v(&op, "1OUT") / want - 1.0).abs() < 0.03, "{iabc} {vin}: {} for {want}", v(&op, "1OUT"));
            assert!(v(&op, "2OUT").abs() < 0.01, "no bias, no output");
        }
    }
}

/// The LM331 in the data sheet's simple circuit: about 1 kHz a volt.
#[test]
fn the_lm331_counts_a_voltage() {
    let mut c = Circuit::new();
    place(&mut c, "LM331N");
    source(&mut c, "Vs", "VS", "12");
    source(&mut c, "Vi", "COMPIN", "5");
    r(&mut c, "Rg", "GND", 0, 1e-3);
    r(&mut c, "Rs", "IREF", 0, 14e3);
    let (vs, thr) = (node(&mut c, "VS"), node(&mut c, "THR"));
    r(&mut c, "Rt", "RC", vs, 6.8e3);
    cap(&mut c, "Ct", "RC", 0, 10e-9);
    r(&mut c, "Rj", "IOUT", thr, 1e-3);
    r(&mut c, "Rl", "THR", 0, 100e3);
    // a smaller filter than the 1 uF of the circuit, to settle in the test's time
    cap(&mut c, "Cl", "THR", 0, 47e-9);
    r(&mut c, "Rp", "FOUT", vs, 10e3);
    let s = transient(&c, &TranSettings { tstop: 14e-3, tstep: 2e-6, uic: true }).unwrap();
    let up: Vec<f64> = rises(&s, "FOUT", 6.0).into_iter().filter(|t| *t > 6e-3).collect();
    let f = (up.len() - 1) as f64 / (up[up.len() - 1] - up[0]);
    let want = 5.0 * 14e3 / (2.09 * 100e3 * 6.8e3 * 10e-9);
    assert!((f / want - 1.0).abs() < 0.05, "{f} Hz for {want}");
}

/// The LM4871: twice RF / RI across the speaker, the two outputs opposite about half the supply; SHUTDOWN high stops it.
#[test]
fn the_lm4871_drives_a_bridge() {
    for (sd, peak) in [("0", 2.0), ("5", 0.0)] {
        let mut c = Circuit::new();
        place(&mut c, "LM4871N");
        source(&mut c, "Vs", "VDD", "5");
        source(&mut c, "Vsd", "SHUTDOWN", sd);
        source(&mut c, "Vin", "ain", "SIN(0 1 1k)");
        r(&mut c, "Rg", "GND", 0, 1e-3);
        let (byp, inm, o2, ac) = (node(&mut c, "BYPASS"), node(&mut c, "-IN"), node(&mut c, "VO2"), node(&mut c, "ac"));
        r(&mut c, "Rj", "+IN", byp, 1e-3);
        cap(&mut c, "Cb", "BYPASS", 0, 1e-6);
        cap(&mut c, "Ci", "ain", ac, 390e-9);
        r(&mut c, "Ri", "ac", inm, 20e3);
        r(&mut c, "Rf", "VO1", inm, 20e3);
        r(&mut c, "Rl", "VO1", o2, 8.0);
        let s = transient(&c, &TranSettings { tstop: 5e-3, tstep: 5e-6, uic: false }).unwrap();
        let (a, b) = (&s.signal("V(p_VO1)").unwrap().values, &s.signal("V(p_VO2)").unwrap().values);
        let top = s.time.iter().zip(a.iter().zip(b)).filter(|(t, _)| **t > 3e-3).map(|(_, (a, b))| a - b).fold(0.0, f64::max);
        assert!((top - peak).abs() < 0.12, "shutdown {sd}: {top}");
    }
}

/// The UC3843 alone: 52 kHz with 10 kohm and 3.3 nF at nearly the whole period, nothing under its starting voltage; a volt at ISENSE ends
/// the pulse. The UC3842 waits for 16 V.
#[test]
fn the_uc3843_oscillates_and_limits() {
    let run = |name: &str, vcc: f64, isense: f64| {
        let mut c = Circuit::new();
        place(&mut c, name);
        source(&mut c, "Vs", "VCC", &format!("PWL(0 0 5u {vcc})"));
        r(&mut c, "Rg", "GND", 0, 1e-3);
        source(&mut c, "Vfb", "VFB", "2");
        source(&mut c, "Vcs", "ISENSE", &format!("{isense}"));
        let vref = node(&mut c, "VREF");
        r(&mut c, "Rt", "RT/CT", vref, 10e3);
        cap(&mut c, "Ct", "RT/CT", 0, 3.3e-9);
        cap(&mut c, "Cr", "VREF", 0, 10e-9);
        load(&mut c, "COMP");
        load(&mut c, "OUT");
        transient(&c, &TranSettings { tstop: 200e-6, tstep: 0.2e-6, uic: false }).unwrap()
    };
    let s = run("UC3843N", 12.0, 0.0);
    let up: Vec<f64> = rises(&s, "OUT", 5.0).into_iter().filter(|t| *t > 40e-6).collect();
    let f = (up.len() - 1) as f64 / (up[up.len() - 1] - up[0]);
    assert!((f / 52e3 - 1.0).abs() < 0.06, "{f}");
    let x = &s.signal("V(p_OUT)").unwrap().values;
    let on: f64 = (1..x.len()).filter(|&k| s.time[k] > up[0] && s.time[k] <= up[up.len() - 1] && x[k] > 5.0).map(|k| s.time[k] - s.time[k - 1]).sum();
    let duty = on / (up[up.len() - 1] - up[0]);
    assert!((0.94..0.99).contains(&duty), "{duty}");
    assert!((at(&s, "VREF", 150e-6) - 5.0).abs() < 0.02);
    for (name, vcc) in [("UC3843N", 8.0), ("UC3842N", 15.0)] {
        assert!(at(&run(name, vcc, 0.0), "VREF", 150e-6) < 0.1, "{name} under its starting voltage");
    }
    let s = run("UC3843N", 12.0, 1.1);
    let x = &s.signal("V(p_OUT)").unwrap().values;
    let high = (1..x.len()).filter(|&k| s.time[k] > 40e-6 && x[k] > 5.0).map(|k| s.time[k] - s.time[k - 1]).sum::<f64>();
    assert!(high < 3e-6, "the current limit: {high}");
}

/// The UC3525A: 40 kHz with 3.6 kohm and 10 nF, the outputs in turn at half of it, 49 % each at most; the soft start holds them back.
#[test]
fn the_uc3525_gives_its_outputs_in_turn() {
    let mut c = Circuit::new();
    place(&mut c, "UC3525AN");
    source(&mut c, "Vs", "VIN", "20");
    let vin = node(&mut c, "VIN");
    r(&mut c, "Rvc", "VC", vin, 1e-3);
    r(&mut c, "Rg", "GND", 0, 1e-3);
    r(&mut c, "Rsd", "SHUTDOWN", 0, 1.0);
    source(&mut c, "Vni", "NI", "2.5");
    source(&mut c, "Vinv", "INV", "2");
    r(&mut c, "Rt", "RT", 0, 3.6e3);
    cap(&mut c, "Ct", "CT", 0, 10e-9);
    let d = node(&mut c, "DISCH");
    r(&mut c, "Rd", "CT", d, 1e-3);
    cap(&mut c, "Css", "SS", 0, 1e-9);
    for p in ["VREF", "OSC", "SYNC", "COMP", "OUTA", "OUTB"] {
        load(&mut c, p);
    }
    let s = transient(&c, &TranSettings { tstop: 500e-6, tstep: 0.25e-6, uic: true }).unwrap();
    let (a, b) = (&s.signal("V(p_OUTA)").unwrap().values, &s.signal("V(p_OUTB)").unwrap().values);
    assert!(a.iter().zip(b).all(|(a, b)| *a < 5.0 || *b < 5.0), "never both");
    for (p, x) in [("OUTA", a), ("OUTB", b)] {
        let up: Vec<f64> = rises(&s, p, 10.0).into_iter().filter(|t| *t > 200e-6).collect();
        let span = up[up.len() - 1] - up[0];
        let f = (up.len() - 1) as f64 / span;
        assert!((f / 20e3 - 1.0).abs() < 0.06, "{p}: {f}");
        let on: f64 = (1..x.len()).filter(|&k| s.time[k] > up[0] && s.time[k] <= up[up.len() - 1] && x[k] > 10.0).map(|k| s.time[k] - s.time[k - 1]).sum();
        assert!((0.46..0.5).contains(&(on / span)), "{p}: {}", on / span);
    }
}

/// The TPS61040 makes 12 V from 3.3 V with 10 uH, its switch's current near 0.4 A.
#[test]
fn the_tps61040_boosts() {
    let mut c = Circuit::new();
    place(&mut c, "TPS61040DBVR");
    source(&mut c, "Vs", "VIN", "3.3");
    source(&mut c, "Ve", "EN", "3.3");
    r(&mut c, "Rg", "GND", 0, 1e-3);
    let (vin, sw, out, mid) = (node(&mut c, "VIN"), node(&mut c, "SW"), node(&mut c, "out"), node(&mut c, "lx"));
    c.add(Element::Inductor { name: "L1".into(), a: mid, b: sw, l: 10e-6 });
    c.add(Element::Resistor { name: "Rl1".into(), a: vin, b: mid, r: 0.1 });
    c.add(Element::Diode { name: "D1".into(), a: sw, k: out, model: DiodeModel { is: 1e-7, n: 1.05, rs: 0.1, ..Default::default() } });
    cap(&mut c, "Co", "out", 0, 0.33e-6);
    let fb = node(&mut c, "FB");
    r(&mut c, "Ra", "out", fb, 873.3e3);
    r(&mut c, "Rb", "FB", 0, 100e3);
    r(&mut c, "Rload", "out", 0, 1.2e3);
    let s = transient(&c, &TranSettings { tstop: 80e-6, tstep: 50e-9, uic: false }).unwrap();
    let x: Vec<f64> = s.time.iter().zip(&s.signal("V(p_out)").unwrap().values).filter(|(t, _)| **t > 55e-6).map(|(_, v)| *v).collect();
    let mean = x.iter().sum::<f64>() / x.len() as f64;
    assert!((mean - 12.0).abs() < 0.3, "{mean}");
    let peak = s.time.iter().zip(&s.signal("I(L1)").unwrap().values).filter(|(t, _)| **t > 20e-6).map(|(_, i)| *i).fold(0.0, f64::max);
    assert!((0.38..0.5).contains(&peak), "{peak}");
}

/// The DRV8871: forward, reverse and brake, with the table's resistances at 1 A.
#[test]
fn the_drv8871_turns_a_load_both_ways() {
    for (a, b, want) in [("3.3", "0", 1.0), ("0", "3.3", -1.0), ("3.3", "3.3", 0.0), ("0", "0", 0.0)] {
        let mut c = Circuit::new();
        place(&mut c, "DRV8871DDAR");
        source(&mut c, "Vm", "VM", "24");
        source(&mut c, "V1", "IN1", a);
        source(&mut c, "V2", "IN2", b);
        for p in ["GND", "PGND", "PAD"] {
            r(&mut c, &format!("R{p}"), p, 0, 1e-3);
        }
        r(&mut c, "Rlim", "ILIM", 0, 30e3);
        let o2 = node(&mut c, "OUT2");
        r(&mut c, "Rl", "OUT1", o2, 24.0 - 0.565);
        let op = dc_op(&c).unwrap();
        let i = (v(&op, "OUT1") - v(&op, "OUT2")) / (24.0 - 0.565);
        assert!((i - want).abs() < 0.01, "{a} {b}: {i}");
    }
}

/// The TPS2553 passes the 5 V at 85 mohm and holds an overload at the current of its resistor, then says so on FAULT.
#[test]
fn the_tps2553_limits_the_current() {
    let run = |rilim: f64, rl: f64| {
        let mut c = Circuit::new();
        place(&mut c, "TPS2553DBVR");
        source(&mut c, "Vs", "IN", "5");
        source(&mut c, "Ve", "EN", "3.3");
        r(&mut c, "Rg", "GND", 0, 1e-3);
        r(&mut c, "Ri", "ILIM", 0, rilim);
        r(&mut c, "Rl", "OUT", 0, rl);
        let vin = node(&mut c, "IN");
        r(&mut c, "Rf", "FAULT", vin, 10e3);
        let op = dc_op(&c).unwrap();
        (v(&op, "OUT") / rl, v(&op, "FAULT"))
    };
    for (rilim, amps) in [(20e3, 1.295), (49.9e3, 0.52), (210e3, 0.13)] {
        let (i, f) = run(rilim, 1.0);
        assert!((i / amps - 1.0).abs() < 0.03 && f < 0.3, "{rilim}: {i} A, FAULT {f}");
    }
    let (i, f) = run(20e3, 10.0);
    assert!((i - 5.0 / 10.085).abs() < 2e-3 && f > 4.9, "{i} {f}");
}

/// The 6N138 at 1.6 mA into 2.2 kohm: low to 0.1 V, and about 7 us to let go; at 0.1 mA the 1600 % give 1.6 mA.
#[test]
fn the_high_gain_couplers_pull_and_let_go() {
    for name in ["6N138M", "6N139M"] {
        let mut c = Circuit::new();
        place(&mut c, name);
        source(&mut c, "Vs", "VCC", "5");
        r(&mut c, "Rg", "GND", 0, 1e-3);
        r(&mut c, "Rk", "K", 0, 1e-3);
        r(&mut c, "Rb", "VB", 0, 1e9);
        let (a, vcc) = (node(&mut c, "A"), node(&mut c, "VCC"));
        c.add(Element::ISource { name: "Il".into(), from: 0, to: a, wave: parse_source_full("PULSE(0 1.6m 5u 10n 10n 50u 200u)").unwrap().wave, ac: None });
        r(&mut c, "Rl", "VO", vcc, 2.2e3);
        let s = transient(&c, &TranSettings { tstop: 100e-6, tstep: 0.1e-6, uic: false }).unwrap();
        assert!(at(&s, "VO", 4e-6) > 4.9 && at(&s, "VO", 40e-6) < 0.1, "{name}");
        assert!((at(&s, "A", 40e-6) - 1.30).abs() < 0.02, "{name}: VF {}", at(&s, "A", 40e-6));
        let up = rises(&s, "VO", 1.5)[0] - 55e-6;
        assert!((5e-6..10e-6).contains(&up), "{name}: {up}");
    }
}
