//! The classic analogue ICs with models of their own (not from the fits): the LMC555, the LM311 and the TL494, against their data sheets;
//! and the memories that can be written.

use crate::*;
use part_lib::{EXAMPLES, PartDef};

fn place(c: &mut Circuit, file: &str) -> PartDef {
    let def: PartDef = serde_json::from_str(EXAMPLES.iter().find(|(n, _)| *n == file).unwrap().1).unwrap();
    let sim = def.sim.as_ref().unwrap();
    let nodes: Vec<usize> = sim.pins.iter().map(|n| if def.pins.iter().any(|p| &p.number == n && p.name == "GND") { 0 } else { c.node(&format!("p{n}")) }).collect();
    add_subckt_instance(c, "U1", &sim.name, &sim.text, &nodes).unwrap_or_else(|e| panic!("{file}: {e}"));
    def
}

fn src(c: &mut Circuit, name: &str, node: &str, text: &str) {
    let n = c.node(node);
    c.add(Element::VSource { name: name.into(), p: n, n: 0, wave: parse_source_full(text).unwrap().wave, ac: None });
}

fn res(c: &mut Circuit, name: &str, a: &str, b: &str, r: f64) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Resistor { name: name.into(), a, b, r });
}

fn cap(c: &mut Circuit, name: &str, a: &str, b: &str, f: f64) {
    let (a, b) = (c.node(a), c.node(b));
    c.add(Element::Capacitor { name: name.into(), a, b, c: f });
}

fn run(c: &Circuit, tstop: f64, tstep: f64) -> TranResult {
    transient(c, &TranSettings { tstop, tstep, uic: false }).unwrap()
}

/// When `V(node)` crosses `level` going up (or down).
fn crossings(r: &TranResult, node: &str, level: f64, up: bool) -> Vec<f64> {
    let s = &r.signal(&format!("V({node})")).unwrap().values;
    (1..s.len()).filter(|&k| if up { s[k - 1] < level && s[k] >= level } else { s[k - 1] >= level && s[k] < level }).map(|k| r.time[k]).collect()
}

/// The one-shot of the data sheet's test (1.1 R C), the astable (1 / (0.693 (RA + 2 RB) C)) and the output under load,
/// from 1.5 V up.
#[test]
fn the_lmc555_times_like_its_table() {
    for vs in [1.5, 5.0, 12.0] {
        let mut c = Circuit::new();
        place(&mut c, "LMC555_DIP-8");
        src(&mut c, "Vs", "p8", &format!("{vs}"));
        res(&mut c, "Rr", "p8", "p4", 1.0);
        src(&mut c, "Vt", "p2", &format!("PWL(0 {vs} 100u {vs} 101u 0 110u 0 111u {vs})"));
        res(&mut c, "RA", "p8", "p6", 10e3);
        res(&mut c, "R0", "p6", "p7", 1.0);
        cap(&mut c, "C", "p6", "0", 0.1e-6);
        res(&mut c, "RL", "p3", "0", 1e6);
        let r = run(&c, 2e-3, 2e-6);
        let (up, down) = (crossings(&r, "p3", vs / 2.0, true), crossings(&r, "p3", vs / 2.0, false));
        assert_eq!((up.len(), down.len()), (1, 1), "{vs} V: {up:?} {down:?}");
        assert!(((down[0] - up[0]) / 1.1e-3 - 1.0).abs() < 0.03, "{vs} V: {}", down[0] - up[0]);

        let mut c = Circuit::new();
        place(&mut c, "LMC555_SOIC-8");
        src(&mut c, "Vs", "p8", &format!("PWL(0 0 10u {vs})"));
        res(&mut c, "Rr", "p8", "p4", 1.0);
        res(&mut c, "RA", "p8", "p7", 10e3);
        res(&mut c, "RB", "p7", "p6", 10e3);
        res(&mut c, "R0", "p6", "p2", 1.0);
        cap(&mut c, "C", "p6", "0", 10e-9);
        let r = run(&c, 3e-3, 2e-6);
        let up = crossings(&r, "p3", vs / 2.0, true);
        let period = (up[up.len() - 1] - up[2]) / (up.len() - 3) as f64;
        assert!((period / (0.693 * 30e3 * 10e-9) - 1.0).abs() < 0.03, "{vs} V: {period}");
    }
    // the output pulled at its table's currents on 5 V, and what the supply gives
    let out = |trig: f64, amps: f64| {
        let mut c = Circuit::new();
        place(&mut c, "LMC555_DIP-8");
        src(&mut c, "Vs", "p8", "5");
        src(&mut c, "Vr", "p4", "5");
        src(&mut c, "Vt", "p2", &format!("{trig}"));
        src(&mut c, "Vth", "p6", "5");
        let n = c.node("p3");
        c.add(Element::ISource { name: "I".into(), from: 0, to: n, wave: Waveform::Dc(amps), ac: None });
        dc_op(&c).unwrap().voltage("p3").unwrap()
    };
    assert!((out(5.0, 8e-3) - 0.3).abs() < 0.02);
    assert!((out(0.0, -2e-3) - 4.7).abs() < 0.02);
}

