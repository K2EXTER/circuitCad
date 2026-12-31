//! Behavioural models of the well-known bench ICs (2026-12-31): the level meter, the power shift register, the timers in one package, the
//! RS-232 driver, the logic couplers and the sensors, against the numbers of their data sheets.

use crate::tests_logic_ics::{at, load, node, place, source};
use crate::*;

fn r(c: &mut Circuit, name: &str, a: &str, b: usize, ohm: f64) {
    let a = node(c, a);
    c.add(Element::Resistor { name: name.into(), a, b, r: ohm });
}

fn v(op: &DcResult, pin: &str) -> f64 {
    op.voltage(&format!("p_{pin}")).unwrap()
}

/// The LM335 at 1 mA: 2.98 V at 25 C, 10 mV per degree. The MCP9700: 0.75 V at 25 C, 0.3 V at -20.
#[test]
fn the_new_temperature_sensors_follow_the_temperature() {
    for (t, want) in [(25.0, 2.9815), (0.0, 2.7315), (100.0, 3.7315)] {
        let mut c = Circuit::new();
        place(&mut c, "LM335Z");
        source(&mut c, "Vs", "supply", "10");
        let top = node(&mut c, "supply");
        r(&mut c, "R1", "+", top, (10.0 - want) / 1e-3);
        r(&mut c, "Rg", "-", 0, 1e-3);
        let got = v(&dc_op(&c.at_temperature(t)).unwrap(), "+");
        assert!((got - want).abs() < 2e-3, "{t} C: {got}");
    }
    for (name, t, want) in [("MCP9700-E/TO", 25.0, 0.75), ("MCP9700T-E/TT", -20.0, 0.3)] {
        let mut c = Circuit::new();
        place(&mut c, name);
        source(&mut c, "Vs", "VDD", "3.3");
        r(&mut c, "Rg", "GND", 0, 1e-3);
        r(&mut c, "Rl", "VOUT", 0, 1e6);
        let got = v(&dc_op(&c.at_temperature(t)).unwrap(), "VOUT");
        assert!((got - want).abs() < 1e-3, "{name}: {got}");
    }
}

/// The LM3914 with its own reference as the full scale: as many LEDs as tenths of 1.28 V, one of them in dot mode, about 11 mA in each.
#[test]
fn the_lm3914_lights_a_bar_or_a_dot() {
    let lit = |vin: f64, bar: bool| -> Vec<f64> {
        let mut c = Circuit::new();
        place(&mut c, "LM3914N-1");
        source(&mut c, "Vs", "V+", "5");
        source(&mut c, "Vin", "SIG", &format!("{vin}"));
        for p in ["V-", "RLO", "REFADJ"] {
            r(&mut c, &format!("Rg{p}"), p, 0, 1e-3);
        }
        r(&mut c, "Rref", "REFOUT", 0, 1.2e3);
        let (rhi, vp) = (node(&mut c, "RHI"), node(&mut c, "V+"));
        r(&mut c, "Rhi", "REFOUT", rhi, 1e-3);
        if bar {
            r(&mut c, "Rm", "MODE", vp, 1e-3);
        }
        for k in 1..=10 {
            r(&mut c, &format!("Rl{k}"), &format!("LED{k}"), vp, 100.0);
        }
        let op = dc_op(&c).unwrap();
        (1..=10).map(|k| (5.0 - v(&op, &format!("LED{k}"))) / 100.0).collect()
    };
    for n in 0..=10usize {
        let vin = 0.128 * (n as f64 + 0.5);
        for bar in [true, false] {
            let i = lit(vin, bar);
            for (k, a) in i.iter().enumerate() {
                let on = if bar { k < n } else { k + 1 == n };
                assert!(if on { (0.0105..0.0125).contains(a) } else { *a < 1e-5 }, "{vin} V bar {bar}: {i:?}");
            }
        }
    }
}

