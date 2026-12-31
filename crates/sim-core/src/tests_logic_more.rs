//! The 74HC and 4000 parts of 2026-12-31's second batch: gates, flip-flops, counters, a shift register and the analog switches.

use crate::tests_logic_ics::{at, load, node, place, source, supply};
use crate::*;

/// `name` on `v` volts, whichever way its supply pins are called.
fn on(name: &str, v: f64) -> Circuit {
    let mut c = Circuit::new();
    let def = place(&mut c, name);
    if def.pins.iter().any(|p| p.name == "VCC") {
        supply(&mut c, v);
    } else {
        let (d, s) = (node(&mut c, "VDD"), node(&mut c, "VSS"));
        c.add(Element::vdc("Vdd", d, 0, v));
        c.add(Element::Resistor { name: "Rg".into(), a: s, b: 0, r: 1e-3 });
    }
    c
}

fn run(c: &Circuit, tstop: f64) -> TranResult {
    transient(c, &TranSettings { tstop, tstep: tstop / 400.0, uic: false }).unwrap()
}

/// The number on `pins` (bit 0 first) at `t`, on a supply of `v`.
fn number(r: &TranResult, pins: &[&str], t: f64, v: f64) -> usize {
    pins.iter().enumerate().map(|(k, p)| usize::from(at(r, p, t) > v / 2.0) << k).sum()
}

#[test]
fn the_new_gates_follow_their_tables() {
    type Rule = fn(&[bool]) -> bool;
    let nand: Rule = |i| !i.iter().all(|b| *b);
    let nor: Rule = |i| !i.iter().any(|b| *b);
    let cases: [(&str, usize, usize, f64, Rule); 8] = [
        ("74HC10", 3, 3, 4.5, nand),
        ("74HC20", 2, 4, 4.5, nand),
        ("74HC27", 3, 3, 4.5, nor),
        ("74HC132", 4, 2, 4.5, nand),
        ("CD4001B", 4, 2, 9.0, nor),
        ("CD4071B", 4, 2, 9.0, |i| i[0] || i[1]),
        ("CD4081B", 4, 2, 9.0, |i| i[0] && i[1]),
        ("CD4070B", 4, 2, 9.0, |i| i[0] != i[1]),
    ];
    for (name, units, k, v, rule) in cases {
        for word in 0..1usize << k {
            // a different word on every gate, so that no gate can answer for another
            let mut c = on(name, v);
            let of = |u: usize| -> Vec<bool> { (0..k).map(|b| (word + u) >> b & 1 == 1).collect() };
            for u in 0..units {
                for (b, high) in of(u).iter().enumerate() {
                    let pin = format!("{}{}", u + 1, ["A", "B", "C", "D"][b]);
                    source(&mut c, &format!("V{pin}"), &pin, &format!("{}", f64::from(u8::from(*high)) * v));
                }
                load(&mut c, &format!("{}Y", u + 1));
            }
            let op = dc_op(&c).unwrap();
            for u in 0..units {
                assert_eq!(op.voltage(&format!("p_{}Y", u + 1)).unwrap() > v / 2.0, rule(&of(u)), "{name} gate {} {:?}", u + 1, of(u));
            }
        }
    }
}