/// The LM311 between +-15 V: 5 mV of overdrive turns the output within the table's 115 to 165 ns, the output's voltage under load, and the
/// strobe holds it off.
#[test]
fn the_lm311_answers_like_its_table() {
    let wired = |vin: &str| {
        let mut c = Circuit::new();
        place(&mut c, "LM311_DIP-8");
        src(&mut c, "Vp", "p8", "15");
        src(&mut c, "Vn", "p4", "-15");
        src(&mut c, "V5", "v5", "5");
        src(&mut c, "Vi", "p2", vin);
        src(&mut c, "Vref", "p3", "0");
        src(&mut c, "Ve", "p1", "0");
        c
    };
    // the offset (2 mV) moves the point where the 5 mV start
    for (from, to, up) in [(-0.093, 0.007, true), (0.097, -0.003, false)] {
        let mut c = wired(&format!("PWL(0 {from} 1u {from} 1.001u {to})"));
        res(&mut c, "RC", "v5", "p7", 500.0);
        cap(&mut c, "CL", "p7", "0", 5e-12);
        let r = run(&c, 2e-6, 2e-9);
        let t = crossings(&r, "p7", 1.4, up)[0] - 1.001e-6;
        assert!((100e-9..180e-9).contains(&t), "{t}");
    }
    for (amps, volts) in [(8e-3, 0.23), (50e-3, 0.75)] {
        let mut c = wired("-0.01");
        let n = c.node("p7");
        c.add(Element::ISource { name: "I".into(), from: 0, to: n, wave: Waveform::Dc(amps), ac: None });
        assert!((dc_op(&c).unwrap().voltage("p7").unwrap() - volts).abs() < 0.02);
        // 3 mA out of the strobe pin
        res(&mut c, "RC", "v5", "p7", 500.0);
        let s = c.node("p6");
        c.add(Element::ISource { name: "Is".into(), from: s, to: 0, wave: Waveform::Dc(3e-3), ac: None });
        assert!(dc_op(&c).unwrap().voltage("p7").unwrap() > 4.9);
    }
}

