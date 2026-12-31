//! The samples of amplifiers, filters, and what the passive parts do.

use super::*;

/// Writes docs/examples/divider_tolerance.schjson: `cargo test -p app write_divider_example -- --ignored`
#[test]
#[ignore]
fn write_divider_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    let r1 = s.add(Kind::Resistor, (6, -6), 0);
    let r2 = s.add(Kind::Resistor, (12, 0), 1);
    s.add(Kind::Ground, (0, 8), 0);
    s.components[v].value = "5".into();
    s.components[r1].value = "10k".into();
    s.components[r2].value = "10k".into();
    let rp = s.components[r2].pins();
    for (a, b) in [((0, -2), (0, -6)), ((0, -6), (4, -6)), ((8, -6), (12, -6)), ((12, -6), rp[0].1), (rp[1].1, (12, 6)), ((12, 6), (0, 6)), ((0, 2), (0, 6)), ((0, 6), (0, 8))] {
        s.wires.push(Wire { a, b });
    }
    s.labels.push(sch_core::Label { pos: (12, -6), text: "MID".into() });
    std::fs::write(root.join("divider_tolerance.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/amp_clipping.schjson: the op-amp amplifier (gain 11) with a 0.4 V, 1 kHz sine, which is more than the
/// 5 V supply allows at the output, so the wave is clipped: `cargo test -p app write_amp_clipping_example -- --ignored`
#[test]
#[ignore]
fn write_amp_clipping_example() {
    let root = examples_dir();
    let mut s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join("opamp_amp.schjson")).unwrap()).unwrap();
    s.components.iter_mut().find(|c| c.refdes == "V1").unwrap().value = "SIN(0 0.4 1k)".into();
    std::fs::write(root.join("amp_clipping.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/rlc_poles.schjson: a 10 ohm / 1 mH / 1 uF low-pass (AC source 1 V) whose pair of complex poles is at
/// 5.03 kHz with Q = 3.16, for the poles-and-zeros section: `cargo test -p app write_rlc_poles_example -- --ignored`
#[test]
#[ignore]
fn write_rlc_poles_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "0 AC 1".into();
    label(&mut s, v, "+", "IN");
    label(&mut s, v, "-", "GND");
    let r = s.add(Kind::Resistor, (20, 0), 1);
    s.components[r].value = "10".into();
    label(&mut s, r, "1", "IN");
    label(&mut s, r, "2", "N1");
    let l = s.add(Kind::Inductor, (36, 0), 1);
    s.components[l].value = "1m".into();
    label(&mut s, l, "1", "N1");
    label(&mut s, l, "2", "OUT");
    let c = s.add(Kind::Capacitor, (52, 0), 1);
    s.components[c].value = "1u".into();
    label(&mut s, c, "1", "OUT");
    label(&mut s, c, "2", "GND");
    std::fs::write(root.join("rlc_poles.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/sallen_key_locus.schjson for the root locus: a Sallen-Key low-pass (R1 = R2 = 10 kohm, C1 = C2 = 10 nF,
/// f0 = 1.59 kHz) on an LM358 with the gain K = 1 + RF/RG set by RF (RG = 10 kohm). Q = 1/(3 - K): RF = 10 kohm gives Q = 1, and
/// over RF = 20 kohm (K = 3) the poles cross into the right half plane: `cargo test -p app write_sallen_key_locus_example -- --ignored`
#[test]
#[ignore]
fn write_sallen_key_locus_example() {
    let root = examples_dir();
    let def = library_part("LM358");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "0 AC 1".into();
    label_pin(&mut s, v1, "+", "IN");
    label_pin(&mut s, v1, "-", "GND");
    // (refdes kind, value, position, rotation, net of pin 1, net of pin 2)
    for (kind, value, pos, rot, a, b) in [
        (Kind::Resistor, "10k", (14, 0), 0, "IN", "A"),
        (Kind::Resistor, "10k", (26, 0), 0, "A", "B"),
        (Kind::Capacitor, "10n", (24, -10), 0, "A", "OUT"),
        (Kind::Capacitor, "10n", (34, 8), 1, "B", "GND"),
        (Kind::Resistor, "10k", (52, -10), 0, "FB", "OUT"),
        (Kind::Resistor, "10k", (16, 22), 1, "FB", "GND"),
    ] {
        let k = s.add(kind, pos, rot);
        s.components[k].value = value.into();
        label_pin(&mut s, k, "1", a);
        label_pin(&mut s, k, "2", b);
    }
    let u = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (44, 2), 0);
    label_pin(&mut s, u, "3", "B");
    label_pin(&mut s, u, "2", "FB");
    label_pin(&mut s, u, "1", "OUT");
    label_pin(&mut s, u, "8", "VCC");
    label_pin(&mut s, u, "4", "VEE");
    let vp = s.add(Kind::VSource, (62, -6), 0);
    s.components[vp].value = "5".into();
    let vn = s.add(Kind::VSource, (62, 10), 0);
    s.components[vn].value = "5".into();
    label_pin(&mut s, vp, "+", "VCC");
    label_pin(&mut s, vp, "-", "GND");
    label_pin(&mut s, vn, "+", "GND");
    label_pin(&mut s, vn, "-", "VEE");
    std::fs::write(root.join("sallen_key_locus.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// One LM358 as two amplifiers (Q6): unit A (U1A, with the supply pins) multiplies IN by 2 (non-inverting, 10k / 10k), unit B (U1B,
/// pins 5, 6, 7) inverts it (-1, 10k / 10k). IN is SIN 0.5 V, 1 kHz; the supply +-5 V.
fn dual_opamp_schematic() -> sch_core::Schematic {
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "LM358").unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "SIN(0 0.5 1k) AC 1".into();
    label(&mut s, v1, "+", "IN");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (0, 24), 0);
    s.components[v2].value = "5".into();
    label(&mut s, v2, "+", "VCC");
    label(&mut s, v2, "-", "GND");
    let v3 = s.add(Kind::VSource, (0, 48), 0);
    s.components[v3].value = "5".into();
    label(&mut s, v3, "+", "GND");
    label(&mut s, v3, "-", "VEE");
    // unit A: OUTA = 2 IN
    let a = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (30, 0), 0);
    s.components[a].refdes = "U1".into();
    label(&mut s, a, "3", "IN");
    label(&mut s, a, "2", "FBA");
    label(&mut s, a, "1", "OUTA");
    label(&mut s, a, "8", "VCC");
    label(&mut s, a, "4", "VEE");
    for (x, v, p1, p2) in [(50, "10k", "OUTA", "FBA"), (66, "10k", "FBA", "GND")] {
        let r = s.add(Kind::Resistor, (x, 0), 1);
        s.components[r].value = v.into();
        label(&mut s, r, "1", p1);
        label(&mut s, r, "2", p2);
    }
    // unit B: OUTB = -IN (the same part U1, its second channel)
    let b = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (30, 28), 0);
    s.components[b].refdes = "U1".into();
    s.components[b].custom.as_mut().unwrap().unit = 1;
    label(&mut s, b, "5", "GND");
    label(&mut s, b, "6", "FBB");
    label(&mut s, b, "7", "OUTB");
    for (x, v, p1, p2) in [(50, "10k", "OUTB", "FBB"), (66, "10k", "FBB", "IN")] {
        let r = s.add(Kind::Resistor, (x, 28), 1);
        s.components[r].value = v.into();
        label(&mut s, r, "1", p1);
        label(&mut s, r, "2", p2);
    }
    s
}

/// Generates docs/examples/dual_opamp.schjson: `cargo test -p app write_dual_opamp_example -- --ignored`
#[test]
#[ignore]
fn write_dual_opamp_example() {
    let root = examples_dir();
    std::fs::write(root.join("dual_opamp.schjson"), serde_json::to_string_pretty(&dual_opamp_schematic()).unwrap()).unwrap();
}

/// The two units of one LM358 work at once (Q6): at the sine's peak (0.25 ms) OUTA is 2 x 0.5 V and OUTB -0.5 V; the ERC sees one
/// part U1 (no duplicate), the board one footprint.
#[test]
fn the_dual_opamp_sample_runs_both_units() {
    let root = examples_dir();
    let file: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join("dual_opamp.schjson")).unwrap()).unwrap();
    let s = dual_opamp_schematic();
    assert_eq!(file, s, "regenerate with write_dual_opamp_example");
    assert!(!sch_core::erc(&s).iter().any(|p| p.message.contains("重複") || p.message.contains("ユニット")), "{:?}", sch_core::erc(&s));
    assert_eq!(s.placed_parts().filter(|c| c.refdes == "U1").count(), 1);
    let c = sim_core::from_schematic(&s).unwrap();
    let t = sim_core::transient(&c, &sim_core::TranSettings { tstop: 1e-3, tstep: 2e-6, uic: false }).unwrap();
    let at = |n: &str, x: f64| t.signals.iter().find(|g| g.name == n).unwrap().values[t.time.iter().position(|&tt| tt >= x).unwrap()];
    assert!((at("V(OUTA)", 0.25e-3) - 1.0).abs() < 0.03, "{}", at("V(OUTA)", 0.25e-3));
    assert!((at("V(OUTB)", 0.25e-3) + 0.5).abs() < 0.03, "{}", at("V(OUTB)", 0.25e-3));
}

/// Generates docs/examples/emi_filter.schjson: three noise filters side by side, each fed by 1 V AC through its own
/// resistors. A ferrite bead FB1 (BLM18AG601SN1) between 50 ohm and 50 ohm; a common-mode choke L1 (DLW21SN900SQ2) with
/// both lines side by side (the noise on both wires together, 25 ohm in and out); the same choke L2 carrying a signal out
/// on one line and back on the other (50 ohm on the line, 50 ohm load):
/// `cargo test -p app write_emi_example -- --ignored`
#[test]
#[ignore]
fn write_emi_example() {
    let root = examples_dir();
    let (bead, choke) = (library_part("BLM18AG601SN1"), library_part("DLW21SN900SQ2"));
    let mut s = sch_core::Schematic::default();
    let resistor = |s: &mut sch_core::Schematic, at: (i32, i32), value: &str, a: &str, b: &str| {
        let r = s.add(Kind::Resistor, at, 0);
        s.components[r].value = value.into();
        label(s, r, "1", a);
        label(s, r, "2", b);
    };
    let source = |s: &mut sch_core::Schematic, at: (i32, i32), plus: &str, minus: &str| {
        let v = s.add(Kind::VSource, at, 0);
        s.components[v].value = "0 AC 1".into();
        label(s, v, "+", plus);
        label(s, v, "-", minus);
    };
    // the bead
    source(&mut s, (0, 0), "SRC1", "GND");
    resistor(&mut s, (14, 0), "50", "SRC1", "BIN");
    let fb = s.add_custom(bead.symbol(), &bead.default_value(), &bead.footprint_name(), (30, 0), 0);
    label(&mut s, fb, "1", "BIN");
    label(&mut s, fb, "2", "BOUT");
    resistor(&mut s, (46, 0), "50", "BOUT", "GND");
    // the choke, common mode: both lines in, both out
    source(&mut s, (0, 20), "SRC2", "GND");
    resistor(&mut s, (14, 20), "25", "SRC2", "CMIN");
    let l1 = s.add_custom(choke.symbol(), &choke.default_value(), &choke.footprint_name(), (32, 20), 0);
    for (pin, net) in [("1", "CMIN"), ("4", "CMIN"), ("2", "CMOUT"), ("3", "CMOUT")] {
        label(&mut s, l1, pin, net);
    }
    resistor(&mut s, (50, 20), "25", "CMOUT", "GND");
    // the choke, differential: out on line A through the load, back on line B
    source(&mut s, (0, 40), "SRC3", "DNIN");
    resistor(&mut s, (14, 40), "50", "SRC3", "DPIN");
    let l2 = s.add_custom(choke.symbol(), &choke.default_value(), &choke.footprint_name(), (32, 40), 0);
    for (pin, net) in [("1", "DPIN"), ("4", "DNIN"), ("2", "DPOUT"), ("3", "GND")] {
        label(&mut s, l2, pin, net);
    }
    resistor(&mut s, (50, 40), "50", "DPOUT", "GND");
    std::fs::write(root.join("emi_filter.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/bead_values.schjson: four ferrite beads of the bundled series side by side, each between 50 ohm
/// and 50 ohm fed by 1 V AC: BLM18AG121SN1, BLM18AG601SN1 and BLM18AG102SN1 (signal lines: 120, 600 and 1000 ohm at
/// 100 MHz) and BLM18PG121SN1 (power lines: 120 ohm at 100 MHz as the first, but a flat curve up to GHz):
/// `cargo test -p app write_bead_values_example -- --ignored`
#[test]
#[ignore]
fn write_bead_values_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    for (k, name) in ["BLM18AG121SN1", "BLM18AG601SN1", "BLM18AG102SN1", "BLM18PG121SN1"].iter().enumerate() {
        let (y, n) = (k as i32 * 20, k + 1);
        let v = s.add(Kind::VSource, (0, y), 0);
        s.components[v].value = "0 AC 1".into();
        label(&mut s, v, "+", &format!("SRC{n}"));
        label(&mut s, v, "-", "GND");
        let r = s.add(Kind::Resistor, (14, y), 0);
        s.components[r].value = "50".into();
        label(&mut s, r, "1", &format!("SRC{n}"));
        label(&mut s, r, "2", &format!("IN{n}"));
        let d = library_part(name);
        let fb = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (30, y), 0);
        label(&mut s, fb, "1", &format!("IN{n}"));
        label(&mut s, fb, "2", &format!("OUT{n}"));
        let r = s.add(Kind::Resistor, (46, y), 0);
        s.components[r].value = "50".into();
        label(&mut s, r, "1", &format!("OUT{n}"));
        label(&mut s, r, "2", "GND");
    }
    std::fs::write(root.join("bead_values.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/inductor_sizes.schjson: three 10 uH power inductors of the bundled series (Bourns SRN4018 4 mm,
/// SRN6045 6 mm, SRR1260 12.5 mm), each driven by the same current ramp (0 to 3 A in 10 us, then held) into GND: the voltage
/// across is L di/dt, 3 V while the core holds, less as it saturates: `cargo test -p app write_inductor_sizes_example -- --ignored`
#[test]
#[ignore]
fn write_inductor_sizes_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    for (k, name) in ["SRN4018-100M", "SRN6045-100M", "SRR1260-100M"].iter().enumerate() {
        let (x, n) = (k as i32 * 24, k + 1);
        let i = s.add(Kind::ISource, (x, 0), 0);
        s.components[i].value = "PWL(0 0 10u 3 12u 3)".into();
        label(&mut s, i, "+", &format!("IN{n}"));
        label(&mut s, i, "-", "GND");
        let d = library_part(name);
        let l = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (x + 12, 0), 1);
        label(&mut s, l, "1", &format!("IN{n}"));
        label(&mut s, l, "2", "GND");
    }
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "12u".into(), tran_step: "20n".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("inductor_sizes.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/mlcc_case_sizes.schjson: three Murata GRM 1 uF 50 V ceramics of the bundled table (0402 X5R, 0805 X5R,
/// 1206 X7R), each charged to 12 V through 1k from a 12 V supply with a 1 V AC on it: the RC corner shows the capacitance
/// left at 12 V (24 % of the rating): `cargo test -p app write_mlcc_case_sizes_example -- --ignored`
#[test]
#[ignore]
fn write_mlcc_case_sizes_example() {
    let root = examples_dir();
    let part = |name: &str| part_lib::mlcc::bundled_parts().iter().find(|d| d.name == name).unwrap().clone();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "12 AC 1".into();
    label(&mut s, v, "+", "IN");
    label(&mut s, v, "-", "GND");
    for (k, name) in ["GRM155R61H105KE05", "GRM219R61H105KA73", "GRM31CR71H105KA61"].iter().enumerate() {
        let (x, n) = (24 + k as i32 * 24, k + 1);
        let r = s.add(Kind::Resistor, (x, 0), 1);
        s.components[r].value = "1k".into();
        label(&mut s, r, "1", "IN");
        label(&mut s, r, "2", &format!("C{n}"));
        let d = part(name);
        let c = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (x + 12, 0), 1);
        label(&mut s, c, "1", &format!("C{n}"));
        label(&mut s, c, "2", "GND");
    }
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { ac_start: "10".into(), ac_stop: "100k".into(), ac_ppd: "40".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("mlcc_case_sizes.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/mosfet_switch.schjson (5 V pulse -> 2N7000 gate -> 47 ohm load to 5 V):
/// `cargo test -p app write_mosfet_example -- --ignored`
#[test]
#[ignore]
fn write_mosfet_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES
        .iter()
        .map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap())
        .find(|d| d.name == "2N7000")
        .unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    let v2 = s.add(Kind::VSource, (0, 14), 0);
    s.components[v2].value = "PULSE(0 5 100u 1u 1u 400u 1m)".into();
    let r1 = s.add(Kind::Resistor, (10, 8), 0);
    s.components[r1].value = "100".into();
    let r2 = s.add(Kind::Resistor, (20, -4), 1);
    s.components[r2].value = "47".into();
    s.components[r2].footprint = "R_2512".into();
    let q = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (20, 8), 0);
    // a short wire out of the pin with the net name at its end, so the name does not sit on the reference text
    let label_at = |s: &mut sch_core::Schematic, idx: usize, pin: &str, text: &str| {
        let (_, pt) = s.components[idx].pins().into_iter().find(|(n, _)| n == pin).unwrap();
        let c = s.components[idx].pos;
        let (dx, dy) = (pt.0 - c.0, pt.1 - c.1);
        let end = if dx.abs() >= dy.abs() { (pt.0 + 3 * dx.signum(), pt.1) } else { (pt.0, pt.1 + 3 * dy.signum()) };
        s.wires.push(Wire { a: pt, b: end });
        s.labels.push(sch_core::Label { pos: end, text: text.into() });
    };
    label_at(&mut s, v1, "+", "VCC");
    label_at(&mut s, v1, "-", "GND");
    label_at(&mut s, v2, "+", "IN");
    label_at(&mut s, v2, "-", "GND");
    label_at(&mut s, r1, "1", "IN");
    label_at(&mut s, r1, "2", "G");
    label_at(&mut s, r2, "1", "VCC");
    label_at(&mut s, r2, "2", "OUT");
    label_at(&mut s, q, "2", "G");
    label_at(&mut s, q, "3", "OUT");
    label_at(&mut s, q, "1", "GND");
    std::fs::write(root.join("mosfet_switch.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/pnp_highside.schjson (PNP 2N3906 switching a 220 ohm load from the 5 V rail):
/// `cargo test -p app write_pnp_example -- --ignored`
#[test]
#[ignore]
fn write_pnp_example() {
    let root = examples_dir();
    let def = library_part("2N3906");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    let v2 = s.add(Kind::VSource, (0, 16), 0);
    s.components[v2].value = "PULSE(5 0 100u 1u 1u 400u 1m)".into();
    let r1 = s.add(Kind::Resistor, (12, 10), 0);
    s.components[r1].value = "4.7k".into();
    let r3 = s.add(Kind::Resistor, (20, -2), 1);
    s.components[r3].value = "10k".into();
    let q = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (28, 6), 0);
    let r2 = s.add(Kind::Resistor, (28, 20), 1);
    s.components[r2].value = "220".into();
    s.components[r2].footprint = "R_1206".into();
    label_pin(&mut s, v1, "+", "VCC");
    label_pin(&mut s, v1, "-", "GND");
    label_pin(&mut s, v2, "+", "IN");
    label_pin(&mut s, v2, "-", "GND");
    label_pin(&mut s, r1, "1", "IN");
    label_pin(&mut s, r1, "2", "B");
    label_pin(&mut s, r3, "1", "VCC");
    label_pin(&mut s, r3, "2", "B");
    label_pin(&mut s, q, "2", "B");
    label_pin(&mut s, q, "1", "VCC");
    label_pin(&mut s, q, "3", "OUT");
    label_pin(&mut s, r2, "1", "OUT");
    label_pin(&mut s, r2, "2", "GND");
    std::fs::write(root.join("pnp_highside.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/coil_layer_short.schjson (a relay coil driven by a 2N7000 with a flyback diode):
/// `cargo test -p app write_coil_example -- --ignored`
#[test]
#[ignore]
fn write_coil_example() {
    let root = examples_dir();
    let def = library_part("2N7000");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    let v2 = s.add(Kind::VSource, (0, 16), 0);
    s.components[v2].value = "PULSE(0 5 0 10u 10u 1m 2m)".into();
    let r1 = s.add(Kind::Resistor, (12, 10), 0);
    s.components[r1].value = "100".into();
    let l1 = s.add(Kind::Inductor, (28, -6), 1);
    s.components[l1].value = "20m DCR=80".into();
    let d1 = s.add(Kind::Diode, (38, -6), 1);
    let q = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (28, 10), 0);
    label_pin(&mut s, v1, "+", "VCC");
    label_pin(&mut s, v1, "-", "GND");
    label_pin(&mut s, v2, "+", "IN");
    label_pin(&mut s, v2, "-", "GND");
    label_pin(&mut s, r1, "1", "IN");
    label_pin(&mut s, r1, "2", "G");
    label_pin(&mut s, l1, "1", "VCC");
    label_pin(&mut s, l1, "2", "OUT");
    label_pin(&mut s, d1, "A", "OUT");
    label_pin(&mut s, d1, "K", "VCC");
    label_pin(&mut s, q, "2", "G");
    label_pin(&mut s, q, "3", "OUT");
    label_pin(&mut s, q, "1", "GND");
    std::fs::write(root.join("coil_layer_short.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/opamp_inverting.schjson (LM358, gain -10, +-5 V supplies):
/// `cargo test -p app write_inverting_example -- --ignored`
#[test]
#[ignore]
fn write_inverting_example() {
    let root = examples_dir();
    let def = library_part("LM358");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "SIN(0 0.1 1k) AC 1".into();
    let r1 = s.add(Kind::Resistor, (14, 0), 0);
    s.components[r1].value = "1k".into();
    let r2 = s.add(Kind::Resistor, (26, -10), 0);
    s.components[r2].value = "10k".into();
    let u = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (28, 2), 0);
    let vp = s.add(Kind::VSource, (44, -6), 0);
    s.components[vp].value = "5".into();
    let vn = s.add(Kind::VSource, (44, 10), 0);
    s.components[vn].value = "5".into();
    label_pin(&mut s, v1, "+", "IN");
    label_pin(&mut s, v1, "-", "GND");
    label_pin(&mut s, r1, "1", "IN");
    label_pin(&mut s, r1, "2", "N");
    label_pin(&mut s, r2, "1", "N");
    label_pin(&mut s, r2, "2", "OUT");
    label_pin(&mut s, u, "2", "N");
    label_pin(&mut s, u, "3", "GND");
    label_pin(&mut s, u, "1", "OUT");
    label_pin(&mut s, u, "8", "VCC");
    label_pin(&mut s, u, "4", "VEE");
    label_pin(&mut s, vp, "+", "VCC");
    label_pin(&mut s, vp, "-", "GND");
    label_pin(&mut s, vn, "+", "GND");
    label_pin(&mut s, vn, "-", "VEE");
    std::fs::write(root.join("opamp_inverting.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/diode_iv.schjson (two diodes, each behind 100 ohm, fed by one source to sweep):
/// `cargo test -p app write_diode_example -- --ignored`
#[test]
#[ignore]
fn write_diode_example() {
    let root = examples_dir();
    let (si, schottky) = (library_part("1N4007"), library_part("1N5819"));
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "3".into();
    let r1 = s.add(Kind::Resistor, (14, -6), 0);
    s.components[r1].value = "150".into();
    let d1 = s.add_custom(si.symbol(), &si.default_value(), &si.footprint_name(), (28, -6), 0);
    let r2 = s.add(Kind::Resistor, (14, 8), 0);
    s.components[r2].value = "150".into();
    let d2 = s.add_custom(schottky.symbol(), &schottky.default_value(), &schottky.footprint_name(), (28, 8), 0);
    label_pin(&mut s, v1, "+", "VIN");
    label_pin(&mut s, v1, "-", "GND");
    label_pin(&mut s, r1, "1", "VIN");
    label_pin(&mut s, r1, "2", "A1");
    label_pin(&mut s, d1, "A", "A1");
    label_pin(&mut s, d1, "K", "GND");
    label_pin(&mut s, r2, "1", "VIN");
    label_pin(&mut s, r2, "2", "A2");
    label_pin(&mut s, d2, "A", "A2");
    label_pin(&mut s, d2, "K", "GND");
    std::fs::write(root.join("diode_iv.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/zener_regulator.schjson (9 V -> 150 ohm -> 5.1 V zener, 1 k load):
/// `cargo test -p app write_zener_example -- --ignored`
#[test]
#[ignore]
fn write_zener_example() {
    let root = examples_dir();
    let z = library_part("1N4733A");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "9".into();
    let r1 = s.add(Kind::Resistor, (14, -8), 0);
    s.components[r1].value = "150".into();
    s.components[r1].footprint = "R_1206".into();
    let d1 = s.add_custom(z.symbol(), &z.default_value(), &z.footprint_name(), (28, 2), 1);
    let r2 = s.add(Kind::Resistor, (42, 2), 1);
    s.components[r2].value = "1k".into();
    label_pin(&mut s, v1, "+", "VIN");
    label_pin(&mut s, v1, "-", "GND");
    label_pin(&mut s, r1, "1", "VIN");
    label_pin(&mut s, r1, "2", "VOUT");
    label_pin(&mut s, d1, "K", "VOUT");
    label_pin(&mut s, d1, "A", "GND");
    label_pin(&mut s, r2, "1", "VOUT");
    label_pin(&mut s, r2, "2", "GND");
    std::fs::write(root.join("zener_regulator.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/emitter_follower.schjson (zener reference + NPN follower, 220 ohm load):
/// `cargo test -p app write_follower_example -- --ignored`
#[test]
#[ignore]
fn write_follower_example() {
    let root = examples_dir();
    let (z, q) = (library_part("1N4733A"), library_part("2N3904"));
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "9".into();
    let r1 = s.add(Kind::Resistor, (14, -8), 0);
    s.components[r1].value = "330".into();
    let d1 = s.add_custom(z.symbol(), &z.default_value(), &z.footprint_name(), (28, 2), 1);
    let q1 = s.add_custom(q.symbol(), &q.default_value(), &q.footprint_name(), (44, -2), 0);
    let r2 = s.add(Kind::Resistor, (58, 6), 1);
    s.components[r2].value = "220".into();
    s.components[r2].footprint = "R_1206".into();
    label_pin(&mut s, v1, "+", "VIN");
    label_pin(&mut s, v1, "-", "GND");
    label_pin(&mut s, r1, "1", "VIN");
    label_pin(&mut s, r1, "2", "Z");
    label_pin(&mut s, d1, "K", "Z");
    label_pin(&mut s, d1, "A", "GND");
    for (pin, net) in [("C", "VIN"), ("B", "Z"), ("E", "VOUT")] {
        // the library part names its pins by number: look the number up by name
        let num = q.pins.iter().find(|p| p.name == pin).map(|p| p.number.clone()).unwrap();
        label_pin(&mut s, q1, &num, net);
    }
    label_pin(&mut s, r2, "1", "VOUT");
    label_pin(&mut s, r2, "2", "GND");
    std::fs::write(root.join("emitter_follower.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/jfet_amp.schjson: the MMBF5457 JFET as a common-source amplifier with self bias (no divider:
/// the gate held at 0 V by 1 M, the source raised by its drain current through 680 ohm and bypassed by 100 uF), 4.7 k from
/// 12 V to the drain, 10 mV of 1 kHz in through 1 uF. 10 ms of transient at 10 us:
/// `cargo test -p app write_jfet_amp_example -- --ignored`
#[test]
#[ignore]
fn write_jfet_amp_example() {
    let root = examples_dir();
    let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == "MMBF5457_SOT-23").unwrap();
    let q: part_lib::PartDef = serde_json::from_str(t).unwrap();
    let mut s = sch_core::Schematic::default();
    upright(&mut s, Kind::VSource, (0, 0), "12", "VDD", "GND");
    upright(&mut s, Kind::VSource, (15, 15), "SIN(0 0.01 1k) AC 1", "SIG", "GND");
    upright(&mut s, Kind::Capacitor, (30, 0), "1u", "SIG", "G");
    upright(&mut s, Kind::Resistor, (40, 20), "1Meg", "G", "GND");
    let u = s.add_custom(q.symbol(), &q.default_value(), &q.footprint_name(), (55, 0), 0);
    for (pin, net) in [("1", "D"), ("2", "S"), ("3", "G")] {
        label(&mut s, u, pin, net);
    }
    upright(&mut s, Kind::Resistor, (65, -20), "4.7k", "VDD", "D");
    upright(&mut s, Kind::Resistor, (65, 20), "680", "S", "GND");
    upright(&mut s, Kind::Capacitor, (75, 20), "100u", "S", "GND");
    upright(&mut s, Kind::Capacitor, (85, -5), "1u", "D", "OUT");
    upright(&mut s, Kind::Resistor, (95, 10), "100k", "OUT", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "10m".into(), tran_step: "10u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("jfet_amp.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/audio_lm386.schjson: the LM386 as the data sheet's figure 9-1 draws it (gain 20) on 6 V, a 440 Hz
/// sine of 50 mV in through 10 uF, the output through 250 uF into an 8 Ohm speaker (a resistor), the 10 Ohm + 47 nF from the
/// output to GND that keeps it stable, 10 uF on the bypass pin, and pins 1 and 8 brought out to a 10 uF that is not connected
/// to pin 8 (joining it gives the gain of 200). The sheet opens with 30 ms of transient at a 5 us step:
/// `cargo test -p app write_lm386_example -- --ignored`
#[test]
#[ignore]
fn write_lm386_example() {
    let root = examples_dir();
    let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == "LM386N-1_DIP-8").unwrap();
    let ic: part_lib::PartDef = serde_json::from_str(t).unwrap();
    let mut s = sch_core::Schematic::default();
    upright(&mut s, Kind::VSource, (0, 0), "6", "VS", "GND");
    upright(&mut s, Kind::VSource, (15, 0), "SIN(0 0.05 440) AC 1", "SRC", "GND");
    upright(&mut s, Kind::Capacitor, (30, -15), "10u", "SRC", "IN");
    upright(&mut s, Kind::Resistor, (30, 15), "10k", "IN", "GND");
    let u = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (60, 0), 0);
    for (pin, net) in [("1", "G1"), ("2", "GND"), ("3", "IN"), ("4", "GND"), ("5", "OUT"), ("6", "VS"), ("7", "BYP"), ("8", "G8")] {
        label(&mut s, u, pin, net);
    }
    upright(&mut s, Kind::Capacitor, (40, 35), "10u", "BYP", "GND");
    upright(&mut s, Kind::Capacitor, (55, 35), "10u", "G1", "NC");
    upright(&mut s, Kind::Capacitor, (80, 30), "100n", "VS", "GND");
    upright(&mut s, Kind::Resistor, (95, 15), "10", "OUT", "ZB");
    upright(&mut s, Kind::Capacitor, (95, 35), "47n", "ZB", "GND");
    upright(&mut s, Kind::Capacitor, (110, -15), "250u", "OUT", "SPK");
    upright(&mut s, Kind::Resistor, (125, 0), "8", "SPK", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "30m".into(), tran_step: "5u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("audio_lm386.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// The listening sample (B4): a 440 Hz tone with a 4 kHz whistle on it into an RC low-pass (1.5 kohm, 100 nF: fc about 1.06 kHz).
/// Heard in the transient viewer's "音で聴く", the input whistles and the output does not. `cargo test -p app write_audio_filter_example -- --ignored`
fn audio_filter_schematic() -> serde_json::Value {
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "SIN(0 1 440) + SIN(0 0.5 4k)".into();
    label(&mut s, v1, "+", "IN");
    label(&mut s, v1, "-", "GND");
    let r = s.add(Kind::Resistor, (16, -6), 0);
    s.components[r].value = "1.5k".into();
    label(&mut s, r, "1", "IN");
    label(&mut s, r, "2", "OUT");
    let c = s.add(Kind::Capacitor, (30, 4), 1);
    s.components[c].value = "100n".into();
    label(&mut s, c, "1", "OUT");
    label(&mut s, c, "2", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "50m".into(), tran_step: "5u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    v
}

#[test]
#[ignore]
fn write_audio_filter_example() {
    let root = examples_dir();
    std::fs::write(root.join("audio_filter.schjson"), serde_json::to_string_pretty(&audio_filter_schematic()).unwrap()).unwrap();
}

#[test]
fn audio_filter_sample_is_what_the_generator_makes() {
    let root = examples_dir();
    let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("audio_filter.schjson")).unwrap()).unwrap();
    assert_eq!(file, audio_filter_schematic(), "regenerate with write_audio_filter_example");
}
