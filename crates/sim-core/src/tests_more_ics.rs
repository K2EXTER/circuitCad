//! The parts of the end of 2026 with models of their own: the instrumentation amplifier INA128, the digital potentiometer, the level
//! shifters, the infrared receiver and reflective sensor, against their data sheets.

use crate::*;
use part_lib::{EXAMPLES, PartDef};

/// The part with its pins on the nets named (by pin name; the pins left out hang on a net of their own).
fn place(c: &mut Circuit, inst: &str, name: &str, nets: &[(&str, &str)]) {
    let d: PartDef = EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<PartDef>(t).unwrap()).find(|p| p.name == name).unwrap_or_else(|| panic!("{name}"));
    let sim = d.sim.as_ref().unwrap();
    for (n, _) in nets {
        assert!(d.pins.iter().any(|p| p.name == *n), "{name} has no pin {n}");
    }
    let nodes: Vec<usize> = sim
        .pins
        .iter()
        .map(|n| {
            let p = d.pins.iter().find(|p| &p.number == n).unwrap();
            match nets.iter().find(|(k, _)| *k == p.name) {
                Some((_, net)) => c.node(net),
                None => c.node(&format!("{inst}.nc{n}")),
            }
        })
        .collect();
    add_subckt_instance(c, inst, &sim.name, &sim.text, &nodes).unwrap_or_else(|e| panic!("{name}: {e}"));
}

fn src(c: &mut Circuit, name: &str, node: &str, text: &str) {
    let n = c.node(node);
    let s = parse_source_full(text).unwrap();
    c.add(Element::VSource { name: name.into(), p: n, n: 0, wave: s.wave, ac: s.ac });
}

fn res(c: &mut Circuit, name: &str, a: &str, b: &str, r: f64) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Resistor { name: name.into(), a, b, r });
}

fn v(r: &DcResult, n: &str) -> f64 {
    r.voltage(n).unwrap()
}

fn ina(rg: Option<f64>, diff: f64) -> Circuit {
    let mut c = Circuit::new();
    src(&mut c, "VP", "vp", "15");
    src(&mut c, "VN", "vn", "-15");
    src(&mut c, "VA", "a", &format!("{} AC 1", 2.0 + diff));
    src(&mut c, "VB", "b", "2");
    place(&mut c, "U1", "INA128P", &[("IN+", "a"), ("IN-", "b"), ("RG1", "g1"), ("RG2", "g2"), ("OUT", "out"), ("REF", "0"), ("V+", "vp"), ("V-", "vn")]);
    if let Some(r) = rg {
        res(&mut c, "RG", "g1", "g2", r);
    }
    res(&mut c, "RL", "out", "0", 10e3);
    c
}

/// The gain 1 + 50 k / RG at DC, the common 2 V of the inputs out of the way, and the bandwidth the table gives for it.
#[test]
fn the_ina128_has_its_gain_and_bandwidth() {
    for (rg, gain, bw, diff) in [(None, 1.0, 1.3e6, 1.0), (Some(505.05), 100.0, 200e3, 0.02), (Some(50.05), 1000.0, 20e3, 0.002)] {
        let c = ina(rg, diff);
        let out = v(&dc_op(&c).unwrap(), "out");
        // (the offset: 10 uV times the gain and 0.1 mV; the common mode 86 dB down)
        assert!((out - gain * diff).abs() < 0.012 * gain * diff, "gain {gain}: {out}");
        let ac = ac_analysis(&c, &AcSettings { fstart: 1e3, fstop: 1e7, sweep: AcSweep::Decade(60) }).unwrap();
        let m: Vec<f64> = ac.signal("V(out)").unwrap().mag();
        let k = m.iter().position(|x| *x < m[0] / 2f64.sqrt()).unwrap();
        assert!((ac.freq[k] / bw - 1.0).abs() < 0.12, "gain {gain}: -3 dB at {}", ac.freq[k]);
    }
    // the output stops 1.4 V from the supply
    let out = v(&dc_op(&ina(Some(505.05), 0.2)).unwrap(), "out");
    assert!((out - 13.6).abs() < 0.05, "{out}");
}