#[test]
fn the_new_flip_flops_and_the_buffer() {
    // the 74HC112: J = K = 1 halves the clock at the falling edges (1.5, 3.5, ... us)
    let mut c = on("74HC112", 5.0);
    source(&mut c, "Vclk", "1CLK", "PULSE(0 5 1u 5n 5n 1u 2u)");
    for (p, v) in [("1J", "5"), ("1K", "5"), ("1PRE", "5"), ("2PRE", "5"), ("2J", "0"), ("2K", "0"), ("2CLK", "0"), ("2CLR", "0")] {
        source(&mut c, &format!("V{p}"), p, v);
    }
    source(&mut c, "Vclr", "1CLR", "PWL(0 0 0.4u 0 0.41u 5)");
    for p in ["1Q", "1QB", "2Q"] {
        load(&mut c, p);
    }
    let r = run(&c, 10e-6);
    for (t, n) in [(1.8e-6, 2), (2.5e-6, 1), (3.8e-6, 1), (4.5e-6, 2), (6.5e-6, 1)] {
        assert_eq!(number(&r, &["1Q", "1QB"], t, 5.0), n, "at {t}");
    }
    // the 74HC175 and the 74HC273 take the word at the rising edge and lose it with CLR
    for (name, n) in [("74HC175", 4), ("74HC273", 8)] {
        let mut c = on(name, 5.0);
        source(&mut c, "Vclk", "CLK", "PULSE(0 5 1u 5n 5n 1u 20u)");
        source(&mut c, "Vclr", "CLR", "PWL(0 5 3u 5 3.01u 0)");
        for k in 1..=n {
            source(&mut c, &format!("Vd{k}"), &format!("{k}D"), if k % 3 == 1 { "PWL(0 5 1.5u 5 1.51u 0)" } else { "0" });
            load(&mut c, &format!("{k}Q"));
        }
        let r = run(&c, 4e-6);
        for k in 1..=n {
            let q = |t: f64| at(&r, &format!("{k}Q"), t) > 2.5;
            assert_eq!((q(0.9e-6), q(1.3e-6), q(2.8e-6), q(3.5e-6)), (false, k % 3 == 1, k % 3 == 1, false), "{name} {k}");
        }
    }
    // the 74HC541: A to Y with both OE low, and let go of when one is high
    for (oe1, oe2) in [(0, 0), (5, 0), (0, 5)] {
        let mut c = on("74HC541", 5.0);
        source(&mut c, "V1", "OE1", &format!("{oe1}"));
        source(&mut c, "V2", "OE2", &format!("{oe2}"));
        let half = c.node("half");
        c.add(Element::vdc("Vh", half, 0, 2.0));
        for k in 1..=8 {
            source(&mut c, &format!("Va{k}"), &format!("A{k}"), if k % 2 == 1 { "5" } else { "0" });
            let y = node(&mut c, &format!("Y{k}"));
            c.add(Element::Resistor { name: format!("R{k}"), a: y, b: half, r: 10e3 });
        }
        let op = dc_op(&c).unwrap();
        for k in 1..=8 {
            let want = if oe1 + oe2 > 0 { 2.0 } else if k % 2 == 1 { 5.0 } else { 0.0 };
            assert!((op.voltage(&format!("p_Y{k}")).unwrap() - want).abs() < 0.05, "Y{k} with {oe1} {oe2}");
        }
    }
}

#[test]
fn the_74hc193_goes_up_and_down() {
    let q = ["QA", "QB", "QC", "QD"];
    let mut c = on("74HC193", 5.0);
    // clear, load 13, five up (13, 14, 15, 0, 1, 2), then four down (1, 0, 15, 14)
    source(&mut c, "Vclr", "CLR", "PWL(0 5 0.5u 5 0.51u 0)");
    source(&mut c, "Vload", "LOAD", "PWL(0 5 1u 5 1.01u 0 1.5u 0 1.51u 5)");
    for (p, v) in [("A", "5"), ("B", "0"), ("C", "5"), ("D", "5")] {
        source(&mut c, &format!("V{p}"), p, v);
    }
    let pulses = |t0: f64, n: usize| -> String {
        let mut s = "PWL(0 5".to_string();
        for k in 0..n {
            let t = t0 + k as f64;
            s += &format!(" {t}u 5 {}u 0 {}u 0 {}u 5", t + 0.01, t + 0.5, t + 0.51);
        }
        s + ")"
    };
    source(&mut c, "Vup", "UP", &pulses(2.0, 5));
    source(&mut c, "Vdn", "DOWN", &pulses(8.0, 4));
    for p in q.iter().chain(&["CO", "BO"]) {
        load(&mut c, p);
    }
    let r = transient(&c, &TranSettings { tstop: 13e-6, tstep: 20e-9, uic: false }).unwrap();
    let n = |t: f64| number(&r, &q, t * 1e-6, 5.0);
    assert_eq!(n(0.8), 0);
    assert_eq!(n(1.8), 13);
    assert_eq!([n(2.4), n(2.9), n(3.9), n(4.9), n(5.9), n(6.9)], [13, 14, 15, 0, 1, 2]);
    assert_eq!([n(8.9), n(9.9), n(10.9), n(11.9)], [1, 0, 15, 14]);
    // the carry follows UP low at 15, the borrow DOWN low at 0
    let low = |p: &str, t: f64| at(&r, p, t * 1e-6) < 2.5;
    assert_eq!([low("CO", 3.3), low("CO", 4.3), low("CO", 4.8)], [false, true, false]);
    assert_eq!([low("BO", 9.3), low("BO", 10.3), low("BO", 10.8)], [false, true, false]);
}

