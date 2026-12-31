//! The samples of supplies: regulators, rectifiers, protection, heat and batteries.

use super::*;

/// `label` for the n-th pin of the symbol.
fn label_nth(s: &mut sch_core::Schematic, idx: usize, pin: usize, text: &str) {
    let name = s.components[idx].pins()[pin].0.clone();
    label(s, idx, &name, text);
}

/// A two-pin part lying down, with a footprint of its own when one is given.
fn footed(s: &mut sch_core::Schematic, kind: Kind, value: &str, fp: &str, at: (i32, i32), pins: [(&str, &str); 2]) -> usize {
    let k = s.add(kind, at, 0);
    s.components[k].value = value.into();
    if !fp.is_empty() {
        s.components[k].footprint = fp.into();
    }
    for (pin, net) in pins {
        label(s, k, pin, net);
    }
    k
}

/// Generates docs/examples/usb_vbus.schjson: the 5 V of a USB port (V1) behind the host's port switch (R1 0.5 ohm), a cable
/// (L1 0.5 uH, R2 0.25 ohm), the device end VBUS with the bulk capacitor C1 (10 uF) and the device's load R3 (50 ohm = 100 mA); the
/// resistors are R_2512 so that the default stays inside their power rating:
/// `cargo test -p app write_usb_vbus_example -- --ignored`
#[test]
#[ignore]
fn write_usb_vbus_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "HOST");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r1].value = "0.5".into();
    s.components[r1].footprint = "R_2512".into();
    label(&mut s, r1, "1", "HOST");
    label(&mut s, r1, "2", "PORT");
    let l1 = s.add(Kind::Inductor, (24, 0), 1);
    s.components[l1].value = "500n".into();
    label(&mut s, l1, "1", "PORT");
    label(&mut s, l1, "2", "CABLE");
    let r2 = s.add(Kind::Resistor, (36, 0), 1);
    s.components[r2].value = "0.25".into();
    s.components[r2].footprint = "R_2512".into();
    label(&mut s, r2, "1", "CABLE");
    label(&mut s, r2, "2", "VBUS");
    let c1 = s.add(Kind::Capacitor, (48, 0), 1);
    s.components[c1].value = "10u".into();
    label(&mut s, c1, "1", "VBUS");
    label(&mut s, c1, "2", "GND");
    let r3 = s.add(Kind::Resistor, (60, 0), 1);
    s.components[r3].value = "50".into();
    s.components[r3].footprint = "R_2512".into();
    label(&mut s, r3, "1", "VBUS");
    label(&mut s, r3, "2", "GND");
    std::fs::write(root.join("usb_vbus.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/ldo_compare.schjson: two 3.3 V low-dropout regulators on one input (V1 = 5 V): U1 = AMS1117-3.3 (dropout
/// 1.1 V, up to 15 V in), U2 = MCP1700-3302 (dropout 0.2 V, up to 6 V in), each with a 33 ohm load (100 mA) and its capacitors:
/// `cargo test -p app write_ldo_example -- --ignored`
#[test]
#[ignore]
fn write_ldo_example() {
    let root = examples_dir();
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let (ams, mcp) = (find("AMS1117-3.3"), find("MCP1700-3302"));
    let pin = |d: &part_lib::PartDef, name: &str| d.pins.iter().find(|p| p.name == name).unwrap().number.clone();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "5".into();
    label(&mut s, v1, "+", "VIN");
    label(&mut s, v1, "-", "GND");
    let u1 = s.add_custom(ams.symbol(), &ams.default_value(), &ams.footprint_name(), (20, 0), 0);
    label(&mut s, u1, &pin(&ams, "IN"), "VIN");
    label(&mut s, u1, &pin(&ams, "GND"), "GND");
    label(&mut s, u1, &pin(&ams, "OUT"), "OUT1");
    let u2 = s.add_custom(mcp.symbol(), &mcp.default_value(), &mcp.footprint_name(), (20, 16), 0);
    label(&mut s, u2, &pin(&mcp, "VIN"), "VIN");
    label(&mut s, u2, &pin(&mcp, "GND"), "GND");
    label(&mut s, u2, &pin(&mcp, "VOUT"), "OUT2");
    // loads (33 ohm = 100 mA) and the capacitors the data sheets ask for
    for (k, (net, x)) in [("OUT1", 40), ("OUT2", 52)].into_iter().enumerate() {
        let r = s.add(Kind::Resistor, (x, 0), 1);
        s.components[r].value = "33".into();
        s.components[r].footprint = "R_2512".into();
        label(&mut s, r, "1", net);
        label(&mut s, r, "2", "GND");
        let c = s.add(Kind::Capacitor, (x, 14), 1);
        s.components[c].value = if k == 0 { "10u" } else { "1u" }.into();
        label(&mut s, c, "1", net);
        label(&mut s, c, "2", "GND");
    }
    let c = s.add(Kind::Capacitor, (64, 0), 1);
    s.components[c].value = "1u".into();
    label(&mut s, c, "1", "VIN");
    label(&mut s, c, "2", "GND");
    std::fs::write(root.join("ldo_compare.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/tl431_reference.schjson: a shunt regulator. V1 = 12 V, R1 = 390 ohm (from VIN to VOUT), U1 = TL431 (cathode on
/// VOUT, anode on GND, REF on the divider R2 = 10k from VOUT and R3 = 10k to GND: VOUT = 2.495 V x (1 + R2 / R3) = 5 V), R4 = the load (100k):
/// `cargo test -p app write_tl431_example -- --ignored`
#[test]
#[ignore]
fn write_tl431_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "TL431").unwrap();
    let pin = |name: &str| def.pins.iter().find(|p| p.name == name).unwrap().number.clone();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "VIN");
    label(&mut s, v1, "-", "GND");
    let r1 = s.add(Kind::Resistor, (12, 0), 1);
    s.components[r1].value = "390".into();
    s.components[r1].footprint = "R_2512".into();
    label(&mut s, r1, "1", "VIN");
    label(&mut s, r1, "2", "VOUT");
    let u1 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (26, 4), 0);
    label(&mut s, u1, &pin("CATHODE"), "VOUT");
    label(&mut s, u1, &pin("REF"), "REF");
    label(&mut s, u1, &pin("ANODE"), "GND");
    let r2 = s.add(Kind::Resistor, (40, 0), 1);
    s.components[r2].value = "10k".into();
    label(&mut s, r2, "1", "VOUT");
    label(&mut s, r2, "2", "REF");
    let r3 = s.add(Kind::Resistor, (50, 0), 1);
    s.components[r3].value = "10k".into();
    label(&mut s, r3, "1", "REF");
    label(&mut s, r3, "2", "GND");
    let r4 = s.add(Kind::Resistor, (62, 0), 1);
    s.components[r4].value = "100k".into();
    s.components[r4].footprint = "R_1206".into();
    label(&mut s, r4, "1", "VOUT");
    label(&mut s, r4, "2", "GND");
    std::fs::write(root.join("tl431_reference.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/flyback_coil.schjson: a relay coil (L1 100 mH + R1 100 ohm) switched on the low side by a 2N7000 (Q1) from
/// 12 V (V1); the gate is driven by a 5 V pin (V2, on at 1 ms for 3 ms). No flyback diode yet: the learner adds one (anode on DRAIN,
/// cathode on VCC): `cargo test -p app write_flyback_example -- --ignored`
#[test]
#[ignore]
fn write_flyback_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "2N7000").unwrap();
    let pin = |name: &str| def.pins.iter().find(|p| p.name == name).unwrap().number.clone();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let v2 = s.add(Kind::VSource, (12, 0), 0);
    s.components[v2].value = "PULSE(0 5 1m 1u 1u 3m 10m)".into();
    label(&mut s, v2, "+", "GATE");
    label(&mut s, v2, "-", "GND");
    let l1 = s.add(Kind::Inductor, (26, 0), 1);
    s.components[l1].value = "100m".into();
    label(&mut s, l1, "1", "VCC");
    label(&mut s, l1, "2", "COIL");
    let r1 = s.add(Kind::Resistor, (38, 0), 1);
    s.components[r1].value = "100".into();
    s.components[r1].footprint = "R_2512".into();
    label(&mut s, r1, "1", "COIL");
    label(&mut s, r1, "2", "DRAIN");
    let q1 = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (52, 0), 0);
    label(&mut s, q1, &pin("G"), "GATE");
    label(&mut s, q1, &pin("D"), "DRAIN");
    label(&mut s, q1, &pin("S"), "GND");
    std::fs::write(root.join("flyback_coil.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/coin_cell_led.schjson (CR2032 -> resistor -> LED):
/// `cargo test -p app write_coin_cell_example -- --ignored`
#[test]
#[ignore]
fn write_coin_cell_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "CR2032").unwrap();
    let mut s = sch_core::Schematic::default();
    let bt = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (0, 0), 0);
    let r = s.add(Kind::Resistor, (20, 0), 0);
    s.components[r].value = "100".into();
    let d = s.add(Kind::Led, (34, 0), 0);
    label(&mut s, bt, "1", "VBAT");
    label(&mut s, bt, "2", "GND");
    label(&mut s, r, "1", "VBAT");
    label(&mut s, r, "2", "N1");
    label(&mut s, d, "A", "N1");
    label(&mut s, d, "K", "GND");
    std::fs::write(root.join("coin_cell_led.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/bridge_rectifier.schjson (100 V AC -> transformer -> bridge -> smoothing):
/// `cargo test -p app write_rectifier_example -- --ignored`
#[test]
#[ignore]
fn write_rectifier_example() {
    let root = examples_dir();
    let def = part_lib::EXAMPLES
        .iter()
        .map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap())
        .find(|d| d.name == "TR100_12V_5VA")
        .unwrap();
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "SIN(0 141.4 50) AC 1".into();
    let t = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (16, 0), 0);
    let mut diodes = vec![];
    for (k, x) in [(0, 40), (1, 52), (2, 64), (3, 76)] {
        diodes.push(s.add(Kind::Diode, (x, 0), 0));
        s.components[diodes[k]].value = "1N4007".into();
    }
    let c = s.add(Kind::Capacitor, (92, 0), 1);
    s.components[c].value = "1000u".into();
    let r = s.add(Kind::Resistor, (104, 0), 1);
    s.components[r].value = "100".into();
    // a short wire out of the pin, with the net name at its end (so the name does not sit on the symbol)
    for (i, p) in s.components[t].pins().iter().enumerate() { println!("T pin {i} {:?} {:?}", p.0, p.1); }
    for (i, p) in s.components[diodes[0]].pins().iter().enumerate() { println!("D pin {i} {:?} {:?}", p.0, p.1); }
    label_nth(&mut s, v, 0, "MAINS");
    label_nth(&mut s, v, 1, "GND");
    label_nth(&mut s, t, 0, "MAINS");
    label_nth(&mut s, t, 1, "GND");
    label_nth(&mut s, t, 2, "AC1");
    label_nth(&mut s, t, 3, "AC2");
    // pins of a diode: 0 = anode, 1 = cathode
    for (k, (a, kk)) in [("AC1", "VDC"), ("AC2", "VDC"), ("GND", "AC1"), ("GND", "AC2")].iter().enumerate() {
        label_nth(&mut s, diodes[k], 0, a);
        label_nth(&mut s, diodes[k], 1, kk);
    }
    label_nth(&mut s, c, 0, "VDC");
    label_nth(&mut s, c, 1, "GND");
    label_nth(&mut s, r, 0, "VDC");
    label_nth(&mut s, r, 1, "GND");
    std::fs::write(root.join("bridge_rectifier.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/variable_supply.schjson (100 V AC -> transformer -> bridge -> smoothing -> LM317 whose
/// R2 is the output dial, 100 ohm load): `cargo test -p app write_variable_supply_example -- --ignored`
#[test]
#[ignore]
fn write_variable_supply_example() {
    let root = examples_dir();
    let (tr, reg) = (library_part("TR100_12V_5VA"), library_part("LM317"));
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "SIN(0 141.4 50) AC 1".into();
    let t = s.add_custom(tr.symbol(), &tr.default_value(), &tr.footprint_name(), (16, 0), 0);
    let mut diodes = vec![];
    for x in [40, 52, 64, 76] {
        let d = s.add(Kind::Diode, (x, 0), 0);
        s.components[d].value = "1N4007".into();
        diodes.push(d);
    }
    let c1 = s.add(Kind::Capacitor, (92, 0), 1);
    s.components[c1].value = "1000u".into();
    let u1 = s.add_custom(reg.symbol(), &reg.default_value(), &reg.footprint_name(), (116, -4), 0);
    // R1 (OUT-ADJ) is fixed, R2 (ADJ-GND) is the dial
    let r1 = s.add(Kind::Resistor, (134, -10), 1);
    s.components[r1].value = "240".into();
    let r2 = s.add(Kind::Resistor, (134, 6), 1);
    s.components[r2].value = "1.2k".into();
    let c2 = s.add(Kind::Capacitor, (148, 4), 1);
    s.components[c2].value = "1u".into();
    let r3 = s.add(Kind::Resistor, (162, 4), 1);
    s.components[r3].value = "100".into();
    s.components[r3].footprint = "R_2512".into();
    // a short wire out of the pin, with the net name at its end (so the name does not sit on the symbol)
    label_nth(&mut s, v, 0, "MAINS");
    label_nth(&mut s, v, 1, "GND");
    label_nth(&mut s, t, 0, "MAINS");
    label_nth(&mut s, t, 1, "GND");
    label_nth(&mut s, t, 2, "AC1");
    label_nth(&mut s, t, 3, "AC2");
    // pins of a diode: 0 = anode, 1 = cathode
    for (k, (a, kk)) in [("AC1", "VDC"), ("AC2", "VDC"), ("GND", "AC1"), ("GND", "AC2")].iter().enumerate() {
        label_nth(&mut s, diodes[k], 0, a);
        label_nth(&mut s, diodes[k], 1, kk);
    }
    label_nth(&mut s, c1, 0, "VDC");
    label_nth(&mut s, c1, 1, "GND");
    label_pin(&mut s, u1, "3", "VDC");
    label_pin(&mut s, u1, "2", "VOUT");
    label_pin(&mut s, u1, "1", "ADJ");
    label_nth(&mut s, r1, 0, "VOUT");
    label_nth(&mut s, r1, 1, "ADJ");
    label_nth(&mut s, r2, 0, "ADJ");
    label_nth(&mut s, r2, 1, "GND");
    label_nth(&mut s, c2, 0, "VOUT");
    label_nth(&mut s, c2, 1, "GND");
    label_nth(&mut s, r3, 0, "VOUT");
    label_nth(&mut s, r3, 1, "GND");
    std::fs::write(root.join("variable_supply.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/series_regulator.schjson (TL431 2.5 V reference + LM358 + NPN pass transistor
/// and feedback divider -> 5 V, 100 ohm load):
/// `cargo test -p app write_series_regulator_example -- --ignored`
#[test]
#[ignore]
fn write_series_regulator_example() {
    let root = examples_dir();
    let (z, q, op) = (library_part("TL431"), library_part("2N3904"), library_part("LM358"));
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "9".into();
    let r1 = s.add(Kind::Resistor, (14, -10), 0);
    s.components[r1].value = "1k".into();
    s.components[r1].footprint = "R_1206".into();
    let d1 = s.add_custom(z.symbol(), &z.default_value(), &z.footprint_name(), (28, 0), 0);
    let u = s.add_custom(op.symbol(), &op.default_value(), &op.footprint_name(), (44, -4), 0);
    let q1 = s.add_custom(q.symbol(), &q.default_value(), &q.footprint_name(), (62, -8), 0);
    let r2 = s.add(Kind::Resistor, (78, 4), 1);
    s.components[r2].value = "100".into();
    s.components[r2].footprint = "R_2512".into();
    let r3 = s.add(Kind::Resistor, (62, 10), 1);
    s.components[r3].value = "10k".into();
    let r4 = s.add(Kind::Resistor, (50, 14), 1);
    s.components[r4].value = "10k".into();
    label_pin(&mut s, v1, "+", "VIN");
    label_pin(&mut s, v1, "-", "GND");
    label_pin(&mut s, r1, "1", "VIN");
    label_pin(&mut s, r1, "2", "VREF");
    // TL431 as a 2.5 V reference: REF tied to the cathode
    label_pin(&mut s, d1, "1", "VREF");
    label_pin(&mut s, d1, "2", "VREF");
    label_pin(&mut s, d1, "3", "GND");
    label_pin(&mut s, u, "3", "VREF");
    label_pin(&mut s, u, "2", "FB");
    label_pin(&mut s, u, "1", "DRIVE");
    label_pin(&mut s, u, "8", "VIN");
    label_pin(&mut s, u, "4", "GND");
    for (pin, net) in [("C", "VIN"), ("B", "DRIVE"), ("E", "VOUT")] {
        let num = q.pins.iter().find(|p| p.name == pin).map(|p| p.number.clone()).unwrap();
        label_pin(&mut s, q1, &num, net);
    }
    label_pin(&mut s, r3, "1", "VOUT");
    label_pin(&mut s, r3, "2", "FB");
    label_pin(&mut s, r4, "1", "FB");
    label_pin(&mut s, r4, "2", "GND");
    label_pin(&mut s, r2, "1", "VOUT");
    label_pin(&mut s, r2, "2", "GND");
    std::fs::write(root.join("series_regulator.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/regulator_78xx.schjson (12 V -> LM7805 with 0.33 uF / 0.1 uF capacitors, 100 ohm load):
/// `cargo test -p app write_78xx_example -- --ignored`
#[test]
#[ignore]
fn write_78xx_example() {
    let root = examples_dir();
    let u = library_part("LM7805");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    let c1 = s.add(Kind::Capacitor, (14, 4), 1);
    s.components[c1].value = "330n".into();
    let u1 = s.add_custom(u.symbol(), &u.default_value(), &u.footprint_name(), (30, -4), 0);
    let c2 = s.add(Kind::Capacitor, (46, 4), 1);
    s.components[c2].value = "100n".into();
    let r2 = s.add(Kind::Resistor, (60, 4), 1);
    s.components[r2].value = "100".into();
    s.components[r2].footprint = "R_2512".into();
    label_pin(&mut s, v1, "+", "VIN");
    label_pin(&mut s, v1, "-", "GND");
    label_pin(&mut s, c1, "1", "VIN");
    label_pin(&mut s, c1, "2", "GND");
    label_pin(&mut s, u1, "1", "VIN");
    label_pin(&mut s, u1, "2", "GND");
    label_pin(&mut s, u1, "3", "VOUT");
    label_pin(&mut s, c2, "1", "VOUT");
    label_pin(&mut s, c2, "2", "GND");
    label_pin(&mut s, r2, "1", "VOUT");
    label_pin(&mut s, r2, "2", "GND");
    std::fs::write(root.join("regulator_78xx.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/reverse_protection.schjson (9 V source feeding three 330 ohm loads: bare, behind a
/// Schottky diode, behind a P-channel MOSFET; set V1 to -9 to connect the supply backwards):
/// `cargo test -p app write_protection_example -- --ignored`
#[test]
#[ignore]
fn write_protection_example() {
    let root = examples_dir();
    let (d, q) = (library_part("1N5819"), library_part("AO3401A"));
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "9".into();
    let r3 = s.add(Kind::Resistor, (20, -16), 1);
    s.components[r3].value = "330".into();
    s.components[r3].footprint = "R_2512".into();
    let d1 = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (16, 0), 0);
    let r1 = s.add(Kind::Resistor, (34, 4), 1);
    s.components[r1].value = "330".into();
    s.components[r1].footprint = "R_2512".into();
    let q1 = s.add_custom(q.symbol(), &q.default_value(), &q.footprint_name(), (16, 16), 0);
    let r2 = s.add(Kind::Resistor, (34, 20), 1);
    s.components[r2].value = "330".into();
    s.components[r2].footprint = "R_2512".into();
    label_pin(&mut s, v1, "+", "VIN");
    label_pin(&mut s, v1, "-", "GND");
    label_pin(&mut s, r3, "1", "VIN");
    label_pin(&mut s, r3, "2", "GND");
    label_pin(&mut s, d1, "A", "VIN");
    label_pin(&mut s, d1, "K", "OUT_D");
    label_pin(&mut s, r1, "1", "OUT_D");
    label_pin(&mut s, r1, "2", "GND");
    for (pin, net) in [("D", "VIN"), ("G", "GND"), ("S", "OUT_M")] {
        let num = q.pins.iter().find(|p| p.name == pin).map(|p| p.number.clone()).unwrap();
        label_pin(&mut s, q1, &num, net);
    }
    label_pin(&mut s, r2, "1", "OUT_M");
    label_pin(&mut s, r2, "2", "GND");
    std::fs::write(root.join("reverse_protection.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/misuse_protection.schjson (candidate V14, "使う人の誤り"): a 12 V input with a 1 A fuse, a reverse-protection
/// Schottky diode and an LM7805 (in to 35 V) to 5 V, an LED, and an output to the header J1 through 470 ohm. Every usual mistake (the
/// supply reversed, 15 V, the output shorted) leaves it safe; VIN shorted blows the fuse:
/// `cargo test -p app write_misuse_example -- --ignored`
#[test]
#[ignore]
fn write_misuse_example() {
    let root = examples_dir();
    let (f, d, u) = (library_part("FUSE_1A"), library_part("1N5819"), library_part("LM7805"));
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    let f1 = s.add_custom(f.symbol(), &f.default_value(), &f.footprint_name(), (12, -8), 0);
    let d1 = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (24, -8), 0);
    let c1 = s.add(Kind::Capacitor, (34, 4), 1);
    s.components[c1].value = "330n".into();
    let u1 = s.add_custom(u.symbol(), &u.default_value(), &u.footprint_name(), (46, -4), 0);
    let c2 = s.add(Kind::Capacitor, (60, 4), 1);
    s.components[c2].value = "100n".into();
    let r1 = s.add(Kind::Resistor, (70, 4), 1);
    s.components[r1].value = "1k".into();
    let d2 = s.add(Kind::Led, (70, 16), 1);
    let r2 = s.add(Kind::Resistor, (82, -4), 0);
    s.components[r2].value = "470".into();
    let j1 = s.add(Kind::Header(2), (96, -4), 0);
    for (c, pin, net) in [
        (v1, "+", "VIN_RAW"),
        (v1, "-", "GND"),
        (f1, "1", "VIN_RAW"),
        (f1, "2", "VF"),
        (d1, "A", "VF"),
        (d1, "K", "VIN"),
        (c1, "1", "VIN"),
        (c1, "2", "GND"),
        (u1, "1", "VIN"),
        (u1, "2", "GND"),
        (u1, "3", "5V"),
        (c2, "1", "5V"),
        (c2, "2", "GND"),
        (r1, "1", "5V"),
        (r1, "2", "LEDA"),
        (d2, "A", "LEDA"),
        (d2, "K", "GND"),
        (r2, "1", "5V"),
        (r2, "2", "OUT"),
        (j1, "1", "OUT"),
        (j1, "2", "GND"),
    ] {
        label_pin(&mut s, c, pin, net);
    }
    std::fs::write(root.join("misuse_protection.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/power_supply.schjson (the final challenge's answer: 12 V -> reverse-protection
/// Schottky diode -> LM7805 with its two capacitors -> 5 V):
/// `cargo test -p app write_power_supply_example -- --ignored`
#[test]
#[ignore]
fn write_power_supply_example() {
    let root = examples_dir();
    let (d, u) = (library_part("1N5819"), library_part("LM7805"));
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    let d1 = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (14, -8), 0);
    let c1 = s.add(Kind::Capacitor, (28, 4), 1);
    s.components[c1].value = "330n".into();
    let u1 = s.add_custom(u.symbol(), &u.default_value(), &u.footprint_name(), (42, -4), 0);
    let c2 = s.add(Kind::Capacitor, (58, 4), 1);
    s.components[c2].value = "100n".into();
    label_pin(&mut s, v1, "+", "VIN");
    label_pin(&mut s, v1, "-", "GND");
    label_pin(&mut s, d1, "A", "VIN");
    label_pin(&mut s, d1, "K", "VPROT");
    label_pin(&mut s, c1, "1", "VPROT");
    label_pin(&mut s, c1, "2", "GND");
    label_pin(&mut s, u1, "1", "VPROT");
    label_pin(&mut s, u1, "2", "GND");
    label_pin(&mut s, u1, "3", "VOUT");
    label_pin(&mut s, c2, "1", "VOUT");
    label_pin(&mut s, c2, "2", "GND");
    std::fs::write(root.join("power_supply.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/three_phase_wye.schjson (3-phase source -> three 100 ohm loads, wye) and
/// docs/examples/three_phase_rectifier.schjson (3-phase source -> 6-diode bridge -> 470 uF + 100 ohm):
/// `cargo test -p app write_three_phase_examples -- --ignored`
#[test]
#[ignore]
fn write_three_phase_examples() {
    let root = examples_dir();
    let src = library_part("AC3P_10V_50Hz");

    // wye load: the source's N is ground, each phase drives its own resistor
    let mut s = sch_core::Schematic::default();
    let u = s.add_custom(src.symbol(), &src.default_value(), &src.footprint_name(), (0, 0), 0);
    for (pin, net) in [("1", "A"), ("2", "B"), ("3", "C"), ("4", "GND")] {
        label_pin(&mut s, u, pin, net);
    }
    for (x, net) in [(30, "A"), (42, "B"), (54, "C")] {
        let r = s.add(Kind::Resistor, (x, 0), 1);
        s.components[r].value = "100".into();
        label_pin(&mut s, r, "1", net);
        label_pin(&mut s, r, "2", "GND");
    }
    std::fs::write(root.join("three_phase_wye.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();

    // 6-pulse bridge: upper diodes feed VDC, lower diodes return from GND (N is tied to GND only through 1 Mohm,
    // so the source has a voltage reference without carrying load current)
    let mut s = sch_core::Schematic::default();
    let rn = s.add(Kind::Resistor, (20, 16), 1);
    s.components[rn].value = "1Meg".into();
    label_pin(&mut s, rn, "1", "N");
    label_pin(&mut s, rn, "2", "GND");
    for (k, phase) in ["A", "B", "C"].iter().enumerate() {
        let x = 40 + 12 * k as i32;
        let up = s.add(Kind::Diode, (x, -8), 0);
        s.components[up].value = "1N4007".into();
        // pins of a diode: 0 = anode, 1 = cathode
        label_pin(&mut s, up, "A", phase);
        label_pin(&mut s, up, "K", "VDC");
        let low = s.add(Kind::Diode, (x, 8), 0);
        s.components[low].value = "1N4007".into();
        label_pin(&mut s, low, "A", "GND");
        label_pin(&mut s, low, "K", phase);
    }
    let c = s.add(Kind::Capacitor, (84, 0), 1);
    s.components[c].value = "470u".into();
    let r = s.add(Kind::Resistor, (96, 0), 1);
    s.components[r].value = "100".into();
    for comp in [c, r] {
        label_pin(&mut s, comp, "1", "VDC");
        label_pin(&mut s, comp, "2", "GND");
    }
    // the source goes in last so that VDC comes first in the signal list (the transient view shows the first four)
    let u = s.add_custom(src.symbol(), &src.default_value(), &src.footprint_name(), (0, 0), 0);
    for (pin, net) in [("1", "A"), ("2", "B"), ("3", "C"), ("4", "N")] {
        label_pin(&mut s, u, pin, net);
    }
    std::fs::write(root.join("three_phase_rectifier.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// The heat-sink sample: the same LM7805 (TO-220) twice, 12 V in and a 0.5 A load each, U1 bare and U2 on a heat sink.
fn heatsink_schematic() -> sch_core::Schematic {
    let u = library_part("LM7805");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label_pin(&mut s, v1, "+", "VIN");
    label_pin(&mut s, v1, "-", "GND");
    for (k, out) in [(0, "VOUT1"), (1, "VOUT2")] {
        let y = k * 30;
        let ui = s.add_custom(u.symbol(), &u.default_value(), &u.footprint_name(), (30, y - 4), 0);
        // the data sheet's θ from the junction to the air (the library part's row "50℃/W", TO-220 standing in the air)
        s.components[ui].theta = 50.0;
        if k == 1 {
            // a small clip-on heat sink: about 10 K/W from the case to the air, the grease included
            s.components[ui].heatsink = 10.0;
        }
        let c = s.add(Kind::Capacitor, (46, y + 4), 1);
        s.components[c].value = "100n".into();
        // the load: 0.5 A drawn from the output (a test source, as an electronic load would)
        let i = s.add(Kind::ISource, (62, y + 4), 1);
        s.components[i].value = "0.5".into();
        label_pin(&mut s, ui, "1", "VIN");
        label_pin(&mut s, ui, "2", "GND");
        label_pin(&mut s, ui, "3", out);
        label_pin(&mut s, c, "1", out);
        label_pin(&mut s, c, "2", "GND");
        label_pin(&mut s, i, "-", out);
        label_pin(&mut s, i, "+", "GND");
    }
    s
}

/// The power budget sample: 9 V → LM7805 → 5 V (150 mA of load) → MCP1700 → 3.3 V (120 mA of load), each regulator with the
/// capacitors its data sheet asks for. The loads are test current sources (a motor driver and LEDs on 5 V, a microcontroller and a
/// radio on 3.3 V), as an electronic load would be.
fn power_budget_schematic() -> sch_core::Schematic {
    let (big, small) = (library_part("LM7805"), library_part("MCP1700-3302"));
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "9".into();
    label_pin(&mut s, v1, "+", "VIN");
    label_pin(&mut s, v1, "-", "GND");
    // (part, input net, output net, x, load on the output)
    for (k, (part, input, output, load)) in [(&big, "VIN", "5V", "150m"), (&small, "5V", "3V3", "120m")].into_iter().enumerate() {
        let x = 30 + 50 * k as i32;
        let u = s.add_custom(part.symbol(), &part.default_value(), &part.footprint_name(), (x, -4), 0);
        if k == 0 {
            // the data sheet's θ from the junction to the air (TO-220 standing in the air)
            s.components[u].theta = 50.0;
        }
        let (i, o, g) = (big_or_small_pin(part, "IN"), big_or_small_pin(part, "OUT"), big_or_small_pin(part, "GND"));
        label_pin(&mut s, u, &i, input);
        label_pin(&mut s, u, &o, output);
        label_pin(&mut s, u, &g, "GND");
        // the data sheet's capacitors (the part's companions): on the input and on the output
        for (n, comp) in part.companions.iter().enumerate() {
            let c = s.add(Kind::Capacitor, (x - 8 + 16 * n as i32, 14), 1);
            s.components[c].value = comp.value.clone();
            label_pin(&mut s, c, "1", if comp.pin == i { input } else { output });
            label_pin(&mut s, c, "2", "GND");
        }
        let l = s.add(Kind::ISource, (x + 16, 14), 1);
        s.components[l].value = load.into();
        label_pin(&mut s, l, "-", output);
        label_pin(&mut s, l, "+", "GND");
    }
    s
}

/// The number of a library part's pin by its name (`IN` also finds `VIN`).
fn big_or_small_pin(part: &part_lib::PartDef, name: &str) -> String {
    part.pins.iter().find(|p| p.name == name || p.name == format!("V{name}")).map(|p| p.number.clone()).unwrap_or_else(|| panic!("no pin {name}"))
}

/// Generates docs/examples/power_budget.schjson: `cargo test -p app write_power_budget_example -- --ignored`
#[test]
#[ignore]
fn write_power_budget_example() {
    let root = examples_dir();
    std::fs::write(root.join("power_budget.schjson"), serde_json::to_string_pretty(&power_budget_schematic()).unwrap()).unwrap();
}

#[test]
fn power_budget_sample_is_what_the_generator_makes() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/power_budget.schjson");
    let s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(s, power_budget_schematic(), "regenerate with write_power_budget_example");
}

/// The inrush sample: 12 V → 1N4007 (reverse-polarity protection, rated 1 A) → 1000 µF → LM7805 (its 330 nF and 100 nF) → 5 V with
/// 100 mA of load. Switched on, the empty 1000 µF draws tens of amperes through the diode for a fraction of a millisecond.
fn inrush_schematic() -> sch_core::Schematic {
    let (diode, bulk, reg) = (library_part("1N4007"), library_part("EEUFR1C102"), library_part("LM7805"));
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label_pin(&mut s, v1, "+", "VIN");
    label_pin(&mut s, v1, "-", "GND");
    let d = s.add_custom(diode.symbol(), &diode.default_value(), &diode.footprint_name(), (16, -4), 0);
    label_pin(&mut s, d, "A", "VIN");
    label_pin(&mut s, d, "K", "VD");
    let c = s.add_custom(bulk.symbol(), &bulk.default_value(), &bulk.footprint_name(), (30, 8), 1);
    label_pin(&mut s, c, "1", "VD");
    label_pin(&mut s, c, "2", "GND");
    let u = s.add_custom(reg.symbol(), &reg.default_value(), &reg.footprint_name(), (50, -4), 0);
    label_pin(&mut s, u, "1", "VD");
    label_pin(&mut s, u, "2", "GND");
    label_pin(&mut s, u, "3", "5V");
    for (k, comp) in reg.companions.iter().enumerate() {
        let cap = s.add(Kind::Capacitor, (44 + 16 * k as i32, 14), 1);
        s.components[cap].value = comp.value.clone();
        label_pin(&mut s, cap, "1", if comp.pin == "1" { "VD" } else { "5V" });
        label_pin(&mut s, cap, "2", "GND");
    }
    let l = s.add(Kind::ISource, (76, 14), 1);
    s.components[l].value = "100m".into();
    label_pin(&mut s, l, "-", "5V");
    label_pin(&mut s, l, "+", "GND");
    s
}

/// Generates docs/examples/inrush.schjson: `cargo test -p app write_inrush_example -- --ignored`
#[test]
#[ignore]
fn write_inrush_example() {
    let root = examples_dir();
    std::fs::write(root.join("inrush.schjson"), serde_json::to_string_pretty(&inrush_schematic()).unwrap()).unwrap();
}

#[test]
fn inrush_sample_is_what_the_generator_makes() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/inrush.schjson");
    let s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(s, inrush_schematic(), "regenerate with write_inrush_example");
}

/// Generates docs/examples/regulator_heatsink.schjson: `cargo test -p app write_heatsink_example -- --ignored`
#[test]
#[ignore]
fn write_heatsink_example() {
    let root = examples_dir();
    std::fs::write(root.join("regulator_heatsink.schjson"), serde_json::to_string_pretty(&heatsink_schematic()).unwrap()).unwrap();
}

/// The heat-sink sample as shipped: both regulators drop 7 V at 0.5 A (3.5 W). U1 alone climbs 175 K, past its junction's limit; U2's
/// heat sink takes the case side of θ (50 − θjc) down beside 10 K/W, and it stays near 48 K. The output is 5 V on both.
#[test]
fn heatsink_sample_keeps_the_regulator_on_the_sink_cool() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/regulator_heatsink.schjson");
    let s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(s, heatsink_schematic(), "regenerate with write_heatsink_example");
    let c = sim_core::from_schematic(&s).unwrap();
    let heaters = sim_core::heaters_from_schematic(&s, &c, &Default::default());
    let h = sim_core::self_heat(&c, &heaters, 25.0).unwrap();
    let part = |n: &str| h.parts.iter().find(|p| p.name == n).unwrap();
    let (u1, u2) = (part("U1"), part("U2"));
    assert!((u1.power - 3.5).abs() < 0.1 && (u2.power - 3.5).abs() < 0.1, "{u1:?} {u2:?}");
    assert!(u1.rise > 160.0, "{u1:?}");
    assert!((40.0..55.0).contains(&u2.rise), "{u2:?}");
    for out in ["VOUT1", "VOUT2"] {
        assert!((h.warm.voltage(out).unwrap() - 5.0).abs() < 0.3, "{out}");
    }
}

/// Generates docs/examples/battery_life.schjson for the battery life analysis (B2): a Li-ion 18650 cell (BT1) feeds an MCP1700 3.3 V
/// regulator (U1, 1 uF on each side); the load (I1) is a microcontroller that sleeps at 1 mA and wakes every 100 ms for 5 ms at
/// 100 mA (a radio sending). Swapping U1 for the AMS1117-3.3 (dropout 1.1 V) shows the circuit stopping with charge still left:
/// `cargo test -p app write_battery_life_example -- --ignored`
#[test]
#[ignore]
fn write_battery_life_example() {
    let root = examples_dir();
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n || k.strip_suffix(".part.json") == Some(n)).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    let cell = find("LIION_18650");
    let b = s.add_custom(cell.symbol(), &cell.default_value(), &cell.footprint_name(), (0, 0), 0);
    label(&mut s, b, "1", "VBAT");
    label(&mut s, b, "2", "GND");
    let cin = s.add(Kind::Capacitor, (20, 0), 1);
    s.components[cin].value = "1u".into();
    label(&mut s, cin, "1", "VBAT");
    label(&mut s, cin, "2", "GND");
    let reg = find("MCP1700-3302_SOT-23");
    let u = s.add_custom(reg.symbol(), &reg.default_value(), &reg.footprint_name(), (40, 0), 0);
    label(&mut s, u, "3", "VBAT");
    label(&mut s, u, "1", "GND");
    label(&mut s, u, "2", "3V3");
    let cout = s.add(Kind::Capacitor, (60, 0), 1);
    s.components[cout].value = "1u".into();
    label(&mut s, cout, "1", "3V3");
    label(&mut s, cout, "2", "GND");
    // the microcontroller: 1 mA asleep, 100 mA for 5 ms every 100 ms
    let i = s.add(Kind::ISource, (78, 0), 1);
    s.components[i].value = "PULSE(1m 100m 10m 10u 10u 5m 100m)".into();
    label(&mut s, i, "-", "3V3");
    label(&mut s, i, "+", "GND");
    // opens ready to run: 300 ms of transient, averaged over two whole periods of the load, the 3.3 V rail kept at 3.2 V or more
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "300m".into(), tran_step: "50u".into(), bat_from: "100m".into(), bat_to: "300m".into(), bat_node: "3V3".into(), bat_vmin: "3.2".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("battery_life.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/dual_supply.schjson: plus and minus 5 V for an op amp from two 9 V batteries in series (the middle
/// is GND), the LM7805 on the plus side and the MC7905 on the minus side with the data sheets' capacitors (330 nF and 100 nF;
/// 2.2 uF and 1 uF), and a TL072 inverting 1 V of 1 kHz by -3 (10 k and 30 k): its output swings both ways, to -3 V and +3 V,
/// which a single supply could not do. 5 ms of transient at 5 us:
/// `cargo test -p app write_dual_supply_example -- --ignored`
#[test]
#[ignore]
fn write_dual_supply_example() {
    let root = examples_dir();
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    upright(&mut s, Kind::VSource, (0, -20), "9", "BATP", "GND");
    upright(&mut s, Kind::VSource, (0, 20), "9", "GND", "BATN");
    let pos = find("LM7805_TO-220");
    let u1 = s.add_custom(pos.symbol(), &pos.default_value(), &pos.footprint_name(), (35, -20), 0);
    for (pin, net) in [("1", "BATP"), ("2", "GND"), ("3", "VP")] {
        label(&mut s, u1, pin, net);
    }
    let neg = find("MC7905_TO-220");
    let u2 = s.add_custom(neg.symbol(), &neg.default_value(), &neg.footprint_name(), (35, 25), 0);
    for (pin, net) in [("1", "GND"), ("2", "BATN"), ("3", "VN")] {
        label(&mut s, u2, pin, net);
    }
    for (x, y, value, a, b) in [(20, -5, "330n", "BATP", "GND"), (50, -5, "100n", "VP", "GND"), (20, 40, "2.2u", "GND", "BATN"), (50, 40, "1u", "GND", "VN")] {
        upright(&mut s, Kind::Capacitor, (x, y), value, a, b);
    }
    upright(&mut s, Kind::VSource, (70, 30), "SIN(0 1 1k)", "SIG", "GND");
    upright(&mut s, Kind::Resistor, (85, 0), "10k", "SIG", "INM");
    let amp = find("TL072_SOIC-8");
    let u3 = s.add_custom(amp.symbol(), &amp.default_value(), &amp.footprint_name(), (110, 0), 0);
    for (pin, net) in [("1", "OUT"), ("2", "INM"), ("3", "GND"), ("4", "VN"), ("8", "VP")] {
        label(&mut s, u3, pin, net);
    }
    upright(&mut s, Kind::Resistor, (110, -25), "30k", "INM", "OUT");
    upright(&mut s, Kind::Resistor, (135, 15), "10k", "OUT", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "5m".into(), tran_step: "5u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("dual_supply.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/crd_led.schjson: a red LED fed through a current regulating diode (E-103, 10 mA) next to the same LED
/// with a 1.2 kOhm resistor, the supply rising from 0 to 24 V in 24 ms (1 ms = 1 V):
/// `cargo test -p app write_crd_led_example -- --ignored`
#[test]
#[ignore]
fn write_crd_led_example() {
    let root = examples_dir();
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 10), 0);
    s.components[v1].value = "PWL(0 0 24m 24)".into();
    label(&mut s, v1, "+", "VCC");
    label(&mut s, v1, "-", "GND");
    let p = part_lib::crd::bundled_parts().iter().find(|p| p.name == "E-103").unwrap();
    let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), (20, 0), 0);
    label(&mut s, u, "A", "VCC");
    label(&mut s, u, "K", "LED1");
    let r = s.add(Kind::Resistor, (20, 20), 0);
    s.components[r].value = "1.2k".into();
    // 0.22 W over the run (0.4 W at 24 V): more than a chip resistor takes
    s.components[r].footprint = "R_Axial_10.16".into();
    label(&mut s, r, "1", "VCC");
    label(&mut s, r, "2", "LED2");
    for (y, net) in [(0, "LED1"), (20, "LED2")] {
        let d = s.add(Kind::Led, (40, y), 0);
        label(&mut s, d, "A", net);
        label(&mut s, d, "K", "GND");
    }
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "24m".into(), tran_step: "50u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("crd_led.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/ac_input_protection.schjson: the entry of a device on 100 V AC (141 V peak, 50 Hz): a 1 kV surge on the
/// top of the wave comes through 10 Ohm of wiring, a MOV-14D271K varistor holds it near 455 V, an X2 capacitor (0.1 uF) lies across
/// the line with its 1 MOhm discharge resistor, a Y2 capacitor (4700 pF) goes to the earthed case. 20 ms of transient at 5 us:
/// `cargo test -p app write_ac_input_protection_example -- --ignored`
#[test]
#[ignore]
fn write_ac_input_protection_example() {
    let root = examples_dir();
    let find = |n: &str| part_lib::film::bundled_parts().iter().chain(part_lib::varistor::bundled_parts()).find(|p| p.name == n).unwrap_or_else(|| panic!("{n}"));
    let mut s = sch_core::Schematic::default();
    for (at, value, plus, minus) in [((0, 20), "SIN(0 141 50)", "AC", "GND"), ((0, 0), "PULSE(0 1000 5m 1u 30u 10u 1)", "SRC", "AC")] {
        let v = s.add(Kind::VSource, at, 0);
        s.components[v].value = value.into();
        label(&mut s, v, "+", plus);
        label(&mut s, v, "-", minus);
    }
    for (at, value, a, z) in [((20, 0), "10", "SRC", "LINE"), ((60, 20), "1Meg", "LINE", "GND")] {
        let r = s.add(Kind::Resistor, at, 1);
        s.components[r].value = value.into();
        label(&mut s, r, "1", a);
        label(&mut s, r, "2", z);
    }
    for (at, name) in [((40, 20), "MOV-14D271K"), ((50, 0), "MKX2AW31004B00KSSD"), ((80, 20), "MKY22W14703F00KSSD")] {
        let p = find(name);
        let u = s.add_custom(p.symbol(), &p.default_value(), &p.footprint_name(), at, 1);
        label(&mut s, u, "1", "LINE");
        label(&mut s, u, "2", "GND");
    }
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "20m".into(), tran_step: "5u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("ac_input_protection.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/half_bridge_shoot_through.schjson: 48 V through 0.3 ohm (R1) to a 100 uF bus (C1) and a half bridge of two
/// IRF540N (Q1 high side, Q2 low side) driving a 10 ohm load (R4) at 10 kHz. The gate drives are 12 V pulses through 10 ohm (R2, R3):
/// V2 between the high gate and the switch node from 0 to 50 us, V3 on the low gate from 48 us, so the two are on together for 2 us
/// at every turn-off of the high side (a shoot-through): `cargo test -p app write_half_bridge_shoot_through_example -- --ignored`
#[test]
#[ignore]
fn write_half_bridge_shoot_through_example() {
    let root = examples_dir();
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let fet = find("IRF540N");
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "48".into();
    label(&mut s, v1, "+", "SUP");
    label(&mut s, v1, "-", "GND");
    // the gate drives: V2 floats on the switch node (a bootstrap driver's output), V3 sits on GND
    let v2 = footed(&mut s, Kind::VSource, "PULSE(0 12 0 50n 50n 50u 100u)", "", (0, 30), [("+", "GH"), ("-", "SW")]);
    let v3 = footed(&mut s, Kind::VSource, "PULSE(0 12 48u 50n 50n 50u 100u)", "", (0, 60), [("+", "GL"), ("-", "GND")]);
    s.components[v2].sim_only = true;
    s.components[v3].sim_only = true;
    footed(&mut s, Kind::Resistor, "0.3", "R_2512", (20, 0), [("1", "SUP"), ("2", "BUS")]);
    footed(&mut s, Kind::Resistor, "10", "", (20, 30), [("1", "GH"), ("2", "G1")]);
    footed(&mut s, Kind::Resistor, "10", "", (20, 60), [("1", "GL"), ("2", "G2")]);
    footed(&mut s, Kind::Resistor, "10", "R_2512", (70, 30), [("1", "SW"), ("2", "GND")]);
    footed(&mut s, Kind::Capacitor, "100u", "CP_Radial_D10.0mm_P5.00mm", (35, 0), [("1", "BUS"), ("2", "GND")]);
    for (at, pins) in [((50, 10), [("1", "G1"), ("2", "BUS"), ("3", "SW")]), ((50, 50), [("1", "G2"), ("2", "SW"), ("3", "GND")])] {
        let q = s.add_custom(fet.symbol(), &fet.default_value(), &fet.footprint_name(), at, 0);
        for (pin, net) in pins {
            label(&mut s, q, pin, net);
        }
    }
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "2m".into(), tran_step: "100n".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("half_bridge_shoot_through.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/mains_outage.schjson: 100 V 60 Hz mains (V1, `SIN(0 141.4 60) DIP(100m 60m)`: out from 0.1 s for 60 ms)
/// through 1 ohm (R1) to a bridge of four 1N4007 (D1 to D4), a 470 uF capacitor (C1) and a 0.3 A load (I1, a power supply's draw).
/// The bridge's minus is GND so that V(DCP) is the DC itself; the mains floats on R2 (10 Meg), as behind a transformer:
/// `cargo test -p app write_mains_outage_example -- --ignored`
#[test]
#[ignore]
fn write_mains_outage_example() {
    let root = examples_dir();
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let diode = find("1N4007");
    let mut s = sch_core::Schematic::default();
    footed(&mut s, Kind::VSource, "SIN(0 141.4 60) DIP(100m 60m)", "", (0, 0), [("+", "AC"), ("-", "N")]);
    footed(&mut s, Kind::Resistor, "1", "R_2512", (15, 0), [("1", "AC"), ("2", "L")]);
    for (k, (a, kk)) in [("L", "DCP"), ("N", "DCP"), ("GND", "L"), ("GND", "N")].into_iter().enumerate() {
        let d = s.add_custom(diode.symbol(), &diode.default_value(), &diode.footprint_name(), (35, 15 * k as i32), 0);
        label(&mut s, d, "A", a);
        label(&mut s, d, "K", kk);
    }
    footed(&mut s, Kind::Capacitor, "470u", "CP_Radial_D10.0mm_P5.00mm", (60, 0), [("1", "DCP"), ("2", "GND")]);
    footed(&mut s, Kind::ISource, "300m", "", (75, 0), [("+", "GND"), ("-", "DCP")]);
    footed(&mut s, Kind::Resistor, "10Meg", "", (60, 40), [("1", "N"), ("2", "GND")]);
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "250m".into(), tran_step: "20u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("mains_outage.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}
