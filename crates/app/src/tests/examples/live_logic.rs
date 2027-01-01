//! The logic samples: the gates drawn from transistors, and those run live (switches, lights, counters).

use super::*;

/// Generates docs/examples/logic_basics.schjson for the logic IC lesson: a slow triangle wave (0 - 5 V in 5 ms) with 0.4 V of 50 kHz
/// noise on top (V1 + V2) goes to a 74HC04 inverter (U1, gate 1) and a 74HC14 Schmitt inverter (U2, gate 1); gate 2 of U1 has its
/// input on GND and drives an LED through R1 = 330 ohm: `cargo test -p app write_logic_basics_example -- --ignored`
#[test]
#[ignore]
fn write_logic_basics_example() {
    let root = examples_dir();
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let (hc04, hc14) = (find("74HC04"), find("74HC14"));
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "PULSE(0 5 0 5m 5m 0 10m)".into();
    label(&mut s, v1, "+", "RAMP");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (0, 24), 0);
    s.components[v2].value = "SIN(0 0.4 50k)".into();
    label(&mut s, v2, "+", "IN");
    label(&mut s, v2, "-", "RAMP");
    let v3 = s.add(Kind::VSource, (0, 48), 0);
    s.components[v3].value = "5".into();
    label(&mut s, v3, "+", "VCC");
    label(&mut s, v3, "-", "GND");
    // U1: 74HC04, gate 1 = the input under test, gate 2 = the LED driver; pins 1A 1Y 2A 2Y 3A 3Y GND 4Y 4A 5Y 5A 6Y 6A VCC
    let u1 = s.add_custom(one_block(hc04.symbol()), &hc04.default_value(), &hc04.footprint_name(), (40, 0), 0);
    for (pin, net) in [("1", "IN"), ("2", "OUT1"), ("3", "GND"), ("4", "DRV"), ("5", "GND"), ("7", "GND"), ("9", "GND"), ("11", "GND"), ("13", "GND"), ("14", "VCC")] {
        label(&mut s, u1, pin, net);
    }
    let u2 = s.add_custom(one_block(hc14.symbol()), &hc14.default_value(), &hc14.footprint_name(), (40, 50), 0);
    for (pin, net) in [("1", "IN"), ("2", "OUT2"), ("3", "GND"), ("5", "GND"), ("7", "GND"), ("9", "GND"), ("11", "GND"), ("13", "GND"), ("14", "VCC")] {
        label(&mut s, u2, pin, net);
    }
    let r1 = s.add(Kind::Resistor, (75, 0), 1);
    s.components[r1].value = "330".into();
    label(&mut s, r1, "1", "DRV");
    label(&mut s, r1, "2", "LEDA");
    let d1 = s.add(Kind::Led, (90, 0), 0);
    label(&mut s, d1, "A", "LEDA");
    label(&mut s, d1, "K", "GND");
    std::fs::write(root.join("logic_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// The 7-segment counter sample (B8): the clock VCK into a 74HC161, a NAND of the 74HC00 clears it when it reaches 10 (Q1 and Q3
/// high: a decade counter, 0..9), a CD4511B turns the count into segments, 470 ohm into each segment of a common-cathode display.
fn seg7_counter_schematic() -> sch_core::Schematic {
    let (mut s, place) = live_base();
    let vck = s.add(Kind::VSource, (0, 30), 0);
    s.components[vck].refdes = "VCK".into();
    s.components[vck].value = "PULSE(0 5 0 1u 1u 0.5 1)".into();
    side_label(&mut s, vck, "+", "CLK");
    side_label(&mut s, vck, "-", "GND");
    let u1 = place(&mut s, "74HC161", (30, 20));
    for (pin, net) in [("1", "CLR_N"), ("2", "CLK"), ("3", "GND"), ("4", "GND"), ("5", "GND"), ("6", "GND"), ("7", "VCC"), ("8", "GND"), ("9", "VCC"), ("10", "VCC"), ("11", "Q3"), ("12", "Q2"), ("13", "Q1"), ("14", "Q0"), ("15", "RCO"), ("16", "VCC")] {
        side_label(&mut s, u1, pin, net);
    }
    // the clear: NAND(Q1, Q3) goes low at 10 (the other three gates unused, their inputs on GND)
    let u2 = place(&mut s, "74HC00", (30, 60));
    for (pin, net) in [("1", "Q1"), ("2", "Q3"), ("3", "CLR_N"), ("4", "GND"), ("5", "GND"), ("6", "U2_2Y"), ("7", "GND"), ("8", "U2_3Y"), ("9", "GND"), ("10", "GND"), ("11", "U2_4Y"), ("12", "GND"), ("13", "GND"), ("14", "VCC")] {
        side_label(&mut s, u2, pin, net);
    }
    // the decoder: always showing (LT and BL high, LE low: no latching)
    let u3 = place(&mut s, "CD4511B", (75, 20));
    for (pin, net) in [("1", "Q1"), ("2", "Q2"), ("3", "VCC"), ("4", "VCC"), ("5", "GND"), ("6", "Q3"), ("7", "Q0"), ("8", "GND"), ("9", "SE"), ("10", "SD"), ("11", "SC"), ("12", "SB"), ("13", "SA"), ("14", "SG"), ("15", "SF"), ("16", "VCC")] {
        side_label(&mut s, u3, pin, net);
    }
    for (k, seg) in ["A", "B", "C", "D", "E", "F", "G"].iter().enumerate() {
        let r = s.add(Kind::Resistor, (110, 2 + 7 * k as i32), 0);
        s.components[r].value = "470".into();
        side_label(&mut s, r, "1", &format!("S{seg}"));
        side_label(&mut s, r, "2", &format!("D{seg}"));
    }
    let ds = place(&mut s, "SEG7_CC_0.56", (140, 22));
    for (pin, net) in [("7", "DA"), ("6", "DB"), ("4", "DC"), ("2", "DD"), ("1", "DE"), ("9", "DF"), ("10", "DG"), ("5", "GND"), ("3", "GND"), ("8", "GND")] {
        side_label(&mut s, ds, pin, net);
    }
    s
}

/// The shift register sample (B8): a slide switch SW1 sets the data DATA, the clock VCK shifts it into a 74HC164, an LED on each of
/// QA..QH: one clock moves the pattern one place along.
fn shift_register_schematic() -> sch_core::Schematic {
    let (mut s, place) = live_base();
    let vck = s.add(Kind::VSource, (0, 30), 0);
    s.components[vck].refdes = "VCK".into();
    s.components[vck].value = "PULSE(0 5 0 1u 1u 0.5 1)".into();
    side_label(&mut s, vck, "+", "CLK");
    side_label(&mut s, vck, "-", "GND");
    let sw = place(&mut s, "SW_SLIDE", (20, 55));
    side_label(&mut s, sw, "1", "GND");
    side_label(&mut s, sw, "2", "DATA");
    side_label(&mut s, sw, "3", "VCC");
    let u = place(&mut s, "74HC164", (50, 25));
    for (pin, net) in [("1", "DATA"), ("2", "VCC"), ("3", "QA"), ("4", "QB"), ("5", "QC"), ("6", "QD"), ("7", "GND"), ("8", "CLK"), ("9", "VCC"), ("10", "QE"), ("11", "QF"), ("12", "QG"), ("13", "QH"), ("14", "VCC")] {
        side_label(&mut s, u, pin, net);
    }
    for (k, q) in ["QA", "QB", "QC", "QD", "QE", "QF", "QG", "QH"].iter().enumerate() {
        live_led(&mut s, q, (90, 2 + 16 * k as i32));
    }
    s
}

/// The traffic light sample (B8): the clock VCK steps a 74HC4017 through 10 states; Q0..Q3 light green (through diodes, an OR of
/// four outputs), Q4 yellow, Q5..Q9 red (an OR of five).
fn traffic_light_schematic() -> sch_core::Schematic {
    let (mut s, place) = live_base();
    let vck = s.add(Kind::VSource, (0, 30), 0);
    s.components[vck].refdes = "VCK".into();
    s.components[vck].value = "PULSE(0 5 0 1u 1u 0.5 1)".into();
    side_label(&mut s, vck, "+", "CLK");
    side_label(&mut s, vck, "-", "GND");
    let u = place(&mut s, "74HC4017", (35, 25));
    for (pin, net) in [("1", "Q5"), ("2", "Q1"), ("3", "Q0"), ("4", "Q2"), ("5", "Q6"), ("6", "Q7"), ("7", "Q3"), ("8", "GND"), ("9", "Q8"), ("10", "Q4"), ("11", "Q9"), ("12", "CO"), ("13", "GND"), ("14", "CLK"), ("15", "GND"), ("16", "VCC")] {
        side_label(&mut s, u, pin, net);
    }
    let mut row = 0;
    for (colour, outs) in [("GREEN", &["Q0", "Q1", "Q2", "Q3"][..]), ("RED", &["Q5", "Q6", "Q7", "Q8", "Q9"][..])] {
        for q in outs {
            let d = s.add(Kind::Diode, (75, 2 + 7 * row), 0);
            side_label(&mut s, d, "A", q);
            side_label(&mut s, d, "K", colour);
            row += 1;
        }
    }
    live_led(&mut s, "GREEN", (105, 5));
    live_led(&mut s, "Q4", (105, 25));
    live_led(&mut s, "RED", (105, 45));
    s
}

/// The priority encoder sample: eight slide switches pull the inputs of a 74HC148 down, a 74HC04 turns its active-low number (and GS) the
/// right way up, a 74HC4511 shows it on a common-cathode display: the largest number that is on wins, and nothing on is blank (BL).
fn priority_encoder_schematic() -> sch_core::Schematic {
    let (mut s, place) = live_base();
    for k in 0..8 {
        let sw = place(&mut s, "SW_SLIDE", (0, 25 + 14 * k));
        side_label(&mut s, sw, "1", "VCC");
        side_label(&mut s, sw, "2", &format!("S{k}"));
        side_label(&mut s, sw, "3", "GND");
    }
    let u1 = place(&mut s, "74HC148", (40, 30));
    for (pin, net) in [("1", "S4"), ("2", "S5"), ("3", "S6"), ("4", "S7"), ("5", "GND"), ("6", "A2_N"), ("7", "A1_N"), ("8", "GND"), ("9", "A0_N"), ("10", "S0"), ("11", "S1"), ("12", "S2"), ("13", "S3"), ("14", "GS_N"), ("15", "EO"), ("16", "VCC")] {
        side_label(&mut s, u1, pin, net);
    }
    let u2 = place(&mut s, "74HC04", (40, 75));
    for (pin, net) in [("1", "A0_N"), ("2", "B0"), ("3", "A1_N"), ("4", "B1"), ("5", "A2_N"), ("6", "B2"), ("7", "GND"), ("8", "SHOW"), ("9", "GS_N"), ("10", "U2_5Y"), ("11", "GND"), ("12", "U2_6Y"), ("13", "GND"), ("14", "VCC")] {
        side_label(&mut s, u2, pin, net);
    }
    let u3 = place(&mut s, "74HC4511", (85, 30));
    for (pin, net) in [("1", "B1"), ("2", "B2"), ("3", "VCC"), ("4", "SHOW"), ("5", "GND"), ("6", "GND"), ("7", "B0"), ("8", "GND"), ("9", "SE"), ("10", "SD"), ("11", "SC"), ("12", "SB"), ("13", "SA"), ("14", "SG"), ("15", "SF"), ("16", "VCC")] {
        side_label(&mut s, u3, pin, net);
    }
    for (k, seg) in ["A", "B", "C", "D", "E", "F", "G"].iter().enumerate() {
        let r = s.add(Kind::Resistor, (120, 12 + 7 * k as i32), 0);
        s.components[r].value = "470".into();
        side_label(&mut s, r, "1", &format!("S{seg}"));
        side_label(&mut s, r, "2", &format!("D{seg}"));
    }
    let ds = place(&mut s, "SEG7_CC_0.56", (150, 32));
    for (pin, net) in [("7", "DA"), ("6", "DB"), ("4", "DC"), ("2", "DD"), ("1", "DE"), ("9", "DF"), ("10", "DG"), ("5", "GND"), ("3", "GND"), ("8", "GND")] {
        side_label(&mut s, ds, pin, net);
    }
    s
}

/// Generates docs/examples/shift_register.schjson, traffic_light.schjson and priority_encoder.schjson: `cargo test -p app write_live_logic_more_examples -- --ignored`
#[test]
#[ignore]
fn write_live_logic_more_examples() {
    let root = examples_dir();
    std::fs::write(root.join("shift_register.schjson"), serde_json::to_string_pretty(&shift_register_schematic()).unwrap()).unwrap();
    std::fs::write(root.join("traffic_light.schjson"), serde_json::to_string_pretty(&traffic_light_schematic()).unwrap()).unwrap();
    std::fs::write(root.join("priority_encoder.schjson"), serde_json::to_string_pretty(&priority_encoder_schematic()).unwrap()).unwrap();
}

#[test]
fn live_logic_more_samples_are_what_the_generator_makes() {
    let root = examples_dir();
    for (file, made) in [("shift_register", shift_register_schematic()), ("traffic_light", traffic_light_schematic()), ("priority_encoder", priority_encoder_schematic())] {
        let s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join(format!("{file}.schjson"))).unwrap()).unwrap();
        assert_eq!(s, made, "regenerate with write_live_logic_more_examples");
    }
}