/// The TL494: 10 kHz with 12 kohm and 10 nF, about 45 % for each output in push-pull and never both at once, pulses that shorten as the
/// feedback or the dead-time input rises and stop at 3.4 V and 2.5 V, both outputs together with OUTCTRL low.
#[test]
fn the_tl494_makes_the_pulses_of_its_table() {
    let pulses = |dtc: f64, fb: Option<f64>, push_pull: bool| {
        let mut c = Circuit::new();
        place(&mut c, "TL494_DIP-16");
        src(&mut c, "Vcc", "p12", "PWL(0 0 20u 15)");
        res(&mut c, "RT", "p6", "0", 12e3);
        cap(&mut c, "CT", "p5", "0", 10e-9);
        src(&mut c, "Vdt", "p4", &format!("{dtc}"));
        // the error amplifiers off: IN+ at ground, IN- at the reference
        for (p, m) in [("p1", "p2"), ("p16", "p15")] {
            res(&mut c, &format!("R{p}"), p, "0", 1.0);
            res(&mut c, &format!("R{m}"), m, "p14", 1.0);
        }
        if let Some(v) = fb {
            src(&mut c, "Vfb", "p3", &format!("{v}"));
        }
        res(&mut c, "Roc", "p13", if push_pull { "p14" } else { "0" }, 1.0);
        for (k, e) in [("p8", "p9"), ("p11", "p10")] {
            res(&mut c, &format!("RL{k}"), "p12", k, 150.0);
            res(&mut c, &format!("RE{e}"), e, "0", 1e-3);
        }
        let r = run(&c, 1.2e-3, 1e-6);
        let on = |p: &str| {
            let s = &r.signal(&format!("V({p})")).unwrap().values;
            let mut t = 0.0;
            for k in 1..s.len() {
                if r.time[k] > 0.4e-3 && s[k] < 7.0 {
                    t += r.time[k] - r.time[k - 1];
                }
            }
            t / 0.8e-3
        };
        let ramps = crossings(&r, "p5", 1.3, true);
        let f = (ramps.len() - 3) as f64 / (ramps[ramps.len() - 1] - ramps[2]);
        let both = (0..r.time.len()).any(|k| ["p8", "p11"].iter().all(|p| r.signal(&format!("V({p})")).unwrap().values[k] < 7.0) && r.time[k] > 0.1e-3);
        (f, on("p8"), on("p11"), both, r.signal("V(p14)").unwrap().values.last().copied().unwrap())
    };
    let (f, a, b, both, vref) = pulses(0.0, None, true);
    assert!((f / 10e3 - 1.0).abs() < 0.03, "{f}");
    assert!((0.42..0.49).contains(&a) && (0.42..0.49).contains(&b) && !both, "{a} {b} {both}");
    assert!((vref - 5.0).abs() < 0.02, "{vref}");
    let (_, a, b, both, _) = pulses(0.0, Some(2.0), false);
    assert!((a - b).abs() < 0.01 && both && (0.4..0.65).contains(&a), "{a} {b}");
    let (_, half, _, _, _) = pulses(1.2, None, false);
    assert!((0.4..0.6).contains(&half), "{half}");
    for (dtc, fb) in [(2.55, None), (0.0, Some(3.45))] {
        let (_, a, b, _, _) = pulses(dtc, fb, true);
        assert_eq!((a, b), (0.0, 0.0), "{dtc} {fb:?}");
    }
}

