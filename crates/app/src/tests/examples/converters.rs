//! The samples of switching converters, chargers and their capacitors.

use super::*;

/// The net's name right on a pin.
fn net_on_pin(s: &mut sch_core::Schematic, comp: usize, pin: &str, text: &str) {
    let at = s.components[comp].pins().into_iter().find(|p| p.0 == pin).unwrap().1;
    s.labels.push(sch_core::Label { pos: at, text: text.into() });
}

/// Writes docs/examples/li_ion_charger.schjson: `cargo test -p app write_charger_example -- --ignored`
#[test]
#[ignore]
fn write_charger_example() {
    let root = examples_dir();
    let app = App::default();
    let lib = &app.sch.library;
    let tp = lib.iter().find(|d| d.name == "TP4056").expect("TP4056 is bundled");
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "5".into();
    net_on_pin(&mut s, v, "+", "VIN");
    net_on_pin(&mut s, v, "-", "GND");
    let u = s.add_custom(tp.symbol(), &tp.default_value(), &tp.footprint_name(), (30, 0), 0);
    for (pin, net) in [("1", "GND"), ("2", "PROG"), ("3", "GND"), ("4", "VIN"), ("5", "BAT"), ("6", "STDBY"), ("7", "CHRG"), ("8", "VIN")] {
        net_on_pin(&mut s, u, pin, net);
    }
    let rp = s.add(Kind::Resistor, (30, 22), 0);
    s.components[rp].value = "6k".into();
    net_on_pin(&mut s, rp, "1", "PROG");
    net_on_pin(&mut s, rp, "2", "GND");
    let cell = s.add(Kind::Capacitor, (56, 0), 1);
    s.components[cell].value = "470u IC=2.6 ESR=0.5".into();
    net_on_pin(&mut s, cell, "1", "BAT");
    net_on_pin(&mut s, cell, "2", "GND");
    for (k, (net, name)) in [("CHRG", "充電中"), ("STDBY", "充電完了")].iter().enumerate() {
        let y = 14 + 12 * k as i32;
        let r = s.add(Kind::Resistor, (70, y), 0);
        let d = s.add(Kind::Led, (84, y), 0);
        s.components[r].value = "1k".into();
        net_on_pin(&mut s, r, "1", "VIN");
        let tag = format!("A{k}");
        net_on_pin(&mut s, r, "2", &tag);
        net_on_pin(&mut s, d, "A", &tag);
        net_on_pin(&mut s, d, "K", net);
        let _ = name;
    }
    std::fs::write(root.join("li_ion_charger.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Writes docs/examples/li_ion_cell_charge.schjson: the TP4056 charger sample with the 470 uF stand-in replaced
/// by the 18650 cell model (starts at 20 %): `cargo test -p app write_cell_charge_example -- --ignored`
#[test]
#[ignore]
fn write_cell_charge_example() {
    let root = examples_dir();
    let mut s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join("li_ion_charger.schjson")).unwrap()).unwrap();
    let cell = s.components.iter().position(|c| c.kind == Kind::Capacitor && c.value.starts_with("470u")).unwrap();
    let pins: Vec<_> = s.components[cell].pins().into_iter().map(|p| p.1).collect();
    s.labels.retain(|l| !pins.contains(&l.pos));
    s.components.remove(cell);
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "LIION_18650_CHG").unwrap();
    let bt = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (62, 0), 0);
    for (pin, net) in [("1", "BAT"), ("2", "GND")] {
        let at = s.components[bt].pins().into_iter().find(|p| p.0 == pin).unwrap().1;
        s.labels.push(sch_core::Label { pos: at, text: net.into() });
    }
    // the PROG resistor sets 1 A (1200 / 1.2k); 6k would be 0.2 A
    s.components.iter_mut().find(|c| c.value == "6k").unwrap().value = "1.2k".into();
    std::fs::write(root.join("li_ion_cell_charge.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Writes docs/examples/tp5100_cell_charge.schjson: the TP5100 charger sample with the 470 uF stand-in replaced
/// by the 18650 cell model (starts at 20 %): `cargo test -p app write_tp5100_cell_charge_example -- --ignored`
#[test]
#[ignore]
fn write_tp5100_cell_charge_example() {
    let root = examples_dir();
    let mut s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join("tp5100_charger.schjson")).unwrap()).unwrap();
    let cell = s.components.iter().position(|c| c.refdes == "C2").unwrap();
    let (pos, pins) = (s.components[cell].pos, s.components[cell].pins().into_iter().map(|p| p.1).collect::<Vec<_>>());
    s.labels.retain(|l| !pins.contains(&l.pos));
    s.components.remove(cell);
    let def = part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == "LIION_18650_CHG").unwrap();
    let bt = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), pos, 0);
    for (pin, net) in [("1", "BAT"), ("2", "GND")] {
        let at = s.components[bt].pins().into_iter().find(|p| p.0 == pin).unwrap().1;
        s.labels.push(sch_core::Label { pos: at, text: net.into() });
    }
    std::fs::write(root.join("tp5100_cell_charge.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Writes docs/examples/tp5100_charger.schjson: `cargo test -p app write_tp5100_example -- --ignored`
#[test]
#[ignore]
fn write_tp5100_example() {
    let root = examples_dir();
    let app = App::default();
    let tp = app.sch.library.iter().find(|d| d.name == "TP5100").expect("TP5100 is bundled");
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "9".into();
    net_on_pin(&mut s, v, "+", "VIN");
    net_on_pin(&mut s, v, "-", "GND");
    let cin = s.add(Kind::Capacitor, (10, 0), 1);
    s.components[cin].value = "10u".into();
    net_on_pin(&mut s, cin, "1", "VIN");
    net_on_pin(&mut s, cin, "2", "GND");
    let u = s.add_custom(tp.symbol(), &tp.default_value(), &tp.footprint_name(), (34, 0), 0);
    for (pin, net) in [("1", "VIN"), ("2", "LX"), ("7", "GND"), ("8", "VS"), ("9", "BAT"), ("10", "VREG"), ("11", "GND"), ("12", "RTRICK"), ("14", "STDBY"), ("15", "CHRG")] {
        net_on_pin(&mut s, u, pin, net);
    }
    // the inductor and the catch diode of the buck stage, and the current sense resistor
    let l = s.add(Kind::Inductor, (52, -8), 0);
    s.components[l].value = "10u".into();
    net_on_pin(&mut s, l, "1", "LX");
    net_on_pin(&mut s, l, "2", "VS");
    let d = s.add(Kind::Diode, (52, 6), 1);
    s.components[d].value = "1N5817".into();
    net_on_pin(&mut s, d, "A", "GND");
    net_on_pin(&mut s, d, "K", "LX");
    let rs = s.add(Kind::Resistor, (66, -8), 0);
    s.components[rs].value = "0.1".into();
    net_on_pin(&mut s, rs, "1", "VS");
    net_on_pin(&mut s, rs, "2", "BAT");
    let cell = s.add(Kind::Capacitor, (80, 0), 1);
    s.components[cell].value = "470u IC=2.6 ESR=0.5".into();
    net_on_pin(&mut s, cell, "1", "BAT");
    net_on_pin(&mut s, cell, "2", "GND");
    let creg = s.add(Kind::Capacitor, (10, 16), 1);
    s.components[creg].value = "100n".into();
    net_on_pin(&mut s, creg, "1", "VREG");
    net_on_pin(&mut s, creg, "2", "GND");
    let rt = s.add(Kind::Resistor, (22, 16), 1);
    s.components[rt].value = "50k".into();
    net_on_pin(&mut s, rt, "1", "RTRICK");
    net_on_pin(&mut s, rt, "2", "GND");
    for (k, net) in ["CHRG", "STDBY"].iter().enumerate() {
        let y = 22 + 12 * k as i32;
        let r = s.add(Kind::Resistor, (44, y), 0);
        let d = s.add(Kind::Led, (58, y), 0);
        s.components[r].value = "1k".into();
        net_on_pin(&mut s, r, "1", "VIN");
        let tag = format!("A{k}");
        net_on_pin(&mut s, r, "2", &tag);
        net_on_pin(&mut s, d, "A", &tag);
        net_on_pin(&mut s, d, "K", net);
    }
    std::fs::write(root.join("tp5100_charger.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Writes docs/examples/ip2332_charger.schjson: `cargo test -p app write_ip2332_example -- --ignored`
#[test]
#[ignore]
fn write_ip2332_example() {
    let root = examples_dir();
    let app = App::default();
    let ip = app.sch.library.iter().find(|d| d.name == "IP2332").expect("IP2332 is bundled");
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "5".into();
    net_on_pin(&mut s, v, "+", "VIN");
    net_on_pin(&mut s, v, "-", "GND");
    let cin = s.add(Kind::Capacitor, (10, 0), 1);
    s.components[cin].value = "10u".into();
    net_on_pin(&mut s, cin, "1", "VIN");
    net_on_pin(&mut s, cin, "2", "GND");
    let u = s.add_custom(ip.symbol(), &ip.default_value(), &ip.footprint_name(), (34, 0), 0);
    for (pin, net) in [("8", "VIN"), ("6", "LX"), ("5", "BAT"), ("7", "GND"), ("1", "NTC"), ("2", "ISET"), ("4", "LED1"), ("3", "LED2")] {
        net_on_pin(&mut s, u, pin, net);
    }
    let l = s.add(Kind::Inductor, (52, -8), 0);
    s.components[l].value = "2.2u".into();
    net_on_pin(&mut s, l, "1", "LX");
    net_on_pin(&mut s, l, "2", "BAT");
    let cout = s.add(Kind::Capacitor, (64, 0), 1);
    s.components[cout].value = "10u".into();
    net_on_pin(&mut s, cout, "1", "BAT");
    net_on_pin(&mut s, cout, "2", "GND");
    let cell = s.add(Kind::Capacitor, (76, 0), 1);
    s.components[cell].value = "470u IC=2.6 ESR=0.1".into();
    net_on_pin(&mut s, cell, "1", "BAT");
    net_on_pin(&mut s, cell, "2", "GND");
    let riset = s.add(Kind::Resistor, (10, 16), 1);
    s.components[riset].value = "4.3k".into();
    net_on_pin(&mut s, riset, "1", "ISET");
    net_on_pin(&mut s, riset, "2", "GND");
    let rntc = s.add(Kind::Resistor, (22, 16), 1);
    s.components[rntc].value = "10k".into();
    net_on_pin(&mut s, rntc, "1", "NTC");
    net_on_pin(&mut s, rntc, "2", "GND");
    // LED1 is a constant-current output (no resistor), LED2 needs one
    let d1 = s.add(Kind::Led, (48, 18), 0);
    net_on_pin(&mut s, d1, "A", "LED1");
    net_on_pin(&mut s, d1, "K", "GND");
    let r2 = s.add(Kind::Resistor, (48, 30), 0);
    s.components[r2].value = "2k".into();
    net_on_pin(&mut s, r2, "1", "LED2");
    net_on_pin(&mut s, r2, "2", "A2");
    let d2 = s.add(Kind::Led, (62, 30), 0);
    net_on_pin(&mut s, d2, "A", "A2");
    net_on_pin(&mut s, d2, "K", "GND");
    std::fs::write(root.join("ip2332_charger.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/buck_converter.schjson (12 V -> BUCK_DEMO -> 5 V):
/// `cargo test -p app write_buck_example -- --ignored`
#[test]
#[ignore]
fn write_buck_example() {
    let root = examples_dir();
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let (buck, schottky) = (find("BUCK_DEMO"), find("1N5819"));
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "12".into();
    let u = s.add_custom(buck.symbol(), &buck.default_value(), &buck.footprint_name(), (24, 0), 0);
    let l = s.add(Kind::Inductor, (44, -6), 0);
    s.components[l].value = "100u DCR=0.05".into();
    let d = s.add_custom(schottky.symbol(), &schottky.default_value(), &schottky.footprint_name(), (44, 8), 0);
    let c = s.add(Kind::Capacitor, (62, 4), 1);
    s.components[c].value = "100u ESR=0.05".into();
    let r1 = s.add(Kind::Resistor, (74, -4), 1);
    s.components[r1].value = "30k".into();
    let r2 = s.add(Kind::Resistor, (74, 8), 1);
    s.components[r2].value = "10k".into();
    let rl = s.add(Kind::Resistor, (86, 4), 1);
    s.components[rl].value = "20".into();
    label(&mut s, v, "+", "VIN");
    label(&mut s, v, "-", "GND");
    label(&mut s, u, "1", "VIN");
    label(&mut s, u, "2", "GND");
    label(&mut s, u, "3", "SW");
    label(&mut s, u, "4", "FB");
    label(&mut s, l, "1", "SW");
    label(&mut s, l, "2", "VOUT");
    for (pin, net) in [("A", "GND"), ("K", "SW")] {
        label(&mut s, d, pin, net);
    }
    label(&mut s, c, "1", "VOUT");
    label(&mut s, c, "2", "GND");
    label(&mut s, r1, "1", "VOUT");
    label(&mut s, r1, "2", "FB");
    label(&mut s, r2, "1", "FB");
    label(&mut s, r2, "2", "GND");
    label(&mut s, rl, "1", "VOUT");
    label(&mut s, rl, "2", "GND");
    // what the board has to do for this circuit (the "設計の要件" table): the switching node small and away from the feedback line, the loop close
    s.requirements.net_rules.push(design_spec::NetRule { name: "スイッチングノード".into(), nets: vec!["SW".into()], role: "switching".into(), width: 0.5, note: "面積を小さく。帰還やアナログの線から離す".into(), ..Default::default() });
    s.requirements.net_rules.push(design_spec::NetRule { name: "電源の電流".into(), nets: vec!["VIN".into(), "VOUT".into()], role: "power".into(), width: 0.5, current: 0.5, note: "電流が流れる経路。太く短く".into(), ..Default::default() });
    s.requirements.net_rules.push(design_spec::NetRule { name: "帰還".into(), nets: vec!["FB".into()], role: "sense".into(), width: 0.2, note: "細くてよいが、短く。スイッチングノードに近づけない".into(), ..Default::default() });
    s.requirements.groups.push(design_spec::PlaceGroup { name: "降圧のループ".into(), parts: vec!["U1".into(), "L1".into(), "D1".into(), "C1".into()], max_dist: 25.0, note: "スイッチの電流が流れるループを小さくする".into(), ..Default::default() });
    s.requirements.apart.push(design_spec::KeepApart { name: "帰還をスイッチングノードから離す".into(), a: vec!["R1".into(), "R2".into()], b: vec!["L1".into(), "D1".into()], min_dist: 6.0, note: "スイッチングの雑音を、帰還の分圧に入れない".into() });
    std::fs::write(root.join("buck_converter.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/buck_cout_electrolytic.schjson and buck_cout_ceramic.schjson: the buck sample with
/// its output capacitor swapped for a library part (the rest is identical, so the two can be compared):
/// `cargo test -p app write_buck_cout_examples -- --ignored`
#[test]
#[ignore]
fn write_buck_cout_examples() {
    let root = examples_dir();
    let base: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join("buck_converter.schjson")).unwrap()).unwrap();
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    for (file, part) in [("buck_cout_electrolytic.schjson", "CE_100u_16V"), ("buck_cout_ceramic.schjson", "C_10u_0805")] {
        let def = find(part);
        let mut s = base.clone();
        let c = s.components.iter_mut().find(|c| c.refdes == "C1").unwrap();
        c.kind = Kind::Custom;
        c.custom = Some(def.symbol());
        c.value = def.default_value();
        c.footprint = def.footprint_name();
        std::fs::write(root.join(file), serde_json::to_string_pretty(&s).unwrap()).unwrap();
    }
}

/// Generates docs/examples/cap_impedance.schjson: a 1 V AC source feeds three 1 ohm resistors, each loaded by a
/// capacitor (electrolytic / ceramic / both in parallel). With the 1 ohm series resistor, V(node) ~ |Z| while |Z| << 1 ohm:
/// `cargo test -p app write_cap_impedance_example -- --ignored`
#[test]
#[ignore]
fn write_cap_impedance_example() {
    let root = examples_dir();
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let (elec, cer) = (find("CE_100u_16V"), find("C_10u_0805"));
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "SIN(0 1 1k) AC 1".into();
    label(&mut s, v, "+", "IN");
    label(&mut s, v, "-", "GND");
    // (node, x, parts on that node)
    for (node, x, caps) in [("ZE", 20, vec![(&elec, 0)]), ("ZC", 36, vec![(&cer, 0)]), ("ZP", 52, vec![(&elec, 0), (&cer, 12)])] {
        let r = s.add(Kind::Resistor, (x, 0), 1);
        s.components[r].value = "1".into();
        label(&mut s, r, "1", "IN");
        label(&mut s, r, "2", node);
        for (def, dx) in caps {
            let c = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (x + dx, 14), 1);
            label(&mut s, c, "1", node);
            label(&mut s, c, "2", "GND");
        }
    }
    std::fs::write(root.join("cap_impedance.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/rail_impedance.schjson: a 5 V rail seen through a cable (L1 100 nH, R1 50 mohm) with an electrolytic,
/// a 10 uF and a 100 nF ceramic on it and a 1 kohm load. The impedance analysis of net RAIL shows the dips of the three
/// capacitors and the peaks between them: `cargo test -p app write_rail_impedance_example -- --ignored`
#[test]
#[ignore]
fn write_rail_impedance_example() {
    let root = examples_dir();
    let find = |n: &str| part_lib::EXAMPLES.iter().map(|(_, t)| serde_json::from_str::<part_lib::PartDef>(t).unwrap()).find(|d| d.name == n).unwrap();
    let (elec, cer, small) = (find("CE_100u_16V"), find("C_10u_0805"), find("C_100n_0603"));
    let mut s = sch_core::Schematic::default();
    let v = s.add(Kind::VSource, (0, 0), 0);
    s.components[v].value = "5".into();
    label(&mut s, v, "+", "VIN");
    label(&mut s, v, "-", "GND");
    let l = s.add(Kind::Inductor, (20, 0), 1);
    s.components[l].value = "100n".into();
    label(&mut s, l, "1", "VIN");
    label(&mut s, l, "2", "CABLE");
    let r = s.add(Kind::Resistor, (36, 0), 1);
    s.components[r].value = "50m".into();
    label(&mut s, r, "1", "CABLE");
    label(&mut s, r, "2", "RAIL");
    for (def, x) in [(&elec, 52), (&cer, 66), (&small, 80)] {
        let c = s.add_custom(def.symbol(), &def.default_value(), &def.footprint_name(), (x, 0), 1);
        label(&mut s, c, "1", "RAIL");
        label(&mut s, c, "2", "GND");
    }
    let load = s.add(Kind::Resistor, (94, 0), 1);
    s.components[load].value = "1k".into();
    label(&mut s, load, "1", "RAIL");
    label(&mut s, load, "2", "GND");
    std::fs::write(root.join("rail_impedance.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/loop_cap_load.schjson: `series_regulator` with C5 = 10 uF on VOUT and R2 = 100 ohm as the load, a regulator whose
/// feedback loop has too little phase margin: `cargo test -p app write_loop_cap_load_example -- --ignored`
#[test]
#[ignore]
fn write_loop_cap_load_example() {
    let root = examples_dir();
    let mut s: sch_core::Schematic = serde_json::from_str(&std::fs::read_to_string(root.join("series_regulator.schjson")).unwrap()).unwrap();
    s.components.iter_mut().find(|c| c.refdes == "R2").unwrap().value = "100".into();
    let c = s.add(Kind::Capacitor, (60, 40), 1);
    s.components[c].value = "10u".into();
    let (p1, p2) = (s.components[c].pins()[0].1, s.components[c].pins()[1].1);
    s.labels.push(sch_core::Label { pos: p1, text: "VOUT".into() });
    s.labels.push(sch_core::Label { pos: p2, text: "GND".into() });
    std::fs::write(root.join("loop_cap_load.schjson"), serde_json::to_string_pretty(&s).unwrap()).unwrap();
}

/// Generates docs/examples/buck_tps62933.schjson: the TI TPS62933 synchronous buck from 12 V to 5 V at 1 A (a current source as the
/// load), as the data sheet's design
/// example (6.8 uH, 44 uF, RFBT 52.5 k and RFBB 10 k, RT open = 500 kHz, CSS 6.8 nF = 1 ms of soft start, 0.1 uF from BST to
/// SW). EN and RT are left open (the part pulls EN up and runs at 500 kHz). The sheet opens with 1.5 ms of transient at a 40 ns
/// step (a fiftieth of a cycle): `cargo test -p app write_buck_tps62933_example -- --ignored`
#[test]
#[ignore]
fn write_buck_tps62933_example() {
    let root = examples_dir();
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "VIN");
    label(&mut s, v1, "-", "GND");
    let cin = s.add(Kind::Capacitor, (15, 0), 1);
    s.components[cin].value = "10u".into();
    label(&mut s, cin, "1", "VIN");
    label(&mut s, cin, "2", "GND");
    let ic = find("TPS62933_SOT583");
    let u = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (40, 0), 0);
    for (pin, net) in [("3", "VIN"), ("4", "GND"), ("5", "SW"), ("6", "BST"), ("7", "SS"), ("8", "FB")] {
        label(&mut s, u, pin, net);
    }
    let css = s.add(Kind::Capacitor, (25, 20), 1);
    s.components[css].value = "6.8n".into();
    label(&mut s, css, "1", "SS");
    label(&mut s, css, "2", "GND");
    let cbst = s.add(Kind::Capacitor, (60, -15), 0);
    s.components[cbst].value = "100n".into();
    label(&mut s, cbst, "1", "BST");
    label(&mut s, cbst, "2", "SW");
    let l1 = s.add(Kind::Inductor, (70, 0), 0);
    s.components[l1].value = "6.8u".into();
    label(&mut s, l1, "1", "SW");
    label(&mut s, l1, "2", "OUT");
    let cout = s.add(Kind::Capacitor, (90, 0), 1);
    s.components[cout].value = "44u".into();
    label(&mut s, cout, "1", "OUT");
    label(&mut s, cout, "2", "GND");
    let rt = s.add(Kind::Resistor, (105, 0), 1);
    s.components[rt].value = "52.5k".into();
    label(&mut s, rt, "1", "OUT");
    label(&mut s, rt, "2", "FB");
    let rb = s.add(Kind::Resistor, (105, 20), 1);
    s.components[rb].value = "10k".into();
    label(&mut s, rb, "1", "FB");
    label(&mut s, rb, "2", "GND");
    // the load: 1 A drawn from the output (a current source, as an electronic load)
    let load = s.add(Kind::ISource, (120, 0), 1);
    s.components[load].value = "1".into();
    label(&mut s, load, "-", "OUT");
    label(&mut s, load, "+", "GND");
    // EN and RT open on purpose: EN is pulled up inside, RT open is 500 kHz
    let refdes = s.components[u].refdes.clone();
    s.no_connects = vec![(refdes.clone(), "1".into()), (refdes, "2".into())];
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "1.5m".into(), tran_step: "40n".into(), tran_uic: true, ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("buck_tps62933.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/buck_lm2596.schjson: the TI LM2596-ADJ, the buck of the cheap step-down modules, from 12 V to 5 V at 2 A
/// (a current source as the load) with the data sheet's parts: 33 uH, 220 uF (its 50 mOhm of ESR drawn as a resistor), a 1N5822
/// catch diode, R2 3.07 k and R1 1 k (1.23 V x 4.07 = 5.0 V), ON/OFF tied to GND. The sheet opens with 1.5 ms of transient at a
/// 100 ns step (a sixty-sixth of a cycle): `cargo test -p app write_buck_lm2596_example -- --ignored`
#[test]
#[ignore]
fn write_buck_lm2596_example() {
    let root = examples_dir();
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "VIN");
    label(&mut s, v1, "-", "GND");
    let cin = s.add(Kind::Capacitor, (15, 0), 1);
    s.components[cin].value = "470u".into();
    label(&mut s, cin, "1", "VIN");
    label(&mut s, cin, "2", "GND");
    let ic = find("LM2596S-ADJ_TO-263-5");
    let u = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (40, 0), 0);
    for (pin, net) in [("1", "VIN"), ("2", "SW"), ("3", "GND"), ("4", "FB"), ("5", "GND")] {
        label(&mut s, u, pin, net);
    }
    let d = find("1N5822_DO-201AD");
    let d1 = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (62, 18), 3);
    label(&mut s, d1, "K", "SW");
    label(&mut s, d1, "A", "GND");
    let l1 = s.add(Kind::Inductor, (75, 0), 0);
    s.components[l1].value = "33u DCR=0.04".into();
    label(&mut s, l1, "1", "SW");
    label(&mut s, l1, "2", "OUT");
    let cout = s.add(Kind::Capacitor, (95, 0), 1);
    s.components[cout].value = "220u".into();
    label(&mut s, cout, "1", "OUT");
    label(&mut s, cout, "2", "ESR");
    let esr = s.add(Kind::Resistor, (95, 20), 1);
    s.components[esr].value = "50m".into();
    label(&mut s, esr, "1", "ESR");
    label(&mut s, esr, "2", "GND");
    let r2 = s.add(Kind::Resistor, (110, 0), 1);
    s.components[r2].value = "3.07k".into();
    label(&mut s, r2, "1", "OUT");
    label(&mut s, r2, "2", "FB");
    let r1 = s.add(Kind::Resistor, (110, 20), 1);
    s.components[r1].value = "1k".into();
    label(&mut s, r1, "1", "FB");
    label(&mut s, r1, "2", "GND");
    let load = s.add(Kind::ISource, (125, 0), 1);
    s.components[load].value = "2".into();
    label(&mut s, load, "-", "OUT");
    label(&mut s, load, "+", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "1.5m".into(), tran_step: "100n".into(), tran_uic: true, ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("buck_lm2596.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/boost_mc34063.schjson and invert_mc34063.schjson: the MC34063A as a boost from 5 V to 12 V at 100 mA
/// (CT 1 nF, 150 uH, RSC 0.47 Ohm, 180 Ohm to the driver, a 1N5819, 100 uF, R2 8.66 k and R1 1 k: 1.25 V x 9.66 = 12.1 V,
/// sized with the data sheet's formulas) and as the data sheet's voltage-inverting converter (figure 8: 5 V to -12 V at
/// 100 mA, CT 1500 pF, 88 uH, RSC 0.24 Ohm, R1 953, R2 8.2 k, the IC's GND on the output; 100 uF for the 1000 uF so it
/// settles sooner). Both sheets open with 10 ms of transient at a 250 ns step:
/// `cargo test -p app write_mc34063_examples -- --ignored`
#[test]
#[ignore]
fn write_mc34063_examples() {
    let root = examples_dir();
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let (ic, d) = (find("MC34063A_DIP-8"), find("1N5819_DO-41"));
    let passive = |s: &mut sch_core::Schematic, kind: Kind, at: (i32, i32), value: &str, a: &str, b: &str| {
        let i = s.add(kind, at, 1);
        s.components[i].value = value.into();
        let (p1, p2) = if kind == Kind::VSource { ("+", "-") } else { ("1", "2") };
        label(s, i, p1, a);
        label(s, i, p2, b);
    };
    for invert in [false, true] {
        let mut s = sch_core::Schematic::default();
        passive(&mut s, Kind::VSource, (0, 0), "5", "VIN", "GND");
        passive(&mut s, Kind::Capacitor, (15, 0), "100u", "VIN", "GND");
        passive(&mut s, Kind::Resistor, (30, -20), if invert { "0.24" } else { "0.47" }, "VIN", "IPK");
        let u = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (60, 0), 0);
        let low = if invert { "OUT" } else { "GND" };
        let pins: [(&str, &str); 8] = if invert {
            [("1", "IPK"), ("2", "SW"), ("3", "CT"), ("4", "OUT"), ("5", "FB"), ("6", "VIN"), ("7", "IPK"), ("8", "IPK")]
        } else {
            [("1", "SW"), ("2", "GND"), ("3", "CT"), ("4", "GND"), ("5", "FB"), ("6", "VIN"), ("7", "IPK"), ("8", "DRV")]
        };
        for (pin, net) in pins {
            label(&mut s, u, pin, net);
        }
        passive(&mut s, Kind::Capacitor, (40, 25), if invert { "1.5n" } else { "1n" }, "CT", low);
        let d1 = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (90, 0), if invert { 1 } else { 0 });
        if invert {
            label(&mut s, d1, "K", "SW");
            label(&mut s, d1, "A", "OUT");
            passive(&mut s, Kind::Inductor, (85, 25), "88u", "SW", "GND");
            passive(&mut s, Kind::Resistor, (125, 0), "953", "FB", "OUT");
            passive(&mut s, Kind::Resistor, (125, -25), "8.2k", "GND", "FB");
        } else {
            label(&mut s, d1, "A", "SW");
            label(&mut s, d1, "K", "OUT");
            passive(&mut s, Kind::Resistor, (45, -40), "180", "IPK", "DRV");
            passive(&mut s, Kind::Inductor, (75, -25), "150u", "IPK", "SW");
            passive(&mut s, Kind::Resistor, (125, 0), "8.66k", "OUT", "FB");
            passive(&mut s, Kind::Resistor, (125, 25), "1k", "FB", "GND");
        }
        passive(&mut s, Kind::Capacitor, (110, 0), "100u", if invert { "GND" } else { "OUT" }, if invert { "OUT" } else { "GND" });
        passive(&mut s, Kind::Resistor, (140, 0), "120", "OUT", "GND");
        let mut v = serde_json::to_value(&s).unwrap();
        let settings = crate::schematic::SheetSettings { tran_stop: "10m".into(), tran_step: "250n".into(), tran_uic: true, ..Default::default() };
        crate::schematic::with_settings(&mut v, &settings);
        let name = if invert { "invert_mc34063.schjson" } else { "boost_mc34063.schjson" };
        std::fs::write(root.join(name), serde_json::to_string_pretty(&v).unwrap()).unwrap();
    }
}

/// Generates docs/examples/charge_pump_icl7660.schjson: the ICL7660 making -5 V from +5 V as the data sheet's figure 11
/// draws it (C1 10 uF from CAP+ to CAP-, C2 10 uF from GND to VOUT), loaded with 470 ohm (about 10 mA), LV and OSC open.
/// 20 ms of transient at 2 us: `cargo test -p app write_charge_pump_example -- --ignored`
#[test]
#[ignore]
fn write_charge_pump_example() {
    let root = examples_dir();
    let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == "ICL7660_DIP-8").unwrap();
    let ic: part_lib::PartDef = serde_json::from_str(t).unwrap();
    let mut s = sch_core::Schematic::default();
    upright(&mut s, Kind::VSource, (0, 0), "5", "VCC", "GND");
    let u = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (40, 0), 0);
    for (pin, net) in [("2", "CAP+"), ("3", "GND"), ("4", "CAP-"), ("5", "VNEG"), ("8", "VCC")] {
        label(&mut s, u, pin, net);
    }
    upright(&mut s, Kind::Capacitor, (15, 25), "10u", "CAP+", "CAP-");
    upright(&mut s, Kind::Capacitor, (65, 25), "10u", "GND", "VNEG");
    upright(&mut s, Kind::Resistor, (80, 25), "470", "GND", "VNEG");
    // LV open above 3.5 V (the data sheet: tying it to GND there can latch up) and OSC open for its own 10 kHz
    let refdes = s.components[u].refdes.clone();
    s.no_connects.extend([(refdes.clone(), "6".to_string()), (refdes, "7".to_string())]);
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "20m".into(), tran_step: "2u".into(), ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("charge_pump_icl7660.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/isolated_dcdc_mej2.schjson: the Murata MEJ2S0509SC making an isolated 9 V from 5 V. The output's
/// return is its own net ISO0, not GND (the module's barrier: 4 pF and 1 GOhm), 4.7 uF on each side and 220 ohm (42 mA, about a
/// fifth of the rated 222 mA; a 2512 part for its 0.4 W) on the output. 1 ms of transient from zero at 0.2 us (the model's
/// 90 kHz ripple needs steps well under its 11 us period): `cargo test -p app write_isolated_dcdc_example -- --ignored`
#[test]
#[ignore]
fn write_isolated_dcdc_example() {
    let root = examples_dir();
    let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == "MEJ2S0509SC_SIP-7").unwrap();
    let module: part_lib::PartDef = serde_json::from_str(t).unwrap();
    let mut s = sch_core::Schematic::default();
    upright(&mut s, Kind::VSource, (0, 0), "5", "VCC", "GND");
    upright(&mut s, Kind::Capacitor, (20, 25), "4.7u", "VCC", "GND");
    let u = s.add_custom(module.symbol(), &module.default_value(), &module.footprint_name(), (45, 0), 0);
    for (pin, net) in [("1", "VCC"), ("2", "GND"), ("7", "V9"), ("5", "ISO0")] {
        label(&mut s, u, pin, net);
    }
    upright(&mut s, Kind::Capacitor, (75, 25), "4.7u", "V9", "ISO0");
    upright(&mut s, Kind::Resistor, (90, 25), "220", "V9", "ISO0");
    // about 0.4 W: a 2512 (1 W) part
    s.components.last_mut().unwrap().footprint = "R_2512".into();
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "1m".into(), tran_step: "0.2u".into(), tran_uic: true, ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("isolated_dcdc_mej2.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// Generates docs/examples/buck_mp1584.schjson: the MPS MP1584EN, the buck of the small cheap step-down modules, as the data
/// sheet's figure 4 (5 V): 12 V in, EN from the divider 100 k / 24.9 k (on above about 7.5 V), FREQ 100 k (900 kHz), BST 100 nF,
/// a 1N5819 catch diode, 15 uH, 22 uF, R1 210 k and R2 40.2 k (0.8 V x 6.22 = 5 V), COMP 100 k + 150 pF; a 1 A current source as the load. The
/// sheet opens with 2.5 ms of transient at 20 ns (a fiftieth of a cycle): `cargo test -p app write_buck_mp1584_example -- --ignored`
#[test]
#[ignore]
fn write_buck_mp1584_example() {
    let root = examples_dir();
    let find = |n: &str| {
        let (_, t) = part_lib::EXAMPLES.iter().find(|(k, _)| *k == n).unwrap_or_else(|| panic!("{n}"));
        serde_json::from_str::<part_lib::PartDef>(t).unwrap()
    };
    let mut s = sch_core::Schematic::default();
    let v1 = s.add(Kind::VSource, (0, 0), 0);
    s.components[v1].value = "12".into();
    label(&mut s, v1, "+", "VIN");
    label(&mut s, v1, "-", "GND");
    let ic = find("MP1584EN_SOIC-8EP");
    let u = s.add_custom(ic.symbol(), &ic.default_value(), &ic.footprint_name(), (45, 0), 0);
    for (pin, net) in [("1", "SW"), ("2", "EN"), ("3", "COMP"), ("4", "FB"), ("5", "GND"), ("6", "FREQ"), ("7", "VIN"), ("8", "BST")] {
        label(&mut s, u, pin, net);
    }
    let d = find("1N5819_DO-41");
    let d1 = s.add_custom(d.symbol(), &d.default_value(), &d.footprint_name(), (75, 20), 3);
    label(&mut s, d1, "K", "SW");
    label(&mut s, d1, "A", "GND");
    let parts: [(Kind, (i32, i32), &str, &str, &str); 11] = [
        (Kind::Capacitor, (15, 0), "10u", "VIN", "GND"),
        (Kind::Resistor, (25, -15), "100k", "VIN", "EN"),
        (Kind::Resistor, (25, 15), "24.9k", "EN", "GND"),
        (Kind::Resistor, (30, 35), "100k", "FREQ", "GND"),
        (Kind::Capacitor, (65, -20), "100n", "BST", "SW"),
        (Kind::Inductor, (90, 0), "15u", "SW", "OUT"),
        (Kind::Capacitor, (110, 15), "22u", "OUT", "GND"),
        (Kind::Resistor, (125, 0), "210k", "OUT", "FB"),
        (Kind::Resistor, (125, 20), "40.2k", "FB", "GND"),
        (Kind::Capacitor, (60, 35), "150p", "COMP", "CZ"),
        (Kind::Resistor, (60, 50), "100k", "CZ", "GND"),
    ];
    for (kind, at, value, a, b) in parts {
        let rot = if kind == Kind::Inductor { 0 } else { 1 };
        let k = s.add(kind, at, rot);
        s.components[k].value = value.into();
        label(&mut s, k, "1", a);
        label(&mut s, k, "2", b);
    }
    let load = s.add(Kind::ISource, (140, 10), 1);
    s.components[load].value = "1".into();
    label(&mut s, load, "-", "OUT");
    label(&mut s, load, "+", "GND");
    let mut v = serde_json::to_value(&s).unwrap();
    let settings = crate::schematic::SheetSettings { tran_stop: "2.5m".into(), tran_step: "20n".into(), tran_uic: true, ..Default::default() };
    crate::schematic::with_settings(&mut v, &settings);
    std::fs::write(root.join("buck_mp1584.schjson"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}