#[test]
fn the_new_4000_counters_and_the_shift_register() {
    for v in [5.0, 12.0] {
        // the 4020: Q1 halves, Q4 is the 16th part, at the falling edges
        let mut c = on("CD4020B", v);
        source(&mut c, "Vclk", "CLK", &format!("PULSE(0 {v} 1u 10n 10n 0.5u 1u)"));
        source(&mut c, "Vr", "RESET", "0");
        for p in ["Q1", "Q4", "Q14"] {
            load(&mut c, p);
        }
        let r = run(&c, 20e-6);
        for (t, n) in [(1.4e-6, 0), (1.9e-6, 1), (2.9e-6, 0), (9.4e-6, 2), (16.4e-6, 3), (17.45e-6, 0)] {
            assert_eq!(number(&r, &["Q1", "Q4"], t, v), n, "at {t} on {v} V");
        }
        // the 4518 counts ten and the 4520 sixteen: A by CLK, B by the falling edge of EN from A's Q4
        for (name, m) in [("CD4518B", 10), ("CD4520B", 16)] {
            let mut c = on(name, v);
            source(&mut c, "Vclk", "CLKA", &format!("PULSE(0 {v} 1u 10n 10n 0.5u 1u)"));
            source(&mut c, "Ven", "ENA", &format!("{v}"));
            for p in ["RESETA", "RESETB", "CLKB"] {
                source(&mut c, &format!("V{p}"), p, "0");
            }
            let (a, b) = (node(&mut c, "Q4A"), node(&mut c, "ENB"));
            c.add(Element::Resistor { name: "Rc".into(), a, b, r: 1.0 });
            let (qa, qb) = (["Q1A", "Q2A", "Q3A", "Q4A"], ["Q1B", "Q2B", "Q3B", "Q4B"]);
            qa.iter().chain(&qb).for_each(|p| load(&mut c, p));
            let r = run(&c, 36e-6);
            for k in 0..35usize {
                let t = (k as f64 + 0.9) * 1e-6;
                assert_eq!((number(&r, &qa, t, v), number(&r, &qb, t, v)), (k % m, k / m), "{name} after {k} on {v} V");
            }
        }
        // the 4026 draws the ten digits, its carry falls at 5 and rises at 10
        let mut c = on("CD4026B", v);
        source(&mut c, "Vclk", "CLOCK", &format!("PULSE(0 {v} 1u 10n 10n 0.5u 1u)"));
        source(&mut c, "Vdei", "DEI", &format!("PWL(0 {v} 12u {v} 12.01u 0)"));
        for p in ["INH", "RESET"] {
            source(&mut c, &format!("V{p}"), p, "0");
        }
        let segs = ["a", "b", "c", "d", "e", "f", "g"];
        segs.iter().chain(&["CO", "DEO", "UCS"]).for_each(|p| load(&mut c, p));
        let r = run(&c, 14e-6);
        let shapes = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
        for k in 0..12usize {
            let t = (k as f64 + 0.95) * 1e-6;
            assert_eq!(number(&r, &segs, t, v), shapes[k % 10], "digit {k} on {v} V");
            assert_eq!(at(&r, "CO", t) > v / 2.0, k % 10 < 5, "carry at {k}");
        }
        assert_eq!(number(&r, &segs, 12.9e-6, v), 0, "dark without DEI");
        assert!(at(&r, "UCS", 13.9e-6) > v / 2.0, "the c segment that DEI does not switch");
        // the 4094: eight bits in, first bit at Q8; the strobe lets them out
        let word = [true, false, true, true, false, false, true, false];
        let mut c = on("CD4094B", v);
        source(&mut c, "Vclk", "CLOCK", &format!("PULSE(0 {v} 1.5u 10n 10n 1u 2u)"));
        let mut d = "PWL(0 0".to_string();
        for (k, b) in word.iter().enumerate() {
            let (t, x) = (0.5 + 2.0 * k as f64, f64::from(u8::from(*b)) * v);
            d += &format!(" {}u {x} {}u {x}", t + 0.02, t + 2.0);
        }
        source(&mut c, "Vd", "DATA", &(d + ")"));
        source(&mut c, "Vs", "STROBE", &format!("PWL(0 {v} 0.2u {v} 0.21u 0 16.2u 0 16.21u {v} 17u {v} 17.01u 0)"));
        source(&mut c, "Voe", "OE", &format!("{v}"));
        let q = ["Q8", "Q7", "Q6", "Q5", "Q4", "Q3", "Q2", "Q1"];
        q.iter().chain(&["QS", "QS'"]).for_each(|p| load(&mut c, p));
        let r = transient(&c, &TranSettings { tstop: 19e-6, tstep: 40e-9, uic: false }).unwrap();
        let want: usize = word.iter().enumerate().map(|(k, b)| usize::from(*b) << k).sum();
        assert_eq!(number(&r, &q, 16.1e-6, v), 0, "nothing before the strobe");
        assert_eq!(number(&r, &q, 16.9e-6, v), want);
        assert_eq!(number(&r, &q, 18.9e-6, v), want, "held after the strobe, whatever the clock does");
        // the eighth stage has the first bit after the eighth edge (15.5 us), QS' only from the falling edge (16.5 us)
        assert_eq!([at(&r, "QS", 16.3e-6) > v / 2.0, at(&r, "QS'", 16.3e-6) > v / 2.0, at(&r, "QS'", 16.9e-6) > v / 2.0], [true, false, true]);
    }
}