/// The 32 K x 8 memories: bytes written at several addresses (the highest too) are read back, the outputs come after the table's access time
/// and let go with CE high, an address never written holds what the chip starts with, and a write pulse that is too short is said.
#[test]
fn the_parallel_memories_keep_what_is_written() {
    for (file, td, empty) in [("AS6C62256-55PCN_DIP-28", 55e-9, 0u8), ("AT28C256-15PU_DIP-28", 150e-9, 0xFFu8)] {
        let writes = [(0x0000u32, 0x5Au8), (0x1234, 0xC3), (0x7FFF, 0x81), (0x1234, 0x3C)];
        let reads = [(0x0000u32, 0x5Au8), (0x7FFF, 0x81), (0x1234, 0x3C), (0x0001, empty)];
        let build = |pulse: f64| {
            let mut c = Circuit::new();
            let def = place(&mut c, file);
            let pin = |n: &str| def.pins.iter().find(|p| p.name == n).unwrap().number.clone();
            src(&mut c, "Vcc", &format!("p{}", pin("VCC")), "5");
            // each cycle 1 us: the writes first, then the reads
            let step = |levels: &[bool]| {
                let mut s = String::from("PWL(0 ");
                s += if levels[0] { "5" } else { "0" };
                for k in 1..levels.len() {
                    let v = |b: bool| if b { 5 } else { 0 };
                    s += &format!(" {}u {} {}u {}", k, v(levels[k - 1]), k as f64 + 0.002, v(levels[k]));
                }
                s + ")"
            };
            let addrs: Vec<u32> = writes.iter().chain(&reads).map(|x| x.0).collect();
            for k in 0..15 {
                let l: Vec<bool> = addrs.iter().map(|a| a >> k & 1 == 1).collect();
                src(&mut c, &format!("Va{k}"), &format!("p{}", pin(&format!("A{k}"))), &step(&l));
            }
            src(&mut c, "Vce", &format!("p{}", pin("CE")), "PWL(0 0 8u 0 8.002u 5)");
            src(&mut c, "Voe", &format!("p{}", pin("OE")), "PWL(0 5 4u 5 4.002u 0)");
            let mut we = String::from("PWL(0 5");
            for k in 0..4 {
                let a = k as f64 + 0.3;
                we += &format!(" {a}u 5 {}u 0 {}u 0 {}u 5", a + 0.002, a + pulse, a + pulse + 0.002);
            }
            src(&mut c, "Vwe", &format!("p{}", pin("WE")), &(we + ")"));
            // the data: driven through 1 kohm in the writes, then pulled to the middle
            for k in 0..8 {
                let mut l: Vec<bool> = writes.iter().map(|w| w.1 >> k & 1 == 1).collect();
                l.push(false);
                let d = pin(&format!("D{k}"));
                src(&mut c, &format!("Vd{k}"), &format!("s{k}"), &step(&l));
                res(&mut c, &format!("Rd{k}"), &format!("s{k}"), &format!("p{d}"), 10e3);
            }
            (c, (0..8).map(|k| format!("V(p{})", pin(&format!("D{k}")))).collect::<Vec<_>>())
        };
        let (c, data) = build(0.4);
        let r = run(&c, 9e-6, 20e-9);
        let byte = |t: f64| {
            let k = r.time.iter().position(|x| *x >= t).unwrap();
            data.iter().enumerate().fold(0u8, |b, (i, n)| b | (u8::from(r.signal(n).unwrap().values[k] > 2.5) << i))
        };
        for (k, (a, want)) in reads.iter().enumerate() {
            let t0 = 4e-6 + k as f64 * 1e-6;
            assert_eq!(byte(t0 + 0.9e-6), *want, "{file} {a:04X}");
            if k == 2 {
                assert_eq!(byte(t0 + 0.8 * td), reads[1].1, "{file}: still the byte before");
                assert_eq!(byte(t0 + 1.3 * td + 5e-9), *want, "{file}: the new one after the access time");
            }
        }
        assert_eq!(byte(8.9e-6), 0, "{file}: let go");
        assert!(r.timing.violations.is_empty(), "{file}: {:?}", r.timing.violations);
        let (c, _) = build(0.03);
        assert!(run(&c, 5e-6, 5e-9).timing.violations.iter().any(|v| v.kind == TimingKind::PulseWidth), "{file}");
    }
}

/// The UA741 as a follower on +-15 V: 0.5 V/us for a large step, the small signal down 3 dB at about 1 MHz, the swing of its table into 2 kohm.
#[test]
fn the_ua741_is_slow_like_its_table() {
    let wired = |file: &str, vin: &str, rl: f64| {
        let mut c = Circuit::new();
        place(&mut c, file);
        src(&mut c, "Vp", "p7", "15");
        src(&mut c, "Vn", "p4", "-15");
        let n = c.node("p3");
        let s = parse_source_full(vin).unwrap();
        c.add(Element::VSource { name: "Vi".into(), p: n, n: 0, wave: s.wave, ac: s.ac });
        res(&mut c, "Rf", "p6", "p2", 1.0);
        res(&mut c, "RL", "p6", "0", rl);
        c
    };
    for file in ["UA741_DIP-8", "UA741_SOIC-8"] {
        let r = run(&wired(file, "PULSE(-5 5 1u 1n 1n 100u 200u)", 2e3), 50e-6, 50e-9);
        let rise = crossings(&r, "p6", 4.0, true)[0] - crossings(&r, "p6", -4.0, true)[0];
        assert!((8.0 / rise / 0.5e6 - 1.0).abs() < 0.05, "{file}: {rise}");
        for (rl, volts) in [(10e3, 14.95), (2e3, 14.8)] {
            let c = {
                let mut c = wired(file, "1", rl);
                // open loop: the inverting input held at 0
                c.elements.retain(|e| e.name() != "Rf");
                res(&mut c, "Rg", "p2", "0", 1.0);
                c
            };
            let v = dc_op(&c).unwrap().voltage("p6").unwrap();
            assert!((v - volts).abs() < 0.05, "{file} {rl}: {v}");
        }
    }
}
