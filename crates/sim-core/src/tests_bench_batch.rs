//! The bench ICs and the transistors of 2027-01-02 whose models are written by hand: the instrumentation amplifier, the charge pumps, the
//! supervisors, the USB switch, the gate driver, the tone decoder, the half-duty PWM controllers and the JFET switches, against the
//! numbers of their data sheets.

use crate::tests_logic_ics::{at, node, place, source};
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

fn run(c: &Circuit, tstop: f64, tstep: f64) -> TranResult {
    transient(c, &TranSettings { tstop, tstep, uic: false }).unwrap()
}

/// The mean of a pin's voltage over the last `part` of the run.
fn mean(s: &TranResult, pin: &str, part: f64) -> f64 {
    let x = &s.signal(&format!("V(p_{pin})")).unwrap().values;
    let from = s.time.last().unwrap() * (1.0 - part);
    let (mut a, mut w) = (0.0, 0.0);
    for k in 1..x.len() {
        if s.time[k] > from {
            let dt = s.time[k] - s.time[k - 1];
            a += 0.5 * (x[k] + x[k - 1]) * dt;
            w += dt;
        }
    }
    a / w
}

fn rises(s: &TranResult, pin: &str, level: f64) -> Vec<f64> {
    let x = &s.signal(&format!("V(p_{pin})")).unwrap().values;
    (1..x.len()).filter(|&k| x[k - 1] < level && x[k] >= level).map(|k| s.time[k]).collect()
}

/// 5 + 80 k / RG, the offset of 150 uV at the input, and the reference pin moves the output one for one.
#[test]
fn the_ina126_multiplies_by_its_resistor() {
    for (rg, vin, vref, want) in [(None, 0.1, 0.0, 0.50075), (Some(16e3), 0.1, 0.0, 1.0008), (Some(842.1), 0.01, 2.5, 2.5 + 100.0 * 0.01 + 0.00075), (Some(842.1), -0.01, 0.0, -1.0)] {
        let mut c = Circuit::new();
        place(&mut c, "INA126PA");
        for (n, p, x) in [("Vp", "V+", 15.0), ("Vn", "V-", -15.0), ("Vi", "IN+", 1.0 + vin), ("Vj", "IN-", 1.0), ("Vr", "REF", vref)] {
            source(&mut c, n, p, &format!("{x}"));
        }
        let b = node(&mut c, "RG2");
        r(&mut c, "RG", "RG1", b, rg.unwrap_or(1e12));
        r(&mut c, "RL", "OUT", 0, 25e3);
        let got = v(&dc_op(&c).unwrap(), "OUT");
        assert!((got - want).abs() < 0.004, "RG {rg:?}: {got} for {want}");
    }
}

/// -V at the output, less what the output resistance takes: 3.5 to 7 ohm for the LM2662, 0.35 V and 1.1 V for the LT1054.
#[test]
fn the_charge_pumps_turn_the_supply_over() {
    let pump = |name: &str, vp: &str, out: &str, vin: f64, load: f64| -> f64 {
        let mut c = Circuit::new();
        place(&mut c, name);
        source(&mut c, "Vin", vp, &format!("{vin}"));
        r(&mut c, "Rg", "GND", 0, 1e-3);
        let m = node(&mut c, "CAP-");
        cap(&mut c, "C1", "CAP+", m, 47e-6);
        cap(&mut c, "C2", out, 0, 47e-6);
        r(&mut c, "RL", out, 0, load);
        mean(&run(&c, 3e-3, 2e-6), out, 0.1)
    };
    let open = pump("LM2662MX", "V+", "OUT", 5.0, 1e4);
    assert!((open + 5.0).abs() < 0.06, "{open}");
    let loaded = pump("LM2662MX", "V+", "OUT", 5.0, 43.0);
    let rout = (5.0 + loaded) / (-loaded / 43.0);
    assert!((3.5..7.0).contains(&rout), "LM2662 output resistance {rout}");
    for (rl, lo, hi) in [(109.0, 0.9, 1.4)] {
        let out = pump("LT1054CP", "VCC", "VOUT", 12.0, rl);
        assert!((lo..hi).contains(&(12.0 + out)), "LT1054 into {rl}: {out}");
    }
}

