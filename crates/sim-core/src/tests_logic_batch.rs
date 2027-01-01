//! The 74HC and 4000 parts and the single switches of 2027-01-02: every one against its function table.

use crate::tests_logic_ics::{at, load, node, place, source, supply};
use crate::*;

fn on(name: &str, v: f64) -> Circuit {
    let mut c = Circuit::new();
    let def = place(&mut c, name);
    if def.pins.iter().any(|p| p.name == "VDD") {
        let (d, s) = (node(&mut c, "VDD"), node(&mut c, "VSS"));
        c.add(Element::vdc("Vdd", d, 0, v));
        c.add(Element::Resistor { name: "Rg".into(), a: s, b: 0, r: 1e-3 });
    } else if def.pins.iter().any(|p| p.name == "VSS") {
        let (d, s) = (node(&mut c, "VCC"), node(&mut c, "VSS"));
        c.add(Element::vdc("Vcc", d, 0, v));
        c.add(Element::Resistor { name: "Rg".into(), a: s, b: 0, r: 1e-3 });
    } else {
        supply(&mut c, v);
    }
    c
}

/// What `outs` read (bit 0 first) at the operating point with `ins` held; outputs half way (let go) count in the second number.
fn settle(name: &str, v: f64, ins: &[(&str, bool)], outs: &[&str]) -> (usize, usize) {
    let mut c = on(name, v);
    for (p, high) in ins {
        source(&mut c, &format!("V_{p}"), p, &format!("{}", if *high { v } else { 0.0 }));
    }
    let half = c.node("half");
    c.add(Element::vdc("Vhalf", half, 0, v / 2.0));
    for p in outs {
        let n = node(&mut c, p);
        c.add(Element::Resistor { name: format!("R_{p}"), a: n, b: half, r: 1e6 });
    }
    let op = dc_op(&c).unwrap();
    let at = |p: &&str| op.voltage(&format!("p_{p}")).unwrap();
    (outs.iter().enumerate().map(|(k, p)| usize::from(at(p) > 0.9 * v) << k).sum(), outs.iter().enumerate().map(|(k, p)| usize::from((at(p) - v / 2.0).abs() < 0.1 * v) << k).sum())
}

fn bits<'a>(names: &[&'a str], word: usize) -> Vec<(&'a str, bool)> {
    names.iter().enumerate().map(|(k, n)| (*n, word >> k & 1 == 1)).collect()
}

