//! The bundled interface chips (RS-485, CAN, RS-232) and analog multiplexers in the simulator against their data sheets' tables: the
//! levels into the tables' loads, the receivers' thresholds, the enables and the supply currents. Pins are wired by name.

use crate::circuit::Element;
use crate::waveform::Waveform;
use crate::*;
use part_lib::PartDef;

fn part(file: &str) -> PartDef {
    let text = part_lib::EXAMPLES.iter().find(|(n, _)| *n == file).unwrap_or_else(|| panic!("no {file}")).1;
    serde_json::from_str(text).unwrap()
}

/// `p` alone, its pins on nets of their names, with voltages and resistors: the operating point.
fn op(p: &PartDef, volts: &[(&str, f64)], loads: &[(&str, &str, f64)]) -> DcResult {
    let mut c = Circuit::new();
    let net = |name: &str| if name == "GND" { "0".to_string() } else { name.to_string() };
    let sim = p.sim.as_ref().unwrap();
    let nodes: Vec<usize> = sim.pins.iter().map(|n| c.node(&net(&p.pins.iter().find(|q| q.number == *n).unwrap().name))).collect();
    add_subckt_instance(&mut c, "U1", &sim.name, &sim.text, &nodes).unwrap();
    for (n, v) in volts {
        let (a, g) = (c.node(&net(n)), c.node("0"));
        c.elements.push(Element::VSource { name: format!("V_{n}"), p: a, n: g, wave: Waveform::Dc(*v), ac: None });
    }
    for (k, (x, y, r)) in loads.iter().enumerate() {
        let (a, b) = (c.node(&net(x)), c.node(&net(y)));
        c.elements.push(Element::Resistor { name: format!("R{k}"), a, b, r: *r });
    }
    dc_op(&c).unwrap_or_else(|e| panic!("{}: {e:?} with {volts:?} {loads:?}", p.name))
}

fn v(r: &DcResult, n: &str) -> f64 {
    r.voltage(n).unwrap_or_else(|| panic!("no net {n}"))
}

fn amps(r: &DcResult, source: &str) -> f64 {
    r.element(&format!("V_{source}")).unwrap().current.abs()
}

fn near(what: &str, got: f64, want: f64, tol: f64) {
    assert!((got - want).abs() <= tol, "{what}: {got} (data sheet {want})");
}

#[test]
fn rs485_transceivers_drive_and_listen() {
    // (file, VCC, VOD into 54 ohm, VOD open, ICC sending and receiving, ICC receiving only)
    for (file, vcc, vod, open, both, rx) in [("SN65HVD72DR_SOIC-8", 3.3, 2.0, 3.3, 0.75e-3, 0.6e-3), ("SN65HVD75DR_SOIC-8", 3.3, 2.0, 3.3, 0.75e-3, 0.6e-3), ("SN75176BDR_SOIC-8", 5.0, 2.5, 3.6, 42e-3, 26e-3)] {
        let p = part(file);
        for (d, s) in [(vcc, 1.0), (0.0, -1.0)] {
            let r = op(&p, &[("VCC", vcc), ("RE", 0.0), ("DE", vcc), ("D", d)], &[("A", "B", 54.0)]);
            near(&format!("{file} VOD"), v(&r, "A") - v(&r, "B"), s * vod, 0.05);
            assert!(if s > 0.0 { v(&r, "R") > 2.4 } else { v(&r, "R") < 0.4 }, "{file}: R {} for D {d}", v(&r, "R"));
            // what the bus takes comes from the supply
            near(&format!("{file} ICC with the bus"), amps(&r, "VCC"), both + vod / 54.0, 0.1 * (both + vod / 54.0));
        }
        let r = op(&p, &[("VCC", vcc), ("RE", 0.0), ("DE", vcc), ("D", vcc)], &[("A", "B", 1e6)]);
        near(&format!("{file} VOD open"), v(&r, "A") - v(&r, "B"), open, 0.05);
        near(&format!("{file} ICC"), amps(&r, "VCC"), both, 0.1 * both);
        // receiving: 0.2 V either way decides R; the bus is not driven; RE high lets R go
        for (a, b, high) in [(2.7, 2.5, true), (2.3, 2.5, false), (-6.8, -7.0, true), (11.8, 12.0, false)] {
            let r = op(&p, &[("VCC", vcc), ("RE", 0.0), ("DE", 0.0), ("D", 0.0), ("A", a), ("B", b)], &[("R", "0", 1e5)]);
            assert_eq!(v(&r, "R") > 1.5, high, "{file}: R {} for A {a} B {b}", v(&r, "R"));
            near(&format!("{file} ICC receiving"), amps(&r, "VCC"), rx, 0.15 * rx);
            assert!(amps(&r, "A") <= 1.05e-3, "{file}: {} A into A", amps(&r, "A"));
        }
        let r = op(&p, &[("VCC", vcc), ("RE", vcc), ("DE", 0.0), ("D", 0.0), ("A", 3.0), ("B", 0.0)], &[("R", "0", 1e5)]);
        assert!(v(&r, "R") < 0.05, "{file}: R {} with RE high", v(&r, "R"));
        // shorted to the far ends of the bus range: the table's short-circuit current, at most
        for far in [-7.0, 12.0] {
            let r = op(&p, &[("VCC", vcc), ("RE", 0.0), ("DE", vcc), ("D", vcc), ("A", far)], &[]);
            assert!(amps(&r, "A") < 0.26, "{file}: {} A at {far} V", amps(&r, "A"));
        }
    }
}

