//! The samples of the lessons' first steps: one part or one idea each.

use super::*;

/// A two-pin part standing up, its nets by name.
fn basic_part(s: &mut sch_core::Schematic, kind: Kind, x: i32, y: i32, value: &str, a: &str, b: &str) {
    let i = s.add(kind, (x, y), 1);
    s.components[i].value = value.into();
    label(s, i, "1", a);
    label(s, i, "2", b);
}

fn save_plain(s: &sch_core::Schematic, name: &str) {
    std::fs::write(examples_dir().join(format!("{name}.schjson")), serde_json::to_string_pretty(s).unwrap()).unwrap();
}

/// Generates docs/examples/capacitor_basics.schjson for the capacitor lesson: a 5 V triangle wave (1 ms up, 1 ms down) through a
/// 10 ohm sense resistor into C1 = 1 uF (the current is C*dV/dt = +-5 mA), and a 5 V step through R2 = 1 kohm into C2 = 1 uF
/// (tau = 1 ms): `cargo test -p app write_capacitor_basics_example -- --ignored`
#[test]
#[ignore]
fn write_capacitor_basics_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    // (source value, series resistor, capacitor, x, nets: input / capacitor node)
    for (src, r, c, x, input, node) in [("PULSE(0 5 0 1m 1m 0 2m)", "10", "1u", 0, "RAMP", "CA"), ("PULSE(0 5 0 1u 1u 10m 20m)", "1k", "1u", 48, "STEP", "CB")] {
        let v = s.add(Kind::VSource, (x, 0), 0);
        s.components[v].value = src.into();
        label(&mut s, v, "+", input);
        label(&mut s, v, "-", "GND");
        let ri = s.add(Kind::Resistor, (x + 16, 0), 1);
        s.components[ri].value = r.into();
        label(&mut s, ri, "1", input);
        label(&mut s, ri, "2", node);
        let ci = s.add(Kind::Capacitor, (x + 32, 0), 1);
        s.components[ci].value = c.into();
        label(&mut s, ci, "1", node);
        label(&mut s, ci, "2", "GND");
    }
    std::fs::write(root.join("capacitor_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/inductor_basics.schjson for the inductor lesson: a 5 V step through R1 = 1 ohm into L1 = 100 mH
/// (the current climbs 50 mA per ms, V = L*di/dt) and a 5 V step through R2 = 100 ohm into L2 = 100 mH (tau = L/R = 1 ms):
/// `cargo test -p app write_inductor_basics_example -- --ignored`
#[test]
#[ignore]
fn write_inductor_basics_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    for (r, x, input, node) in [("1", 0, "STEPA", "LB"), ("100", 48, "STEPB", "LA")] {
        let v = s.add(Kind::VSource, (x, 0), 0);
        s.components[v].value = "PULSE(0 5 0 1u 1u 10m 20m)".into();
        label(&mut s, v, "+", input);
        label(&mut s, v, "-", "GND");
        let ri = s.add(Kind::Resistor, (x + 16, 0), 1);
        s.components[ri].value = r.into();
        label(&mut s, ri, "1", input);
        label(&mut s, ri, "2", node);
        let li = s.add(Kind::Inductor, (x + 32, 0), 1);
        s.components[li].value = "100m".into();
        label(&mut s, li, "1", node);
        label(&mut s, li, "2", "GND");
    }
    std::fs::write(root.join("inductor_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/resistor_basics.schjson for the resistor lesson: 5 V through R1 = 100 ohm and R2 = 220 ohm in series
/// (node A), and 5 V across R3 = 100 ohm and R4 = 220 ohm in parallel (node P):
/// `cargo test -p app write_resistor_basics_example -- --ignored`
#[test]
#[ignore]
fn write_resistor_basics_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let put = |s: &mut sch_core::Schematic, x: i32, value: &str, a: &str, b: &str| {
        let r = s.add(Kind::Resistor, (x, 0), 1);
        s.components[r].value = value.into();
        label(s, r, "1", a);
        label(s, r, "2", b);
    };
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "5".into();
    label(&mut s, v, "+", "IN");
    label(&mut s, v, "-", "GND");
    put(&mut s, 16, "100", "IN", "A");
    put(&mut s, 32, "220", "A", "GND");
    let v = s.add(Kind::VSource, (48, 0), 0);
    s.components[v].value = "5".into();
    label(&mut s, v, "+", "P");
    label(&mut s, v, "-", "GND");
    put(&mut s, 64, "100", "P", "GND");
    put(&mut s, 80, "220", "P", "GND");
    // big resistor bodies, so that the defaults stay inside their power rating
    for c in s.components.iter_mut().filter(|c| c.kind == Kind::Resistor) {
        c.footprint = "R_2512".into();
    }
    std::fs::write(root.join("resistor_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/transistor_basics.schjson for the transistor lesson: Q1 (NPN, hFE 200) switches a 1 kohm load R1 on
/// VCC = 5 V, the base is fed from V2 through R2 = 100 kohm: `cargo test -p app write_transistor_basics_example -- --ignored`
#[test]
#[ignore]
fn write_transistor_basics_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let rc = s.add(Kind::Resistor, (16, 0), 1);
    s.components[rc].value = "1k".into();
    label(&mut s, rc, "1", "VCC");
    label(&mut s, rc, "2", "COL");
    let q = s.add(Kind::Npn, (36, 0), 0);
    label(&mut s, q, "C", "COL");
    label(&mut s, q, "B", "BASE");
    label(&mut s, q, "E", "GND");
    let v2 = s.add(Kind::VSource, (52, 0), 0);
    s.components[v2].value = "1.7".into();
    label(&mut s, v2, "+", "VB");
    label(&mut s, v2, "-", "GND");
    let rb = s.add(Kind::Resistor, (68, 0), 1);
    s.components[rb].value = "100k".into();
    label(&mut s, rb, "1", "VB");
    label(&mut s, rb, "2", "BASE");
    std::fs::write(root.join("transistor_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/mosfet_basics.schjson for the MOSFET lesson: Q1 (2N7000) switches a 100 ohm load R1 on VDD = 5 V,
/// the gate is driven directly by V2 (5 V): `cargo test -p app write_mosfet_basics_example -- --ignored`
#[test]
#[ignore]
fn write_mosfet_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "2N7000").unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VDD");
    label(&mut s, v1, "-", "GND");
    let rd = s.add(Kind::Resistor, (16, 0), 1);
    s.components[rd].value = "100".into();
    label(&mut s, rd, "1", "VDD");
    label(&mut s, rd, "2", "DRAIN");
    let q = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (36, 0), 0);
    label(&mut s, q, "3", "DRAIN"); // pins are numbered: 3 = D, 2 = G, 1 = S
    label(&mut s, q, "2", "GATE");
    label(&mut s, q, "1", "GND");
    let v2 = s.add(Kind::VSource, (52, 0), 0);
    s.components[v2].value = "5".into();
    label(&mut s, v2, "+", "GATE");
    label(&mut s, v2, "-", "GND");
    // big resistor bodies, so that the defaults stay inside their power rating
    for c in s.components.iter_mut().filter(|c| c.kind == Kind::Resistor) {
        c.footprint = "R_2512".into();
    }
    std::fs::write(root.join("mosfet_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/opamp_basics.schjson for the op-amp lesson: three LM358 non-inverting amplifiers on +-5 V with the
/// gains 2, 11 and 101 (Rf = 1k / 10k / 100k, Rg = 1k) fed by one source (SIN 0.5 V, 1 kHz, AC 1):
/// `cargo test -p app write_opamp_basics_example -- --ignored`
#[test]
#[ignore]
fn write_opamp_basics_example() {
    let root = examples_dir();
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
    for (k, rf) in ["1k", "10k", "100k"].into_iter().enumerate() {
        let (n, y) = (k + 1, 28 * k as i32);
        let u = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (30, y), 0);
        label(&mut s, u, "3", "IN");
        label(&mut s, u, "2", &format!("FB{n}"));
        label(&mut s, u, "1", &format!("OUT{n}"));
        label(&mut s, u, "8", "VCC");
        label(&mut s, u, "4", "VEE");
        let r = s.add(Kind::Resistor, (50, y), 1);
        s.components[r].value = rf.into();
        label(&mut s, r, "1", &format!("OUT{n}"));
        label(&mut s, r, "2", &format!("FB{n}"));
        let r = s.add(Kind::Resistor, (66, y), 1);
        s.components[r].value = "1k".into();
        label(&mut s, r, "1", &format!("FB{n}"));
        label(&mut s, r, "2", "GND");
    }
    std::fs::write(root.join("opamp_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/diode_basics.schjson for the diode lesson: V1 (5 V DC + 1 V AC) feeds a diode in the forward direction
/// through R1 = 1 kohm (node A) and a diode in the reverse direction through R2 = 1 kohm (node B):
/// `cargo test -p app write_diode_basics_example -- --ignored`
#[test]
#[ignore]
fn write_diode_basics_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "5 AC 1".into();
    label(&mut s, v, "+", "IN");
    label(&mut s, v, "-", "GND");
    // forward row, then reverse row
    for (y, node, forward) in [(0, "A", true), (20, "B", false)] {
        let r = s.add(Kind::Resistor, (20, y), 1);
        s.components[r].value = "1k".into();
        label(&mut s, r, "1", "IN");
        label(&mut s, r, "2", node);
        let d = s.add(Kind::Diode, (40, y), 0);
        let (a, k) = if forward { (node, "GND") } else { ("GND", node) };
        label(&mut s, d, "A", a);
        label(&mut s, d, "K", k);
    }
    std::fs::write(root.join("diode_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/led_basics.schjson for the LED lesson: three LEDs with 330 ohm resistors on 5 V, 3.3 V and 2 V:
/// `cargo test -p app write_led_basics_example -- --ignored`
#[test]
#[ignore]
fn write_led_basics_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    for (k, volts) in ["5", "3.3", "2"].into_iter().enumerate() {
        let (n, y) = (k + 1, 20 * k as i32);
        let v = s.add(Kind::VSource, (0, y), 0);
        s.components[v].value = volts.into();
        label(&mut s, v, "+", &format!("S{n}"));
        label(&mut s, v, "-", "GND");
        let r = s.add(Kind::Resistor, (20, y), 1);
        s.components[r].value = "330".into();
        label(&mut s, r, "1", &format!("S{n}"));
        label(&mut s, r, "2", &format!("A{n}"));
        let d = s.add(Kind::Led, (40, y), 0);
        label(&mut s, d, "A", &format!("A{n}"));
        label(&mut s, d, "K", "GND");
    }
    std::fs::write(root.join("led_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/zener_basics.schjson for the Zener lesson: V1 (12 V) -> R1 = 330 ohm -> 1N4733A (5.1 V) to GND (node Z):
/// `cargo test -p app write_zener_basics_example -- --ignored`
#[test]
#[ignore]
fn write_zener_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "1N4733A").unwrap();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "12".into();
    label(&mut s, v, "+", "IN");
    label(&mut s, v, "-", "GND");
    let r = s.add(Kind::Resistor, (20, 0), 1);
    s.components[r].value = "330".into();
    label(&mut s, r, "1", "IN");
    label(&mut s, r, "2", "Z");
    let d = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (40, 0), 0);
    label(&mut s, d, "K", "Z");
    label(&mut s, d, "A", "GND");
    // big resistor bodies, so that the defaults stay inside their power rating
    for c in s.components.iter_mut().filter(|c| c.kind == Kind::Resistor) {
        c.footprint = "R_2512".into();
    }
    std::fs::write(root.join("zener_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/relay_basics.schjson for the relay lesson: a 5 V relay coil (R 70 ohm + L 100 mH) driven by a 5 V
/// step (R1, L1), and the same coil behind a 47 ohm series resistor R2 (R3, L2): `cargo test -p app write_relay_basics_example -- --ignored`
#[test]
#[ignore]
fn write_relay_basics_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "PULSE(0 5 0.5m 1u 1u 20m 40m)".into();
    label(&mut s, v, "+", "DRV1");
    label(&mut s, v, "-", "GND");
    basic_part(&mut s, Kind::Resistor, 20, 0, "70", "DRV1", "C1");
    basic_part(&mut s, Kind::Inductor, 36, 0, "100m", "C1", "GND");
    let v = s.add(Kind::VSource, (0, 24), 0);
    s.components[v].value = "PULSE(0 5 0.5m 1u 1u 20m 40m)".into();
    label(&mut s, v, "+", "DRV2");
    label(&mut s, v, "-", "GND");
    basic_part(&mut s, Kind::Resistor, 20, 24, "47", "DRV2", "S2");
    basic_part(&mut s, Kind::Resistor, 36, 24, "70", "S2", "C2");
    basic_part(&mut s, Kind::Inductor, 52, 24, "100m", "C2", "GND");
    std::fs::write(root.join("relay_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/crystal_q.schjson for the crystal "face" lesson: the same 1 V source feeds a 16 MHz crystal (Y1) into
/// 50 ohm (R1), and an ordinary LC series resonator (L1 1 uH, C1 98.9 pF, loss R2 1 ohm) into a 1 ohm load (R3), for comparing Q:
/// `cargo test -p app write_crystal_q_example -- --ignored`
#[test]
#[ignore]
fn write_crystal_q_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "XTAL_16MHz_3225").unwrap();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "SIN(0 1 16Meg) AC 1".into();
    label(&mut s, v, "+", "IN");
    label(&mut s, v, "-", "GND");
    let y = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (20, 0), 0);
    label(&mut s, y, "1", "IN");
    label(&mut s, y, "3", "OUTX");
    label(&mut s, y, "2", "GND");
    label(&mut s, y, "4", "GND");
    basic_part(&mut s, Kind::Resistor, 40, 0, "50", "OUTX", "GND");
    basic_part(&mut s, Kind::Inductor, 20, 28, "1u", "IN", "N1");
    basic_part(&mut s, Kind::Capacitor, 36, 28, "98.9p", "N1", "N2");
    basic_part(&mut s, Kind::Resistor, 52, 28, "1", "N2", "OUTL");
    basic_part(&mut s, Kind::Resistor, 68, 28, "1", "OUTL", "GND");
    std::fs::write(root.join("crystal_q.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/transformer_basics.schjson for the transformer lesson: V1 (100 V rms, 50 Hz) -> R2 = 1 ohm (primary
/// current sense) -> the 100 V : 12 V, 5 VA transformer T1, load R1 on the secondary (1 Mohm = no load at first):
/// `cargo test -p app write_transformer_basics_example -- --ignored`
#[test]
#[ignore]
fn write_transformer_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "TR100_12V_5VA").unwrap();
    let mut s = sch_core::Schematic::default();
    // the load is made first so that it is R1 and the sense resistor R2
    let load = s.add(Kind::Resistor, (70, 0), 1);
    s.components[load].value = "1Meg".into();
    label(&mut s, load, "1", "OUT");
    label(&mut s, load, "2", "GND");
    let sense = s.add(Kind::Resistor, (20, 0), 1);
    s.components[sense].value = "1".into();
    label(&mut s, sense, "1", "IN");
    label(&mut s, sense, "2", "PRI");
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "SIN(0 141.4 50) AC 1".into();
    label(&mut s, v, "+", "IN");
    label(&mut s, v, "-", "GND");
    let t = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (45, 0), 0);
    label(&mut s, t, "1", "PRI");
    label(&mut s, t, "2", "GND");
    label(&mut s, t, "3", "OUT");
    label(&mut s, t, "4", "GND");
    std::fs::write(root.join("transformer_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/thermistor_basics.schjson for the thermistor lesson: 5 V over three dividers, each a series resistor
/// (R1 10k -> A, R2 1k -> B, R3 100k -> C) above a 10k B3950 NTC thermistor to GND:
/// `cargo test -p app write_thermistor_basics_example -- --ignored`
#[test]
#[ignore]
fn write_thermistor_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "NTC_10k_B3950").unwrap();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "5".into();
    label(&mut s, v, "+", "VCC");
    label(&mut s, v, "-", "GND");
    for (y, r, node) in [(0, "10k", "A"), (20, "1k", "B"), (40, "100k", "C")] {
        let ri = s.add(Kind::Resistor, (20, y), 1);
        s.components[ri].value = r.into();
        label(&mut s, ri, "1", "VCC");
        label(&mut s, ri, "2", node);
        let t = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (40, y), 1);
        label(&mut s, t, "1", node);
        label(&mut s, t, "2", "GND");
    }
    std::fs::write(root.join("thermistor_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/phototransistor_basics.schjson for the phototransistor lesson: V2 is the light (1 V = 1 mW/cm2, 0.02 at first)
/// shared by two BPW34 photodiodes: D1 alone into 100 kohm (R1, node PDOUT), and D2 between the collector and the base of an NPN (Q1,
/// hFE 200) with a 1 kohm collector load (R2, node COL) - that is a phototransistor:
/// `cargo test -p app write_phototransistor_basics_example -- --ignored`
#[test]
#[ignore]
fn write_phototransistor_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "BPW34").unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (0, 24), 0);
    s.components[v2].value = "0.02".into();
    label(&mut s, v2, "+", "LIGHT");
    label(&mut s, v2, "-", "GND");
    // photodiode alone
    let d1 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (30, 0), 0);
    label(&mut s, d1, "K", "VCC");
    label(&mut s, d1, "A", "PDOUT");
    label(&mut s, d1, "L", "LIGHT");
    let r1 = s.add(Kind::Resistor, (50, 0), 1);
    s.components[r1].value = "100k".into();
    label(&mut s, r1, "1", "PDOUT");
    label(&mut s, r1, "2", "GND");
    // the phototransistor: the photodiode feeds the base
    let d2 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (30, 28), 0);
    label(&mut s, d2, "K", "COL");
    label(&mut s, d2, "A", "BASE");
    label(&mut s, d2, "L", "LIGHT");
    let q1 = s.add(Kind::Npn, (60, 28), 0);
    label(&mut s, q1, "C", "COL");
    label(&mut s, q1, "B", "BASE");
    label(&mut s, q1, "E", "GND");
    let r2 = s.add(Kind::Resistor, (80, 28), 1);
    s.components[r2].value = "1k".into();
    label(&mut s, r2, "1", "VCC");
    label(&mut s, r2, "2", "COL");
    std::fs::write(root.join("phototransistor_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/regulator_basics.schjson for the three-terminal regulator lesson: V1 (12 V) in series with V2 (0 V, AC 1 =
/// the ripple) feeds an LM7805 (U1) that drives a 50 ohm load R1: `cargo test -p app write_regulator_basics_example -- --ignored`
#[test]
#[ignore]
fn write_regulator_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "LM7805").unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "SUPPLY");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (0, 24), 0);
    s.components[v2].value = "0 AC 1".into();
    label(&mut s, v2, "+", "VIN");
    label(&mut s, v2, "-", "SUPPLY");
    let u = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (30, 0), 0);
    label(&mut s, u, "1", "VIN");
    label(&mut s, u, "2", "GND");
    label(&mut s, u, "3", "VOUT");
    let r = s.add(Kind::Resistor, (50, 0), 1);
    s.components[r].value = "50".into();
    label(&mut s, r, "1", "VOUT");
    label(&mut s, r, "2", "GND");
    // a big resistor body, so that the default stays inside its power rating
    for c in s.components.iter_mut().filter(|c| c.kind == Kind::Resistor) {
        c.footprint = "R_2512".into();
    }
    std::fs::write(root.join("regulator_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/photocoupler_basics.schjson for the photocoupler lesson: V1 (5 V) -> R1 = 330 ohm -> the LED of a PC817 (U1)
/// on the input side; on the isolated output side V2 (5 V, its minus is GND2) -> R2 = 220 ohm -> the collector, the emitter on GND2
/// (R3 = 1 Mohm ties GND2 to GND only so that the simulation has a reference): `cargo test -p app write_photocoupler_basics_example -- --ignored`
#[test]
#[ignore]
fn write_photocoupler_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "PC817").unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VIN");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (20, 0), 1);
    s.components[r1].value = "330".into();
    label(&mut s, r1, "1", "VIN");
    label(&mut s, r1, "2", "LEDA");
    let v2 = s.add(Kind::VSource, (0, 28), 0);
    s.components[v2].value = "5".into();
    label(&mut s, v2, "+", "VCC2");
    label(&mut s, v2, "-", "GND2");
    let r2 = s.add(Kind::Resistor, (20, 28), 1);
    s.components[r2].value = "220".into();
    label(&mut s, r2, "1", "VCC2");
    label(&mut s, r2, "2", "OUT");
    let r3 = s.add(Kind::Resistor, (40, 28), 1);
    s.components[r3].value = "1Meg".into();
    label(&mut s, r3, "1", "GND2");
    label(&mut s, r3, "2", "GND");
    let u = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (60, 10), 0);
    label(&mut s, u, "1", "LEDA");
    label(&mut s, u, "2", "GND");
    label(&mut s, u, "3", "GND2");
    label(&mut s, u, "4", "OUT");
    std::fs::write(root.join("photocoupler_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/fuse_basics.schjson for the fuse lesson: a 12 V supply (it rises at 10 ms, so that the DC point has no
/// current) feeds three FUSE_1A fuses (F1..F3) with the loads R1 = 12 ohm (1 A), R2 = 4 ohm (3 A) and R3 = 0.5 ohm (24 A):
/// `cargo test -p app write_fuse_basics_example -- --ignored`
#[test]
#[ignore]
fn write_fuse_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "FUSE_1A").unwrap();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "PULSE(0 12 10m 1u 1u 100 200)".into();
    label(&mut s, v, "+", "SUP");
    label(&mut s, v, "-", "GND");
    for (k, ohm) in ["12", "4", "0.5"].into_iter().enumerate() {
        let (n, y) = (k + 1, 20 * k as i32);
        let f = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (30, y), 0);
        label(&mut s, f, "1", "SUP");
        label(&mut s, f, "2", &format!("X{n}"));
        let r = s.add(Kind::Resistor, (50, y), 1);
        s.components[r].value = ohm.into();
        s.components[r].footprint = "R_2512".into();
        label(&mut s, r, "1", &format!("X{n}"));
        label(&mut s, r, "2", "GND");
    }
    std::fs::write(root.join("fuse_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/drawn_symbols.schjson for the hand-drawn symbols (`sch_core::symbol_art`): a 12 V supply feeds a lamp
/// (a 24 ohm part drawn as a circle with a cross) through the FUSE_1A fuse drawn as the JIS fuse (a long box with the line through
/// it). Both leave out the box and the pin names; the pins are where the box would put them.
/// `cargo test -p app write_drawn_symbols_example -- --ignored`
#[test]
#[ignore]
fn write_drawn_symbols_example() {
    use sch_core::symbol_art::{ArtShape, SymArt};
    let root = examples_dir();
    let mut fuse = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "FUSE_1A").unwrap();
    let line = |a: [f32; 2], b: [f32; 2]| ArtShape::Line { pts: vec![a, b] };
    fuse.symbol_art = Some(SymArt { shapes: vec![ArtShape::Rect { a: [-1.5, -0.5], b: [1.5, 0.5] }, line([-2.0, 0.0], [2.0, 0.0])], no_box: true, no_names: true, ..Default::default() });
    let mut lamp = fuse.clone();
    lamp.name = "LAMP_12V".into();
    lamp.prefix = "PL".into();
    lamp.description = "12V 0.5A の電球 (24Ω の抵抗として)".into();
    lamp.ratings = None;
    lamp.sim = Some(sch_core::SimModel { kind: sch_core::SimKind::Subckt, name: "LAMP_12V".into(), text: ".subckt LAMP_12V a b\nR1 a b 24\n.ends LAMP_12V".into(), pins: vec!["1".into(), "2".into()], element: String::new(), units: vec![], params: Default::default(), limits: vec![], origin: None });
    let d = 1.5 * std::f32::consts::FRAC_1_SQRT_2;
    lamp.symbol_art = Some(SymArt {
        shapes: vec![ArtShape::Circle { c: [0.0, 0.0], r: 1.5 }, line([-d, -d], [d, d]), line([-d, d], [d, -d]), line([-2.0, 0.0], [-1.5, 0.0]), line([1.5, 0.0], [2.0, 0.0])],
        no_box: true,
        no_names: true,
        ..Default::default()
    });
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "12".into();
    label(&mut s, v, "+", "SUP");
    label(&mut s, v, "-", "GND");
    let f = s.add_custom(fuse.symbol(), &fuse.default_value(), &fuse.footprint_name(), (20, 0), 0);
    label(&mut s, f, "1", "SUP");
    label(&mut s, f, "2", "LAMP");
    let l = s.add_custom(lamp.symbol(), "LAMP_12V", &fuse.footprint_name(), (36, 6), 1);
    label(&mut s, l, "1", "LAMP");
    label(&mut s, l, "2", "GND");
    std::fs::write(root.join("drawn_symbols.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/fusible_resistor.schjson: a 12 V supply (it rises at 10 ms, so that the DC point has no current) feeds
/// three Vishay NFR25 10 ohm fusible resistors (R1, R3, R5, `part_lib::series` with `fusing`) with the loads R2 = 240 ohm (the
/// normal load, 48 mA: 23 mW in the fusible resistor), R4 = 22 ohm (an overload: 1.4 W, over its rating but under the power it
/// opens at) and R6 = 2.2 ohm (nearly a short: 9.7 W, it opens in about half a second):
/// `cargo test -p app write_fusible_resistor_example -- --ignored`
#[test]
#[ignore]
fn write_fusible_resistor_example() {
    let root = examples_dir();
    let def = part_lib::series::by_name("NFR25").unwrap().part(10.0);
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "PULSE(0 12 10m 1u 1u 100 200)".into();
    label(&mut s, v, "+", "SUP");
    label(&mut s, v, "-", "GND");
    for (k, ohm) in ["240", "22", "2.2"].into_iter().enumerate() {
        let (n, y) = (k + 1, 20 * k as i32);
        let f = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (30, y), 0);
        label(&mut s, f, "1", "SUP");
        label(&mut s, f, "2", &format!("X{n}"));
        let r = s.add(Kind::Resistor, (50, y), 1);
        s.components[r].value = ohm.into();
        s.components[r].footprint = "R_2512".into();
        label(&mut s, r, "1", &format!("X{n}"));
        label(&mut s, r, "2", "GND");
    }
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "3".into(), tran_step: "1m".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("fusible_resistor.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/speaker_basics.schjson for the speaker / buzzer lesson: each is driven by its own 1 V AC source, so that
/// I(V1) and I(V2) tell the impedance (1 V / current). V1 -> an 8 ohm speaker: voice coil R1 8 ohm + L1 0.1 mH in series with the
/// mechanical resonance (R2 24 ohm || L2 2.12 mH || C1 33 uF, about 600 Hz). V2 -> a piezo buzzer: C2 15 nF in parallel with the series
/// resonance R3 1 kohm + L3 0.53 H + C3 3 nF (about 4 kHz): `cargo test -p app write_speaker_basics_example -- --ignored`
#[test]
#[ignore]
fn write_speaker_basics_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "0 AC 1".into();
    label(&mut s, v1, "+", "SPIN");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (0, 30), 0);
    s.components[v2].value = "0 AC 1".into();
    label(&mut s, v2, "+", "PZIN");
    label(&mut s, v2, "-", "GND");
    // the speaker
    basic_part(&mut s, Kind::Resistor, 20, 0, "8", "SPIN", "SP1");
    basic_part(&mut s, Kind::Inductor, 36, 0, "0.1m", "SP1", "SPM");
    basic_part(&mut s, Kind::Resistor, 52, 0, "24", "SPM", "GND");
    basic_part(&mut s, Kind::Inductor, 68, 0, "2.12m", "SPM", "GND");
    basic_part(&mut s, Kind::Capacitor, 84, 0, "33u", "SPM", "GND");
    // the piezo buzzer
    basic_part(&mut s, Kind::Capacitor, 20, 30, "15n", "PZIN", "GND");
    basic_part(&mut s, Kind::Resistor, 36, 30, "1k", "PZIN", "PZ1");
    basic_part(&mut s, Kind::Inductor, 52, 30, "0.53", "PZ1", "PZ2");
    basic_part(&mut s, Kind::Capacitor, 68, 30, "3n", "PZ2", "GND");
    std::fs::write(root.join("speaker_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/varistor_basics.schjson for the varistor lesson: V1 (12 V) -> R1 = 10 ohm -> node M with the varistor RV1
/// (DC sweep of V1 shows the clamping); V2 (a 100 V, 100 us surge) -> 10 ohm (R2) -> load R3 = 1 kohm (node A, unprotected) and ->
/// 10 ohm (R4) -> load R5 = 1 kohm with the varistor RV2 across it (node B): `cargo test -p app write_varistor_basics_example -- --ignored`
#[test]
#[ignore]
fn write_varistor_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "MOV_14V").unwrap();
    let mut s = sch_core::Schematic::default();
    let mov = |s: &mut sch_core::Schematic, x: i32, y: i32, a: &str, b: &str| {
        let i = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (x, y), 1);
        label(s, i, "1", a);
        label(s, i, "2", b);
    };
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "RAIL");
    label(&mut s, v1, "-", "GND");
    basic_part(&mut s, Kind::Resistor, 20, 0, "10", "RAIL", "M");
    mov(&mut s, 36, 0, "M", "GND");
    let v2 = s.add(Kind::VSource, (0, 30), 0);
    s.components[v2].value = "PULSE(0 100 1m 10u 10u 100u 5m)".into();
    label(&mut s, v2, "+", "SURGE");
    label(&mut s, v2, "-", "GND");
    basic_part(&mut s, Kind::Resistor, 20, 30, "10", "SURGE", "A");
    basic_part(&mut s, Kind::Resistor, 36, 30, "1k", "A", "GND");
    basic_part(&mut s, Kind::Resistor, 20, 50, "10", "SURGE", "B");
    basic_part(&mut s, Kind::Resistor, 36, 50, "1k", "B", "GND");
    mov(&mut s, 52, 50, "B", "GND");
    // the 12 V rail resistor and the surge source impedance do not carry power: the smallest body is enough
    std::fs::write(root.join("varistor_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/hall_basics.schjson for the Hall sensor lesson: V1 (5 V) powers an SS49E linear Hall sensor (U1); V2 gives
/// the magnetic field to its B pin (1 V = 100 G, 5 V at first = a magnet at 500 G); R1 = 100 kohm is the load (the ADC input):
/// `cargo test -p app write_hall_basics_example -- --ignored`
#[test]
#[ignore]
fn write_hall_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "SS49E").unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (0, 24), 0);
    s.components[v2].value = "5".into();
    label(&mut s, v2, "+", "FIELD");
    label(&mut s, v2, "-", "GND");
    let u = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (30, 0), 0);
    label(&mut s, u, "1", "VCC");
    label(&mut s, u, "2", "GND");
    label(&mut s, u, "3", "OUT");
    label(&mut s, u, "B", "FIELD");
    let r = s.add(Kind::Resistor, (50, 0), 1);
    s.components[r].value = "100k".into();
    label(&mut s, r, "1", "OUT");
    label(&mut s, r, "2", "GND");
    std::fs::write(root.join("hall_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/switch_basics.schjson for the switch lesson (a closed contact is a resistor): V1 (5 V) -> R1 = 0.05 ohm
/// (the contact) -> R2 = 47 ohm (the load); V2 (3.3 V) -> R3 = 10 kohm (pull-up) -> node SIG -> R4 = 0.05 ohm (the contact) -> GND:
/// `cargo test -p app write_switch_basics_example -- --ignored`
#[test]
#[ignore]
fn write_switch_basics_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let part = |s: &mut sch_core::Schematic, x: i32, y: i32, value: &str, a: &str, b: &str| {
        let i = s.add(Kind::Resistor, (x, y), 1);
        s.components[i].value = value.into();
        s.components[i].footprint = "R_2512".into();
        label(s, i, "1", a);
        label(s, i, "2", b);
    };
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    part(&mut s, 20, 0, "0.05", "VCC", "LOAD");
    part(&mut s, 36, 0, "47", "LOAD", "GND");
    let v2 = s.add(Kind::VSource, (0, 28), 0);
    s.components[v2].value = "3.3".into();
    label(&mut s, v2, "+", "V33");
    label(&mut s, v2, "-", "GND");
    part(&mut s, 20, 28, "10k", "V33", "SIG");
    part(&mut s, 36, 28, "0.05", "SIG", "GND");
    std::fs::write(root.join("switch_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/battery_basics.schjson for the battery lesson: a fresh AA alkaline cell (BT1) on 10 ohm (R1), a fresh 18650
/// Li-ion cell (BT2) on 22 ohm (R2) and a fresh CR2032 coin cell (BT3) on 1 kohm (R3), side by side:
/// `cargo test -p app write_battery_basics_example -- --ignored`
#[test]
#[ignore]
fn write_battery_basics_example() {
    let root = examples_dir();
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| k.starts_with(n)).unwrap();
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    for (y, name, ohm, plus, load) in [(0, "AA_ALKALINE", "10", "VAA", 1), (24, "LIION_18650", "22", "VLI", 2), (48, "CR2032", "1k", "VCOIN", 3)] {
        let def = find(name);
        let b = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (0, y), 0);
        label(&mut s, b, "1", plus);
        label(&mut s, b, "2", "GND");
        let r = s.add(Kind::Resistor, (24, y), 1);
        s.components[r].value = ohm.into();
        s.components[r].footprint = "R_2512".into();
        label(&mut s, r, "1", plus);
        label(&mut s, r, "2", "GND");
        let _ = load;
    }
    std::fs::write(root.join("battery_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/segment_basics.schjson for the 7-segment display lesson (a segment is an LED; only the lit ones are drawn):
/// V1 (5 V) -> R1 = 100 ohm shared by the 2 lit segments of a "1" (D1, D2); -> R2 = 100 ohm shared by the 7 segments of an "8"
/// (D3 - D9); -> a 330 ohm resistor for each of the 7 segments of an "8" (R3 - R9, D10 - D16):
/// `cargo test -p app write_segment_basics_example -- --ignored`
#[test]
#[ignore]
fn write_segment_basics_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    // a shared resistor and the LEDs of the lit segments in parallel after it
    let shared = |s: &mut sch_core::Schematic, y: i32, node: &str, leds: usize| {
        let r = s.add(Kind::Resistor, (20, y), 1);
        s.components[r].value = "100".into();
        s.components[r].footprint = "R_2512".into();
        label(s, r, "1", "VCC");
        label(s, r, "2", node);
        for k in 0..leds {
            let d = s.add(Kind::Led, (40 + 14 * k as i32, y), 0);
            label(s, d, "A", node);
            label(s, d, "K", "GND");
        }
    };
    shared(&mut s, 0, "C1", 2);
    shared(&mut s, 24, "C8", 7);
    // a resistor for every segment
    for k in 0..7 {
        let y = 48 + 12 * k;
        let r = s.add(Kind::Resistor, (20, y), 1);
        s.components[r].value = "330".into();
        label(&mut s, r, "1", "VCC");
        label(&mut s, r, "2", &format!("S{}", k + 1));
        let d = s.add(Kind::Led, (40, y), 0);
        label(&mut s, d, "A", &format!("S{}", k + 1));
        label(&mut s, d, "K", "GND");
    }
    std::fs::write(root.join("segment_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/analog_switch_basics.schjson for the analog switch lesson: two TMUX1101 (VDD = 5 V). U1 passes the 3 V
/// signal V1 to OUT, with the load R1 = 1 kohm (SEL V2 = 5 V: on). U2 is a sample-and-hold: V1 -> R2 = 1 kohm -> U2 -> HOLD with C1 = 10 nF,
/// SEL V3 is a pulse that is high from 10 us to 110 us: `cargo test -p app write_analog_switch_basics_example -- --ignored`
#[test]
#[ignore]
fn write_analog_switch_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "TMUX1101").unwrap();
    let mut s = sch_core::Schematic::default();
    let src = |s: &mut sch_core::Schematic, y: i32, value: &str, net: &str| {
        let v = s.add(Kind::VSource, (0, y), 0);
        s.components[v].value = value.into();
        label(s, v, "+", net);
        label(s, v, "-", "GND");
    };
    src(&mut s, 0, "3", "SIG");
    src(&mut s, 24, "5", "ON");
    src(&mut s, 48, "PULSE(0 5 10u 1n 1n 100u 400u)", "SAMPLE");
    src(&mut s, 72, "5", "VDD");
    // U1: the signal through the switch into a load
    let u1 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (30, 0), 0);
    label(&mut s, u1, "2", "SIG");
    label(&mut s, u1, "1", "OUT");
    label(&mut s, u1, "4", "ON");
    label(&mut s, u1, "5", "VDD");
    label(&mut s, u1, "3", "GND");
    let r1 = s.add(Kind::Resistor, (50, 0), 1);
    s.components[r1].value = "1k".into();
    label(&mut s, r1, "1", "OUT");
    label(&mut s, r1, "2", "GND");
    // U2: sample and hold
    let r2 = s.add(Kind::Resistor, (20, 40), 1);
    s.components[r2].value = "1k".into();
    label(&mut s, r2, "1", "SIG");
    label(&mut s, r2, "2", "SIN");
    let u2 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (40, 40), 0);
    label(&mut s, u2, "2", "SIN");
    label(&mut s, u2, "1", "HOLD");
    label(&mut s, u2, "4", "SAMPLE");
    label(&mut s, u2, "5", "VDD");
    label(&mut s, u2, "3", "GND");
    let c1 = s.add(Kind::Capacitor, (60, 40), 1);
    s.components[c1].value = "10n".into();
    label(&mut s, c1, "1", "HOLD");
    label(&mut s, c1, "2", "GND");
    // the leakage of the hold capacitor (and the way to a defined 0 V at the start)
    let r3 = s.add(Kind::Resistor, (80, 40), 1);
    s.components[r3].value = "100Meg".into();
    label(&mut s, r3, "1", "HOLD");
    label(&mut s, r3, "2", "GND");
    std::fs::write(root.join("analog_switch_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/bridge_basics.schjson for the diode bridge lesson: a 12 V rms (17 V peak) 50 Hz source V1 feeds a bridge of four
/// 1N4007 (D1 - D4: ACP/ACN to OUTA/GND) with R1 = 100 ohm and C1 = 470 uF; a second source V2 feeds a single 1N4007 (D5) with R2 = 100 ohm
/// and C2 = 470 uF (OUTB) for comparison; R3 = 1 Mohm ties the floating source V1 to GND:
/// `cargo test -p app write_bridge_basics_example -- --ignored`
#[test]
#[ignore]
fn write_bridge_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "1N4007").unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "SIN(0 17 50)".into();
    label(&mut s, v1, "+", "ACP");
    label(&mut s, v1, "-", "ACN");
    // the four diodes of the bridge: (anode, cathode)
    for (k, (a, c)) in [("ACP", "OUTA"), ("ACN", "OUTA"), ("GND", "ACP"), ("GND", "ACN")].into_iter().enumerate() {
        let d = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (24 + 20 * k as i32, 0), 0);
        label(&mut s, d, "A", a);
        label(&mut s, d, "K", c);
    }
    let r1 = s.add(Kind::Resistor, (110, 0), 1);
    s.components[r1].value = "100".into();
    s.components[r1].footprint = "R_2512".into();
    label(&mut s, r1, "1", "OUTA");
    label(&mut s, r1, "2", "GND");
    let c1 = s.add(Kind::Capacitor, (126, 0), 1);
    s.components[c1].value = "470u".into();
    label(&mut s, c1, "1", "OUTA");
    label(&mut s, c1, "2", "GND");
    let r3 = s.add(Kind::Resistor, (142, 0), 1);
    s.components[r3].value = "1Meg".into();
    label(&mut s, r3, "1", "ACN");
    label(&mut s, r3, "2", "GND");
    // the half-wave rectifier
    let v2 = s.add(Kind::VSource, (0, 40), 0);
    s.components[v2].value = "SIN(0 17 50)".into();
    label(&mut s, v2, "+", "HWIN");
    label(&mut s, v2, "-", "GND");
    let d5 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (24, 40), 0);
    label(&mut s, d5, "A", "HWIN");
    label(&mut s, d5, "K", "OUTB");
    let r2 = s.add(Kind::Resistor, (110, 40), 1);
    s.components[r2].value = "100".into();
    s.components[r2].footprint = "R_2512".into();
    label(&mut s, r2, "1", "OUTB");
    label(&mut s, r2, "2", "GND");
    let c2 = s.add(Kind::Capacitor, (126, 40), 1);
    s.components[c2].value = "470u".into();
    label(&mut s, c2, "1", "OUTB");
    label(&mut s, c2, "2", "GND");
    std::fs::write(root.join("bridge_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/eeprom_basics.schjson for the EEPROM (I2C) lesson: the SDA line is pulled up by R1 = 4.7 kohm to VCC = 3.3 V (V1)
/// and loaded by the bus capacitance C1 = 100 pF; an open-drain driver (a 2N7000, Q1) pulls it low while its gate V2 is high (a 100 kHz pulse):
/// `cargo test -p app write_eeprom_basics_example -- --ignored`
#[test]
#[ignore]
fn write_eeprom_basics_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "2N7000").unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "3.3".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (0, 24), 0);
    s.components[v2].value = "PULSE(0 3.3 1u 5n 5n 4u 10u)".into();
    label(&mut s, v2, "+", "DRV");
    label(&mut s, v2, "-", "GND");
    let r1 = s.add(Kind::Resistor, (24, 0), 1);
    s.components[r1].value = "4.7k".into();
    label(&mut s, r1, "1", "VCC");
    label(&mut s, r1, "2", "SDA");
    let c1 = s.add(Kind::Capacitor, (40, 0), 1);
    s.components[c1].value = "100p".into();
    label(&mut s, c1, "1", "SDA");
    label(&mut s, c1, "2", "GND");
    let q1 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (60, 0), 0);
    label(&mut s, q1, "3", "SDA");
    label(&mut s, q1, "2", "DRV");
    label(&mut s, q1, "1", "GND");
    std::fs::write(root.join("eeprom_basics.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/electrolytic_life.schjson for the electrolytic capacitor life lesson: a 5 V rail with a 0.5 V, 100 kHz ripple
/// (V1 = SIN(5 0.5 100k)) through R1 = 2 ohm into the 100 uF / 16 V electrolytic capacitor C1 (ripple 0.3 A rms at 100 kHz, 6000 h at 105 C):
/// `cargo test -p app write_electrolytic_life_example -- --ignored`
#[test]
#[ignore]
fn write_electrolytic_life_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "CE_100u_16V").unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "SIN(5 0.5 100k)".into();
    label(&mut s, v1, "+", "RIPPLE");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (20, 0), 1);
    s.components[r1].value = "2".into();
    label(&mut s, r1, "1", "RIPPLE");
    label(&mut s, r1, "2", "CAP");
    let c1 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (40, 0), 1);
    label(&mut s, c1, "1", "CAP");
    label(&mut s, c1, "2", "GND");
    std::fs::write(root.join("electrolytic_life.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/ldo_vs_buck.schjson for the LDO / switching comparison lesson: two supplies of 12 V (V1, V2) and two 40 ohm
/// loads for 5 V: an AMS1117-5.0 linear regulator (U1 -> VOUT1, load R1) and the demo buck converter (U2, L1, D1, C1, divider R2 30k / R3 10k
/// -> VOUT2, load R4): `cargo test -p app write_ldo_vs_buck_example -- --ignored`
#[test]
#[ignore]
fn write_ldo_vs_buck_example() {
    let root = examples_dir();
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let (ldo, buck, diode) = (find("AMS1117-5.0"), find("BUCK_DEMO"), find("1N5819"));
    let mut s = sch_core::Schematic::default();
    let part = |s: &mut sch_core::Schematic, kind: Kind, x: i32, y: i32, value: &str, a: &str, b: &str| {
        let i = s.add(kind, (x, y), 1);
        s.components[i].value = value.into();
        if kind == Kind::Resistor && value == "40" {
            s.components[i].footprint = "R_2512".into();
        }
        label(s, i, "1", a);
        label(s, i, "2", b);
    };
    // the linear regulator
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "VIN1");
    label(&mut s, v1, "-", "GND");
    let u1 = s.add_custom(ldo.symbol(), &ldo.default_value(), &ldo.footprint_name(), (30, 0), 0);
    label(&mut s, u1, "3", "VIN1");
    label(&mut s, u1, "1", "GND");
    label(&mut s, u1, "2", "VOUT1");
    part(&mut s, Kind::Resistor, 50, 0, "40", "VOUT1", "GND");
    // the buck converter
    let v2 = s.add(Kind::VSource, (0, 40), 0);
    s.components[v2].value = "12".into();
    label(&mut s, v2, "+", "VIN2");
    label(&mut s, v2, "-", "GND");
    let u2 = s.add_custom(buck.symbol(), &buck.default_value(), &buck.footprint_name(), (30, 40), 0);
    label(&mut s, u2, "1", "VIN2");
    label(&mut s, u2, "2", "GND");
    label(&mut s, u2, "3", "SW");
    label(&mut s, u2, "4", "FB");
    part(&mut s, Kind::Inductor, 56, 40, "100u DCR=0.05", "SW", "VOUT2");
    let d1 = s.add_custom(diode.symbol(), &diode.default_value(), &diode.footprint_name(), (72, 40), 0);
    label(&mut s, d1, "A", "GND");
    label(&mut s, d1, "K", "SW");
    part(&mut s, Kind::Capacitor, 88, 40, "100u ESR=0.05", "VOUT2", "GND");
    part(&mut s, Kind::Resistor, 104, 40, "30k", "VOUT2", "FB");
    part(&mut s, Kind::Resistor, 120, 40, "10k", "FB", "GND");
    part(&mut s, Kind::Resistor, 136, 40, "40", "VOUT2", "GND");
    std::fs::write(root.join("ldo_vs_buck.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/switching_loss.schjson for the MOSFET switching loss lesson: 12 V (V1) -> a 12 ohm load R1 -> the drain of the IRLZ44N
/// (Q1); the gate is driven by V2 (a 5 V pulse, high from 0.1 us to 5.1 us, period 10 us) through Rg = R2 = 100 ohm:
/// `cargo test -p app write_switching_loss_example -- --ignored`
#[test]
#[ignore]
fn write_switching_loss_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "IRLZ44N").unwrap();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "VDD");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (20, 0), 1);
    s.components[r1].value = "12".into();
    s.components[r1].footprint = "R_2512".into();
    label(&mut s, r1, "1", "VDD");
    label(&mut s, r1, "2", "DRAIN");
    let v2 = s.add(Kind::VSource, (0, 30), 0);
    s.components[v2].value = "PULSE(0 5 100n 1n 1n 5u 10u)".into();
    label(&mut s, v2, "+", "DRV");
    label(&mut s, v2, "-", "GND");
    let r2 = s.add(Kind::Resistor, (20, 30), 1);
    s.components[r2].value = "100".into();
    label(&mut s, r2, "1", "DRV");
    label(&mut s, r2, "2", "GATE");
    let q1 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (40, 15), 0);
    label(&mut s, q1, "1", "GATE");
    label(&mut s, q1, "2", "DRAIN");
    label(&mut s, q1, "3", "GND");
    std::fs::write(root.join("switching_loss.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/diode_recovery.schjson for the diode reverse recovery lesson: the source V1 (+5 V, then -5 V from 15 us to 30 us)
/// drives three diodes through 10 ohm each: 1N4007 (R1, D1: its model gets a stored-charge time TT = 3 us for this sample), UF4007 (R2, D2:
/// TT = 40 ns) and the Schottky 1N5819 (R3, D3: no stored charge, a junction capacitance of 100 pF):
/// `cargo test -p app write_diode_recovery_example -- --ignored`
#[test]
#[ignore]
fn write_diode_recovery_example() {
    let root = examples_dir();
    let find = |n: &str, model: &str| {
        let mut d = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
        let sim = d.sim.as_mut().unwrap();
        sim.text = model.into();
        sim.limits = vec!["レッスン用に、逆回復が見えるよう、接合容量 CJO や蓄積時間 TT を足したモデルです。ライブラリの部品のモデルとは違います。".into()];
        // a name of its own: under the library's name it would be offered the library's model, and the lesson would show nothing
        d.name = format!("{n} (逆回復つき)");
        d
    };
    let diodes = [
        find("1N4007", ".model 1N4007 D(IS=76.9p N=1.45 RS=0.042 BV=1000 IBV=5u CJO=15p TT=3u)"),
        find("UF4007", ".model UF4007 D(IS=1n N=2.0 RS=0.3 BV=1000 IBV=5u CJO=15p TT=40n)"),
        find("1N5819", ".model 1N5819 D(IS=500n N=1.1 RS=0.04 BV=40 IBV=1m CJO=100p)"),
    ];
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    // starts at 0 V (so that the DC point carries no current), +5 V from 0.5 us, -5 V from 15 us to 30 us
    s.components[v1].value = "PWL(0 0 0.5u 0 0.51u 5 15u 5 15.01u -5 30u -5 30.01u 0)".into();
    label(&mut s, v1, "+", "DRIVE");
    label(&mut s, v1, "-", "GND");
    for (k, def) in diodes.iter().enumerate() {
        let y = 20 * k as i32;
        let r = s.add(Kind::Resistor, (20, y), 1);
        s.components[r].value = "10".into();
        label(&mut s, r, "1", "DRIVE");
        label(&mut s, r, "2", &format!("A{}", k + 1));
        let value = def.name.split(' ').next().unwrap();
        let d = s.add_custom(def.symbol(), value, &def.footprint_name(), (40, y), 0);
        label(&mut s, d, "A", &format!("A{}", k + 1));
        label(&mut s, d, "K", "GND");
    }
    std::fs::write(root.join("diode_recovery.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/slew_rate.schjson for the op-amp slew rate lesson: three voltage followers on +-5 V. U1 (a slow op-amp, LM358
/// 0.3 V/us) follows a 0 - 2 V pulse (V1); U2 (the same slow op-amp) and U3 (a fast one, TL072 20 V/us) follow a 100 kHz sine of 2 V peak
/// (V2 through the divider R1 = 1 ohm / R2 = 10 kohm, node IN2). The library models carry their data sheets' slew rates
/// (docs/models/opamps.md): `cargo test -p app write_slew_rate_example -- --ignored`
#[test]
#[ignore]
fn write_slew_rate_example() {
    let root = examples_dir();
    let lib = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let slow = lib("LM358");
    let fast = lib("TL072");
    let mut s = sch_core::Schematic::default();
    let src = |s: &mut sch_core::Schematic, y: i32, value: &str, plus: &str, minus: &str| {
        let v = s.add(Kind::VSource, (0, y), 0);
        s.components[v].value = value.into();
        label(s, v, "+", plus);
        label(s, v, "-", minus);
    };
    src(&mut s, 0, "PULSE(0 2 1u 1n 1n 20u 40u)", "IN1", "GND");
    src(&mut s, 24, "SIN(0 2 100k)", "SINE", "GND");
    src(&mut s, 48, "5", "VCC", "GND");
    src(&mut s, 72, "5", "GND", "VEE");
    let r1 = s.add(Kind::Resistor, (20, 100), 1);
    s.components[r1].value = "1".into();
    label(&mut s, r1, "1", "SINE");
    label(&mut s, r1, "2", "IN2");
    let r2 = s.add(Kind::Resistor, (36, 100), 1);
    s.components[r2].value = "10k".into();
    label(&mut s, r2, "1", "IN2");
    label(&mut s, r2, "2", "GND");
    // a voltage follower: IN+ = the input, IN- = OUT
    let follower = |s: &mut sch_core::Schematic, def: &part_lib::PartDef, x: i32, y: i32, input: &str, out: &str| {
        let u = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (x, y), 0);
        label(s, u, "3", input);
        label(s, u, "2", out);
        label(s, u, "1", out);
        label(s, u, "8", "VCC");
        label(s, u, "4", "VEE");
    };
    follower(&mut s, &slow, 70, 0, "IN1", "OUT1");
    follower(&mut s, &slow, 70, 30, "IN2", "OUT2");
    follower(&mut s, &fast, 70, 60, "IN2", "OUT3");
    std::fs::write(root.join("slew_rate.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/intro_ohm.schjson for the first lesson (voltage, current, resistance): a 5 V source V1 and a 1 kohm resistor R1,
/// joined by real wires with a ground symbol (so the learner sees what a drawn circuit is): `cargo test -p app write_intro_ohm_example -- --ignored`
#[test]
#[ignore]
fn write_intro_ohm_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    let r1 = s.add(Kind::Resistor, (14, 0), 1);
    s.components[r1].value = "1k".into();
    let pin = |s: &sch_core::Schematic, idx: usize, name: &str| s.components[idx].pins().into_iter().find(|(n, _)| n == name).unwrap().1;
    let vplus = pin(&s, v1, "+");
    let vminus = pin(&s, v1, "-");
    let mut ys = [pin(&s, r1, "1"), pin(&s, r1, "2")];
    ys.sort_by_key(|p| p.1);
    let (rtop, rbottom) = (ys[0], ys[1]);
    let (top, bottom) = (vplus.1.min(rtop.1) - 4, vminus.1.max(rbottom.1) + 4);
    let gnd = s.add(Kind::Ground, (7, bottom), 0);
    let _ = gnd;
    for (a, b) in [(vplus, (vplus.0, top)), ((vplus.0, top), (rtop.0, top)), ((rtop.0, top), rtop), (vminus, (vminus.0, bottom)), ((vminus.0, bottom), (7, bottom)), ((7, bottom), (rbottom.0, bottom)), ((rbottom.0, bottom), rbottom)] {
        s.wires.push(Wire { a, b });
    }
    std::fs::write(root.join("intro_ohm.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/intro_read.schjson for the second lesson (reading a drawn circuit): a divider drawn with net labels instead of wires:
/// V1 5 V (IN / GND), R1 1 kohm (IN -> MID), R2 1 kohm (MID -> GND): `cargo test -p app write_intro_read_example -- --ignored`
#[test]
#[ignore]
fn write_intro_read_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "IN");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (20, 0), 1);
    s.components[r1].value = "1k".into();
    label(&mut s, r1, "1", "IN");
    label(&mut s, r1, "2", "MID");
    let r2 = s.add(Kind::Resistor, (36, 0), 1);
    s.components[r2].value = "1k".into();
    label(&mut s, r2, "1", "MID");
    label(&mut s, r2, "2", "GND");
    std::fs::write(root.join("intro_read.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// A resistor between two nets (drawn upright, joined by labels), named `refdes` when it is given.
fn foundation_resistor(s: &mut sch_core::Schematic, x: i32, value: &str, top: &str, bottom: &str, refdes: Option<&str>) {
    let r = s.add(Kind::Resistor, (x, 0), 1);
    s.components[r].value = value.into();
    if let Some(name) = refdes {
        s.components[r].refdes = name.into();
    }
    label(s, r, "1", top);
    label(s, r, "2", bottom);
}

/// A voltage source between `plus` and GND, named `refdes` when it is given.
fn foundation_source(s: &mut sch_core::Schematic, x: i32, value: &str, plus: &str, refdes: Option<&str>) {
    let v = s.add(Kind::VSource, (x, 0), 0);
    s.components[v].value = value.into();
    if let Some(name) = refdes {
        s.components[v].refdes = name.into();
    }
    label(s, v, "+", plus);
    label(s, v, "-", "GND");
}

/// Generates the four circuits of the foundation path's own lessons (`lessons/foundation.rs`), drawn with net labels like intro_read:
/// basics_current (V1 5 V, R1 1k IN->MID, R2 1k MID->GND, R3 10k IN->GND), basics_open (V1 5 V, R1 1k IN->MID, R2 1k MID->GND,
/// R3 1G MID->GND: not joined yet), kirchhoff (V1 9 V, R1 1k IN->A, R2 1k and R3 2k A->GND) and thevenin (V1 10 V, R1 1k IN->A,
/// R2 1k A->GND, load RL 1k A->GND; the equivalent to fill in: VTH 1 V, RTH 1 ohm TH->OUT2, RL2 1k OUT2->GND):
/// `cargo test -p app write_foundation_examples -- --ignored`
#[test]
#[ignore]
fn write_foundation_examples() {
    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "5", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "MID", None);
    foundation_resistor(&mut s, 36, "1k", "MID", "GND", None);
    foundation_resistor(&mut s, 52, "10k", "IN", "GND", None);
    save_plain(&s, "basics_current");

    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "5", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "MID", None);
    foundation_resistor(&mut s, 36, "1k", "MID", "GND", None);
    foundation_resistor(&mut s, 52, "1G", "MID", "GND", None);
    save_plain(&s, "basics_open");

    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "9", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "A", None);
    foundation_resistor(&mut s, 36, "1k", "A", "GND", None);
    foundation_resistor(&mut s, 52, "2k", "A", "GND", None);
    save_plain(&s, "kirchhoff");

    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "10", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "A", None);
    foundation_resistor(&mut s, 36, "1k", "A", "GND", None);
    foundation_resistor(&mut s, 52, "1k", "A", "GND", Some("RL"));
    foundation_source(&mut s, 80, "1", "TH", Some("VTH"));
    foundation_resistor(&mut s, 100, "1", "TH", "OUT2", Some("RTH"));
    foundation_resistor(&mut s, 116, "1k", "OUT2", "GND", Some("RL2"));
    save_plain(&s, "thevenin");

    // the breadboard and meter lessons (proto_lessons.rs): a divider to measure (MID 2.5 V) and an LED to light and to break into
    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "5", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "MID", None);
    foundation_resistor(&mut s, 36, "1k", "MID", "GND", None);
    foundation_resistor(&mut s, 52, "330", "IN", "LEDA", None);
    let d = s.add(Kind::Led, (68, 0), 1);
    label(&mut s, d, "A", "LEDA");
    label(&mut s, d, "K", "GND");
    save_plain(&s, "proto_basics");
}

/// Generates the two circuits of the AC basics lessons (`lessons/ac_basics.rs`): ac_sine (V1 SIN 10 V peak 50 Hz with R1 1k on AC,
/// beside V2 5 V DC with R2 1k on DC, to compare the heat) and ac_phase (V1 SIN 1 V 1 kHz, R1 1k IN->OUT, C1 159n OUT->GND, whose
/// reactance at 1 kHz is 1k): `cargo test -p app write_ac_basics_examples -- --ignored`
#[test]
#[ignore]
fn write_ac_basics_examples() {
    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "SIN(0 10 50)", "AC", None);
    foundation_resistor(&mut s, 20, "1k", "AC", "GND", None);
    foundation_source(&mut s, 44, "5", "DC", None);
    foundation_resistor(&mut s, 64, "1k", "DC", "GND", None);
    save_plain(&s, "ac_sine");

    let mut s = sch_core::Schematic::default();
    foundation_source(&mut s, 0, "SIN(0 1 1k)", "IN", None);
    foundation_resistor(&mut s, 20, "1k", "IN", "OUT", None);
    let c = s.add(Kind::Capacitor, (36, 0), 1);
    s.components[c].value = "159n".into();
    label(&mut s, c, "1", "OUT");
    label(&mut s, c, "2", "GND");
    save_plain(&s, "ac_phase");
}

/// Generates docs/examples/crystal_response.schjson: the 16 MHz crystal in a 50 ohm line (V1 -> Y1 -> R1 to GND), for the
/// crystal lesson and its AC test: `cargo test -p app write_crystal_example -- --ignored`
#[test]
#[ignore]
fn write_crystal_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "XTAL_16MHz_3225").unwrap();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "SIN(0 1 16Meg) AC 1".into();
    label(&mut s, v, "+", "IN");
    label(&mut s, v, "-", "GND");
    let y = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (20, 0), 0);
    label(&mut s, y, "1", "IN");
    label(&mut s, y, "3", "OUT");
    label(&mut s, y, "2", "GND");
    label(&mut s, y, "4", "GND");
    let r = s.add(Kind::Resistor, (40, 0), 1);
    s.components[r].value = "50".into();
    label(&mut s, r, "1", "OUT");
    label(&mut s, r, "2", "GND");
    std::fs::write(root.join("crystal_response.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}