/// The on resistances of the tables at 4.5, 6 and 9 V, and nothing through the channels not selected.
#[test]
fn the_74hc_analog_switches_have_the_tables_resistance() {
    let through = |c: &mut Circuit, a: &str, b: &str| -> f64 {
        source(c, "Vs", a, "1");
        let n = node(c, b);
        c.add(Element::Resistor { name: "Rl".into(), a: n, b: 0, r: 1e3 });
        let v = dc_op(c).unwrap().voltage(&format!("p_{b}")).unwrap();
        1e3 * (1.0 / v - 1.0)
    };
    for (v, vee, want) in [(4.5, 0.0, 70.0), (6.0, 0.0, 60.0), (4.5, -4.5, 40.0)] {
        for sel in [0usize, 5, 6] {
            for ch in [sel, (sel + 1) % 8] {
                let mut c = on("74HC4051", v);
                source(&mut c, "Vee", "VEE", &format!("{vee}"));
                source(&mut c, "Ve", "E", "0");
                for k in 0..3 {
                    source(&mut c, &format!("Vs{k}"), &format!("S{k}"), &format!("{}", (sel >> k & 1) as f64 * v));
                }
                let r = through(&mut c, &format!("CH{ch}"), "COM");
                assert!(if ch == sel { (r / want - 1.0).abs() < 0.02 } else { r > 1e8 }, "{v} {vee} CH{ch} with {sel}: {r}");
            }
        }
    }
    for (v, want) in [(4.5, 25.0), (6.0, 20.0), (9.0, 15.0)] {
        for u in 1..=4 {
            for e in [0.0, v] {
                let mut c = on("74HC4066D", v);
                source(&mut c, "Ve", &format!("{u}E"), &format!("{e}"));
                let r = through(&mut c, &format!("{u}Z"), &format!("{u}Y"));
                assert!(if e > 0.0 { (r / want - 1.0).abs() < 0.02 } else { r > 1e8 }, "{v} switch {u}: {r}");
            }
        }
    }
}