/// The TPIC6B595: the word shifted in pulls its outputs low after RCK, at 0.42 V for 100 mA from 12 V; G high lets go of all of them.
#[test]
fn the_tpic6b595_sinks_the_bits_it_was_given() {
    let mut c = Circuit::new();
    place(&mut c, "TPIC6B595N");
    source(&mut c, "Vs", "VCC", "5");
    r(&mut c, "Rg", "GND", 0, 1e-3);
    source(&mut c, "Vl", "load", "12");
    // 0b10110010, the highest bit first, so that bit k ends on DRAINk
    let word = 0b1011_0010u8;
    let mut d = "PWL(0 0".to_string();
    for k in 0..8 {
        let (t, x) = (0.2 + k as f64, f64::from(word >> (7 - k) & 1) * 5.0);
        d += &format!(" {}u {x} {}u {x}", t + 0.01, t + 1.0);
    }
    source(&mut c, "Vd", "SERIN", &(d + ")"));
    source(&mut c, "Vck", "SRCK", "PWL(0 0 0.69u 0 0.7u 5 1.19u 5 1.2u 0 1.69u 0 1.7u 5 2.19u 5 2.2u 0 2.69u 0 2.7u 5 3.19u 5 3.2u 0 3.69u 0 3.7u 5 4.19u 5 4.2u 0 4.69u 0 4.7u 5 5.19u 5 5.2u 0 5.69u 0 5.7u 5 6.19u 5 6.2u 0 6.69u 0 6.7u 5 7.19u 5 7.2u 0 7.69u 0 7.7u 5 8.19u 5 8.2u 0)");
    source(&mut c, "Vrck", "RCK", "PWL(0 0 9u 0 9.01u 5)");
    source(&mut c, "Vclr", "SRCLR", "5");
    source(&mut c, "Vg", "G", "PWL(0 0 11u 0 11.01u 5)");
    let top = node(&mut c, "load");
    for k in 0..8 {
        r(&mut c, &format!("R{k}"), &format!("DRAIN{k}"), top, 116.0);
    }
    load(&mut c, "SEROUT");
    let s = transient(&c, &TranSettings { tstop: 13e-6, tstep: 20e-9, uic: false }).unwrap();
    for k in 0..8 {
        let on = word >> k & 1 == 1;
        let (before, during, after) = (at(&s, &format!("DRAIN{k}"), 8.9e-6), at(&s, &format!("DRAIN{k}"), 10.5e-6), at(&s, &format!("DRAIN{k}"), 12.9e-6));
        assert!(before > 11.9 && after > 11.9, "DRAIN{k}: {before} {after}");
        assert!(if on { (during - 0.42).abs() < 0.03 } else { during > 11.9 }, "DRAIN{k}: {during}");
    }
}

/// The two halves of the NE556 oscillate each on its own: 1.44 / ((RA + 2 RB) C).
#[test]
fn the_ne556_runs_two_timers() {
    let mut c = Circuit::new();
    place(&mut c, "NE556N");
    source(&mut c, "Vs", "VCC", "9");
    r(&mut c, "Rg", "GND", 0, 1e-3);
    let vcc = node(&mut c, "VCC");
    let half = [("1", 10e-9), ("2", 22e-9)];
    for (u, cap) in half {
        let (trig, thres) = (node(&mut c, &format!("{u}TRIG")), node(&mut c, &format!("{u}THRES")));
        r(&mut c, &format!("Ra{u}"), &format!("{u}DISCH"), vcc, 10e3);
        r(&mut c, &format!("Rb{u}"), &format!("{u}DISCH"), trig, 47e3);
        c.add(Element::Resistor { name: format!("Rt{u}"), a: trig, b: thres, r: 1e-3 });
        c.add(Element::Capacitor { name: format!("C{u}"), a: trig, b: 0, c: cap });
        r(&mut c, &format!("Rr{u}"), &format!("{u}RESET"), vcc, 1e-3);
        load(&mut c, &format!("{u}OUT"));
    }
    let s = transient(&c, &TranSettings { tstop: 8e-3, tstep: 5e-6, uic: true }).unwrap();
    for (u, cap) in half {
        let x = &s.signal(&format!("V(p_{u}OUT)")).unwrap().values;
        let up: Vec<f64> = (1..x.len()).filter(|&k| x[k - 1] < 4.0 && x[k] >= 4.0).map(|k| s.time[k]).collect();
        let period = (up[up.len() - 1] - up[1]) / (up.len() - 2) as f64;
        assert!((period / (0.693 * 104e3 * cap) - 1.0).abs() < 0.05, "timer {u}: {period}");
    }
}