#[test]
fn can_transceivers_hold_the_bus_and_hear_it() {
    // (file, VCC, logic supply pin, TXD, RXD, mode pin, dominant CANH, CANL, recessive, ICC recessive, dominant)
    for (file, vcc, vio, tx, rx, s, h, l, rec, i0, i1) in [
        ("TJA1051T_SOIC-8", 5.0, None, "TXD", "RXD", "S", 3.5, 1.5, 2.5, 5e-3, 50e-3),
        ("TJA1051T-3_SOIC-8", 5.0, Some(3.3), "TXD", "RXD", "S", 3.5, 1.5, 2.5, 5e-3, 50e-3),
        ("SN65HVD230DR_SOIC-8", 3.3, None, "D", "R", "RS", 2.88, 0.88, 2.3, 10e-3, 43e-3),
    ] {
        let p = part(file);
        let logic = vio.unwrap_or(vcc);
        let run = |t: f64, mode: f64, extra: &[(&str, f64)], load: f64| {
            let mut vs = vec![("VCC", vcc), (tx, t), (s, mode)];
            if let Some(x) = vio {
                vs.push(("VIO", x));
            }
            vs.extend(extra);
            op(&p, &vs, &[("CANH", "CANL", load)])
        };
        let r = run(0.0, 0.0, &[], 60.0);
        near(&format!("{file} CANH"), v(&r, "CANH"), h, 0.05);
        near(&format!("{file} CANL"), v(&r, "CANL"), l, 0.05);
        assert!(v(&r, rx) < 0.1, "{file}: RXD {} while dominant", v(&r, rx));
        near(&format!("{file} ICC dominant"), amps(&r, "VCC"), i1, 0.05 * i1);
        let r = run(logic, 0.0, &[], 60.0);
        near(&format!("{file} recessive"), v(&r, "CANH"), rec, 0.05);
        near(&format!("{file} VOD recessive"), v(&r, "CANH") - v(&r, "CANL"), 0.0, 0.01);
        near(&format!("{file} RXD"), v(&r, rx), logic, 0.05);
        near(&format!("{file} ICC recessive"), amps(&r, "VCC"), i0, 0.05 * i0);
        // silent (standby): TXD low does not reach the bus, another node's dominant level does reach RXD
        let r = run(0.0, logic, &[], 60.0);
        near(&format!("{file} silent"), v(&r, "CANH") - v(&r, "CANL"), 0.0, 0.01);
        for (diff, low) in [(0.9, true), (0.5, false)] {
            let r = run(logic, 0.0, &[("CANH", 2.0 + diff), ("CANL", 2.0)], 60.0);
            assert_eq!(v(&r, rx) < logic / 2.0, low, "{file}: RXD {} at {diff} V", v(&r, rx));
        }
    }
}