/// The 74HC30, the 74HC85 (every pair of numbers, and its cascade), the 74HC147 and the single gates.
#[test]
fn the_wide_gate_the_comparator_and_the_encoder() {
    let set = |c: &mut Circuit, pin: &str, high: bool, v: f64| source(c, &format!("V{pin}"), pin, &format!("{}", if high { v } else { 0.0 }));
    for word in [0xffusize, 0xfe, 0x7f, 0xef, 0] {
        let mut c = on("74HC30", 5.0);
        for (k, p) in ["A", "B", "C", "D", "E", "F", "G", "H"].iter().enumerate() {
            set(&mut c, p, word >> k & 1 == 1, 5.0);
        }
        load(&mut c, "Y");
        assert_eq!(dc_op(&c).unwrap().voltage("p_Y").unwrap() > 2.5, word != 0xff, "{word:x}");
    }
    for (a, b, casc) in (0..16).flat_map(|a| [0usize, 5, 9, 15].map(|b| (a, b, 0b010))).chain((0..8).flat_map(|k| [(7, 7, k), (8, 7, k)])) {
        let mut c = on("74HC85", 5.0);
        for k in 0..4 {
            set(&mut c, &format!("A{k}"), a >> k & 1 == 1, 5.0);
            set(&mut c, &format!("B{k}"), b >> k & 1 == 1, 5.0);
        }
        // greater, equal, less of the stage before
        for (k, p) in ["A>BIN", "A=BIN", "A<BIN"].iter().enumerate() {
            set(&mut c, p, casc >> k & 1 == 1, 5.0);
        }
        ["A>B", "A=B", "A<B"].iter().for_each(|p| load(&mut c, p));
        let op = dc_op(&c).unwrap();
        let got = ["A>B", "A=B", "A<B"].map(|p| op.voltage(&format!("p_{p}")).unwrap() > 2.5);
        let (g, e, l) = (casc & 1 == 1, casc & 2 == 2, casc & 4 == 4);
        let want = if a == b { [!l && !e, e, !g && !e] } else { [a > b, false, a < b] };
        assert_eq!(got, want, "{a} {b} {casc:03b}");
    }
    for (low, want) in [(0usize, 0usize), (1 << 1, 1), (1 << 9, 9), (1 << 3 | 1 << 7, 7), (1 << 8 | 1 << 1, 8)] {
        let mut c = on("74HC147", 5.0);
        (1..=9).for_each(|k| set(&mut c, &format!("I{k}"), low >> k & 1 == 0, 5.0));
        let y = ["Y0", "Y1", "Y2", "Y3"];
        y.iter().for_each(|p| load(&mut c, p));
        let op = dc_op(&c).unwrap();
        let n: usize = y.iter().enumerate().map(|(k, p)| usize::from(op.voltage(&format!("p_{p}")).unwrap() < 2.5) << k).sum();
        assert_eq!(n, want, "{low:b}");
    }
    for (a, b) in [(0.0, 5.0), (5.0, 5.0)] {
        let mut c = on("SN74LVC1G08DBVR", 3.3);
        source(&mut c, "Va", "A", &format!("{a}"));
        source(&mut c, "Vb", "B", &format!("{b}"));
        load(&mut c, "Y");
        let y = dc_op(&c).unwrap().voltage("p_Y").unwrap();
        assert!((y - if a > 0.0 { 3.3 } else { 0.0 }).abs() < 0.01, "5 V in on 3.3 V: {y}");
    }
    let mut c = on("SN74LVC1G14DBVR", 3.0);
    source(&mut c, "Va", "A", "PWL(0 0 1m 3 2m 0)");
    load(&mut c, "Y");
    let r = run(&c, 2e-3);
    let x = &r.signal("V(p_Y)").unwrap().values;
    let (f, u) = ((1..x.len()).find(|&k| x[k] < 1.5 && x[k - 1] >= 1.5).unwrap(), (1..x.len()).find(|&k| x[k] > 1.5 && x[k - 1] <= 1.5).unwrap());
    assert!((3e3 * r.time[f] - 1.685).abs() < 0.03 && (6.0 - 3e3 * r.time[u] - 0.99).abs() < 0.03, "{} {}", r.time[f], r.time[u]);
    // the wide buffer brings 5 V down to 3.3 V, B to A with DIR low
    let mut c = on("SN74LVC245AN", 3.3);
    for (p, v) in [("DIR", 0.0), ("OE", 0.0), ("B1", 5.0), ("B8", 0.0)] {
        source(&mut c, &format!("V{p}"), p, &format!("{v}"));
    }
    ["A1", "A8"].iter().for_each(|p| load(&mut c, p));
    let op = dc_op(&c).unwrap();
    assert!((op.voltage("p_A1").unwrap() - 3.3).abs() < 0.01 && op.voltage("p_A8").unwrap() < 0.01);
}