/// The wiper of the digital potentiometer: the middle with nothing on CODE, and where CODE puts it.
#[test]
fn the_mcp41010_divides_by_its_code() {
    for (code, want) in [(None, 128.0), (Some(0.0), 0.0), (Some(0.25), 64.0), (Some(1.0), 255.0)] {
        let mut c = Circuit::new();
        src(&mut c, "V1", "5v", "5");
        let mut nets = vec![("PA0", "5v"), ("PB0", "0"), ("PW0", "w"), ("VDD", "5v"), ("VSS", "0")];
        if let Some(x) = code {
            src(&mut c, "VC", "code", &x.to_string());
            nets.push(("CODE", "code"));
        }
        place(&mut c, "U1", "MCP41010-I/P", &nets);
        res(&mut c, "RL", "w", "0", 10e6);
        let r = dc_op(&c).unwrap();
        assert!((v(&r, "w") - 5.0 * want / 256.0).abs() < 0.02, "{code:?}: {}", v(&r, "w"));
    }
}

/// The level shifters at rest: the TXS0108E both ways (a side let go rises to its own supply, a side pulled low takes the other along),
/// the SN74LVC8T245 by its DIR, the SN74AHCT125 with 3.3 V in.
#[test]
fn the_level_shifters_shift() {
    let txs = |a: Option<f64>, b: Option<f64>, oe: &str| {
        let mut c = Circuit::new();
        src(&mut c, "VA", "va", "3.3");
        src(&mut c, "VB", "vb", "5");
        place(&mut c, "U1", "TXS0108EPW", &[("VCCA", "va"), ("VCCB", "vb"), ("GND", "0"), ("OE", oe), ("A1", "a"), ("B1", "b")]);
        for (n, x) in [("a", a), ("b", b)] {
            if let Some(x) = x {
                src(&mut c, &format!("V{n}x"), &format!("{n}x"), &x.to_string());
                res(&mut c, &format!("R{n}"), &format!("{n}x"), n, 50.0);
            }
        }
        res(&mut c, "RA", "a", "0", 1e6);
        res(&mut c, "RB", "b", "0", 1e6);
        let r = dc_op(&c).unwrap();
        (v(&r, "a"), v(&r, "b"))
    };
    let near = |x: (f64, f64), y: (f64, f64)| (x.0 - y.0).abs() < 0.2 && (x.1 - y.1).abs() < 0.2;
    for (a, b, want) in [(Some(3.3), None, (3.3, 5.0)), (Some(0.0), None, (0.0, 0.0)), (None, Some(5.0), (3.3, 5.0)), (None, Some(0.0), (0.0, 0.0))] {
        let got = txs(a, b, "va");
        assert!(near(got, want), "A {a:?}, B {b:?}: {got:?}");
    }
    // stopped by OE: nothing goes across
    assert!(near(txs(Some(3.3), None, "0"), (3.3, 0.0)));

    let lvc = |dir: &str, a: Option<f64>, b: Option<f64>| {
        let mut c = Circuit::new();
        src(&mut c, "VA", "va", "3.3");
        src(&mut c, "VB", "vb", "5");
        place(&mut c, "U1", "SN74LVC8T245PW", &[("VCCA", "va"), ("VCCB", "vb"), ("GND", "0"), ("OE", "0"), ("DIR", dir), ("A3", "a"), ("B3", "b")]);
        for (n, x) in [("a", a), ("b", b)] {
            if let Some(x) = x {
                src(&mut c, &format!("V{n}"), n, &x.to_string());
            }
        }
        let r = dc_op(&c).unwrap();
        (v(&r, "a"), v(&r, "b"))
    };
    assert!(near(lvc("va", Some(3.3), None), (3.3, 5.0)) && near(lvc("va", Some(0.0), None), (0.0, 0.0)));
    assert!(near(lvc("0", None, Some(5.0)), (3.3, 5.0)) && near(lvc("0", None, Some(0.0)), (0.0, 0.0)));

    let mut c = Circuit::new();
    src(&mut c, "V1", "5v", "5");
    src(&mut c, "VI", "in", "2.0");
    place(&mut c, "U1", "SN74AHCT125N", &[("VCC", "5v"), ("GND", "0"), ("1OE", "0"), ("1A", "in"), ("1Y", "y")]);
    res(&mut c, "RL", "y", "0", 10e3);
    let y = v(&dc_op(&c).unwrap(), "y");
    assert!(y > 4.9, "2.0 V is a High: {y}");
}