/// 20 k and 102.5 k hold the LT1054 at -5 V on 7 V of supply; the FB/SHDN pin at GND stops it.
#[test]
fn the_lt1054_regulates() {
    for (vin, stop, lo, hi) in [(7.0, false, -5.25, -4.75), (12.0, true, -0.1, 0.1)] {
        let mut c = Circuit::new();
        place(&mut c, "LT1054CP");
        source(&mut c, "Vin", "VCC", &format!("{vin}"));
        r(&mut c, "Rg", "GND", 0, 1e-3);
        let (m, fb) = (node(&mut c, "CAP-"), node(&mut c, "FB/SHDN"));
        cap(&mut c, "C1", "CAP+", m, 10e-6);
        cap(&mut c, "C2", "VOUT", 0, 33e-6);
        r(&mut c, "R1", "VREF", fb, 20e3);
        r(&mut c, "R2", "VOUT", fb, 102.5e3);
        cap(&mut c, "C3", "VOUT", fb, 2e-9);
        r(&mut c, "RL", "VOUT", 0, 200.0);
        if stop {
            r(&mut c, "Rs", "FB/SHDN", 0, 1.0);
        }
        let out = mean(&run(&c, if stop { 2e-3 } else { 6e-3 }, 2e-6), "VOUT", 0.2);
        assert!((lo..hi).contains(&out), "{vin} V, stopped {stop}: {out}");
    }
}

/// The TL7705A lets go 13 k x CT after the supply comes back over its threshold, and takes hold under 4.55 V.
#[test]
fn the_tl7705a_watches_its_supply() {
    let mut c = Circuit::new();
    place(&mut c, "TL7705ACP");
    source(&mut c, "Vcc", "VCC", "PWL(0 5 1m 5 1.1m 4.5 1.5m 4.5 1.6m 5 8m 5 8.1m 4.58 9m 4.58)");
    r(&mut c, "Rg", "GND", 0, 1e-3);
    let vcc = node(&mut c, "VCC");
    r(&mut c, "Rs", "SENSE", vcc, 1.0);
    r(&mut c, "Rr", "RESIN", vcc, 1e3);
    r(&mut c, "Ru", "RESETB", vcc, 10e3);
    r(&mut c, "Rd", "RESET", 0, 10e3);
    cap(&mut c, "Ct", "CT", 0, 100e-9);
    cap(&mut c, "Cr", "REF", 0, 100e-9);
    let s = run(&c, 9e-3, 2e-6);
    assert!(at(&s, "RESETB", 0.9e-3) > 4.5 && at(&s, "RESET", 0.9e-3) < 0.1, "at rest");
    assert!(at(&s, "RESETB", 1.4e-3) < 0.2 && at(&s, "RESET", 1.4e-3) > 3.0, "4.5 V is too low");
    let back = rises(&s, "RESETB", 2.5).into_iter().find(|t| *t > 1.5e-3).unwrap();
    assert!((back - 1.592e-3 - 1.3e-3).abs() < 0.1e-3, "after 1.3 ms: {back}");
    assert!(at(&s, "RESETB", 8.9e-3) > 4.0, "4.58 V is still enough");
}

/// 70 mohm at 0.5 A, 1 A into a short, OC low after 8 ms of it; the TPS2041B is on with EN low.
#[test]
fn the_usb_switches_limit_and_tell() {
    for (name, on, rl, want) in [("TPS2051BDR", 5.0, 10.0, 4.965), ("TPS2051BDR", 0.0, 10.0, 0.0), ("TPS2041BDR", 0.0, 10.0, 4.965), ("TPS2051BDR", 5.0, 1.0, 1.0)] {
        let mut c = Circuit::new();
        place(&mut c, name);
        source(&mut c, "Vin", "IN", "5");
        source(&mut c, "Ven", "EN", &format!("{on}"));
        r(&mut c, "Rg", "GND", 0, 1e-3);
        let vin = node(&mut c, "IN");
        r(&mut c, "Roc", "OC", vin, 10e3);
        r(&mut c, "RL", "OUT", 0, rl);
        let op = dc_op(&c).unwrap();
        assert!((v(&op, "OUT") - want).abs() < 0.03, "{name} {on} {rl}: {}", v(&op, "OUT"));
        assert_eq!(v(&op, "OC") < 1.0, rl < 2.0, "{name} {rl}");
    }
}

/// 3.3 V in, 12 V out into 1.8 nF in a few nanoseconds after 17 ns; ENA low keeps it down.
#[test]
fn the_ucc27524_drives_a_gate() {
    for en in [true, false] {
        let mut c = Circuit::new();
        place(&mut c, "UCC27524DR");
        source(&mut c, "Vdd", "VDD", "12");
        source(&mut c, "Vi", "INA", "PWL(0 0 100n 0 101n 3.3 300n 3.3 301n 0)");
        source(&mut c, "Vj", "INB", "0");
        r(&mut c, "Rg", "GND", 0, 1e-3);
        if !en {
            r(&mut c, "Re", "ENA", 0, 100.0);
        }
        cap(&mut c, "CL", "OUTA", 0, 1.8e-9);
        r(&mut c, "RL", "OUTB", 0, 1e4);
        let s = run(&c, 400e-9, 0.2e-9);
        if !en {
            assert!(at(&s, "OUTA", 250e-9) < 0.1);
            continue;
        }
        let t = |l: f64| rises(&s, "OUTA", l)[0];
        assert!((t(1.2) - 100.6e-9 - 17e-9).abs() < 4e-9, "delay {}", t(1.2) - 100.6e-9);
        assert!((1e-9..8e-9).contains(&(t(9.6) - t(2.4))), "rise {}", t(9.6) - t(2.4));
        assert!(at(&s, "OUTA", 280e-9) > 11.8 && at(&s, "OUTA", 380e-9) < 0.1);
    }
}