/// The single gates in SOT-23-5: their truth tables on 3.3 V with 5 V at the inputs, the open drain pulled up to another supply, the
/// 3-state buffer let go, the Schmitt trigger's two thresholds, and the flip-flop dividing by two.
#[test]
fn the_single_gates_do_what_their_names_say() {
    let set = |c: &mut Circuit, p: &str, on: bool, v: f64| source(c, &format!("V{p}"), p, &format!("{}", if on { v } else { 0.0 }));
    let high = |c: &Circuit, p: &str| dc_op(c).unwrap().voltage(&format!("p_{p}")).unwrap();
    let truth: [(&str, fn(bool, bool) -> bool); 5] = [("00", |a, b| !(a && b)), ("02", |a, b| !(a || b)), ("08", |a, b| a && b), ("32", |a, b| a || b), ("86", |a, b| a != b)];
    for (k, f) in truth {
        for (a, b) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut c = on(&format!("SN74LVC1G{k}DBVR"), 3.3);
            set(&mut c, "A", a, 5.0);
            set(&mut c, "B", b, 5.0);
            load(&mut c, "Y");
            let y = high(&c, "Y");
            assert!((y - if f(a, b) { 3.3 } else { 0.0 }).abs() < 0.01, "1G{k} {a} {b}: {y}");
        }
    }
    for (k, invert) in [("04", true), ("14", true), ("17", false)] {
        for a in [false, true] {
            let mut c = on(&format!("SN74LVC1G{k}DBVR"), 3.3);
            set(&mut c, "A", a, 5.0);
            load(&mut c, "Y");
            assert_eq!(high(&c, "Y") > 1.65, a != invert, "1G{k} {a}");
        }
    }
    // the open drain on 3.3 V with its output pulled up to 5 V
    for a in [false, true] {
        let mut c = on("SN74LVC1G07DBVR", 3.3);
        set(&mut c, "A", a, 3.3);
        source(&mut c, "Vp", "UP", "5");
        let (u, y) = (node(&mut c, "UP"), node(&mut c, "Y"));
        c.add(Element::Resistor { name: "Rp".into(), a: u, b: y, r: 4700.0 });
        let v = high(&c, "Y");
        assert!((v - if a { 5.0 } else { 0.0 }).abs() < 0.05, "1G07 {a}: {v}");
    }
    // OE high: the output is where a divider puts it
    for (oe, want) in [(false, 3.3), (true, 1.65)] {
        let mut c = on("SN74LVC1G125DBVR", 3.3);
        set(&mut c, "OE", oe, 3.3);
        set(&mut c, "A", true, 3.3);
        let (v, y) = (node(&mut c, "VCC"), node(&mut c, "Y"));
        c.add(Element::Resistor { name: "Ra".into(), a: v, b: y, r: 1e4 });
        c.add(Element::Resistor { name: "Rb".into(), a: y, b: 0, r: 1e4 });
        let got = high(&c, "Y");
        assert!((got - want).abs() < 0.02, "1G125 OE {oe}: {got}");
    }
    let mut c = on("SN74LVC1G17DBVR", 3.0);
    source(&mut c, "Va", "A", "PWL(0 0 1m 3 2m 0)");
    load(&mut c, "Y");
    let r = run(&c, 2e-3);
    let x = &r.signal("V(p_Y)").unwrap().values;
    let (u, f) = ((1..x.len()).find(|&k| x[k] > 1.5 && x[k - 1] <= 1.5).unwrap(), (1..x.len()).find(|&k| x[k] < 1.5 && x[k - 1] >= 1.5).unwrap());
    assert!((3e3 * r.time[u] - 1.70).abs() < 0.03 && (6.0 - 3e3 * r.time[f] - 1.045).abs() < 0.03, "{} {}", r.time[u], r.time[f]);
    // Q through the inverter back to D: half the clock's frequency
    let mut c = on("SN74LVC1G79DBVR", 3.3);
    source(&mut c, "Vc", "CLK", "PULSE(0 3.3 1u 5n 5n 0.5u 1u)");
    load(&mut c, "Q");
    crate::test_kit::place(&mut c, &crate::test_kit::part("SN74LVC1G04DBVR"), "U2", &[("2", "p_Q"), ("3", "GND"), ("4", "p_D"), ("5", "p_VCC")]);
    let r = run(&c, 8.5e-6);
    let x = &r.signal("V(p_Q)").unwrap().values;
    assert_eq!((1..x.len()).filter(|&k| x[k] > 1.65 && x[k - 1] <= 1.65).count(), 4, "four rises in eight clocks");
}