/// A signal through the TXS0108E at 1 MHz: the 5 V side follows a 3.3 V one within some tens of nanoseconds.
#[test]
fn the_txs0108e_passes_a_megahertz() {
    let mut c = Circuit::new();
    src(&mut c, "VA", "va", "3.3");
    src(&mut c, "VB", "vb", "5");
    src(&mut c, "VS", "s", "PULSE(0 3.3 100n 5n 5n 495n 1u)");
    res(&mut c, "RS", "s", "a", 50.0);
    place(&mut c, "U1", "TXS0108EPW", &[("VCCA", "va"), ("VCCB", "vb"), ("GND", "0"), ("OE", "va"), ("A1", "a"), ("B1", "b")]);
    let (b, g) = (c.node("b"), 0);
    c.add(Element::Capacitor { name: "CL".into(), a: b, b: g, c: 15e-12 });
    let r = transient(&c, &TranSettings { tstop: 2e-6, tstep: 5e-9, uic: false }).unwrap();
    let s = &r.signal("V(b)").unwrap().values;
    let at = |t: f64| s[r.time.iter().position(|x| *x >= t).unwrap()];
    assert!(at(0.09e-6) < 0.3 && at(0.16e-6) > 4.0 && at(0.55e-6) > 4.8 && at(0.68e-6) < 0.5, "{} {} {} {}", at(0.09e-6), at(0.16e-6), at(0.55e-6), at(0.68e-6));
}

/// The infrared receiver: a burst of 38 kHz pulls the output low for about as long as it lasts; a steady light and 56 kHz do not.
#[test]
fn the_tsop38238_hears_its_carrier_only() {
    let run = |light: &str| {
        let mut c = Circuit::new();
        src(&mut c, "V1", "5v", "5");
        src(&mut c, "VL", "ir", light);
        // the burst: from 0.2 ms to 0.8 ms
        src(&mut c, "VG", "gate", "PULSE(0 1 200u 1u 1u 600u 1)");
        let nodes = [c.node("ir"), c.node("gate"), c.node("light")];
        add_subckt_instance(&mut c, "M1", "MUL", ".subckt MUL a b y\nBy y 0 V=V(a)*V(b)\nRy y 0 1k\n.ends MUL", &nodes).unwrap();
        place(&mut c, "U1", "TSOP38238", &[("VS", "5v"), ("GND", "0"), ("OUT", "out"), ("IR", "light")]);
        let r = transient(&c, &TranSettings { tstop: 1.4e-3, tstep: 2e-6, uic: false }).unwrap();
        let s = &r.signal("V(out)").unwrap().values;
        // how long it was low, and when first
        let low: Vec<f64> = (1..s.len()).filter(|k| s[*k] < 2.5).map(|k| r.time[k]).collect();
        (low.first().copied().unwrap_or(0.0), low.last().copied().unwrap_or(0.0))
    };
    let (from, to) = run("PULSE(0 1m 0 0.5u 0.5u 12.7u 26.316u)");
    assert!((0.21e-3..0.4e-3).contains(&from) && (0.8e-3..1.15e-3).contains(&to), "{from} {to}");
    assert_eq!(run("0.001"), (0.0, 0.0), "a steady light");
    assert_eq!(run("PULSE(0 0.3m 0 0.5u 0.5u 8.4u 17.857u)"), (0.0, 0.0), "56 kHz");
}

/// The reflective sensor: 1 mA of the phototransistor for 10 mA in the LED before the test's mirror, half for half of the light.
#[test]
fn the_tcrt5000_gives_its_light_current() {
    for (refl, ma) in [(1.0, 1.0), (0.5, 0.5), (0.0, 0.0)] {
        let mut c = Circuit::new();
        src(&mut c, "V1", "5v", "5");
        let a = c.node("a");
        c.add(Element::ISource { name: "I1".into(), from: 0, to: a, wave: Waveform::Dc(10e-3), ac: None });
        src(&mut c, "VR", "refl", &refl.to_string());
        place(&mut c, "U1", "TCRT5000", &[("A", "a"), ("K", "0"), ("C", "5v"), ("E", "e"), ("REFL", "refl")]);
        res(&mut c, "RE", "e", "0", 1.0);
        let r = dc_op(&c).unwrap();
        let i = v(&r, "e") * 1e3;
        assert!((i - ma).abs() < 0.06, "at {refl}: {i} mA");
        assert!((v(&r, "a") - 1.10).abs() < 0.02, "the LED: {} V", v(&r, "a"));
    }
}