/// Generates docs/examples/seg7_counter.schjson: `cargo test -p app write_seg7_counter_example -- --ignored`
#[test]
#[ignore]
fn write_seg7_counter_example() {
    let root = examples_dir();
    std::fs::write(root.join("seg7_counter.schjson"), serde_json::to_string_pretty(&seg7_counter_schematic()).unwrap()).unwrap();
}

#[test]
fn seg7_counter_sample_is_what_the_generator_makes() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/seg7_counter.schjson");
    let s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(s, seg7_counter_schematic(), "regenerate with write_seg7_counter_example");
}

/// An LED with its 330 ohm resistor from net `from` to ground, at `at`.
fn live_led(s: &mut sch_core::Schematic, from: &str, at: (i32, i32)) {
    let r = s.add(Kind::Resistor, at, 1);
    s.components[r].value = "330".into();
    side_label(s, r, "1", from);
    side_label(s, r, "2", &format!("L{from}"));
    let d = s.add(Kind::Led, (at.0 + 14, at.1), 0);
    side_label(s, d, "A", &format!("L{from}"));
    side_label(s, d, "K", "GND");
}

/// Generates docs/examples/half_adder.schjson for the live logic lesson: slide switches SW1 (A) and SW2 (B) between GND and VCC, a
/// 74HC86 (S = A xor B) and a 74HC08 (C = A and B), an LED on S and on C: `cargo test -p app write_live_logic_examples -- --ignored`
/// (writes the SR latch and the counter too).
#[test]
#[ignore]
fn write_live_logic_examples() {
    let root = examples_dir();
    // half adder
    let (mut s, place) = live_base();
    for (k, net) in ["A", "B"].iter().enumerate() {
        let sw = place(&mut s, "SW_SLIDE", (20, 10 + 16 * k as i32));
        side_label(&mut s, sw, "1", "GND");
        side_label(&mut s, sw, "2", net);
        side_label(&mut s, sw, "3", "VCC");
    }
    // pins of the 74HC86 / 74HC08: 1A 1B 1Y 2A 2B 2Y GND 3Y 3A 3B 4Y 4A 4B VCC
    for (k, (part, out)) in [("74HC86", "S"), ("74HC08", "C")].iter().enumerate() {
        let u = place(&mut s, part, (55, 12 + 30 * k as i32));
        for (pin, net) in [("1", "A"), ("2", "B"), ("3", out), ("4", "GND"), ("5", "GND"), ("7", "GND"), ("9", "GND"), ("10", "GND"), ("12", "GND"), ("13", "GND"), ("14", "VCC")] {
            side_label(&mut s, u, pin, net);
        }
    }
    live_led(&mut s, "S", (90, 12));
    live_led(&mut s, "C", (90, 42));
    std::fs::write(root.join("half_adder.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();

    // SR latch: two NAND gates of a 74HC00 (Q = !(S_N & QB), QB = !(R_N & Q)), push buttons to GND with 10k pull-ups; the other two
    // NAND gates, as inverters, drive the LEDs (LED_Q = !QB = Q, LED_QB = !Q = QB), so the latch's own nets carry no load
    let (mut s, place) = live_base();
    for (k, net) in ["S_N", "R_N"].iter().enumerate() {
        let y = 10 + 20 * k as i32;
        let r = s.add(Kind::Resistor, (20, y), 1);
        s.components[r].value = "10k".into();
        side_label(&mut s, r, "1", "VCC");
        side_label(&mut s, r, "2", net);
        let sw = place(&mut s, "SW_PUSH", (38, y));
        side_label(&mut s, sw, "1", net);
        side_label(&mut s, sw, "2", "GND");
    }
    let u = place(&mut s, "74HC00", (70, 22));
    for (pin, net) in [("1", "S_N"), ("2", "QB"), ("3", "Q"), ("4", "R_N"), ("5", "Q"), ("6", "QB"), ("7", "GND"), ("8", "LED_Q"), ("9", "QB"), ("10", "QB"), ("11", "LED_QB"), ("12", "Q"), ("13", "Q"), ("14", "VCC")] {
        side_label(&mut s, u, pin, net);
    }
    live_led(&mut s, "LED_Q", (100, 12));
    live_led(&mut s, "LED_QB", (100, 32));
    std::fs::write(root.join("sr_latch.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();

    // counter: a 74HC161 counts the clock VCK (its pulse becomes the clock of the live mode), an LED on each of Q0..Q3
    let (mut s, place) = live_base();
    let vck = s.add(Kind::VSource, (0, 30), 0);
    s.components[vck].refdes = "VCK".into();
    s.components[vck].value = "PULSE(0 5 0 1u 1u 0.5 1)".into();
    side_label(&mut s, vck, "+", "CLK");
    side_label(&mut s, vck, "-", "GND");
    // pins: 1 CLR 2 CLK 3 A 4 B 5 C 6 D 7 ENP 8 GND 9 LOAD 10 ENT 11 QD 12 QC 13 QB 14 QA 15 RCO 16 VCC
    let u = place(&mut s, "74HC161", (40, 20));
    for (pin, net) in [("1", "VCC"), ("2", "CLK"), ("3", "GND"), ("4", "GND"), ("5", "GND"), ("6", "GND"), ("7", "VCC"), ("8", "GND"), ("9", "VCC"), ("10", "VCC"), ("11", "Q3"), ("12", "Q2"), ("13", "Q1"), ("14", "Q0"), ("15", "RCO"), ("16", "VCC")] {
        side_label(&mut s, u, pin, net);
    }
    for k in 0..4 {
        live_led(&mut s, &format!("Q{k}"), (80, 5 + 16 * k));
    }
    std::fs::write(root.join("live_counter.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// One CMOS inverter of AO3401A (P, on top) and AO3400A (N) at `x`: gates on `input`, drains on `out` (pins: 1 = G, 2 = S, 3 = D).
fn cmos_stage(s: &mut sch_core::Schematic, x: i32, input: &str, out: &str) {
    let (p, n) = (library_part("AO3401A"), library_part("AO3400A"));
    let qp = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), (x, -8), 0);
    label(s, qp, "1", input);
    label(s, qp, "2", "VDD");
    label(s, qp, "3", out);
    let qn = s.add_custom(n.symbol(), &n.default_value(), &n.footprint_name(), (x, 8), 0);
    label(s, qn, "1", input);
    label(s, qn, "3", out);
    label(s, qn, "2", "GND");
}

/// The CMOS NAND sample: two AO3401A in parallel from VDD (either input low pulls OUT high), two AO3400A in series to GND (both high
/// pull it low). A (V2) toggles every 1 µs and B (V3) every 2 µs, so OUT walks through the four rows of the truth table; C1 (100 pF)
/// is the next gate's input. `cargo test -p app write_cmos_nand_example -- --ignored`
fn cmos_nand_schematic() -> sch_core::Schematic {
    let (p, n) = (library_part("AO3401A"), library_part("AO3400A"));
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "3.3".into();
    label(&mut s, v1, "+", "VDD");
    label(&mut s, v1, "-", "GND");
    for (k, (pulse, net)) in [("PULSE(0 3.3 0.5u 5n 5n 1u 2u)", "A"), ("PULSE(0 3.3 0.5u 5n 5n 2u 4u)", "B")].into_iter().enumerate() {
        let v = s.add(Kind::VSource, (0, 16 + 14 * k as i32), 0);
        s.components[v].value = pulse.into();
        label(&mut s, v, "+", net);
        label(&mut s, v, "-", "GND");
    }
    // the pull-up: two P side by side
    for (k, g) in ["A", "B"].into_iter().enumerate() {
        let q = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), (20 + 14 * k as i32, -8), 0);
        label(&mut s, q, "1", g);
        label(&mut s, q, "2", "VDD");
        label(&mut s, q, "3", "OUT");
    }
    // the pull-down: two N in a column, MID between them
    let qa = s.add_custom(n.symbol(), &n.default_value(), &n.footprint_name(), (27, 10), 0);
    label(&mut s, qa, "1", "A");
    label(&mut s, qa, "3", "OUT");
    label(&mut s, qa, "2", "MID");
    let qb = s.add_custom(n.symbol(), &n.default_value(), &n.footprint_name(), (27, 26), 0);
    label(&mut s, qb, "1", "B");
    label(&mut s, qb, "3", "MID");
    label(&mut s, qb, "2", "GND");
    let c1 = s.add(Kind::Capacitor, (50, 2), 1);
    s.components[c1].value = "100p".into();
    label(&mut s, c1, "1", "OUT");
    label(&mut s, c1, "2", "GND");
    s
}

#[test]
#[ignore]
fn write_cmos_nand_example() {
    let root = examples_dir();
    std::fs::write(root.join("cmos_nand.schjson"), serde_json::to_string_pretty(&cmos_nand_schematic()).unwrap()).unwrap();
}

/// The ring oscillator sample: three CMOS inverters in a loop (an odd number, so no state is stable), each driving the next through
/// R1..R3 (1 kΩ, standing for a long track or a weak gate) into C1..C3 (100 pF) and the next gates. It starts by itself from 0 V
/// as the supply comes on (V1 rises in 1 µs): the three nodes rise together, then the smallest difference grows and the ring runs. The delay of a stage is about the
/// R × (C + the gates' capacitance), and f = 1 / (2 × 3 × delay). `cargo test -p app write_ring_oscillator_example -- --ignored`
fn ring_oscillator_schematic() -> sch_core::Schematic {
    let mut s = sch_core::Schematic::default();
    // the supply switched on (0 -> 3.3 V in 1 µs): from the balanced point of a ring at rest (every node at half the supply) nothing
    // would ever start
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "PULSE(0 3.3 0 1u 1u 1 2)".into();
    label(&mut s, v1, "+", "VDD");
    label(&mut s, v1, "-", "GND");
    let nodes = ["N1", "N2", "N3"];
    for k in 0..3 {
        let x = 16 + 36 * k as i32;
        let input = nodes[(k + 2) % 3];
        let drive = format!("D{}", k + 1);
        cmos_stage(&mut s, x, input, &drive);
        let r = s.add(Kind::Resistor, (x + 14, 0), 0);
        s.components[r].value = "1k".into();
        label(&mut s, r, "1", &drive);
        label(&mut s, r, "2", nodes[k]);
        let c = s.add(Kind::Capacitor, (x + 26, 8), 1);
        s.components[c].value = "100p".into();
        label(&mut s, c, "1", nodes[k]);
        label(&mut s, c, "2", "GND");
    }
    s
}

#[test]
#[ignore]
fn write_ring_oscillator_example() {
    let root = examples_dir();
    std::fs::write(root.join("ring_oscillator.schjson"), serde_json::to_string_pretty(&ring_oscillator_schematic()).unwrap()).unwrap();
}

/// The NAND's output walks the truth table: high unless both A and B are high. The ring oscillator runs from 0 V, and more load
/// capacitance makes it slower (D6).
#[test]
fn the_cmos_nand_and_the_ring_oscillator_work() {
    let c = sim_core::from_schematic(&cmos_nand_schematic()).unwrap();
    let t = sim_core::transient(&c, &sim_core::TranSettings { tstop: 4.5e-6, tstep: 5e-9, uic: true }).unwrap();
    let out = t.signals.iter().find(|s| s.name == "V(OUT)").unwrap();
    let at = |x: f64| out.values[t.time.iter().position(|&tt| tt >= x).unwrap()];
    // A, B = 0,0 (0.2 µs) / 1,1 (1.3 µs: both high from 0.5 to 1.5) / 0,1 (1.8 µs) / 1,0 (3.0 µs: A high, B low)
    assert!(at(0.3e-6) > 3.2 && at(1.4e-6) < 0.1 && at(2.4e-6) > 3.2 && at(3.0e-6) > 3.2, "{} {} {} {}", at(0.3e-6), at(1.4e-6), at(2.4e-6), at(3.0e-6));
    let freq = |cap: &str| {
        let mut s = ring_oscillator_schematic();
        for c in s.components.iter_mut().filter(|c| c.kind == Kind::Capacitor) {
            c.value = cap.into();
        }
        let c = sim_core::from_schematic(&s).unwrap();
        let t = sim_core::transient(&c, &sim_core::TranSettings { tstop: 60e-6, tstep: 20e-9, uic: false }).unwrap();
        let v = &t.signals.iter().find(|s| s.name == "V(N1)").unwrap().values;
        // rising crossings of half the supply in the second half of the run
        let ups: Vec<f64> = (1..v.len()).filter(|&i| t.time[i] > 30e-6 && v[i - 1] < 1.65 && v[i] >= 1.65).map(|i| t.time[i]).collect();
        assert!(ups.len() >= 3, "it runs: {} crossings with {cap}", ups.len());
        (ups.len() - 1) as f64 / (ups[ups.len() - 1] - ups[0])
    };
    let (f100, f470) = (freq("100p"), freq("2.2n"));
    println!("ring: {f100:.0} Hz with 100 pF, {f470:.0} Hz with 2.2 nF");
    assert!(f470 < f100 * 0.6, "more load, slower (the gates themselves are about 1 nF of it): {f100} {f470}");
}