/// The CD4029 up and down, in tens and sixteens, its preset and its carry.
#[test]
fn the_cd4029_counts_both_ways() {
    let q = ["Q1", "Q2", "Q3", "Q4"];
    for (binary, up, from) in [(true, true, 13usize), (false, true, 7), (true, false, 2), (false, false, 2)] {
        let v = 9.0;
        let mut c = on("CD4029B", v);
        source(&mut c, "Vclk", "CLK", &format!("PULSE(0 {v} 2u 10n 10n 1u 2u)"));
        source(&mut c, "Vpe", "PE", &format!("PWL(0 {v} 1u {v} 1.01u 0)"));
        for (p, h) in [("B/D", binary), ("U/D", up), ("CI", false)] {
            source(&mut c, &format!("V{p}"), p, &format!("{}", f64::from(u8::from(h)) * v));
        }
        for k in 0..4 {
            source(&mut c, &format!("Vj{k}"), &format!("J{}", k + 1), &format!("{}", (from >> k & 1) as f64 * v));
        }
        q.iter().chain(&["CO"]).for_each(|p| load(&mut c, p));
        let r = run(&c, 16e-6);
        let m = if binary { 16 } else { 10 };
        for k in 0..7usize {
            let t = (1.9 + 2.0 * k as f64) * 1e-6;
            let want = if up { (from + k) % m } else { (from + m - k % m) % m };
            assert_eq!(number(&r, &q, t, v), want, "binary {binary} up {up} after {k}");
            assert_eq!(at(&r, "CO", t) < v / 2.0, want == if up { m - 1 } else { 0 }, "carry at {want}");
        }
    }
}