#[test]
fn the_decoders_and_the_encoder() {
    let y16: Vec<String> = (0..16).map(|k| format!("Y{k}")).collect();
    let y16: Vec<&str> = y16.iter().map(String::as_str).collect();
    for w in 0..16 {
        let a = bits(&["A0", "A1", "A2", "A3"], w);
        assert_eq!(settle("74HC154", 5.0, &[&a[..], &[("E1", false), ("E2", false)]].concat(), &y16).0, 0xffff & !(1 << w), "{w}");
        let b = bits(&["A", "B", "C", "D"], w);
        assert_eq!(settle("CD4028B", 9.0, &b, &["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]).0, if w < 10 { 1 << w } else { 0 }, "{w}");
    }
    assert_eq!(settle("74HC154", 5.0, &[("A0", true), ("A1", false), ("A2", false), ("A3", false), ("E1", false), ("E2", true)], &y16).0, 0xffff);
    for w in 0..8 {
        let a = bits(&["A0", "A1", "A2"], w);
        assert_eq!(settle("74HC238", 5.0, &[&a[..], &[("G0", false), ("G1", false), ("G2", true)]].concat(), &y16[..8]).0, 1 << w);
        assert_eq!(settle("74HC238", 5.0, &[&a[..], &[("G0", false), ("G1", false), ("G2", false)]].concat(), &y16[..8]).0, 0);
    }
    // the highest line that is low wins; GS tells line 0 from none
    let lines = ["0", "1", "2", "3", "4", "5", "6", "7"];
    for (w, a, gs, eo) in [(0xff, 7, 1, 0), (0xfe, 7, 0, 1), (0xdb, 2, 0, 1), (0x7f, 0, 0, 1), (0x00, 0, 0, 1)] {
        let i = [&bits(&lines, w)[..], &[("EI", false)]].concat();
        assert_eq!(settle("74HC148", 5.0, &i, &["A0", "A1", "A2", "GS", "EO"]).0, a | gs << 3 | eo << 4, "{w:x}");
    }
    assert_eq!(settle("74HC148", 5.0, &[&bits(&lines, 0)[..], &[("EI", true)]].concat(), &["A0", "A1", "A2", "GS", "EO"]).0, 31);
    // segments a to g: 0, 2, 6 (no top bar), 9 (no bottom bar), 12 (dark), the lamp test, the blanking
    for (n, bl, lt, want) in [(0, 1, 1, 0x3f), (2, 1, 1, 0x5b), (6, 1, 1, 0x7c), (9, 1, 1, 0x67), (12, 1, 1, 0), (3, 1, 0, 0x7f), (3, 0, 1, 0)] {
        let i = [&bits(&["D0", "D1", "D2", "D3"], n)[..], &[("BL", bl == 1), ("LT", lt == 1), ("LE", false)]].concat();
        assert_eq!(settle("74HC4511", 5.0, &i, &["a", "b", "c", "d", "e", "f", "g"]).0, want, "{n} {bl} {lt}");
    }
}

#[test]
fn the_buffers_the_selector_and_the_comparator() {
    for (off1, off2) in [(false, false), (true, false), (false, true)] {
        let en = [("1OE", off1), ("2OE", off2)];
        let a = ["1A1", "1A2", "1A3", "1A4", "2A1", "2A2", "2A3", "2A4"];
        let y = ["1Y1", "1Y2", "1Y3", "1Y4", "2Y1", "2Y2", "2Y3", "2Y4"];
        let on = if off1 { 0 } else { 0x0f } | if off2 { 0 } else { 0xf0 };
        assert_eq!(settle("74HC240", 5.0, &[&bits(&a, 0x35)[..], &en].concat(), &y), (!0x35 & on, !on & 0xff));
        assert_eq!(settle("74HC367", 5.0, &[&bits(&a[..6], 0x25)[..], &en].concat(), &y[..6]), (0x25 & on, !on & 0x3f));
    }
    let (i0, i1, y) = (["1I0", "2I0", "3I0", "4I0"], ["1I1", "2I1", "3I1", "4I1"], ["1Y", "2Y", "3Y", "4Y"]);
    for (s, oe, want) in [(false, false, (0b0101, 0)), (true, false, (0b0011, 0)), (true, true, (0, 15))] {
        assert_eq!(settle("74HC257", 5.0, &[&bits(&i0, 0b0101)[..], &bits(&i1, 0b0011), &[("S", s), ("OE", oe)]].concat(), &y), want);
    }
    let (a, b) = (["A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7"], ["B0", "B1", "B2", "B3", "B4", "B5", "B6", "B7"]);
    for (x, z, e, y) in [(0xa5, 0xa5, false, 0), (0xa5, 0xa4, false, 1), (0xa5, 0x25, false, 1), (0xa5, 0xa5, true, 1)] {
        assert_eq!(settle("74HC688", 5.0, &[&bits(&a, x)[..], &bits(&b, z), &[("E", e)]].concat(), &["Y"]).0, y, "{x:x} {z:x} {e}");
    }
    // a 9 V signal into a CD4050B on 5 V comes out as 5 V, turned over by the CD4049UB
    for (name, high) in [("CD4050B", true), ("CD4049UB", false)] {
        let mut c = on(name, 5.0);
        source(&mut c, "Va", "1A", "9");
        load(&mut c, "1Y");
        assert!((dc_op(&c).unwrap().voltage("p_1Y").unwrap() - if high { 5.0 } else { 0.0 }).abs() < 0.1, "{name}");
    }
}

/// A source that is at `v` in the slots (1 us each) whose bit in `word` is set (slot 0 first), with 10 ns edges.
fn slots(c: &mut Circuit, pin: &str, v: f64, word: u64, n: usize) {
    let mut s = format!("PWL(0 {}", if word & 1 == 1 { v } else { 0.0 });
    for k in 1..n {
        let (a, b) = (word >> (k - 1) & 1, word >> k & 1);
        if a != b {
            s += &format!(" {k}u {} {}u {}", a as f64 * v, k as f64 + 0.01, b as f64 * v);
        }
    }
    source(c, &format!("V_{pin}"), pin, &(s + ")"));
}

fn run(c: &Circuit, us: f64) -> TranResult {
    transient(c, &TranSettings { tstop: us * 1e-6, tstep: 20e-9, uic: false }).unwrap()
}

fn read(r: &TranResult, pins: &[&str], us: f64, v: f64) -> usize {
    pins.iter().enumerate().map(|(k, p)| usize::from(at(r, p, us * 1e-6) > v / 2.0) << k).sum()
}

#[test]
fn the_registers_take_hold_and_let_go() {
    let d: Vec<String> = (0..8).map(|k| format!("D{k}")).collect();
    let q: Vec<String> = (0..8).map(|k| format!("Q{k}")).collect();
    let (d, q): (Vec<&str>, Vec<&str>) = (d.iter().map(String::as_str).collect(), q.iter().map(String::as_str).collect());
    // edges at 1 and 3 us; the word is 0x2d to 2 us, its opposite after; the 74HC174 is cleared at 5 us
    for (name, n) in [("74HC174", 6), ("74HC374", 8)] {
        let mut c = on(name, 5.0);
        slots(&mut c, "CP", 5.0, 0b001010, 6);
        for (k, p) in d.iter().enumerate().take(n) {
            slots(&mut c, p, 5.0, if 0x2d >> k & 1 == 1 { 0b000011 } else { 0b111100 }, 6);
            load(&mut c, q[k]);
        }
        let all = (1 << n) - 1;
        if name == "74HC174" { slots(&mut c, "MR", 5.0, 0b011111, 6) } else { slots(&mut c, "OE", 5.0, 0b100000, 6) }
        let r = run(&c, 6.0);
        assert_eq!([0.5, 1.5, 2.5, 3.5, 5.5].map(|t| read(&r, &q[..n], t, 5.0)), [0, 0x2d, 0x2d, !0x2d & all, 0], "{name}");
    }
    // the latch: open to 2 us, then it holds what it had
    let mut c = on("74HC573", 5.0);
    slots(&mut c, "LE", 5.0, 0b0011, 4);
    slots(&mut c, "OE", 5.0, 0, 4);
    for (k, word) in [0b0001u64, 0b1110, 0b0010, 0b1101].iter().enumerate() {
        slots(&mut c, &format!("{}D", k + 1), 5.0, *word, 4);
        load(&mut c, &format!("{}Q", k + 1));
    }
    let r = run(&c, 4.0);
    assert_eq!([0.5, 1.5, 2.5, 3.5].map(|t| read(&r, &["1Q", "2Q", "3Q", "4Q"], t, 5.0)), [0b1001, 0b0110, 0b0110, 0b0110]);
    // the addressed latch: 1 into number 5, 1 into number 2, 0 into number 5, all clear
    let mut c = on("74HC259", 5.0);
    for (p, w) in [("S0", 0b00000011), ("S1", 0b00001100), ("S2", 0b00110011), ("D", 0b00001111u64), ("G", 0b01010101), ("CLR", 0b00111111)] {
        slots(&mut c, p, 5.0, w, 8);
    }
    q.iter().for_each(|p| load(&mut c, p));
    let r = run(&c, 8.0);
    assert_eq!([2.5, 4.5, 5.9, 6.5].map(|t| read(&r, &q, t, 5.0)), [1 << 5, 1 << 5 | 1 << 2, 1 << 2 | 1 << 5, 0].map(|x: usize| x), "before number 4 changes nothing");
}

#[test]
fn the_shift_registers() {
    // P8 first, then P7 ...; loaded while P/S is high (the CD4014B at the edge at 1 us, the CD4021B at once)
    for (name, early) in [("CD4021B", 0), ("CD4014B", 1)] {
        let mut c = on(name, 5.0);
        slots(&mut c, "P/S", 5.0, 0b11, 20);
        slots(&mut c, "CLK", 5.0, 0b1010_1010_1010_1010_1010, 20);
        slots(&mut c, "SER", 5.0, 0, 20);
        let word = 0b1011_0010usize;
        for k in 1..=8 {
            source(&mut c, &format!("Vp{k}"), &format!("P{k}"), if word >> (k - 1) & 1 == 1 { "5" } else { "0" });
        }
        load(&mut c, "Q8");
        let r = run(&c, 20.0);
        if early == 0 {
            assert_eq!(read(&r, &["Q8"], 0.8, 5.0), 1, "{name} loads without the clock");
        }
        // Q8 after the loads and after each of the seven shifts (edges at 3, 5, ... us)
        let got: Vec<usize> = (0..9).map(|k| read(&r, &["Q8"], 2.5 + 2.0 * k as f64, 5.0)).collect();
        let want: Vec<usize> = (0..8).rev().map(|k| word >> k & 1).chain([0]).collect();
        assert_eq!(got, want, "{name}");
    }
    // the 74HC594: eight bits in, to the outputs at RCLK, cleared by RCLR alone
    let mut c = on("74HC594", 5.0);
    slots(&mut c, "SRCLK", 5.0, 0b0000_1010_1010_1010_1010, 22);
    slots(&mut c, "SER", 5.0, 0b0000_1100_0011_0011_1100, 22);
    slots(&mut c, "RCLK", 5.0, 1 << 17, 22);
    slots(&mut c, "RCLR", 5.0, 0b001111_1111_1111_1111_1110, 22);
    source(&mut c, "Vc", "SRCLR", "5");
    let q = ["QA", "QB", "QC", "QD", "QE", "QF", "QG", "QH"];
    q.iter().chain(&["QH'"]).for_each(|p| load(&mut c, p));
    let r = run(&c, 22.0);
    assert_eq!([16.5, 18.5, 20.5].map(|t| read(&r, &q, t, 5.0)), [0, 0b0110_1001, 0], "the last bit in is at QA");
    assert_eq!(read(&r, &["QH'"], 20.5, 5.0), 0);
}

#[test]
fn the_counters_and_the_jk() {
    // every tap of the ripple counters after 150 edges
    for (name, taps, clk, rst, v) in [("CD4040B", vec![1, 2, 3, 4, 5, 6, 7, 8], "CLK", "RESET", 9.0), ("CD4024B", vec![1, 2, 3, 4, 5, 6, 7], "CLK", "RESET", 9.0), ("74HC4060", vec![4, 5, 6, 7, 8], "PI", "MR", 5.0)] {
        let mut c = on(name, v);
        source(&mut c, "Vck", clk, &format!("PULSE(0 {v} 2u 20n 20n 1u 2u)"));
        source(&mut c, "Vrst", rst, &format!("PWL(0 {v} 0.5u {v} 0.52u 0)"));
        let pins: Vec<String> = taps.iter().map(|k| format!("Q{k}")).collect();
        let pins: Vec<&str> = pins.iter().map(String::as_str).collect();
        pins.iter().for_each(|p| load(&mut c, p));
        let r = transient(&c, &TranSettings { tstop: 305e-6, tstep: 0.2e-6, uic: false }).unwrap();
        for n in [0usize, 7, 64, 100, 150] {
            let t = 2.9 + 2.0 * n as f64;
            let want = pins.iter().zip(&taps).enumerate().map(|(k, (_, tap))| (n >> (tap - 1) & 1) << k).sum::<usize>();
            assert_eq!(read(&r, &pins, t, v), want, "{name} after {n}");
        }
    }
    // the 74HC390 wired for BCD: 0 to 9 and round
    let mut c = on("74HC390", 5.0);
    source(&mut c, "Vck", "1CLKA", "PULSE(0 5 2u 20n 20n 1u 2u)");
    source(&mut c, "Vclr", "1CLR", "PWL(0 5 0.5u 5 0.52u 0)");
    let (a, b) = (node(&mut c, "1QA"), node(&mut c, "1CLKB"));
    c.add(Element::Resistor { name: "Rab".into(), a, b, r: 1.0 });
    let q = ["1QA", "1QB", "1QC", "1QD"];
    q.iter().for_each(|p| load(&mut c, p));
    let r = transient(&c, &TranSettings { tstop: 26e-6, tstep: 20e-9, uic: false }).unwrap();
    for n in 0..12usize {
        assert_eq!(read(&r, &q, 2.9 + 2.0 * n as f64, 5.0), n % 10, "after {n}");
    }
    // the CD4027B: set by SET, toggled, reset by K, set by J
    let mut c = on("CD4027B", 5.0);
    for (p, w) in [("1CLK", 0b1010_1000u64), ("1J", 0b1100_1111), ("1K", 0b0011_1111), ("1SET", 0b0000_0001), ("1RESET", 0)] {
        slots(&mut c, p, 5.0, w, 8);
    }
    load(&mut c, "1Q");
    load(&mut c, "1QB");
    let r = run(&c, 8.0);
    assert_eq!([0.9, 2.5, 3.9, 5.9, 7.9].map(|t| read(&r, &["1Q", "1QB"], t, 5.0)), [1, 1, 2, 2, 1]);
}

#[test]
fn the_one_shot_and_the_switches() {
    let mut c = on("74HC4538", 5.0);
    source(&mut c, "Va", "1A", "PWL(0 0 50u 0 50.1u 5 60u 5 60.1u 0)");
    source(&mut c, "Vb", "1B", "5");
    source(&mut c, "Vr", "1R", "5");
    let (cx, rx, vcc) = (node(&mut c, "1CX"), node(&mut c, "1RXCX"), node(&mut c, "VCC"));
    c.add(Element::Resistor { name: "RX".into(), a: rx, b: vcc, r: 10e3 });
    c.add(Element::Capacitor { name: "CX".into(), a: cx, b: rx, c: 10e-9 });
    load(&mut c, "1Q");
    let r = transient(&c, &TranSettings { tstop: 200e-6, tstep: 0.2e-6, uic: false }).unwrap();
    let high: Vec<f64> = r.time.iter().copied().filter(|t| at(&r, "1Q", *t) > 2.5 && *t > 45e-6).collect();
    let w = high.last().unwrap() - high[0];
    assert!((w / 70e-6 - 1.0).abs() < 0.05, "0.7 x 10 k x 10 nF: {w:e}");
    // the switches: 1 kohm from 2 V through them
    for (name, a, outs, ctl) in [("SN74LVC1G66DBVR", "A", vec!["B"], "C"), ("SN74LVC1G3157DBVR", "A", vec!["B1", "B2"], "S")] {
        for high in [false, true] {
            let mut c = on(name, 4.5);
            source(&mut c, "Vin", a, "2");
            source(&mut c, "Vctl", ctl, if high { "4.5" } else { "0" });
            outs.iter().for_each(|p| load(&mut c, p));
            for p in &outs {
                let n = node(&mut c, p);
                c.add(Element::Resistor { name: format!("Rx{p}"), a: n, b: 0, r: 100.0 });
            }
            let op = dc_op(&c).unwrap();
            let through: Vec<bool> = outs.iter().map(|p| op.voltage(&format!("p_{p}")).unwrap() > 1.8).collect();
            assert_eq!(through, if outs.len() == 1 { vec![high] } else { vec![!high, high] }, "{name}");
        }
    }
}