#[test]
fn the_rs232_converter_turns_levels_over() {
    let p = part("MAX3232IDR_SOIC-16");
    for vcc in [3.3, 5.0] {
        let run = |d: f64, rin: f64| op(&p, &[("VCC", vcc), ("DIN1", d), ("DIN2", vcc - d), ("RIN1", rin), ("RIN2", -rin)], &[("DOUT1", "0", 3000.0), ("DOUT2", "0", 3000.0)]);
        let r = run(0.0, 5.4);
        near("DOUT for a low", v(&r, "DOUT1"), 5.4, 0.05);
        near("DOUT for a high", v(&r, "DOUT2"), -5.4, 0.05);
        assert!(v(&r, "ROUT1") < 0.1 && v(&r, "ROUT2") > vcc - 0.1);
        let r = run(vcc, -5.4);
        near("DOUT1", v(&r, "DOUT1"), -5.4, 0.05);
        assert!(v(&r, "ROUT1") > vcc - 0.1 && v(&r, "ROUT2") < 0.1);
        near("RIN's resistance", 5.4 / amps(&r, "RIN1"), 5000.0, 50.0);
        // the thresholds inside the table's limits: 0.6 V (0.8 V at 5 V) is low, 2.4 V high
        for (rin, high) in [(if vcc < 4.0 { 0.6 } else { 0.8 }, true), (2.4, false)] {
            let r = run(0.0, rin);
            assert_eq!(v(&r, "ROUT1") > vcc / 2.0, high, "ROUT {} for RIN {rin} at {vcc} V", v(&r, "ROUT1"));
        }
        let idle = op(&p, &[("VCC", vcc), ("DIN1", 0.0), ("DIN2", 0.0), ("RIN1", 0.0), ("RIN2", 0.0)], &[]);
        near("ICC", amps(&idle, "VCC"), 0.3e-3, 0.02e-3);
    }
}

#[test]
fn the_multiplexers_connect_the_channel_their_address_names() {
    // (file, address pins, groups of (common, its channels in the address's order))
    let t: [(&str, &[&str], &[(&str, &[&str])]); 2] = [
        ("CD4051BM_SOIC-16", &["A", "B", "C"], &[("COM", &["CH0", "CH1", "CH2", "CH3", "CH4", "CH5", "CH6", "CH7"])]),
        ("CD4052BM_SOIC-16", &["A", "B"], &[("X", &["X0", "X1", "X2", "X3"]), ("Y", &["Y0", "Y1", "Y2", "Y3"])]),
    ];
    for (file, address, groups) in t {
        let p = part(file);
        for n in 0..1usize << address.len() {
            for (vdd, ron) in [(5.0, 470.0), (10.0, 180.0), (15.0, 125.0)] {
                for inh in [0.0, vdd] {
                    let mut vs = vec![("VDD", vdd), ("VSS", 0.0), ("VEE", 0.0), ("INH", inh)];
                    vs.extend(address.iter().enumerate().map(|(k, a)| (*a, if n >> k & 1 == 1 { vdd } else { 0.0 })));
                    // every channel at a voltage of its own
                    vs.extend(groups.iter().flat_map(|g| g.1.iter().enumerate().map(|(k, c)| (*c, 1.0 + 0.4 * k as f64))));
                    let loads: Vec<(&str, &str, f64)> = groups.iter().map(|g| (g.0, "0", 10e3)).collect();
                    let r = op(&p, &vs, &loads);
                    for g in groups {
                        let want = if inh > 0.0 { 0.0 } else { (1.0 + 0.4 * n as f64) * 10e3 / (10e3 + ron) };
                        near(&format!("{file} {n} at {vdd} V, INH {inh}: {}", g.0), v(&r, g.0), want, 0.02);
                    }
                }
            }
        }
    }
    let p = part("CD4053BM_SOIC-16");
    for n in 0..8usize {
        let hi = |k: usize| if n >> k & 1 == 1 { 5.0 } else { 0.0 };
        let r = op(&p, &[("VDD", 5.0), ("VSS", 0.0), ("VEE", -5.0), ("INH", 0.0), ("A", hi(0)), ("B", hi(1)), ("C", hi(2)), ("AX", -3.0), ("AY", 3.0), ("BX", -2.0), ("BY", 2.0), ("CX", -1.0), ("CY", 1.0)], &[("ACOM", "0", 1e6), ("BCOM", "0", 1e6), ("CCOM", "0", 1e6)]);
        for (k, (com, amp)) in [("ACOM", 3.0), ("BCOM", 2.0), ("CCOM", 1.0)].into_iter().enumerate() {
            near(&format!("CD4053 {n} {com}"), v(&r, com), if hi(k) > 0.0 { amp } else { -amp }, 0.01);
        }
    }
}