/// The one-shots: 0.45 R C for the 74HC123 and R C for the CD14538B, longer when triggered again, cut short by the reset.
#[test]
fn the_one_shots_keep_their_time() {
    for (name, trig, rest, reset, want) in [
        ("74HC123", "1B", vec![("1A", 0.0), ("2A", 5.0), ("2B", 0.0), ("2R", 0.0)], "1R", 45e-6),
        ("CD14538B", "1+TR", vec![("1-TR", 5.0), ("2+TR", 0.0), ("2-TR", 5.0), ("2RESET", 0.0)], "1RESET", 100e-6),
    ] {
        for (again, cut) in [(false, false), (true, false), (false, true)] {
            let mut c = on(name, 5.0);
            // again after 30 us; the reset after 20 us
            source(&mut c, "Vt", trig, if again { "PWL(0 0 50u 0 50.05u 5 60u 5 60.05u 0 80u 0 80.05u 5)" } else { "PWL(0 0 50u 0 50.05u 5)" });
            source(&mut c, "Vr", reset, if cut { "PWL(0 5 70u 5 70.05u 0)" } else { "5" });
            for (p, v) in &rest {
                source(&mut c, &format!("V{p}"), p, &format!("{v}"));
            }
            for u in ["1", "2"] {
                let (rc, cx) = (node(&mut c, &format!("{u}RXCX")), node(&mut c, &format!("{u}CX")));
                let top = node(&mut c, if name.starts_with('C') { "VDD" } else { "VCC" });
                c.add(Element::Resistor { name: format!("Rx{u}"), a: top, b: rc, r: 10e3 });
                c.add(Element::Capacitor { name: format!("Cx{u}"), a: rc, b: cx, c: 10e-9 });
            }
            ["1Q", "1QB", "2Q"].iter().for_each(|p| load(&mut c, p));
            let r = transient(&c, &TranSettings { tstop: 260e-6, tstep: 0.2e-6, uic: false }).unwrap();
            let x = &r.signal("V(p_1Q)").unwrap().values;
            let up = (1..x.len()).find(|&k| x[k - 1] < 2.5 && x[k] >= 2.5).unwrap();
            let down = (1..x.len()).rfind(|&k| x[k - 1] >= 2.5 && x[k] < 2.5).unwrap();
            let (start, width) = (r.time[up], r.time[down] - r.time[up]);
            let want = if cut { 20e-6 } else if again { want + 30e-6 } else { want };
            assert!((start - 50e-6).abs() < 1e-6 && (width / want - 1.0).abs() < 0.03, "{name} again {again} cut {cut}: {start} {width}");
            assert!(at(&r, "2Q", 200e-6) < 0.1 && at(&r, "1QB", 200e-6) > 4.9);
        }
    }
}

/// The isolated parts with the two grounds 100 V apart: each side's levels on its own supply.
#[test]
fn the_isolators_carry_the_levels_across() {
    let lift = |c: &mut Circuit, v1: f64, v2: f64| {
        for (g, s, v, at) in [("GND1", "VCC1", v1, 0.0), ("GND2", "VCC2", v2, 100.0)] {
            let (g, s) = (node(c, g), node(c, s));
            c.add(Element::vdc(&format!("Vg{s}"), g, 0, at));
            c.add(Element::vdc(&format!("Vs{s}"), s, g, v));
        }
    };
    let drive = |c: &mut Circuit, pin: &str, gnd: &str, v: f64| {
        let (p, g) = (node(c, pin), node(c, gnd));
        c.add(Element::vdc(&format!("V{pin}"), p, g, v));
    };
    for (a, b) in [(0.0, 3.3), (5.0, 0.0)] {
        let mut c = Circuit::new();
        place(&mut c, "ISO7721DR");
        lift(&mut c, 3.3, 5.0);
        drive(&mut c, "INA", "GND2", a);
        drive(&mut c, "INB", "GND1", b);
        let op = dc_op(&c).unwrap();
        let v = |p: &str| op.voltage(&format!("p_{p}")).unwrap();
        assert!((v("OUTA") - if a > 1.0 { 3.3 } else { 0.0 }).abs() < 0.05 && (v("OUTB") - 100.0 - if b > 1.0 { 5.0 } else { 0.0 }).abs() < 0.05, "{} {}", v("OUTA"), v("OUTB"));
    }
    for txd in [0.0, 5.0] {
        let mut c = Circuit::new();
        place(&mut c, "ISO1050DWR");
        lift(&mut c, 5.0, 5.0);
        drive(&mut c, "TXD", "GND1", txd);
        let (h, l) = (node(&mut c, "CANH"), node(&mut c, "CANL"));
        c.add(Element::Resistor { name: "Rt".into(), a: h, b: l, r: 60.0 });
        let op = dc_op(&c).unwrap();
        let v = |p: &str| op.voltage(&format!("p_{p}")).unwrap();
        if txd < 1.0 {
            assert!((v("CANH") - 103.5).abs() < 0.1 && (v("CANL") - 101.2).abs() < 0.1 && v("RXD") < 0.1, "{} {} {}", v("CANH"), v("CANL"), v("RXD"));
        } else {
            assert!((v("CANH") - 102.3).abs() < 0.05 && (v("CANH") - v("CANL")).abs() < 0.01 && v("RXD") > 4.9);
        }
    }
}