/// The LM567 set to 10 kHz: its output is low for a tone there, and high without one or for a tone 30 % off.
#[test]
fn the_lm567_hears_its_own_tone() {
    for (f, amp, low) in [(10e3, 0.14, true), (10.4e3, 0.28, true), (13e3, 0.28, false), (10e3, 0.0, false)] {
        let mut c = Circuit::new();
        place(&mut c, "LM567CN");
        source(&mut c, "Vcc", "V+", "5");
        r(&mut c, "Rg", "GND", 0, 1e-3);
        let ct = node(&mut c, "CT");
        r(&mut c, "R1", "RT", ct, 9.09e3);
        cap(&mut c, "C1", "CT", 0, 10e-9);
        cap(&mut c, "C2", "LF", 0, 47e-9);
        cap(&mut c, "C3", "OF", 0, 150e-9);
        let vcc = node(&mut c, "V+");
        r(&mut c, "RL", "OUT", vcc, 10e3);
        source(&mut c, "Vs", "IN", &format!("SIN(0 {amp} {f})"));
        let s = run(&c, 15e-3, 1e-6);
        let out = mean(&s, "OUT", 0.2);
        assert_eq!(out < 1.0, low, "{f} Hz, {amp} V: {out}");
        if amp == 0.0 {
            let t: Vec<f64> = rises(&s, "CT", 2.5).into_iter().filter(|t| *t > 5e-3).collect();
            let free = (t.len() - 1) as f64 / (t.last().unwrap() - t[0]);
            assert!((free / 10e3 - 1.0).abs() < 0.03, "free-running at {free}");
        }
    }
}

/// Every second pulse: the UC3845 switches at half the oscillator's 52 kHz, on for at most half of the time; the
/// UC3844 needs 16 V to start. (The UC3842 at 24 V found no solution while its output stage was limited with no slope left.)
#[test]
fn the_uc3845_leaves_out_every_second_pulse() {
    for (name, vcc, want) in [("UC3845N", 12.0, 26e3), ("UC3844N", 12.0, 0.0), ("UC3844N", 18.0, 26e3), ("UC3842N", 24.0, 52e3)] {
        let mut c = Circuit::new();
        place(&mut c, name);
        source(&mut c, "Vcc", "VCC", &format!("PWL(0 0 5u {vcc})"));
        r(&mut c, "Rg", "GND", 0, 1e-3);
        cap(&mut c, "Cr", "VREF", 0, 10e-9);
        let rt = node(&mut c, "RT/CT");
        r(&mut c, "RT", "VREF", rt, 10e3);
        cap(&mut c, "CT", "RT/CT", 0, 3.3e-9);
        r(&mut c, "Rfb", "VFB", 0, 1e3);
        r(&mut c, "Rcs", "ISENSE", 0, 1e3);
        r(&mut c, "RL", "OUT", 0, 100e3);
        let s = run(&c, 400e-6, 0.1e-6);
        let up = rises(&s, "OUT", 5.0);
        if want == 0.0 {
            assert!(up.is_empty(), "{name} at {vcc} V");
            continue;
        }
        let f = (up.len() - 1) as f64 / (up.last().unwrap() - up[0]);
        assert!((f / want - 1.0).abs() < 0.06, "{name}: {f}");
        let duty = mean(&s, "OUT", 0.5) / (vcc - 1.4);
        assert!((duty - if want > 40e3 { 0.97 } else { 0.485 }).abs() < 0.03, "{name}: {duty}");
    }
}

/// On with the gate at the source (20 and 35 ohm), off 10 V under it.
#[test]
fn the_jfet_switches_open_and_close() {
    for (name, ron) in [("J111", 20.0), ("J112", 35.0)] {
        for on in [true, false] {
            let mut c = Circuit::new();
            place(&mut c, name);
            source(&mut c, "Vg", "G", if on { "0" } else { "-10" });
            source(&mut c, "Vd", "D", "0.1");
            r(&mut c, "Rs", "S", 0, 1e-3);
            let op = dc_op(&c).unwrap();
            let i = v(&op, "S") / 1e-3;
            if on {
                assert!((0.1 / i / ron - 1.0).abs() < 0.1, "{name}: {} ohm", 0.1 / i);
            } else {
                assert!(i.abs() < 1e-9, "{name}: {i}");
            }
        }
    }
}