/// The MAX232 on 5 V: 7 V either way into 3 kohm, the wrong way round, and the receiver's logic levels.
#[test]
fn the_max232_drives_seven_volts() {
    for (din, rin) in [(0.0, 7.0), (5.0, -7.0)] {
        let mut c = Circuit::new();
        place(&mut c, "MAX232N");
        source(&mut c, "Vs", "VCC", "5");
        r(&mut c, "Rg", "GND", 0, 1e-3);
        for i in 1..=2 {
            source(&mut c, &format!("Vd{i}"), &format!("DIN{i}"), &format!("{din}"));
            source(&mut c, &format!("Vr{i}"), &format!("RIN{i}"), &format!("{rin}"));
            r(&mut c, &format!("Rl{i}"), &format!("DOUT{i}"), 0, 3e3);
            load(&mut c, &format!("ROUT{i}"));
        }
        let op = dc_op(&c).unwrap();
        for i in 1..=2 {
            assert!((v(&op, &format!("DOUT{i}")) - if din > 1.0 { -7.0 } else { 7.0 }).abs() < 0.1);
            assert!((v(&op, &format!("ROUT{i}")) - if rin > 0.0 { 0.0 } else { 5.0 }).abs() < 0.1);
        }
    }
}

/// The logic couplers: the LED's current pulls the output low past the table's threshold, with the table's delays; the 6N137's enable.
#[test]
fn the_logic_couplers_switch_at_their_led_current() {
    let out = |name: &str, i: f64, ve: Option<f64>, rl: f64| -> (f64, f64) {
        let mut c = Circuit::new();
        place(&mut c, name);
        source(&mut c, "Vs", "VCC", "5");
        r(&mut c, "Rg", "GND", 0, 1e-3);
        r(&mut c, "Rk", "K", 0, 1e-3);
        let a = node(&mut c, "A");
        c.add(Element::ISource { name: "Il".into(), from: 0, to: a, wave: Waveform::Dc(i), ac: None });
        if let Some(x) = ve {
            source(&mut c, "Ve", "VE", &format!("{x}"));
        }
        let vcc = node(&mut c, "VCC");
        r(&mut c, "Rl", "VO", vcc, rl);
        let op = dc_op(&c).unwrap();
        (v(&op, "VO"), v(&op, "A"))
    };
    let (low, vf) = out("6N137M", 0.01, None, 350.0);
    assert!((0.3..0.5).contains(&low) && (vf - 1.45).abs() < 0.02, "{low} {vf}");
    assert!(out("6N137M", 0.002, None, 350.0).0 > 4.9);
    assert!(out("6N137M", 0.01, Some(0.4), 350.0).0 > 4.9, "the enable low");
    let (low, vf) = out("H11L1M", 0.01, None, 270.0);
    assert!((0.15..0.25).contains(&low) && (vf - 1.2).abs() < 0.02, "{low} {vf}");
    assert!((out("H11L1M", 0.0003, None, 270.0).1 - 1.0).abs() < 0.02);
    // a slow ramp of the LED's current up and down: on at 1 mA, off at 0.75 mA
    let mut c = Circuit::new();
    place(&mut c, "H11L1M");
    source(&mut c, "Vs", "VCC", "5");
    r(&mut c, "Rg", "GND", 0, 1e-3);
    r(&mut c, "Rk", "K", 0, 1e-3);
    let a = node(&mut c, "A");
    c.add(Element::ISource { name: "Il".into(), from: 0, to: a, wave: parse_source_full("PWL(0 0 10m 2m 20m 0)").unwrap().wave, ac: None });
    let vcc = node(&mut c, "VCC");
    r(&mut c, "Rl", "VO", vcc, 1e3);
    let s = transient(&c, &TranSettings { tstop: 20e-3, tstep: 20e-6, uic: false }).unwrap();
    let x = &s.signal("V(p_VO)").unwrap().values;
    let (fall, rise) = ((1..x.len()).find(|&k| x[k - 1] > 2.5 && x[k] <= 2.5).unwrap(), (1..x.len()).find(|&k| x[k - 1] < 2.5 && x[k] >= 2.5).unwrap());
    assert!((s.time[fall] - 5e-3).abs() < 0.1e-3 && (s.time[rise] - 16.25e-3).abs() < 0.1e-3, "{} {}", s.time[fall], s.time[rise]);
}
